//! How the demo answers each command.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use overworld_core::engine::{AgentStatus, Command, Engine, Event, UpdateStatus};
use overworld_core::model::{
    Delivery, Message, MessageBody, MessageId, Project, ProjectId, Provider, PullRequestLink, PullRequestState, Thread, ThreadId, ThreadState,
};

use super::data::{Data, USUAL_MODEL, models};
use super::{chat, files, now};

type Emit = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Clone)]
pub struct Demo {
    data: Arc<Mutex<Data>>,
    emit: Emit,
    /// Answers take time, on another thread. Off, every answer is immediate.
    live: bool,
}

impl Demo {
    pub fn new(data: Data, live: bool, emit: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self { data: Arc::new(Mutex::new(data)), emit: Arc::new(emit), live }
    }

    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait(&self, ms: u64) {
        if self.live {
            thread::sleep(Duration::from_millis(ms));
        }
    }

    /// Runs `work` away from the caller when live.
    fn later(&self, work: impl FnOnce(&Demo) + Send + 'static) {
        if self.live {
            let demo = self.clone();
            thread::spawn(move || work(&demo));
        } else {
            work(self);
        }
    }

    fn change(&self, id: ThreadId, f: impl FnOnce(&mut Thread)) {
        let changed = self.data().threads.iter_mut().find(|t| t.id == id).map(|t| {
            f(t);
            t.clone()
        });
        if let Some(thread) = changed {
            (self.emit)(Event::ThreadChanged(thread));
        }
    }

    fn is_working(&self, id: ThreadId) -> bool {
        self.data().threads.iter().any(|t| t.id == id && t.state == ThreadState::Working)
    }

    fn put(&self, thread: ThreadId, body: MessageBody) -> MessageId {
        let message = Message { id: MessageId::new(), at: now(), body };
        let id = message.id;
        self.data().messages.entry(thread).or_default().push(message.clone());
        (self.emit)(Event::MessageChanged { thread, message });
        id
    }

    fn turn(&self, thread: ThreadId) {
        self.change(thread, |t| {
            t.state = ThreadState::Working;
            t.updated_at = now();
        });
        self.later(move |demo| {
            for call in chat::reply_tools() {
                demo.wait(500);
                demo.put(thread, MessageBody::Tool(call));
            }
            let message = demo.put(thread, MessageBody::Agent { text: String::new() });
            for piece in chat::REPLY.split_inclusive(' ') {
                if !demo.is_working(thread) {
                    return;
                }
                demo.wait(28);
                if let Some(Message { body: MessageBody::Agent { text }, .. }) =
                    demo.data().messages.get_mut(&thread).and_then(|list| list.iter_mut().find(|m| m.id == message))
                {
                    text.push_str(piece);
                }
                (demo.emit)(Event::MessageDelta { thread, message, text: piece.into() });
            }
            demo.change(thread, |t| {
                t.state = ThreadState::Finished;
                t.updated_at = now();
            });
        });
    }

    fn new_thread(&self, project: ProjectId, title: &str) -> ThreadId {
        let chosen = self.data().settings.default_model.clone();
        let thread = Thread {
            id: ThreadId::new(),
            project,
            parent: None,
            title: title.lines().next().unwrap_or_default().chars().take(60).collect(),
            state: ThreadState::Working,
            model: chosen.or_else(|| Some(USUAL_MODEL.into())),
            worktree: None,
            updated_at: now(),
            usage: None,
            pull_request: None,
            closed: false,
        };
        let id = thread.id;
        self.data().threads.push(thread.clone());
        (self.emit)(Event::ThreadChanged(thread));
        id
    }

    fn sign_in(&self, provider: Provider) {
        self.later(move |demo| {
            for percent in (0..=100).step_by(4) {
                (demo.emit)(Event::Agent { provider, status: AgentStatus::Downloading { percent } });
                demo.wait(60);
            }
            (demo.emit)(Event::Agent { provider, status: AgentStatus::Ready });
        });
    }

    fn say_settings(&self) {
        let (settings, models) = {
            let d = self.data();
            (d.settings.clone(), d.models.clone())
        };
        (self.emit)(Event::Settings { settings, models });
    }

    /// The threads and the projects, without what was taken off the lists.
    fn say_lists(&self) {
        let (threads, projects) = {
            let d = self.data();
            let threads = d.threads.iter().filter(|t| !d.removed.contains(&t.project)).cloned().collect();
            let projects = d.projects.iter().filter(|p| !d.removed.contains(&p.id)).cloned().collect();
            (threads, projects)
        };
        (self.emit)(Event::Threads(threads));
        (self.emit)(Event::Projects(projects));
    }

    fn remove_project(&self, project: ProjectId) {
        let busy = self.data().threads.iter().find_map(|t| match t.state {
            _ if t.project != project => None,
            ThreadState::Working => Some(format!("\u{201c}{}\u{201d} is still working. Stop it first.", t.title)),
            ThreadState::WaitingForUser => {
                Some(format!("\u{201c}{}\u{201d} is waiting for you. Answer it or stop it first.", t.title))
            }
            _ => None,
        });
        if let Some(message) = busy {
            (self.emit)(Event::Error { command: Some(Command::RemoveProject { project }), message });
            return;
        }
        self.data().removed.insert(project);
        self.say_lists();
    }

    fn load(&self) {
        let agent = self.data().agent.clone();
        (self.emit)(Event::Agent { provider: Provider::default(), status: agent });
        self.say_settings();
        self.say_lists();
    }
}

