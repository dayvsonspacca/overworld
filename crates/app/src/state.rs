//! What the interface knows. Changes only through [`State::apply`] and the user's actions.
//!
//! Projects, threads and conversations live here because every screen reads them. Data that one
//! screen owns, such as diffs, lives in that screen's `Ui` struct, fed by its `on_event`.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use overworld_core::engine::{AgentStatus, Command, Engine, Event, UpdateStatus};
use overworld_core::model::{
    Message, MessageBody, Model, Project, ProjectId, Provider, Thread, ThreadId, ThreadState, Timestamp, Tool,
};

use crate::desktop;
use crate::screens::{chat, connections, ending, explorer, home, new_thread, review, settings, shell, worktree};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Home,
    NewThread,
    Settings,
    Thread(ThreadId),
}

/// Work for the operating system, collected by [`State::apply`] and carried out by `desktop`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Notify { thread: ThreadId, title: String, body: String },
    /// Bring the window back, even if it was closed.
    ShowWindow,
    Quit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    /// Whatever the system uses. Snapshots choose it, so `--theme` works.
    System,
}

/// Events waiting for the next frame, when no `AppHandle` exists to deliver them (headless).
pub type Inbox = Arc<Mutex<VecDeque<Event>>>;

pub struct State {
    engine: Arc<dyn Engine>,
    inbox: Inbox,
    pub effects: Vec<Effect>,
    pub now: Timestamp,
    pub appearance: Appearance,
    /// Whether the window has the keyboard. Out of focus, nothing counts as seen.
    pub focused: bool,

    /// False until the first `Projects` arrives.
    pub loaded: bool,
    pub projects: Vec<Project>,
    /// Most recent activity first.
    pub threads: Vec<Thread>,
    /// Conversations opened so far.
    pub messages: HashMap<ThreadId, Vec<Message>>,
    pub models: HashMap<ThreadId, Vec<Model>>,
    /// Only those the engine has already said something about.
    pub agents: HashMap<Provider, AgentStatus>,
    /// A newer version of the app, once the engine found one.
    pub update: Option<UpdateStatus>,
    pub error: Option<String>,
    /// Why the engine did not start. Nothing else works then.
    pub fatal: Option<String>,

    pub route: Route,
    pub shell: shell::Ui,
    pub home: home::Ui,
    pub new_thread: new_thread::Ui,
    pub chat: chat::Ui,
    pub ending: ending::Ui,
    pub explorer: explorer::Ui,
    pub worktree: worktree::Ui,
    pub review: review::Ui,
    pub connections: connections::Ui,
    pub settings: settings::Ui,
    pub desktop: desktop::Ui,
}

impl State {
    #[must_use]
    pub fn new(engine: Arc<dyn Engine>, inbox: Inbox, now: Timestamp) -> Self {
        Self {
            engine,
            inbox,
            effects: Vec::new(),
            now,
            appearance: Appearance::default(),
            focused: true,
            loaded: false,
            projects: Vec::new(),
            threads: Vec::new(),
            messages: HashMap::new(),
            models: HashMap::new(),
            agents: HashMap::new(),
            update: None,
            error: None,
            fatal: None,
            route: Route::Home,
            shell: shell::Ui::default(),
            home: home::Ui::default(),
            new_thread: new_thread::Ui::default(),
            chat: chat::Ui::default(),
            ending: ending::Ui::default(),
            explorer: explorer::Ui::default(),
            worktree: worktree::Ui::default(),
            review: review::Ui::default(),
            connections: connections::Ui::default(),
            settings: settings::Ui::default(),
            desktop: desktop::Ui::default(),
        }
    }

    pub fn send(&self, command: Command) {
        self.engine.send(command);
    }

    #[must_use]
    pub fn engine(&self) -> Arc<dyn Engine> {
        Arc::clone(&self.engine)
    }

