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
        None => refuse("A IDE chamou o portão de um jeito errado, e a ação foi bloqueada."),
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
        return refuse("A IDE não recebeu a ação inteira, e a bloqueou.");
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
            "A IDE não está mais acompanhando esta conversa, e por segurança a ação foi \
             bloqueada. Pare e avise o usuário."
        }
        Failure::Silent => {
            "A IDE parou de responder, e por segurança a ação foi bloqueada. Pare e avise o \
             usuário."
        }
        Failure::TooSlow => {
            "A IDE demorou demais para decidir, e por segurança a ação foi bloqueada. Tente mais \
             uma vez e, se falhar, avise o usuário."
        }
        Failure::Malformed => {
            "A IDE deu uma resposta que não faz sentido, e por segurança a ação foi bloqueada. \
             Pare e avise o usuário."
        }
        Failure::TooLarge => {
            "Esta ação é grande demais para a IDE conferir. Divida-a em partes menores."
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
