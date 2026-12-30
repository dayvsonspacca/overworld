//! The process that Claude Code starts before each tool.

use std::io::{Read, Write, stdin, stdout};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use super::server::Ticket;
use super::wire::{ANSWERED_WITHIN, Address, Failure, MAX_BODY, TOOL};

/// Settings of Claude Code, for `claude_options.settings`, that make every tool of the main agent
/// and of its subagents go through the gate. `exe` is called as `exe hook --port N --token T`.
pub fn hook_settings(exe: &Path, ticket: &Ticket) -> Value {
    json!({
        // The settings of a project could turn ours off.
        "disableAllHooks": false,
        "hooks": {
            // Without a matcher, it is for all tools.
            "PreToolUse": [{
                "hooks": [{
                    "type": "command",
                    "command": exe.to_string_lossy(),
                    // Apart from the command, so that no shell reads them.
                    "args": ticket.args("hook"),
                    // More than the hook itself waits, so that it can say what happened.
                    "timeout": ANSWERED_WITHIN.as_secs() + 30,
                    "onFailure": "block",
                }],
            }],
        },
    })
}

/// Runs the hook, with the arguments that come after `hook`. Uses no threads nor runtime, to
/// start fast: call it before anything else in `main`.
pub fn run_hook(args: impl IntoIterator<Item = String>) -> ExitCode {
    let answer = match Address::parse(args) {
        Some(address) => consult(&address),
        None => refuse("The IDE called the gate the wrong way, and the action was blocked."),
    };
    let output = json!({ "hookSpecificOutput": answer }).to_string();
    let mut stdout = stdout().lock();
    match stdout
        .write_all(output.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        // Also blocks.
        Err(_) => ExitCode::from(2),
    }
}

fn consult(address: &Address) -> Value {
    let mut input = Vec::new();
    let limit = MAX_BODY as u64 + 1;
    if stdin().lock().take(limit).read_to_end(&mut input).is_err() {
        return refuse("The IDE did not receive the whole action, and blocked it.");
    }
    match address.ask(TOOL, &input) {
        Ok(answer) => translate(&answer),
        Err(failure) => refuse(explain(failure)),
    }
}

fn translate(answer: &Value) -> Value {
    let decision = answer.get("decision").and_then(Value::as_str);
    let reason = answer.get("reason").and_then(Value::as_str);
    match (decision, reason) {
        (Some("allow"), _) => output("allow", ""),
        (Some(decision @ ("deny" | "ask")), Some(reason)) => output(decision, reason),
        _ => refuse(explain(Failure::Malformed)),
    }
}

fn explain(failure: Failure) -> &'static str {
    match failure {
        Failure::Refused => {
            "The IDE no longer follows this conversation, and the action was blocked for safety. Stop and tell the user."
        }
        Failure::Silent => {
            "The IDE stopped responding, and the action was blocked for safety. Stop and tell the user."
        }
        Failure::TooSlow => {
            "The IDE took too long to decide, and the action was blocked for safety. Try once more and, if it fails, tell the user."
        }
        Failure::Malformed => {
            "The IDE gave an answer that makes no sense, and the action was blocked for safety. Stop and tell the user."
        }
        Failure::TooLarge => {
            "This action is too large for the IDE to check. Split it into smaller parts."
        }
    }
}

fn refuse(reason: &str) -> Value {
    output("deny", reason)
}

fn output(decision: &str, reason: &str) -> Value {
    let mut output = json!({
        "hookEventName": "PreToolUse",
        "permissionDecision": decision,
    });
    if !reason.is_empty() {
        output["permissionDecisionReason"] = reason.into();
    }
    output
}
