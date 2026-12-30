//! One module per screen. Each has a `Ui` struct with the state only it uses, `view`, and
//! `on_event`, which sees every event before the shared state changes.

pub mod chat;
pub mod connections;
pub mod explorer;
pub mod first_use;
pub mod home;
pub mod library;
pub mod new_thread;
pub mod review;
pub mod settings;
pub mod shell;
pub mod worktree;
