//! The connection to the adapter, shared by every session.

use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    ClientCapabilities, CreateElicitationRequest, CreateElicitationResponse, ElicitationAction,
    ElicitationCapabilities, ElicitationFormCapabilities, Implementation, InitializeRequest,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SessionNotification,
};
use agent_client_protocol::{self as acp, ByteStreams, Client, ConnectTo, Error};
use anyhow::{Context, Result, anyhow, bail};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{ChildStderr, Command};
use tokio::sync::{oneshot, watch};
use tokio::time::{sleep, timeout};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

use crate::Adapter;
use crate::live::{Sessions, elicitation_session};
use crate::process::{Process, clean_environment, lock};

const START_TIMEOUT: Duration = Duration::from_secs(60);
const STDERR_LINES: usize = 8;

/// A running adapter. Clones share it, and it ends with the last clone and the last session.
#[derive(Clone)]
pub struct Agent(Arc<Inner>);

struct Inner {
    connection: ConnectionTo<acp::Agent>,
    sessions: Arc<Sessions>,
    /// Why the agent ended, once it did.
    ended: watch::Receiver<Option<String>>,
    /// Dropping it ends the connection.
    _stop: oneshot::Sender<()>,
}

impl Agent {
    pub async fn start(adapter: &Adapter) -> Result<Self> {
        let mut command = Command::new(&adapter.acp);
        clean_environment(&mut command);
        command.env("CLAUDE_CODE_EXECUTABLE", &adapter.claude);
        // Not the folder of any project: the sessions say theirs.
        if let Some(folder) = adapter.acp.parent() {
            command.current_dir(folder);
        }
        Self::start_command(command).await
    }

    /// Starts any ACP agent that speaks through stdin and stdout.
    pub async fn start_command(mut command: Command) -> Result<Self> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let process = Process::spawn(command).context("Não foi possível iniciar o agente")?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (process.stdin(), process.stdout(), process.stderr())
        else {
            process.kill();
            bail!("Não foi possível conversar com o agente");
        };
        let transport = ByteStreams::new(stdin.compat_write(), stdout.compat());
        Self::connect(transport, Some((process, stderr))).await
    }

    /// Connects to an agent that already runs, such as a fake one inside a test.
    pub async fn over(transport: impl ConnectTo<Client> + 'static) -> Result<Self> {
        Self::connect(transport, None).await
    }

    async fn connect(
        transport: impl ConnectTo<Client> + 'static,
        process: Option<(Process, ChildStderr)>,
    ) -> Result<Self> {
        let sessions = Arc::new(Sessions::default());
        let (connected, connection) = oneshot::channel();
        let (_stop, stopped) = oneshot::channel();
        let (kill, killed) = oneshot::channel();
        let (ended_sender, ended) = watch::channel(None);

        let driver = drive(transport, sessions.clone(), connected, stopped, killed);
        tokio::spawn(async move {
            let cause = match process {
                Some((process, stderr)) => supervise(process, stderr, driver, kill).await,
                None => {
                    let _ = driver.await;
                    "O agente encerrou a conexão".into()
                }
            };
            ended_sender.send_replace(Some(cause));
        });

        let ended_early = ended.clone();
        let Ok(connection) = connection.await else {
            bail!(cause(ended_early).await);
        };
        let agent = Self(Arc::new(Inner {
            connection,
            sessions,
            ended,
            _stop,
        }));

        let request = InitializeRequest::new(ProtocolVersion::V1)
            .client_info(Implementation::new("overworld", env!("CARGO_PKG_VERSION")))
            .client_capabilities(ClientCapabilities::new().elicitation(
                ElicitationCapabilities::new().form(ElicitationFormCapabilities::new()),
            ));
        let response = timeout(
            START_TIMEOUT,
            agent.connection().send_request(request).block_task(),
        )
        .await
        .context("O agente não respondeu ao iniciar")?;
        match response {
            Ok(response) if response.protocol_version == ProtocolVersion::V1 => Ok(agent),
            Ok(_) => bail!("O agente usa uma versão do protocolo que a IDE não conhece"),
            Err(error) => Err(anyhow!(agent.explain(&error).await)),
        }
    }

    pub fn is_alive(&self) -> bool {
        self.0.ended.borrow().is_none()
            && !self.0.connection.is_incoming_closed()
            && self.0.connection.termination().is_none()
    }

    pub(crate) fn connection(&self) -> &ConnectionTo<acp::Agent> {
        &self.0.connection
    }

    pub(crate) fn sessions(&self) -> &Arc<Sessions> {
        &self.0.sessions
    }

    /// An error of a request in words for the user, with why the agent ended if it did.
    pub(crate) async fn explain(&self, error: &Error) -> String {
        if acp::is_incoming_transport_closed(error) || acp::is_connection_terminated(error) {
            return cause(self.0.ended.clone()).await;
        }
        let details = match &error.data {
            Some(serde_json::Value::String(details)) => Some(details.as_str()),
            Some(data) => data.get("details").and_then(serde_json::Value::as_str),
            None => None,
        };
        match details {
            Some(details) if !error.message.contains(details) => {
                format!("{}: {details}", error.message)
            }
            _ => error.message.clone(),
        }
    }
}

