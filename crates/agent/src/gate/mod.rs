//! Decides what the agent may do without asking, and carries the decision to the agent.
//!
//! Before every action, the agent starts this same executable, which asks the running IDE through
//! a local socket ([`Gate`]). The adapter of the agent says what the action is ([`Intent`]). The rules are in [`decide`], and what they
//! prevent are mistakes: a script can always do what its command line does not show.

mod args;
mod command;
mod decide;
mod git;
mod ground;
mod hook;
mod hosting;
mod place;
mod powershell;
mod programs;
mod server;
mod syntax;
#[cfg(test)]
mod tests;
pub(crate) mod wire;

use std::path::PathBuf;

pub use decide::{Action, Intent, decide};
pub(crate) use hook::{Verdict, consult};
pub use server::{Gate, Handler, Reply, Request, Ticket};
pub use syntax::Dialect as Shell;
pub(crate) use wire::ANSWERED_WITHIN;

/// Where a thread works.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    /// The project's own checkout, which no thread changes.
    pub main_dir: PathBuf,
    pub worktree: Option<PathBuf>,
    /// The copies of the skills that its session has. Their scripts run as any command of the
    /// thread, and changing them is changing something outside the project.
    pub skills: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Why, and what to do instead, for the agent.
    Deny(String),
    /// What is about to happen, for the user.
    Ask(String),
    /// The first change of a thread that has no worktree yet.
    NeedsWorktree,
}

impl Decision {
    /// Of two parts of the same action, the stricter decides. Questions are joined.
    fn and(self, other: Self) -> Self {
        let strictness = |decision: &Self| match decision {
            Self::Allow => 0,
            Self::Ask(_) => 1,
            Self::NeedsWorktree => 2,
            Self::Deny(_) => 3,
        };
        match (self, other) {
            (Self::Ask(one), Self::Ask(other)) if !one.contains(&other) => {
                Self::Ask(format!("{one}\n{other}"))
            }
            (one, other) if strictness(&other) > strictness(&one) => other,
            (one, _) => one,
        }
    }
}
