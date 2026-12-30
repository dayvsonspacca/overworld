//! The skills by name, on the left.

use rune::{El, ScrollSpec, col, el, row, text};

use super::{choose_import, leave, remove::Next};
use crate::components::icon_button;
use crate::icons;
use crate::state::State;
use crate::theme::Look;

const WIDTH: f32 = 232.0;

pub fn view(s: &State, t: Look) -> El {
    let ui = &s.library;
    let current = ui.draft.as_ref().map(|draft| draft.id);
    let head = row()
        .w_full()
        .h(44.0)
        .pl(16.0)
        .pr(8.0)
        .center_y()
        .child(text("Your skills").font(t.ty.text_small_medium).color(t.c.text_muted).grow(1.0))
        .child(icon_button(t, &icons::FILES, "Import the folder of a skill", choose_import))
        .child(icon_button(t, &icons::PLUS, "New skill", |s, _| leave(s, Next::New)));
    let mut rows = col().w_full().px(8.0).pb(16.0).gap(1.0);
    if let Some(draft) = ui.draft.as_ref().filter(|draft| draft.version.is_none()) {
        let name = draft.name.text.trim();
        rows = rows.child(line(t, if name.is_empty() { "New skill" } else { name }, true, true).key("new"));
    }
    for skill in &ui.skills {
        let (id, on) = (skill.id, current == Some(skill.id));
        let row = line(t, &skill.name, on, on && ui.is_changed())
            .key(format!("{id:?}"))
            .role("button")
            .hover(t.c.hover)
            .focusable(true)
            .focus_ring(2.0, -2.0, t.c.border_focus)
            .on_press(move |s: &mut State| {
                if s.library.draft.as_ref().is_none_or(|draft| draft.id != id) {
                    leave(s, Next::Show(id));
                }
            });
        rows = rows.child(row);
    }
    col()
        .key("skills")
        .w(WIDTH)
        .h_full()
        .border_sides([0.0, 1.0, 0.0, 0.0], t.c.border_muted)
        .child(head)
        .child(col().key("skill-list").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(rows))
}

fn line(t: Look, name: &str, on: bool, changed: bool) -> El {
    let mark = changed.then(|| el().size(6.0, 6.0).radius(3.0).fill(t.c.icon_muted).help("Not saved"));
    row()
        .label(if changed { format!("{name}, not saved") } else { name.to_owned() })
        .a11y_selected(on)
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius.md)
        .fill(if on { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
        .child(text(name.to_owned()).font(t.ty.ui).color(t.c.text_base).grow(1.0).min_w(0.0).truncate())
        .children(mark)
}
