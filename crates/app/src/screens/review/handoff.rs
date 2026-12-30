//! Handing the work over: which step it is at, and what may be done next.

use overworld_core::engine::Command;
use overworld_core::model::{Delivery, Thread, ThreadId, ThreadState};
use rune::TextEdit;

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Deliver(Delivery),
    /// Sends the thread's branch.
    Push,
    /// Brings what the other machine sent to the branch.
    Pull,
    /// Sends the local `main` after a merge.
    PushMain,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Closed,
    /// Choosing how to deliver.
    Form,
    Running(Action),
    Done(Action, String),
    Failed(Action, String),
}

#[derive(Default)]
pub struct Handoff {
    pub stage: Stage,
    /// `None` until the user picks, so the default can follow the project.
    how: Option<Delivery>,
    pub message: TextEdit,
    /// Delivered, and nothing changed since.
    pub delivered: bool,
}

impl Handoff {
    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(self.stage, Stage::Running(_))
    }

    /// Whether the form is on screen, with or without the error of the last try.
    #[must_use]
    pub fn is_choosing(&self) -> bool {
        matches!(self.stage, Stage::Form | Stage::Failed(Action::Deliver(_), _))
    }

    pub fn delivered(&mut self, result: &Result<String, String>) {
        let how = match self.stage {
            Stage::Running(Action::Deliver(how)) => how,
            _ => self.how.unwrap_or(Delivery::PullRequest),
        };
        self.delivered = result.is_ok();
        if self.delivered {
            // The next delivery is about other work.
            self.message = TextEdit::default();
        }
        self.settle(Action::Deliver(how), result);
    }

    pub fn pushed(&mut self, result: &Result<String, String>) {
        let action = match self.stage {
            Stage::Running(action @ (Action::Push | Action::Pull | Action::PushMain)) => action,
            _ => Action::Push,
        };
        self.settle(action, result);
    }

    fn settle(&mut self, action: Action, result: &Result<String, String>) {
        self.stage = match result {
            Ok(done) => Stage::Done(action, done.clone()),
            Err(error) => Stage::Failed(action, error.clone()),
        };
    }
}

/// Whether the thread's project has somewhere to send branches to.
#[must_use]
pub fn has_remote(s: &State, thread: ThreadId) -> bool {
    s.thread(thread).and_then(|t| s.project(t.project)).is_some_and(|p| p.remote.is_some())
}

/// How the thread will be delivered if the user agrees now.
#[must_use]
pub fn chosen(s: &State, thread: ThreadId) -> Delivery {
    match s.review.get(thread).and_then(|r| r.handoff.how) {
        _ if !has_remote(s, thread) => Delivery::Merge,
        Some(how) => how,
        None => Delivery::PullRequest,
    }
}

pub fn choose(s: &mut State, thread: ThreadId, how: Delivery) {
    s.review.of(thread).handoff.how = Some(how);
}

/// Opens the form, with a message to start from.
pub fn open(s: &mut State, thread: ThreadId) {
    let title = s.thread(thread).map(default_message).unwrap_or_default();
    let handoff = &mut s.review.of(thread).handoff;
    if handoff.message.text.trim().is_empty() {
        handoff.message = TextEdit::new(&title);
    }
    handoff.message.focused = true;
    handoff.stage = Stage::Form;
}

pub fn close(s: &mut State, thread: ThreadId) {
    let handoff = &mut s.review.of(thread).handoff;
    handoff.message.focused = false;
    handoff.stage = Stage::Closed;
}

/// The thread's title as the first line of a commit.
fn default_message(thread: &Thread) -> String {
    let line = thread.title.lines().next().unwrap_or_default().trim();
    let line = line.trim_end_matches(['.', '…', ':', ',', ' ']);
    let mut letters = line.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

/// Why nothing can be handed over right now, if so.
#[must_use]
pub fn busy(s: &State, thread: ThreadId) -> Option<&'static str> {
    if s.thread(thread).is_some_and(|t| t.state == ThreadState::Working) {
        return Some("Espere o agente terminar o turno");
    }
    s.review.get(thread).is_some_and(|r| r.handoff.is_running()).then_some("Espere a entrega em andamento")
}

pub fn deliver(s: &mut State, thread: ThreadId) {
    if busy(s, thread).is_some() {
        return;
    }
    let how = chosen(s, thread);
    let handoff = &mut s.review.of(thread).handoff;
    let message = handoff.message.text.trim().to_owned();
    if message.is_empty() {
        return;
    }
    handoff.message.focused = false;
    handoff.stage = Stage::Running(Action::Deliver(how));
    s.send(Command::Deliver { thread, how, message });
}

/// Starts a step that needs no more answers. Delivering again sends the same message.
pub fn run(s: &mut State, thread: ThreadId, action: Action) {
    let command = match action {
        Action::Deliver(_) => return deliver(s, thread),
        Action::Push => Command::Push { thread },
        Action::Pull => Command::PullBranch { thread },
        Action::PushMain => Command::PushMain { thread },
    };
    // Sending `main` does not touch what the agent is editing.
    let free = match action {
        Action::PushMain => !s.review.of(thread).handoff.is_running(),
        _ => busy(s, thread).is_none(),
    };
    if !free {
        return;
    }
    s.review.of(thread).handoff.stage = Stage::Running(action);
    s.send(command);
}

