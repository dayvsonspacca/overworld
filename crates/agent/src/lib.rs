//! Agent sessions over ACP, what is particular to each provider, and the gate.

mod adapter;
mod client;
mod form;
pub mod gate;
pub mod install;
mod live;
pub mod mcp;
pub mod process;
mod prompt;
pub mod providers;
mod questions;
mod session;
mod tools;
mod updates;

pub use adapter::{Act, Adapter, Briefing, Guard, Refusal};
pub use client::Agent;
pub use prompt::Prompt;
pub use session::{McpServer, Opened, PromptError, Session, SessionOptions, StopReason};
pub use updates::Update;
