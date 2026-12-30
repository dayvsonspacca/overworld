use overworld_core::engine::{Command, Event, HandoffError, HandoffErrorKind};
use overworld_core::model::{Delivery, FileDiff, ThreadId};

use super::ide::Ide;
use super::world::{World, commit, git, read, write};

fn deliver(ide: &mut Ide, thread: ThreadId, message: &str) -> Result<String, HandoffError> {
    let how = Delivery::Merge;
    ide.send(Command::Deliver { thread, how, message: message.into() });
    delivered(ide, thread)
}

fn delivered(ide: &mut Ide, wanted: ThreadId) -> Result<String, HandoffError> {
    ide.expect("the delivery", |event| match event {
        Event::Delivered { thread, result } if *thread == wanted => Some(result.clone()),
        _ => None,
    })
}

fn push_main(ide: &mut Ide, wanted: ThreadId) -> Result<String, HandoffError> {
    ide.send(Command::PushMain { thread: wanted });
    ide.expect("the push", |event| match event {
        Event::Pushed { thread, result } if *thread == wanted => Some(result.clone()),
        _ => None,
    })
}

fn changes(ide: &mut Ide, wanted: ThreadId) -> Vec<FileDiff> {
    ide.send(Command::LoadDiff { thread: wanted });
    ide.expect("the diff", |event| match event {
        Event::Diff { thread, result } if *thread == wanted => Some(result.clone().unwrap()),
        _ => None,
    })
}

#[test]
fn the_same_lines_are_delivered_twice() {
    let world = World::new();
    let main = world.main();
    let mut ide = world.ide();
    let thread = ide.run_new("write app.txt one\\nTWO\\nthree\\n\nrun git commit -qam step");
    let said = deliver(&mut ide, thread, "Shout two\n\nBecause").unwrap();
    let head = git(&main, &["rev-parse", "HEAD"]);
    assert!(said.contains(&head[..7]), "{said}");
    assert_eq!(git(&main, &["log", "-1", "--format=%B"]).trim(), "Shout two\n\nBecause");
    assert_eq!(read(&main, "app.txt"), "one\nTWO\nthree\n");
    assert!(ide.shows(thread, "notice: Merged into main as "));

    ide.until("the new base", |ide| ide.worktree(thread).unwrap().base == head);
    assert_eq!(changes(&mut ide, thread), []);
    assert_eq!(
        deliver(&mut ide, thread, "Again").unwrap_err().message,
        "There are no changes to deliver."
    );

    ide.run(thread, "write app.txt one\\n2\\nthree\\n");
    let [change] = &changes(&mut ide, thread)[..] else {
        panic!("expected one file");
    };
    assert_eq!((change.added, change.removed), (1, 1));
    assert_eq!(change.before, "one\nTWO\nthree\n");
    deliver(&mut ide, thread, "Number two").unwrap();
    assert_eq!(read(&main, "app.txt"), "one\n2\nthree\n");
    assert_eq!(git(&main, &["rev-list", "--count", "HEAD"]), "3");
    assert_eq!(git(&main, &["status", "--porcelain"]), "");

    assert_eq!(push_main(&mut ide, thread).unwrap(), "main");
    let origin = git(&world.path("origin.git"), &["rev-parse", "main"]);
    assert_eq!(origin, git(&main, &["rev-parse", "HEAD"]));
    ide.open_thread(thread);
}

#[test]
fn a_dirty_main_folder_stops_the_delivery() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write new.txt 1");
    write(&world.main(), "app.txt", "mine");
    let error = deliver(&mut ide, thread, "New").unwrap_err();
    assert_eq!(error.kind, HandoffErrorKind::Other);
    assert!(error.message.contains("uncommitted changes"), "{}", error.message);
    assert_eq!(read(&world.main(), "app.txt"), "mine");

    git(&world.main(), &["checkout", "-q", "app.txt"]);
    deliver(&mut ide, thread, "New").unwrap();
    assert_eq!(read(&world.main(), "new.txt"), "1");
}

