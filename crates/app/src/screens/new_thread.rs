//! New thread: project, first message, or a remote branch to continue.

mod branches;
mod composer;

use std::path::{Path, PathBuf};

use overworld_core::engine::{Command, Event};
use overworld_core::model::{Project, ProjectId, Thread};
use rune::{Cursor, Cx, El, FileDialogOptions, Icon, TextEdit, Tx, col, icon, row, text};

pub use branches::load as show_branches;
pub use composer::composer;

use super::first_use;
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
    Checking(PathBuf),
    Failed(String),
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        // Without threads there is only one thing to do on Home: write.
        Event::Projects(_) if !s.loaded => s.new_thread.draft.focused = s.threads.is_empty(),
        Event::Projects(projects) => project_added(s, projects),
        Event::ThreadChanged(thread) if is_created(s, thread) => {
            let sent = s.new_thread.creating.take().and_then(|c| c.prompt);
            // What was written meanwhile, or never sent, stays.
            if sent.as_deref() == Some(s.new_thread.draft.text.trim()) {
                s.new_thread.draft = TextEdit::default();
            }
            s.new_thread.project = None;
            s.new_thread.branches.close();
            if matches!(s.route, Route::Home | Route::NewThread) {
                s.open_thread(thread.id);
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
            if matches!(&ui.add, AddProject::Checking(p) if p == path) {
                ui.add = AddProject::Failed(error.to_owned());
            }
        }
        Command::ListRemoteBranches { project } => ui.branches.failed(*project, error),
        _ => {}
    }
}

