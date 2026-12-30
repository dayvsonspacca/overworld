//! A made-up engine with realistic data, for `--demo`, scenes and tests. Nothing here touches
//! the disk, git or an agent.

mod chat;
mod data;
mod engine;
mod files;
mod skills;

use std::sync::{Arc, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use overworld_core::engine::{Command, Event};
use overworld_core::model::{ThreadId, Timestamp};

pub use engine::Demo;

use crate::state::{Appearance, Inbox, State};

#[must_use]
pub fn now() -> Timestamp {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Timestamp::try_from(since.as_millis()).unwrap_or(Timestamp::MAX)
}

/// A state fed by a demo engine that answers at once, for scenes and tests.
#[must_use]
pub fn state() -> State {
    let mut s = empty_state(data::Data::sample(now()));
    s.send(Command::Load);
    s.pump();
    s
}

/// The app as it opens for the first time: no projects and no agent.
#[must_use]
pub fn first_use_state() -> State {
    let mut s = empty_state(data::Data::default());
    s.apply(Event::Projects(Vec::new()));
    s
}

/// The app before the engine answers.
#[must_use]
pub fn loading_state() -> State {
    empty_state(data::Data::default())
}

fn empty_state(data: data::Data) -> State {
    let inbox = Inbox::default();
    let queue = Arc::clone(&inbox);
    let push = move |e| queue.lock().unwrap_or_else(PoisonError::into_inner).push_back(e);
    let engine = Demo::new(data, false, push);
    let mut s = State::new(Arc::new(engine), inbox, now());
    s.appearance = Appearance::System;
    s
}

/// The demo thread whose title starts with `title`.
#[must_use]
pub fn thread_named(s: &State, title: &str) -> Option<ThreadId> {
    s.threads.iter().find(|t| t.title.starts_with(title)).map(|t| t.id)
}

/// The demo engine for `--demo`: answers take time and text streams.
pub fn start(emit: impl Fn(Event) + Send + Sync + 'static) -> Demo {
    Demo::new(data::Data::sample(now()), true, emit)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use overworld_core::model::MessageBody;

    #[test]
    fn a_prompt_gets_an_answer() {
        let mut s = state();
        let id = thread_named(&s, "Login screen").unwrap();
        s.open_thread(id);
        s.pump();
        let before = s.messages[&id].len();
        s.send(Command::SendPrompt { thread: id, text: "Hi".into(), images: Vec::new() });
        s.pump();
        let messages = &s.messages[&id];
        assert!(messages.len() > before + 1);
        assert!(matches!(messages.last().unwrap().body, MessageBody::Agent { .. }));
    }
}
