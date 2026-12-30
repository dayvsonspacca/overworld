//! What the IDE has to know about an agent beyond ACP. Each provider answers it in its own folder.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::{self as acp, Meta};
use overworld_core::model::ToolKind;
use serde_json::Value;

use crate::gate::{Intent, Ticket};

/// The defaults are what can be said of any ACP agent.
pub trait Adapter: Send + Sync {
    /// Whether the agent waits for the gate before every action, with what `opening` gives it. A
    /// session that needs the gate is refused otherwise.
    fn can_block(&self) -> bool {
        false
    }

    /// Goes with the request that opens or resumes a session. With a guard, it has to make every
    /// action of the agent and of its subagents go through the gate.
    fn opening(&self, _guard: Option<&Guard>, _briefing: &Briefing) -> Meta {
        Meta::new()
    }

    /// What a message starts with to use a skill of the briefing.
    fn skill_call(&self, name: &str) -> String {
        format!("/{name}")
    }

    /// What the agent told the gate that it is about to do.
    fn intent(&self, _input: &Value) -> Intent {
        Intent::default()
    }

    /// Value of the option `mode` in which the agent asks for permission before acting. A session
    /// that does not accept it is refused.
    fn asking_mode(&self) -> Option<&'static str> {
        None
    }

    /// Name of the tool, when it only comes in the metadata.
    fn tool_name<'a>(&self, _meta: Option<&'a Meta>) -> Option<&'a str> {
        None
    }

    fn act(&self, call: &acp::ToolCall) -> Act {
        Act::plain(call)
    }

    /// A better title than the one that came.
    fn title(&self, _call: &acp::ToolCall) -> Option<Cow<'static, str>> {
        None
    }

    /// What the metadata says about a call that was refused instead of running.
    fn refusal(&self, _meta: Option<&Meta>) -> Option<Refusal> {
        None
    }

    /// What a rule said, without what the agent puts around it.
    fn refusal_reason<'a>(&self, text: &'a str) -> &'a str {
        text
    }
}

/// What the IDE gives to a session, besides what the project has. It holds also for a conversation
/// that is resumed, in place of what it had before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Briefing {
    /// A folder with only `skills/NAME/SKILL.md` and their supporting files.
    pub skills: Option<PathBuf>,
}

/// How the agent reaches the gate: by starting `exe` with `args`.
pub struct Guard {
    pub exe: PathBuf,
    pub args: Vec<String>,
}

impl Guard {
    pub fn new(exe: &Path, ticket: &Ticket) -> Self {
        Self {
            exe: exe.into(),
            args: ticket.args("hook"),
        }
    }
}

/// What a tool call does, to show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Read { path: Option<String> },
    Edit { path: Option<String> },
    Run { command: Option<String>, description: Option<String> },
    Search,
    Web,
    OpenPage { address: Option<String> },
    SearchWeb { query: Option<String> },
    StartPlan { plan: Option<String> },
    /// It already arrives as a question.
    AskUser,
    Other,
}

impl Act {
    /// From what ACP itself says.
    pub fn plain(call: &acp::ToolCall) -> Self {
        let path = || {
            let location = call.locations.first()?;
            Some(location.path.to_string_lossy().into_owned())
        };
        match call.kind {
            acp::ToolKind::Read => Self::Read { path: path() },
            acp::ToolKind::Edit | acp::ToolKind::Delete | acp::ToolKind::Move => {
                Self::Edit { path: path() }
            }
            acp::ToolKind::Execute => Self::Run {
                command: input(call, "command"),
                description: input(call, "description"),
            },
            acp::ToolKind::Search => Self::Search,
            acp::ToolKind::Fetch => Self::Web,
            _ => Self::Other,
        }
    }

    pub(crate) fn kind(&self) -> ToolKind {
        match self {
            Self::Read { .. } => ToolKind::Read,
            Self::Edit { .. } => ToolKind::Edit,
            Self::Run { .. } => ToolKind::Command,
            Self::Search => ToolKind::Search,
            Self::Web | Self::OpenPage { .. } | Self::SearchWeb { .. } => ToolKind::Web,
            Self::StartPlan { .. } | Self::AskUser | Self::Other => ToolKind::Other,
        }
    }
}

pub(crate) fn input(call: &acp::ToolCall, key: &str) -> Option<String> {
    Some(call.raw_input.as_ref()?.get(key)?.as_str()?.to_owned())
}

/// Why a failed call did not simply run and fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    User,
    /// By a rule or hook, which says why.
    Rule,
    /// The user stopped the turn.
    Stopped,
}
