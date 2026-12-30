use std::path::PathBuf;
use std::process::Command as Process;

use overworld_core::engine::{Command, Event, UnreadableProject};
use overworld_core::model::{CleanupReason, Delivery, ThreadState, WorktreeInfo};

use super::ide::Ide;
use super::world::{World, git, read};

type Rows = (Vec<WorktreeInfo>, Vec<UnreadableProject>);

fn rows(ide: &mut Ide) -> Rows {
    ide.expect("the worktrees", |event| match event {
        Event::Worktrees { worktrees, unreadable } => {
            Some((worktrees.clone(), unreadable.clone()))
        }
        _ => None,
    })
}

fn list(ide: &mut Ide) -> Vec<WorktreeInfo> {
    ide.send(Command::ListWorktrees);
    let (worktrees, unreadable) = rows(ide);
    assert_eq!(unreadable, []);
    worktrees
}

fn remove(paths: &[PathBuf], discard_changes: bool) -> Command {
    Command::RemoveWorktrees { paths: paths.to_vec(), discard_changes }
}

#[test]
fn every_worktree_is_listed() {
    let world = World::new();
    let main = world.main();
    git(&main, &["worktree", "add", "-q", "-b", "outside", "../outside"]);
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let done = ide.run_new("write b.txt 2");
    let (how, message) = (Delivery::Merge, "Done".into());
    ide.send(Command::Deliver { thread: done, how, message });
    ide.expect("the delivery", |event| matches!(event, Event::Delivered { .. }).then_some(()));

    // Old enough to be forgotten.
    let old = "echo old > old.txt && git add . && git commit -qm old && touch -d 2020-01-01 \
        \"$(git rev-parse --git-dir)/index\" \"$(git rev-parse --git-dir)/logs/HEAD\"";
    let made = Process::new("sh")
        .args(["-c", old])
        .current_dir(world.path("outside"))
        .env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z")
        .status();
    assert!(made.unwrap().success());

    let found = list(&mut ide);
    assert_eq!(found.len(), 3);
    let row = |thread| found.iter().find(|row| row.thread == thread).unwrap();
    assert!(found.iter().all(|row| row.size_bytes > 0 && row.project == ide.project()));
    let working = row(Some(thread));
    assert_eq!(working.worktree.path, ide.folder(thread));
    assert_eq!((working.uncommitted_files, working.unpushed_commits), (1, 0));
    assert_eq!(working.cleanup, None);
    assert_eq!(row(Some(done)).cleanup, Some(CleanupReason::Merged));
    let outside = row(None);
    assert_eq!(outside.worktree.path, world.path("outside"));
    assert_eq!(outside.unpushed_commits, 1);
    let days = matches!(outside.cleanup, Some(CleanupReason::Abandoned { days }) if days > 365);
    assert!(days, "{:?}", outside.cleanup);
}

#[test]
fn removing_never_loses_work_without_saying() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    let error = ide.refused(remove(std::slice::from_ref(&folder), false));
    assert!(error.contains("work that would be lost"), "{error}");
    assert_eq!(rows(&mut ide).0.len(), 1);
    assert_eq!(read(&folder, "a.txt"), "1");

    ide.send(remove(std::slice::from_ref(&folder), true));
    assert_eq!(rows(&mut ide).0, []);
    assert!(!folder.exists());
    assert_eq!(ide.worktree(thread), None);

    // The conversation goes on in the main folder, until the next change.
    ide.run(thread, "say Still here");
    assert_eq!(world.claude.prompts().last().unwrap().0, world.main());
    assert!(!ide.shows(thread, "could not reopen"));
    ide.run(thread, "write b.txt 2");
    assert_ne!(ide.folder(thread), folder);
    assert_eq!(read(&ide.folder(thread), "b.txt"), "2");
}

#[test]
fn one_failure_does_not_stop_the_others() {
    let world = World::new();
    git(&world.main(), &["worktree", "add", "-q", "-b", "outside", "../outside"]);
    let mut ide = world.ide();
    let paths = [world.path("nowhere"), world.main(), world.path("outside")];
    let error = ide.refused(remove(&paths, false));
    assert_eq!(error.lines().count(), 2, "{error}");
    assert_eq!(rows(&mut ide).0, []);
    assert!(!world.path("outside").exists() && world.main().exists());
}

#[test]
fn a_worktree_in_use_is_not_removed() {
    let world = World::new();
    world.claude.hold("more");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    ide.say(thread, "say Still\npause more\nwrite b.txt 2");
    let error = ide.refused(remove(std::slice::from_ref(&folder), true));
    assert!(error.contains("is working"), "{error}");
    assert_eq!(rows(&mut ide).0.len(), 1);
    world.claude.release("more");
    ide.finish(thread);
    assert_eq!(read(&folder, "b.txt"), "2");
    // Free at once.
    ide.send(remove(&[folder], true));
    assert_eq!(rows(&mut ide).0, []);
}

#[test]
fn a_message_asked_before_the_removal_comes_first() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    for _ in 0..10 {
        world.claude.hold("turn");
        ide.send(Command::SendPrompt { thread, text: "pause turn".into(), images: Vec::new() });
        ide.refused(remove(std::slice::from_ref(&folder), true));
        world.claude.release("turn");
        assert_eq!(ide.rest(thread), ThreadState::Finished);
    }
}

#[test]
fn a_folder_deleted_by_hand_is_forgotten() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(list(&mut ide), []);
    ide.run(thread, "write b.txt 2");
    assert!(ide.shows(thread, "no longer exists. The thread is back in the project folder."));
    assert_ne!(ide.folder(thread), folder);
    assert_eq!(read(&ide.folder(thread), "b.txt"), "2");
    assert_eq!(git(&world.main(), &["status", "--porcelain"]), "");
}

#[test]
fn what_is_left_of_a_deleted_folder_can_be_removed() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    std::fs::remove_dir_all(&folder).unwrap();
    ide.send(remove(&[folder], true));
    assert_eq!(rows(&mut ide).0, []);
    assert_eq!(ide.worktree(thread), None);
    assert_eq!(git(&world.main(), &["branch"]), "* main");
}

#[test]
fn a_project_that_is_not_there_does_not_hide_the_others() {
    let world = World::new();
    let gone = world.repository("gone");
    git(&world.main(), &["worktree", "add", "-q", "-b", "outside", "../outside"]);
    let mut ide = world.ide();
    let project = ide.add_project(&gone);
    std::fs::remove_dir_all(&gone).unwrap();
    ide.send(Command::ListWorktrees);
    let (worktrees, unreadable) = rows(&mut ide);
    assert_eq!(worktrees.len(), 1);
    assert_eq!(unreadable.len(), 1);
    assert_eq!(unreadable[0].project, project);
    assert!(unreadable[0].reason.contains("does not exist"), "{}", unreadable[0].reason);
}
