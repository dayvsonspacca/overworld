//! What Claude Code does with the hook and the tools of the IDE, without starting a process.

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

/// Where the hook of a session asks, from the arguments it would be started with.
pub struct Hook {
    port: u16,
    token: String,
}

#[derive(Debug)]
pub enum Verdict {
    Allow,
    Deny(String),
    Ask,
}

impl Hook {
    pub fn from_args(args: &Value) -> Self {
        let args = args.as_array().unwrap().iter().filter_map(Value::as_str);
        let args: Vec<_> = args.collect();
        let ["hook", "--port", port, "--token", token] = args[..] else {
            panic!("unexpected arguments: {args:?}");
        };
        Self {
            port: port.parse().unwrap(),
            token: token.into(),
        }
    }

    pub async fn judge(&self, input: Value) -> Verdict {
        let Some(answer) = self.ask("tool", &input).await else {
            return Verdict::Deny("The IDE no longer follows this conversation.".into());
        };
        match answer["decision"].as_str() {
            Some("allow") => Verdict::Allow,
            Some("ask") => Verdict::Ask,
            _ => Verdict::Deny(answer["reason"].as_str().unwrap().into()),
        }
    }

    /// The tool `open_files`. Returns what the agent reads.
    pub async fn open_files(&self, paths: &[String]) -> String {
        let answer = self.ask("open-files", &json!(paths)).await.unwrap();
        answer["text"].as_str().unwrap().into()
    }

    async fn ask(&self, kind: &str, body: &Value) -> Option<Value> {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).await.ok()?;
        let mut stream = BufReader::new(stream);
        let body = body.to_string();
        let header = format!("overworld-1 {kind} {} {}\n", self.token, body.len());
        stream.write_all((header + &body).as_bytes()).await.ok()?;
        let mut lines = stream.lines();
        let received = lines.next_line().await.ok()??;
        assert_eq!(received, "received");
        serde_json::from_str(&lines.next_line().await.ok()??).ok()
    }
}
