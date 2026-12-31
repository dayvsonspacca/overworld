//! Which worktrees go, what goes with them, and the deletion under way.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use overworld_core::engine::Command;
use overworld_core::model::{CleanupReason, ThreadState, WorktreeInfo};

use super::Listing;
use crate::format::count;
use crate::state::State;

#[derive(Default)]
pub struct Cleaning {
    pub selected: HashSet<PathBuf>,
    /// What the open confirmation is about.
    pub asking: Option<Vec<PathBuf>>,
    /// The confirmation waits for a list made after it opened.
    pub checking: bool,
    /// Lists asked for and not arrived, which must not count as answers to a deletion.
    pub refreshing: usize,
    pub running: Option<Running>,
    /// How many went and the space that came back, until the user goes on.
    pub done: Option<(usize, u64)>,
    pub error: Option<String>,
}

pub struct Running {
    pub paths: Vec<PathBuf>,
    pub bytes: u64,
    /// Commands not answered yet.
    pub answers: usize,
}

/// What exists nowhere but in a worktree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loss {
    pub files: usize,
    pub commits: usize,
}

impl Loss {
    #[must_use]
    pub fn of(w: &WorktreeInfo) -> Self {
        // A squash leaves commits that were never sent, but their work is in the main branch.
        let commits = if w.cleanup == Some(CleanupReason::Merged) { 0 } else { w.unpushed_commits };
        Self { files: w.uncommitted_files, commits }
    }

    #[must_use]
    pub fn total<'a>(rows: impl IntoIterator<Item = &'a WorktreeInfo>) -> Self {
        rows.into_iter().map(Self::of).fold(Self::default(), |a, b| Self {
            files: a.files + b.files,
            commits: a.commits + b.commits,
        })
    }

    #[must_use]
    pub fn is_none(self) -> bool {
        self == Self::default()
    }

    /// "4 files and 2 commits".
    #[must_use]
    pub fn words(self) -> String {
        let files = count(self.files, "file", "files");
        let commits = count(self.commits, "commit", "commits");
        match (self.files, self.commits) {
            (_, 0) => files,
            (0, _) => commits,
            _ => format!("{files} and {commits}"),
        }
    }
}

/// "Delete 3 worktrees and lose 4 files".
#[must_use]
pub fn delete_label(n: usize, loss: Loss) -> String {
    let what = if n == 1 { "Delete worktree".to_owned() } else { format!("Delete {n} worktrees") };
    if loss.is_none() { what } else { format!("{what} and lose {}", loss.words()) }
}

#[must_use]
pub fn reason(reason: CleanupReason) -> String {
    match reason {
        CleanupReason::Merged => "Branch already merged".into(),
        CleanupReason::Abandoned { days } => {
            format!("Idle for {}", count(usize::try_from(days).unwrap_or(usize::MAX), "day", "days"))
        }
    }
}

/// Whether an agent is working in it. Deleting it would pull the floor from under the turn.
#[must_use]
pub fn busy(s: &State, w: &WorktreeInfo) -> bool {
    w.thread.and_then(|id| s.thread(id)).is_some_and(|t| t.state == ThreadState::Working)
}

pub fn rows(s: &State) -> &[WorktreeInfo] {
    match &s.worktree.listing {
        Listing::Ready(rows) => rows,
        Listing::Loading | Listing::Failed(_) => &[],
    }
}

fn among(s: &State, wanted: impl Fn(&Path) -> bool) -> Vec<&WorktreeInfo> {
    rows(s).iter().filter(|w| wanted(&w.worktree.path) && !busy(s, w)).collect()
}

/// The selected worktrees that can go now.
pub fn selected(s: &State) -> Vec<&WorktreeInfo> {
    among(s, |p| s.worktree.cleaning.selected.contains(p))
}

/// What the confirmation is about.
pub fn asked(s: &State) -> Vec<&WorktreeInfo> {
    among(s, |p| s.worktree.cleaning.asking.as_ref().is_some_and(|a| a.iter().any(|x| x == p)))
}

/// The ones the engine says were forgotten.
pub fn candidates(s: &State) -> Vec<&WorktreeInfo> {
    rows(s).iter().filter(|w| w.cleanup.is_some() && !busy(s, w)).collect()
}

pub fn toggle(s: &mut State, path: &Path) {
    let cleaning = &mut s.worktree.cleaning;
    (cleaning.done, cleaning.error) = (None, None);
    if !cleaning.selected.remove(path) {
        cleaning.selected.insert(path.to_owned());
    }
}

pub fn select_candidates(s: &mut State) {
    let paths: Vec<PathBuf> = candidates(s).iter().map(|w| w.worktree.path.clone()).collect();
    let cleaning = &mut s.worktree.cleaning;
    (cleaning.done, cleaning.error) = (None, None);
    cleaning.selected.extend(paths);
}

/// Deletes the selected ones, asking first when something would be lost.
pub fn delete_selected(s: &mut State) {
    let rows = selected(s);
    let paths: Vec<PathBuf> = rows.iter().map(|w| w.worktree.path.clone()).collect();
    if Loss::total(rows).is_none() { delete(s, &paths) } else { ask(s, paths) }
}

