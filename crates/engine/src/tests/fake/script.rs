//! Reads what a message says, one line at a time:
//!
//! ```text
//! say TEXT|TEXT       each part in its own piece
//! write PATH TEXT     through the gate, as every tool
//! run COMMAND         in the folder of the session
//! hasty write …       asks the gate before showing the call
//! together A & B      at the same time
//! insist              does not end the turn when told to, and keeps trying
//! open PATH PATH      the tool `open_files`
//! ask                 a question with options
//! withdraw            asks, and gives up before the answer
//! pause NAME          until the test releases it
//! linger              a call that only ends after the turn
//! deaf                stops listening, even to a stop
//! fail TEXT | expire | die
//! ```
//!
//! Anything else is answered in words. What a refusal or a stop left undone is done when the IDE
//! asks to continue.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{PromptResponse, StopReason};
use agent_client_protocol::{Client, Error};
use futures::FutureExt;
use futures::future::{BoxFuture, join_all};
use tokio_util::sync::CancellationToken;

use super::Fake;
use super::server::Open;
use crate::core::lock;

#[derive(Clone, Debug)]
pub enum Step {
    Say(String),
    Write { path: String, content: String },
    Run(String),
    Hasty(Box<Step>),
    Together(Vec<Step>),
    Insist,
    Open(Vec<String>),
    Ask,
    Withdraw,
    Pause(String),
    Linger,
    Deaf,
    Fail(String),
    Expire,
    Die,
}

impl Step {
    fn read(line: &str) -> Self {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "say" => Self::Say(rest.into()),
            "write" => {
                let (path, content) = rest.split_once(' ').unwrap();
                Self::Write {
                    path: path.into(),
                    content: content.into(),
                }
            }
            "run" => Self::Run(rest.into()),
            "hasty" => Self::Hasty(Box::new(Self::read(rest))),
            "together" => Self::Together(rest.split(" & ").map(Self::read).collect()),
            "insist" => Self::Insist,
            "open" => Self::Open(rest.split(' ').map(Into::into).collect()),
            "ask" => Self::Ask,
            "withdraw" => Self::Withdraw,
            "pause" => Self::Pause(rest.into()),
            "linger" => Self::Linger,
            "deaf" => Self::Deaf,
            "fail" => Self::Fail(rest.into()),
            "expire" => Self::Expire,
            "die" => Self::Die,
            _ => Self::Say(format!("You said: {line}")),
        }
    }
}

pub enum Outcome {
    Next,
    /// The IDE is moving the conversation: to be done again there.
    Moving,
    Stopped,
}

pub struct Turn {
    pub fake: Arc<Fake>,
    pub session: Arc<Open>,
    pub client: ConnectionTo<Client>,
    pub stop: CancellationToken,
    steps: Vec<Step>,
    insists: bool,
}

/// Unique among every agent.
pub fn fresh(kind: &str) -> String {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    format!("{kind}-{}", LAST.fetch_add(1, Ordering::Relaxed))
}

impl Turn {
    pub fn new(
        fake: Arc<Fake>,
        session: Arc<Open>,
        client: ConnectionTo<Client>,
        stop: CancellationToken,
        text: &str,
    ) -> Self {
        let mut left = lock(&fake.left);
        let known = left.entry(session.id.clone()).or_default();
        let from_the_ide = text.starts_with("[Message from Overworld, the IDE.");
        let goes_on = text.starts_with("Your last turn was interrupted")
            || (from_the_ide && text.contains("now runs in its own git worktree"));
        let steps = if goes_on {
            std::mem::take(known)
        } else if from_the_ide {
            vec![Step::Say("I read the branch".into())]
        } else {
            text.lines().map(Step::read).collect()
        };
        steps.clone_into(known);
        drop(left);
        let insists = steps.iter().any(|step| matches!(step, Step::Insist));
        Self {
            fake,
            session,
            client,
            stop,
            steps,
            insists,
        }
    }

    pub async fn run(self) -> Result<PromptResponse, Error> {
        for (at, step) in self.steps.iter().enumerate() {
            // A failure does not happen again.
            let fails = matches!(step, Step::Fail(_) | Step::Expire | Step::Die);
            self.leave(&self.steps[at + usize::from(fails)..]);
            let outcome = match self.step(step).await? {
                Outcome::Moving if self.insists => {
                    while !self.stop.is_cancelled() {
                        self.step(step).await?;
                    }
                    Outcome::Stopped
                }
                outcome => outcome,
            };
            match outcome {
                Outcome::Next if !self.stop.is_cancelled() => {}
                Outcome::Next | Outcome::Stopped => {
                    return Ok(PromptResponse::new(StopReason::Cancelled));
                }
                Outcome::Moving => return Ok(PromptResponse::new(StopReason::EndTurn)),
            }
        }
        self.leave(&[]);
        Ok(PromptResponse::new(StopReason::EndTurn))
    }

    fn leave(&self, steps: &[Step]) {
        lock(&self.fake.left).insert(self.session.id.clone(), steps.to_vec());
    }

    fn step<'a>(&'a self, step: &'a Step) -> BoxFuture<'a, Result<Outcome, Error>> {
        async move {
            match step {
                Step::Say(text) => {
                    let message = fresh("message");
                    for part in text.split('|') {
                        self.say(&message, part)?;
                    }
                }
                Step::Write { .. } | Step::Run(_) => return self.call(step, false).await,
                Step::Hasty(step) => return self.call(step, true).await,
                Step::Together(steps) => {
                    let mut together = Outcome::Next;
                    for outcome in join_all(steps.iter().map(|step| self.step(step))).await {
                        match outcome? {
                            Outcome::Next => {}
                            other => together = other,
                        }
                    }
                    return Ok(together);
                }
                Step::Insist => {}
                Step::Open(paths) => {
                    let text = self.session.hook.open_files(paths).await;
                    self.say(&fresh("message"), &text)?;
                }
                Step::Ask => return self.ask().await,
                Step::Withdraw => self.withdraw().await?,
                Step::Pause(point) => tokio::select! {
                    () = self.fake.reach(point) => {}
                    () = self.stop.cancelled() => return Ok(Outcome::Stopped),
                },
                Step::Linger => self.linger()?,
                Step::Deaf => std::future::pending().await,
                Step::Fail(reason) => return Err(Error::internal_error().data(reason.clone())),
                Step::Expire => return Err(Error::auth_required()),
                Step::Die => {
                    self.fake.kill();
                    std::future::pending().await
                }
            }
            Ok(Outcome::Next)
        }
        .boxed()
    }
}