async fn cause(mut ended: watch::Receiver<Option<String>>) -> String {
    let known = ended.wait_for(Option::is_some);
    let cause = timeout(Duration::from_secs(5), known).await;
    let cause = cause.ok().and_then(|ended| ended.ok()?.clone());
    cause.unwrap_or_else(|| "O agente parou de responder".into())
}

/// Runs the connection until the agent closes it or one of the signals arrives.
async fn drive(
    transport: impl ConnectTo<Client> + 'static,
    sessions: Arc<Sessions>,
    connected: oneshot::Sender<ConnectionTo<acp::Agent>>,
    stopped: oneshot::Receiver<()>,
    killed: oneshot::Receiver<()>,
) -> Result<(), Error> {
    let updates = sessions.clone();
    let permissions = sessions.clone();
    Client
        .v1()
        .name("overworld")
        .on_receive_notification(
            async move |notification: SessionNotification, _| {
                updates.update(notification);
                Ok(())
            },
            acp::on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, connection| {
                let live = permissions.get(&request.session_id.0);
                let Some((live, epoch)) = live.and_then(|live| {
                    let epoch = live.asking()?;
                    Some((live, epoch))
                }) else {
                    return responder.respond(RequestPermissionResponse::new(
                        RequestPermissionOutcome::Cancelled,
                    ));
                };
                // Outside the loop that receives messages, which must go on.
                connection.spawn(async move {
                    let cancelled = responder.cancellation();
                    let outcome = live.permission(epoch, request, cancelled).await;
                    let _ = responder.respond(RequestPermissionResponse::new(outcome));
                    Ok(())
                })
            },
            acp::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: CreateElicitationRequest, responder, connection| {
                let live = elicitation_session(&request).and_then(|id| sessions.get(id));
                let Some((live, epoch)) = live.and_then(|live| {
                    let epoch = live.asking()?;
                    Some((live, epoch))
                }) else {
                    return responder
                        .respond(CreateElicitationResponse::new(ElicitationAction::Cancel));
                };
                connection.spawn(async move {
                    let cancelled = responder.cancellation();
                    let response = live.elicitation(epoch, request, cancelled).await;
                    let _ = responder.respond_with_result(response);
                    Ok(())
                })
            },
            acp::on_receive_request!(),
        )
        .connect_with(transport, async move |connection| {
            let _ = connected.send(connection.clone());
            tokio::select! {
                () = connection.incoming_closed() => {}
                _ = stopped => {}
                _ = killed => {}
            }
            Ok(())
        })
        .await
}

/// Follows the process and its connection until both end, and says why they did.
async fn supervise(
    process: Process,
    stderr: ChildStderr,
    driver: impl Future<Output = Result<(), Error>>,
    disconnect: oneshot::Sender<()>,
) -> String {
    let lines = Arc::new(Mutex::new(VecDeque::new()));
    let reader = tokio::spawn(keep_last_lines(stderr, lines.clone()));

    let mut driver = std::pin::pin!(driver);
    let died = async {
        while process.exited().is_none() {
            sleep(Duration::from_millis(500)).await;
        }
        // Lets the last messages arrive. What it left running may hold the pipe open forever.
        sleep(Duration::from_millis(300)).await;
    };
    tokio::select! {
        _ = &mut driver => {}
        () = died => {
            let _ = disconnect.send(());
            let _ = driver.await;
        }
    }

    // Without a connection there is no reason to live: the adapter ends with its stdin.
    let mut status = process.exited();
    for _ in 0..40 {
        if status.is_some() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
        status = process.exited();
    }
    if status.is_none() {
        process.kill();
    }

    let _ = timeout(Duration::from_millis(300), reader).await;
    let mut cause = match status.and_then(|status| status.code()) {
        Some(code) => format!("O agente parou de funcionar (código {code})"),
        None => "O agente parou de funcionar".into(),
    };
    let lines = lock(&lines);
    if !lines.is_empty() {
        cause.push_str(". Últimas mensagens:");
        for line in lines.iter() {
            cause.push('\n');
            cause.push_str(line);
        }
    }
    cause
}

async fn keep_last_lines(stderr: ChildStderr, lines: Arc<Mutex<VecDeque<String>>>) {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();
    // By bytes: text that is not UTF-8 must not stop the reading, or the agent would block.
    while matches!(reader.read_until(b'\n', &mut line).await, Ok(read) if read > 0) {
        let text: String = String::from_utf8_lossy(&line)
            .trim()
            .chars()
            .take(300)
            .collect();
        line.clear();
        if text.is_empty() {
            continue;
        }
        let mut lines = lock(&lines);
        if lines.len() == STDERR_LINES {
            lines.pop_front();
        }
        lines.push_back(text);
    }
}
