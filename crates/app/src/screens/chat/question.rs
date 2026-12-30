//! A question from the agent: the one place in the conversation with the colour of the user's turn.

use std::collections::HashMap;

use overworld_core::engine::Command;
use overworld_core::model::{Message, MessageBody, Question, QuestionId, ThreadId, ThreadState};
use rune::{Cursor, El, Key, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::TextArea;

use crate::components::{state_mark, turn_button};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// An answer being chosen.
#[derive(Default)]
pub struct Form {
    /// Position of the chosen option. The one after the last is the user's own words.
    pub choice: Option<usize>,
    pub own: TextEdit,
}

pub type Forms = HashMap<QuestionId, Form>;

/// The question the thread is waiting on.
pub fn pending(s: &State, thread: ThreadId) -> Option<&Question> {
    if s.thread(thread)?.state != ThreadState::WaitingForUser {
        return None;
    }
    s.messages.get(&thread)?.iter().rev().find_map(|m| match &m.body {
        MessageBody::Question(q) if q.answer.is_none() => Some(q),
        _ => None,
    })
}

/// What would be sent now: the key of an option, or the user's own words.
fn ready(q: &Question, form: Option<&Form>) -> Option<String> {
    let own = |form: &Form| Some(form.own.text.trim().to_owned()).filter(|t| !t.is_empty());
    let form = form?;
    match form.choice {
        Some(i) if i < q.options.len() => Some(q.options[i].key.clone()),
        Some(_) => own(form),
        None if q.options.is_empty() => own(form),
        None => None,
    }
}

fn send(s: &mut State, thread: ThreadId, tx: &mut Tx) -> bool {
    let Some(q) = pending(s, thread) else { return false };
    let id = q.id;
    let Some(answer) = ready(q, s.chat.forms.get(&id)) else { return false };
    s.chat.forms.remove(&id);
    s.send(Command::Answer { thread, question: id, answer });
    super::composer::focus(s, thread);
    tx.scroll_to_bottom(super::transcript::KEY);
    true
}

fn choose(s: &mut State, thread: ThreadId, choice: usize) -> bool {
    let Some(q) = pending(s, thread) else { return false };
    let (id, options) = (q.id, q.options.len());
    if choice >= options + usize::from(q.free_text) {
        return false;
    }
    let form = s.chat.forms.entry(id).or_default();
    form.choice = Some(choice);
    if choice == options {
        form.own.focused = true;
    }
    true
}

/// Keys that answer while no text is being written: 1 to 9 choose, the arrows move the choice and
/// Enter sends it.
pub fn on_key(s: &mut State, thread: ThreadId, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.mods.cmd || event.mods.alt || event.mods.shift {
        return false;
    }
    let Some(q) = pending(s, thread) else { return false };
    let last = (q.options.len() + usize::from(q.free_text)).saturating_sub(1);
    let choice = s.chat.forms.get(&q.id).and_then(|f| f.choice);
    match &event.key {
        Key::Text(typed) => match typed.parse::<usize>() {
            Ok(n @ 1..=9) => choose(s, thread, n - 1),
            _ => false,
        },
        Key::Down => choose(s, thread, choice.map_or(0, |c| (c + 1).min(last))),
        Key::Up => choose(s, thread, choice.map_or(last, |c| c.saturating_sub(1))),
        Key::Enter => send(s, thread, tx),
        _ => false,
    }
}

pub fn view(s: &State, t: Look, thread: ThreadId, message: &Message, q: &Question) -> El {
    let waiting = pending(s, thread).is_some_and(|p| p.id == q.id);
    if waiting { form(s, t, thread, message, q) } else { settled(t, q) }
}

/// Answered, or left behind: only the question and what was said.
fn settled(t: Look, q: &Question) -> El {
    let answer = q.answer.as_deref().map(|answer| {
        q.options.iter().find(|o| o.key == answer).map_or(answer, |o| o.label.as_str()).to_owned()
    });
    let (mark, words, ink) = match answer {
        Some(answer) => (&icons::CHECK, answer, t.c.text_base),
        None => (&icons::COMMENT, "Sem resposta".to_owned(), t.c.text_muted),
    };
    let asked = q.text.split("\n\n").next().unwrap_or_default().to_owned();
    row()
        .key("settled")
        .w_full()
        .gap(8.0)
        .child(row().h(20.0).center_y().child(icon(mark, 16.0).color(t.c.icon_muted)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(asked).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap().selectable(true))
                .child(text(words).font(t.ty.ui_medium).color(ink).w_full().wrap_anywhere().selectable(true)),
        )
}

fn form(s: &State, t: Look, thread: ThreadId, message: &Message, q: &Question) -> El {
    let blank = Form::default();
    let form = s.chat.forms.get(&q.id).unwrap_or(&blank);
    let (head, rest) = q.text.split_once("\n\n").unwrap_or((&q.text, ""));
    let mut asked = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(text(head.to_owned()).font(t.ty.body_medium).color(t.c.text_base).w_full().wrap().selectable(true));
    if !rest.trim().is_empty() {
        asked = asked.child(
            text(rest.trim().to_owned()).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap_anywhere().selectable(true),
        );
    }

    let mut options = col().key("options").w_full().gap(2.0);
    for (i, o) in q.options.iter().enumerate() {
        options = options.child(option(t, thread, i, form.choice == Some(i), &o.label, o.detail.as_deref()));
    }
    if q.free_text {
        options = options.child(own_words(t, thread, q, form));
    }

    let ready = ready(q, Some(form)).is_some();
    let numbers = (q.options.len() + usize::from(q.free_text)).min(9);
    let hint = if numbers > 1 { format!("1 a {numbers} escolhe, Enter responde") } else { "Enter responde".to_owned() };
    let foot = row()
        .w_full()
        .pl(12.0)
        .center_y()
        .justify_between()
        .child(text(hint).font(t.ty.text_xsmall).color(t.c.text_muted))
        .child(turn_button(t, "Responder", ready, move |s, tx| {
            send(s, thread, tx);
        }));

    col()
        .key(format!("ask-{:?}", message.id))
        .role("group")
        .label(q.text.clone())
        .w_full()
        .px(8.0)
        .pt(14.0)
        .pb(8.0)
        .gap(10.0)
        .radius(t.radius.xl)
        .fill(t.turn_soft)
        .border(1.0, t.turn.alpha(0.45))
        .child(
            row()
                .w_full()
                .px(12.0)
                .gap(8.0)
                .child(row().h(24.0).center_y().child(state_mark(t, &ThreadState::WaitingForUser)))
                .child(asked),
        )
        .child(options)
        .child(foot)
}

/// The row of a choice, up to what goes beside its number.
fn choice(t: Look, thread: ThreadId, i: usize, chosen: bool) -> El {
    let (fill, border, ink) = if chosen {
        (t.turn, t.turn, t.turn_ink)
    } else {
        (t.turn.alpha(0.0), t.c.border_base, t.c.text_muted)
    };
    let number = row()
        .size(20.0, 20.0)
        .center()
        .radius(t.radius.sm)
        .fill(fill)
        .border(1.0, border)
        .child(text(format!("{}", i + 1)).font(t.ty.small_medium).color(ink));
    row()
        .key(format!("option-{i}"))
        .w_full()
        .min_h(36.0)
        .px(10.0)
        .py(8.0)
        .gap(10.0)
        .radius(t.radius.md)
        .fill(t.turn.alpha(if chosen { 0.12 } else { 0.0 }))
        .hover(t.turn.alpha(0.08))
        .on_press(move |s: &mut State, _: &mut Tx| {
            choose(s, thread, i);
        })
        .child(number)
}

fn option(t: Look, thread: ThreadId, i: usize, chosen: bool, label: &str, detail: Option<&str>) -> El {
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(label.to_owned()).font(t.ty.ui_medium).color(t.c.text_base).w_full().wrap());
    if let Some(detail) = detail.filter(|d| !d.is_empty()) {
        words = words.child(text(detail.to_owned()).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap());
    }
    choice(t, thread, i, chosen)
        .role("radio")
        .a11y_selected(chosen)
        .label(label.to_owned())
        .cursor(Cursor::Pointer)
        .focusable(true)
        .on_key_preview(move |s: &mut State, event, tx| on_key(s, thread, event, tx))
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .child(words)
}

