//! Comments on lines: a small editor under the line, then the comment as it was sent.

use overworld_core::engine::Command;
use overworld_core::model::{ThreadId, Timestamp};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::diff::{Annotation, LineRange, LineRef, Side};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, TextArea};

use super::changes::{Changes, Moves};
use super::diff;
use crate::components::icon_button;
use crate::format::ago_long;
use crate::icons;
use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Comments {
    list: Vec<Comment>,
    next: u64,
}

struct Comment {
    id: u64,
    path: String,
    /// The line it sits under: the last of the lines it is about.
    at: LineRef,
    first: u32,
    /// A removed line, which the agent can no longer read in the file.
    removed: Option<String>,
    edit: TextEdit,
    sent: Option<Timestamp>,
}

impl Comment {
    fn is_blank(&self) -> bool {
        self.edit.text.trim().is_empty()
    }

    /// What the agent reads after the path and the line.
    fn request(&self) -> String {
        let words = self.edit.text.trim();
        let about = match (&self.removed, self.first < self.at.line) {
            (Some(code), false) => format!("Sobre a linha que você removeu: {code}\n\n"),
            (Some(_), true) => format!("Sobre as linhas {} a {} da versão anterior.\n\n", self.first, self.at.line),
            (None, true) => format!("Sobre as linhas {} a {}.\n\n", self.first, self.at.line),
            (None, false) => String::new(),
        };
        format!("{about}{words}")
    }

    fn place(&self) -> String {
        let lines = if self.first < self.at.line {
            format!("Linhas {} a {}", self.first, self.at.line)
        } else {
            format!("Linha {}", self.at.line)
        };
        if self.removed.is_some() { format!("{lines} da versão anterior") } else { lines }
    }
}

impl Comments {
    /// Opens an editor under `lines`, or goes back to the one already there.
    pub fn start(&mut self, changes: &Changes, lines: LineRange) {
        let Some(path) = changes.files().get(lines.file).map(|f| f.path.clone()) else { return };
        // A selection may cross sides. The line it ended at is the one meant.
        let one_side = lines.start.side == lines.end.side;
        let (mut start, mut end) = (if one_side { lines.start.line } else { lines.end.line }, lines.end);
        // Side by side, an unchanged line also counts as the old one. The agent has the new one.
        if end.side == Side::Old && changes.stays(lines.file, end.line) {
            start = changes.today(lines.file, start);
            end = LineRef::new(Side::New, changes.today(lines.file, end.line));
        }
        let at = LineRef::new(end.side, start.max(end.line));
        self.list.retain(|c| c.sent.is_some() || !c.is_blank());
        self.list.iter_mut().for_each(|c| c.edit.focused = false);
        if let Some(open) = self.list.iter_mut().find(|c| c.sent.is_none() && c.path == path && c.at == at) {
            open.edit.focused = true;
            return;
        }
        let removed = (at.side == Side::Old)
            .then(|| changes.diff.line_text(lines.file, at).unwrap_or_default().trim().to_owned());
        let mut edit = TextEdit::default();
        edit.focused = true;
        self.next += 1;
        let first = start.min(end.line);
        self.list.push(Comment { id: self.next, path, at, first, removed, edit, sent: None });
    }

    /// Keeps every comment under its line after the diff changed, and every draft in sight.
    pub fn follow(&mut self, moves: &Moves, changes: &mut Changes) {
        for c in &mut self.list {
            let first = moves.follow(&c.path, LineRef::new(c.at.side, c.first)).line;
            c.at = moves.follow(&c.path, c.at);
            c.first = first.min(c.at.line);
            if let Some(file) = changes.index(&c.path).filter(|_| c.sent.is_none()) {
                changes.reveal(file, c.at);
            }
        }
    }

    /// Puts the comments in the diff.
    pub fn place(&self, changes: &mut Changes) {
        let marks = self.list.iter().filter_map(|c| {
            Some(Annotation::new(changes.index(&c.path)?, c.at, c.id.to_string()))
        });
        let marks = marks.collect();
        changes.diff.set_annotations(marks);
    }

    /// Drafts whose file is no longer in the diff, so nothing written is lost.
    pub fn stray(&self, changes: &Changes) -> Vec<(u64, &str)> {
        let left = |c: &&Comment| c.sent.is_none() && !c.is_blank() && changes.index(&c.path).is_none();
        self.list.iter().filter(left).map(|c| (c.id, c.path.as_str())).collect()
    }

