//! Projects and threads, open (`full`) or reduced to a strip of signs (`rail`).

use overworld_core::model::{Project, ProjectId, Thread, ThreadState};
use rune::{Cx, El, Icon, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{Menu, MenuItem};

use super::{go, toggle_sidebar};
use crate::components::{icon_button, project_mark, state_label, state_mark};
use crate::format::ago;
use crate::screens::settings;
use crate::state::{Route, State};
use crate::theme::Look;
use crate::{desktop, icons};

const ROW: f32 = 32.0;
const FOOT: f32 = 44.0;
/// Threads listed per project before "Show more".
const SHOWN: usize = 6;

fn threads_of<'a>(s: &'a State, p: &'a Project) -> impl Iterator<Item = &'a Thread> {
    s.threads.iter().filter(|t| t.project == p.id && t.parent.is_none() && !t.closed)
}

fn closed_of<'a>(s: &'a State, p: &'a Project) -> impl Iterator<Item = &'a Thread> {
    s.threads.iter().filter(|t| t.project == p.id && t.parent.is_none() && t.closed)
}

pub fn full(s: &State, t: Look, _: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let top = row()
        .w_full()
        .h(super::header::HEIGHT)
        .pl(16.0)
        .pr(10.0)
        .gap(8.0)
        .center_y()
        .child(text("Overworld").font(t.ty.ui_medium).color(t.c.text_base).grow(1.0))
        .children(super::update::button(s, t))
        .child(icon_button(t, &icons::SIDEBAR, "Collapse sidebar (Ctrl+B)", |s, _| toggle_sidebar(s)));
    let nav = col()
        .w_full()
        .px(8.0)
        .gap(1.0)
        .child(nav_row(t, &icons::HOME, "Home", "Ctrl+H", s.route == Route::Home, |s, _| go(s, Route::Home)))
        .child(nav_row(t, &icons::PLUS, "New thread", "Ctrl+N", s.route == Route::NewThread, |s, _| {
            super::new_thread::start(s, None);
        }));
    let mut list = col().w_full().px(8.0).pb(16.0).gap(18.0);
    for p in &s.projects {
        list = list.child(project(s, t, p));
    }
    col()
        .key("full")
        .w(super::SIDEBAR)
        .h_full()
        .child(top)
        .child(nav)
        .child(
            col()
                .key("projects")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .mt(16.0)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(20.0)
                .child(list),
        )
        .child(footer(s, t, layer))
}

fn nav_row(
    t: Look,
    glyph: &'static Icon,
    label: &'static str,
    keys: &'static str,
    on: bool,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    clickable(t, on)
        .key(label)
        .on_press(f)
        .child(row().size(16.0, 16.0).center().child(icon(glyph, 16.0).color(t.c.icon_muted)))
        .child(text(label).font(t.ty.ui).color(t.c.text_base).grow(1.0))
        .child(text(keys).font(t.ty.small).color(t.c.text_faint).group_opacity(0.0, 1.0))
}

fn clickable(t: Look, on: bool) -> El {
    row()
        .role("button")
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(t.radius.md)
        .fill(if on { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
        .hover(t.c.hover)
        .hover_group()
        .focusable(true)
        .focus_ring(2.0, -2.0, t.c.border_focus)
}

fn project(s: &State, t: Look, p: &Project) -> El {
    let id = p.id;
    let folded = s.shell.folded_projects.contains(&id);
    let name = row()
        .role("button")
        .expanded(!folded)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(4.0)
        .center_y()
        .focusable(true)
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .on_press(move |s: &mut State| {
            if !s.shell.folded_projects.remove(&id) {
                s.shell.folded_projects.insert(id);
            }
        })
        .child(text(p.name.clone()).font(t.ty.text_small_medium).color(t.c.text_muted).truncate())
        .child(
            icon(if folded { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN }, 12.0)
                .color(t.c.icon_faint)
                .group_opacity(if folded { 1.0 } else { 0.0 }, 1.0),
        );
    let head = row()
        .key("head")
        .w_full()
        .h(28.0)
        .pl(8.0)
        .center_y()
        .hover_group()
        .child(name)
        .child(
            icon_button(t, &icons::PLUS, "New thread in this project", move |s, _| {
                super::new_thread::start(s, Some(id));
            })
            .group_opacity(0.0, 1.0),
        );
    let mut block = col().key(format!("{:?}", p.id)).w_full().gap(1.0).child(head);
    if folded {
        // What needs the user stays in sight.
        return block.children(
            threads_of(s, p).filter(|x| x.state == ThreadState::WaitingForUser).map(|x| thread_row(s, t, x)),
        );
    }
    let total = threads_of(s, p).count();
    let all = s.shell.full_projects.contains(&id);
    block = block.children(threads_of(s, p).take(if all { total } else { SHOWN }).map(|x| thread_row(s, t, x)));
    if total > SHOWN {
        block = block.child(more(t, id, all, total - SHOWN));
    }
    if total == 0 {
        block = block.child(row().h(ROW).px(8.0).center_y().child(text("No threads").font(t.ty.text_small).color(t.c.text_faint)));
    }
    let closed = closed_of(s, p).count();
    if closed > 0 {
        let open = s.shell.closed_projects.contains(&id);
        block = block.child(show_closed(t, id, open, closed));
        if open {
            block = block.children(closed_of(s, p).map(|x| thread_row(s, t, x)));
        }
    }
    block
}

fn show_closed(t: Look, project: ProjectId, open: bool, closed: usize) -> El {
    let label = if open { "Hide closed".to_owned() } else { format!("Show {closed} closed") };
    clickable(t, false)
        .key("closed")
        .expanded(open)
        .pl(34.0)
        .on_press(move |s: &mut State| {
            if !s.shell.closed_projects.remove(&project) {
                s.shell.closed_projects.insert(project);
            }
        })
        .child(text(label).font(t.ty.text_small).color(t.c.text_muted))
}

fn more(t: Look, project: ProjectId, all: bool, hidden: usize) -> El {
    let label = if all { "Show less".to_owned() } else { format!("Show {hidden} more") };
    clickable(t, false)
        .key("more")
        .expanded(all)
        .pl(34.0)
        .on_press(move |s: &mut State| {
            if !s.shell.full_projects.remove(&project) {
                s.shell.full_projects.insert(project);
            }
        })
        .child(text(label).font(t.ty.text_small).color(t.c.text_muted))
}

fn thread_row(s: &State, t: Look, x: &Thread) -> El {
    let id = x.id;
    let on = s.route == Route::Thread(id);
    let quiet = !on && (x.state == ThreadState::Idle || x.closed);
    clickable(t, on)
        .key(format!("{id:?}"))
        .on_press(move |s: &mut State| s.open_thread(id))
        .child(state_mark(t, &x.state))
        .child(
            text(x.title.clone())
                .font(t.ty.ui)
                .color(if quiet { t.c.text_muted } else { t.c.text_base })
                .grow(1.0)
                .truncate(),
        )
        .child(text(ago(s.now, x.updated_at)).font(t.ty.small).color(t.c.text_faint))
}

fn footer(s: &State, t: Look, layer: &mut Vec<El>) -> El {
    let more = Menu::new("app-menu")
        .trigger(icon_button(t, &icons::MORE, "More options", |s, _| s.shell.menu_open = !s.shell.menu_open))
        .open(s.shell.menu_open)
        .on_close(|s: &mut State| s.shell.menu_open = false)
        .item(MenuItem::new("Settings").shortcut("Ctrl+,").on_select_tx(settings::open))
        .item(MenuItem::new("Quit Overworld").shortcut("Ctrl+Q").on_select_tx(desktop::request_quit))
        .build(t, layer);
    row()
        .w_full()
        .h(FOOT)
        .pl(16.0)
        .pr(10.0)
        .center_y()
        .child(row().grow(1.0).min_w(0.0).children(crate::screens::connections::footer(s, t)))
        .child(more)
}

/// The sidebar minimised: only signs, but every thread's state still shows.
pub fn rail(s: &State, t: Look) -> El {
    let button = |glyph, help, on: bool, f: fn(&mut State, &mut Tx)| {
        icon_button(t, glyph, help, f).fill(if on { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
    };
    let mut list = col().w_full().items_center().gap(14.0).pb(16.0);
    for p in &s.projects {
        let mut block = col().key(format!("{:?}", p.id)).items_center().gap(2.0).child(
            row().h(26.0).center_y().help(p.name.clone()).child(project_mark(t, &p.name, 20.0)),
        );
        for x in threads_of(s, p).take(SHOWN) {
            let id = x.id;
            let on = s.route == Route::Thread(id);
            block = block.child(
                row()
                    .key(format!("{id:?}"))
                    .role("button")
                    .label(x.title.clone())
                    .size(32.0, 26.0)
                    .radius(t.radius.md)
                    .center()
                    .fill(if on { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
                    .hover(t.c.hover)
                    .focusable(true)
                    .focus_ring(2.0, 0.0, t.c.border_focus)
                    .help(format!("{} · {}", x.title, state_label(&x.state)))
                    .on_press(move |s: &mut State| s.open_thread(id))
                    .child(state_mark(t, &x.state)),
            );
        }
        list = list.child(block);
    }
    col()
        .key("rail")
        .w(super::RAIL)
        .h_full()
        .items_center()
        .child(row().h(super::header::HEIGHT).center_y().child(button(&icons::SIDEBAR, "Expand sidebar (Ctrl+B)", false, |s, _| toggle_sidebar(s))))
        .child(button(&icons::HOME, "Home (Ctrl+H)", s.route == Route::Home, |s, _| go(s, Route::Home)))
        .child(button(&icons::PLUS, "New thread (Ctrl+N)", s.route == Route::NewThread, |s, _| super::new_thread::start(s, None)))
        .child(
            col()
                .key("signs")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .mt(14.0)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(20.0)
                .child(list),
        )
        .child(
            row()
                .h(FOOT)
                .center_y()
                .child(button(&icons::SETTINGS, "Settings (Ctrl+,)", s.route == Route::Settings, settings::open)),
        )
}
