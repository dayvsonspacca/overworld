//! The gate with real sockets, and with the hook as the process that the agent starts.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use overworld_agent::gate::{Action, Decision, Gate, Handler, Reply, Request, Ticket};
use overworld_agent::mcp::mcp_server;
use overworld_agent::{Adapter, Briefing, Guard, providers};
use overworld_core::model::Provider;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;

/// An example that also acts as the executable of the IDE.
fn executable() -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let name = format!("gated{}", std::env::consts::EXE_SUFFIX);
    let mut examples = test.ancestors().map(|folder| folder.join("examples"));
    let found = examples.find(|folder| folder.join(&name).exists());
    found.expect("build the examples first").join(name)
}

fn adapter() -> &'static dyn Adapter {
    providers::adapter(Provider::Claude)
}

/// The settings that a session is opened with.
fn hook_settings(ticket: &Ticket) -> Value {
    let guard = Guard::new(&executable(), ticket);
    adapter().opening(Some(&guard), &Briefing::default())["claudeCode"]["options"]["settings"].clone()
}

/// Answers with what the command says.
fn handler() -> Handler {
    Arc::new(|request| {
        Box::pin(async move {
            match request {
                Request::OpenFiles(paths) => Reply::Text(format!("abri {}", paths.join(" e "))),
                Request::Act(intent) => match command(&intent.action) {
                    Some("allow") => Reply::Decision(Decision::Allow),
                    Some("deny") => Reply::Decision(Decision::Deny("Não: \"é\" \n assim".into())),
                    Some("ask") => Reply::Decision(Decision::Ask("Vai enviar.".into())),
                    Some("worktree") => Reply::Decision(Decision::NeedsWorktree),
                    Some("text") => Reply::Text("não é decisão".into()),
                    Some("panic") => panic!("on purpose"),
                    Some("slow") => {
                        // More than the hook waits for the confirmation.
                        tokio::time::sleep(Duration::from_millis(3500)).await;
                        Reply::Decision(Decision::Allow)
                    }
                    other => panic!("unexpected: {other:?}"),
                },
            }
        })
    })
}

fn command(action: &Action) -> Option<&str> {
    match action {
        Action::Run(command, _) => Some(command),
        _ => None,
    }
}

