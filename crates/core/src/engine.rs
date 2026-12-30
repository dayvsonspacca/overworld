//! The only contract between the interface and everything behind it.
//!
//! The interface sends [`Command`]s and applies the [`Event`]s that come back.
//! Commands never block; slow work answers later with an event.

use std::path::PathBuf;

use crate::model::{
    Delivery, FileDiff, FileEntry, Message, MessageId, Project, ProjectId, QuestionId, Thread,
    ThreadId, Tool, WorktreeInfo,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Asks for `Projects` and `Threads`.
    Load,
    AddProject { path: PathBuf },
    NewThread { project: ProjectId, prompt: String },
    /// Asks for `Messages` and marks the thread as seen.
    OpenThread { thread: ThreadId },
    SendPrompt { thread: ThreadId, text: String, images: Vec<PathBuf> },
    Cancel { thread: ThreadId },
    Retry { thread: ThreadId },
    SetModel { thread: ThreadId, model: String },
    Answer { thread: ThreadId, question: QuestionId, answer: String },

    ListFiles { thread: ThreadId },
    ReadFile { thread: ThreadId, path: String },

    ListWorktrees,
    RemoveWorktrees { paths: Vec<PathBuf>, discard_changes: bool },

    LoadDiff { thread: ThreadId },
    CommentLine { thread: ThreadId, path: String, line: u32, text: String },
    Deliver { thread: ThreadId, how: Delivery, message: String },
    Push { thread: ThreadId },
    /// Merges the remote copy of the thread's branch into its worktree, after a
    /// push was refused because both machines changed it. Answers with `Pushed`.
    PullBranch { thread: ThreadId },
    /// Sends the local `main` after a direct merge. Answers with `Pushed`.
    PushMain { thread: ThreadId },
    ListRemoteBranches { project: ProjectId },
    ContinueBranch { project: ProjectId, branch: String },

    /// Official Anthropic sign-in.
    SignIn,
    /// Stops every process the IDE started. The exception to "never block": it
    /// returns once they are gone, so the app can exit right after.
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Projects(Vec<Project>),
    Threads(Vec<Thread>),
    /// Created or changed.
    ThreadChanged(Thread),
    Messages { thread: ThreadId, messages: Vec<Message> },
    /// Created or replaced, matched by id.
    MessageChanged { thread: ThreadId, message: Message },
    /// Text appended to an agent message.
    MessageDelta { thread: ThreadId, message: MessageId, text: String },
    Models { thread: ThreadId, available: Vec<String> },

    /// The agent wants a tool on screen, with these files when it is the Explorer.
    OpenTool { thread: ThreadId, tool: Tool, files: Vec<String> },
    Files { thread: ThreadId, entries: Vec<FileEntry> },
    FileContent { thread: ThreadId, path: String, content: Result<String, String> },
    Worktrees(Vec<WorktreeInfo>),
    Diff { thread: ThreadId, files: Vec<FileDiff> },
    Delivered { thread: ThreadId, result: Result<String, HandoffError> },
    Pushed { thread: ThreadId, result: Result<String, HandoffError> },
    RemoteBranches { project: ProjectId, branches: Vec<String> },

    Agent(AgentStatus),
    /// Something failed outside any thread.
    Error(String),
}

/// Why a thread could not be delivered or pushed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffError {
    /// What the interface can offer next. Never infer it from `message`.
    pub kind: HandoffErrorKind,
    /// Shown to the user as is.
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandoffErrorKind {
    /// The agent can be asked to resolve it.
    Conflict,
    /// The branch changed on both computers; the remote changes can be pulled.
    Diverged,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentStatus {
    Downloading { percent: u8 },
    SignedOut,
    Ready,
    Unavailable(String),
}

pub trait Engine: Send + Sync {
    fn send(&self, command: Command);
}
