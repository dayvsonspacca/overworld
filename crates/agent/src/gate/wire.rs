//! What travels between the IDE and the processes that Claude Code starts for it.
//!
//! The client sends the line `overworld-1 KIND TOKEN LENGTH` and a body of that length. The IDE
//! sends the line [`RECEIVED`] at once, which proves it is alive, and the answer in a line of
//! JSON when it is ready. It closes the connection on anything it does not accept.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

pub(crate) const VERSION: &str = "overworld-1";
pub(crate) const RECEIVED: &str = "received";
pub(crate) const TOOL: &str = "tool";
pub(crate) const OPEN_FILES: &str = "open-files";
pub(crate) const MAX_HEADER: usize = 128;
/// The hook receives whole files that the agent writes.
pub(crate) const MAX_BODY: usize = 32 * 1024 * 1024;
const MAX_ANSWER: usize = 1024 * 1024;

const RECEIVED_WITHIN: Duration = Duration::from_secs(3);
/// After it was received. The user is not waited for here, only the IDE.
pub(crate) const ANSWERED_WITHIN: Duration = Duration::from_secs(120);

/// Where the IDE listens, and which thread asks.
pub(crate) struct Address {
    pub(crate) port: u16,
    pub(crate) token: String,
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The IDE is closed, or does not know the token.
    Refused,
    /// It is there, but did not say that it received the request.
    Silent,
    /// It received the request and never answered.
    TooSlow,
    Malformed,
    TooLarge,
}

impl Address {
    /// From `--port N --token T`.
    pub(crate) fn parse(args: impl IntoIterator<Item = String>) -> Option<Self> {
        let (mut port, mut token) = (None, None);
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--port" => port = args.next()?.parse().ok(),
                "--token" => token = args.next(),
                _ => return None,
            }
        }
        Some(Self {
            port: port?,
            token: token?,
        })
    }

    pub(crate) fn args(&self, mode: &str) -> Vec<String> {
        vec![
            mode.into(),
            "--port".into(),
            self.port.to_string(),
            "--token".into(),
            self.token.clone(),
        ]
    }

    pub(crate) fn ask(&self, kind: &str, body: &[u8]) -> Result<Value, Failure> {
        self.ask_within(kind, body, RECEIVED_WITHIN, ANSWERED_WITHIN)
    }

    pub(crate) fn ask_within(
        &self,
        kind: &str,
        body: &[u8],
        received: Duration,
        answered: Duration,
    ) -> Result<Value, Failure> {
        if body.len() > MAX_BODY {
            return Err(Failure::TooLarge);
        }
        let failure = |late| {
            move |error: io::Error| match error.kind() {
                ErrorKind::WouldBlock | ErrorKind::TimedOut => late,
                ErrorKind::InvalidData => Failure::Malformed,
                _ => Failure::Refused,
            }
        };
        let silent = failure(Failure::Silent);

        let deadline = Instant::now() + received;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut stream = TcpStream::connect_timeout(&address, received).map_err(silent)?;
        let header = format!("{VERSION} {kind} {} {}\n", self.token, body.len());
        stream
            .set_write_timeout(Some(received))
            .and_then(|()| stream.set_nodelay(true))
            .and_then(|()| stream.write_all(header.as_bytes()))
            .and_then(|()| stream.write_all(body))
            .map_err(silent)?;

        let mut pending = Vec::new();
        let line = read_line(&mut stream, &mut pending, deadline).map_err(silent)?;
        if line != RECEIVED.as_bytes() {
            return Err(Failure::Malformed);
        }
        let deadline = Instant::now() + answered;
        let line =
            read_line(&mut stream, &mut pending, deadline).map_err(failure(Failure::TooSlow))?;
        serde_json::from_slice(&line).map_err(|_| Failure::Malformed)
    }
}

/// `pending` keeps what came after the line.
fn read_line(
    stream: &mut TcpStream,
    pending: &mut Vec<u8>,
    deadline: Instant,
) -> io::Result<Vec<u8>> {
    let mut buffer = [0; 4096];
    loop {
        if let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = pending.drain(..=end).collect();
            line.pop();
            return Ok(line);
        }
        if pending.len() > MAX_ANSWER {
            return Err(ErrorKind::InvalidData.into());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut buffer) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(length) => pending.extend_from_slice(&buffer[..length]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}
