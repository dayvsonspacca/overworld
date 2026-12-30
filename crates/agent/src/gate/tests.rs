//! What the gate decides, as tables of action and answer.

mod disk;
mod files;
mod git;
mod shell;
mod windows;

use overworld_core::model::Provider;
use serde_json::{Value, json};

use super::place::{Machine, System};
use super::{Decision, Scope, decide};
use crate::providers;

const MAIN: &str = "/home/ana/loja";
const WORKTREE: &str = "/home/ana/.local/share/overworld/loja/t1";
const SKILLS: &str = "/home/ana/.local/share/overworld/sessions/t1/skill";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Allow,
    Deny,
    Ask,
    Move,
}
use Answer::{Allow, Ask, Deny, Move};

fn answer(decision: &Decision) -> Answer {
    match decision {
        Decision::Allow => Allow,
        Decision::Deny(reason) => {
            assert!(!reason.is_empty());
            Deny
        }
        Decision::Ask(reason) => {
            assert!(reason.starts_with("The agent is about to "), "{reason}");
            Ask
        }
        Decision::NeedsWorktree => Move,
    }
}

fn linux() -> Machine {
    Machine::pretend(System::Unix, "/home/ana", &["/tmp"])
}

fn with_worktree() -> Scope {
    Scope { main_dir: MAIN.into(), worktree: Some(WORKTREE.into()), skills: Some(SKILLS.into()) }
}

fn without_worktree() -> Scope {
    Scope { main_dir: MAIN.into(), worktree: None, skills: Some(SKILLS.into()) }
}

/// From what the agent sends to what is decided.
fn decide_on(machine: &Machine, input: &Value, scope: &Scope) -> Decision {
    let intent = providers::adapter(Provider::default()).intent(input);
    decide::decide_on(machine, &intent, scope)
}

fn call(tool: &str, input: Value, cwd: &str) -> Value {
    json!({ "tool_name": tool, "tool_input": input, "cwd": cwd })
}

fn bash(command: &str, scope: &Scope) -> Decision {
    let cwd = scope.worktree.as_ref().unwrap_or(&scope.main_dir);
    let input = call(
        "Bash",
        json!({ "command": command }),
        &cwd.to_string_lossy(),
    );
    decide_on(&linux(), &input, scope)
}

/// Checks every row before failing, to see all that is wrong at once.
fn table<'a>(rows: impl IntoIterator<Item = (&'a str, Answer)>, decide: impl Fn(&str) -> Decision) {
    let wrong: Vec<_> = rows
        .into_iter()
        .filter_map(|(row, expected)| {
            let decision = decide(row);
            (answer(&decision) != expected)
                .then(|| format!("{row}\n    expected {expected:?}, got {decision:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn in_worktree<'a>(rows: impl IntoIterator<Item = (&'a str, Answer)>) {
    table(rows, |command| bash(command, &with_worktree()));
}

fn in_main<'a>(rows: impl IntoIterator<Item = (&'a str, Answer)>) {
    table(rows, |command| bash(command, &without_worktree()));
}

fn reason(decision: Decision) -> String {
    match decision {
        Decision::Deny(reason) | Decision::Ask(reason) => reason,
        other => panic!("{other:?} has no reason"),
    }
}
