//! The conversation: a scrolling column that follows its end while the answer arrives.

use std::rc::Rc;

use overworld_core::model::{MessageBody, Thread, ThreadId, ThreadState};
use rune::{Align, El, GrowthSpec, ScrollPos, ScrollSpec, Spring, Transition, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, ScrollBar, Skeleton, popover};

use super::turns::{self, Kind, Row};
use super::{Fit, prose, question, tools};
use crate::icons;
use crate::state::State;
use crate::theme::{Look, PROSE};

/// Key of the scroll viewport.
pub const KEY: &str = "transcript";
/// How far from the end still counts as being at it.
const NEAR_END: f32 = 48.0;
/// A message longer than this starts folded: a pasted log should not bury the conversation.
const LONG_LINES: usize = 14;
const LONG_CHARS: usize = 1_400;
const FOLDED: f32 = 216.0;

pub fn view(s: &State, t: Look, thread: &Thread, fit: Fit) -> El {
    let Some(messages) = s.messages.get(&thread.id) else { return loading(t, fit) };
    if messages.is_empty() && thread.state != ThreadState::Working {
        return empty(s, t, thread);
    }
    let id = thread.id;
    let rows: Rc<[Row]> = turns::rows(messages).into();
    let (count, keys) = (rows.len(), Rc::clone(&rows));
    let live = thread.state == ThreadState::Working;
    let list = col()
        .key("rows")
        .w_full()
        .pt(20.0)
        .pb(20.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            120.0,
            move |s: &State, i| row_key(s, id, keys[i]).into(),
            move |s: &State, i| {
                let last = i + 1 == count;
                column(fit, content(s, t, id, rows[i], live && last)).pt(space_before(&rows, i))
            },
        );
    let view = col()
        .key(KEY)
        .w_full()
        .h_full()
        .scroll(ScrollSpec { stick_bottom: true })
        .on_scroll_offset_state(|s: &mut State, at: ScrollPos, tx| {
            let away = at.max[1] - at.offset[1] > NEAR_END;
            if s.chat.away == away { tx.live_only() } else { s.chat.away = away }
        })
        .child(list)
        .scroll_bar(t);
    // A viewport per thread, so each one opens at its end.
    let mut area = col().key(format!("{id:?}")).w_full().h_full().child(view).child(shade(t));
    if s.chat.away {
        area = area.child(to_end(t));
    }
    area
}

/// Softens the lower edge. Painted over the text, because fading the viewport itself would repaint
/// all of it on every frame of a scroll.
fn shade(t: Look) -> El {
    row()
        .key("shade")
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(16.0)
        .gradient(t.c.bg_base.alpha(0.0), t.c.bg_base)
        .inert()
}

/// The conversation's column, in the middle of the space.
pub fn column(fit: Fit, content: El) -> El {
    row().w_full().px(fit.margin).justify_center().child(content.w_full().max_w(PROSE))
}

fn row_key(s: &State, thread: ThreadId, row: Row) -> String {
    s.messages.get(&thread).and_then(|list| list.get(row.first)).map(|m| format!("{:?}", m.id)).unwrap_or_default()
}

/// A turn starts far from the last one. Inside it things stay close.
fn space_before(rows: &[Row], i: usize) -> f32 {
    let Some(before) = i.checked_sub(1).map(|b| rows[b].kind) else { return 0.0 };
    match (before, rows[i].kind) {
        (_, Kind::User) => 36.0,
        (Kind::User, Kind::Tools) => 12.0,
        (Kind::User, _) => 16.0,
        (Kind::Prose, Kind::Question) => 16.0,
        (Kind::Tools | Kind::Notice, Kind::Tools | Kind::Notice) => 4.0,
        _ => 12.0,
    }
}

