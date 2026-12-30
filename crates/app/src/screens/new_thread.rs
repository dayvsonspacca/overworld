//! New thread: project, first message, or a remote branch to continue.

mod branches;
mod composer;

use std::path::{Path, PathBuf};

use overworld_core::engine::{Command, Event};
use overworld_core::model::{Project, ProjectId, Thread};
use rune::{Cx, El, FileDialogOptions, Icon, TextEdit, Tx, col, icon, row, text};

pub use branches::load as show_branches;
pub use composer::composer;

use super::{connections, library, settings};
use crate::components::{page, problem};
use crate::icons;
use crate::state::{Route, State};
use crate::theme::Look;

/// Key of the field for the first message, on this screen and on Home.
pub const PROMPT: &str = "prompt";

#[derive(Default)]
pub struct Ui {
    pub draft: TextEdit,
    /// What the user picked. [`chosen`] falls back to the project used last.
    project: Option<ProjectId>,
    pub projects_open: bool,
    creating: Option<Creating>,
    error: Option<String>,
    add: AddProject,
    pub branches: branches::Ui,
}

/// A thread asked for that has not arrived yet.
struct Creating {
    project: ProjectId,
    /// The message sent, unless the thread continues a branch.
    prompt: Option<String>,
}

#[derive(Default)]
enum AddProject {
    #[default]
    Idle,
    Checking {
        path: PathBuf,
        /// Whether the next thread goes to it. Not when it is added in the settings, where nobody
        /// is looking at the message being written.
        pick: bool,
    },
    Failed(String),
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        // Without threads there is only one thing to do on Home: write.
        Event::Projects(_) if !s.loaded => s.new_thread.draft.focused = s.threads.is_empty(),
        Event::Projects(projects) => {
            forget_removed(s, projects);
            project_added(s, projects);
        }
        Event::ThreadChanged(thread) if is_created(s, thread) => {
            let sent = s.new_thread.creating.take().and_then(|c| c.prompt);
            // What was written meanwhile, or never sent, stays.
            if sent.as_deref() == Some(s.new_thread.draft.text.trim()) {
                s.new_thread.draft = TextEdit::default();
            }
            s.new_thread.project = None;
            s.new_thread.branches.close();
            match s.route {
                Route::Home | Route::NewThread => s.open_thread(thread.id),
                Route::Settings => settings::thread_created(s, thread.id),
                Route::Library => library::thread_created(s, thread.id),
                Route::Thread(_) => {}
            }
        }
        Event::RemoteBranches { project, branches } => s.new_thread.branches.arrived(*project, branches),
        Event::Error { command: Some(command), message } => failed(s, command, message),
        _ => {}
    }
}

fn is_created(s: &State, thread: &Thread) -> bool {
    let asked = s.new_thread.creating.as_ref().is_some_and(|c| c.project == thread.project);
    asked && thread.parent.is_none() && s.thread(thread.id).is_none()
}

fn failed(s: &mut State, command: &Command, error: &str) {
    let ui = &mut s.new_thread;
    match command {
        Command::NewThread { project, .. } | Command::ContinueBranch { project, .. } => {
            if ui.creating.take_if(|c| c.project == *project).is_some() {
                ui.error = Some(error.to_owned());
            }
        }
        Command::AddProject { path } => {
            if matches!(&ui.add, AddProject::Checking { path: p, .. } if p == path) {
                ui.add = AddProject::Failed(error.to_owned());
            }
        }
        Command::ListRemoteBranches { project } => ui.branches.failed(*project, error),
        _ => {}
    }
}

/// A project taken off the list does not stay chosen, nor come back chosen with its folder.
fn forget_removed(s: &mut State, projects: &[Project]) {
    let listed = |id: ProjectId| projects.iter().any(|p| p.id == id);
    if s.new_thread.project.is_some_and(|id| !listed(id)) {
        let last = s.threads.iter().map(|x| x.project).find(|id| listed(*id));
        s.new_thread.project = last.or_else(|| projects.first().map(|p| p.id));
        s.new_thread.branches.close();
    }
}

fn project_added(s: &mut State, projects: &[Project]) {
    // Shorter, the list answers a removal.
    if projects.len() < s.projects.len() {
        return;
    }
    let AddProject::Checking { path, pick } = &s.new_thread.add else { return };
    let pick = *pick;
    let added = projects.iter().find(|p| s.project(p.id).is_none());
    // Adding a known project again just picks it.
    let known = projects.iter().filter(|p| path.starts_with(&p.path));
    let picked = added.or_else(|| known.max_by_key(|p| p.path.components().count())).map(|p| p.id);
    s.new_thread.add = AddProject::Idle;
    if let Some(id) = picked.filter(|_| pick) {
        pick_project(s, id);
    }
}

/// Opens the screen, with `project` already chosen when it came from one.
pub fn start(s: &mut State, project: Option<ProjectId>) {
    // A message half written keeps the project it was written for.
    if project.is_some() || s.new_thread.draft.text.trim().is_empty() {
        s.new_thread.project = project;
    }
    pin_project(s);
    s.new_thread.branches.close();
    s.new_thread.draft.focused = true;
    super::shell::go(s, Route::NewThread);
}

