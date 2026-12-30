//! Review: the thread's diff, line comments and delivery.

mod changes;
mod comments;
mod deliver;
mod diff;
mod handoff;
mod header;
pub mod samples;

use std::collections::HashMap;

use overworld_core::engine::{Command, Event};
use overworld_core::model::{FileDiff, MessageBody, ThreadId, ThreadState, Tool, ToolKind, ToolState};
use rune::{Cx, El, TextEdit, Tx, col, el, row, text};
use rune_kit::diff::{DiffMode, DiffState, LineRange};
use rune_kit::{Button, ControlSize};

use crate::components::problem;
use crate::state::{Route, State};
use crate::theme::Look;
use changes::{Changes, Spot};

/// From this width on, two columns of code fit side by side.
const SPLIT: f32 = 840.0;
/// Under this one, only the new line numbers show.
const NARROW: f32 = 620.0;
/// Under this one, the header drops words.
const TIGHT: f32 = 500.0;

#[derive(Default)]
pub struct Ui {
    threads: HashMap<ThreadId, Review>,
    /// Side by side, whenever there is room.
    split: bool,
    /// The panel's, once it was laid out.
    width: f32,
    files_open: bool,
    filter: TextEdit,
    /// Stand-ins for a diff or a comment that is not there.
    no_diff: DiffState,
    nowhere: TextEdit,
}

#[derive(Default)]
struct Review {
    /// Lines added and removed, known even when the diff itself was not kept.
    totals: Option<(usize, usize)>,
    changes: Option<Changes>,
    comments: comments::Comments,
    handoff: handoff::Handoff,
    /// A diff was asked for. `again` if the files changed since.
    asked: bool,
    again: bool,
    error: Option<String>,
    /// Where to scroll once a newer diff is on screen, and how many times that happened.
    back_to: Option<Spot>,
    refreshes: u64,
}

impl Review {
    fn place_comments(&mut self) {
        if let Some(changes) = &mut self.changes {
            self.comments.place(changes);
        }
    }

    fn arrived(&mut self, files: Vec<FileDiff>, mode: DiffMode) {
        let Some(changes) = &mut self.changes else {
            self.changes = Some(Changes::new(files, mode));
            return self.place_comments();
        };
        let top = changes.top();
        let was = top.as_ref().and_then(|spot| changes.index(&spot.path));
        let Some(moves) = changes.refresh(files) else { return };
        self.handoff.delivered = false;
        self.comments.follow(&moves, changes);
        self.comments.place(changes);
        self.back_to = top.map(|spot| Spot { at: moves.follow(&spot.path, spot.at), ..spot });
        if self.back_to.is_some() && was.is_some() {
            self.refreshes += 1;
        }
    }
}

impl Ui {
    /// Lines added and removed in `thread`, once its diff is known.
    pub fn totals(&self, thread: ThreadId) -> Option<(usize, usize)> {
        self.get(thread)?.totals
    }

    fn get(&self, thread: ThreadId) -> Option<&Review> {
        self.threads.get(&thread)
    }

    fn of(&mut self, thread: ThreadId) -> &mut Review {
        self.threads.entry(thread).or_default()
    }

    fn files(&self, thread: ThreadId) -> &[FileDiff] {
        self.get(thread).and_then(|r| r.changes.as_ref()).map_or(&[], Changes::files)
    }

    fn diff(&self, thread: ThreadId) -> &DiffState {
        self.get(thread).and_then(|r| r.changes.as_ref()).map_or(&self.no_diff, |c| &c.diff)
    }

    fn diff_mut(&mut self, thread: ThreadId) -> &mut DiffState {
        match self.threads.get_mut(&thread).and_then(|r| r.changes.as_mut()) {
            Some(changes) => &mut changes.diff,
            None => &mut self.no_diff,
        }
    }

    fn comment(&mut self, thread: ThreadId, lines: LineRange) {
        let review = self.of(thread);
        if let Some(changes) = &mut review.changes {
            review.comments.start(changes, lines);
            changes.diff.set_selection(None);
        }
        review.place_comments();
    }

    fn mode(&self) -> DiffMode {
        if self.split && self.width >= SPLIT { DiffMode::Split } else { DiffMode::Unified }
    }

    fn set_split(&mut self, on: bool) {
        self.split = on;
        self.apply_mode();
    }

    fn resized(&mut self, width: f32) {
        self.width = width;
        self.apply_mode();
    }

    fn apply_mode(&mut self) {
        let mode = self.mode();
        for changes in self.threads.values_mut().filter_map(|r| r.changes.as_mut()) {
            changes.diff.set_mode(mode);
        }
    }
}