    pub fn newest(&mut self) -> Option<&mut TextEdit> {
        self.list.last_mut().map(|c| &mut c.edit)
    }

    fn get(&mut self, id: u64) -> Option<&mut Comment> {
        self.list.iter_mut().find(|c| c.id == id)
    }
}

fn remove(s: &mut State, thread: ThreadId, id: u64) {
    let review = s.review.of(thread);
    review.comments.list.retain(|c| c.id != id);
    review.place_comments();
}

fn send(s: &mut State, thread: ThreadId, id: u64, tx: &mut Tx) {
    let now = s.now;
    let Some(comment) = s.review.of(thread).comments.get(id).filter(|c| c.sent.is_none() && !c.is_blank()) else {
        return;
    };
    comment.sent = Some(now);
    comment.edit.focused = false;
    let (path, line, text) = (comment.path.clone(), comment.at.line, comment.request());
    s.send(Command::CommentLine { thread, path, line, text });
    tx.focus(diff::key(thread), false);
}

/// Escape leaves the editor. It only goes away if nothing was written.
fn on_key(s: &mut State, thread: ThreadId, id: u64, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key != Key::Escape {
        return false;
    }
    let blank = s.review.of(thread).comments.get(id).is_none_or(|c| c.is_blank());
    if blank {
        remove(s, thread, id);
    } else if let Some(comment) = s.review.of(thread).comments.get(id) {
        comment.edit.focused = false;
    }
    tx.focus(diff::key(thread), false);
    true
}

/// The comment under a line.
pub fn view(s: &State, t: Look, thread: ThreadId, id: &str) -> El {
    let found = s.review.get(thread).and_then(|r| r.comments.list.iter().find(|c| c.id.to_string() == id));
    let Some(comment) = found else { return col() };
    let body = match comment.sent {
        Some(at) => sent(s, t, thread, comment, at),
        None => editor(t, thread, comment),
    };
    col().w_full().px(12.0).py(8.0).fill(t.c.bg_base).child(body)
}