fn content(s: &State, t: Look, thread: ThreadId, at: Row, live: bool) -> El {
    let messages = s.messages.get(&thread).and_then(|list| list.get(at.first..at.end)).unwrap_or_default();
    let Some(first) = messages.first() else { return col() };
    let key = format!("{:?}", first.id);
    // A call left running by a turn that stopped is not running any more.
    let goes_on = s.thread(thread).is_some_and(|x| matches!(x.state, ThreadState::Working | ThreadState::WaitingForUser));
    let inset = |e: El| col().px(super::INSET).child(e);
    match &first.body {
        MessageBody::User { text } => said(s, t, &key, text),
        MessageBody::Agent { text } => {
            let copied = s.chat.copied.as_ref().map(|(id, _)| id.as_str());
            inset(prose::answer(t, &key, text, live, copied)).streaming(live)
        }
        MessageBody::Tool(_) => inset(tools::group(s, t, messages, goes_on)).fold_glide(Spring::new(0.22, 0.0)),
        MessageBody::Question(q) if question::waits(s, thread, q) => question::form(s, t, thread, first, q),
        MessageBody::Question(q) => inset(question::settled(t, q)),
        MessageBody::Notice { text } => inset(prose::aside(t, text)),
    }
}

/// What the user wrote, on its own surface: the start of a turn.
fn said(s: &State, t: Look, key: &str, words: &str) -> El {
    let long = words.lines().count() > LONG_LINES || words.chars().count() > LONG_CHARS;
    let open = s.chat.open.contains(key);
    let words = prose::message(t, words);
    let block = col().w_full().radius(t.radius.xl).fill(t.c.layer_01).px(super::INSET).pt(12.0);
    if !long {
        return block.pb(12.0).child(words);
    }
    let id = key.to_owned();
    let toggle = Button::new(if open { "Mostrar menos" } else { "Mostrar tudo" })
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if !s.chat.open.remove(&id) {
                s.chat.open.insert(id.clone());
            }
            tx.keep_on_screen(id.clone());
        })
        .build(t);
    let words = col().w_full().child(words);
    let words = if open { words } else { words.h(FOLDED).clip_fade_linear(0.0, 0.0, 0.0, 40.0) };
    block.pb(6.0).gap(4.0).child(words).child(row().ml(-10.0).child(toggle))
}

fn to_end(t: Look) -> El {
    let button = Button::new("Ir para o fim")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::ARROW_DOWN, 14.0).color(ink))
        .on_press(|_: &mut State, tx: &mut Tx| tx.scroll_to_bottom(KEY))
        .build(t);
    row()
        .key("to-end")
        .pin(Some(0.0), None, Some(0.0), Some(8.0))
        .justify_center()
        .transition(Transition::opacity())
        .child(popover::raised(t, row().fill(t.c.layer_01).child(button), t.radius.md))
}

/// The shape of a conversation while it is read.
fn loading(t: Look, fit: Fit) -> El {
    let bar = |w: f32| Skeleton::new().size(w, 12.0).radius(4.0).color(t.c.layer_02).build(t);
    let block = |lines: &[f32]| col().px(super::INSET).gap(12.0).children(lines.iter().map(|w| bar(*w)));
    let said = col().w_full().radius(t.radius.xl).fill(t.c.layer_01).py(18.0).child(block(&[240.0]));
    let page = col()
        .w_full()
        .gap(24.0)
        .child(said)
        .child(block(&[300.0, 260.0, 180.0]))
        .child(block(&[280.0, 220.0]));
    col().key("loading").label("Abrindo a conversa").w_full().h_full().pt(20.0).child(column(fit, page))
}

fn empty(s: &State, t: Look, thread: &Thread) -> El {
    let project = s.project(thread.project).map(|p| p.name.clone()).unwrap_or_default();
    col()
        .key("empty")
        .w_full()
        .h_full()
        .center()
        .px(24.0)
        .gap(6.0)
        .child(text("Por onde a gente começa?").font(t.ty.body_medium).color(t.c.text_base))
        .child(
            text(format!("Diga o que você quer mudar ou entender em {project}.\nUse @ para citar um arquivo."))
                .font(t.ty.ui)
                .color(t.c.text_muted)
                .max_w(380.0)
                .wrap()
                .align(Align::Center),
        )
}

