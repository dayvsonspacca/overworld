//! Types shared by the engine and the interface.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Milliseconds since the Unix epoch, UTC.
pub type Timestamp = i64;

macro_rules! id {
    ($name:ident) => {
        /// Unique across machines, so records can be synced later.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub Uuid);

        impl $name {
            #[must_use]
            #[allow(clippy::new_without_default)]
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }
        }
    };
}

/// A coding agent that Overworld can connect to.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum Provider {
    #[default]
    Claude,
}

impl Provider {
    pub const ALL: &[Self] = &[Self::Claude];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
        }
    }
}

id!(ProjectId);
id!(ThreadId);
id!(MessageId);
id!(QuestionId);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    /// Identifies the project across machines. `None` keeps it local.
    pub remote: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: ThreadId,
    pub project: ProjectId,
    /// Set for threads delegated to a dragged agent.
    pub parent: Option<ThreadId>,
    pub title: String,
    pub state: ThreadState,
    pub model: Option<String>,
    /// Created when the thread first changes code.
    pub worktree: Option<Worktree>,
    /// Last activity from the user or the agent.
    pub updated_at: Timestamp,
    pub usage: Option<Usage>,
    /// The last one opened from this thread.
    pub pull_request: Option<PullRequestLink>,
    /// Closed threads leave the lists but keep their conversation, and can be reopened.
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestLink {
    pub url: String,
    pub state: PullRequestState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestState {
    Open,
    Merged,
    /// Closed without merging.
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadState {
    Working,
    /// The agent asked something or needs approval.
    WaitingForUser,
    /// The turn ended and the user has not seen it yet.
    Finished,
    Idle,
    Failed(String),
}

/// A model the agent offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    /// What `Thread::model` and `Settings::default_model` hold. Never shown when there is a name.
    pub id: String,
    pub name: String,
}

/// What the user chose for the whole app, on this machine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The model of new threads. `None` leaves the choice to the agent.
    pub default_model: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub context_used: u64,
    pub context_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub at: Timestamp,
    pub body: MessageBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageBody {
    User { text: String },
    /// Markdown. Grows while the agent is writing.
    Agent { text: String },
    Tool(ToolCall),
    Question(Question),
    /// The IDE speaking, such as "worktree created".
    Notice { text: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    /// Identifier given by the agent, used to patch the call in place.
    pub key: String,
    pub kind: ToolKind,
    pub title: String,
    pub state: ToolState,
    /// Command output, diff or any other detail, as plain text.
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolKind {
    Read,
    Edit,
    Command,
    Search,
    Web,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolState {
    Running,
    Done,
    Failed,
    /// Refused by the gate.
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: QuestionId,
    pub text: String,
    pub options: Vec<QuestionOption>,
    /// Whether the user may type an answer instead of picking one.
    pub free_text: bool,
    pub answer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    pub key: String,
    pub label: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: String,
    /// Commit the branch started from.
    pub base: String,
}

/// A row of the Worktree tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub project: ProjectId,
    /// `None` for worktrees created outside the IDE.
    pub thread: Option<ThreadId>,
    pub worktree: Worktree,
    pub size_bytes: u64,
    pub uncommitted_files: usize,
    pub unpushed_commits: usize,
    pub cleanup: Option<CleanupReason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupReason {
    Merged,
    Abandoned { days: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    /// Relative to the root of the project or worktree, with `/` separators.
    pub path: String,
    pub is_dir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    /// Empty for a new file.
    pub before: String,
    /// Empty for a deleted file.
    pub after: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    PullRequest,
    /// Squashes the thread into one commit on the local `main`.
    Merge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Explorer,
    Worktree,
    Review,
}