fn editor(t: Look, thread: ThreadId, comment: &Comment) -> El {
    let id = comment.id;
    let field = TextArea::new(&comment.edit)
        .plain()
        .width(None)
        .auto_grow(2, 10)
        .label(format!("Comentário: {}", comment.place()))
        .placeholder("O que mudar aqui?")
        .on_edit(move |s: &mut State| s.review.comment_edit(thread, id))
        .on_key_preview(move |s: &mut State, event, tx| on_key(s, thread, id, event, tx))
        .on_submit(move |s: &mut State, tx: &mut Tx| send(s, thread, id, tx))
        .build(t);
    let cancel = Button::new("Descartar")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut State| remove(s, thread, id))
        .build(t)
        .key("discard");
    let submit = IconButton::new(&icons::ARROW_UP)
        .variant(IconButtonVariant::Contrast)
        .control_size(ControlSize::Small)
        .disabled(comment.is_blank())
        .help("Enviar (Enter)")
        .on_press(move |s: &mut State, tx: &mut Tx| send(s, thread, id, tx))
        .build(t)
        .key("send-comment");
    let foot = row()
        .w_full()
        .pl(8.0)
        .gap(8.0)
        .center_y()
        .child(
            text(format!("{}. Vai para o agente como pedido no chat.", comment.place()))
                .font(t.ty.text_xsmall)
                .color(t.c.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
        .child(cancel)
        .child(submit);
    col()
        .key(format!("comment-{id}"))
        .w_full()
        .max_w(crate::theme::PROSE)
        .padding(8.0)
        .gap(4.0)
        .radius(t.radius.xl)
        .fill(t.c.layer_01)
        .border(1.0, t.c.border_base)
        .child(field)
        .child(foot)
}

fn sent(s: &State, t: Look, thread: ThreadId, comment: &Comment, at: Timestamp) -> El {
    let id = comment.id;
    row()
        .key(format!("comment-{id}"))
        .w_full()
        .max_w(crate::theme::PROSE)
        .pl(12.0)
        .pr(6.0)
        .py(6.0)
        .gap(10.0)
        .radius(t.radius.xl)
        .fill(t.c.layer_01)
        .hover_group()
        .child(row().h(28.0).center_y().child(icon(&icons::COMMENT, 16.0).color(t.c.icon_muted)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .py(4.0)
                .gap(2.0)
                .child(
                    text(comment.edit.text.trim().to_owned())
                        .font(t.ty.ui)
                        .color(t.c.text_base)
                        .w_full()
                        .wrap_anywhere()
                        .selectable(true),
                )
                .child(
                    text(format!("Enviado ao agente {}", ago_long(s.now, at)))
                        .font(t.ty.text_xsmall)
                        .color(t.c.text_muted),
                ),
        )
        .child(icon_button(t, &icons::CLOSE, "Tirar daqui", move |s, _| remove(s, thread, id)).group_opacity(0.0, 1.0))
}

/// The editor of a draft whose file left the diff.
pub fn stray(s: &State, t: Look, thread: ThreadId, id: u64, path: &str) -> El {
    col()
        .key(format!("stray-{id}"))
        .w_full()
        .pt(8.0)
        .child(
            text(format!("{path} não está mais entre as mudanças."))
                .font(t.ty.text_small)
                .color(t.c.text_muted)
                .px(16.0)
                .w_full()
                .wrap_anywhere(),
        )
        .child(view(s, t, thread, &id.to_string()))
}

impl super::Ui {
    /// Where the words of a comment live. A comment that is gone writes to nowhere.
    fn comment_edit(&mut self, thread: ThreadId, id: u64) -> &mut TextEdit {
        let review = self.threads.entry(thread).or_default();
        match review.comments.list.iter_mut().find(|c| c.id == id) {
            Some(comment) => &mut comment.edit,
            None => &mut self.nowhere,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use overworld_core::model::FileDiff;
    use rune_kit::diff::DiffMode;

    use super::*;

    fn changes(after: &str) -> Changes {
        let file = FileDiff { path: "a.rs".into(), before: "um\ndois\n".into(), after: after.into(), added: 1, removed: 1 };
        Changes::new(vec![file], DiffMode::Unified)
    }

    fn range(side: Side, first: u32, last: u32) -> LineRange {
        LineRange { file: 0, start: LineRef::new(side, first), end: LineRef::new(side, last) }
    }

    #[test]
    fn one_editor_per_line_and_blank_ones_go_away() {
        let changes = changes("um\nDOIS\ntrês\n");
        let mut comments = Comments::default();
        comments.start(&changes, range(Side::New, 1, 1));
        comments.start(&changes, range(Side::New, 2, 2));
        assert_eq!(comments.list.len(), 1, "the blank one left");
        comments.list[0].edit = TextEdit::new("por quê?");
        comments.start(&changes, range(Side::New, 3, 3));
        comments.start(&changes, range(Side::New, 2, 2));
        assert_eq!(comments.list.len(), 1);
        assert!(comments.list[0].edit.focused);
        assert_eq!(comments.list[0].edit.text, "por quê?");
    }

    #[test]
    fn the_request_says_what_the_line_number_cannot() {
        let changes = changes("um\nDOIS\n");
        let request = |lines| {
            let mut comments = Comments::default();
            comments.start(&changes, lines);
            comments.list[0].edit = TextEdit::new(" volta isto ");
            comments.list[0].request()
        };
        assert_eq!(request(range(Side::New, 2, 2)), "volta isto");
        assert_eq!(request(range(Side::Old, 2, 2)), "Sobre a linha que você removeu: dois\n\nvolta isto");
        assert_eq!(request(range(Side::New, 2, 1)), "Sobre as linhas 1 a 2.\n\nvolta isto");
    }

    #[test]
    fn an_unchanged_line_is_the_one_the_agent_has() {
        let changes = changes("zero\num\n");
        let mut comments = Comments::default();
        comments.start(&changes, range(Side::Old, 1, 1));
        assert_eq!(comments.list[0].at, LineRef::new(Side::New, 2));
        assert!(comments.list[0].removed.is_none());
        comments.start(&changes, range(Side::Old, 2, 2));
        assert_eq!(comments.list[0].at, LineRef::new(Side::Old, 2));
        assert_eq!(comments.list[0].removed.as_deref(), Some("dois"));
    }

    #[test]
    fn a_draft_outlives_its_file() {
        let mut changes = changes("um\nDOIS\n");
        let mut comments = Comments::default();
        comments.start(&changes, range(Side::New, 2, 2));
        comments.list[0].edit = TextEdit::new("espera");
        let other = FileDiff { path: "b.rs".into(), before: String::new(), after: "x\n".into(), added: 1, removed: 0 };
        let moves = changes.refresh(vec![other]).unwrap();
        comments.follow(&moves, &mut changes);
        comments.place(&mut changes);
        assert!(changes.diff.annotations().is_empty());
        assert_eq!(comments.stray(&changes), [(1, "a.rs")]);
    }
}
