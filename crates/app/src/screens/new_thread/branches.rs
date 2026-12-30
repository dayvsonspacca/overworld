//! "Continuar de uma branch": the project's remote branches, to pick one.

use overworld_core::engine::Command;
use overworld_core::model::{ProjectId, Thread};
use rune::{Cursor, El, ScrollSpec, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Button, ControlSize, Skeleton, TextInput};

use super::{chosen, wait_for_thread};
use crate::icons;
use crate::screens::first_use;
use crate::state::State;
use crate::theme::Look;

const ROW: f32 = 32.0;
/// Rows on screen before the list scrolls.
const ROWS: f32 = 7.0;
const FILTER: &str = "branch-filter";

#[derive(Default)]
pub struct Ui {
    list: List,
    filter: TextEdit,
}

#[derive(Default)]
enum List {
    #[default]
    Closed,
    /// The project has no remote, so there is nothing to list.
    NoRemote,
    Loading(ProjectId),
    Ready(ProjectId, Vec<String>),
    Failed(String),
}

impl Ui {
    pub fn is_open(&self) -> bool {
        !matches!(self.list, List::Closed)
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Ignores the answer for a project that is no longer the chosen one.
    pub fn arrived(&mut self, project: ProjectId, branches: &[String]) {
        if matches!(self.list, List::Loading(p) if p == project) {
            self.list = List::Ready(project, branches.to_vec());
        }
    }

    pub fn failed(&mut self, error: &str) {
        if matches!(self.list, List::Loading(_)) {
            self.list = List::Failed(error.to_owned());
        }
    }

    fn matches(&self) -> Vec<&String> {
        let List::Ready(_, all) = &self.list else { return Vec::new() };
        let wanted = self.filter.text.trim().to_lowercase();
        all.iter().filter(|b| b.to_lowercase().contains(&wanted)).collect()
    }
}

pub fn toggle(s: &mut State, tx: &mut Tx) {
    if s.new_thread.branches.is_open() {
        s.new_thread.branches.close();
    } else {
        load(s);
        tx.focus(FILTER, false);
    }
}

/// Asks for the branches of the chosen project.
pub fn load(s: &mut State) {
    let Some(project) = chosen(s) else { return };
    let (id, local) = (project.id, project.remote.is_none());
    s.new_thread.branches.filter = TextEdit::default();
    if local {
        s.new_thread.branches.list = List::NoRemote;
        return;
    }
    s.new_thread.branches.list = List::Loading(id);
    s.send(Command::ListRemoteBranches { project: id });
}

/// The thread already working on `branch`, which git lets only one worktree have.
fn thread_on<'a>(s: &'a State, project: ProjectId, branch: &str) -> Option<&'a Thread> {
    s.threads.iter().find(|x| x.project == project && x.worktree.as_ref().is_some_and(|w| w.branch == branch))
}

fn pick(s: &mut State, project: ProjectId, branch: String) {
    if let Some(id) = thread_on(s, project, &branch).map(|x| x.id) {
        s.open_thread(id);
    } else if s.new_thread.creating.is_none() && first_use::claude_ready(s) {
        wait_for_thread(s, project);
        s.send(Command::ContinueBranch { project, branch });
    }
}

/// Enter in the filter takes the only branch left.
fn pick_only(s: &mut State, _: &mut Tx) {
    let only = match s.new_thread.branches.matches().as_slice() {
        [one] => (*one).clone(),
        _ => return,
    };
    if let List::Ready(project, _) = s.new_thread.branches.list {
        pick(s, project, only);
    }
}

pub fn view(s: &State, t: Look) -> Option<El> {
    let ui = &s.new_thread.branches;
    let name = chosen(s).map(|p| p.name.clone()).unwrap_or_default();
    let body = match &ui.list {
        List::Closed => return None,
        List::NoRemote => note(t, format!(
            "{name} não tem repositório remoto, e é por ele que uma branch chega de outro PC. \
             Adicione um com git remote add e tente de novo."
        )),
        List::Loading(_) => col().w_full().child(filter(ui, t)).child(loading(t)),
        List::Failed(error) => col().w_full().gap(8.0).child(note(t, error.clone())).child(
            Button::new("Tentar de novo")
                .control_size(ControlSize::Small)
                .on_press(|s: &mut State| load(s))
                .build(t)
                .key("retry-branches")
                .self_start(),
        ),
        List::Ready(_, all) if all.is_empty() => {
            note(t, format!("O remoto de {name} ainda não tem branches. Use \u{201c}Subir\u{201d} em uma thread para enviar a dela."))
        }
        List::Ready(project, _) => {
            let found = ui.matches();
            let list = if found.is_empty() {
                note(t, format!("Nenhuma branch com \u{201c}{}\u{201d}.", ui.filter.text.trim())).py(6.0)
            } else {
                branch_list(s, t, *project, &found)
            };
            col().w_full().gap(4.0).child(filter(ui, t)).child(list)
        }
    };
    Some(col().key("branches").w_full().pl(40.0).pr(12.0).pt(4.0).pb(12.0).child(body))
}

fn note(t: Look, message: String) -> El {
    text(message).font(t.ty.ui).color(t.c.text_muted).w_full().max_w(560.0)
}

fn filter(ui: &Ui, t: Look) -> El {
    TextInput::new(&ui.filter)
        .placeholder("Filtrar branches")
        .label("Filtrar branches")
        .width(None)
        .on_edit(|s: &mut State| &mut s.new_thread.branches.filter)
        .on_submit(pick_only)
        .build(t)
        .key(FILTER)
}

fn branch_list(s: &State, t: Look, project: ProjectId, found: &[&String]) -> El {
    #[allow(clippy::cast_precision_loss)]
    let height = (found.len() as f32).min(ROWS) * ROW;
    let rows = found.iter().map(|b| branch_row(s, t, project, b));
    col()
        .key("branch-list")
        .w_full()
        .h(height)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(16.0)
        .child(col().role("list").w_full().focus_group().children(rows))
}

fn branch_row(s: &State, t: Look, project: ProjectId, branch: &str) -> El {
    let taken = thread_on(s, project, branch);
    let name = branch.to_owned();
    let line = row()
        .key(branch.to_owned())
        .role("button")
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius.md)
        .hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.c.border_focus)
        .on_press(move |s: &mut State| pick(s, project, name.clone()))
        .child(icon(&icons::BRANCH, 14.0).color(t.c.icon_faint))
        .child(
            text(branch.to_owned())
                .font(t.ty.mono)
                .color(t.c.text_base)
                .grow(1.0)
                .min_w(0.0)
                .truncate_middle()
                .help_when_truncated(branch.to_owned()),
        );
    match taken {
        Some(x) => line.child(
            text(format!("Aberta em \u{201c}{}\u{201d}", x.title))
                .font(t.ty.small)
                .color(t.c.text_faint)
                .max_w(240.0)
                .truncate(),
        ),
        None => line,
    }
}

fn loading(t: Look) -> El {
    let bar = |w: f32| {
        row().h(ROW).px(8.0).center_y().child(
            Skeleton::new().size(w, 12.0).radius(t.radius.sm).color(t.c.layer_02).build(t),
        )
    };
    col().w_full().pt(4.0).label("Buscando as branches").children([190.0, 140.0, 220.0].map(bar))
}
