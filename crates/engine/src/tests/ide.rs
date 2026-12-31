//! Stands for the interface: sends commands, and builds what it would show out of the events.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use overworld_core::engine::{Command, Engine, Event};
use overworld_core::model::{
    Message, MessageBody, Project, ProjectId, Provider, Question, QuestionId, Thread, ThreadId,
    ThreadState, Worktree,
};

use super::fake::Fake;
use crate::commands;
use crate::core::lock;

/// Only reached when something is wrong, or the machine is very busy.
const TOO_LONG: Duration = Duration::from_secs(30);

pub struct Ide {
    engine: Option<Arc<dyn Engine>>,
    events: Receiver<Event>,
    pub log: Vec<Event>,
    pub projects: Vec<Project>,
    pub threads: HashMap<ThreadId, Thread>,
    messages: HashMap<ThreadId, Vec<Message>>,
    /// The threads known from before are all listed.
    loaded: bool,
    /// Threads whose every message was seen, so that the stored ones have to match.
    complete: HashSet<ThreadId>,
    /// Those that no test expected yet.
    errors: Vec<(Option<Command>, String)>,
}

impl Ide {
    pub fn start(data_dir: &Path, agent: &Arc<Fake>) -> Self {
        let (sender, events) = channel();
        let sender = Mutex::new(sender);
        let emit = Box::new(move |event| {
            let _ = lock(&sender).send(event);
        });
        let engine = commands::start(data_dir.into(), emit, Provider::default(), agent.backend()).unwrap();
        let mut ide = Self {
            engine: Some(engine),
            events,
            log: Vec::new(),
            projects: Vec::new(),
            threads: HashMap::new(),
            messages: HashMap::new(),
            loaded: false,
            complete: HashSet::new(),
            errors: Vec::new(),
        };
        ide.send(Command::Load);
        ide.expect("the projects", |event| {
            matches!(event, Event::Projects(_)).then_some(())
        });
        ide
    }

    pub fn send(&self, command: Command) {
        self.engine.as_ref().unwrap().send(command);
    }

    /// Quits and makes sure that nothing comes afterwards. Returns how long quitting took.
    pub fn quit(mut self) -> Duration {
        let before = std::time::Instant::now();
        self.send(Command::Quit);
        let took = before.elapsed();
        // What came before is in the channel already.
        while let Ok(event) = self.events.try_recv() {
            self.apply(event);
        }
        self.engine = None;
        // The channel closes when the last task of the engine is gone.
        match self.events.recv_timeout(TOO_LONG) {
            Err(RecvTimeoutError::Disconnected) => took,
            other => panic!("after quitting: {other:?}"),
        }
    }

    fn next(&mut self, what: &str) -> Event {
        let Ok(event) = self.events.recv_timeout(TOO_LONG) else {
            let last = self.log.iter().rev().take(25).rev();
            let last: Vec<_> = last.map(|event| format!("{event:?}")).collect();
            panic!("waited too long for {what}, after:\n{}", last.join("\n"));
        };
        self.apply(event.clone());
        event
    }

    /// Follows the events until one of them is what `pick` wants.
    pub fn expect<T>(&mut self, what: &str, mut pick: impl FnMut(&Event) -> Option<T>) -> T {
        loop {
            let event = self.next(what);
            if let Some(picked) = pick(&event) {
                return picked;
            }
        }
    }

    /// Follows the events until what is on the screen is so, which may be already.
    pub fn until(&mut self, what: &str, so: impl Fn(&Self) -> bool) {
        while !so(self) {
            self.next(what);
        }
    }

    /// The failure of `command`, which may have been seen already.
    pub fn error_of(&mut self, command: &Command) -> String {
        let is_it = |error: &(Option<Command>, String)| error.0.as_ref() == Some(command);
        self.until("an error", |ide| ide.errors.iter().any(is_it));
        let at = self.errors.iter().position(is_it).unwrap();
        self.errors.remove(at).1
    }

