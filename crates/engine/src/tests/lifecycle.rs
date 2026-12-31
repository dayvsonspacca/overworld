//! Closing, reopening and deleting threads.

use overworld_core::engine::{Command, Event};
use overworld_core::model::{Delivery, ThreadId};

use super::ide::Ide;
use super::world::{World, git};

fn close(ide: &mut Ide, thread: ThreadId, discard_changes: bool) {
    ide.send(Command::CloseThread { thread, discard_changes });
    ide.until("the thread to close", |ide| ide.threads[&thread].closed);
}

fn branches(world: &World) -> String {
    git(&world.main(), &["branch", "--format=%(refname:short)"])
}

#[test]
fn a_delivered_thread_closes_without_leaving_anything() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    let how = Delivery::Merge;
    ide.send(Command::Deliver { thread, how, message: "New file".into() });
    ide.expect("the delivery", |event| match event {
        Event::Delivered { thread: of, result } if *of == thread => Some(result.clone().unwrap()),
        _ => None,
    });

    close(&mut ide, thread, false);
    assert_eq!(ide.worktree(thread), None);
    assert!(!folder.exists());
    assert_eq!(branches(&world), "main");

    // The conversation stays, and comes back closed.
    ide.quit();
    let mut ide = world.open();
    assert!(ide.threads[&thread].closed);
    ide.open_thread(thread);
    assert!(ide.shows(thread, "notice: Merged into main as "));

    ide.send(Command::ReopenThread { thread });
    ide.until("the thread to reopen", |ide| !ide.threads[&thread].closed);
    ide.send(Command::CloseThread { thread, discard_changes: false });
    ide.until("the thread to close", |ide| ide.threads[&thread].closed);
    // Writing goes on with it, in a new worktree.
    ide.run(thread, "write b.txt 2");
    assert!(!ide.threads[&thread].closed);
    assert!(ide.folder(thread).join("b.txt").exists());
}

#[test]
fn closing_does_not_lose_work_unless_asked() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    let error = ide.refused(Command::CloseThread { thread, discard_changes: false });
    assert!(error.contains("would be lost"), "{error}");
    assert!(!ide.threads[&thread].closed);
    assert!(folder.exists());

    close(&mut ide, thread, true);
    assert!(!folder.exists());
    assert_eq!(branches(&world), "main");
}

#[test]
fn deleting_takes_the_conversation_and_the_worktree() {
    let world = World::new();
    let mut ide = world.ide();
    let kept = ide.run_new("say Hi");
    let thread = ide.run_new("write a.txt 1");
    let folder = ide.folder(thread);
    ide.send(Command::DeleteThread { thread });
    ide.expect("the deletion", |event| (*event == Event::ThreadDeleted(thread)).then_some(()));
    assert!(!folder.exists());
    assert_eq!(branches(&world), "main");
    ide.refused(Command::OpenThread { thread });

    ide.quit();
    let ide = world.open();
    assert_eq!(ide.threads.keys().collect::<Vec<_>>(), [&kept]);
}
