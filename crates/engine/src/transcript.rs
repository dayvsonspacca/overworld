//! The conversation of a thread: what the agent says becomes messages, saved and shown.
//!
//! Events leave while the conversation is locked, so they arrive in order.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use futures::FutureExt;
use overworld_agent::Update;
use overworld_core::engine::Event;
use overworld_core::model::{
    Message, MessageBody, MessageId, QuestionId, Thread, ThreadState, ToolCall, ToolState,
};

use crate::core::{Core, lock, now};
use crate::slot::Slot;

/// How often a message that is still being written is saved.
const SAVE_EVERY: Duration = Duration::from_millis(700);
const TITLE_LENGTH: usize = 60;

pub(crate) struct Conversation {
    pub thread: Thread,
    /// The project was removed: all is still saved, but the interface hears nothing.
    pub hidden: bool,
    writing: Option<Writing>,
    /// Calls that may still change, by their key.
    tools: HashMap<String, Message>,
    questions: HashMap<QuestionId, Message>,
}

struct Writing {
    message: Message,
    saved: Instant,
}

/// How a turn ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Finished,
    Stopped,
    Failed(String),
    /// Goes on in the new worktree.
    Moved,
}

impl Conversation {
    pub fn new(thread: Thread) -> Self {
        Self {
            thread,
            hidden: false,
            writing: None,
            tools: HashMap::new(),
            questions: HashMap::new(),
        }
    }

    fn emit(&self, core: &Core, event: Event) {
        if !self.hidden {
            core.emit(event);
        }
    }

    fn put(&mut self, core: &Core, message: &Message) {
        core.check(core.store.save_message(self.thread.id, message));
        self.emit(core, Event::MessageChanged {
            thread: self.thread.id,
            message: message.clone(),
        });
    }

    fn say(&mut self, core: &Core, body: MessageBody) -> Message {
        self.finish_writing(core);
        let message = Message {
            id: MessageId::new(),
            at: now(),
            body,
        };
        self.put(core, &message);
        message
    }

    fn finish_writing(&mut self, core: &Core) {
        if let Some(writing) = self.writing.take() {
            core.check(core.store.save_message(self.thread.id, &writing.message));
        }
    }

    fn write(&mut self, core: &Core, text: &str) {
        let Some(writing) = &mut self.writing else {
            // The break between two messages of the agent is one between two of ours.
            let text = text.trim_start();
            if !text.is_empty() {
                let message = self.say(core, MessageBody::Agent { text: text.into() });
                self.writing = Some(Writing {
                    message,
                    saved: Instant::now(),
                });
            }
            return;
        };
        if let MessageBody::Agent { text: written } = &mut writing.message.body {
            written.push_str(text);
        }
        if writing.saved.elapsed() >= SAVE_EVERY {
            writing.saved = Instant::now();
            core.check(core.store.save_message(self.thread.id, &writing.message));
        }
        let message = writing.message.id;
        self.emit(core, Event::MessageDelta {
            thread: self.thread.id,
            message,
            text: text.into(),
        });
    }

    fn tool(&mut self, core: &Core, call: ToolCall) {
        let key = call.key.clone();
        let body = MessageBody::Tool(call);
        let message = match self.tools.remove(&key) {
            Some(mut message) => {
                message.body = body;
                self.put(core, &message);
                message
            }
            None => self.say(core, body),
        };
        self.tools.insert(key, message);
    }

    /// The question stays on record, but nobody can answer it anymore.
    fn close_question(&mut self, core: &Core, id: QuestionId) {
        if let Some(message) = self.questions.remove(&id) {
            self.put(core, &unanswered(message));
        }
    }

    fn change(&mut self, core: &Core, change: impl FnOnce(&mut Thread)) {
        let before = self.thread.clone();
        change(&mut self.thread);
        if self.thread != before && !core.is_quitting() {
            core.check(core.store.save_thread(&self.thread));
            self.emit(core, Event::ThreadChanged(self.thread.clone()));
        }
    }

