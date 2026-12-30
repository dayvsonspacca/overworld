//! Home: the threads worked on last, and a place to start another.

use overworld_core::engine::Event;
use overworld_core::model::{MessageBody, Thread, ThreadState};
use rune::{Color, Cursor, Cx, El, col, icon, row, text};
use rune_kit::Skeleton;

use super::new_thread;
use crate::components::{page, problem, state_label, state_mark};
use crate::format::ago_long;
use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// Threads listed, from every project.
const SHOWN: usize = 5;
const ROW: f32 = 64.0;

#[derive(Default)]
pub struct Ui {
    /// Lists the threads that wait for the user and are not among the last ones.
    pub others_open: bool,
}

pub fn on_event(_: &mut State, _: &Event) {}

/// The last threads worked on. Threads delegated to an agent stay with their parent.
fn recent(s: &State) -> impl Iterator<Item = &Thread> {
    s.threads.iter().filter(|x| x.parent.is_none()).take(SHOWN)
}

/// Threads that wait for the user and [`recent`] leaves out.
fn waiting_elsewhere(s: &State) -> Vec<&Thread> {
    let rest = s.threads.iter().filter(|x| x.parent.is_none()).skip(SHOWN);
    rest.filter(|x| x.state == ThreadState::WaitingForUser).collect()
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let mut body = col().w_full().gap(24.0);
    // An error shown beside the control that caused it does not need a second place.
    if let Some(error) = s.error.as_ref().filter(|e| !new_thread::shows(s, e)) {
        body = body.child(problem(t, error, |s| s.error = None));
    }
    if !s.loaded {
        return page(cx, "home", body.child(loading(t)));
    }
    let start = |layer, lines| {
        col().w_full().gap(8.0).child(new_thread::composer(s, t, layer, lines)).children(new_thread::add_problem(s, t))
    };
    if s.threads.is_empty() {
        return page(cx, "home", body.child(first_thread(t)).child(start(layer, 3)));
    }
    let mut list = col().key("recent").role("list").w_full().gap(2.0);
    for x in recent(s) {
        list = list.child(thread_row(s, t, x, x.state == ThreadState::WaitingForUser));
    }
    let others = waiting_elsewhere(s);
    if !others.is_empty() {
        list = list.child(others_row(s, t, &others));
        if s.home.others_open && others.len() > 1 {
            list = list.children(others.into_iter().map(|x| thread_row(s, t, x, false)));
        }
    }
    let threads = col().w_full().gap(12.0).child(heading(t, "Recent threads")).child(list);
    page(cx, "home", body.child(threads).child(start(layer, 1)))
}

fn heading(t: Look, label: &str) -> El {
    text(label.to_owned()).role("heading").font(t.title).color(t.c.text_base).px(12.0)
}

fn first_thread(t: Look) -> El {
    col()
        .w_full()
        .gap(8.0)
        .child(heading(t, "Start your first thread"))
        .child(
            text(
                "Write what you need. Claude reads the project, works on a separate copy of the \
                 code and leaves the changes ready for you to review.",
            )
            .font(t.ty.body)
            .color(t.c.text_muted)
            .px(12.0)
            .w_full()
            .max_w(600.0)
            .wrap(),
        )
}

fn state_color(t: Look, state: &ThreadState) -> Color {
    match state {
        ThreadState::Working => t.working,
        ThreadState::WaitingForUser => t.turn_text,
        ThreadState::Finished => t.done,
        ThreadState::Failed(_) => t.failed,
        ThreadState::Idle => t.c.text_muted,
    }
}

/// What is going on, when the state alone does not say it.
fn detail(s: &State, x: &Thread) -> Option<String> {
    match &x.state {
        ThreadState::Failed(reason) => Some(reason.clone()),
        ThreadState::WaitingForUser => s.messages.get(&x.id)?.iter().rev().find_map(|m| match &m.body {
            MessageBody::Question(q) if q.answer.is_none() => Some(q.text.clone()),
            _ => None,
        }),
        ThreadState::Working | ThreadState::Finished | ThreadState::Idle => None,
    }
}

