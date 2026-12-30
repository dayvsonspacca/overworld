//! What is asked before something is lost.

use std::path::PathBuf;

use overworld_core::engine::Command;
use overworld_core::skill::SkillId;
use rune::{El, row, text};
use rune_kit::{Button, ButtonVariant, Dialog};

use super::Draft;
use crate::state::State;
use crate::theme::Look;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asking {
    Delete(SkillId),
    Discard(Next),
}

/// Where the user goes from the skill on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Show(SkillId),
    New,
    Import(PathBuf),
    Restore(SkillId, u32),
}

pub fn go(s: &mut State, to: Next) {
    s.library.notice = None;
    s.library.problem = None;
    match to {
        Next::Show(id) => s.library.show(Some(id)),
        Next::New => {
            s.library.show(None);
            let mut draft = Draft::new();
            draft.name.focused = true;
            s.library.draft = Some(draft);
        }
        Next::Import(path) => s.send(Command::ImportSkill { path }),
        Next::Restore(skill, version) => {
            // What was written on top of the current version goes away with it.
            s.library.draft = s.library.saved(skill).map(Draft::of);
            s.send(Command::RestoreSkillVersion { skill, version });
        }
    }
}

fn cancel(s: &mut State) {
    s.library.asking = None;
}

pub fn confirm(s: &mut State) {
    match s.library.asking.take() {
        Some(Asking::Delete(skill)) => {
            s.library.problem = None;
            s.send(Command::DeleteSkill { skill });
        }
        Some(Asking::Discard(next)) => go(s, next),
        None => {}
    }
}

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) {
    let Some(asking) = &s.library.asking else {
        return;
    };
    let (title, about, yes) = match asking {
        Asking::Delete(id) => {
            let Some(skill) = s.library.saved(*id) else {
                return;
            };
            (
                format!("Delete {}?", skill.name),
                "The agent stops using it in every project. Conversations that already opened keep their copy until they open again.",
                "Delete skill",
            )
        }
        Asking::Discard(_) => {
            ("Discard what you changed?".to_owned(), "The skill goes back to how it was last saved.", "Discard changes")
        }
    };
    let footer = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(cancel).build(t).key("keep-skill").autofocus(),
        )
        .child(Button::new(yes).variant(ButtonVariant::Danger).on_press(confirm).build(t).key("lose-skill"));
    Dialog::alert("library-asking", title)
        .open(true)
        .width(460.0)
        .fit()
        .body_padded(true)
        .close_button(false)
        .child(text(about).font(t.ty.ui).color(t.c.text_muted).w_full().wrap())
        .footer(footer)
        .on_close(cancel)
        .build(t, layer);
}
