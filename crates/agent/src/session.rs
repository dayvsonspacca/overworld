//! A conversation with the agent in one folder.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::v1::schema::{
    self as acp, CancelNotification, CloseSessionRequest, ContentBlock, ImageContent,
    McpServerStdio, Meta, NewSessionRequest, NewSessionResponse, PromptRequest,
    ResumeSessionRequest, ResumeSessionResponse, SessionConfigOption,
    SetSessionConfigOptionRequest, TextContent,
};
use agent_client_protocol::{Error, ErrorCode, JsonRpcRequest, JsonRpcResponse};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use overworld_core::model::QuestionId;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use crate::Agent;
use crate::live::Live;
use crate::process::lock;
use crate::updates::{MODE, MODEL, Update, select};

const OPEN_TIMEOUT: Duration = Duration::from_secs(120);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct SessionOptions {
    pub cwd: PathBuf,
    /// One of `Update::Models::available`.
    pub model: Option<String>,
    /// Options of the Claude Agent SDK, merged over ours. `settings` must be an object, because a
    /// path to a file would replace ours.
    pub claude_options: Value,
    pub mcp_servers: Vec<McpServer>,
}

pub struct McpServer {
    pub name: String,
    pub command: PathBuf,
    pub args: Vec<String>,
}

pub struct Opened {
    pub session: Session,
    pub updates: mpsc::UnboundedReceiver<Update>,
}

#[derive(Clone, Debug, Default)]
pub struct Prompt {
    pub text: String,
    pub images: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    Cancelled,
    /// In words for the user.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptError {
    SignedOut,
    /// In words for the user.
    Failed(String),
}

