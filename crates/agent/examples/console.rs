//! Talks to the real Claude: `console [options] FOLDER MESSAGE [MESSAGE]...`
//!
//!   --model M           one of the models printed when the session opens
//!   --resume ID         continues a session, also from another folder
//!   --move-to FOLDER    after the first message, closes the session and resumes it there
//!   --allow             gives every permission. Without it, answer in the terminal
//!   --cancel-after S    interrupts the first message after S seconds
//!   --wait S            keeps the session open for S seconds at the end
//!   --quit              ends without closing the session, as when the user leaves the IDE
//!   --options JSON      options for Claude Code

use std::io::{BufRead, Write, stdout};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use overworld_agent::{Agent, Opened, Prompt, Session, SessionOptions, Update, adapter, process};
use overworld_core::model::Question;

#[derive(Default)]
struct Args {
    model: Option<String>,
    resume: Option<String>,
    move_to: Option<PathBuf>,
    allow: bool,
    cancel_after: Option<Duration>,
    wait: Duration,
    quit: bool,
    options: serde_json::Value,
    folder: PathBuf,
    messages: Vec<String>,
}

fn args() -> Result<Args> {
    let mut parsed = Args::default();
    let mut free = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--model" => parsed.model = Some(value()?),
            "--resume" => parsed.resume = Some(value()?),
            "--move-to" => parsed.move_to = Some(PathBuf::from(value()?).canonicalize()?),
            "--allow" => parsed.allow = true,
            "--cancel-after" => {
                parsed.cancel_after = Some(Duration::from_secs_f64(value()?.parse()?));
            }
            "--wait" => parsed.wait = Duration::from_secs(value()?.parse()?),
            "--quit" => parsed.quit = true,
            "--options" => parsed.options = serde_json::from_str(&value()?)?,
            _ => free.push(arg),
        }
    }
    let mut free = free.into_iter();
    parsed.folder = PathBuf::from(free.next().context("Missing the folder")?).canonicalize()?;
    parsed.messages = free.collect();
    anyhow::ensure!(!parsed.messages.is_empty(), "Missing the message");
    Ok(parsed)
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = args()?;
    let data = PathBuf::from(std::env::var_os("HOME").context("No HOME")?)
        .join(".local/share/overworld-ide");
    let adapter = tokio::task::spawn_blocking(move || {
        adapter::ensure(&data, |percent| eprintln!("download {percent}%"))
    })
    .await??;

    let start = Instant::now();
    let agent = Agent::start(&adapter).await?;
    eprintln!("[started in {:?}]", start.elapsed());

    let options = |cwd: PathBuf| SessionOptions {
        cwd,
        model: args.model.clone(),
        claude_options: args.options.clone(),
        mcp_servers: Vec::new(),
    };
    let start = Instant::now();
    let opened = match &args.resume {
        Some(id) => agent.resume(id, options(args.folder.clone())).await?,
        None => agent.open(options(args.folder.clone())).await?,
    };
    let mut session = follow(opened, args.allow);
    eprintln!("[session {} in {:?}]", session.id(), start.elapsed());

    for text in std::mem::take(&mut args.messages) {
        if let Some(after) = args.cancel_after.take() {
            let session = session.clone();
            tokio::spawn(async move {
                tokio::time::sleep(after).await;
                eprintln!("\n[cancelling]");
                session.cancel().await;
            });
        }
        let start = Instant::now();
        let end = session
            .prompt(Prompt {
                text,
                images: Vec::new(),
            })
            .await;
        eprintln!("\n[{end:?} in {:?}]", start.elapsed());

        if let Some(folder) = args.move_to.take() {
            let start = Instant::now();
            session.close().await;
            let opened = agent.resume(session.id(), options(folder)).await?;
            session = follow(opened, args.allow);
            eprintln!("[moved in {:?}]", start.elapsed());
        }
    }

    tokio::time::sleep(args.wait).await;
    if !args.quit {
        let start = Instant::now();
        session.close().await;
        eprintln!("[closed in {:?}]", start.elapsed());
        tokio::time::sleep(args.wait).await;
    }
    let start = Instant::now();
    process::kill_all();
    eprintln!("[killed in {:?}]", start.elapsed());
    Ok(())
}

/// Prints what arrives, and answers the questions.
fn follow(opened: Opened, allow: bool) -> Session {
    let Opened {
        session,
        mut updates,
    } = opened;
    let answering = session.clone();
    tokio::spawn(async move {
        while let Some(update) = updates.recv().await {
            match update {
                Update::Text(text) => {
                    print!("{text}⏐");
                    let _ = stdout().flush();
                }
                Update::Question(question) => {
                    let (id, answer) = (question.id, choose(question, allow).await);
                    if let Err(error) = answering.answer(id, answer).await {
                        println!("! {error}");
                    }
                }
                other => println!("\n· {other:?}"),
            }
        }
    });
    session
}

async fn choose(question: Question, allow: bool) -> String {
    println!("\n? {}", question.text);
    for option in &question.options {
        println!("  ({}) {} {:?}", option.key, option.label, option.detail);
    }
    if allow
        && let Some(option) = question
            .options
            .iter()
            .find(|option| option.label == "Permitir")
    {
        return option.key.clone();
    }
    let line = tokio::task::spawn_blocking(|| {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).map(|_| line)
    });
    let line = line.await.ok().and_then(Result::ok).unwrap_or_default();
    line.trim().to_owned()
}
