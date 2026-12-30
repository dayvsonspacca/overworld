//! "Sair": asks first when an agent is working or changes exist only on this machine.

use std::time::Duration;

use overworld_core::engine::Command;
use overworld_core::model::{Thread, ThreadId, ThreadState, WorktreeInfo};
use rune::{El, Tx, WakeKey, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Spinner};

use crate::components::state_mark;
use crate::format::count;
use crate::state::{Effect, State};
use crate::theme::Look;

/// Checking the worktrees is usually faster than this, and then nothing flashes on screen.
const PATIENCE: Duration = Duration::from_millis(350);
const WAKE: WakeKey = WakeKey::new(0x71_75_69_74);
/// Threads named before "e mais 3".
const NAMED: usize = 4;

/// The user wants to leave.
#[derive(Default)]
pub struct Ask {
    /// The window's clock when the question may show even without the answer.
    patience_ends: f64,
    visible: bool,
    /// Threads whose changes were not pushed. `None` while the engine checks.
    unsent: Option<Vec<Unsent>>,
}

struct Unsent {
    thread: ThreadId,
    files: usize,
    commits: usize,
}

fn working(s: &State) -> impl Iterator<Item = &Thread> {
    s.threads.iter().filter(|t| t.state == ThreadState::Working)
}

pub fn request(s: &mut State, tx: &mut Tx) {
    let busy = working(s).next().is_some();
    let has_worktrees = s.threads.iter().any(|t| t.worktree.is_some());
    if !busy && !has_worktrees {
        tx.quit();
        return;
    }
    s.desktop.quit = Some(Ask {
        patience_ends: tx.clock() + PATIENCE.as_secs_f64(),
        visible: false,
        unsent: (!has_worktrees).then(Vec::new),
    });
    if busy {
        show(s);
    } else {
        tx.wake_after_key(WAKE, PATIENCE);
    }
    if has_worktrees {
        s.send(Command::ListWorktrees);
    }
}

fn show(s: &mut State) {
    if let Some(ask) = &mut s.desktop.quit
        && !ask.visible
    {
        ask.visible = true;
        s.effects.push(Effect::ShowWindow);
    }
}

/// Called with the window's clock. Returns whether the question appeared.
pub fn tick(s: &mut State, clock: f64) -> bool {
    let due = s.desktop.quit.as_ref().is_some_and(|ask| !ask.visible && clock >= ask.patience_ends);
    if due {
        show(s);
    }
    due
}

/// The engine answered what exists in each worktree.
pub fn checked(s: &mut State, rows: &[WorktreeInfo]) {
    let busy = working(s).next().is_some();
    let Some(ask) = &mut s.desktop.quit else { return };
    let unsent: Vec<Unsent> = rows
        .iter()
        .filter(|w| w.uncommitted_files > 0 || w.unpushed_commits > 0)
        .filter_map(|w| Some(Unsent { thread: w.thread?, files: w.uncommitted_files, commits: w.unpushed_commits }))
        .collect();
    let nothing_to_say = unsent.is_empty() && !busy;
    ask.unsent = Some(unsent);
    if nothing_to_say {
        s.desktop.quit = None;
        s.effects.push(Effect::Quit);
    } else {
        show(s);
    }
}

fn cancel(s: &mut State) {
    s.desktop.quit = None;
}

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) {
    let Some(ask) = s.desktop.quit.as_ref().filter(|ask| ask.visible) else { return };
    let busy: Vec<&Thread> = working(s).collect();
    let mut body = col().w_full().px(17.0).pb(18.0).gap(20.0);
    if !busy.is_empty() {
        let title = if busy.len() == 1 { "Sair interrompe este agente" } else { "Sair interrompe estes agentes" };
        body = body.child(section(t, title, busy.len(), busy.iter().map(|x| line(t, x, String::new()))));
    }
    match &ask.unsent {
        None => {
            body = body.child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(Spinner::new().size(14.0).build(t))
                    .child(text("Conferindo se há mudanças não subidas").font(t.ty.ui).color(t.c.text_muted)),
            );
        }
        Some(unsent) if !unsent.is_empty() => {
            let rows = unsent.iter().filter_map(|u| Some(line(t, s.thread(u.thread)?, missing(u))));
            body = body.child(section(t, "Mudanças que só existem neste computador", unsent.len(), rows));
        }
        Some(_) => {}
    }
    let footer = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(Button::new("Continuar aberto").variant(ButtonVariant::Ghost).on_press(cancel).build(t).key("quit-stay"))
        .child(
            Button::new(if busy.is_empty() { "Sair" } else { "Interromper e sair" })
                .variant(ButtonVariant::Contrast)
                .on_press(|_: &mut State, tx: &mut Tx| tx.quit())
                .build(t)
                .key("quit-leave"),
        );
    Dialog::alert("quit", "Sair do Overworld?")
        .open(true)
        .fit()
        .width(460.0)
        .close_button(false)
        .on_close(cancel)
        .child(body)
        .footer(footer)
        .build(t, layer);
}

fn missing(u: &Unsent) -> String {
    let files = (u.files > 0).then(|| count(u.files, "arquivo sem commit", "arquivos sem commit"));
    let commits = (u.commits > 0).then(|| count(u.commits, "commit não subido", "commits não subidos"));
    files.into_iter().chain(commits).collect::<Vec<_>>().join(", ")
}

fn section(t: Look, title: &'static str, n: usize, rows: impl Iterator<Item = El>) -> El {
    let block = col()
        .key(title)
        .w_full()
        .gap(6.0)
        .child(text(title).font(t.ty.text_small_medium).color(t.c.text_muted))
        .children(rows.take(NAMED));
    if n > NAMED {
        block.child(text(format!("e mais {}", n - NAMED)).font(t.ty.text_small).color(t.c.text_faint).ml(26.0))
    } else {
        block
    }
}

fn line(t: Look, x: &Thread, detail: String) -> El {
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(x.title.clone()).font(t.ty.ui).color(t.c.text_base).truncate());
    if !detail.is_empty() {
        words = words.child(text(detail).font(t.ty.text_small).color(t.c.text_muted));
    }
    row().w_full().gap(10.0).child(row().h(20.0).center_y().child(state_mark(t, &x.state))).child(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn asked(s: &mut State) -> Tx {
        let mut tx = Tx::default();
        request(s, &mut tx);
        tx
    }

    #[test]
    fn a_working_agent_is_told_at_once() {
        let mut s = demo::state();
        asked(&mut s);
        assert!(s.desktop.quit.as_ref().is_some_and(|ask| ask.visible));
        assert_eq!(s.effects, [Effect::ShowWindow]);
    }

    #[test]
    fn unsent_changes_ask_and_clean_worktrees_do_not() {
        let mut s = demo::state();
        for x in &mut s.threads {
            x.state = ThreadState::Idle;
        }
        asked(&mut s);
        assert!(s.desktop.quit.as_ref().is_some_and(|ask| !ask.visible));
        s.pump();
        assert!(s.desktop.quit.as_ref().is_some_and(|ask| ask.visible));

        s.effects.clear();
        checked(&mut s, &[]);
        assert!(s.desktop.quit.is_none());
        assert_eq!(s.effects, [Effect::Quit]);
    }

    #[test]
    fn a_slow_check_shows_the_question_anyway() {
        let mut s = demo::state();
        for x in &mut s.threads {
            x.state = ThreadState::Idle;
        }
        asked(&mut s);
        assert!(!tick(&mut s, 0.1));
        assert!(tick(&mut s, 0.4));
        assert!(!tick(&mut s, 0.5));
    }
}
