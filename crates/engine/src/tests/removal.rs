//! Taking a project off the lists, and bringing it back.

use std::time::Duration;

use overworld_core::engine::{Command, Event};
use overworld_core::model::{Delivery, ProjectId, ThreadId, ThreadState};

use super::fake::Did;
use super::ide::Ide;
use super::world::{World, git, read, write};

fn remove(ide: &mut Ide, project: ProjectId) {
    let from = ide.log.len();
    ide.send(Command::RemoveProject { project });
    ide.until("the project to go", |ide| ide.projects.iter().all(|known| known.id != project));
    let answer: Vec<_> = ide.log[from..]
        .iter()
        .filter(|event| matches!(event, Event::Threads(_) | Event::Projects(_)))
        .collect();
    assert!(matches!(answer[..], [Event::Threads(_), Event::Projects(_)]), "{answer:?}");
}

fn worktrees(ide: &mut Ide) -> Vec<Option<ThreadId>> {
    ide.send(Command::ListWorktrees);
    ide.expect("the worktrees", |event| match event {
        Event::Worktrees { worktrees, unreadable } => {
            assert_eq!(*unreadable, []);
            Some(worktrees.iter().map(|row| row.thread).collect())
        }
        _ => None,
    })
}

/// Waits for the agent, which says nothing to the interface.
fn wait(what: &str, so: impl Fn() -> bool) {
    for _ in 0..3_000 {
        if so() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("waited too long for {what}");
}

/// What the interface was told about the thread since `from`.
fn about(ide: &Ide, thread: ThreadId, from: usize) -> Vec<Event> {
    let about = ide.log[from..].iter().filter(|event| match event {
        Event::ThreadChanged(changed) => changed.id == thread,
        Event::Threads(threads) => threads.iter().any(|listed| listed.id == thread),
        Event::MessageChanged { thread: of, .. }
        | Event::MessageDelta { thread: of, .. }
        | Event::Models { thread: of, .. }
        | Event::OpenTool { thread: of, .. } => *of == thread,
        _ => false,
    });
    about.cloned().collect()
}

#[test]
fn a_removed_project_comes_back_as_it_was() {
    let world = World::new();
    let mut ide = world.ide();
    let shop = ide.project();
    let other = ide.add_project(&world.repository("other"));
    let thread = ide.run_new("write a.txt 1");
    assert_eq!(ide.threads[&thread].project, other, "the first by name");
    ide.send(Command::NewThread { project: shop, prompt: "write b.txt 2".into() });
    let gone = ide.created();
    ide.finish(gone);
    let (before, folder) = (ide.threads.clone(), ide.folder(gone));
    ide.open_thread(gone);
    let shown = ide.shown(gone);
    assert_eq!(worktrees(&mut ide).len(), 2);

    remove(&mut ide, shop);
    assert_eq!(ide.projects.iter().map(|project| project.id).collect::<Vec<_>>(), [other]);
    assert_eq!(ide.threads.keys().collect::<Vec<_>>(), [&thread]);
    assert_eq!(worktrees(&mut ide), [Some(thread)]);
    wait("the session to close", || world.agent.open_sessions().len() == 1);
    assert_eq!(read(&folder, "b.txt"), "2");
    assert!(git(&world.main(), &["branch"]).contains("overworld/write-b-txt-2"));
    ide.refused(Command::SendPrompt { thread: gone, text: "say Hi".into(), images: Vec::new() });
    ide.refused(Command::NewThread { project: shop, prompt: "say Hi".into() });
    ide.refused(Command::RemoveProject { project: shop });
    let paths = vec![folder.clone()];
    ide.refused(Command::RemoveWorktrees { paths, discard_changes: true });
    assert!(folder.exists());

    // Now without having it in memory.
    ide.quit();
    let mut ide = world.open();
    assert_eq!(ide.projects.len(), 1);
    assert_eq!(ide.threads.keys().collect::<Vec<_>>(), [&thread]);
    assert_eq!(worktrees(&mut ide), [Some(thread)]);

    for _ in 0..2 {
        let from = ide.log.len();
        assert_eq!(ide.add_project(&world.main()), shop);
        let threads = ide.log[from..].iter().any(|event| matches!(event, Event::Threads(_)));
        assert!(threads && ide.threads.len() == 2);
        assert_eq!(ide.threads[&gone].worktree, before[&gone].worktree);
        ide.open_thread(gone);
        assert_eq!(ide.shown(gone), shown);
        remove(&mut ide, shop);
    }
    ide.add_project(&world.main());
    ide.run(gone, "write c.txt 3");
    assert!(!ide.shows(gone, "starts over"));
    assert_eq!(read(&folder, "c.txt"), "3");
    assert_eq!(worktrees(&mut ide).len(), 2);
}

#[test]
fn a_project_with_a_thread_in_the_middle_of_something_stays() {
    let world = World::new();
    world.agent.hold("more");
    let mut ide = world.ide();
    let project = ide.project();
    let thread = ide.new_thread("say Here\npause more\nask");
    ide.wait_text(thread, "agent: Here");
    let error = ide.refused(Command::RemoveProject { project });
    assert!(error.contains("\"say Here\" is working"), "{error}");
    world.agent.release("more");
    let question = ide.question(thread);
    let error = ide.refused(Command::RemoveProject { project });
    assert!(error.contains("is waiting for your answer"), "{error}");
    assert_eq!((ide.projects.len(), ide.threads.len()), (1, 1));
    ide.answer(thread, question.id, "Blue");
    ide.finish(thread);
    remove(&mut ide, project);
    assert!(ide.threads.is_empty());
}

#[test]
fn a_message_asked_before_the_removal_is_answered() {
    let world = World::new();
    let mut ide = world.ide();
    let project = ide.project();
    let thread = ide.run_new("say Hi");
    for _ in 0..10 {
        world.agent.hold("turn");
        ide.send(Command::SendPrompt { thread, text: "pause turn".into(), images: Vec::new() });
        ide.refused(Command::RemoveProject { project });
        world.agent.release("turn");
        ide.rest(thread);

        // The other way around.
        let late = Command::SendPrompt { thread, text: "say Late".into(), images: Vec::new() };
        ide.send(Command::RemoveProject { project });
        let error = ide.refused(late);
        assert!(error.contains("no longer exists"), "{error}");
        assert!(ide.threads.is_empty() && ide.projects.is_empty());
        ide.add_project(&world.main());
        assert_eq!(ide.state(thread), ThreadState::Finished);
    }
}

#[cfg(unix)]
#[test]
fn a_project_stays_until_its_deliveries_end() {
    use std::os::unix::fs::PermissionsExt;

    let world = World::new();
    let mut ide = world.ide();
    let project = ide.project();
    let thread = ide.run_new("write a.txt 1");
    let go = world.path("go");
    let hook = world.path("origin.git/hooks/pre-receive");
    let script = format!("#!/bin/sh\nwhile [ ! -e '{}' ]; do sleep 0.05; done\n", go.display());
    std::fs::write(&hook, script).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    git(&world.main(), &["commit", "-q", "--allow-empty", "-m", "New"]);

    for step in [Command::Push { thread }, Command::PushMain { thread }] {
        let _ = std::fs::remove_file(&go);
        ide.send(step);
        let error = ide.refused(Command::RemoveProject { project });
        assert!(error.contains("still being delivered, sent"), "{error}");
        std::fs::write(&go, "").unwrap();
        ide.expect("the push", |event| match event {
            Event::Pushed { result, .. } => Some(result.clone().unwrap()),
            _ => None,
        });
    }
    ide.send(Command::Deliver { thread, how: Delivery::Merge, message: "Done".into() });
    ide.refused(Command::RemoveProject { project });
    ide.expect("the delivery", |event| match event {
        Event::Delivered { result, .. } => Some(result.clone().unwrap()),
        _ => None,
    });
    // At once.
    remove(&mut ide, project);
    assert!(ide.threads.is_empty());
}

#[test]
fn a_project_stays_until_a_branch_arrives() {
    let world = World::new();
    git(&world.main(), &["push", "-q", "origin", "main:feature"]);
    let mut ide = world.ide();
    let project = ide.project();
    ide.send(Command::ContinueBranch { project, branch: "feature".into() });
    ide.refused(Command::RemoveProject { project });
    let thread = match ide.threads.keys().next() {
        Some(thread) => *thread,
        None => ide.created(),
    };
    ide.finish(thread);
    remove(&mut ide, project);

    ide.add_project(&world.main());
    let branch = "ghost".to_owned();
    ide.refused(Command::ContinueBranch { project, branch });
    remove(&mut ide, project);
}

#[test]
fn what_comes_late_does_not_bring_it_back() {
    let world = World::new();
    world.agent.hold("linger");
    let mut ide = world.ide();
    let project = ide.project();
    let busy = ide.run_new("write a.txt 1\nlinger");
    // Stopped for the user, while its session still opens.
    world.agent.hold("open");
    let opening = ide.new_thread("say Two");
    wait("the second session", || world.agent.times_at("open") == 2);
    ide.send(Command::Cancel { thread: opening });
    assert_eq!(ide.rest(opening), ThreadState::Idle);

    let from = ide.log.len();
    remove(&mut ide, project);
    world.agent.release("linger");
    world.agent.release("open");
    let opened = |did: &Did| matches!(did, Did::New { .. });
    wait("the second session to open", || world.agent.count(opened) == 2);
    wait("the sessions to close", || world.agent.open_sessions().is_empty());
    ide.run_nothing();
    assert_eq!(about(&ide, busy, from), []);
    assert_eq!(about(&ide, opening, from), []);
    assert!(ide.threads.is_empty());

    ide.add_project(&world.main());
    for thread in [busy, opening] {
        ide.run(thread, "say Back");
        assert!(ide.shows(thread, "agent: Back"));
    }
    assert!(!ide.shows(busy, "starts over"));
}

#[test]
fn a_message_right_after_coming_back_keeps_its_session() {
    let world = World::new();
    let mut ide = world.ide();
    let project = ide.project();
    let thread = ide.run_new("say One");
    for _ in 0..10 {
        remove(&mut ide, project);
        ide.add_project(&world.main());
        ide.run(thread, "say Again");
    }
    assert_eq!(world.agent.count(|did| matches!(did, Did::New { .. })), 1);
    assert_eq!(world.agent.open_sessions().len(), 1);
}

#[test]
fn a_list_of_worktrees_asked_before_never_shows_a_removed_project() {
    let world = World::new();
    let mut ide = world.ide();
    let project = ide.project();
    ide.run_new("write a.txt 1");
    for _ in 0..10 {
        ide.send(Command::ListWorktrees);
        ide.send(Command::RemoveProject { project });
        let mut removed = false;
        ide.expect("the worktrees", |event| match event {
            Event::Projects(projects) => {
                removed = projects.is_empty();
                None
            }
            Event::Worktrees { worktrees, .. } => {
                assert!(!removed || worktrees.is_empty());
                Some(())
            }
            _ => None,
        });
        ide.until("the project to go", |ide| ide.projects.is_empty());
        ide.add_project(&world.main());
    }
}

#[test]
fn another_clone_leaves_the_removed_one_as_it_is() {
    let world = World::new();
    let clone = world.clone("shop-again");
    let mut ide = world.ide();
    let project = ide.project();
    let thread = ide.run_new("write a.txt 1");
    let worktree = ide.worktree(thread);
    remove(&mut ide, project);

    let second = ide.add_project(&clone);
    assert_ne!(second, project);
    assert!(ide.threads.is_empty());
    assert_eq!(worktrees(&mut ide), []);
    let there = ide.run_new("write b.txt 2");
    assert!(git(&clone, &["branch"]).contains("overworld/write-b-txt-2"));

    let error = ide.refused(Command::AddProject { path: world.main() });
    assert!(error.contains("already here"), "{error}");
    remove(&mut ide, second);
    ide.quit();

    // Each folder has its own.
    let mut ide = world.open();
    assert_eq!(ide.add_project(&world.main()), project);
    assert_eq!(ide.threads.keys().collect::<Vec<_>>(), [&thread]);
    assert_eq!(ide.worktree(thread), worktree);
    remove(&mut ide, project);
    assert_eq!(ide.add_project(&clone), second);
    assert_eq!(ide.threads.keys().collect::<Vec<_>>(), [&there]);
}

#[test]
fn a_folder_that_moved_keeps_its_worktrees() {
    for (restart, removed) in [(true, true), (false, true), (false, false)] {
        let world = World::new();
        let mut ide = world.ide();
        let project = ide.project();
        let thread = ide.run_new("write a.txt 1");
        let folder = ide.folder(thread);
        if removed {
            remove(&mut ide, project);
        }
        if restart {
            ide.quit();
            ide = world.open();
        }
        let moved = world.path("moved");
        std::fs::rename(world.main(), &moved).unwrap();
        assert_eq!(ide.add_project(&moved), project);
        assert_eq!((ide.projects.len(), ide.projects[0].name.as_str()), (1, "moved"));
        assert_eq!(ide.folder(thread), folder);
        ide.run(thread, "write b.txt 2");
        assert_eq!(ide.folder(thread), folder);
        ide.send(Command::Deliver { thread, how: Delivery::Merge, message: "Done".into() });
        ide.expect("the delivery", |event| match event {
            Event::Delivered { result, .. } => Some(result.clone().unwrap()),
            _ => None,
        });
        assert_eq!((read(&moved, "a.txt"), read(&moved, "b.txt")), ("1".into(), "2".into()));
    }
}

#[test]
fn worktrees_of_a_folder_that_is_gone_are_left_behind() {
    // With another clone somewhere else, and in the same place.
    for name in ["shop-again", "shop"] {
        for restart in [true, false] {
            let world = World::new();
            let mut ide = world.ide();
            let project = ide.project();
            let thread = ide.run_new("write a.txt 1");
            let folder = ide.folder(thread);
            remove(&mut ide, project);
            if restart {
                ide.quit();
                ide = world.open();
            }
            std::fs::remove_dir_all(world.main()).unwrap();
            let clone = world.clone(name);
            assert_eq!(ide.add_project(&clone), project);
            assert_eq!(ide.worktree(thread), None);
            assert_eq!(read(&folder, "a.txt"), "1");
            ide.open_thread(thread);
            assert!(ide.shows(thread, "Its files are still there"));
            ide.run(thread, "write b.txt 2");
            assert_ne!(ide.folder(thread), folder);
            assert_eq!(read(&ide.folder(thread), "b.txt"), "2");
            assert_eq!(worktrees(&mut ide), [Some(thread)]);
        }
    }
}

#[test]
fn a_project_without_a_remote_comes_back_too() {
    let world = World::new();
    let path = world.repository("local");
    write(&path, "src/lib.rs", "");
    let mut ide = world.open();
    let project = ide.add_project(&path);
    remove(&mut ide, project);
    ide.send(Command::AddProject { path: path.join("src") });
    ide.until("the project", |ide| !ide.projects.is_empty());
    assert_eq!(ide.project(), project);
}

#[test]
fn a_submodule_keeps_its_worktrees() {
    let world = World::new();
    let origin = world.path("origin.git");
    let allow = ["-c", "protocol.file.allow=always", "submodule", "--quiet", "add"];
    let above = world.repository("above");
    git(&above, &[&allow[..], &[origin.to_str().unwrap(), "sub"]].concat());
    let mut ide = world.open();
    let project = ide.add_project(&above.join("sub"));
    let thread = ide.run_new("write a.txt 1");
    let worktree = ide.worktree(thread);
    for restart in [false, true] {
        remove(&mut ide, project);
        if restart {
            ide.quit();
            ide = world.open();
        }
        assert_eq!(ide.add_project(&above.join("sub")), project);
        assert_eq!(ide.worktree(thread), worktree);
    }
}

#[test]
fn a_third_clone_is_refused_whatever_happened_to_the_others() {
    let world = World::new();
    let (second, third) = (world.clone("a-second"), world.clone("third"));
    let mut ide = world.ide();
    let project = ide.project();
    remove(&mut ide, project);
    ide.add_project(&second);
    std::fs::remove_dir_all(&second).unwrap();
    assert_eq!(ide.add_project(&world.main()), project);
    let error = ide.refused(Command::AddProject { path: third });
    assert!(error.contains(world.main().to_str().unwrap()), "{error}");
}
