//! Sessions in progress, and what the agent asks of them.

use std::collections::{BTreeMap, HashMap, VecDeque};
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
use crate::{Adapter, form, tools};

/// The sessions of one agent, by identifier.
pub(crate) struct Sessions {
    adapter: &'static dyn Adapter,
    open: Mutex<HashMap<String, Arc<Live>>>,
}

impl Sessions {
    pub(crate) fn new(adapter: &'static dyn Adapter) -> Self {
        Self {
            adapter,
            open: Mutex::default(),
        }
    }

    pub(crate) fn add(&self, id: &str, updates: UnboundedSender<Update>) -> Arc<Live> {
        let live = Arc::new(Live {
            id: id.into(),
            adapter: self.adapter,
            translator: Mutex::new(Translator::new(self.adapter, updates)),
            questions: Questions::default(),
            reasons: Mutex::default(),
        });
        if let Some(replaced) = lock(&self.open).insert(id.into(), live.clone()) {
            replaced.close_questions();
        }
        live
    }

    /// Does nothing when the session was already resumed by someone else.
    pub(crate) fn remove(&self, live: &Arc<Live>) -> bool {
        let mut sessions = lock(&self.open);
        let same = sessions
            .get(&live.id)
            .is_some_and(|other| Arc::ptr_eq(other, live));
        if same {
            sessions.remove(&live.id);
        }
        same
    }

    pub(crate) fn get(&self, id: &str) -> Option<Arc<Live>> {
        lock(&self.open).get(id).cloned()
    }

    pub(crate) fn update(&self, notification: SessionNotification) {
        if let Some(live) = self.get(&notification.session_id.0) {
            lock(&live.translator).update(notification.update);
        }
    }
}

pub(crate) struct Live {
    pub(crate) id: String,
    adapter: &'static dyn Adapter,
    pub(crate) translator: Mutex<Translator>,
    pub(crate) questions: Questions,
    /// Why the user will be asked about a call, by its identifier.
    reasons: Mutex<VecDeque<(String, String)>>,
}

impl Live {
    /// Lasts until the guard is dropped.
    pub(crate) fn begin_turn(self: &Arc<Self>) -> Turn {
        let number = lock(&self.translator).begin_turn();
        Turn {
            live: self.clone(),
            number,
        }
    }

    /// Closes the open questions and refuses new ones until the turn ends.
    pub(crate) fn stop(&self) {
        lock(&self.translator).stop_turns();
        self.close_questions();
    }

    /// Only the last ones are kept, because a call may never reach the user.
    pub(crate) fn explain(&self, call: String, reason: String) {
        const MAX: usize = 64;
        let mut reasons = lock(&self.reasons);
        reasons.truncate(MAX - 1);
        reasons.push_front((call, reason));
    }

    fn reason(&self, call: &str) -> Option<String> {
        let mut reasons = lock(&self.reasons);
        let at = reasons.iter().position(|(id, _)| id == call)?;
        Some(reasons.remove(at)?.1)
    }

    fn close_questions(&self) {
        for id in self.questions.cancel_all() {
            lock(&self.translator).send(Update::QuestionClosed(id));
        }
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
        /// Closes the question if the agent gives up waiting.
        struct Open<'a>(&'a Live, QuestionId);
        impl Drop for Open<'_> {
            fn drop(&mut self) {
                if self.0.questions.forget(self.1) {
                    lock(&self.0.translator).send(Update::QuestionClosed(self.1));
                }
            }
        }

        let id = question.id;
        let answer = {
            // Held so that nobody can close the question before it is shown.
            let translator = lock(&self.translator);
            let answer = self.questions.open(epoch, id, Box::new(check))?;
            translator.send(Update::Question(question));
            answer
        };
        let _open = Open(self, id);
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
        let request = tools::request(self.adapter, &call);
        let question = Question {
            id: QuestionId::new(),
            text: match self.reason(&call.tool_call_id.0) {
                Some(reason) => format!("{reason}\n\n{request}"),
                None => request,
            },
            options: options.clone(),
            free_text: false,
            answer: None,
        };
        let check = move |answer: &str| {
            ensure!(
                options.iter().any(|option| option.key == answer),
                "Choose one of the options."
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
        if fields.is_empty() {
            return Ok(CreateElicitationResponse::new(
                self.confirmation(epoch, request.message, cancelled).await,
            ));
        }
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

    /// A form with nothing to fill in only wants to know whether to go ahead.
    async fn confirmation(
        &self,
        epoch: u64,
        message: String,
        cancelled: RequestCancellation,
    ) -> ElicitationAction {
        let option = |key: &str, label: &str| QuestionOption {
            key: key.into(),
            label: label.into(),
            detail: None,
        };
        let question = Question {
            id: QuestionId::new(),
            text: message,
            options: vec![option("accept", "Confirm"), option("decline", "Decline")],
            free_text: false,
            answer: None,
        };
        let check = |answer: &str| {
            ensure!(
                ["accept", "decline"].contains(&answer),
                "Choose one of the options."
            );
            Ok(())
        };
        let answer = tokio::select! {
            answer = self.ask(epoch, question, check) => answer,
            () = cancelled.cancelled() => None,
        };
        match answer.as_deref() {
            Some("accept") => ElicitationAction::Accept(ElicitationAcceptAction::new()),
            Some(_) => ElicitationAction::Decline,
            None => ElicitationAction::Cancel,
        }
    }
}

pub(crate) struct Turn {
    live: Arc<Live>,
    number: u64,
}

impl Turn {
    /// Runs `send`, unless the turn was already stopped. A stop that comes meanwhile waits, so
    /// the agent hears of it after what was sent.
    pub(crate) fn unless_stopped<T>(&self, send: impl FnOnce() -> T) -> Option<T> {
        let translator = lock(&self.live.translator);
        (!translator.stopped(self.number)).then(send)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        lock(&self.live.translator).end_turn(self.number);
    }
}

/// The session an elicitation belongs to. Those of the connection itself have none.
pub(crate) fn elicitation_session(request: &CreateElicitationRequest) -> Option<&str> {
    match request.scope() {
        ElicitationScope::Session(scope) => Some(&scope.session_id.0),
        _ => None,
    }
}

/// Without the persistent ones: rules are up to the gate, and not to the agent.
fn permission_options(options: &[PermissionOption]) -> Vec<QuestionOption> {
    let label = |kind| match kind {
        PermissionOptionKind::AllowOnce => Some("Allow"),
        PermissionOptionKind::RejectOnce => Some("Deny"),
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
