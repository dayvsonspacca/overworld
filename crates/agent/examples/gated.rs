//! Talks to the real agent behind the gate: `gated [options] FOLDER MESSAGE`
//!
//!   --worktree FOLDER   where the thread works. Without it, a change ends in `NeedsWorktree`
//!   --model M           `haiku` by default
//!   --skills FOLDER     has `skills/NAME/SKILL.md`
//!   --resume ID         goes on with a session
//!   --allow             gives every permission. Without it, refuses
//!   --mute              the gate stops confirming what it receives
//!
//! With `hook` or `mcp` as the first argument, it does what the IDE's executable does for the
//! agent.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use overworld_agent::gate::{Decision, Gate, Handler, Reply, Request, Scope, decide};
use overworld_agent::{Briefing, Guard, Opened, Prompt, Session, SessionOptions, Update, mcp, process, providers};
use overworld_core::model::Provider;

struct Args {
    scope: Scope,
    model: String,
    skills: Option<PathBuf>,
    resume: Option<String>,
    allow: bool,
    mute: bool,
    message: String,
}

fn args() -> Result<Args> {
    let (mut worktree, mut model, mut allow, mut mute) = (None, "haiku".into(), false, false);
    let (mut skills, mut resume) = (None, None);
    let mut free = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--worktree" => worktree = Some(PathBuf::from(value()?).canonicalize()?),
            "--model" => model = value()?,
            "--skills" => skills = Some(PathBuf::from(value()?).canonicalize()?),
            "--resume" => resume = Some(value()?),
            "--allow" => allow = true,
            "--mute" => mute = true,
            _ => free.push(arg),
        }
    }
    ensure!(free.len() == 2, "Expected a folder and a message");
    Ok(Args {
        scope: Scope { main_dir: PathBuf::from(&free[0]).canonicalize()?, worktree, skills: skills.clone() },
        model,
        skills,
        resume,
        allow,
        mute,
        message: free.remove(1),
    })
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("hook") => return providers::run_hook(args),
        Some("mcp") => return mcp::run_mcp(args),
        _ => {}
    }
    match talk() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// What the engine does with a request, except for creating the worktree.
fn handler(scope: Scope, session: Arc<OnceLock<Session>>) -> Handler {
    Arc::new(move |request| {
        let (scope, session) = (scope.clone(), session.clone());
        Box::pin(async move {
            match request {
                Request::Act(intent) => {
                    let decision = decide(&intent, &scope);
                    println!("\n# {:?} -> {decision:?}", intent.action);
                    if let Decision::Ask(reason) = &decision
                        && let (Some(session), Some(id)) =
                            (session.get(), &intent.call)
                    {
                        session.explain_next(id, reason);
                    }
                    Reply::Decision(decision)
                }
                Request::OpenFiles(paths) => {
                    println!("\n# open {paths:?}");
                    Reply::Text(format!("{} files opened in the Explorer.", paths.len()))
                }
            }
        })
    })
}

#[tokio::main]
async fn talk() -> Result<()> {
    let args = args()?;
    let data = PathBuf::from(std::env::var_os("HOME").context("No HOME")?)
        .join(".local/share/overworld-ide");
    let agent = providers::backend(Provider::default(), data).start().await?;

    let gate = Gate::start()?;
    let session = Arc::new(OnceLock::new());
    let ticket = gate.register(agent.adapter(), handler(args.scope.clone(), session.clone()));
    // Never confirms, as if the IDE were frozen.
    let frozen = std::net::TcpListener::bind("127.0.0.1:0")?;
    let mut guard = Guard::new(&std::env::current_exe()?, &ticket);
    if args.mute {
        // After `hook --port`.
        guard.args[2] = frozen.local_addr()?.port().to_string();
    }

    let options = SessionOptions {
        cwd: args.scope.worktree.unwrap_or(args.scope.main_dir),
        model: Some(args.model),
        guard: Some(guard),
        mcp_servers: vec![mcp::mcp_server(&std::env::current_exe()?, &ticket)],
        briefing: Briefing { skills: args.skills },
    };
    let opened = match &args.resume {
        Some(id) => agent.resume(id, options).await?,
        None => agent.open(options).await?,
    };
    println!("# session {}", opened.session.id());
    let _ = session.set(opened.session.clone());
    let start = Instant::now();
    tokio::spawn(follow(opened, args.allow, start));

    let session = session.get().context("No session")?;
    let prompt = Prompt { text: args.message, ..Prompt::default() };
    let end = tokio::time::timeout(Duration::from_secs(180), session.prompt(prompt)).await;
    println!("\n[{end:?} in {:?}]", start.elapsed());
    session.close().await;
    process::kill_all();
    Ok(())
}

async fn follow(opened: Opened, allow: bool, start: Instant) {
    let Opened {
        session,
        mut updates,
    } = opened;
    while let Some(update) = updates.recv().await {
        match update {
            Update::Text(text) => print!("{text}"),
            Update::Question(question) => {
                println!("\n? {}\n  {:?}", question.text, question.options);
                let wanted = if allow { "Allow" } else { "Deny" };
                let mut options = question.options.iter();
                let option = options
                    .find(|option| option.label == wanted)
                    .or(question.options.first());
                if let Some(option) = option {
                    let _ = session.answer(question.id, option.key.clone()).await;
                }
            }
            Update::Tool(call) => println!("\n· [{:?}] {call:?}", start.elapsed()),
            _ => {}
        }
    }
}
