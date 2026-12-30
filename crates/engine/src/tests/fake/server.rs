//! The ACP side of the fake.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    CancelNotification, CloseSessionRequest, CloseSessionResponse, InitializeRequest,
    InitializeResponse, Meta, NewSessionRequest, NewSessionResponse, PromptRequest,
    ResumeSessionRequest, ResumeSessionResponse, SessionConfigOption,
    SetSessionConfigOptionRequest, SetSessionConfigOptionResponse,
};
use agent_client_protocol::{
    Agent, ByteStreams, Client, Error, on_receive_notification, on_receive_request,
};
use serde_json::json;
use tokio::io::{DuplexStream, ReadHalf, WriteHalf};
use tokio_util::compat::{Compat, TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};
use tokio_util::sync::CancellationToken;

use super::gate::Hook;
use super::script::Turn;
use super::{Did, Fake};
use crate::core::lock;

pub type Transport = ByteStreams<Compat<WriteHalf<DuplexStream>>, Compat<ReadHalf<DuplexStream>>>;

/// A session of a running agent.
pub struct Open {
    pub id: String,
    pub folder: PathBuf,
    pub hook: Hook,
    model: Mutex<String>,
    /// Of the turn in progress.
    stop: Mutex<CancellationToken>,
}

struct Server {
    fake: Arc<Fake>,
    /// As the real one, it remembers whether there was a login when it started.
    signed_in: AtomicBool,
    open: Mutex<HashMap<String, Arc<Open>>>,
}

fn options(model: &str) -> Vec<SessionConfigOption> {
    serde_json::from_value(json!([
        { "id": "model", "name": "Model", "type": "select", "currentValue": model,
          "options": [{ "value": "opus", "name": "Opus" }, { "value": "haiku", "name": "Haiku" }] },
        { "id": "mode", "name": "Mode", "type": "select", "currentValue": "default",
          "options": [{ "value": "auto", "name": "Auto" }, { "value": "default", "name": "Manual" }] },
    ]))
    .unwrap()
}

impl Server {
    fn open(&self, id: &str, folder: PathBuf, meta: Option<Meta>) {
        let meta = serde_json::to_value(meta).unwrap();
        let hook = &meta["claudeCode"]["options"]["settings"]["hooks"]["PreToolUse"][0]["hooks"][0];
        let open = Open {
            id: id.into(),
            folder,
            hook: Hook::from_args(&hook["args"]),
            model: Mutex::new("opus".into()),
            stop: Mutex::default(),
        };
        lock(&self.open).insert(id.into(), Arc::new(open));
    }

    fn find(&self, id: &str) -> Result<Arc<Open>, Error> {
        let open = lock(&self.open).get(id).cloned();
        open.ok_or_else(|| Error::internal_error().data("Session not found"))
    }

    async fn new_session(&self, request: NewSessionRequest) -> Result<NewSessionResponse, Error> {
        self.fake.reach("open").await;
        if !self.signed_in.load(Ordering::SeqCst) {
            return Err(Error::auth_required());
        }
        let session = super::script::fresh("session");
        self.fake.note(Did::New {
            session: session.clone(),
            folder: request.cwd.clone(),
        });
        self.open(&session, request.cwd, request.meta);
        Ok(NewSessionResponse::new(session).config_options(options("opus")))
    }

    async fn resume(&self, request: ResumeSessionRequest) -> Result<ResumeSessionResponse, Error> {
        self.fake.reach("resume").await;
        if !self.signed_in.load(Ordering::SeqCst) {
            return Err(Error::auth_required());
        }
        if let Some(reason) = lock(&self.fake.no_resume).clone() {
            return Err(Error::internal_error().data(reason));
        }
        let session = request.session_id.0.to_string();
        if !lock(&self.fake.left).contains_key(&session) {
            // What the real adapter answers.
            return Err(Error::new(-32002, "Resource not found"));
        }
        self.fake.note(Did::Resume {
            session: session.clone(),
            folder: request.cwd.clone(),
        });
        self.open(&session, request.cwd, request.meta);
        Ok(ResumeSessionResponse::new().config_options(options("opus")))
    }

    fn set(
        &self,
        request: &SetSessionConfigOptionRequest,
    ) -> Result<Vec<SessionConfigOption>, Error> {
        let open = self.find(&request.session_id.0)?;
        let value = serde_json::to_value(&request.value).unwrap()["value"].clone();
        let value = value.as_str().unwrap_or_default();
        if &*request.config_id.0 == "model" {
            if !["opus", "haiku"].contains(&value) {
                return Err(Error::invalid_params());
            }
            value.clone_into(&mut lock(&open.model));
            self.fake.note(Did::Model {
                session: open.id.clone(),
                model: value.into(),
            });
        }
        let model = lock(&open.model).clone();
        Ok(options(&model))
    }