    /// Sends a command that has to fail.
    pub fn refused(&mut self, command: Command) -> String {
        self.send(command.clone());
        self.error_of(&command)
    }

    fn apply(&mut self, event: Event) {
        match event.clone() {
            Event::Projects(projects) => self.projects = projects,
            Event::Threads(threads) => {
                self.loaded = true;
                self.threads = threads.into_iter().map(|thread| (thread.id, thread)).collect();
                // What is not listed is no longer followed.
                let listed = &self.threads;
                self.messages.retain(|thread, _| listed.contains_key(thread));
                self.complete.retain(|thread| listed.contains_key(thread));
            }
            Event::ThreadChanged(thread) => {
                if self.loaded && !self.threads.contains_key(&thread.id) {
                    self.complete.insert(thread.id);
                }
                self.threads.insert(thread.id, thread);
            }
            Event::ThreadDeleted(thread) => {
                self.threads.remove(&thread);
                self.messages.remove(&thread);
                self.complete.remove(&thread);
            }
            Event::Messages { thread, messages } => {
                if !self.complete.insert(thread) {
                    let shown = self.messages.entry(thread).or_default();
                    assert_eq!(*shown, messages, "what is stored is not what was shown");
                }
                self.messages.insert(thread, messages);
            }
            Event::MessageChanged { thread, message } => {
                let messages = self.messages.entry(thread).or_default();
                match messages.iter_mut().find(|known| known.id == message.id) {
                    Some(known) => *known = message,
                    None => messages.push(message),
                }
            }
            Event::MessageDelta { thread, message, text } => {
                let messages = self.messages.entry(thread).or_default();
                let written = messages.iter_mut().find(|known| known.id == message);
                match written.map(|message| &mut message.body) {
                    Some(MessageBody::Agent { text: written }) => written.push_str(&text),
                    other => panic!("{text:?} was added to {other:?}"),
                }
            }
            Event::Error { command, message } => self.errors.push((command, message)),
            _ => {}
        }
        self.log.push(event);
    }

    pub fn add_project(&mut self, path: &Path) -> ProjectId {
        self.send(Command::AddProject { path: path.into() });
        self.until("the project", |ide| ide.projects.iter().any(|known| known.path == path));
        self.projects.iter().find(|known| known.path == path).unwrap().id
    }

    pub fn project(&self) -> ProjectId {
        self.projects[0].id
    }

    /// Starts a thread in the first project. Its first message is a script for the fake agent.
    pub fn new_thread(&mut self, prompt: &str) -> ThreadId {
        let project = self.project();
        self.send(Command::NewThread { project, prompt: prompt.into() });
        self.created()
    }

    /// Waits for a thread that was not there.
    pub fn created(&mut self) -> ThreadId {
        let known: HashSet<_> = self.threads.keys().copied().collect();
        self.expect("a new thread", |event| match event {
            Event::ThreadChanged(thread) => (!known.contains(&thread.id)).then_some(thread.id),
            _ => None,
        })
    }

    /// Sends a message, and returns when its turn is asked for.
    pub fn say(&mut self, thread: ThreadId, text: &str) {
        self.send(Command::SendPrompt { thread, text: text.into(), images: Vec::new() });
        self.expect("the message", |event| match event {
            Event::MessageChanged { message, .. } => {
                matches!(&message.body, MessageBody::User { text: said } if said == text)
                    .then_some(())
            }
            _ => None,
        });
        self.until("the turn", |ide| ide.is_busy(thread));
    }

    /// Waits for the engine to be done with the commands so far.
    pub fn run_nothing(&mut self) {
        self.send(Command::ListWorktrees);
        self.expect("the worktrees", |event| {
            matches!(event, Event::Worktrees { .. }).then_some(())
        });
    }

    /// Asks for something that starts a turn without a message.
    pub fn retry(&mut self, thread: ThreadId) {
        self.send(Command::Retry { thread });
        self.until("the turn", |ide| ide.is_busy(thread));
    }

    /// Runs a whole turn, which has to end well.
    pub fn run(&mut self, thread: ThreadId, text: &str) {
        self.say(thread, text);
        self.finish(thread);
    }

