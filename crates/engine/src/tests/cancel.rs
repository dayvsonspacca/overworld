use overworld_core::engine::Command;
use overworld_core::model::{ThreadId, ThreadState};

use super::fake::Did;
use super::ide::Ide;
use super::world::{World, git, read};

fn stop(ide: &mut Ide, thread: ThreadId) {
    ide.send(Command::Cancel { thread });
    assert_eq!(ide.rest(thread), ThreadState::Idle);
    let stops = ide.shown(thread).into_iter().filter(|line| line.contains("You stopped the turn"));
    assert_eq!(stops.count(), 1, "{:#?}", ide.shown(thread));
}

#[test]
fn while_the_agent_starts() {
    let world = World::new();
    world.claude.hold("start");
    let mut ide = world.ide();
    let thread = ide.new_thread("say One");
    stop(&mut ide, thread);
    world.claude.release("start");
    ide.run(thread, "say Two");
    let texts: Vec<_> = world.claude.prompts().into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["say Two"]);
}

#[test]
fn while_the_session_opens() {
    let world = World::new();
    world.claude.hold("open");
    let mut ide = world.ide();
    let thread = ide.new_thread("say One");
    stop(&mut ide, thread);
    world.claude.release("open");
    ide.run(thread, "say Two");
    ide.open_thread(thread);
}

#[test]
fn while_the_session_is_resumed() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say One");
    ide.quit();
    let mut ide = world.open();
    world.claude.hold("resume");
    ide.say(thread, "say Two");
    stop(&mut ide, thread);
    ide.say(thread, "say Three");
    world.claude.release("resume");
    ide.finish(thread);
    assert!(!ide.shows(thread, "could not reopen"));
    assert_eq!(world.claude.count(|did| matches!(did, Did::New { .. })), 1);
}

#[test]
fn during_the_turn() {
    let world = World::new();
    world.claude.hold("never");
    let mut ide = world.ide();
    let thread = ide.new_thread("linger\nsay Thinking\npause never\nsay No");
    ide.wait_text(thread, "agent: Thinking");
    world.claude.hold("linger");
    stop(&mut ide, thread);
    assert!(!ide.shows(thread, "Running:"));
    ide.run(thread, "say Two");
    assert!(!ide.shows(thread, "agent: No"));
    // The session goes on.
    assert_eq!(world.claude.count(|did| matches!(did, Did::New { .. })), 1);
    assert_eq!(world.claude.count(|did| matches!(did, Did::Close { .. })), 0);
}

#[test]
fn at_any_moment() {
    let world = World::new();
    let mut ide = world.ide();
    for wait in 0..24 {
        let thread = ide.new_thread("say One\nwrite a.txt 1\nsay Two\nwrite b.txt 2");
        std::thread::sleep(std::time::Duration::from_millis(wait * 4));
        ide.send(Command::Cancel { thread });
        let state = ide.rest(thread);
        let may_be = [ThreadState::Idle, ThreadState::Finished];
        assert!(may_be.contains(&state), "{state:?}");
        ide.run(thread, "write c.txt 3");
        assert_eq!(read(&ide.folder(thread), "c.txt"), "3");
        ide.open_thread(thread);
    }
    assert_eq!(git(&world.main(), &["status", "--porcelain"]), "");
}

#[test]
fn right_after_asking_nothing_runs() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say One");
    for _ in 0..40 {
        ide.send(Command::SendPrompt { thread, text: "deaf".into(), images: Vec::new() });
        ide.send(Command::Cancel { thread });
        ide.expect("the stop", |event| {
            format!("{event:?}").contains("You stopped the turn").then_some(())
        });
        ide.until("the end", |ide| ide.state(thread) == ThreadState::Idle);
    }
    ide.run(thread, "say Two");
}

#[test]
fn with_a_question_open() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.new_thread("ask\nsay No");
    let question = ide.question(thread);
    stop(&mut ide, thread);
    assert!(ide.shows(thread, "notice: Closed without an answer: Please answer."));
    let answer = Command::Answer { thread, question: question.id, answer: "Blue".into() };
    assert!(ide.refused(answer).contains("no longer open"));
    ide.run(thread, "say Two");
    assert!(!ide.shows(thread, "agent: No"));
}

#[test]
fn with_a_message_in_line() {
    let world = World::new();
    world.claude.hold("never");
    let mut ide = world.ide();
    let thread = ide.new_thread("say Thinking\npause never");
    ide.wait_text(thread, "agent: Thinking");
    ide.say(thread, "say Second");
    stop(&mut ide, thread);
    assert_eq!(world.claude.prompts().len(), 1);

    // What was asked last, and not what was running.
    ide.retry(thread);
    ide.finish(thread);
    assert_eq!(world.claude.prompts()[1].1, "say Second");
    ide.run(thread, "say Third");
}

#[test]
fn during_the_move() {
    let world = World::new();
    world.claude.hold("resume");
    let mut ide = world.ide();
    let thread = ide.new_thread("write a.txt 1");
    ide.until("the worktree", |ide| ide.worktree(thread).is_some());
    stop(&mut ide, thread);
    world.claude.release("resume");
    ide.run(thread, "write b.txt 2");
    let folder = ide.folder(thread);
    assert_eq!(read(&folder, "b.txt"), "2");
    assert!(!folder.join("a.txt").exists());
    assert_eq!(world.claude.prompts().last().unwrap().0, folder);
}

#[test]
fn an_agent_that_does_not_listen() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.new_thread("say Thinking\ndeaf");
    ide.wait_text(thread, "agent: Thinking");
    stop(&mut ide, thread);
    ide.run(thread, "say Two");
}

#[test]
fn with_nothing_running() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say One");
    ide.send(Command::Cancel { thread });
    ide.run(thread, "say Two");
    assert!(!ide.shows(thread, "You stopped"));
}
