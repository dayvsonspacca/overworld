//! Agent sessions over ACP, the Claude adapter and the gate.

pub mod adapter;
pub mod auth;
mod client;
mod form;
pub mod gate;
mod live;
pub mod mcp;
pub mod process;
mod prompt;
mod questions;
mod session;
mod tools;
mod updates;

pub use adapter::Adapter;
pub use client::Agent;
pub use prompt::Prompt;
pub use session::{McpServer, Opened, PromptError, Session, SessionOptions, StopReason};
pub use updates::Update;