impl fmt::Display for PromptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SignedOut => f.write_str("É preciso entrar na sua conta do Claude"),
            Self::Failed(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for PromptError {}

/// Clones talk to the same conversation.
#[derive(Clone)]
pub struct Session {
    agent: Agent,
    live: Arc<Live>,
}

impl Agent {
    pub async fn open(&self, options: SessionOptions) -> Result<Opened, PromptError> {
        let request = NewSessionRequest::new(&options.cwd)
            .mcp_servers(mcp_servers(&options.mcp_servers))
            .meta(claude_meta(&options.claude_options));
        self.set_up(None, request, options.model).await
    }

    /// Continues a conversation, also from another folder. What was said does not come again.
    pub async fn resume(&self, id: &str, options: SessionOptions) -> Result<Opened, PromptError> {
        let request = ResumeSessionRequest::new(id.to_owned(), &options.cwd)
            .mcp_servers(mcp_servers(&options.mcp_servers))
            .meta(claude_meta(&options.claude_options));
        self.set_up(Some(id.to_owned()), request, options.model)
            .await
    }

    async fn set_up<R>(
        &self,
        id: Option<String>,
        request: R,
        model: Option<String>,
    ) -> Result<Opened, PromptError>
    where
        R: JsonRpcRequest<Response: Ready + JsonRpcResponse + Send + 'static>,
    {
        let (sender, updates) = mpsc::unbounded_channel();
        let (ready, opened) = oneshot::channel();
        let agent = self.clone();
        // Registered before any other message is read, so no update of the session is lost.
        self.connection()
            .prepare_request(request)
            .on_receiving_result(async move |result| {
                let result = result.map(|response| {
                    let (new_id, options) = response.into_parts();
                    let live = agent
                        .sessions()
                        .add(&new_id.or(id).unwrap_or_default(), sender);
                    lock(&live.translator).config(&options);
                    (Session { agent, live }, options)
                });
                // Nobody waits anymore: the session must not stay open.
                if let Err(Ok((session, _))) = ready.send(result) {
                    tokio::spawn(async move { session.close().await });
                }
                Ok(())
            })
            .map_err(|error| PromptError::Failed(error.message))?;

        let (session, options) = match timeout(OPEN_TIMEOUT, opened).await {
            Ok(Ok(Ok(opened))) => opened,
            Ok(Ok(Err(error))) => return Err(self.prompt_error(&error).await),
            Ok(Err(_)) => return Err(PromptError::Failed("O agente parou de responder".into())),
            Err(_) => {
                return Err(PromptError::Failed(
                    "O agente demorou demais para responder".into(),
                ));
            }
        };
        match session.prepare(&options, model).await {
            Ok(()) => Ok(Opened { session, updates }),
            Err(error) => {
                session.close().await;
                Err(PromptError::Failed(format!("{error:#}")))
            }
        }
    }

    async fn prompt_error(&self, error: &Error) -> PromptError {
        if error.code == ErrorCode::AUTH_REQUIRED {
            return PromptError::SignedOut;
        }
        PromptError::Failed(self.explain(error).await)
    }
}

impl Session {
    /// To resume the conversation later.
    pub fn id(&self) -> &str {
        &self.live.id
    }

    /// Sends a message and waits for the turn to end. By then, all its updates were sent.
    pub async fn prompt(&self, prompt: Prompt) -> Result<StopReason, PromptError> {
        let content = tokio::task::spawn_blocking(move || content(prompt))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|content| content)
            .map_err(|error| PromptError::Failed(format!("{error:#}")))?;

        let _turn = self.live.begin_turn();
        let request = PromptRequest::new(self.id().to_owned(), content);
        let response = self
            .agent
            .connection()
            .send_request(request)
            .block_task()
            .await;
        match response {
            Ok(response) => Ok(match response.stop_reason {
                acp::StopReason::EndTurn => StopReason::EndTurn,
                acp::StopReason::Cancelled => StopReason::Cancelled,
                acp::StopReason::MaxTokens => {
                    StopReason::Other("A resposta passou do tamanho máximo".into())
                }
                acp::StopReason::MaxTurnRequests => {
                    StopReason::Other("O agente chegou ao limite de passos deste turno".into())
                }
                acp::StopReason::Refusal => {
                    StopReason::Other("O Claude se recusou a continuar".into())
                }
                other => StopReason::Other(format!("O turno terminou por outro motivo: {other:?}")),
            }),
            Err(error) => Err(self.agent.prompt_error(&error).await),
        }
    }

    /// Stops the turn. Open questions are cancelled, and `prompt` still returns by itself.
    pub async fn cancel(&self) {
        self.live.stop();
        let request = CancelNotification::new(self.id().to_owned());
        let _ = self.agent.connection().send_notification(request);
    }

    pub async fn set_model(&self, id: &str) -> Result<()> {
        self.set(MODEL, id)
            .await
            .map(drop)
            .with_context(|| format!("Não foi possível usar o modelo {id}"))
    }

    /// Answers with the key of an option or with free text. An answer that does not fit is
    /// refused, and the question stays open.
    pub async fn answer(&self, question: QuestionId, answer: String) -> Result<()> {
        self.live.questions.answer(question, answer)
    }

    /// Frees the memory of the session. It can still be resumed.
    pub async fn close(&self) {
        self.live.stop();
        if self.agent.sessions().remove(&self.live) {
            let request = CloseSessionRequest::new(self.id().to_owned());
            let closed = self.agent.connection().send_request(request).block_task();
            let _ = timeout(CLOSE_TIMEOUT, closed).await;
        }
    }

    /// Makes sure of the mode and of the model before the first message.
    async fn prepare(&self, options: &[SessionConfigOption], model: Option<String>) -> Result<()> {
        // It may come from the user's own settings, and could skip the permission requests.
        const MANUAL: &str = "default";

        if select(options, MODE).is_some() {
            let options = self.set(MODE, MANUAL).await?;
            if select(&options, MODE).is_none_or(|(mode, _)| mode != MANUAL) {
                bail!("O agente não aceitou pedir permissão antes de agir");
            }
        }
        if let Some(model) = model
            && select(options, MODEL).is_none_or(|(current, _)| current != model)
        {
            self.set_model(&model).await?;
        }
        Ok(())
    }

    async fn set(&self, option: &str, value: &str) -> Result<Vec<SessionConfigOption>> {
        let request = SetSessionConfigOptionRequest::new(
            self.id().to_owned(),
            option.to_owned(),
            acp::SessionConfigValueId::new(value),
        );
        let response = self
            .agent
            .connection()
            .send_request(request)
            .block_task()
            .await;
        match response {
            Ok(response) => {
                lock(&self.live.translator).config(&response.config_options);
                Ok(response.config_options)
            }
            Err(error) => Err(anyhow!(self.agent.explain(&error).await)),
        }
    }
}