/// `lit` tints the row, to find it among the others.
fn thread_row(s: &State, t: Look, x: &Thread, lit: bool) -> El {
    let id = x.id;
    let project = s.project(x.project).map(|p| p.name.clone()).unwrap_or_default();
    let detail = detail(s, x);
    let label = format!("{}{}", state_label(&x.state), if detail.is_some() { ":" } else { "" });
    let mut state = row()
        .w_full()
        .gap(5.0)
        .child(text(label).font(t.ty.text_small_medium).color(state_color(t, &x.state)));
    if let Some(detail) = detail {
        state = state.child(text(detail).font(t.ty.text_small).color(t.c.text_muted).shrink().truncate());
    }
    let what = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(x.title.clone())
                .font(t.ty.body_medium)
                .color(t.c.text_base)
                .w_full()
                .truncate()
                .help_when_truncated(x.title.clone()),
        )
        .child(state);
    let place = col()
        .items_end()
        .gap(2.0)
        .child(text(project).font(t.ty.text_small.lh(24.0)).color(t.c.text_muted).max_w(180.0).truncate())
        .child(text(ago_long(s.now, x.updated_at)).font(t.ty.text_small).color(if lit { t.c.text_muted } else { t.c.text_faint }));
    row()
        .key(format!("{id:?}"))
        .role("button")
        .w_full()
        .h(ROW)
        .px(12.0)
        .py(9.0)
        .gap(12.0)
        .radius(t.radius.lg)
        .fill(if lit { t.turn_soft } else { t.turn_soft.alpha(0.0) })
        .hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .on_press(move |s: &mut State| s.open_thread(id))
        .child(row().h(24.0).center_y().child(state_mark(t, &x.state)))
        .child(what)
        .child(place)
}

/// How many threads wait outside the list: opens the only one, or lists them.
fn others_row(s: &State, t: Look, others: &[&Thread]) -> El {
    let (label, glyph) = match others {
        [only] => (format!("One more is waiting for you: {}", only.title), &icons::ARROW_RIGHT),
        _ if s.home.others_open => (format!("{} more are waiting for you", others.len()), &icons::CHEVRON_DOWN),
        _ => (format!("{} more are waiting for you", others.len()), &icons::CHEVRON_RIGHT),
    };
    let only = if let [only] = others { Some(only.id) } else { None };
    let mut line = row()
        .key("others")
        .role("button")
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(t.radius.lg)
        .hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .on_press(move |s: &mut State| match only {
            Some(id) => s.open_thread(id),
            None => s.home.others_open = !s.home.others_open,
        })
        .child(state_mark(t, &ThreadState::WaitingForUser))
        .child(text(label).font(t.ty.ui_medium).color(t.turn_text).shrink().truncate())
        .child(icon(glyph, 14.0).color(t.turn_text));
    if only.is_none() {
        line = line.expanded(s.home.others_open);
    }
    line
}

/// The list's shape while the engine has not answered.
fn loading(t: Look) -> El {
    let bar = |w: f32, h: f32| Skeleton::new().size(w, h).radius(t.radius.sm).color(t.c.layer_02).build(t);
    let row_at = |i: usize| {
        let title = [260.0, 340.0, 300.0, 220.0, 280.0][i % SHOWN];
        row()
            .key(format!("row-{i}"))
            .w_full()
            .h(ROW)
            .px(12.0)
            .py(9.0)
            .gap(12.0)
            .child(row().h(24.0).center_y().child(bar(16.0, 16.0)))
            .child(
                col()
                    .grow(1.0)
                    .gap(2.0)
                    .child(row().h(24.0).center_y().child(bar(title, 14.0)))
                    .child(row().h(18.0).center_y().child(bar(110.0, 11.0))),
            )
            .child(
                col()
                    .items_end()
                    .gap(2.0)
                    .child(row().h(24.0).center_y().child(bar(84.0, 11.0)))
                    .child(row().h(18.0).center_y().child(bar(56.0, 11.0))),
            )
    };
    col()
        .w_full()
        .gap(12.0)
        .label("Loading threads")
        .child(heading(t, "Recent threads"))
        .child(col().w_full().gap(2.0).children((0..SHOWN).map(row_at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn lists_the_last_five_of_every_project_and_leaves_delegated_threads_out() {
        let mut s = demo::state();
        s.threads[0].parent = Some(s.threads[1].id);
        let ids: Vec<_> = recent(&s).map(|x| x.id).collect();
        let expected: Vec<_> = s.threads[1..=SHOWN].iter().map(|x| x.id).collect();
        assert_eq!(ids, expected);
    }

    #[test]
    fn counts_only_the_waiting_threads_that_are_not_listed() {
        let mut s = demo::state();
        for x in &mut s.threads {
            x.state = ThreadState::Idle;
        }
        s.threads[0].state = ThreadState::WaitingForUser;
        assert!(waiting_elsewhere(&s).is_empty());
        s.threads[SHOWN].state = ThreadState::WaitingForUser;
        s.threads[SHOWN + 2].state = ThreadState::WaitingForUser;
        let ids: Vec<_> = waiting_elsewhere(&s).iter().map(|x| x.id).collect();
        assert_eq!(ids, [s.threads[SHOWN].id, s.threads[SHOWN + 2].id]);
    }
}