fn project_added(s: &mut State, projects: &[Project]) {
    let AddProject::Checking(path) = &s.new_thread.add else { return };
    let added = projects.iter().find(|p| s.project(p.id).is_none());
    // Adding a known project again just picks it.
    let known = projects.iter().filter(|p| path.starts_with(&p.path));
    let picked = added.or_else(|| known.max_by_key(|p| p.path.components().count())).map(|p| p.id);
    s.new_thread.add = AddProject::Idle;
    if let Some(id) = picked {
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
fn is_free(s: &State) -> bool {
    s.new_thread.creating.is_none() && adding(s).is_none()
}

fn can_create(s: &State) -> bool {
    !s.new_thread.draft.text.trim().is_empty() && is_free(s) && chosen(s).is_some() && first_use::claude_ready(s)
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
    tx.open_folder(options, |s: &mut State, answer, _| match answer {
        Ok(Some(path)) => add_folder(s, path),
        Ok(None) => {}
        Err(error) => {
            s.new_thread.add = AddProject::Failed(format!("Could not open the folder picker: {error}"));
        }
    });
}

pub fn add_folder(s: &mut State, path: PathBuf) {
    dismiss(s);
    s.new_thread.add = AddProject::Checking(path.clone());
    s.send(Command::AddProject { path });
}

/// The folder being checked, while the engine has not answered.
pub fn adding(s: &State) -> Option<&Path> {
    if let AddProject::Checking(path) = &s.new_thread.add { Some(path) } else { None }
}

/// Why the last folder was refused.
pub fn add_problem(s: &State, t: Look) -> Option<El> {
    if let AddProject::Failed(e) = &s.new_thread.add { Some(problem(t, e, dismiss)) } else { None }
}

/// Whether one of the messages of this module already shows `error`.
pub fn shows(s: &State, error: &str) -> bool {
    s.new_thread.error.as_deref() == Some(error)
        || matches!(&s.new_thread.add, AddProject::Failed(e) if e == error)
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
        .cursor(Cursor::Pointer)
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
mod tests {
    use super::*;
    use crate::demo;
    use overworld_core::model::ThreadId;

    fn write(s: &mut State, text: &str) {
        s.new_thread.draft = TextEdit::default();
        s.new_thread.draft.insert(text);
    }

    #[test]
    fn opens_the_thread_it_created_and_clears_the_draft() {
        let mut s = demo::state();
        let project = s.projects[3].id;
        start(&mut s, Some(project));
        write(&mut s, "  Change the logo\n");
        create(&mut s, &mut Tx::default());
        assert!(!can_create(&s), "a second Enter must not create another");
        s.pump();
        let thread = s.current().unwrap();
        assert_eq!((thread.project, thread.title.as_str()), (project, "Change the logo"));
        assert!(s.new_thread.draft.text.is_empty());
    }

    #[test]
    fn a_thread_that_arrives_after_the_user_left_does_not_pull_them_back() {
        let mut s = demo::state();
        let other = s.threads[4].id;
        write(&mut s, "Hi");
        create(&mut s, &mut Tx::default());
        s.open_thread(other);
        s.pump();
        assert_eq!(s.route, Route::Thread(other));
    }

    #[test]
    fn other_threads_changing_do_not_count_as_the_created_one() {
        let mut s = demo::state();
        start(&mut s, None);
        let known = s.threads[0].clone();
        wait_for_thread(&mut s, known.project, None);
        s.apply(Event::ThreadChanged(known.clone()));
        let child = Thread { id: ThreadId::new(), parent: Some(known.id), ..known };
        s.apply(Event::ThreadChanged(child));
        assert_eq!(s.route, Route::NewThread);
    }

    #[test]
    fn a_failure_keeps_the_text_and_shows_only_by_the_field() {
        let mut s = demo::state();
        write(&mut s, "Hi");
        let project = chosen(&s).unwrap().id;
        wait_for_thread(&mut s, project, Some("Hi".into()));
        s.apply(Event::Error { command: Some(Command::ListWorktrees), message: "not this".into() });
        assert!(!can_create(&s) && !shows(&s, "not this"), "still waiting");
        let command = Some(Command::NewThread { project, prompt: "Hi".into() });
        s.apply(Event::Error { command, message: "no disk".into() });
        assert!(shows(&s, "no disk"));
        assert!(can_create(&s));
        dismiss(&mut s);
        assert_eq!(s.error, None);
    }

    #[test]
    fn the_project_used_last_comes_chosen() {
        let mut s = demo::state();
        let last = s.threads[0].project;
        start(&mut s, None);
        assert_eq!(chosen(&s).unwrap().id, last);
    }

    #[test]
    fn the_project_does_not_change_when_another_thread_moves() {
        let mut s = demo::state();
        start(&mut s, None);
        let before = chosen(&s).unwrap().id;
        let mut other = s.threads.iter().find(|x| x.project != before).unwrap().clone();
        other.updated_at = s.now + 1;
        s.apply(Event::ThreadChanged(other));
        assert_ne!(s.threads[0].project, before);
        assert_eq!(chosen(&s).unwrap().id, before);
    }

    #[test]
    fn continuing_a_branch_keeps_the_message_not_sent() {
        let mut s = demo::state();
        write(&mut s, "Hi");
        let project = chosen(&s).unwrap().id;
        wait_for_thread(&mut s, project, None);
        s.send(Command::ContinueBranch { project, branch: "feature/coupon".into() });
        s.pump();
        assert_eq!(s.current().unwrap().title, "feature/coupon");
        assert_eq!(s.new_thread.draft.text, "Hi");
    }

    #[test]
    fn a_known_folder_picks_the_innermost_project() {
        let mut s = demo::state();
        let mut inner = s.projects[0].clone();
        inner.id = ProjectId::new();
        inner.path = s.projects[0].path.join("site");
        s.projects.push(inner.clone());
        s.new_thread.add = AddProject::Checking(inner.path.clone());
        s.apply(Event::Projects(s.projects.clone()));
        assert_eq!(chosen(&s).unwrap().id, inner.id);
    }

    #[test]
    fn an_added_project_comes_chosen() {
        let mut s = demo::state();
        add_folder(&mut s, "/home/ana/Projects/fresh".into());
        s.pump();
        assert_eq!(chosen(&s).unwrap().name, "fresh");
        assert_eq!(adding(&s), None);
    }

    #[test]
    fn a_refused_folder_says_why() {
        let mut s = demo::state();
        add_folder(&mut s, "/home/ana/Downloads".into());
        s.pump();
        assert!(matches!(&s.new_thread.add, AddProject::Failed(e) if e.starts_with("Downloads is not")));
        assert_eq!(s.projects.len(), 4);
    }

    #[test]
    fn a_project_without_remote_is_not_asked_for_branches() {
        let mut s = demo::state();
        let local = s.projects.iter().find(|p| p.remote.is_none()).unwrap().id;
        start(&mut s, Some(local));
        branches::load(&mut s);
        assert!(!s.pump());
    }
}
