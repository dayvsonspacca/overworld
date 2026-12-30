use std::time::{Duration, Instant};

use overworld_core::engine::Command;
use overworld_core::model::ThreadState;

use super::fake::Did;
use super::world::{World, read};

#[test]
fn everything_is_there_the_next_time() {
    let world = World::new();
    let mut ide = world.ide();
    let talk = ide.run_new("say One");
    let work = ide.run_new("write a.txt 1");
    let (threads, shown) = (ide.threads.clone(), ide.shown(work));
    ide.quit();

    let mut ide = world.open();
    assert_eq!(ide.threads, threads);
    assert_eq!(world.claude.count(|did| *did == Did::Start), 1, "only when there is work");
    ide.open_thread(work);
    assert_eq!(ide.shown(work), shown);
    ide.run(work, "write b.txt 2");
    assert_eq!(read(&ide.folder(work), "b.txt"), "2");
    ide.run(talk, "say Two");
    // Both go on with their conversations.
    assert_eq!(world.claude.count(|did| matches!(did, Did::New { .. })), 2);
    assert!(!ide.shows(talk, "could not reopen"));
}

#[test]
fn a_turn_that_was_running_failed() {
    let world = World::new();
    world.claude.hold("linger");
    let mut ide = world.ide();
    let thread = ide.new_thread("say One\nlinger\nask\nsay Two");
    ide.question(thread);
    // As in a crash, without `Quit`.
    drop(ide);

    let mut ide = world.open();
    let closed = ThreadState::Failed("Overworld was closed during this turn.".into());
    assert_eq!(ide.state(thread), closed);
    ide.open_thread(thread);
    assert_eq!(
        ide.shown(thread)[1..],
        [
            "agent: One",
            "Failed: Tests",
            "notice: Closed without an answer: Please answer.",
        ]
    );
    ide.retry(thread);
    let question = ide.question(thread);
    ide.answer(thread, question.id, "Blue");
    ide.finish(thread);
    assert!(ide.shows(thread, "agent: Painting in Blue\n\nTwo"));
}

#[test]
fn quitting_during_a_turn_is_fast_and_keeps_the_text() {
    let world = World::new();
    world.claude.hold("never");
    let mut ide = world.ide();
    let thread = ide.new_thread("say Hello|, world\npause never");
    ide.wait_text(thread, "agent: Hello, world");
    let took = ide.quit();
    assert!(took < Duration::from_secs(5), "{took:?}");

    let mut ide = world.open();
    assert!(matches!(ide.state(thread), ThreadState::Failed(_)));
    ide.open_thread(thread);
    assert!(ide.shows(thread, "agent: Hello, world"));
}

#[test]
fn quitting_while_much_happens_silences_it() {
    for _ in 0..5 {
        let world = World::new();
        let mut ide = world.ide();
        for _ in 0..4 {
            ide.new_thread(&"say Word\n".repeat(200));
        }
        ide.quit();
    }
}

#[test]
fn nothing_starts_after_quitting() {
    let world = World::new();
    world.claude.hold("never");
    let mut ide = world.ide();
    let thread = ide.new_thread("say One\npause never");
    ide.wait_text(thread, "agent: One");
    ide.say(thread, "say Two");
    ide.send(Command::Quit);
    // As the real one, that `Quit` kills.
    world.claude.kill();
    ide.send(Command::SendPrompt { thread, text: "say Three".into(), images: Vec::new() });
    let before = Instant::now();
    while before.elapsed() < Duration::from_millis(300) {
        assert_eq!(world.claude.count(|did| *did == Did::Start), 1);
        std::thread::sleep(Duration::from_millis(10));
    }
    ide.quit();
    let ide = world.open();
    assert!(matches!(ide.state(thread), ThreadState::Failed(_)));
}
