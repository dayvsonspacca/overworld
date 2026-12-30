//! The conversation of a thread and its composer.

mod composer;
mod mention;
mod prose;
mod question;
pub mod samples;
mod status;
mod tools;
mod transcript;
mod turns;

use std::collections::{HashMap, HashSet};

use overworld_core::engine::Event;
use overworld_core::model::{ThreadId, ThreadState, Timestamp};
use rune::{Cx, El, Key, KeyEvent, Tx, col, row, text};

use crate::state::State;
use crate::theme::Look;

/// From the edge of a block to its text. Prose without a block takes it too, so all text of the
/// conversation starts at the same line.
const INSET: f32 = 16.0;
/// Under this width the chat gives up some of its margins and words.
const NARROW: f32 = 560.0;

#[derive(Default)]
pub struct Ui {
    drafts: HashMap<ThreadId, composer::Draft>,
    forms: question::Forms,
    /// Tool groups, tool calls and long messages the user opened.
    open: HashSet<String>,
    /// Paths of each thread's files, for mentions.
    files: HashMap<ThreadId, Vec<String>>,
    /// When the current turn of each working thread was seen starting.
    started: HashMap<ThreadId, Timestamp>,
    /// The end of the conversation is out of sight.
    away: bool,
    models_open: bool,
    /// Images are being dragged over the chat.
    dropping: bool,
    /// The code block copied last, and when.
    copied: Option<(String, Timestamp)>,
}

/// How the chat uses the width it has.
#[derive(Clone, Copy)]
struct Fit {
    narrow: bool,
    /// Beside the column.
    margin: f32,
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Files { thread, entries } => {
            let files = entries.iter().filter(|e| !e.is_dir).map(|e| e.path.clone()).collect();
            s.chat.files.insert(*thread, files);
        }
        Event::ThreadChanged(thread) => {
            let was_working = s.thread(thread.id).is_some_and(|t| t.state == ThreadState::Working);
            if thread.state != ThreadState::Working {
                s.chat.started.remove(&thread.id);
            } else if !was_working {
                s.chat.started.insert(thread.id, crate::demo::now());
            }
        }
        _ => {}
    }
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let Some(thread) = s.current() else { return col() };
    let id = thread.id;
    let narrow = cx.layout_with("chat", |r| r[2] < NARROW).unwrap_or(false);
    let fit = Fit { narrow, margin: if narrow { 8.0 } else { 20.0 } };
    if let Some((_, at)) = &s.chat.copied {
        cx.wake_at_unix(at + prose::COPIED);
    }
    mention::popup(s, t, id, layer);

    let foot = col()
        .w_full()
        .gap(6.0)
        .children(status::view(s, t, cx, thread).map(|e| e.px(INSET)))
        .child(composer::view(s, t, thread, fit, layer));
    let mut chat = col()
        .key("chat")
        .w_full()
        .h_full()
        .accepts_extensions(composer::IMAGES)
        .on_drop_hover(|s: &mut State, over, _| s.chat.dropping = over)
        .on_drop_files(move |s: &mut State, paths, _| {
            s.chat.dropping = false;
            composer::attach(s, id, paths);
        })
        .on_key(move |s: &mut State, event: &KeyEvent, _: &mut Tx| event.key == Key::Escape && composer::stop(s, id))
        .child(col().w_full().grow(1.0).min_h(0.0).child(transcript::view(s, t, thread, fit)))
        .child(
            transcript::column(fit, foot)
                .key(format!("foot-{id:?}"))
                .pt(4.0)
                .pb(if narrow { 8.0 } else { 16.0 })
                .on_mount(move |s: &mut State, _: &mut Tx| {
                    s.chat.away = false;
                    composer::focus(s, id);
                }),
        );
    if s.chat.dropping {
        chat = chat.child(drop_here(t));
    }
    chat
}

fn drop_here(t: Look) -> El {
    row()
        .key("drop")
        .pin(Some(8.0), Some(8.0), Some(8.0), Some(8.0))
        .center()
        .radius(t.radius.xl)
        .fill(t.c.bg_base.alpha(0.88))
        .border(2.0, t.c.border_focus)
        .inert()
        .child(text("Solte para anexar as imagens").font(t.ty.body_medium).color(t.c.text_base))
}
