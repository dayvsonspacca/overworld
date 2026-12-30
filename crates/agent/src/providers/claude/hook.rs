//! The process that the agent starts before each tool, and how it is told to.

use std::io::{Write, stdout};
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::Guard;
use crate::gate::{self, Verdict};

/// Settings that make every tool of the main agent and of its subagents go through the gate.
pub(super) fn settings(guard: &Guard) -> Value {
    json!({
        // Without a matcher, it is for all tools.
        "PreToolUse": [{
            "hooks": [{
                "type": "command",
                "command": guard.exe.to_string_lossy(),
                // Apart from the command, so that no shell reads them.
                "args": guard.args,
                // More than the hook itself waits, so that it can say what happened.
                "timeout": gate::ANSWERED_WITHIN.as_secs() + 30,
                "onFailure": "block",
            }],
        }],
    })
}

pub(in crate::providers) fn run_hook(args: impl IntoIterator<Item = String>) -> ExitCode {
    let (decision, reason) = match gate::consult(args) {
        Verdict::Allow => ("allow", None),
        Verdict::Deny(reason) => ("deny", Some(reason)),
        Verdict::Ask(reason) => ("ask", Some(reason)),
    };
    let mut answer = json!({
        "hookEventName": "PreToolUse",
        "permissionDecision": decision,
    });
    if let Some(reason) = reason {
        answer["permissionDecisionReason"] = reason.into();
    }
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
