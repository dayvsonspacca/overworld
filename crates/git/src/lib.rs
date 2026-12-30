//! Git operations: worktrees, diffs, branches, merges and pushes.
//!
//! Everything here is synchronous and runs the `git` command.

mod base;
mod command;
mod diff;
mod files;
mod repo;
mod worktree;

pub use diff::diff;
pub use files::{list_files, read_file};
pub use repo::{Repo, normalize_remote};