/// The contract carries errors as text, so these read it. Unsure, they say no, and the text
/// alone tells the user what to do.
#[must_use]
pub fn is_conflict(error: &str) -> bool {
    error.to_lowercase().contains("conflit")
}

/// Both machines changed the branch.
#[must_use]
pub fn is_diverged(error: &str) -> bool {
    let error = error.to_lowercase();
    ["dois pcs", "outro pc", "diverg", "mudanças do remoto", "não estão neste pc", "non-fast-forward", "fetch first"]
        .iter()
        .any(|words| error.contains(words))
}

/// Asks the agent to solve a conflict in its own folder, where nothing else is at risk.
pub fn ask_to_resolve(s: &mut State, thread: ThreadId, action: Action, error: &str) {
    let branch = s.thread(thread).and_then(|t| t.worktree.as_ref()).map(|w| w.branch.clone()).unwrap_or_default();
    let (what, bring) = match action {
        Action::Pull | Action::Push => {
            ("Trazer as mudanças do remoto deu conflito", format!("Traga `origin/{branch}` para esta branch"))
        }
        Action::Deliver(_) | Action::PushMain => {
            ("O merge na `main` deu conflito", "Traga a `main` para esta branch".to_owned())
        }
    };
    let text = format!(
        "{what}:\n\n{}\n\n{bring}, resolva os conflitos mantendo a intenção dos dois lados e rode os testes. \
         Não mexa na `main` e não envie nada: eu entrego depois.",
        error.trim()
    );
    close(s, thread);
    s.send(Command::SendPrompt { thread, text, images: Vec::new() });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use overworld_core::engine::Event;
    use overworld_core::model::MessageBody;

    use super::*;
    use crate::demo;

    fn login() -> (State, ThreadId) {
        let mut s = demo::state();
        let id = demo::thread_named(&s, "Tela de login").unwrap();
        s.open_thread(id);
        s.pump();
        (s, id)
    }

    fn stage(s: &State, id: ThreadId) -> &Stage {
        &s.review.get(id).unwrap().handoff.stage
    }

    #[test]
    fn nothing_is_handed_over_while_the_agent_works() {
        let (mut s, id) = login();
        open(&mut s, id);
        s.threads.iter_mut().find(|t| t.id == id).unwrap().state = ThreadState::Working;
        deliver(&mut s, id);
        assert_eq!(*stage(&s, id), Stage::Form);
        run(&mut s, id, Action::Push);
        assert_eq!(*stage(&s, id), Stage::Form);
        assert!(!s.pump(), "nothing was sent");
    }

    #[test]
    fn a_merge_is_delivered_and_then_sent() {
        let (mut s, id) = login();
        open(&mut s, id);
        assert_eq!(s.review.get(id).unwrap().handoff.message.text, "Tela de login");
        assert_eq!(chosen(&s, id), Delivery::PullRequest);
        choose(&mut s, id, Delivery::Merge);
        deliver(&mut s, id);
        assert_eq!(*stage(&s, id), Stage::Running(Action::Deliver(Delivery::Merge)));
        s.pump();
        assert!(matches!(stage(&s, id), Stage::Done(Action::Deliver(Delivery::Merge), _)));
        run(&mut s, id, Action::PushMain);
        s.pump();
        assert_eq!(*stage(&s, id), Stage::Done(Action::PushMain, "main".into()));
    }

    #[test]
    fn a_failure_keeps_the_form_and_its_message() {
        let (mut s, id) = login();
        open(&mut s, id);
        s.review.of(id).handoff.message = TextEdit::new("Guarda a sessão no Redis");
        s.review.of(id).handoff.stage = Stage::Running(Action::Deliver(Delivery::Merge));
        s.apply(Event::Delivered { thread: id, result: Err("Há conflito em src/sessao.rs.".into()) });
        let handoff = &s.review.get(id).unwrap().handoff;
        assert!(handoff.is_choosing() && !handoff.delivered);
        assert_eq!(handoff.message.text, "Guarda a sessão no Redis");

        ask_to_resolve(&mut s, id, Action::Deliver(Delivery::Merge), "Há conflito em src/sessao.rs.");
        s.pump();
        let asked = s.messages[&id].iter().any(|m| {
            matches!(&m.body, MessageBody::User { text } if text.contains("src/sessao.rs") && text.contains("Traga a `main`"))
        });
        assert!(asked && *stage(&s, id) == Stage::Closed);
    }

    #[test]
    fn without_a_remote_only_the_merge_is_left() {
        let (mut s, id) = login();
        s.projects.iter_mut().for_each(|p| p.remote = None);
        choose(&mut s, id, Delivery::PullRequest);
        assert_eq!(chosen(&s, id), Delivery::Merge);
    }

    #[test]
    fn errors_are_told_apart_by_their_words() {
        assert!(is_conflict("O merge deu CONFLITO em a.rs"));
        assert!(is_diverged("A branch mudou nos dois PCs."));
        assert!(!is_diverged("O remoto recusou o seu acesso. Confira a chave SSH."));
    }
}