    /// Runs the first turn of a new thread, which has to end well.
    pub fn run_new(&mut self, prompt: &str) -> ThreadId {
        let thread = self.new_thread(prompt);
        self.finish(thread);
        thread
    }

    pub fn finish(&mut self, thread: ThreadId) {
        assert_eq!(self.rest(thread), ThreadState::Finished, "{:#?}", self.shown(thread));
    }

    /// Waits for the thread to stop, and returns how.
    pub fn rest(&mut self, thread: ThreadId) -> ThreadState {
        self.until("the end of the turn", |ide| !ide.is_busy(thread));
        self.state(thread)
    }

    pub fn state(&self, thread: ThreadId) -> ThreadState {
        self.threads[&thread].state.clone()
    }

    fn is_busy(&self, thread: ThreadId) -> bool {
        matches!(self.state(thread), ThreadState::Working | ThreadState::WaitingForUser)
    }

    pub fn worktree(&self, thread: ThreadId) -> Option<Worktree> {
        self.threads[&thread].worktree.clone()
    }

    pub fn folder(&self, thread: ThreadId) -> PathBuf {
        self.worktree(thread).unwrap().path
    }

    /// Opens the thread, which proves that what is stored is what was shown.
    pub fn open_thread(&mut self, thread: ThreadId) {
        self.send(Command::OpenThread { thread });
        self.expect("the messages", |event| match event {
            Event::Messages { thread: of, .. } => (*of == thread).then_some(()),
            _ => None,
        });
    }

    pub fn messages(&self, thread: ThreadId) -> &[Message] {
        self.messages.get(&thread).map_or(&[], Vec::as_slice)
    }

    /// The conversation, one line for each message.
    pub fn shown(&self, thread: ThreadId) -> Vec<String> {
        let lines = self.messages(thread).iter().map(|message| match &message.body {
            MessageBody::User { text } => format!("user: {text}"),
            MessageBody::Agent { text } => format!("agent: {text}"),
            MessageBody::Tool(call) => format!("{:?}: {}", call.state, call.title),
            MessageBody::Question(question) => {
                format!("question: {} -> {:?}", question.text, question.answer)
            }
            MessageBody::Notice { text } => format!("notice: {text}"),
        });
        lines.collect()
    }

    /// Whether some message has this.
    pub fn shows(&self, thread: ThreadId, text: &str) -> bool {
        self.shown(thread).iter().any(|line| line.contains(text))
    }

    pub fn wait_text(&mut self, thread: ThreadId, text: &str) {
        self.until(text, |ide| ide.shows(thread, text));
    }

    /// Waits until the thread asks something.
    pub fn question(&mut self, thread: ThreadId) -> Question {
        self.until("a question", |ide| {
            ide.state(thread) == ThreadState::WaitingForUser && ide.open_question(thread).is_some()
        });
        self.open_question(thread).unwrap()
    }

    fn open_question(&self, thread: ThreadId) -> Option<Question> {
        self.messages(thread).iter().rev().find_map(|message| match &message.body {
            MessageBody::Question(question) if question.answer.is_none() => Some(question.clone()),
            _ => None,
        })
    }

    pub fn answer(&self, thread: ThreadId, question: QuestionId, answer: &str) {
        self.send(Command::Answer { thread, question, answer: answer.into() });
    }

    /// The states the thread went through since `from`, a position in the log.
    pub fn states(&self, thread: ThreadId, from: usize) -> Vec<ThreadState> {
        let mut states = Vec::new();
        for event in &self.log[from..] {
            if let Event::ThreadChanged(changed) = event
                && changed.id == thread
                && states.last() != Some(&changed.state)
            {
                states.push(changed.state.clone());
            }
        }
        states
    }
}

impl Drop for Ide {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            while let Ok(event) = self.events.try_recv() {
                self.apply(event);
            }
            assert_eq!(self.errors, [], "nobody expected these errors");
        }
    }
}
