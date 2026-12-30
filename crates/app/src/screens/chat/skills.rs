//! Asking for a skill with `/`, at the start of a message.

use overworld_core::model::ThreadId;
use overworld_core::skill::Skill;
use rune::{El, Key, KeyEvent, TextEdit, col, row, text};
use rune_kit::{Placement, popover};

use crate::state::State;
use crate::theme::Look;

const SHOWN: usize = 8;

/// What the user wrote of the name, while the caret is still in it.
fn query(edit: &TextEdit) -> Option<&str> {
    if edit.anchor != edit.focus {
        return None;
    }
    let name = edit.text.get(..edit.focus)?.strip_prefix('/')?;
    (!name.contains(char::is_whitespace)).then_some(name)
}

/// Those that start with it come first.
fn matching<'a>(skills: &'a [Skill], wanted: &str) -> Vec<&'a Skill> {
    let wanted = wanted.to_lowercase();
    let mut found: Vec<_> = skills.iter().filter(|skill| skill.name.contains(&wanted)).collect();
    found.sort_by_key(|skill| !skill.name.starts_with(&wanted));
    found.truncate(SHOWN);
    found
}

fn offered(s: &State, thread: ThreadId) -> Option<Vec<&Skill>> {
    let draft = s.chat.drafts.get(&thread)?;
    if !draft.edit.focused || draft.skills_closed {
        return None;
    }
    let found = matching(&s.library.skills, query(&draft.edit)?);
    (!found.is_empty()).then_some(found)
}

/// Called after every edit.
pub fn edited(s: &mut State, thread: ThreadId) {
    let Some(draft) = s.chat.drafts.get_mut(&thread) else {
        return;
    };
    draft.skill_row = 0;
    if query(&draft.edit).is_none_or(str::is_empty) {
        draft.skills_closed = false;
    }
}

pub fn on_key(s: &mut State, thread: ThreadId, event: &KeyEvent) -> bool {
    let Some(skills) = offered(s, thread) else {
        return false;
    };
    let count = skills.len();
    let row = s.chat.drafts.get(&thread).map_or(0, |d| d.skill_row.min(count - 1));
    let picked = skills[row].name.clone();
    let Some(draft) = s.chat.drafts.get_mut(&thread) else {
        return false;
    };
    match event.key {
        Key::Down => draft.skill_row = (row + 1) % count,
        Key::Up => draft.skill_row = (row + count - 1) % count,
        // Written in full: the message is ready to go.
        Key::Enter if !event.mods.shift && query(&draft.edit) == Some(&picked) => return false,
        Key::Enter | Key::Tab if !event.mods.shift => insert(&mut draft.edit, &picked),
        Key::Escape => draft.skills_closed = true,
        _ => return false,
    }
    true
}

fn insert(edit: &mut TextEdit, name: &str) {
    if query(edit).is_some() {
        edit.anchor = 0;
        edit.insert(&format!("/{name} "));
    }
}

pub fn popup(s: &State, t: Look, thread: ThreadId, layer: &mut Vec<El>) {
    let Some(skills) = offered(s, thread) else {
        return;
    };
    let current = s.chat.drafts.get(&thread).map_or(0, |d| d.skill_row.min(skills.len() - 1));
    let rows = skills.iter().enumerate().map(|(i, skill)| {
        let picked = skill.name.clone();
        row()
            .key(format!("skill-{i}"))
            .role("option")
            .a11y_selected(i == current)
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(12.0)
            .center_y()
            .radius(t.radius.md)
            .fill(if i == current { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
            .hover(t.c.hover)
            .on_press(move |s: &mut State| {
                if let Some(draft) = s.chat.drafts.get_mut(&thread) {
                    insert(&mut draft.edit, &picked);
                }
            })
            .child(text(format!("/{}", skill.name)).font(t.ty.mono).color(t.c.text_base))
            .child(row().grow(1.0).min_w(0.0).child(
                text(skill.description.replace('\n', " ")).font(t.ty.text_small).color(t.c.text_muted).truncate(),
            ))
    });
    let list = col()
        .key("skills")
        .role("listbox")
        .label("Skills")
        .w(520.0)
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
    use rune::Mods;

    use super::*;
    use crate::demo;

    fn at_end(text: &str) -> TextEdit {
        let mut edit = TextEdit::new(text);
        (edit.anchor, edit.focus, edit.focused) = (text.len(), text.len(), true);
        edit
    }

    #[test]
    fn a_skill_is_only_asked_for_at_the_start() {
        assert_eq!(query(&at_end("/ru")), Some("ru"));
        assert_eq!(query(&at_end("/")), Some(""));
        assert_eq!(query(&at_end("/rust fix")), None);
        assert_eq!(query(&at_end("see /ru")), None);
    }

    #[test]
    fn enter_completes_the_name_and_then_sends() {
        let mut s = demo::state();
        let thread = s.threads[0].id;
        let name = s.library.skills[0].name.clone();
        let press = |s: &mut State, key| on_key(s, thread, &KeyEvent { key, mods: Mods::default() });
        s.chat.drafts.entry(thread).or_default().edit = at_end(&format!("/{}", &name[..2]));
        assert!(press(&mut s, Key::Enter));
        assert_eq!(s.chat.drafts[&thread].edit.text, format!("/{name} "));
        assert!(!press(&mut s, Key::Enter), "the message goes");

        s.chat.drafts.get_mut(&thread).unwrap().edit = at_end(&format!("/{name}"));
        assert!(!press(&mut s, Key::Enter), "the name is complete");
        s.chat.drafts.get_mut(&thread).unwrap().edit = at_end("/");
        assert!(press(&mut s, Key::Escape));
        assert!(offered(&s, thread).is_none());
        edited(&mut s, thread);
        assert!(offered(&s, thread).is_some(), "asked again");
    }
}
