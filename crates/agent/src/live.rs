//! Sessions in progress, and what the agent asks of them.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use agent_client_protocol::v1::schema::{
    CreateElicitationRequest, CreateElicitationResponse, ElicitationAcceptAction,
    ElicitationAction, ElicitationMode, ElicitationScope, PermissionOption, PermissionOptionKind,
    RequestPermissionOutcome, RequestPermissionRequest, SelectedPermissionOutcome,
    SessionNotification, ToolCall,
};
use agent_client_protocol::{Error, RequestCancellation};
use anyhow::{Result, ensure};
use overworld_core::model::{Question, QuestionId, QuestionOption};
use tokio::sync::mpsc::UnboundedSender;

use crate::process::lock;
use crate::questions::Questions;
use crate::updates::{Translator, Update};
use crate::{form, tools};

/// The sessions of one agent, by identifier.
#[derive(Default)]
pub(crate) struct Sessions(Mutex<HashMap<String, Arc<Live>>>);

impl Sessions {
    pub(crate) fn add(&self, id: &str, updates: UnboundedSender<Update>) -> Arc<Live> {
        let live = Arc::new(Live {
            id: id.into(),
            translator: Mutex::new(Translator::new(updates)),
            questions: Questions::default(),
        });
        if let Some(replaced) = lock(&self.0).insert(id.into(), live.clone()) {
            replaced.questions.cancel_all();
        }
        live
    }

    /// Does nothing when the session was already resumed by someone else.
    pub(crate) fn remove(&self, live: &Arc<Live>) -> bool {
        let mut sessions = lock(&self.0);
        let same = sessions
            .get(&live.id)
            .is_some_and(|other| Arc::ptr_eq(other, live));
        if same {
            sessions.remove(&live.id);
        }
        same
    }

    pub(crate) fn get(&self, id: &str) -> Option<Arc<Live>> {
        lock(&self.0).get(id).cloned()
    }

    pub(crate) fn update(&self, notification: SessionNotification) {
        if let Some(live) = self.get(&notification.session_id.0) {
            lock(&live.translator).update(notification.update);
        }
    }
}

pub(crate) struct Live {
    pub(crate) id: String,
    pub(crate) translator: Mutex<Translator>,
    pub(crate) questions: Questions,
}

impl Live {
    /// Lasts until the guard is dropped.
    pub(crate) fn begin_turn(self: &Arc<Self>) -> Turn {
        lock(&self.translator).begin_turn();
        Turn(self.clone())
    }

    /// Closes the open questions and refuses new ones until the turn ends.
    pub(crate) fn stop(&self) {
        lock(&self.translator).stop_turn();
        self.questions.cancel_all();
    }

    /// Epoch for the questions of a request that just arrived, or `None` while stopping.
    pub(crate) fn asking(&self) -> Option<u64> {
        let translator = lock(&self.translator);
        (!translator.stopping()).then(|| self.questions.epoch())
    }

    async fn ask(
        &self,
        epoch: u64,
        question: Question,
        check: impl Fn(&str) -> Result<()> + Send + 'static,
    ) -> Option<String> {
        /// Forgets the question if the agent gives up waiting.
        struct Open<'a>(&'a Questions, QuestionId);
        impl Drop for Open<'_> {
            fn drop(&mut self) {
                self.0.forget(self.1);
            }
        }

        let id = question.id;
        let answer = self.questions.open(epoch, id, Box::new(check))?;
        let _open = Open(&self.questions, id);
        lock(&self.translator).send(Update::Question(question));
        answer.await.ok()
    }

    /// Asks for permission. Gives up when the agent withdraws the request.
    pub(crate) async fn permission(
        &self,
        epoch: u64,
        request: RequestPermissionRequest,
        cancelled: RequestCancellation,
    ) -> RequestPermissionOutcome {
        let options = permission_options(&request.options);
        if options.is_empty() {
            return RequestPermissionOutcome::Cancelled;
        }
        let mut call = ToolCall::new(request.tool_call.tool_call_id, "");
        call.meta = request.tool_call.meta;
        call.update(request.tool_call.fields);
        let question = Question {
            id: QuestionId::new(),
            text: tools::request(&call),
            options: options.clone(),
            free_text: false,
            answer: None,
        };
        let check = move |answer: &str| {
            ensure!(
                options.iter().any(|option| option.key == answer),
                "Escolha uma das opções"
            );
            Ok(())
        };
        let answer = tokio::select! {
            answer = self.ask(epoch, question, check) => answer,
            () = cancelled.cancelled() => None,
        };
        answer.map_or(RequestPermissionOutcome::Cancelled, |option| {
            RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option))
        })
    }

    /// Asks the fields of a form, one after the other.
    pub(crate) async fn elicitation(
        &self,
        epoch: u64,
        request: CreateElicitationRequest,
        cancelled: RequestCancellation,
    ) -> Result<CreateElicitationResponse, Error> {
        // The only mode we announce.
        let ElicitationMode::Form(form) = &request.mode else {
            return Err(Error::invalid_params());
        };
        let Some(fields) = form::fields(&request.message, &form.requested_schema) else {
            return Ok(CreateElicitationResponse::new(ElicitationAction::Decline));
        };
        let answers = async {
            let mut content = BTreeMap::new();
            for field in fields {
                let check = {
                    let field = field.clone();
                    move |answer: &str| field.fill(answer, &mut BTreeMap::new())
                };
                let answer = self.ask(epoch, field.question(), check).await?;
                field.fill(&answer, &mut content).ok()?;
            }
            Some(content)
        };
        let content = tokio::select! {
            content = answers => content,
            () = cancelled.cancelled() => None,
        };
        Ok(CreateElicitationResponse::new(match content {
            Some(content) => {
                ElicitationAction::Accept(ElicitationAcceptAction::new().content(content))
            }
            None => ElicitationAction::Cancel,
        }))
    }
}

pub(crate) struct Turn(Arc<Live>);

impl Drop for Turn {
    fn drop(&mut self) {
        lock(&self.0.translator).end_turn();
    }
}

/// The session an elicitation belongs to. Those of the connection itself have none.
pub(crate) fn elicitation_session(request: &CreateElicitationRequest) -> Option<&str> {
    match request.scope() {
        ElicitationScope::Session(scope) => Some(&scope.session_id.0),
        _ => None,
    }
}

/// Without the persistent ones: rules are up to the gate, and not to Claude Code.
fn permission_options(options: &[PermissionOption]) -> Vec<QuestionOption> {
    let label = |kind| match kind {
        PermissionOptionKind::AllowOnce => Some("Permitir"),
        PermissionOptionKind::RejectOnce => Some("Recusar"),
        _ => None,
    };
    let once: Vec<_> = options
        .iter()
        .filter(|option| label(option.kind).is_some())
        .collect();
    once.iter()
        .filter_map(|option| {
            let same_kind = once
                .iter()
                .filter(|other| other.kind == option.kind)
                .count();
            Some(QuestionOption {
                key: option.option_id.0.to_string(),
                label: label(option.kind)?.into(),
                // Only needed to tell them apart.
                detail: (same_kind > 1).then(|| option.name.clone()),
            })
        })
        .collect()
}