impl Engine for Demo {
    fn send(&self, command: Command) {
        let emit = &self.emit;
        match command {
            Command::Load => self.load(),
            Command::AddProject { path } => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // One folder that is refused, to see how it looks.
                if name == "Downloads" {
                    let message = "Downloads is not a Git repository. Choose another folder or run `git init` in it.".into();
                    emit(Event::Error { command: Some(Command::AddProject { path }), message });
                    return;
                }
                {
                    let mut d = self.data();
                    match d.projects.iter().find(|p| p.path == path).map(|p| p.id) {
                        Some(known) => {
                            d.removed.remove(&known);
                        }
                        None => d.projects.push(Project { id: ProjectId::new(), name, path, remote: None }),
                    }
                }
                self.say_lists();
            }
            Command::RemoveProject { project } => self.remove_project(project),
            Command::ChangeSettings(settings) => {
                self.data().settings = settings;
                self.say_settings();
            }
            Command::NewThread { project, prompt } => {
                let id = self.new_thread(project, &prompt);
                self.put(id, MessageBody::User { text: prompt });
                self.turn(id);
            }
            Command::OpenThread { thread } => {
                let messages = self.data().messages.get(&thread).cloned().unwrap_or_default();
                emit(Event::Messages { thread, messages });
                emit(Event::Models { thread, available: models() });
                let unseen = self.data().threads.iter().any(|t| t.id == thread && t.state == ThreadState::Finished);
                if unseen {
                    self.change(thread, |t| t.state = ThreadState::Idle);
                }
            }
            Command::CloseThread { thread, discard_changes: _ } => self.change(thread, |t| {
                t.closed = true;
                t.worktree = None;
            }),
            Command::ReopenThread { thread } => self.change(thread, |t| t.closed = false),
            Command::DeleteThread { thread } => {
                self.data().threads.retain(|t| t.id != thread);
                emit(Event::ThreadDeleted(thread));
            }
            Command::SendPrompt { thread, text, images: _ } => {
                self.change(thread, |t| t.closed = false);
                self.put(thread, MessageBody::User { text });
                self.turn(thread);
            }
            Command::Cancel { thread } => {
                self.change(thread, |t| t.state = ThreadState::Idle);
                self.put(thread, MessageBody::Notice { text: "You stopped the turn.".into() });
            }
            Command::Retry { thread } => self.turn(thread),
            Command::SetModel { thread, model } => self.change(thread, |t| t.model = Some(model)),
            Command::Answer { thread, question, answer } => {
                let answered = self.data().messages.get_mut(&thread).and_then(|list| {
                    list.iter_mut().find_map(|m| match &mut m.body {
                        MessageBody::Question(q) if q.id == question => {
                            q.answer = Some(answer.clone());
                            Some(m.clone())
                        }
                        _ => None,
                    })
                });
                if let Some(message) = answered {
                    emit(Event::MessageChanged { thread, message });
                    self.turn(thread);
                }
            }
            Command::ListFiles { thread } => emit(Event::Files { thread, entries: files::entries() }),
            Command::ReadFile { thread, path } => {
                let content = files::content(&path);
                emit(Event::FileContent { thread, path, content });
            }
            Command::ListWorktrees => {
                let rows = self.data().worktrees.clone();
                emit(Event::Worktrees { worktrees: rows, unreadable: Vec::new() });
            }
            Command::RemoveWorktrees { paths, discard_changes: _ } => {
                let rows = {
                    let mut d = self.data();
                    d.worktrees.retain(|w| !paths.contains(&w.worktree.path));
                    d.worktrees.clone()
                };
                emit(Event::Worktrees { worktrees: rows, unreadable: Vec::new() });
            }
            Command::LoadDiff { thread } => {
                let has_worktree = self.data().threads.iter().any(|t| t.id == thread && t.worktree.is_some());
                let files = if has_worktree { files::diffs() } else { Vec::new() };
                emit(Event::Diff { thread, result: Ok(files) });
            }
            Command::CommentLine { thread, path, line, text } => {
                self.put(thread, MessageBody::User { text: format!("In `{path}`, line {line}:\n\n{text}") });
                self.turn(thread);
            }
            Command::Deliver { thread, how, message: _ } => {
                let done = match how {
                    Delivery::PullRequest => "https://github.com/ana/web-shop/pull/42",
                    Delivery::Merge => "Everything is in one commit on main: 9c41e7a",
                };
                if how == Delivery::PullRequest {
                    let url = done.to_owned();
                    self.change(thread, |t| t.pull_request = Some(PullRequestLink { url, state: PullRequestState::Open }));
                }
                emit(Event::Delivered { thread, result: Ok(done.into()) });
            }
            Command::Push { thread } => emit(Event::Pushed { thread, result: Ok("overworld/login-screen".into()) }),
            Command::PullBranch { thread } => {
                emit(Event::Pushed { thread, result: Ok("overworld/login-screen".into()) });
            }
            Command::PushMain { thread } => emit(Event::Pushed { thread, result: Ok("main".into()) }),
            Command::ListRemoteBranches { project } => {
                let branches = ["overworld/login-screen", "overworld/vite", "feature/coupon", "main"];
                emit(Event::RemoteBranches { project, branches: branches.map(String::from).to_vec() });
            }
            Command::ContinueBranch { project, branch } => {
                let id = self.new_thread(project, &branch);
                self.put(id, MessageBody::Notice { text: format!("Continuing from `{branch}`.") });
                self.turn(id);
            }
            Command::SignIn(provider) | Command::CheckAgent(provider) => self.sign_in(provider),
            Command::InstallUpdate => self.later(|demo| {
                let version = "0.0.13".to_owned();
                (demo.emit)(Event::Update(UpdateStatus::Installing { version: version.clone() }));
                demo.wait(1500);
                (demo.emit)(Event::Update(UpdateStatus::Installed { version }));
            }),
            Command::Quit => {}
        }
    }
}
