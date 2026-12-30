//! Where a thread starts: its first message and its project.

use rune::{Cursor, El, HasPopup, Tx, auto_grow, col, icon, row, text, text_input};
use rune_kit::{Button, ButtonVariant, ControlSize, Menu, MenuItem};

use super::{PROMPT, add_project, adding, can_create, chosen, create, dismiss, pick_project, pin_project};
use crate::components::problem;
use crate::icons;
use crate::screens::first_use;
use crate::state::State;
use crate::theme::Look;

/// The field, and under it whatever stops a thread from starting. `lines` is its least height.
pub fn composer(s: &State, t: Look, layer: &mut Vec<El>, lines: usize) -> El {
    let field = text_input(&s.new_thread.draft, t.ty.body)
        .key(PROMPT)
        .w_full()
        .color(t.c.text_base)
        .caret(t.c.text_base, t.selection())
        .wrap_anywhere()
        .placeholder("Descreva a tarefa para começar uma thread", t.c.text_faint)
        .label("Primeira mensagem da thread")
        .indent_with_tab(false)
        .no_focus_ring()
        .on_edit(|s: &mut State| &mut s.new_thread.draft)
        .on_input_change(|s: &mut State, _: &mut Tx| pin_project(s))
        .on_submit(create);
    let ready = can_create(s);
    let bar = row()
        .w_full()
        .pl(4.0)
        .pr(8.0)
        .pb(8.0)
        .gap(8.0)
        .center_y()
        .child(project_menu(s, t, layer))
        .child(row().grow(1.0))
        .children(hint(s, t))
        .child(
            Button::new(if s.new_thread.creating.is_some() { "Criando" } else { "Criar thread" })
                .variant(if ready { ButtonVariant::Contrast } else { ButtonVariant::Neutral })
                .control_size(ControlSize::Small)
                .disabled(!ready)
                .on_press(create)
                .build(t)
                .key("create"),
        );
    let field_box = col()
        .key("composer")
        .w_full()
        .gap(6.0)
        .radius(t.radius.xl)
        .fill(t.c.layer_01)
        .border(1.0, t.c.border_muted)
        .focus_within_ring(1.0, 0.0, t.c.border_focus)
        .focus_within_ring_except("project")
        .focus_within_ring_except("create")
        .cursor(Cursor::Text)
        .on_background_press(|_: &mut State, tx: &mut Tx| tx.focus(PROMPT, false))
        .child(col().w_full().px(12.0).pt(12.0).child(auto_grow(field, lines, 12)))
        .child(bar);
    col()
        .w_full()
        .gap(8.0)
        .child(field_box)
        .children(first_use::obstacle(s, t))
        .children(s.new_thread.error.as_ref().map(|e| problem(t, e, dismiss)))
}

/// The keys, once there is something to send.
fn hint(s: &State, t: Look) -> Option<El> {
    (s.new_thread.draft.focused && can_create(s))
        .then(|| text("Shift+Enter quebra a linha").font(t.ty.small).color(t.c.text_faint))
}

fn project_menu(s: &State, t: Look, layer: &mut Vec<El>) -> El {
    let chosen = chosen(s);
    let name = match (adding(s), chosen) {
        (Some(_), _) => "Adicionando projeto".to_owned(),
        (None, Some(p)) => p.name.clone(),
        (None, None) => "Escolher projeto".to_owned(),
    };
    let trigger = row()
        .key("project")
        .role("button")
        .has_popup(HasPopup::Menu)
        .label(format!("Projeto: {name}"))
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .shrink()
        .radius(t.radius.md)
        .hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .on_press(|s: &mut State| s.new_thread.projects_open = !s.new_thread.projects_open)
        .child(icon(&icons::FILES, 16.0).color(t.c.icon_muted))
        .child(text(name).font(t.ty.text_small_medium).color(t.c.text_base).max_w(220.0).truncate())
        .child(icon(&icons::CHEVRON_DOWN, 12.0).color(t.c.icon_faint));
    let mut menu = Menu::new("project-menu")
        .label("Projeto da thread")
        .trigger(trigger)
        .open(s.new_thread.projects_open)
        .min_width(220.0)
        .focus_return(PROMPT)
        .on_close(|s: &mut State| s.new_thread.projects_open = false);
    for p in &s.projects {
        let id = p.id;
        menu = menu.item(
            MenuItem::new(p.name.clone())
                .key(format!("{id:?}"))
                .radio(chosen.is_some_and(|c| c.id == id))
                // The menu leaves a choice of one among many open.
                .on_select_tx(move |s: &mut State, tx: &mut Tx| {
                    s.new_thread.projects_open = false;
                    pick_project(s, id);
                    tx.focus(PROMPT, false);
                }),
        );
    }
    menu.separator()
        .item(MenuItem::new("Adicionar projeto\u{2026}").on_select_tx(add_project))
        .build(t, layer)
}
