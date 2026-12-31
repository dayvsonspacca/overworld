//! The end of a thread: its pull request, closing, reopening and deleting it.

use std::collections::HashMap;

use overworld_core::engine::{Command, Event};
use overworld_core::model::{PullRequestState, Thread, ThreadId};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Menu, MenuItem, Placement};

use crate::components::icon_button;
use crate::icons;
use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui {
    pub menu_open: bool,
    /// The thread the user asked to delete, waiting for confirmation.
    deleting: Option<ThreadId>,
    /// Why closing stopped, when going on would lose work.
    refused: HashMap<ThreadId, String>,
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::ThreadChanged(thread) if thread.closed => {
            s.ending.refused.remove(&thread.id);
        }
        Event::ThreadDeleted(thread) => {
            s.ending.refused.remove(thread);
            if s.ending.deleting == Some(*thread) {
                s.ending.deleting = None;
            }
        }
        _ => {}
    }
}

impl Ui {
    pub fn ask_delete(&mut self, thread: Option<ThreadId>) {
        self.deleting = thread;
    }
}

/// Keeps a refused close beside the thread, where it can be forced.
pub fn explains(s: &mut State, command: Option<&Command>, message: &str) -> bool {
    let Some(Command::CloseThread { thread, discard_changes: false }) = command else {
        return false;
    };
    s.ending.refused.insert(*thread, message.to_owned());
    true
}

fn close(s: &mut State, thread: ThreadId, discard_changes: bool) {
    s.ending.refused.remove(&thread);
    s.send(Command::CloseThread { thread, discard_changes });
}

/// The pull request of the thread, which opens it in the browser.
pub fn pull_request(t: Look, thread: &Thread) -> Option<El> {
    let link = thread.pull_request.clone()?;
    let number = link.url.rsplit('/').next().filter(|n| n.chars().all(|c| c.is_ascii_digit()));
    let name = number.map_or_else(|| "Pull request".to_owned(), |n| format!("#{n}"));
    let (state, color) = match link.state {
        PullRequestState::Open => ("Open", t.c.text_muted),
        PullRequestState::Merged => ("Merged", t.done),
        PullRequestState::Closed => ("Closed", t.c.text_faint),
    };
    let url = link.url;
    Some(
        Button::new(format!("{name} {state}"))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .leading_with(move |_| icon(&icons::BRANCH, 14.0).color(color))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if tx.open_url(&url).is_err() {
                    s.error = Some(format!("Could not open {url}"));
                }
            })
            .build(t)
            .key("pull-request")
            .label(format!("Pull request {name}, {state}. Open in browser")),
    )
}

/// Close, reopen and delete.
pub fn menu(s: &State, t: Look, thread: &Thread, layer: &mut Vec<El>) -> El {
    let id = thread.id;
    let trigger = icon_button(t, &icons::MORE, "Thread options", |s, _| s.ending.menu_open = !s.ending.menu_open);
    let step = if thread.closed {
        MenuItem::new("Reopen thread").on_select(move |s: &mut State| {
            s.ending.menu_open = false;
            s.send(Command::ReopenThread { thread: id });
        })
    } else {
        MenuItem::new("Close thread").on_select(move |s: &mut State| {
            s.ending.menu_open = false;
            close(s, id, false);
        })
    };
    Menu::new("thread-menu")
        .label("Thread options")
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .open(s.ending.menu_open)
        .on_close(|s: &mut State| s.ending.menu_open = false)
        .item(step)
        .separator()
        .item(MenuItem::new("Delete thread…").danger(true).on_select(move |s: &mut State| {
            s.ending.menu_open = false;
            s.ending.deleting = Some(id);
        }))
        .build(t, layer)
}

/// Over the composer: what the end of the thread asks of the user, if anything.
pub fn status(s: &State, t: Look, thread: &Thread) -> Option<El> {
    let id = thread.id;
    let button = |label: &str, variant| Button::new(label.to_owned()).variant(variant).control_size(ControlSize::Small);
    let (words, action) = if let Some(reason) = s.ending.refused.get(&id) {
        let discard = button("Discard and close", ButtonVariant::Danger).on_press(move |s: &mut State| close(s, id, true));
        (format!("{} Close anyway?", reason.trim()), discard.build(t).key("discard-and-close"))
    } else if thread.closed {
        let reopen = button("Reopen", ButtonVariant::Neutral)
            .on_press(move |s: &mut State| s.send(Command::ReopenThread { thread: id }));
        ("This thread is closed. Writing here reopens it.".to_owned(), reopen.build(t).key("reopen"))
    } else if thread.pull_request.as_ref().is_some_and(|link| link.state == PullRequestState::Merged) {
        let done = button("Close thread", ButtonVariant::Neutral).on_press(move |s: &mut State| close(s, id, false));
        ("The pull request was merged.".to_owned(), done.build(t).key("close-thread"))
    } else {
        return None;
    };
    Some(
        row()
            .key("ending")
            .w_full()
            .min_h(28.0)
            .gap(8.0)
            .center_y()
            .child(text(words).font(t.ty.ui).color(t.c.text_base).grow(1.0).min_w(0.0).wrap())
            .children(s.ending.refused.contains_key(&id).then(|| {
                icon_button(t, &icons::CLOSE, "Keep the thread open", move |s, _| {
                    s.ending.refused.remove(&id);
                })
            }))
            .child(action),
    )
}

/// The last question before a conversation is lost.
pub fn confirm(s: &State, t: Look, layer: &mut Vec<El>) {
    let Some(thread) = s.ending.deleting.and_then(|id| s.thread(id)) else {
        return;
    };
    let id = thread.id;
    let mut lost = "The conversation will be gone for good.".to_owned();
    if thread.worktree.is_some() {
        lost.push_str(" Its worktree and branch go too, with what was not delivered.");
    }
    let footer = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.ending.deleting = None)
                .build(t)
                .key("keep-thread")
                .autofocus(),
        )
        .child(
            Button::new("Delete")
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut State| {
                    s.ending.deleting = None;
                    s.send(Command::DeleteThread { thread: id });
                })
                .build(t)
                .key("delete-thread"),
        );
    Dialog::alert("delete-thread", format!("Delete \"{}\"?", thread.title))
        .open(true)
        .width(460.0)
        .fit()
        .body_padded(true)
        .close_button(false)
        .child(col().w_full().child(text(lost).font(t.ty.ui).color(t.c.text_muted).w_full().wrap()))
        .footer(footer)
        .on_close(|s: &mut State| s.ending.deleting = None)
        .build(t, layer);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn a_refused_close_can_be_forced_and_then_goes() {
        let mut s = demo::state();
        let thread = s.threads[0].clone();
        let command = Command::CloseThread { thread: thread.id, discard_changes: false };
        s.apply(Event::Error { command: Some(command), message: "Work would be lost.".into() });
        assert_eq!(s.error, None, "said beside the thread, not as a general error");
        assert!(status(&s, crate::theme::theme(true), &thread).is_some());

        s.apply(Event::ThreadChanged(Thread { closed: true, ..thread.clone() }));
        assert!(!s.ending.refused.contains_key(&thread.id));
        s.apply(Event::ThreadDeleted(thread.id));
        assert!(s.thread(thread.id).is_none());
    }
}