    /// Between working and waiting for the user, while a turn runs.
    fn follow_questions(&mut self, core: &Core) {
        let state = if self.questions.is_empty() {
            ThreadState::Working
        } else {
            ThreadState::WaitingForUser
        };
        if matches!(
            self.thread.state,
            ThreadState::Working | ThreadState::WaitingForUser
        ) {
            self.change(core, |thread| thread.state = state);
        }
    }
}

fn unanswered(mut message: Message) -> Message {
    if let MessageBody::Question(question) = &message.body {
        message.body = MessageBody::Notice {
            text: format!("Closed without an answer: {}", question.text),
        };
    }
    message
}

impl Slot {
    /// Changes the thread, saves it and tells the interface.
    pub fn change(&self, core: &Core, change: impl FnOnce(&mut Thread)) {
        lock(&self.conversation).change(core, change);
    }

    pub fn say(&self, core: &Core, body: MessageBody) {
        lock(&self.conversation).say(core, body);
    }

    pub fn notice(&self, core: &Core, text: impl Into<String>) {
        self.say(core, MessageBody::Notice { text: text.into() });
    }

    /// Puts a notice where a tool call was, for a call that the IDE itself took over.
    pub fn replace_tool(&self, core: &Core, key: Option<&str>, text: String) {
        let mut conversation = lock(&self.conversation);
        let body = MessageBody::Notice { text };
        match key.and_then(|key| conversation.tools.remove(key)) {
            Some(mut message) => {
                message.body = body;
                conversation.put(core, &message);
            }
            None => drop(conversation.say(core, body)),
        }
    }

    pub fn update(&self, core: &Core, update: Update) {
        let mut conversation = lock(&self.conversation);
        match update {
            Update::Text(text) => conversation.write(core, &text),
            Update::Tool(call) => {
                // It became the notice about the worktree. See `replace_tool`.
                if self.took_over(&call.key) {
                    return;
                }
                conversation.tool(core, call);
            }
            Update::Question(question) => {
                let id = question.id;
                let message = conversation.say(core, MessageBody::Question(question));
                conversation.questions.insert(id, message);
                conversation.follow_questions(core);
            }
            Update::QuestionClosed(id) => {
                conversation.close_question(core, id);
                conversation.follow_questions(core);
            }
            Update::Models { current, available } => {
                core.set_models(&available);
                conversation.emit(core, Event::Models {
                    thread: self.id,
                    available,
                });
                conversation.change(core, |thread| {
                    if thread.model.is_none() {
                        thread.model = current;
                    }
                });
            }
            Update::Usage(usage) => {
                conversation.change(core, |thread| thread.usage = Some(usage));
            }
            Update::Title(title) => {
                let first = core.store.messages(self.id).ok().and_then(|messages| {
                    messages.into_iter().find_map(|message| match message.body {
                        MessageBody::User { text } => Some(title_of(&text)),
                        _ => None,
                    })
                });
                let title = title_of(&title);
                // Only the one we took from the first message, and only once.
                if !title.is_empty() && first.as_ref() == Some(&conversation.thread.title) {
                    conversation.change(core, |thread| thread.title = title);
                }
            }
        }
    }

    pub fn answer(&self, core: &Core, id: QuestionId, answer: String) -> Result<()> {
        const CLOSED: &str = "This question is no longer open";

        let session = lock(&self.session).clone().context(CLOSED)?;
        // Locked before the agent goes on, or it could end the turn first and close the question
        // as unanswered. Answering never waits.
        let mut conversation = lock(&self.conversation);
        let answered = session.answer(id, answer.clone()).now_or_never();
        answered.context(CLOSED)??;
        if let Some(mut message) = conversation.questions.remove(&id) {
            if let MessageBody::Question(question) = &mut message.body {
                question.answer = Some(answer);
            }
            conversation.put(core, &message);
            conversation.follow_questions(core);
        }
        Ok(())
    }

