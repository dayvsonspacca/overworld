//! An ACP agent that does what the message says, without a provider.

use std::sync::Arc;

use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    CancelNotification, CloseSessionRequest, CloseSessionResponse, CreateElicitationRequest,
    InitializeRequest, InitializeResponse, Meta, NewSessionRequest, NewSessionResponse, PromptRequest,
    PromptResponse, ReadTextFileRequest, RequestPermissionRequest, ResumeSessionRequest,
    ResumeSessionResponse, SessionConfigOption, SessionNotification, SetSessionConfigOptionRequest,
    SetSessionConfigOptionResponse, StopReason,
};
use agent_client_protocol::{
    Agent, ByteStreams, Client, Error, on_receive_notification, on_receive_request,
};
use overworld_agent::{Adapter, Briefing, Guard};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

pub type Transport = ByteStreams<
    tokio_util::compat::Compat<tokio::io::WriteHalf<tokio::io::DuplexStream>>,
    tokio_util::compat::Compat<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
>;

/// How this agent speaks. It has nothing that waits for the gate.
pub struct Fake;

impl Adapter for Fake {
    fn opening(&self, _guard: Option<&Guard>, _briefing: &Briefing) -> Meta {
        from(json!({ "opened": true }))
    }

    fn asking_mode(&self) -> Option<&'static str> {
        Some("default")
    }
}

fn from<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn options(model: &str, mode: &str) -> Vec<SessionConfigOption> {
    from(json!([
        { "id": "model", "name": "Model", "type": "select", "currentValue": model,
          "options": [{ "value": "opus", "name": "Opus" }, { "value": "haiku", "name": "Haiku" }] },
        { "id": "mode", "name": "Mode", "type": "select", "currentValue": mode,
          "options": [{ "value": "auto", "name": "Auto" }, { "value": "default", "name": "Manual" }] },
    ]))
}

/// Starts the agent and returns the client side of its connection.
pub fn start() -> Transport {
    let (client, agent) = tokio::io::duplex(64 * 1024);
    let (read, write) = tokio::io::split(agent);
    let transport = ByteStreams::new(write.compat_write(), read.compat());
    let cancel = Arc::new(Notify::new());
    let cancelled = cancel.clone();
    tokio::spawn(async move {
        Agent
            .v1()
            .on_receive_request(
                async |request: InitializeRequest, responder, _| {
                    assert!(
                        request
                            .client_capabilities
                            .elicitation
                            .unwrap()
                            .supports_form()
                    );
                    responder.respond(InitializeResponse::new(request.protocol_version))
                },
                on_receive_request!(),
            )
            .on_receive_request(
                async |request: NewSessionRequest, responder, connection: ConnectionTo<Client>| {
                    let meta = request.meta.unwrap();
                    assert_eq!(meta["opened"], true);
                    if request.cwd.ends_with("deslogado") {
                        return responder.respond_with_error(Error::auth_required());
                    }
                    if request.cwd.ends_with("sem-modo") {
                        return responder.respond(NewSessionResponse::new("s2"));
                    }
                    responder.respond(
                        NewSessionResponse::new("s1").config_options(options("opus", "auto")),
                    )?;
                    // Right behind the response, to prove that nothing is lost.
                    update(
                        &connection,
                        "s1",
                        json!({ "sessionUpdate": "session_info_update", "title": "Título" }),
                    )
                },
                on_receive_request!(),
            )
            .on_receive_request(
                async |request: ResumeSessionRequest,
                       responder,
                       connection: ConnectionTo<Client>| {
                    say(&connection, &request.session_id.0, "m0", "conversa antiga")?;
                    responder.respond(
                        ResumeSessionResponse::new().config_options(options("haiku", "default")),
                    )
                },
                on_receive_request!(),
            )
            .on_receive_request(
                async |request: SetSessionConfigOptionRequest, responder, _| {
                    let value = serde_json::to_value(&request.value).unwrap()["value"].clone();
                    let value = value.as_str().unwrap();
                    let options = match (&*request.config_id.0, value) {
                        _ if &*request.session_id.0 == "s2" => Vec::new(),
                        ("mode", "default") => options("opus", "default"),
                        ("model", "opus" | "haiku") => options(value, "default"),
                        _ => return responder.respond_with_error(Error::invalid_params()),
                    };
                    responder.respond(SetSessionConfigOptionResponse::new(options))
                },
                on_receive_request!(),
            )
            .on_receive_request(
                async |_: CloseSessionRequest, responder, _| {
                    responder.respond(CloseSessionResponse::new())
                },
                on_receive_request!(),
            )
            .on_receive_notification(
                async move |_: CancelNotification, _| {
                    cancel.notify_waiters();
                    Ok(())
                },
                on_receive_notification!(),
            )
            .on_receive_request(
                async move |request: PromptRequest, responder, connection: ConnectionTo<Client>| {
                    let cancelled = cancelled.clone();
                    connection.clone().spawn(async move {
                        responder.respond_with_result(turn(request, connection, cancelled).await)
                    })
                },
                on_receive_request!(),
            )
            .connect_to(transport)
            .await
    });
    let (read, write) = tokio::io::split(client);
    ByteStreams::new(write.compat_write(), read.compat())
}

