//! What sits right over the composer: what the agent is doing, what went wrong, what it offers.

use overworld_core::engine::Command;
use overworld_core::model::{Message, MessageBody, Thread, ThreadId, ThreadState, Timestamp, Tool};
use rune::{Cx, El, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::turns;
use crate::components::{icon_button, state_mark};
use crate::icons;
use crate::screens::{ending, shell};
use crate::state::State;
use crate::theme::Look;

pub fn view(s: &State, t: Look, cx: &Cx<State>, thread: &Thread) -> Option<El> {
    let offer = s.shell.offered.get(&thread.id).map(|tool| offer(t, thread.id, *tool));
    let state = match &thread.state {
        ThreadState::Working => Some(working(s, t, cx, thread.id)),
        ThreadState::Failed(reason) => Some(failed(t, thread.id, reason)),
        ThreadState::WaitingForUser | ThreadState::Finished | ThreadState::Idle => None,
    };
    let ending = ending::status(s, t, thread);
    if offer.is_none() && state.is_none() && ending.is_none() {
        return None;
    }
    Some(col().key("status").w_full().gap(4.0).children(offer).children(state).children(ending))
}

fn working(s: &State, t: Look, cx: &Cx<State>, thread: ThreadId) -> El {
    let messages = s.messages.get(&thread).map_or(&[][..], Vec::as_slice);
    let running = messages.iter().rfind(|m| super::is_running(s, thread, m));
    let running = running.and_then(|m| turns::calls(std::slice::from_ref(m)).next());
    let writing = matches!(messages.last(), Some(Message { body: MessageBody::Agent { text }, .. }) if !text.is_empty());
    let (doing, what) = match running {
        Some(call) => (turns::doing(call.kind), Some(turns::subject(call))),
        None if writing => ("Writing", None),
        None => ("Thinking", None),
    };
    let mut line = row()
        .key("working")
        .w_full()
        .h(28.0)
        .gap(8.0)
        .center_y()
        .child(state_mark(t, &ThreadState::Working))
        .child(text(doing).font(t.ty.text_small_medium).color(t.c.text_base));
    if let Some(what) = what {
        line = line.child(row().min_w(0.0).shrink().child(text(what.to_owned()).font(t.ty.mono).color(t.c.text_muted).truncate()));
    }
    if let Some(start) = started(s, thread, messages) {
        let now = crate::demo::now();
        let past = (now - start).max(0);
        cx.wake_at_unix(start + (past / 1000 + 1) * 1000);
        line = line
            .child(row().grow(1.0))
            .child(text(clock(past)).font(t.ty.text_small.features("'tnum' 1")).color(t.c.text_muted));
    }
    line
}

/// When the turn began: seen starting, or else at the last message from the user.
fn started(s: &State, thread: ThreadId, messages: &[Message]) -> Option<Timestamp> {
    let asked = || messages.iter().rev().find(|m| matches!(m.body, MessageBody::User { .. })).map(|m| m.at);
    s.chat.started.get(&thread).copied().or_else(asked)
}

/// "0:07", "12:40", "1:02:09".
fn clock(ms: i64) -> String {
    let (hours, minutes, seconds) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

fn failed(t: Look, thread: ThreadId, reason: &str) -> El {
    let retry = Button::new("Try again")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::RETRY, 14.0).color(ink))
        .on_press(move |s: &mut State| s.send(Command::Retry { thread }))
        .build(t);
    let words = format!("The turn stopped: {}", reason.trim_end_matches('.'));
    row()
        .key("failed")
        .role("alert")
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .child(row().h(28.0).center_y().child(icon(&icons::ALERT, 16.0).color(t.failed)))
        .child(
            text(words)
                .font(t.ty.ui)
                .color(t.c.text_base)
                .grow(1.0)
                .min_w(0.0)
                .my(4.0)
                .wrap_anywhere()
                .selectable(true),
        )
        .child(retry)
}

fn offer(t: Look, thread: ThreadId, tool: Tool) -> El {
    let (name, glyph) = match tool {
        Tool::Explorer => ("the files", &icons::FILES),
        Tool::Worktree => ("the worktrees", &icons::BRANCH),
        Tool::Review => ("the review", &icons::REVIEW),
    };
    let show = Button::new(format!("The agent wants to show {name}"))
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading_with(move |ink| icon(glyph, 14.0).color(ink))
        .on_press(move |s: &mut State| shell::show_tool(s, tool))
        .build(t);
    row().key("offer").w_full().gap(4.0).center_y().child(show).child(icon_button(t, &icons::CLOSE, "Not now", move |s, _| {
        s.shell.offered.remove(&thread);
    }))
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn elapsed_time_reads_as_a_clock() {
        assert_eq!(clock(7_900), "0:07");
        assert_eq!(clock(760_000), "12:40");
        assert_eq!(clock(3_729_000), "1:02:09");
    }
}
