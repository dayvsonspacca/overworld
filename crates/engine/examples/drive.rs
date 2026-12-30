//! Drives the engine as the interface would: `drive [options] DATA_DIR [COMMAND...]`
//!
//! Commands, each waiting for the thread to stop before the next one:
//!   add PATH | new TEXT | say TEXT | open | retry | diff | deliver TEXT | push | pull | pushmain
//!   worktrees | branches | continue BRANCH | cancel-after SECONDS TEXT
//!   skill FOLDER | default MODEL | remove | sleep SECONDS
//!
//!   --model M     of new threads
//!   --deny        refuses the permissions, instead of giving them
//!   --kill        ends without `Quit`, as in a crash

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use overworld_core::engine::{Command, Engine, Event};
use overworld_core::model::{Delivery, MessageBody, ProjectId, Settings, ThreadId, ThreadState};

fn main() -> ExitCode {
    if let Some(code) = overworld_engine::run_hook_if_requested() {
        return code;
    }
    match drive() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

struct Seen {
    events: Receiver<Event>,
    start: Instant,
    deny: bool,
    model: Option<String>,
    project: Option<ProjectId>,
    thread: Option<ThreadId>,
    state: ThreadState,
}

impl Seen {
    /// Prints events until `done`, answering permissions on the way.
    fn until(&mut self, engine: &dyn Engine, done: impl Fn(&Self, &Event) -> bool) -> Result<()> {
        loop {
            let event = self.events.recv_timeout(Duration::from_secs(900));
            let event = event.context("Nothing happened for too long")?;
            let at = self.start.elapsed().as_millis();
            match &event {
                Event::MessageDelta { text, .. } => print!("{text}"),
                Event::Threads(threads) => {
                    println!("\n[{at}] threads: {}", threads.len());
                    let last = threads.iter().max_by_key(|thread| thread.updated_at);
                    if let Some(last) = last {
                        println!("  last: {last:?}");
                        self.thread = Some(last.id);
                        self.state = last.state.clone();
                    }
                }
                Event::ThreadChanged(thread) => {
                    println!(
                        "\n[{at}] {:?} {:?} model={:?} worktree={:?}",
                        thread.state,
                        thread.title,
                        thread.model,
                        thread.worktree.as_ref().map(|w| &w.branch)
                    );
                    self.thread = Some(thread.id);
                    self.state = thread.state.clone();
                }
                Event::Projects(projects) => {
                    println!("\n[{at}] {projects:?}");
                    self.project = projects.last().map(|project| project.id);
                }
                other => println!("\n[{at}] {other:?}"),
            }
            if let Event::MessageChanged { thread, message } = &event
                && let MessageBody::Question(question) = &message.body
                && question.answer.is_none()
            {
                let mut options = question.options.iter();
                let option = if self.deny { options.next_back() } else { options.next() };
                engine.send(Command::Answer {
                    thread: *thread,
                    question: question.id,
                    answer: option.map_or("ok".into(), |option| option.key.clone()),
                });
            }
            if done(self, &event) {
                return Ok(());
            }
        }
    }

    fn turn(&mut self, engine: &dyn Engine) -> Result<()> {
        self.until(engine, |_, event| {
            matches!(event, Event::ThreadChanged(thread)
                if !matches!(thread.state, ThreadState::Working | ThreadState::WaitingForUser))
        })
    }
}

fn drive() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    let (mut model, mut deny, mut kill) = (None, false, false);
    while let Some(option) = args.next_if(|arg| arg.starts_with("--")) {
        match option.as_str() {
            "--model" => model = args.next(),
            "--deny" => deny = true,
            "--kill" => kill = true,
            _ => bail!("Unknown option {option}"),
        }
    }
    let data_dir = PathBuf::from(args.next().context("Expected the data folder")?);
    let (sender, events) = channel();
    let sender = Mutex::new(sender);
    let engine = overworld_engine::start(data_dir, move |event| {
        if let Ok(sender) = sender.lock() {
            let _ = sender.send(event);
        }
    })?;
    let engine = &*engine;
    let mut seen = Seen {
        events,
        start: Instant::now(),
        deny,
        model,
        project: None,
        thread: None,
        state: ThreadState::Idle,
    };
    engine.send(Command::Load);
    seen.until(engine, |_, event| matches!(event, Event::Projects(_)))?;

    while let Some(command) = args.next() {
        let mut value = || args.next().with_context(|| format!("{command} needs a value"));
        println!("\n=== {command}");
        let thread = seen.thread;
        let thread = || thread.context("No thread yet");
        let project = seen.project;
        let project = || project.context("No project yet");
        match command.as_str() {
            "skill" => {
                engine.send(Command::ImportSkill { path: value()?.into() });
                seen.until(engine, |_, event| matches!(event, Event::SkillImported { .. } | Event::Error { .. }))?;
            }
            "add" => {
                engine.send(Command::AddProject { path: value()?.into() });
                seen.until(engine, |_, event| {
                    matches!(event, Event::Projects(_) | Event::Error { .. })
                })?;
            }
            "remove" => {
                engine.send(Command::RemoveProject { project: project()? });
                seen.until(engine, |_, event| {
                    matches!(event, Event::Projects(_) | Event::Error { .. })
                })?;
            }
            "default" => {
                let default_model = Some(value()?);
                engine.send(Command::ChangeSettings(Settings { default_model }));
                seen.until(engine, |_, event| {
                    matches!(event, Event::Settings { .. } | Event::Error { .. })
                })?;
            }
            "new" => {
                engine.send(Command::NewThread { project: project()?, prompt: value()? });
                seen.until(engine, |_, event| matches!(event, Event::ThreadChanged(_)))?;
                if let (Some(model), Some(thread)) = (seen.model.clone(), seen.thread) {
                    engine.send(Command::SetModel { thread, model });
                }
                seen.turn(engine)?;
            }
            "say" => {
                engine.send(Command::SendPrompt { thread: thread()?, text: value()?, images: Vec::new() });
                seen.turn(engine)?;
            }
            "cancel-after" => {
                let wait: f32 = value()?.parse()?;
                let thread = thread()?;
                engine.send(Command::SendPrompt { thread, text: value()?, images: Vec::new() });
                std::thread::sleep(Duration::from_secs_f32(wait));
                engine.send(Command::Cancel { thread });
                seen.turn(engine)?;
            }
            "retry" => {
                engine.send(Command::Retry { thread: thread()? });
                seen.turn(engine)?;
            }
            "open" => {
                engine.send(Command::OpenThread { thread: thread()? });
                seen.until(engine, |_, event| matches!(event, Event::Messages { .. }))?;
            }
            "diff" => {
                engine.send(Command::LoadDiff { thread: thread()? });
                seen.until(engine, |_, event| matches!(event, Event::Diff { .. }))?;
            }
            "deliver" => {
                let message = value()?;
                engine.send(Command::Deliver { thread: thread()?, how: Delivery::Merge, message });
                seen.until(engine, |_, event| matches!(event, Event::Delivered { .. }))?;
            }
            "push" | "pull" | "pushmain" => {
                let thread = thread()?;
                engine.send(match command.as_str() {
                    "push" => Command::Push { thread },
                    "pull" => Command::PullBranch { thread },
                    _ => Command::PushMain { thread },
                });
                seen.until(engine, |_, event| matches!(event, Event::Pushed { .. }))?;
            }
            "worktrees" => {
                engine.send(Command::ListWorktrees);
                seen.until(engine, |_, event| matches!(event, Event::Worktrees { .. }))?;
            }
            "branches" => {
                engine.send(Command::ListRemoteBranches { project: project()? });
                seen.until(engine, |_, event| {
                    matches!(event, Event::RemoteBranches { .. } | Event::Error { .. })
                })?;
            }
            "continue" => {
                engine.send(Command::ContinueBranch { project: project()?, branch: value()? });
                seen.turn(engine)?;
            }
            "sleep" => std::thread::sleep(Duration::from_secs_f32(value()?.parse()?)),
            other => bail!("Unknown command {other}"),
        }
    }
    if !kill {
        let quit = Instant::now();
        engine.send(Command::Quit);
        println!("\n=== quit in {:?}", quit.elapsed());
    }
    std::process::exit(0);
}
