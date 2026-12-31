//! The only contract between the interface and everything behind it.
//!
//! The interface sends [`Command`]s and applies the [`Event`]s that come back.
//! Commands never block; slow work answers later with an event.

use std::path::PathBuf;

use crate::model::{
    Delivery, FileDiff, FileEntry, Message, MessageId, Model, Project, ProjectId, Provider, QuestionId,
    Settings, Thread, ThreadId, Tool, WorktreeInfo,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Asks for `Settings`, `Threads` and `Projects`, in this order.
    Load,
    AddProject { path: PathBuf },
    /// Takes the project and its threads off the lists. Nothing is deleted: the folder, the
    /// worktrees and the conversations stay, and adding the folder again brings them back.
    /// Refused while one of its threads works or waits for the user. Answers with `Threads` and
    /// `Projects`.
    RemoveProject { project: ProjectId },
    NewThread { project: ProjectId, prompt: String },
    /// Asks for `Messages` and marks the thread as seen. Also looks again at its pull request.
    OpenThread { thread: ThreadId },
    /// Removes the worktree and its branch, then marks the thread closed. Without
    /// `discard_changes`, refused when that would lose work that is not on a remote or on `main`.
    /// Refused while the thread works. Answers with `ThreadChanged`.
    CloseThread { thread: ThreadId, discard_changes: bool },
    /// Answers with `ThreadChanged`. The worktree is created again when the agent changes code.
    ReopenThread { thread: ThreadId },
    /// Deletes the conversation and the worktree with its branch, losing what was not delivered.
    /// Refused while the thread works. Answers with `ThreadDeleted`.
    DeleteThread { thread: ThreadId },
    SendPrompt { thread: ThreadId, text: String, images: Vec<PathBuf> },
    Cancel { thread: ThreadId },
    Retry { thread: ThreadId },
    SetModel { thread: ThreadId, model: String },
    Answer { thread: ThreadId, question: QuestionId, answer: String },

    ListFiles { thread: ThreadId },
    ReadFile { thread: ThreadId, path: String },

    ListWorktrees,
    /// Answers with `Worktrees` at the end, after an `Error` if some could not be removed.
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

    /// Replaces the settings. Answers with `Settings`.
    ChangeSettings(Settings),

    /// The official sign-in of the provider, in the browser.
    SignIn(Provider),
    /// Installs the agent if needed and looks again whether it can be used. Never opens the browser.
    /// Both answer with `Agent`, even when nothing changed.
    CheckAgent(Provider),
    /// Puts the version last offered by `Update` in place of this program, for the next start.
    /// Answers with `Update`.
    InstallUpdate,
    /// Stops every process the IDE started. The exception to "never block": it
    /// returns once they are gone, so the app can exit right after.
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// `models` are those the agent offered the last time. Empty until the first session opens.
    /// Comes again when either changes.
    Settings { settings: Settings, models: Vec<Model> },
    Projects(Vec<Project>),
    Threads(Vec<Thread>),
    /// Created or changed.
    ThreadChanged(Thread),
    ThreadDeleted(ThreadId),
    Messages { thread: ThreadId, messages: Vec<Message> },
    /// Created or replaced, matched by id.
    MessageChanged { thread: ThreadId, message: Message },
    /// Text appended to an agent message.
    MessageDelta { thread: ThreadId, message: MessageId, text: String },
    Models { thread: ThreadId, available: Vec<Model> },

    /// The agent wants a tool on screen, with these files when it is the Explorer.
    OpenTool { thread: ThreadId, tool: Tool, files: Vec<String> },
    Files { thread: ThreadId, entries: Vec<FileEntry> },
    FileContent { thread: ThreadId, path: String, content: Result<String, String> },
    Worktrees { worktrees: Vec<WorktreeInfo>, unreadable: Vec<UnreadableProject> },
    /// Empty when nothing changed, which is not the same as a failure.
    Diff { thread: ThreadId, result: Result<Vec<FileDiff>, String> },
    Delivered { thread: ThreadId, result: Result<String, HandoffError> },
    Pushed { thread: ThreadId, result: Result<String, HandoffError> },
    RemoteBranches { project: ProjectId, branches: Vec<String> },

    Agent { provider: Provider, status: AgentStatus },
    /// A newer version of Overworld. Never comes for a build made from the source.
    Update(UpdateStatus),
    /// A failure that no other event carries, with the command it answers. `None` when it comes
    /// from something the user did not ask for, such as saving.
    Error { command: Option<Command>, message: String },
}

/// A project whose worktrees could not be listed, such as one in a drive that is not there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadableProject {
    pub project: ProjectId,
    pub reason: String,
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

/// Where a newer version is, from being released to waiting for a restart. `version` is like
/// `0.0.12`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Available { version: String },
    Installing { version: String },
    /// In place: it runs from the next start of the app.
    Installed { version: String },
}

pub trait Engine: Send + Sync {
    fn send(&self, command: Command);
}
