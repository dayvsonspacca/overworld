//! The engine as the interface sees it: commands in, events out. The repositories are real and
//! only the agent is fake.

mod fake;
mod ide;
mod world;

mod cancel;
mod delivery;
mod errors;
mod explorer;
mod lifecycle;
mod moving;
mod projects;
mod questions;
mod remote;
mod removal;
mod restart;
mod sessions;
mod settings;
mod turns;
mod worktrees;
