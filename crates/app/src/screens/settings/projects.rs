//! The projects on the list: adding a folder, and taking one off.

use overworld_core::model::Project;
use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::{remove, section};
use crate::components::{problem, ruled};
use crate::screens::new_thread;
use crate::state::State;
use crate::theme::Look;

pub fn view(s: &State, t: Look) -> El {
    let adding = new_thread::adding(s).is_some();
    let add = Button::new(if adding { "Adding project" } else { "Add project" })
        .disabled(!new_thread::is_free(s))
        .on_press(new_thread::add_project)
        .build(t)
        .key("add-project");
    let block = section(t, "Projects", None, Some(add)).children(new_thread::add_problem(s, t));
    if s.projects.is_empty() {
        return block;
    }
    block.child(ruled(t, s.projects.iter().map(|p| line(s, t, p))).key("project-list"))
}

fn line(s: &State, t: Look, p: &Project) -> El {
    let id = p.id;
    let path = p.path.display().to_string();
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(p.name.clone()).font(t.ty.ui_medium).color(t.c.text_base).w_full().truncate())
        .child(
            text(path.clone())
                .font(t.ty.small.mono())
                .color(t.c.text_muted)
                .w_full()
                .truncate_middle()
                .help_when_truncated(path),
        );
    let removal = &s.settings.removal;
    let remove = Button::new(if removal.waits(id) { "Removing" } else { "Remove" })
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .disabled(removal.waits(id))
        .on_press(move |s: &mut State| remove::ask(s, id))
        .build(t)
        .key("remove")
        .label(format!("Remove {}", p.name));
    col()
        .key(format!("{id:?}"))
        .w_full()
        .pl(16.0)
        .pr(8.0)
        .py(8.0)
        .gap(8.0)
        .child(row().w_full().gap(12.0).center_y().child(words).child(remove))
        .children(removal.problem(id).map(|reason| {
            let key = format!("refusal-{id:?}");
            problem(t, reason, move |s| remove::dismiss(s, id))
                .key(key.clone())
                // The last row on screen would leave it out of sight.
                .on_mount(move |_: &mut State, tx: &mut Tx| tx.scroll_into_view(key.clone()))
        }))
}