/// How the review uses the width it has.
#[derive(Clone, Copy)]
struct Fit {
    split: bool,
    narrow: bool,
    tight: bool,
}

/// Asks for the diff, once at a time.
fn ask(s: &mut State, thread: ThreadId) {
    let review = s.review.of(thread);
    if std::mem::replace(&mut review.asked, true) {
        review.again = true;
        return;
    }
    s.send(Command::LoadDiff { thread });
}

fn has_worktree(s: &State, thread: ThreadId) -> bool {
    s.thread(thread).is_some_and(|t| t.worktree.is_some())
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        // The thread was opened. The header shows the size of the change even with the tool closed.
        Event::Messages { thread, .. } => {
            if has_worktree(s, *thread) && !s.review.get(*thread).is_some_and(|r| r.asked) {
                ask(s, *thread);
            }
        }
        Event::ThreadChanged(thread) => {
            let worked = s.thread(thread.id).is_some_and(|t| t.state == ThreadState::Working);
            if worked && thread.state != ThreadState::Working && thread.worktree.is_some() {
                ask(s, thread.id);
            }
        }
        Event::MessageChanged { thread, message } => {
            let edited = matches!(&message.body, MessageBody::Tool(call) if call.kind == ToolKind::Edit && call.state == ToolState::Done);
            let on_screen = s.route == Route::Thread(*thread) && s.open_tool() == Some(Tool::Review);
            if edited && on_screen {
                ask(s, *thread);
            }
        }
        Event::Diff { thread, files } => arrived(s, *thread, files),
        Event::Delivered { thread, result } => s.review.of(*thread).handoff.delivered(result),
        Event::Pushed { thread, result } => {
            s.review.of(*thread).handoff.pushed(result);
            // Pulling brings changes.
            if result.is_ok() {
                ask(s, *thread);
            }
        }
        // The contract has no error of its own for a diff.
        Event::Error(error) => {
            let mut again = Vec::new();
            for (thread, review) in s.review.threads.iter_mut().filter(|(_, r)| r.asked) {
                review.asked = false;
                review.error = Some(error.clone());
                if std::mem::take(&mut review.again) {
                    again.push(*thread);
                }
            }
            // The error may be about something else, and the files did change.
            for thread in again {
                ask(s, thread);
            }
        }
        _ => {}
    }
}

fn arrived(s: &mut State, thread: ThreadId, files: &[FileDiff]) {
    // The text of a diff is only kept while its tool is open.
    let wanted = s.shell.tools.get(&thread) == Some(&Tool::Review);
    let mode = s.review.mode();
    let review = s.review.of(thread);
    let sum = files.iter().fold((0, 0), |(a, r), f| (a + f.added, r + f.removed));
    review.totals = (!files.is_empty()).then_some(sum);
    review.error = None;
    review.asked = false;
    if wanted || review.changes.is_some() {
        review.arrived(files.to_vec(), mode);
    }
    if std::mem::take(&mut review.again) {
        ask(s, thread);
    }
}

/// The tool was just shown for `thread`.
pub fn opened(s: &mut State, thread: ThreadId) {
    let review = s.review.of(thread);
    review.back_to = review.changes.as_ref().and_then(Changes::top);
    review.refreshes += u64::from(review.back_to.is_some());
    if has_worktree(s, thread) {
        reload(s, thread);
    }
}

/// Asks again even if an answer is on its way, in case it never comes.
fn reload(s: &mut State, thread: ThreadId) {
    s.review.of(thread).asked = false;
    ask(s, thread);
}