fn own_words(t: Look, thread: ThreadId, q: &Question, form: &Form) -> El {
    let (id, i) = (q.id, q.options.len());
    let hint = if q.options.is_empty() { "Escreva a resposta" } else { "Outra resposta" };
    let field = TextArea::new(&form.own)
        .plain()
        .width(None)
        .auto_grow(1, 6)
        .label(hint)
        .placeholder(hint)
        .on_edit(move |s: &mut State| &mut s.chat.forms.entry(id).or_default().own)
        .on_focus_change(move |s: &mut State, on, _| {
            if on {
                s.chat.forms.entry(id).or_default().choice = Some(i);
            }
        })
        .on_key_preview(move |s: &mut State, event, _| leave_field(s, id, event))
        .on_submit(move |s: &mut State, tx: &mut Tx| {
            send(s, thread, tx);
        })
        .build(t);
    let chosen = form.choice == Some(i);
    // The field brings its own padding, so the row gives some of its own back.
    choice(t, thread, i, chosen).child(row().grow(1.0).min_w(0.0).my(-8.0).ml(-8.0).child(field))
}

/// Up in an empty field goes back to the options.
fn leave_field(s: &mut State, id: QuestionId, event: &KeyEvent) -> bool {
    let Some(form) = s.chat.forms.get_mut(&id) else { return false };
    let Some(choice) = form.choice.filter(|c| *c > 0 && event.key == Key::Up && form.own.text.is_empty()) else {
        return false;
    };
    form.choice = Some(choice - 1);
    form.own.focused = false;
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::demo;

    fn asked() -> (State, ThreadId) {
        let mut s = demo::state();
        let id = demo::thread_named(&s, "Tela de login").unwrap();
        s.open_thread(id);
        s.pump();
        (s, id)
    }

    fn press(s: &mut State, id: ThreadId, key: Key) -> bool {
        on_key(s, id, &KeyEvent { key, mods: rune::Mods::NONE }, &mut Tx::default())
    }

    #[test]
    fn a_number_and_enter_answer() {
        let (mut s, id) = asked();
        let question = pending(&s, id).unwrap().id;
        assert!(!press(&mut s, id, Key::Enter), "nothing chosen yet");
        assert!(!press(&mut s, id, Key::Text("9".into())), "no such option");
        assert!(press(&mut s, id, Key::Text("2".into())));
        assert!(press(&mut s, id, Key::Enter));
        s.pump();
        assert!(pending(&s, id).is_none());
        let answer = s.messages[&id].iter().find_map(|m| match &m.body {
            MessageBody::Question(q) if q.id == question => q.answer.clone(),
            _ => None,
        });
        assert_eq!(answer.as_deref(), Some("sessao"));
    }

    #[test]
    fn own_words_need_words() {
        let (mut s, id) = asked();
        let q = pending(&s, id).unwrap().clone();
        assert!(press(&mut s, id, Key::Text("4".into())));
        assert_eq!(ready(&q, s.chat.forms.get(&q.id)), None);
        s.chat.forms.get_mut(&q.id).unwrap().own = TextEdit::new("7 dias ");
        assert_eq!(ready(&q, s.chat.forms.get(&q.id)).as_deref(), Some("7 dias"));
    }
}