    fn close(&self, id: &str) {
        if let Some(open) = lock(&self.open).remove(id) {
            lock(&open.stop).cancel();
            self.fake.note(Did::Close { session: id.into() });
        }
    }

    /// Prepared as soon as the message arrives, so that a stop right behind it is not lost.
    fn turn(&self, request: &PromptRequest, client: ConnectionTo<Client>) -> Result<Turn, Error> {
        let session = self.find(&request.session_id.0)?;
        let prompt = serde_json::to_value(&request.prompt).unwrap();
        let mut texts = prompt.as_array().unwrap().iter().filter_map(|block| block["text"].as_str());
        let text = texts.next().unwrap_or_default().to_owned();
        self.fake.note(Did::Prompt {
            session: session.id.clone(),
            folder: session.folder.clone(),
            text: text.clone(),
        });
        if !self.signed_in.load(Ordering::SeqCst) {
            return Err(Error::auth_required());
        }
        let stop = CancellationToken::new();
        *lock(&session.stop) = stop.clone();
        Ok(Turn::new(self.fake.clone(), session, client, stop, &text))
    }
}

/// Starts the agent and returns the client side of its connection.
pub fn start(fake: &Arc<Fake>) -> Transport {
    let (client, agent) = tokio::io::duplex(64 * 1024);
    let (read, write) = tokio::io::split(agent);
    let transport = ByteStreams::new(write.compat_write(), read.compat());
    let kill = CancellationToken::new();
    *lock(&fake.kill) = kill.clone();
    let server = Arc::new(Server {
        fake: fake.clone(),
        signed_in: AtomicBool::new(
            fake.signed_in.load(Ordering::SeqCst) && fake.accepted.load(Ordering::SeqCst),
        ),
        open: Mutex::default(),
    });
    let (opening, resuming) = (server.clone(), server.clone());
    let (setting, closing) = (server.clone(), server.clone());
    let (stopping, asking) = (server.clone(), server);
    let serve = Agent
        .v1()
        .on_receive_request(
            async |request: InitializeRequest, responder, _| {
                responder.respond(InitializeResponse::new(request.protocol_version))
            },
            on_receive_request!(),
        )
        .on_receive_request(
            async move |request: NewSessionRequest, responder, client: ConnectionTo<Client>| {
                let server = opening.clone();
                client.spawn(async move {
                    responder.respond_with_result(server.new_session(request).await)
                })
            },
            on_receive_request!(),
        )
        .on_receive_request(
            async move |request: ResumeSessionRequest, responder, client: ConnectionTo<Client>| {
                let server = resuming.clone();
                client.spawn(async move {
                    responder.respond_with_result(server.resume(request).await)
                })
            },
            on_receive_request!(),
        )
        .on_receive_request(
            async move |request: SetSessionConfigOptionRequest, responder, _| {
                let set = setting.set(&request);
                responder.respond_with_result(set.map(SetSessionConfigOptionResponse::new))
            },
            on_receive_request!(),
        )
        .on_receive_request(
            async move |request: CloseSessionRequest, responder, _| {
                closing.close(&request.session_id.0);
                responder.respond(CloseSessionResponse::new())
            },
            on_receive_request!(),
        )
        .on_receive_notification(
            async move |request: CancelNotification, _| {
                if let Ok(session) = stopping.find(&request.session_id.0) {
                    lock(&session.stop).cancel();
                }
                Ok(())
            },
            on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: PromptRequest, responder, client: ConnectionTo<Client>| {
                match asking.turn(&request, client.clone()) {
                    Ok(turn) => {
                        let server = asking.clone();
                        client.spawn(async move {
                            let result = turn.run().await;
                            let expired = Error::auth_required().code;
                            if result.as_ref().is_err_and(|error| error.code == expired) {
                                server.signed_in.store(false, Ordering::SeqCst);
                                server.fake.accepted.store(false, Ordering::SeqCst);
                            }
                            responder.respond_with_result(result)
                        })
                    }
                    Err(error) => responder.respond_with_error(error),
                }
            },
            on_receive_request!(),
        )
        .connect_to(transport);
    tokio::spawn(async move {
        tokio::select! {
            _ = serve => {}
            () = kill.cancelled() => {}
        }
    });
    let (read, write) = tokio::io::split(client);
    ByteStreams::new(write.compat_write(), read.compat())
}
