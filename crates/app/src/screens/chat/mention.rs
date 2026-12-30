//! Citing files with `@`: which text is a mention, which files match it, and the list to pick from.

use overworld_core::engine::Command;
use overworld_core::model::ThreadId;
use rune::{Cursor, El, Key, KeyEvent, TextEdit, col, icon, row, text};
use rune_kit::{Placement, popover};

use crate::icons;
use crate::state::State;
use crate::theme::Look;

const SHOWN: usize = 8;

/// The `@` the caret is writing after.
#[derive(Debug, PartialEq, Eq)]
pub struct Query<'a> {
    /// Byte of the `@`.
    pub start: usize,
    pub text: &'a str,
}

/// The mention under the caret. An `@` in the middle of a word, as in an address, is not one.
#[must_use]
pub fn query(edit: &TextEdit) -> Option<Query<'_>> {
    if edit.anchor != edit.focus {
        return None;
    }
    let before = edit.text.get(..edit.focus)?;
    let start = before.rfind('@')?;
    let text = &before[start + 1..];
    let opens = before[..start].chars().next_back().is_none_or(|c| c.is_whitespace() || "([\"'`".contains(c));
    (opens && !text.contains(char::is_whitespace)).then_some(Query { start, text })
}

/// The files that match, best first: by name, then by path, then by letters in order.
#[must_use]
pub fn matching<'a>(files: &'a [String], wanted: &str) -> Vec<&'a str> {
    let wanted = wanted.to_lowercase();
    let mut found: Vec<(u8, usize, &str)> = files
        .iter()
        .filter_map(|path| {
            let low = path.to_lowercase();
            let name = low.rsplit('/').next().unwrap_or(&low);
            let rank = if name.starts_with(&wanted) {
                0
            } else if name.contains(&wanted) {
                1
            } else if low.contains(&wanted) {
                2
            } else if in_order(&low, &wanted) {
                3
            } else {
                return None;
            };
            Some((rank, path.len(), path.as_str()))
        })
        .collect();
    found.sort();
    found.into_iter().take(SHOWN).map(|(.., path)| path).collect()
}

fn in_order(text: &str, letters: &str) -> bool {
    let mut text = text.chars();
    letters.chars().all(|l| text.any(|c| c == l))
}

/// The files on offer now. `None` when no list shows.
fn offered(s: &State, thread: ThreadId) -> Option<Vec<&str>> {
    let draft = s.chat.drafts.get(&thread)?;
    let query = query(&draft.edit)?;
    if !draft.edit.focused || draft.mention_closed == Some(query.start) {
        return None;
    }
    let found = matching(s.chat.files.get(&thread)?, query.text);
    (!found.is_empty()).then_some(found)
}

/// Called after every edit. A new `@` asks for the files again, since the agent creates some.
pub fn edited(s: &mut State, thread: ThreadId) {
    let Some(draft) = s.chat.drafts.get_mut(&thread) else { return };
    draft.mention_row = 0;
    let start = query(&draft.edit).map(|q| (q.start, q.text.is_empty()));
    if draft.mention_closed != start.map(|(at, _)| at) {
        draft.mention_closed = None;
    }
    if start.is_some_and(|(_, fresh)| fresh || !s.chat.files.contains_key(&thread)) {
        s.send(Command::ListFiles { thread });
    }
}

pub fn on_key(s: &mut State, thread: ThreadId, event: &KeyEvent) -> bool {
    let Some(files) = offered(s, thread) else { return false };
    let count = files.len();
    let row = s.chat.drafts.get(&thread).map_or(0, |d| d.mention_row.min(count - 1));
    let picked = files[row].to_owned();
    let Some(draft) = s.chat.drafts.get_mut(&thread) else { return false };
    match event.key {
        Key::Down => draft.mention_row = (row + 1) % count,
        Key::Up => draft.mention_row = (row + count - 1) % count,
        Key::Enter | Key::Tab if !event.mods.shift => insert(&mut draft.edit, &picked),
        Key::Escape => draft.mention_closed = query(&draft.edit).map(|q| q.start),
        _ => return false,
    }
    true
}

fn insert(edit: &mut TextEdit, path: &str) {
    let Some(start) = query(edit).map(|q| q.start) else { return };
    edit.anchor = start;
    edit.insert(&format!("@{path} "));
}

pub fn popup(s: &State, t: Look, thread: ThreadId, layer: &mut Vec<El>) {
    let Some(files) = offered(s, thread) else { return };
    let current = s.chat.drafts.get(&thread).map_or(0, |d| d.mention_row.min(files.len() - 1));
    let rows = files.iter().enumerate().map(|(i, path)| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let picked = (*path).to_owned();
        row()
            .key(format!("file-{i}"))
            .role("option")
            .a11y_selected(i == current)
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(t.radius.md)
            .fill(if i == current { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
            .hover(t.c.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut State| {
                if let Some(draft) = s.chat.drafts.get_mut(&thread) {
                    insert(&mut draft.edit, &picked);
                }
            })
            .child(icon(&icons::FILE, 16.0).color(t.c.icon_muted))
            .child(text(name.to_owned()).font(t.ty.mono).color(t.c.text_base))
            .child(row().grow(1.0).min_w(0.0).child(text(folder.to_owned()).font(t.ty.small.mono()).color(t.c.text_faint).truncate_middle()))
    });
    let list = col()
        .key("mention")
        .role("listbox")
        .label("Arquivos do projeto")
        .w(420.0)
        .padding(4.0)
        .fill(t.c.layer_01)
        // Picking with the mouse keeps the caret in the message.
        .preserve_focus_on_press(true)
        .children(rows);
    let list = popover::raised(t, list, t.radius.xl);
    layer.push(popover::anchored(t, list, super::composer::BOX, Placement::TopStart, 6.0));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> TextEdit {
        let mut edit = TextEdit::new(text);
        edit.anchor = text.len();
        edit.focus = text.len();
        edit
    }

    #[test]
    fn a_mention_starts_a_word() {
        assert_eq!(query(&at_end("olha @src/lo")), Some(Query { start: 5, text: "src/lo" }));
        assert_eq!(query(&at_end("(@")), Some(Query { start: 1, text: "" }));
        assert_eq!(query(&at_end("ana@loja.com")), None);
        assert_eq!(query(&at_end("@login.rs pronto")), None);
    }

    #[test]
    fn names_win_over_folders() {
        let files: Vec<String> = ["src/login/mod.rs", "web/tela-login.ts", "src/telas/login.rs", "logo.svg", "src/lib/origem.rs"]
            .map(String::from)
            .to_vec();
        assert_eq!(matching(&files, "login"), ["src/telas/login.rs", "web/tela-login.ts", "src/login/mod.rs"]);
        assert_eq!(matching(&files, "LGS").first(), Some(&"logo.svg"));
        assert!(matching(&files, "xyz").is_empty());
    }

    #[test]
    fn picking_replaces_what_was_typed() {
        let mut edit = at_end("muda @lo");
        insert(&mut edit, "src/telas/login.rs");
        assert_eq!(edit.text, "muda @src/telas/login.rs ");
        assert_eq!(edit.focus, edit.text.len());
    }
}