#[test]
fn a_conflict_changes_nothing() {
    let world = World::new();
    let main = world.main();
    let mut ide = world.ide();
    let thread = ide.run_new("write app.txt one\\nTWO\\nthree\\n");
    commit(&main, "app.txt", "one\n2\nthree\n");
    let head = git(&main, &["rev-parse", "HEAD"]);
    let error = deliver(&mut ide, thread, "Shout").unwrap_err();
    assert_eq!(error.kind, HandoffErrorKind::Conflict);
    assert!(error.message.contains("app.txt"), "{}", error.message);
    assert_eq!(git(&main, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&main, &["status", "--porcelain"]), "");
    assert_eq!(read(&ide.folder(thread), "app.txt"), "one\nTWO\nthree\n");

    // The agent solves it, and it goes through.
    let solve = "run git merge -q main; printf 'one\\n2!\\nthree\\n' > app.txt; git commit -qam solved";
    ide.run(thread, solve);
    deliver(&mut ide, thread, "Shout").unwrap();
    assert_eq!(read(&main, "app.txt"), "one\n2!\nthree\n");
}

#[test]
fn every_failure_is_an_answer() {
    let world = World::new();
    let mut ide = world.ide();
    let talk = ide.run_new("say Hi");
    let error = deliver(&mut ide, talk, "Nothing").unwrap_err();
    assert_eq!(error.message, "This thread has not changed anything yet.");
    let error = deliver(&mut ide, ThreadId::new(), "Nobody").unwrap_err();
    assert_eq!(error.kind, HandoffErrorKind::Other);
    push_main(&mut ide, ThreadId::new()).unwrap_err();

    let thread = ide.run_new("write a.txt 1");
    let error = deliver(&mut ide, thread, "  ").unwrap_err();
    assert_eq!(error.message, "Write a message for the commit.");
    std::fs::remove_dir_all(ide.folder(thread)).unwrap();
    deliver(&mut ide, thread, "Gone").unwrap_err();
    // The end of the test checks that nothing came as `Error`.
}

#[test]
fn work_on_another_branch_is_not_left_out_in_silence() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    ide.run(thread, "run git checkout -q -b login");
    let error = deliver(&mut ide, thread, "Login").unwrap_err();
    assert!(error.message.contains("is on login"), "{}", error.message);
    let branch = ide.worktree(thread).unwrap().branch;
    ide.run(thread, &format!("run git checkout -q {branch}"));
    deliver(&mut ide, thread, "Login").unwrap();
    assert_eq!(read(&world.main(), "a.txt"), "1");
}

#[test]
fn it_waits_for_the_agent() {
    let world = World::new();
    world.claude.hold("more");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    ide.say(thread, "say Still\npause more");
    let error = deliver(&mut ide, thread, "Early").unwrap_err();
    assert!(error.message.contains("still working"), "{}", error.message);
    assert_eq!(git(&world.main(), &["rev-list", "--count", "HEAD"]), "1");
    world.claude.release("more");
    ide.finish(thread);
    deliver(&mut ide, thread, "Now").unwrap();
}

#[test]
fn a_message_asked_before_the_delivery_comes_first() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    for _ in 0..10 {
        world.claude.hold("turn");
        ide.send(Command::SendPrompt { thread, text: "pause turn".into(), images: Vec::new() });
        let error = deliver(&mut ide, thread, "Early").unwrap_err();
        assert!(error.message.contains("still working"), "{}", error.message);
        world.claude.release("turn");
        ide.finish(thread);
    }
    // And as soon as it ends, the thread is free.
    for number in 0..10 {
        ide.run(thread, &format!("write a.txt again {number}"));
        deliver(&mut ide, thread, "Now").unwrap();
    }
}

#[test]
fn a_pull_request_that_cannot_be_opened_says_so() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let (how, message) = (Delivery::PullRequest, "New file".into());
    ide.send(Command::Deliver { thread, how, message });
    let error = delivered(&mut ide, thread).unwrap_err();
    assert_eq!(error.kind, HandoffErrorKind::Other);
    assert!(error.message.contains("does not know how to open"), "{}", error.message);
    // The branch is there, for the user to open it by hand.
    let branch = ide.worktree(thread).unwrap().branch;
    let origin = world.path("origin.git");
    assert_eq!(git(&origin, &["log", "-1", "--format=%s", &branch]), "New file");
}