/// What the answers to opening and resuming have in common.
trait Ready {
    fn into_parts(self) -> (Option<String>, Vec<SessionConfigOption>);
}

impl Ready for NewSessionResponse {
    fn into_parts(self) -> (Option<String>, Vec<SessionConfigOption>) {
        (
            Some(self.session_id.0.to_string()),
            self.config_options.unwrap_or_default(),
        )
    }
}

impl Ready for ResumeSessionResponse {
    fn into_parts(self) -> (Option<String>, Vec<SessionConfigOption>) {
        (None, self.config_options.unwrap_or_default())
    }
}

fn mcp_servers(servers: &[McpServer]) -> Vec<acp::McpServer> {
    let servers = servers.iter().map(|server| {
        acp::McpServer::Stdio(
            McpServerStdio::new(&server.name, &server.command).args(server.args.clone()),
        )
    });
    servers.collect()
}

/// Our options for Claude Code, with those of the caller on top. Lists are replaced, not joined.
fn claude_meta(options: &Value) -> Meta {
    let mut merged = json!({
        // Only the instructions of the project, and nothing installed on the machine.
        "settingSources": ["project"],
        "strictMcpConfig": true,
        "allowDangerouslySkipPermissions": false,
        "settings": {
            "autoMemoryEnabled": false,
            // The other Claude Code sessions of the user: neither seen nor heard. `SendMessage`
            // stays, because subagents need it too.
            "permissions": { "deny": ["ListAgents"] },
            "crossSessionInbound": "refuse",
        },
    });
    merge(&mut merged, options);
    let mut meta = Meta::new();
    meta.insert("claudeCode".into(), json!({ "options": merged }));
    meta
}

fn merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (_, Value::Null) => {}
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                merge(into.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from.clone(),
    }
}

fn content(prompt: Prompt) -> Result<Vec<ContentBlock>> {
    let mut content = Vec::new();
    for path in &prompt.images {
        content.push(ContentBlock::Image(image(path)?));
    }
    if !prompt.text.is_empty() || content.is_empty() {
        content.push(ContentBlock::Text(TextContent::new(prompt.text)));
    }
    Ok(content)
}

fn image(path: &Path) -> Result<ImageContent> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Não foi possível ler a imagem {}", path.display()))?;
    // The content tells better than the name.
    let kind = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "image/webp",
        _ => bail!("{} não é uma imagem PNG, JPEG, GIF ou WebP", path.display()),
    };
    Ok(ImageContent::new(
        base64::engine::general_purpose::STANDARD.encode(bytes),
        kind,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_our_options_under_those_of_the_caller() {
        let meta =
            claude_meta(&json!({ "settingSources": [], "settings": { "hooks": { "a": 1 } } }));
        let options = &meta["claudeCode"]["options"];
        assert_eq!(options["settingSources"], json!([]));
        assert_eq!(options["settings"]["hooks"], json!({ "a": 1 }));
        assert_eq!(options["settings"]["autoMemoryEnabled"], json!(false));
        assert_eq!(options["allowDangerouslySkipPermissions"], json!(false));
        assert_eq!(
            claude_meta(&Value::Null)["claudeCode"]["options"]["settingSources"],
            json!(["project"])
        );
    }

    #[test]
    fn recognizes_images_by_content() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("foto.txt");
        std::fs::write(&path, b"\x89PNG\r\n").unwrap();
        assert_eq!(image(&path).unwrap().mime_type, "image/png");
        std::fs::write(&path, b"texto").unwrap();
        assert!(
            image(&path)
                .unwrap_err()
                .to_string()
                .contains("não é uma imagem")
        );
    }
}
