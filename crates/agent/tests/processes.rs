//! What happens to real processes. In its own binary because `kill_all` reaches all of them.
#![cfg(target_os = "linux")]

use std::net::TcpStream;
use std::time::{Duration, Instant};

use overworld_agent::{Adapter, Agent, Briefing, Prompt, PromptError, SessionOptions, process};
use tokio::process::Command;

struct Plain;

impl Adapter for Plain {}

/// Answers `initialize` and `session/new` with the shell, and dies in the first turn.
const DYING_AGENT: &str = r#"
answer() {
    read -r line
    id=$(printf '%s' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/')
    printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$1"
}
answer '{"protocolVersion":1,"agentCapabilities":{}}'
answer '{"sessionId":"s1","configOptions":[{"id":"mode","name":"Mode","type":"select","currentValue":"default","options":[{"value":"default","name":"Manual"}]}]}'
read -r line
echo "falta memória" >&2
# Holds the pipes open, as a server left behind would.
setsid python3 -c '
import socket, sys, time
server = socket.create_server(("127.0.0.1", int(sys.argv[1])))
time.sleep(60)
' "$PORT" &
sleep 1
exit 7
"#;

fn wait_port(port: u16, open: bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() == open {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dead_agent_explains_itself_and_leaves_nothing_behind() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut command = Command::new("sh");
    command
        .args(["-c", DYING_AGENT])
        .env("PORT", port.to_string());
    let agent = Agent::start(command, &Plain).await.unwrap();

    let options = SessionOptions {
        cwd: "/".into(),
        model: None,
        guard: None,
        mcp_servers: Vec::new(),
        briefing: Briefing::default(),
    };
    let session = agent.open(options).await.unwrap().session;
    let prompt = Prompt { text: "oi".into(), ..Prompt::default() };
    let end = tokio::time::timeout(Duration::from_secs(10), session.prompt(prompt)).await;
    let Err(PromptError::Failed(reason)) = end.expect("the turn never ended") else {
        panic!("a dead agent cannot end a turn");
    };
    assert!(
        reason.contains("code 7") && reason.contains("falta memória"),
        "{reason}"
    );
    assert!(!agent.is_alive());

    // Someone else's process with another mark must survive.
    let mut other = std::process::Command::new("sleep")
        .arg("30")
        .env(process::MARKER, "outra IDE")
        .spawn()
        .unwrap();
    assert!(wait_port(port, true), "the server did not start");
    tokio::task::spawn_blocking(process::kill_all)
        .await
        .unwrap();
    assert!(wait_port(port, false), "the port is still taken");
    assert!(other.try_wait().unwrap().is_none());
    other.kill().unwrap();
    other.wait().unwrap();
}

#[tokio::test]
async fn an_agent_that_does_not_start_says_why() {
    let mut command = Command::new("sh");
    command.args(["-c", "echo 'versão antiga' >&2; exit 3"]);
    let error = Agent::start(command, &Plain)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("code 3") && error.contains("versão antiga"),
        "{error}"
    );
}
