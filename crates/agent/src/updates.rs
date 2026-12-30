//! What a session tells the rest of the IDE, translated from ACP.

use std::collections::HashMap;

use agent_client_protocol::v1::schema::{
    self as acp, ContentBlock, SessionConfigKind, SessionConfigOption, SessionConfigSelectOptions,
    SessionUpdate, ToolCallStatus,
};
use overworld_core::model::{Question, ToolCall, Usage};
use tokio::sync::mpsc::UnboundedSender;

use crate::tools::{self, Refusal};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// To append to what the agent already said.
    Text(String),
    /// The whole call, new or changed. `ToolCall::key` says which.
    Tool(ToolCall),
    Question(Question),
    Models {
        current: Option<String>,
        available: Vec<String>,
    },
    Usage(Usage),
    Title(String),
}

/// Keeps what is needed to turn patches into whole updates.
pub(crate) struct Translator {
    out: UnboundedSender<Update>,
    /// Message of the last text in this turn. The inner `None` is a text without identifier.
    message: Option<Option<acp::MessageId>>,
    tools: HashMap<acp::ToolCallId, Call>,
    models: Option<Update>,
    usage: Option<Usage>,
    turns: usize,
    /// The user stopped the turn, so a call that fails now was not refused.
    stopping: bool,
}

struct Call {
    call: acp::ToolCall,
    refusal: Option<Refusal>,
    sent: Option<ToolCall>,
}

impl Translator {
    pub(crate) fn new(out: UnboundedSender<Update>) -> Self {
        Self {
            out,
            message: None,
            tools: HashMap::new(),
            models: None,
            usage: None,
            turns: 0,
            stopping: false,
        }
    }

    /// The receiver may be gone, when nobody wants the rest of the conversation.
    pub(crate) fn send(&self, update: Update) {
        let _ = self.out.send(update);
    }

    pub(crate) fn begin_turn(&mut self) {
        self.turns += 1;
        self.message = None;
        self.stopping = false;
        // Finished calls still change until the turn ends. Unfinished ones may be in background.
        self.tools.retain(|_, tool| {
            !matches!(
                tool.call.status,
                ToolCallStatus::Completed | ToolCallStatus::Failed
            )
        });
    }

    pub(crate) fn stop_turn(&mut self) {
        self.stopping = self.turns > 0;
    }

    pub(crate) fn end_turn(&mut self) {
        self.turns -= 1;
        self.stopping &= self.turns > 0;
    }

    pub(crate) fn stopping(&self) -> bool {
        self.stopping
    }

    pub(crate) fn update(&mut self, update: SessionUpdate) {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => {
                if let ContentBlock::Text(text) = chunk.content
                    && !text.text.is_empty()
                {
                    let id = Some(chunk.message_id);
                    let separator = if self.message.is_some() && self.message != id {
                        "\n\n"
                    } else {
                        ""
                    };
                    self.message = id;
                    self.send(Update::Text(format!("{separator}{}", text.text)));
                }
            }
            SessionUpdate::ToolCall(call) => {
                let refusal = tools::refusal(call.meta.as_ref());
                let id = call.tool_call_id.clone();
                let sent = self.tools.remove(&id).and_then(|tool| tool.sent);
                self.tools.insert(
                    id.clone(),
                    Call {
                        call,
                        refusal,
                        sent,
                    },
                );
                self.tool(&id);
            }
            SessionUpdate::ToolCallUpdate(update) => {
                let id = update.tool_call_id;
                let refusal = tools::refusal(update.meta.as_ref());
                let tool = self.tools.entry(id.clone()).or_insert_with(|| Call {
                    call: acp::ToolCall::new(id.clone(), ""),
                    refusal: None,
                    sent: None,
                });
                tool.call.update(update.fields);
                tool.refusal = refusal.or(tool.refusal);
                if tool.call.name.is_none() {
                    tool.call.name = tools::name(update.meta.as_ref()).map(Into::into);
                }
                self.tool(&id);
            }
            SessionUpdate::ConfigOptionUpdate(update) => self.config(&update.config_options),
            SessionUpdate::UsageUpdate(usage) => {
                let usage = Usage {
                    context_used: usage.used,
                    context_size: usage.size,
                };
                if self.usage.replace(usage) != Some(usage) {
                    self.send(Update::Usage(usage));
                }
            }
            SessionUpdate::SessionInfoUpdate(info) => {
                if let Some(title) = info.title.take() {
                    self.send(Update::Title(title));
                }
            }
            // Thoughts, plans, commands and what does not exist yet.
            _ => {}
        }
    }

    fn tool(&mut self, id: &acp::ToolCallId) {
        let Some(tool) = self.tools.get_mut(id) else {
            return;
        };
        // It already arrives as a `Question`.
        if tool.call.name.as_deref() == Some("AskUserQuestion") {
            return;
        }
        // Claude Code reports as refused by the user a command that the interruption killed.
        let refusal = match tool.refusal {
            Some(Refusal::Rule) => Some(Refusal::Rule),
            _ if self.stopping => Some(Refusal::Stopped),
            other => other,
        };
        let next = tools::translate(&tool.call, refusal);
        if tool.sent.as_ref() != Some(&next) {
            tool.sent = Some(next.clone());
            self.send(Update::Tool(next));
        }
    }

    pub(crate) fn config(&mut self, options: &[SessionConfigOption]) {
        let Some((current, available)) = select(options, MODEL) else {
            return;
        };
        let models = Update::Models {
            current: Some(current),
            available,
        };
        if self.models.as_ref() != Some(&models) {
            self.models = Some(models.clone());
            self.send(models);
        }
    }
}

/// Identifiers of the adapter's session options.
pub(crate) const MODEL: &str = "model";
pub(crate) const MODE: &str = "mode";

/// Current value and all the values of an option.
pub(crate) fn select(options: &[SessionConfigOption], id: &str) -> Option<(String, Vec<String>)> {
    let option = options.iter().find(|option| &*option.id.0 == id)?;
    let SessionConfigKind::Select(select) = &option.kind else {
        return None;
    };
    let values = match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect::<Vec<_>>(),
        SessionConfigSelectOptions::Grouped(groups) => {
            groups.iter().flat_map(|group| &group.options).collect()
        }
        _ => Vec::new(),
    };
    let values = values
        .iter()
        .map(|option| option.value.0.to_string())
        .collect();
    Some((select.current_value.0.to_string(), values))
}
