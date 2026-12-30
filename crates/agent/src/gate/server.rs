//! The side of the gate that lives in the IDE.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, TcpListener as StdListener};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use anyhow::{Context, Result};
use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use super::{Decision, Intent};
use super::wire::{Address, MAX_BODY, MAX_HEADER, OPEN_FILES, RECEIVED, TOOL, VERSION};
use crate::Adapter;
use crate::process::lock;

/// A client that takes longer than this to send or receive is dropped.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(10);

/// Answers the requests of one thread. Called for several at the same time.
pub type Handler = Arc<dyn Fn(Request) -> BoxFuture<'static, Reply> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The agent is about to act. For [`super::decide`].
    Act(Intent),
    /// The agent wants to show files. Relative paths start at the folder of the session.
    OpenFiles(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// To an action. `NeedsWorktree` is for the engine to solve, and is a refusal if it gets here.
    Decision(Decision),
    /// To the opening of files, for the agent to read.
    Text(String),
}

type Threads = Mutex<HashMap<String, Thread>>;

#[derive(Clone)]
struct Thread {
    adapter: &'static dyn Adapter,
    handler: Handler,
}

/// Listens to the hooks and tools that the agent starts. Clones share it, and it ends with the
/// last one.
#[derive(Clone)]
pub struct Gate(Arc<Inner>);

struct Inner {
    port: u16,
    threads: Arc<Threads>,
    listening: JoinHandle<()>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.listening.abort();
    }
}

/// The right of one thread to use the gate. Keep it while the session is open: dropping it makes
/// the gate refuse everything that comes with its token.
pub struct Ticket {
    pub port: u16,
    pub token: String,
    threads: Weak<Threads>,
}

impl Ticket {
    pub(crate) fn args(&self, mode: &str) -> Vec<String> {
        let address = Address {
            port: self.port,
            token: self.token.clone(),
        };
        address.args(mode)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Some(threads) = self.threads.upgrade() {
            lock(&threads).remove(&self.token);
        }
    }
}

impl Gate {
    /// Needs to be called inside a tokio runtime.
    pub fn start() -> Result<Self> {
        let runtime = Handle::try_current().context("The gate needs a tokio runtime")?;
        let listen = || -> io::Result<(u16, TcpListener)> {
            let listener = StdListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            listener.set_nonblocking(true)?;
            let port = listener.local_addr()?.port();
            Ok((port, TcpListener::from_std(listener)?))
        };
        let (port, listener) = listen().context("Could not open the gate of the IDE")?;
        let threads = Arc::new(Threads::default());
        let listening = runtime.spawn(accept(listener, threads.clone()));
        Ok(Self(Arc::new(Inner {
            port,
            threads,
            listening,
        })))
    }

    /// Gives a thread its own token. `adapter` is the one of its agent.
    pub fn register(&self, adapter: &'static dyn Adapter, handler: Handler) -> Ticket {
        let token = uuid::Uuid::now_v7().simple().to_string();
        lock(&self.0.threads).insert(token.clone(), Thread { adapter, handler });
        Ticket {
            port: self.0.port,
            token,
            threads: Arc::downgrade(&self.0.threads),
        }
    }
}

async fn accept(listener: TcpListener, threads: Arc<Threads>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let threads = threads.clone();
                // An error only concerns that client, which blocks the action by itself.
                tokio::spawn(async move { serve(stream, &threads).await });
            }
            // Such as too many open files.
            Err(_) => sleep(Duration::from_millis(50)).await,
        }
    }
}

async fn serve(stream: TcpStream, threads: &Threads) -> Option<()> {
    stream.set_nodelay(true).ok()?;
    let mut stream = BufReader::new(stream);
    let (Thread { adapter, handler }, kind, body) = timeout(TRANSFER_TIMEOUT, receive(&mut stream, threads))
        .await
        .ok()??;
    send(&mut stream, RECEIVED).await?;

    let answer = match kind {
        Kind::Tool => {
            let decision = match serde_json::from_slice(&body) {
                Ok(input) => match handler(Request::Act(adapter.intent(&input))).await {
                    Reply::Decision(decision) => decision,
                    Reply::Text(_) => return None,
                },
                Err(_) => {
                    Decision::Deny("The IDE did not understand this action and blocked it.".into())
                }
            };
            decision_json(decision)
        }
        Kind::OpenFiles => {
            let paths = serde_json::from_slice(&body).ok()?;
            match handler(Request::OpenFiles(paths)).await {
                Reply::Text(text) => json!({ "text": text }),
                Reply::Decision(_) => return None,
            }
        }
    };
    send(&mut stream, &answer.to_string()).await
}

enum Kind {
    Tool,
    OpenFiles,
}

/// Nothing of the body is read before the token is known.
async fn receive(
    stream: &mut BufReader<TcpStream>,
    threads: &Threads,
) -> Option<(Thread, Kind, Vec<u8>)> {
    let mut header = Vec::new();
    let mut limited = (&mut *stream).take(MAX_HEADER as u64);
    limited.read_until(b'\n', &mut header).await.ok()?;
    let header = std::str::from_utf8(&header).ok()?.strip_suffix('\n')?;
    let mut fields = header.split(' ');
    let (version, kind, token) = (fields.next()?, fields.next()?, fields.next()?);
    let length: usize = fields.next()?.parse().ok()?;
    if version != VERSION || length > MAX_BODY || fields.next().is_some() {
        return None;
    }
    let kind = match kind {
        TOOL => Kind::Tool,
        OPEN_FILES => Kind::OpenFiles,
        _ => return None,
    };
    let thread = lock(threads).get(token).cloned()?;
    let mut body = Vec::new();
    let mut limited = stream.take(length as u64);
    limited.read_to_end(&mut body).await.ok()?;
    (body.len() == length).then_some((thread, kind, body))
}

async fn send(stream: &mut BufReader<TcpStream>, line: &str) -> Option<()> {
    let line = format!("{line}\n");
    timeout(TRANSFER_TIMEOUT, stream.write_all(line.as_bytes()))
        .await
        .ok()?
        .ok()
}

fn decision_json(decision: Decision) -> Value {
    match decision {
        Decision::Allow => json!({ "decision": "allow" }),
        Decision::Deny(reason) => json!({ "decision": "deny", "reason": reason }),
        Decision::Ask(reason) => json!({ "decision": "ask", "reason": reason }),
        Decision::NeedsWorktree => json!({
            "decision": "deny",
            "reason": "The IDE has to prepare a worktree before this change. Stop and tell the user.",
        }),
    }
}
