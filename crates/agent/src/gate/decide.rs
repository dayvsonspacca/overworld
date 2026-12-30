//! The rules by kind of action.

use super::ground::{Change, Ground, worktree_is_ours};
use super::place::Machine;
use super::syntax::Dialect;
use super::{Decision, Scope, command};

/// What the agent is about to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Intent {
    /// Identifier of the tool call.
    pub call: Option<String>,
    /// Where relative paths start. The folder of the thread by default.
    pub folder: Option<String>,
    /// Folders where the agent may leave drafts, besides the temporary ones of the system.
    pub drafts: Vec<String>,
    pub action: Action,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Action {
    /// Changes nothing that matters.
    Free,
    /// Changes or creates a file.
    Write(String),
    Run(String, Dialect),
    /// Enters, creates or leaves a worktree, which is up to the IDE.
    ChangeWorktree,
    /// Up to the user. It completes "The agent is about to".
    Ask(String),
    #[default]
    Unreadable,
}

/// Changes nothing, but looks at the disk to follow links and to know the current branch.
#[must_use]
pub fn decide(intent: &Intent, scope: &Scope) -> Decision {
    decide_on(&Machine::current(), intent, scope)
}

pub(super) fn decide_on(machine: &Machine, intent: &Intent, scope: &Scope) -> Decision {
    let ground = Ground::new(machine, scope, &intent.drafts);
    let folder = intent.folder.as_ref().map_or_else(
        || ground.base().clone(),
        |folder| machine.place(folder, ground.base()),
    );
    match &intent.action {
        Action::Free => Decision::Allow,
        Action::Write(path) => ground.change(&machine.place(path, &folder), Change::Write),
        Action::Run(command, dialect) => command::judge(&ground, command, *dialect, &folder),
        Action::ChangeWorktree => worktree_is_ours(&ground),
        Action::Ask(what) => Decision::Ask(format!("The agent is about to {what}.")),
        Action::Unreadable => Decision::Deny(
            "The IDE did not understand this action and blocked it. Try another way, or tell the user what you need to do."
                .into(),
        ),
    }
}
