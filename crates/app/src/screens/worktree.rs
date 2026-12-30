//! Worktree: every worktree, and which ones can go.

mod bar;
mod cleaning;
mod confirm;
mod list;
pub mod samples;

use overworld_core::engine::{Command, Event, UnreadableProject};
use overworld_core::model::{ThreadId, ThreadState, Tool, WorktreeInfo};
use rune::{Cx, El, col, row, text};
use rune_kit::{Button, ControlSize};

use self::cleaning::Cleaning;
use super::shell;
use crate::components::icon_button;
use crate::format::{bytes, count};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// Same as the header of the thread beside it, so the two lines meet.
const HEADER: f32 = 48.0;
/// Under this width what is pending goes below the branch.
const NARROW: f32 = 540.0;

#[derive(Default)]
pub struct Ui {
    listing: Listing,
    /// Projects whose worktrees may be out of date, and why.
    unreadable: Vec<UnreadableProject>,
    cleaning: Cleaning,
    menu: Option<list::Menu>,
}

#[derive(Default)]
enum Listing {
    #[default]
    Loading,
    Ready(Vec<WorktreeInfo>),
    Failed(String),
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Worktrees { worktrees, unreadable } => {
            let mut rows = worktrees.clone();
            // Not being able to look does not mean that they are gone.
            let lost = |w: &&WorktreeInfo| unreadable.iter().any(|u| u.project == w.project);
            rows.extend(cleaning::rows(s).iter().filter(lost).cloned());
            cleaning::listed(&mut s.worktree.cleaning, &rows);
            s.worktree.listing = Listing::Ready(rows);
            s.worktree.unreadable.clone_from(unreadable);
            // Said here already, so not over the whole window too.
            if s.open_tool() == Some(Tool::Worktree) && s.error == s.worktree.cleaning.error {
                s.error = None;
            }
        }
        Event::Error { command: Some(Command::RemoveWorktrees { .. }), message } => {
            cleaning::failed(&mut s.worktree.cleaning, message);
        }
        Event::Error { command: Some(Command::ListWorktrees), message } => {
            cleaning::list_failed(&mut s.worktree.cleaning, message);
            if matches!(s.worktree.listing, Listing::Loading) {
                s.worktree.listing = Listing::Failed(message.clone());
            }
        }
        Event::ThreadChanged(now) => {
            let ended = now.state != ThreadState::Working
                && s.thread(now.id).is_some_and(|before| before.state == ThreadState::Working);
            if ended && s.open_tool() == Some(Tool::Worktree) {
                refresh(s);
            }
        }
        _ => {}
    }
}

/// The tool was just shown for `thread`.
pub fn opened(s: &mut State, _: ThreadId) {
    if s.worktree.cleaning.running.is_none() {
        (s.worktree.cleaning.done, s.worktree.cleaning.error) = (None, None);
    }
    refresh(s);
}

/// The list on screen stays until the new one arrives.
fn refresh(s: &mut State) {
    if matches!(s.worktree.listing, Listing::Failed(_)) {
        s.worktree.listing = Listing::Loading;
    }
    cleaning::refresh(s);
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let narrow = cx.layout_with("worktree", |r| r[2] < NARROW).unwrap_or(false);
    let body = match &s.worktree.listing {
        Listing::Loading => list::loading(t),
        Listing::Failed(error) => message(t, "Could not list the worktrees", error).child(
            Button::new("Try again")
                .control_size(ControlSize::Small)
                .on_press(|s: &mut State| refresh(s))
                .build(t)
                .key("retry-worktrees"),
        ),
        Listing::Ready(rows) if rows.is_empty() && !s.worktree.unreadable.is_empty() => {
            message(t, "Could not read the projects", &unread(s))
        }
        Listing::Ready(rows) if rows.is_empty() => message(
            t,
            "No worktrees",
            "Overworld creates one when a thread is about to change code, so its work stays apart from yours.",
        ),
        Listing::Ready(_) => list::view(s, t, narrow, layer),
    };
    let partial = matches!(&s.worktree.listing, Listing::Ready(rows) if !rows.is_empty())
        && !s.worktree.unreadable.is_empty();
    let partial = partial.then(|| {
        row()
            .key("unreadable")
            .w_full()
            .px(16.0)
            .py(8.0)
            .child(text(unread(s)).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap_anywhere())
    });
    confirm::view(s, t, layer);
    col()
        .key("worktree")
        .w_full()
        .h_full()
        .child(header(s, t))
        .children(partial)
        .child(col().w_full().grow(1.0).min_h(0.0).child(body))
        .children(bar::view(s, t))
}

/// Which projects could not be read, and why.
fn unread(s: &State) -> String {
    let lines = s.worktree.unreadable.iter().map(|u| {
        let name = s.project(u.project).map_or("A project", |p| p.name.as_str());
        format!("Could not read {name}: {}", u.reason)
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn header(s: &State, t: Look) -> El {
    let rows = cleaning::rows(s);
    let total = (!rows.is_empty()).then(|| {
        let size = bytes(rows.iter().map(|w| w.size_bytes).sum());
        let words = format!("{}, {size} on disk", count(rows.len(), "folder", "folders"));
        text(words).font(t.ty.text_small.features("'tnum' 1")).color(t.c.text_muted).truncate()
    });
    row()
        .w_full()
        .h(HEADER)
        .pl(16.0)
        .pr(10.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(text("Worktrees").font(t.ty.ui_medium).color(t.c.text_base))
        .child(row().grow(1.0).min_w(0.0).children(total))
        .child(icon_button(t, &icons::RETRY, "Refresh the list", |s, _| refresh(s)))
        .child(icon_button(t, &icons::CLOSE, "Close Worktrees", |s, _| shell::hide_tool(s)))
}

/// A state of the whole list, in the middle of it.
fn message(t: Look, title: &str, detail: &str) -> El {
    let line = |words: &str| text(words.to_owned()).w_full().max_w(340.0).wrap().align(rune::Align::Center);
    col()
        .w_full()
        .h_full()
        .center()
        .px(24.0)
        .gap(8.0)
        .child(line(title).font(t.ty.ui_medium).color(t.c.text_base))
        .child(line(detail).font(t.ty.text_small).color(t.c.text_muted))
}