    /// Applies what is waiting in the inbox. Returns whether anything changed.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        loop {
            let next = self.inbox.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
            let Some(event) = next else { return changed };
            self.apply(event);
            changed = true;
        }
    }

    pub fn apply(&mut self, event: Event) {
        shell::on_event(self, &event);
        chat::on_event(self, &event);
        ending::on_event(self, &event);
        home::on_event(self, &event);
        new_thread::on_event(self, &event);
        explorer::on_event(self, &event);
        worktree::on_event(self, &event);
        review::on_event(self, &event);
        connections::on_event(self, &event);
        settings::on_event(self, &event);
        desktop::on_event(self, &event);
        match event {
            Event::Projects(projects) => {
                self.projects = projects;
                self.loaded = true;
                shell::leave_what_is_gone(self);
            }
            Event::Threads(threads) => {
                self.threads = threads;
                self.sort_threads();
                shell::leave_what_is_gone(self);
            }
            Event::ThreadChanged(thread) => self.thread_changed(thread),
            Event::ThreadDeleted(id) => {
                self.threads.retain(|t| t.id != id);
                self.messages.remove(&id);
                self.models.remove(&id);
                shell::leave_what_is_gone(self);
            }
            Event::Messages { thread, messages } => {
                self.messages.insert(thread, messages);
            }
            Event::MessageChanged { thread, message } => {
                let list = self.messages.entry(thread).or_default();
                match list.iter_mut().find(|m| m.id == message.id) {
                    Some(old) => *old = message,
                    None => list.push(message),
                }
            }
            Event::MessageDelta { thread, message, text } => {
                let list = self.messages.entry(thread).or_default();
                match list.iter_mut().rfind(|m| m.id == message) {
                    Some(Message { body: MessageBody::Agent { text: old }, .. }) => old.push_str(&text),
                    Some(_) => {}
                    None => list.push(Message { id: message, at: self.now, body: MessageBody::Agent { text } }),
                }
            }
            Event::Models { thread, available } => {
                self.models.insert(thread, available);
            }
            Event::Agent { provider, status } => {
                self.agents.insert(provider, status);
            }
            Event::Update(status) => self.update = Some(status),
            // Said in the place that waits for it, which the user may not have open.
            Event::Error {
                command: Some(Command::ListFiles { .. } | Command::ListWorktrees | Command::ListRemoteBranches { .. }),
                ..
            } => {}
            Event::Error { command, .. } if settings::explains(self, command.as_ref()) => {}
            Event::Error { command, message } if ending::explains(self, command.as_ref(), &message) => {}
            Event::Error { message, .. } => self.error = Some(message),
            Event::Settings { .. }
            | Event::OpenTool { .. }
            | Event::Files { .. }
            | Event::FileContent { .. }
            | Event::Worktrees { .. }
            | Event::Diff { .. }
            | Event::Delivered { .. }
            | Event::Pushed { .. }
            | Event::RemoteBranches { .. } => {}
        }
    }

    fn thread_changed(&mut self, thread: Thread) {
        let before = self.thread(thread.id).map(|t| t.state.clone());
        let on_screen = self.focused && self.route == Route::Thread(thread.id);
        if before.as_ref() != Some(&thread.state) {
            let body = match &thread.state {
                ThreadState::WaitingForUser => Some("Waiting for you".to_owned()),
                ThreadState::Finished => Some("Finished".to_owned()),
                ThreadState::Failed(reason) => Some(format!("Failed: {reason}")),
                ThreadState::Working | ThreadState::Idle => None,
            };
            match body {
                Some(body) if !on_screen && before.is_some() => {
                    self.effects.push(Effect::Notify { thread: thread.id, title: thread.title.clone(), body });
                }
                // Finished in front of the user: tell the engine it was seen.
                Some(_) if thread.state == ThreadState::Finished && on_screen => {
                    self.send(Command::OpenThread { thread: thread.id });
                }
                _ => {}
            }
        }
        match self.threads.iter_mut().find(|t| t.id == thread.id) {
            Some(old) => *old = thread,
            None => self.threads.push(thread),
        }
        self.sort_threads();
    }

    fn sort_threads(&mut self) {
        self.threads.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    }

    #[must_use]
    pub fn thread(&self, id: ThreadId) -> Option<&Thread> {
        self.threads.iter().find(|t| t.id == id)
    }

    #[must_use]
    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// The thread on screen.
    #[must_use]
    pub fn current(&self) -> Option<&Thread> {
        match self.route {
            Route::Thread(id) => self.thread(id),
            Route::Home | Route::NewThread | Route::Settings => None,
        }
    }

    /// The tool open beside the thread on screen.
    #[must_use]
    pub fn open_tool(&self) -> Option<Tool> {
        match self.route {
            Route::Thread(id) => self.shell.tools.get(&id).copied(),
            Route::Home | Route::NewThread | Route::Settings => None,
        }
    }

    pub fn open_thread(&mut self, id: ThreadId) {
        self.route = Route::Thread(id);
        self.send(Command::OpenThread { thread: id });
        shell::thread_opened(self, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn deltas_grow_the_message_they_name() {
        let mut s = demo::state();
        let id = s.threads[0].id;
        s.open_thread(id);
        s.pump();
        let message = overworld_core::model::MessageId::new();
        for text in ["Hello", ", world"] {
            s.apply(Event::MessageDelta { thread: id, message, text: text.into() });
        }
        let last = s.messages[&id].last().map(|m| m.body.clone());
        assert_eq!(last, Some(MessageBody::Agent { text: "Hello, world".into() }));
    }

    #[test]
    fn a_thread_that_ends_out_of_sight_notifies() {
        let mut s = demo::state();
        let mut t = s.threads.iter().find(|t| t.state == ThreadState::Working).cloned().expect("a working thread");
        t.state = ThreadState::Finished;
        s.apply(Event::ThreadChanged(t.clone()));
        assert_eq!(s.effects, [Effect::Notify { thread: t.id, title: t.title, body: "Finished".into() }]);
    }
}
