//! What the agent did between two paragraphs: one line that sums it up, and the calls behind it.

use overworld_core::model::{Message, MessageBody, ThreadId, ToolCall, ToolKind, ToolState};
use rune::{Cursor, El, Icon, ScrollSpec, col, icon, row, text};
use rune_kit::ScrollBar;

use super::turns;
use crate::components::{diff_stat, state_mark};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// Most lines of a detail that are drawn. The end matters more than the start of an output.
const MAX_LINES: usize = 400;
const MAX_HEIGHT: f32 = 320.0;
const LINE: f32 = 28.0;

/// What a group is called among the open ones. Its first call has the plain id of the message.
pub fn group_key(first: &Message) -> String {
    format!("{:?}/group", first.id)
}

/// `messages` are the calls of the group, perhaps with agent messages not written yet among them.
pub fn group(s: &State, t: Look, thread: ThreadId, messages: &[Message]) -> El {
    let calls = || {
        messages.iter().filter_map(|m| match &m.body {
            MessageBody::Tool(call) => Some((m, call)),
            _ => None,
        })
    };
    let block = col().key("tools").w_full();
    let alone = calls().count() == 1;
    let summary = if alone { None } else { turns::summary(turns::calls(messages)) };
    let Some(summary) = summary else {
        return block.children(calls().map(|(m, call)| self::call(s, t, &format!("{:?}", m.id), call, super::is_running(s, thread, m))));
    };
    let key = messages.first().map(group_key).unwrap_or_default();
    let open = s.chat.open.contains(&key);
    block.child(fold(t, &key, open, &summary)).children(
        calls()
            .enumerate()
            .filter(|(i, (_, call))| open || turns::stays_visible(call, turns::calls(messages).skip(i + 1)))
            .map(|(_, (m, call))| self::call(s, t, &format!("{:?}", m.id), call, super::is_running(s, thread, m))),
    )
}

/// A line of the group, as wide as the page, whose text lines up with the prose.
fn line(t: Look, key: &str) -> El {
    row().key(key.to_owned()).w_full().h(LINE).gap(8.0).center_y().radius(t.radius.md).hover_group()
}

fn pressable(t: Look, line: El, id: &str, open: bool) -> El {
    let (id, shown) = (id.to_owned(), format!("{id}/line"));
    line.role("button")
        .expanded(open)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, 2.0, t.c.border_focus)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            if !s.chat.open.remove(&id) {
                s.chat.open.insert(id.clone());
            }
            tx.keep_on_screen(shown.clone());
        })
}

fn fold(t: Look, key: &str, open: bool, summary: &str) -> El {
    let words = text(summary.to_owned()).font(t.ty.text_small).color(t.c.text_muted).group_color(t.c.text_base).truncate();
    pressable(t, line(t, &format!("{key}/line")), key, open)
        .child(chevron(t, open))
        .child(words)
}

fn chevron(t: Look, open: bool) -> El {
    let turn = if open { std::f32::consts::FRAC_PI_2 } else { 0.0 };
    row().size(16.0, 16.0).center().child(icon(&icons::CHEVRON_RIGHT, 14.0).color(t.c.icon_muted).icon_rotation(turn))
}

fn glyph(kind: ToolKind) -> &'static Icon {
    match kind {
        ToolKind::Read => &icons::FILE,
        ToolKind::Edit => &icons::PENCIL,
        ToolKind::Command => &icons::TERMINAL,
        ToolKind::Search => &icons::SEARCH,
        ToolKind::Web => &icons::GLOBE,
        ToolKind::Other => &icons::WRENCH,
    }
}