pub fn view(s: &State, t: Look, _: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let Some(thread) = s.current() else { return col() };
    let id = thread.id;
    // Before the first layout, the usual width of the panel.
    let width = if s.review.width > 0.0 { s.review.width } else { NARROW };
    let fit = Fit { split: width >= SPLIT, narrow: width < NARROW, tight: width < TIGHT };
    let mut page = col()
        .key("review")
        .w_full()
        .h_full()
        .on_layout(|s: &mut State, r: [f32; 4]| s.review.resized(r[2]))
        .child(header::view(s, t, thread, fit, layer));
    let review = s.review.get(id);
    let changes = review.and_then(|r| r.changes.as_ref());
    if let Some(changes) = changes {
        let strays = review.map(|r| r.comments.stray(changes)).unwrap_or_default();
        page = page.children(strays.into_iter().map(|(comment, path)| comments::stray(s, t, id, comment, path)));
    }
    let error = review.and_then(|r| r.error.as_deref());
    let body = match (changes, error) {
        _ if thread.worktree.is_none() => empty(
            t,
            "Nada mudou ainda",
            "O que o agente editar aparece aqui, para você comentar as linhas que quer diferentes e entregar o trabalho.",
        ),
        (Some(changes), _) if !changes.files().is_empty() => {
            let stale = error.map(|e| {
                row().w_full().padding(8.0).child(problem(t, &format!("As mudanças podem estar desatualizadas. {e}"), |s| {
                    if let Route::Thread(id) = s.route {
                        s.review.of(id).error = None;
                    }
                }))
            });
            col().w_full().grow(1.0).min_h(0.0).children(stale).child(diff::view(s, t, id, fit)).children(return_to(review, id))
        }
        (_, Some(error)) => empty(t, "Não deu para ler as mudanças", error).child(row().pt(4.0).child(
            Button::new("Tentar de novo")
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut State| {
                    s.review.of(id).error = None;
                    reload(s, id);
                })
                .build(t)
                .key("retry"),
        )),
        (Some(_), None) => empty(
            t,
            "Nada mudou ainda",
            "A worktree desta thread está igual ao ponto de onde a branch saiu. O que o agente editar aparece aqui.",
        ),
        (None, None) => diff::loading(t),
    };
    page.child(body.grow(1.0).min_h(0.0)).children(deliver::view(s, t, id))
}

/// Scrolls back to where the user was. A new key per refresh makes it run once for each.
fn return_to(review: Option<&Review>, thread: ThreadId) -> Option<El> {
    let review = review.filter(|r| r.back_to.is_some())?;
    Some(el().key(format!("back-{}-{}", thread.0, review.refreshes)).size(0.0, 0.0).on_mount(move |s: &mut State, tx: &mut Tx| {
        let review = s.review.of(thread);
        if let (Some(spot), Some(changes)) = (review.back_to.take(), &mut review.changes)
            && let Some(file) = changes.index(&spot.path)
        {
            changes.diff.scroll_to_line(file, spot.at, tx);
        }
    }))
}

fn empty(t: Look, title: &str, words: &str) -> El {
    col()
        .key("empty")
        .w_full()
        .px(16.0)
        .pt(24.0)
        .gap(8.0)
        .items_start()
        .child(text(title.to_owned()).font(t.ty.ui_medium).color(t.c.text_base))
        .child(text(words.to_owned()).font(t.ty.ui).color(t.c.text_muted).w_full().max_w(480.0).wrap_anywhere())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::screens::shell;

    fn login() -> (State, ThreadId) {
        let mut s = demo::state();
        let id = demo::thread_named(&s, "Tela de login").unwrap();
        s.open_thread(id);
        s.pump();
        (s, id)
    }

    #[test]
    fn opening_a_thread_tells_the_size_and_keeps_no_text() {
        let (mut s, id) = login();
        assert_eq!(s.review.totals(id), Some((36, 17)));
        assert!(s.review.get(id).unwrap().changes.is_none());
        shell::show_tool(&mut s, Tool::Review);
        s.pump();
        assert_eq!(s.review.files(id).len(), 4);
    }

    #[test]
    fn a_thread_without_a_worktree_is_not_asked_for() {
        let mut s = demo::state();
        let id = demo::thread_named(&s, "Como o Rune").unwrap();
        s.open_thread(id);
        shell::show_tool(&mut s, Tool::Review);
        s.pump();
        assert!(!s.review.get(id).unwrap().asked);
        assert_eq!(s.review.totals(id), None);
    }

    #[test]
    fn one_diff_is_asked_for_at_a_time() {
        let (mut s, id) = login();
        s.review.of(id).asked = true;
        ask(&mut s, id);
        ask(&mut s, id);
        assert!(!s.pump(), "nothing was sent");
        s.apply(Event::Diff { thread: id, files: Vec::new() });
        assert!(s.review.get(id).unwrap().asked, "asked once more for what changed meanwhile");
        s.pump();
        let review = s.review.get(id).unwrap();
        assert!(!review.asked && !review.again);
    }

    #[test]
    fn a_failed_refresh_keeps_the_diff() {
        let (mut s, id) = login();
        shell::show_tool(&mut s, Tool::Review);
        s.pump();
        s.review.of(id).asked = true;
        s.apply(Event::Error("O disco está cheio.".into()));
        let review = s.review.get(id).unwrap();
        assert!(review.changes.is_some() && review.error.is_some() && !review.asked);

        (s.review.of(id).asked, s.review.of(id).again) = (true, true);
        s.apply(Event::Error("O agente não respondeu.".into()));
        assert!(s.pump(), "what changed meanwhile is still asked for");
        assert!(s.review.get(id).unwrap().error.is_none());
    }
}
