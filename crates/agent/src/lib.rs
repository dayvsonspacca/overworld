//! Agent sessions over ACP, the Claude adapter and the gate.

pub mod adapter;
pub mod auth;
mod client;
mod form;
mod live;
pub mod process;
mod questions;
mod session;
mod tools;
mod updates;

pub use adapter::Adapter;
pub use client::Agent;
pub use session::{McpServer, Opened, Prompt, PromptError, Session, SessionOptions, StopReason};
pub use updates::Update;