/// Runs the hook as the agent does, from the settings.
fn hook(settings: &Value, input: &str) -> (String, String) {
    let hook = &settings["hooks"]["PreToolUse"][0]["hooks"][0];
    let args = hook["args"].as_array().unwrap().iter();
    let mut child = Command::new(hook["command"].as_str().unwrap())
        .args(args.map(|arg| arg.as_str().unwrap()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    let output = &output["hookSpecificOutput"];
    assert_eq!(output["hookEventName"], "PreToolUse");
    let text = |key: &str| output[key].as_str().unwrap_or_default().to_owned();
    (text("permissionDecision"), text("permissionDecisionReason"))
}

fn wanting(reply: &str) -> String {
    json!({ "tool_name": "Bash", "tool_input": { "command": reply } }).to_string()
}

async fn ask(ticket: &Ticket, reply: &str) -> (String, String) {
    let settings = hook_settings(ticket);
    let input = wanting(reply);
    spawn_blocking(move || hook(&settings, &input))
        .await
        .unwrap()
}

/// A gate whose IDE does what `serve` does with the connection.
fn broken(serve: impl FnOnce(TcpStream) + Send + 'static) -> Value {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || serve(listener.accept().unwrap().0));
    let args = json!(["hook", "--port", port.to_string(), "--token", "x"]);
    json!({ "hooks": { "PreToolUse": [{ "hooks": [{ "command": executable(), "args": args }] }] } })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_decision_reaches_the_agent() {
    let gate = Gate::start().unwrap();
    let ticket = gate.register(adapter(), handler());
    assert_eq!(ask(&ticket, "allow").await.0, "allow");
    assert_eq!(
        ask(&ticket, "deny").await,
        ("deny".into(), "Não: \"é\" \n assim".into())
    );
    assert_eq!(
        ask(&ticket, "ask").await,
        ("ask".into(), "Vai enviar.".into())
    );
    for reply in ["worktree", "text", "panic"] {
        let (decision, reason) = ask(&ticket, reply).await;
        assert_eq!(decision, "deny", "{reply}");
        assert!(!reason.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_thread_has_its_own_token() {
    let gate = Gate::start().unwrap();
    let (one, other) = (gate.register(adapter(), handler()), gate.register(adapter(), handler()));
    assert_ne!(one.token, other.token);
    let settings = hook_settings(&one);
    drop(one);
    let input = wanting("allow");
    let refused = spawn_blocking(move || hook(&settings, &input))
        .await
        .unwrap();
    assert_eq!(refused.0, "deny");
    assert_eq!(ask(&other, "allow").await.0, "allow");

    let settings = hook_settings(&other);
    drop(gate);
    let input = wanting("allow");
    let refused = spawn_blocking(move || hook(&settings, &input))
        .await
        .unwrap();
    assert_eq!(refused.0, "deny");
}

#[tokio::test(flavor = "multi_thread")]
async fn waits_for_a_decision_once_it_was_received() {
    let gate = Gate::start().unwrap();
    let ticket = gate.register(adapter(), handler());
    let slow = ask(&ticket, "slow");
    let start = Instant::now();
    let fast = async {
        let fast = ask(&ticket, "allow").await;
        (fast, start.elapsed())
    };
    let (slow, (fast, elapsed)) = tokio::join!(slow, fast);
    assert_eq!((&*slow.0, &*fast.0), ("allow", "allow"));
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn clients_that_say_nothing_do_not_hold_the_others() {
    let gate = Gate::start().unwrap();
    let ticket = gate.register(adapter(), handler());
    let mut idle = Vec::new();
    for start in ["", "overworld-1 tool", "GET / HTTP/1.1\r\n\r\n"] {
        for _ in 0..20 {
            let mut stream = TcpStream::connect(("127.0.0.1", ticket.port)).unwrap();
            stream.write_all(start.as_bytes()).unwrap();
            idle.push(stream);
        }
    }
    let mut huge = TcpStream::connect(("127.0.0.1", ticket.port)).unwrap();
    writeln!(huge, "overworld-1 tool {} 99999999999", ticket.token).unwrap();
    huge.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert!(matches!(huge.read(&mut [0; 8]), Ok(0) | Err(_)));
    assert_eq!(ask(&ticket, "allow").await.0, "allow");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_file_goes_through() {
    let gate = Gate::start().unwrap();
    let ticket = gate.register(adapter(), handler());
    let settings = hook_settings(&ticket);
    let large = |size| {
        json!({ "tool_name": "Bash", "tool_input": { "command": "allow", "content": "é".repeat(size) } }).to_string()
    };
    let (fits, too_large) = spawn_blocking(move || {
        (
            hook(&settings, &large(5_000_000)),
            hook(&settings, &large(17_000_000)),
        )
    })
    .await
    .unwrap();
    assert_eq!(fits.0, "allow");
    assert_eq!(too_large.0, "deny");
    assert!(too_large.1.contains("too large"));
}

#[test]
fn without_a_healthy_ide_the_action_is_blocked() {
    let closed = broken(drop);
    let answers = |answer: &'static str| {
        broken(move |mut stream| {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            stream.write_all(answer.as_bytes()).unwrap();
            thread::sleep(Duration::from_millis(200));
        })
    };
    for settings in [
        closed,
        answers("lixo\n"),
        answers("received\n"),
        answers("received\nlixo\n"),
        answers("received\n{\"decision\":\"talvez\"}\n"),
        answers("received\n{\"decision\":\"ask\"}\n"),
    ] {
        assert_eq!(hook(&settings, &wanting("allow")).0, "deny");
    }

    let mut nobody = broken(drop);
    nobody["hooks"]["PreToolUse"][0]["hooks"][0]["args"][2] = "1".into();
    assert_eq!(hook(&nobody, "{}").0, "deny");
    nobody["hooks"]["PreToolUse"][0]["hooks"][0]["args"] = json!(["hook"]);
    assert_eq!(hook(&nobody, "{}").0, "deny");
}

#[test]
fn a_frozen_ide_blocks_after_three_seconds() {
    let frozen = broken(|stream| {
        thread::sleep(Duration::from_secs(10));
        drop(stream);
    });
    let start = Instant::now();
    let (decision, reason) = hook(&frozen, &wanting("allow"));
    let elapsed = start.elapsed();
    assert_eq!(decision, "deny");
    assert!(reason.contains("stopped responding"));
    assert!(elapsed >= Duration::from_secs(3) && elapsed < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_opens_files() {
    let gate = Gate::start().unwrap();
    let ticket = gate.register(adapter(), handler());
    let server = mcp_server(&executable(), &ticket);
    assert_eq!(server.name, "overworld");
    let answers = spawn_blocking(move || {
        let mut child = Command::new(server.command)
            .args(server.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for message in [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "2025-06-18" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": { "name": "open_files", "arguments": { "paths": ["a", "b"] } } }),
        ] {
            writeln!(stdin, "{message}").unwrap();
        }
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    })
    .await
    .unwrap();
    let last: Value = serde_json::from_str(answers.lines().last().unwrap()).unwrap();
    assert_eq!(last["result"]["content"][0]["text"], "abri a e b");
}

/// Prints what the gate adds to each action: `cargo test -- --ignored --nocapture delay`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement"]
async fn delay() {
    let gate = Gate::start().unwrap();
    let ticket = gate.register(adapter(), handler());
    let settings = hook_settings(&ticket);
    spawn_blocking(move || {
        let mut times: Vec<_> = (0..20)
            .map(|_| {
                let start = Instant::now();
                assert_eq!(hook(&settings, &wanting("allow")).0, "allow");
                start.elapsed()
            })
            .collect();
        times.sort();
        println!(
            "median {:?}, worst {:?}, all {times:?}",
            times[times.len() / 2],
            times[times.len() - 1]
        );
    })
    .await
    .unwrap();
}
