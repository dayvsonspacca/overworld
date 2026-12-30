use overworld_core::engine::{Command, Event, HandoffError, HandoffErrorKind};
use overworld_core::model::ThreadId;

use super::ide::Ide;
use super::world::{World, commit, git, read};

fn pushed(ide: &mut Ide, wanted: ThreadId) -> Result<String, HandoffError> {
    ide.expect("the push", |event| match event {
        Event::Pushed { thread, result } if *thread == wanted => Some(result.clone()),
        _ => None,
    })
}

fn push(ide: &mut Ide, thread: ThreadId) -> Result<String, HandoffError> {
    ide.send(Command::Push { thread });
    pushed(ide, thread)
}

fn pull(ide: &mut Ide, thread: ThreadId) -> Result<String, HandoffError> {
    ide.send(Command::PullBranch { thread });
    pushed(ide, thread)
}

#[test]
fn a_branch_is_pushed_with_a_note() {
    let world = World::new();
    let origin = world.path("origin.git");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1\nsay The form is missing|  \nsay |\t|x");
    let branch = ide.worktree(thread).unwrap().branch;
    assert_eq!(push(&mut ide, thread).unwrap(), branch);
    let files = git(&origin, &["ls-tree", "-r", "--name-only", &branch]);
    assert_eq!(files, ".gitignore\na.txt\napp.txt");
    let note = git(&origin, &["log", "-1", "--format=%B", &branch]);
    assert!(note.starts_with("wip: write a.txt 1\n") && note.contains("The form is missing"));
    assert!(ide.shows(thread, &format!("notice: Pushed {branch}")));

    // Nothing new, so no new commit.
    let head = git(&origin, &["rev-parse", &branch]);
    push(&mut ide, thread).unwrap();
    assert_eq!(git(&origin, &["rev-parse", &branch]), head);
    ide.run(thread, "write b.txt 2");
    push(&mut ide, thread).unwrap();
    assert_ne!(git(&origin, &["rev-parse", &branch]), head);
}

#[test]
fn a_branch_changed_on_both_sides_is_pulled_first() {
    let world = World::new();
    let laptop = world.clone("laptop");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let branch = push(&mut ide, thread).unwrap();
    git(&laptop, &["fetch", "-q"]);
    git(&laptop, &["switch", "-q", &branch]);
    commit(&laptop, "b.txt", "2");
    git(&laptop, &["push", "-q", "origin", &branch]);

    ide.run(thread, "write c.txt 3");
    let error = push(&mut ide, thread).unwrap_err();
    assert_eq!(error.kind, HandoffErrorKind::Diverged, "{}", error.message);
    assert_eq!(pull(&mut ide, thread).unwrap(), branch);
    assert_eq!(read(&ide.folder(thread), "b.txt"), "2");
    push(&mut ide, thread).unwrap();
    git(&laptop, &["pull", "-q"]);
    assert_eq!(read(&laptop, "c.txt"), "3");
}

#[test]
fn a_pull_with_conflicts_changes_nothing() {
    let world = World::new();
    let laptop = world.clone("laptop");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt mine");
    let branch = push(&mut ide, thread).unwrap();
    git(&laptop, &["fetch", "-q"]);
    git(&laptop, &["switch", "-q", &branch]);
    commit(&laptop, "a.txt", "theirs");
    git(&laptop, &["push", "-q", "origin", &branch]);

    ide.run(thread, "write a.txt ours");
    assert_eq!(push(&mut ide, thread).unwrap_err().kind, HandoffErrorKind::Diverged);
    let error = pull(&mut ide, thread).unwrap_err();
    assert_eq!(error.kind, HandoffErrorKind::Conflict);
    assert!(error.message.contains("a.txt"), "{}", error.message);
    let folder = ide.folder(thread);
    assert_eq!(read(&folder, "a.txt"), "ours");
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");
}

#[test]
fn without_a_remote_everything_explains_itself() {
    let world = World::new();
    let mut ide = world.open();
    let project = ide.add_project(&world.repository("local"));
    let thread = ide.run_new("write a.txt 1");
    for error in [push(&mut ide, thread).unwrap_err(), pull(&mut ide, thread).unwrap_err()] {
        assert_eq!(error.kind, HandoffErrorKind::Other);
        assert!(error.message.contains("no remote"), "{}", error.message);
    }
    let error = ide.refused(Command::ListRemoteBranches { project });
    assert!(error.contains("no remote"), "{error}");
}

#[test]
fn the_work_goes_on_in_another_computer() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1\nsay The form is missing");
    let branch = push(&mut ide, thread).unwrap();

    let clone = world.clone("laptop");
    let mut laptop = Ide::start(&world.path("laptop-data"), &world.claude);
    let project = laptop.add_project(&clone);
    laptop.send(Command::ListRemoteBranches { project });
    let branches = laptop.expect("the branches", |event| match event {
        Event::RemoteBranches { branches, .. } => Some(branches.clone()),
        _ => None,
    });
    assert_eq!(branches, [branch.as_str()]);

    laptop.send(Command::ContinueBranch { project, branch: branch.clone() });
    let there = laptop.created();
    laptop.finish(there);
    assert_eq!(laptop.threads[&there].title, "write a.txt 1");
    assert_eq!(laptop.worktree(there).unwrap().branch, branch);
    assert_eq!(read(&laptop.folder(there), "a.txt"), "1");
    let shown = [format!("notice: Continuing from {branch}."), "agent: I read the branch".into()];
    assert_eq!(laptop.shown(there), shown);
    let prompts = world.claude.prompts();
    let (folder, text) = prompts.last().unwrap();
    assert_eq!(*folder, laptop.folder(there));
    assert!(text.contains("Last request:\nwrite a.txt 1"), "{text}");
    assert!(text.contains("The form is missing\n</summary>"), "{text}");

    // It is already open there.
    let error = laptop.refused(Command::ContinueBranch { project, branch });
    assert!(error.contains("already open"), "{error}");

    // And back.
    laptop.run(there, "write form.txt 2");
    push(&mut laptop, there).unwrap();
    pull(&mut ide, thread).unwrap();
    assert_eq!(read(&ide.folder(thread), "form.txt"), "2");
}

#[test]
fn a_branch_that_does_not_exist_leaves_nothing() {
    let world = World::new();
    let mut ide = world.ide();
    let project = ide.project();
    let error = ide.refused(Command::ContinueBranch { project, branch: "ghost".into() });
    assert!(error.contains("does not exist on the remote"), "{error}");
    assert!(ide.threads.is_empty());
    assert_eq!(git(&world.main(), &["worktree", "list"]).lines().count(), 1);
}