pub fn ask(s: &mut State, paths: Vec<PathBuf>) {
    let cleaning = &mut s.worktree.cleaning;
    (cleaning.done, cleaning.error) = (None, None);
    cleaning.asking = Some(paths);
    // What the user agrees to lose has to be what is there now, not when the tool was opened.
    cleaning.checking = true;
    refresh(s);
}

/// Asks for the list again. A deletion brings one by itself.
pub fn refresh(s: &mut State) {
    if s.worktree.cleaning.running.is_none() {
        s.worktree.cleaning.refreshing += 1;
        s.send(Command::ListWorktrees);
    }
}

pub fn delete_asked(s: &mut State) {
    if s.worktree.cleaning.checking {
        return;
    }
    let paths: Vec<PathBuf> = asked(s).iter().map(|w| w.worktree.path.clone()).collect();
    s.worktree.cleaning.asking = None;
    delete(s, &paths);
}

/// Only those whose loss the user saw go with permission to lose. If one of the others changed
/// since it was listed, the engine refuses it.
fn delete(s: &mut State, paths: &[PathBuf]) {
    if s.worktree.cleaning.running.is_some() {
        return;
    }
    let going = among(s, |p| paths.iter().any(|x| x == p));
    let bytes = going.iter().map(|w| w.size_bytes).sum();
    let paths = going.iter().map(|w| w.worktree.path.clone()).collect();
    let (safe, losing): (Vec<_>, Vec<_>) = going.into_iter().partition(|w| Loss::of(w).is_none());
    let commands: Vec<Command> = [(safe, false), (losing, true)]
        .into_iter()
        .filter(|(rows, _)| !rows.is_empty())
        .map(|(rows, discard_changes)| Command::RemoveWorktrees {
            paths: rows.iter().map(|w| w.worktree.path.clone()).collect(),
            discard_changes,
        })
        .collect();
    if commands.is_empty() {
        return;
    }
    let cleaning = &mut s.worktree.cleaning;
    (cleaning.done, cleaning.error) = (None, None);
    cleaning.running = Some(Running { paths, bytes, answers: commands.len() });
    for command in commands {
        s.send(command);
    }
}

/// A new list, which also answers a deletion.
pub fn listed(cleaning: &mut Cleaning, rows: &[WorktreeInfo]) {
    let refreshed = cleaning.refreshing > 0;
    cleaning.refreshing = cleaning.refreshing.saturating_sub(1);
    cleaning.checking = false;
    let is_there = |p: &PathBuf| rows.iter().any(|w| w.worktree.path == *p);
    cleaning.selected.retain(is_there);
    if let Some(asking) = &mut cleaning.asking {
        asking.retain(is_there);
        if asking.is_empty() {
            cleaning.asking = None;
        }
    }
    let Some(running) = &mut cleaning.running else { return };
    if !refreshed {
        running.answers = running.answers.saturating_sub(1);
    }
    let left = running.paths.iter().filter(|p| is_there(p)).count();
    if left == 0 {
        cleaning.done = Some((running.paths.len(), running.bytes));
        cleaning.running = None;
    } else if running.answers == 0 {
        let what = count(left, "worktree is still", "worktrees are still");
        cleaning.error = Some(format!("{what} on disk. Try deleting again."));
        cleaning.running = None;
    }
}

/// A deletion stopped halfway. The list of what is left comes right after.
pub fn failed(cleaning: &mut Cleaning, error: &str) {
    if cleaning.running.take().is_some() {
        cleaning.error = Some(error.to_owned());
    }
}

