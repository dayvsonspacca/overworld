//! The side of the gate in the process that the agent starts before an action.

use std::io::{Read, stdin};

use serde_json::Value;

use super::wire::{Address, Failure, MAX_BODY, TOOL};

/// What to tell the agent, which acts only with `Allow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    Deny(String),
    /// Whether the user wants it, and why they are asked.
    Ask(String),
}

/// Asks the IDE about the action described in the standard input. Whatever goes wrong is a
/// refusal. Uses no threads nor runtime, to start fast.
pub(crate) fn consult(args: impl IntoIterator<Item = String>) -> Verdict {
    let Some(address) = Address::parse(args) else {
        return refuse("The IDE called the gate the wrong way, and the action was blocked.");
    };
    let mut input = Vec::new();
    let limit = MAX_BODY as u64 + 1;
    if stdin().lock().take(limit).read_to_end(&mut input).is_err() {
        return refuse("The IDE did not receive the whole action, and blocked it.");
    }
    match address.ask(TOOL, &input) {
        Ok(answer) => verdict(&answer),
        Err(failure) => refuse(explain(failure)),
    }
}

fn verdict(answer: &Value) -> Verdict {
    let decision = answer.get("decision").and_then(Value::as_str);
    let reason = answer.get("reason").and_then(Value::as_str);
    match (decision, reason) {
        (Some("allow"), _) => Verdict::Allow,
        (Some("deny"), Some(reason)) => Verdict::Deny(reason.into()),
        (Some("ask"), Some(reason)) => Verdict::Ask(reason.into()),
        _ => refuse(explain(Failure::Malformed)),
    }
}

fn refuse(reason: &str) -> Verdict {
    Verdict::Deny(reason.into())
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
