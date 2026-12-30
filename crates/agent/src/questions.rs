//! Questions waiting for the user.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{Result, bail};
use overworld_core::model::QuestionId;
use tokio::sync::oneshot;

use crate::process::lock;

/// Says why an answer does not fit the question, in words for the user.
type Check = Box<dyn Fn(&str) -> Result<()> + Send>;

#[derive(Default)]
pub(crate) struct Questions(Mutex<State>);

#[derive(Default)]
struct State {
    /// Changes when everything is cancelled, so a form in progress asks nothing else.
    epoch: u64,
    open: HashMap<QuestionId, Open>,
}

struct Open {
    check: Check,
    reply: oneshot::Sender<String>,
}

impl Questions {
    pub(crate) fn epoch(&self) -> u64 {
        lock(&self.0).epoch
    }

    /// `None` when the questions of `epoch` were cancelled. The receiver fails if they are later.
    pub(crate) fn open(
        &self,
        epoch: u64,
        id: QuestionId,
        check: Check,
    ) -> Option<oneshot::Receiver<String>> {
        let mut state = lock(&self.0);
        if state.epoch != epoch {
            return None;
        }
        let (reply, answer) = oneshot::channel();
        state.open.insert(id, Open { check, reply });
        Some(answer)
    }

    /// An answer that does not fit leaves the question open.
    pub(crate) fn answer(&self, id: QuestionId, answer: String) -> Result<()> {
        const GONE: &str = "Esta pergunta não está mais aberta";

        let mut state = lock(&self.0);
        let Some(open) = state.open.get(&id) else {
            bail!(GONE)
        };
        if !open.reply.is_closed() {
            (open.check)(&answer)?;
        }
        let sent = state.open.remove(&id).map(|open| open.reply.send(answer));
        if !matches!(sent, Some(Ok(()))) {
            bail!(GONE);
        }
        Ok(())
    }

    /// Whether it was still open.
    pub(crate) fn forget(&self, id: QuestionId) -> bool {
        lock(&self.0).open.remove(&id).is_some()
    }

    /// Returns the ones that were open.
    pub(crate) fn cancel_all(&self) -> Vec<QuestionId> {
        let mut state = lock(&self.0);
        state.epoch += 1;
        state.open.drain().map(|(id, _)| id).collect()
    }
}
