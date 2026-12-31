//! Git operations: worktrees, diffs, branches, merges and pushes.
//!
//! Everything here is synchronous and runs the `git` command.

mod base;
mod catch_up;
mod cleanup;
mod command;
mod deliver;
mod diff;
mod files;
mod note;
mod pull_request;
mod remote;
mod repo;
mod worktree;

pub use catch_up::catch_up;
pub use cleanup::{WorktreeStatus, dir_size};
pub use deliver::{MergeOutcome, commit_all};
pub use diff::diff;
pub use files::{list_files, read_file};
pub use note::{commit_message, commit_note};
pub use pull_request::{PullRequest, compose_url, open_pull_request, pull_request_state};
pub use remote::{PullOutcome, PushOutcome, pull, push};
pub use repo::{Repo, normalize_remote};
