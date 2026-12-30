//! The worktrees, by project.

use overworld_core::model::{CleanupReason, Project, WorktreeInfo};
use rune::{Cursor, El, PointerPress, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{Checkbox, MenuItem, ScrollBar, Skeleton, context_menu};

use super::cleaning::{Loss, ask, busy, reason, rows, toggle};
use crate::components::{icon_button, state_mark};
use crate::format::{bytes, count};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

const ROW: f32 = 48.0;
/// The columns at the right: what is pending, space on disk and the actions.
const PENDING: f32 = 172.0;
const SIZE: f32 = 62.0;
const ACTIONS: f32 = 56.0;

const BUSY: &str = "O agente está trabalhando nesta worktree. Espere o turno acabar ou interrompa antes de apagar.";

pub struct Menu {
    path: std::path::PathBuf,
    at: PointerPress,
}

/// The rows of a project: threads by last activity, then what was made outside the IDE.
fn of_project<'a>(s: &'a State, project: &Project) -> Vec<&'a WorktreeInfo> {
    let mut found: Vec<&WorktreeInfo> = rows(s).iter().filter(|w| w.project == project.id).collect();
    let place = |w: &WorktreeInfo| w.thread.and_then(|id| s.threads.iter().position(|t| t.id == id)).unwrap_or(usize::MAX);
    found.sort_by(|a, b| place(a).cmp(&place(b)).then_with(|| a.worktree.branch.cmp(&b.worktree.branch)));
    found
}

pub fn view(s: &State, t: Look, narrow: bool, layer: &mut Vec<El>) -> El {
    let mut list = col().w_full().px(8.0).pt(8.0).pb(16.0).gap(16.0);
    for project in &s.projects {
        let found = of_project(s, project);
        if !found.is_empty() {
            list = list.child(group(s, t, project, &found, narrow));
        }
    }
    let list = col().key("worktrees").w_full().h_full().scroll(ScrollSpec::default()).child(list).scroll_bar(t);
    menu(s, t, list, layer)
}

fn group(s: &State, t: Look, project: &Project, found: &[&WorktreeInfo], narrow: bool) -> El {
    let size = found.iter().map(|w| w.size_bytes).sum();
    let head = row()
        .w_full()
        .h(28.0)
        .pl(8.0)
        .pr(ACTIONS + 12.0)
        .center_y()
        .justify_between()
        .child(text(project.name.clone()).font(t.ty.text_small_medium).color(t.c.text_muted))
        .child(text(bytes(size)).font(t.ty.text_xsmall.features("'tnum' 1")).color(t.c.text_faint));
    col()
        .key(format!("{:?}", project.id))
        .w_full()
        .gap(1.0)
        .child(head)
        .children(found.iter().map(|w| line(s, t, w, narrow)))
}

fn line(s: &State, t: Look, w: &WorktreeInfo, narrow: bool) -> El {
    let path = w.worktree.path.clone();
    let shown = path.display().to_string();
    let working = busy(s, w);
    let running = s.worktree.cleaning.running.is_some();
    let chosen = s.worktree.cleaning.selected.contains(&path) && !working;
    let here = w.thread.is_some() && s.current().map(|x| x.id) == w.thread;

    let (pick, spot) = (path.clone(), path.clone());
    let check = Checkbox::new(chosen)
        .label(format!("Selecionar {}", w.worktree.branch))
        .hide_label()
        .disabled(working || running)
        .on_toggle(move |s: &mut State| toggle(s, &pick))
        .build(t);
    let check = if working { row().help(BUSY).child(check) } else { row().child(check) };

    let name = row().w_full().child(
        text(w.worktree.branch.clone())
            .font(t.ty.mono)
            .color(t.c.text_base)
            .min_w(0.0)
            .truncate_middle()
            .help_when_truncated(w.worktree.branch.clone()),
    );
    let what = col().grow(1.0).min_w(0.0).gap(2.0).child(name).child(owner(s, t, w, here));
    let (state, size) = (pending(t, w, narrow), bytes(w.size_bytes));
    let what = if narrow { what.children(state.is_some().then(|| pending(t, w, true)).flatten()) } else { what };

    let base = row()
        .key(shown.clone())
        .role("listitem")
        .w_full()
        .min_h(ROW)
        .py(4.0)
        .pl(8.0)
        .gap(12.0)
        .center_y()
        .radius(t.radius.md)
        .fill(if chosen { t.c.layer_02 } else if here { t.c.layer_01 } else { t.c.layer_01.alpha(0.0) })
        .hover(t.c.hover)
        .hover_group()
        .on_secondary_press(move |s: &mut State, at, _| s.worktree.menu = Some(Menu { path: spot.clone(), at }))
        .child(check)
        .child(what);
    let base = if narrow {
        base
    } else {
        base.child(col().w(PENDING).gap(2.0).children(state))
    };
    base.child(
        text(size)
            .font(t.ty.text_small.features("'tnum' 1"))
            .color(t.c.text_muted)
            .w(SIZE)
            .align(rune::Align::End),
    )
    .child(actions(t, w, working || running))
}