fn update(connection: &ConnectionTo<Client>, session: &str, update: Value) -> Result<(), Error> {
    connection.send_notification(from::<SessionNotification>(
        json!({ "sessionId": session, "update": update }),
    ))
}

fn say(
    connection: &ConnectionTo<Client>,
    session: &str,
    message: &str,
    text: &str,
) -> Result<(), Error> {
    let content = json!({ "type": "text", "text": text });
    let chunk =
        json!({ "sessionUpdate": "agent_message_chunk", "messageId": message, "content": content });
    update(connection, session, chunk)
}

async fn turn(
    request: PromptRequest,
    connection: ConnectionTo<Client>,
    cancelled: Arc<Notify>,
) -> Result<PromptResponse, Error> {
    let id = request.session_id.0.to_string();
    let prompt = serde_json::to_value(&request.prompt).unwrap();
    let end = |reason| Ok(PromptResponse::new(reason));
    match prompt[0]["text"].as_str().unwrap_or_default() {
        "texto" => {
            say(&connection, &id, "m1", "Olá")?;
            say(&connection, &id, "m1", ", mundo")?;
            say(&connection, &id, "m2", "Fim")?;
        }
        "ferramenta" => {
            let patches = [
                json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Terminal",
                    "name": "Bash", "kind": "execute", "status": "pending", "rawInput": {} }),
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "title": "ls",
                    "rawInput": { "command": "ls" } }),
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1" }),
                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1",
                    "status": "completed", "content": [{ "type": "content",
                        "content": { "type": "text", "text": "```console\na.rs\n```" } }] }),
            ];
            for patch in patches {
                update(&connection, &id, patch)?;
            }
        }
        "permissão" => {
            let request: RequestPermissionRequest = from(json!({
                "sessionId": id,
                "toolCall": { "toolCallId": "t1", "title": "git push", "name": "Bash",
                    "kind": "execute", "rawInput": { "command": "git push" } },
                "options": [
                    { "optionId": "sim", "name": "Yes", "kind": "allow_once" },
                    { "optionId": "sempre", "name": "Always", "kind": "allow_always" },
                    { "optionId": "nao", "name": "No", "kind": "reject_once" },
                ],
            }));
            let answer = connection.send_request(request).block_task().await?;
            say(
                &connection,
                &id,
                "m1",
                &serde_json::to_string(&answer).unwrap(),
            )?;
            if answer.outcome == from(json!({ "outcome": "cancelled" })) {
                return end(StopReason::Cancelled);
            }
        }
        "pergunta" => {
            let request: CreateElicitationRequest = from(json!({
                "sessionId": id, "mode": "form",
                "message": "Please answer the following questions.",
                "requestedSchema": { "type": "object", "properties": {
                    "question_0": { "type": "string", "description": "Qual cor?",
                        "oneOf": [{ "const": "Azul", "title": "Azul" }] },
                    "question_0_custom": { "type": "string" },
                    "question_1": { "type": "array", "description": "Quais bancos?",
                        "items": { "anyOf": [{ "const": "Redis", "title": "Redis" },
                                             { "const": "Postgres", "title": "Postgres" }] } },
                } },
            }));
            let answer = connection.send_request(request).block_task().await?;
            say(
                &connection,
                &id,
                "m1",
                &serde_json::to_string(&answer).unwrap(),
            )?;
        }
        "confirmação" => {
            let request: CreateElicitationRequest = from(json!({
                "sessionId": id, "mode": "form", "message": "Apagar o banco?",
                "requestedSchema": { "type": "object", "properties": {} },
            }));
            let answer = connection.send_request(request).block_task().await?;
            say(
                &connection,
                &id,
                "m1",
                &serde_json::to_string(&answer).unwrap(),
            )?;
        }
        "tardia" => {
            let patch = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1",
                "content": [] });
            update(&connection, &id, patch)?;
        }
        "arquivo" => {
            let request = ReadTextFileRequest::new(id.clone(), "/etc/passwd");
            let error = connection
                .send_request(request)
                .block_task()
                .await
                .unwrap_err();
            say(&connection, &id, "m1", &error.code.value().to_string())?;
        }
        "espera" => {
            let cancelled = cancelled.notified();
            say(&connection, &id, "m1", "Pensando")?;
            cancelled.await;
            return end(StopReason::Cancelled);
        }
        "erro" => return Err(Error::internal_error().data("limite atingido")),
        "deslogado" => return Err(Error::auth_required()),
        other => panic!("unexpected prompt: {other}"),
    }
    end(StopReason::EndTurn)
}