fn call(s: &State, t: Look, id: &str, call: &ToolCall, running: bool) -> El {
    let detail = turns::detail(call);
    let (added, removed) = if call.kind == ToolKind::Edit { turns::changed_lines(detail) } else { (0, 0) };
    // A short detail, such as "84 linhas", fits at the end of the line.
    let brief = !detail.contains('\n') && detail.chars().count() <= 32;
    let refused = call.state == ToolState::Denied;
    let opens = !detail.is_empty() && !brief && !refused;
    let open = opens && s.chat.open.contains(id);

    let mark = match call.state {
        ToolState::Running if running => state_mark(t, &overworld_core::model::ThreadState::Working),
        ToolState::Denied => icon(&icons::SHIELD, 16.0).color(t.failed),
        ToolState::Failed => icon(glyph(call.kind), 16.0).color(t.failed),
        ToolState::Running | ToolState::Done => icon(glyph(call.kind), 16.0).color(t.c.icon_muted),
    };
    let coded = matches!(call.kind, ToolKind::Read | ToolKind::Edit | ToolKind::Command | ToolKind::Search);
    let title = text(turns::subject(call).to_owned())
        .font(if coded { t.ty.mono } else { t.ty.text_small })
        .color(if running { t.c.text_base } else { t.c.text_muted });
    let title = if matches!(call.kind, ToolKind::Read | ToolKind::Edit) { title.truncate_middle() } else { title.truncate() };
    let title = if opens { title.group_color(t.c.text_base) } else { title };
    let small = |words: &str, color| text(words.to_owned()).font(t.ty.text_xsmall).color(color);

    let mut head = line(t, &format!("{id}/line"))
        .child(row().size(16.0, 16.0).center().child(mark))
        .child(row().min_w(0.0).shrink().child(title));
    head = match call.state {
        ToolState::Running if !running => head.child(small("interrompido", t.c.text_faint)),
        ToolState::Failed => head.child(small("falhou", t.c.danger.fg)),
        ToolState::Denied => head.child(small("recusado", t.c.danger.fg)),
        ToolState::Done if added + removed > 0 => head.child(diff_stat(t, added, removed)),
        ToolState::Done if brief && !detail.is_empty() => head.child(small(detail, t.c.text_faint)),
        _ => head,
    };
    if opens {
        head = pressable(t, head, id, open).child(chevron(t, open).group_opacity(if open { 1.0 } else { 0.0 }, 1.0));
    }
    let mut block = col().key(id.to_owned()).w_full().child(head);
    if !detail.is_empty() && (refused || (call.state == ToolState::Failed && brief)) {
        block = block.child(row().w_full().pl(24.0).pb(4.0).child(reason(t, detail)));
    }
    if open {
        block = block.child(row().w_full().pl(24.0).pt(2.0).pb(8.0).child(body(t, detail, added + removed > 0)));
    }
    block
}

fn reason(t: Look, words: &str) -> El {
    text(words.to_owned()).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap_anywhere().selectable(true)
}

/// The output of a command or the lines of an edit, on the surface of a code block.
fn body(t: Look, detail: &str, diff: bool) -> El {
    let total = detail.lines().count();
    let skipped = total.saturating_sub(MAX_LINES);
    let font = t.ty.mono;
    let mut lines = col().w_full().py(8.0).selection_group(true);
    if skipped > 0 {
        let note = format!("{skipped} linhas antes destas não aparecem aqui");
        lines = lines.child(row().px(12.0).pb(4.0).child(text(note).font(t.ty.text_xsmall).color(t.c.text_faint)));
    }
    for (i, code) in detail.lines().skip(skipped).enumerate() {
        let sign = if diff { code.as_bytes().first() } else { None };
        let (fill, ink) = match sign {
            Some(b'+') => (t.c.success.icon.alpha(0.13), t.c.text_base),
            Some(b'-') => (t.c.danger.icon.alpha(0.13), t.c.text_base),
            Some(b'@') => (t.c.layer_01, t.c.text_faint),
            _ => (t.c.layer_01, t.c.text_muted),
        };
        let shown = if code.is_empty() { " " } else { code };
        lines = lines.child(
            row()
                .key(format!("l{i}"))
                .w_full()
                .px(12.0)
                .fill(fill)
                .child(text(shown.to_owned()).font(font).color(ink).w_full().wrap_anywhere().selectable(true)),
        );
    }
    let view = col().key("detail").w_full().max_h(MAX_HEIGHT).scroll(ScrollSpec::default()).child(lines);
    col().w_full().radius(t.radius.lg).fill(t.c.layer_01).clip_soft(0.0).child(view.scroll_bar(t))
}