    pub fn begin_turn(&self, core: &Core) {
        let mut conversation = lock(&self.conversation);
        self.turns.fetch_add(1, Ordering::SeqCst);
        conversation.change(core, |thread| {
            thread.state = ThreadState::Working;
            thread.updated_at = now();
        });
        // The turn before may still be waiting for an answer.
        conversation.follow_questions(core);
    }

    /// Saves what the turn left open. It does not end the thread's work by itself.
    pub fn settle(&self, core: &Core, end: &End) {
        // Killed with the IDE: the thread stays as it was, for the next start to notice.
        if core.is_quitting() {
            self.save_text(core);
            return;
        }
        let mut conversation = lock(&self.conversation);
        conversation.finish_writing(core);
        for (key, mut message) in std::mem::take(&mut conversation.tools) {
            if let MessageBody::Tool(call) = &mut message.body
                && call.state == ToolState::Running
            {
                call.state = match end {
                    End::Finished => ToolState::Done,
                    End::Stopped | End::Failed(_) => ToolState::Failed,
                    End::Moved => ToolState::Denied,
                };
                conversation.put(core, &message);
                // What runs in background may still say how it ended.
                conversation.tools.insert(key, message);
            }
        }
        let open: Vec<_> = conversation.questions.keys().copied().collect();
        for id in open {
            conversation.close_question(core, id);
        }
    }

    /// Saves the end of what was being written.
    pub fn save_text(&self, core: &Core) {
        lock(&self.conversation).finish_writing(core);
    }

    pub fn end_turn(&self, core: &Core, end: End) {
        // As in `settle`.
        if core.is_quitting() {
            return;
        }
        let mut conversation = lock(&self.conversation);
        // With more in line, the thread is still working.
        let last = self.turns.fetch_sub(1, Ordering::SeqCst) == 1;
        let notice = match &end {
            End::Stopped if last => Some("You stopped the turn.".to_owned()),
            End::Failed(reason) if !last => Some(format!("The turn failed: {reason}")),
            _ => None,
        };
        if let Some(text) = notice {
            conversation.say(core, MessageBody::Notice { text });
        }
        if last {
            conversation.change(core, |thread| {
                thread.state = match end {
                    End::Finished => ThreadState::Finished,
                    End::Stopped | End::Moved => ThreadState::Idle,
                    End::Failed(reason) => ThreadState::Failed(reason),
                };
                thread.updated_at = now();
            });
        }
    }

    /// Sends the whole conversation to the interface, which counts as seen.
    pub fn show(&self, core: &Core) {
        let mut conversation = lock(&self.conversation);
        if let Some(writing) = &conversation.writing {
            core.check(core.store.save_message(self.id, &writing.message));
        }
        if let Some(messages) = core.check(core.store.messages(self.id)) {
            core.emit(Event::Messages {
                thread: self.id,
                messages,
            });
        }
        conversation.change(core, |thread| {
            if thread.state == ThreadState::Finished {
                thread.state = ThreadState::Idle;
            }
        });
    }

    /// After a start: a turn that was running died with the IDE.
    pub fn recover(&self, core: &Core) {
        if !matches!(
            self.thread().state,
            ThreadState::Working | ThreadState::WaitingForUser
        ) {
            return;
        }
        let mut conversation = lock(&self.conversation);
        for mut message in core.check(core.store.messages(self.id)).unwrap_or_default() {
            match &mut message.body {
                MessageBody::Tool(call) if call.state == ToolState::Running => {
                    call.state = ToolState::Failed;
                    conversation.put(core, &message);
                }
                MessageBody::Question(question) if question.answer.is_none() => {
                    conversation.put(core, &unanswered(message));
                }
                _ => {}
            }
        }
        conversation.change(core, |thread| {
            thread.state = ThreadState::Failed("Overworld was closed during this turn.".into());
        });
    }
}

/// The first line, cut between words.
pub(crate) fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line.unwrap_or_default();
    if line.chars().count() <= TITLE_LENGTH {
        return line.into();
    }
    let cut: String = line.chars().take(TITLE_LENGTH).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(start, _)| start);
    format!("{}…", cut.trim_end_matches([',', '.', ':', ';', ' ']))
}