/// Who the worktree belongs to, under its branch.
fn owner(s: &State, t: Look, w: &WorktreeInfo, here: bool) -> El {
    let line = row().w_full().h(18.0).gap(6.0).center_y();
    let Some(thread) = w.thread.and_then(|id| s.thread(id)) else {
        return line.child(text("Criada fora do Overworld").font(t.ty.text_small).color(t.c.text_faint).truncate());
    };
    let id = thread.id;
    let title = text(thread.title.clone()).font(t.ty.text_small).color(t.c.text_muted).truncate();
    let line = line.child(state_mark(t, &thread.state));
    if here {
        return line
            .child(title.min_w(0.0).shrink())
            .child(text("aberta agora").font(t.ty.text_xsmall).color(t.c.text_faint));
    }
    line.child(
        row()
            .key("open")
            .role("button")
            .label(format!("Abrir a thread {}", thread.title))
            .min_w(0.0)
            .shrink()
            .radius(t.radius.xs)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2.0, 2.0, t.c.border_focus)
            .hover_group()
            .on_press(move |s: &mut State| s.open_thread(id))
            .child(title.group_color(t.c.text_base)),
    )
}

/// Why it may go, and what is only in it.
fn pending(t: Look, w: &WorktreeInfo, inline: bool) -> Option<El> {
    let why = w.cleanup.map(|c| {
        let glyph = match c {
            CleanupReason::Merged => &icons::CHECK,
            CleanupReason::Abandoned { .. } => &icons::CLOCK,
        };
        row()
            .h(18.0)
            .gap(5.0)
            .center_y()
            .child(icon(glyph, 14.0).color(t.c.icon_muted))
            .child(text(reason(c)).font(t.ty.text_small).color(t.c.text_base).truncate())
    });
    let loss = Loss::of(w);
    let parts = [(loss.files, "sem commit", "sem commit"), (loss.commits, "commit por enviar", "commits por enviar")];
    let only: Vec<String> = parts
        .iter()
        .filter(|(n, ..)| *n > 0)
        .map(|&(n, one, many)| if one == "sem commit" { format!("{} {one}", count(n, "arquivo", "arquivos")) } else { count(n, one, many) })
        .collect();
    let losses: Vec<El> =
        only.into_iter().map(|words| text(words).font(t.ty.text_xsmall).color(t.c.text_muted).truncate()).collect();
    if why.is_none() && losses.is_empty() {
        return None;
    }
    Some(if inline {
        let losses = (!losses.is_empty()).then(|| row().w_full().gap(10.0).children(losses));
        col().w_full().gap(1.0).children(why).children(losses)
    } else {
        col().w_full().gap(1.0).children(why).children(losses)
    })
}

fn actions(t: Look, w: &WorktreeInfo, locked: bool) -> El {
    let (copied, gone) = (w.worktree.path.display().to_string(), w.worktree.path.clone());
    let copy = icon_button(t, &icons::COPY, "Copiar caminho", move |_, tx: &mut Tx| tx.copy(&copied));
    let mut lane = row().w(ACTIONS).group_opacity(0.0, 1.0).child(copy);
    if !locked {
        lane = lane.child(icon_button(t, &icons::TRASH, "Apagar worktree", move |s, _| ask(s, vec![gone.clone()])));
    }
    lane
}

fn menu(s: &State, t: Look, body: El, layer: &mut Vec<El>) -> El {
    let open = s.worktree.menu.as_ref();
    let mut menu = context_menu("worktree-menu", body, open.map(|m| m.at)).on_close(|s: &mut State| s.worktree.menu = None);
    let target = open.and_then(|m| rows(s).iter().find(|w| w.worktree.path == m.path));
    if let Some(w) = target {
        if let Some(id) = w.thread {
            menu = menu.item(MenuItem::new("Abrir a thread").icon(&icons::COMMENT).on_select(move |s: &mut State| {
                s.worktree.menu = None;
                s.open_thread(id);
            }));
        }
        let (copied, gone) = (w.worktree.path.display().to_string(), w.worktree.path.clone());
        let working = busy(s, w);
        let delete = MenuItem::new("Apagar worktree")
            .icon(&icons::TRASH)
            .danger(true)
            .disabled(working || s.worktree.cleaning.running.is_some())
            .on_select(move |s: &mut State| {
                s.worktree.menu = None;
                ask(s, vec![gone.clone()]);
            });
        menu = menu
            .item(MenuItem::new("Copiar caminho").icon(&icons::COPY).on_select_tx(move |s: &mut State, tx: &mut Tx| {
                tx.copy(&copied);
                s.worktree.menu = None;
            }))
            .separator()
            .item(if working { delete.description("O agente está trabalhando nela") } else { delete });
    }
    menu.build(t, layer).w_full().h_full()
}

pub fn loading(t: Look) -> El {
    let bone = |w: f32, h: f32| Skeleton::new().size(w, h).radius(t.radius.sm).color(t.c.layer_02).build(t);
    let line = |w: f32| {
        row()
            .h(ROW)
            .w_full()
            .px(8.0)
            .gap(12.0)
            .center_y()
            .child(bone(16.0, 16.0))
            .child(col().gap(8.0).child(bone(w, 11.0)).child(bone(w * 0.7, 9.0)))
    };
    let widths = [210.0, 250.0, 170.0, 230.0, 190.0];
    col().w_full().px(8.0).pt(36.0).label("Medindo as worktrees").children(widths.map(line))
}