/// Without knowing what is there now, the deletion that waited for it does not happen.
pub fn list_failed(cleaning: &mut Cleaning, error: &str) {
    cleaning.refreshing = cleaning.refreshing.saturating_sub(1);
    let was_checking = std::mem::take(&mut cleaning.checking);
    if was_checking {
        cleaning.asking = None;
    }
    // The engine says it could not list what is left.
    if cleaning.running.take().is_some() || was_checking {
        cleaning.error = Some(error.to_owned());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::{Arc, Mutex};

    use overworld_core::engine::{Engine, Event, UnreadableProject};
    use overworld_core::model::{Project, ProjectId, Thread, ThreadId, Worktree};

    use super::*;
    use crate::state::Inbox;

    #[derive(Default)]
    struct Spy(Mutex<Vec<Command>>);

    impl Engine for Spy {
        fn send(&self, command: Command) {
            self.0.lock().unwrap().push(command);
        }
    }

    fn info(name: &str, files: usize, commits: usize, cleanup: Option<CleanupReason>) -> WorktreeInfo {
        WorktreeInfo {
            project: ProjectId::new(),
            thread: None,
            worktree: Worktree { path: name.into(), branch: name.into(), base: String::new() },
            size_bytes: 100,
            uncommitted_files: files,
            unpushed_commits: commits,
            cleanup,
        }
    }

    fn list(worktrees: Vec<WorktreeInfo>) -> Event {
        Event::Worktrees { worktrees, unreadable: Vec::new() }
    }

    #[test]
    fn a_project_that_cannot_be_read_does_not_look_deleted() {
        let (gone, other) = (info("gone", 0, 0, None), info("other", 0, 0, None));
        let project = gone.project;
        let (mut s, _spy) = state(vec![gone, other]);
        toggle(&mut s, Path::new("gone"));
        toggle(&mut s, Path::new("other"));
        delete_selected(&mut s);
        let reason = "The folder does not exist.".to_owned();
        let unreadable = vec![UnreadableProject { project, reason }];
        s.apply(Event::Worktrees { worktrees: Vec::new(), unreadable });
        assert_eq!(s.worktree.cleaning.done, None);
        assert_eq!(rows(&s).len(), 1);
        assert!(s.worktree.cleaning.error.is_some());
    }

    fn state(rows: Vec<WorktreeInfo>) -> (State, Arc<Spy>) {
        let spy = Arc::new(Spy::default());
        let mut s = State::new(spy.clone(), Inbox::default(), 0);
        s.apply(list(rows));
        (s, spy)
    }

    fn removals(spy: &Spy) -> Vec<(Vec<PathBuf>, bool)> {
        let sent = spy.0.lock().unwrap();
        sent.iter()
            .filter_map(|c| match c {
                Command::RemoveWorktrees { paths, discard_changes } => Some((paths.clone(), *discard_changes)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn nothing_is_lost_without_asking_and_only_what_was_shown() {
        let (mut s, spy) = state(vec![info("clean", 0, 0, None), info("dirty", 4, 0, None)]);
        toggle(&mut s, Path::new("clean"));
        toggle(&mut s, Path::new("dirty"));
        delete_selected(&mut s);
        assert!(removals(&spy).is_empty(), "asks first");
        delete_asked(&mut s);
        assert!(removals(&spy).is_empty(), "waits for what is there now");
        s.apply(list(vec![info("clean", 0, 0, None), info("dirty", 5, 0, None)]));
        delete_asked(&mut s);
        assert_eq!(removals(&spy), [(vec!["clean".into()], false), (vec!["dirty".into()], true)]);
    }

    #[test]
    fn a_clean_selection_goes_at_once() {
        let merged = Some(CleanupReason::Merged);
        let (mut s, spy) = state(vec![info("a", 0, 3, merged), info("b", 0, 0, None)]);
        select_candidates(&mut s);
        delete_selected(&mut s);
        assert_eq!(removals(&spy), [(vec!["a".into()], false)]);
        s.apply(list(vec![info("b", 0, 0, None)]));
        assert_eq!(s.worktree.cleaning.done, Some((1, 100)));
        assert!(s.worktree.cleaning.selected.is_empty());
    }

    #[test]
    fn the_worktree_of_a_working_thread_stays() {
        let project = Project { id: ProjectId::new(), name: "p".into(), path: "p".into(), remote: None };
        let mut row = info("viva", 0, 0, Some(CleanupReason::Merged));
        let thread = Thread {
            id: ThreadId::new(),
            project: project.id,
            parent: None,
            title: String::new(),
            state: ThreadState::Working,
            model: None,
            worktree: Some(row.worktree.clone()),
            updated_at: 0,
            usage: None,
            pull_request: None,
            closed: false,
        };
        row.thread = Some(thread.id);
        let (mut s, spy) = state(vec![row]);
        s.threads.push(thread);
        assert!(candidates(&s).is_empty());
        ask(&mut s, vec!["viva".into()]);
        s.worktree.cleaning.checking = false;
        delete_asked(&mut s);
        assert!(removals(&spy).is_empty());
    }

    #[test]
    fn a_failed_check_deletes_nothing() {
        let (mut s, spy) = state(vec![info("dirty", 4, 0, None)]);
        ask(&mut s, vec!["dirty".into()]);
        s.apply(Event::Error { command: None, message: "Something else.".into() });
        assert!(s.worktree.cleaning.asking.is_some());
        s.apply(Event::Error { command: Some(Command::ListWorktrees), message: "The disk is gone.".into() });
        delete_asked(&mut s);
        assert!(s.worktree.cleaning.asking.is_none() && removals(&spy).is_empty());
    }

    #[test]
    fn what_stays_behind_is_said() {
        let (mut s, _spy) = state(vec![info("a", 0, 0, None), info("b", 0, 0, None)]);
        toggle(&mut s, Path::new("a"));
        toggle(&mut s, Path::new("b"));
        delete_selected(&mut s);
        s.apply(list(vec![info("b", 0, 0, None)]));
        assert!(s.worktree.cleaning.running.is_none());
        assert_eq!(s.worktree.cleaning.error.as_deref(), Some("1 worktree is still on disk. Try deleting again."));
    }

    #[test]
    fn the_button_says_what_is_lost() {
        assert_eq!(delete_label(3, Loss { files: 4, commits: 0 }), "Delete 3 worktrees and lose 4 files");
        assert_eq!(delete_label(1, Loss { files: 1, commits: 2 }), "Delete worktree and lose 1 file and 2 commits");
        assert_eq!(delete_label(2, Loss::default()), "Delete 2 worktrees");
    }
}