/// The project the thread goes to: the one picked, or the one used last.
fn chosen(s: &State) -> Option<&Project> {
    let picked = s.new_thread.project.and_then(|id| s.project(id));
    picked.or_else(|| s.threads.iter().find_map(|x| s.project(x.project))).or_else(|| s.projects.first())
}

/// Keeps the fallback of [`chosen`] from changing under the user when another thread moves.
fn pin_project(s: &mut State) {
    s.new_thread.project = chosen(s).map(|p| p.id);
}

fn pick_project(s: &mut State, id: ProjectId) {
    s.new_thread.project = Some(id);
    if s.new_thread.branches.is_open() {
        branches::load(s);
    }
}

/// One request at a time: an error does not say which one it answers.
pub fn is_free(s: &State) -> bool {
    s.new_thread.creating.is_none() && adding(s).is_none()
}

fn can_create(s: &State) -> bool {
    !s.new_thread.draft.text.trim().is_empty() && is_free(s) && chosen(s).is_some() && connections::usable(s)
}

fn create(s: &mut State, _: &mut Tx) {
    let Some(project) = chosen(s).map(|p| p.id).filter(|_| can_create(s)) else { return };
    let prompt = s.new_thread.draft.text.trim().to_owned();
    wait_for_thread(s, project, Some(prompt.clone()));
    s.send(Command::NewThread { project, prompt });
}

fn wait_for_thread(s: &mut State, project: ProjectId, prompt: Option<String>) {
    dismiss(s);
    s.new_thread.creating = Some(Creating { project, prompt });
}

/// Asks for a folder and hands it to the engine.
pub fn add_project(s: &mut State, tx: &mut Tx) {
    if !is_free(s) {
        return;
    }
    let options = FileDialogOptions {
        title: "Choose the project folder".into(),
        confirm_label: Some("Add".into()),
        ..FileDialogOptions::default()
    };
    // The user may be elsewhere when the answer comes.
    let pick = s.route != Route::Settings;
    tx.open_folder(options, move |s: &mut State, answer, _| match answer {
        Ok(Some(path)) => add_folder(s, path, pick),
        Ok(None) => {}
        Err(error) => {
            s.new_thread.add = AddProject::Failed(format!("Could not open the folder picker: {error}"));
        }
    });
}

pub fn add_folder(s: &mut State, path: PathBuf, pick: bool) {
    wait_for_project(s, path.clone(), pick);
    s.send(Command::AddProject { path });
}

pub fn wait_for_project(s: &mut State, path: PathBuf, pick: bool) {
    dismiss(s);
    s.new_thread.add = AddProject::Checking { path, pick };
}

/// The folder being checked, while the engine has not answered.
pub fn adding(s: &State) -> Option<&Path> {
    if let AddProject::Checking { path, .. } = &s.new_thread.add { Some(path) } else { None }
}

/// Why the last folder was refused.
pub fn add_problem(s: &State, t: Look) -> Option<El> {
    if let AddProject::Failed(e) = &s.new_thread.add { Some(problem(t, e, dismiss)) } else { None }
}

/// Whether one of the messages of this module already shows `error`.
pub fn shows(s: &State, error: &str) -> bool {
    s.new_thread.error.as_deref() == Some(error) || shows_add_problem(s, error)
}

/// Whether [`add_problem`] already shows `error`.
pub fn shows_add_problem(s: &State, error: &str) -> bool {
    matches!(&s.new_thread.add, AddProject::Failed(e) if e == error)
}

fn dismiss(s: &mut State) {
    if s.error.as_deref().is_some_and(|e| shows(s, e)) {
        s.error = None;
    }
    s.new_thread.error = None;
    if matches!(s.new_thread.add, AddProject::Failed(_)) {
        s.new_thread.add = AddProject::Idle;
    }
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let body = col()
        .w_full()
        .gap(16.0)
        .child(text("New thread").role("heading").font(t.title).color(t.c.text_base).px(12.0))
        .child(composer(s, t, layer, 4))
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(option(
                    t,
                    &icons::BRANCH,
                    "Continue from a branch",
                    "Pick up what you pushed from another computer",
                    Some(s.new_thread.branches.is_open()),
                    branches::toggle,
                ))
                .children(branches::view(s, t))
                .child(option(
                    t,
                    &icons::FILES,
                    "Add project",
                    "A folder with a Git repository",
                    None,
                    add_project,
                ))
                .children(add_problem(s, t)),
        );
    page(cx, "new-thread", body)
}

/// Another way to start, under the composer. `open` marks one that unfolds in place.
fn option(
    t: Look,
    glyph: &'static Icon,
    label: &'static str,
    about: &str,
    open: Option<bool>,
    f: fn(&mut State, &mut Tx),
) -> El {
    let line = row()
        .key(label)
        .role("button")
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(t.radius.lg)
        .hover(t.c.hover)
        .focusable(true)
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .on_press(f)
        .child(icon(glyph, 16.0).color(t.c.icon_muted))
        .child(text(label).font(t.ty.ui_medium).color(t.c.text_base))
        .child(text(about.to_owned()).font(t.ty.text_small).color(t.c.text_faint).grow(1.0).min_w(0.0).truncate());
    match open {
        Some(open) => {
            let sign = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
            line.expanded(open).child(icon(sign, 14.0).color(t.c.icon_faint))
        }
        None => line,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
