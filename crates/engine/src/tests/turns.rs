use overworld_core::engine::{Command, Event};
use overworld_core::model::{MessageBody, ThreadState};

use super::fake::Did;
use super::world::World;

#[test]
fn a_turn_arrives_in_order_and_is_stored_as_shown() {
    let world = World::new();
    let mut ide = world.ide();
    let from = ide.log.len();
    let thread = ide.run_new("say Hel|lo, |world\nsay Bye");
    assert_eq!(
        ide.shown(thread),
        ["user: say Hel|lo, |world\nsay Bye", "agent: Hello, world\n\nBye"]
    );
    assert_eq!(ide.states(thread, from), [ThreadState::Working, ThreadState::Finished]);
    let deltas = ide.log.iter().filter(|event| matches!(event, Event::MessageDelta { .. }));
    assert_eq!(deltas.count(), 3);
    assert_eq!(ide.threads[&thread].title, "say Hel|lo, |world");

    ide.open_thread(thread);
    ide.until("the thread to be seen", |ide| ide.state(thread) == ThreadState::Idle);
    assert_eq!(world.agent.prompts().len(), 1);
}

#[test]
fn a_long_title_is_cut_between_words() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new(&format!("\n  say {}", "word ".repeat(30)));
    let title = &ide.threads[&thread].title;
    assert!(title.ends_with(" word…") && title.chars().count() <= 61, "{title}");
}

#[test]
fn a_message_sent_during_a_turn_waits_for_it() {
    let world = World::new();
    world.agent.hold("first");
    let mut ide = world.ide();
    let from = ide.log.len();
    let thread = ide.new_thread("say One\npause first\nsay Two");
    ide.wait_text(thread, "agent: One");
    ide.say(thread, "say Three");
    ide.run_nothing();
    assert_eq!(world.agent.prompts().len(), 1);
    world.agent.release("first");
    ide.finish(thread);
    assert_eq!(ide.states(thread, from), [ThreadState::Working, ThreadState::Finished]);
    assert_eq!(
        ide.shown(thread),
        [
            "user: say One\npause first\nsay Two",
            "agent: One",
            "user: say Three",
            "agent: Two",
            "agent: Three",
        ]
    );
    ide.open_thread(thread);
    assert_eq!(world.agent.count(|did| matches!(did, Did::New { .. })), 1);
}

#[test]
fn messages_sent_together_run_in_order() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say Hi");
    for number in 0..60 {
        let text = format!("say Number {number}.");
        ide.send(Command::SendPrompt { thread, text, images: Vec::new() });
    }
    ide.wait_text(thread, "agent: Number 59.");
    ide.finish(thread);
    let prompts = world.agent.prompts();
    for (number, (_, text)) in prompts[1..].iter().enumerate() {
        assert_eq!(*text, format!("say Number {number}."));
    }
}

#[test]
fn a_message_sent_as_a_turn_ends_is_still_followed() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.new_thread("say Number 0.");
    for number in 1..40 {
        // Right behind the last thing the turn before says.
        ide.wait_text(thread, &format!("Number {}.", number - 1));
        ide.say(thread, &format!("ask\nsay Number {number}."));
        let question = ide.question(thread);
        ide.answer(thread, question.id, "Blue");
        ide.until("the answer", |ide| {
            ide.shown(thread).iter().filter(|line| line.contains("Some(\"Blue\")")).count()
                == number
        });
    }
    ide.finish(thread);
    ide.open_thread(thread);
}

#[test]
fn threads_work_at_the_same_time() {
    let world = World::new();
    world.agent.hold("all");
    let mut ide = world.ide();
    let threads: Vec<_> = (0..3).map(|_| ide.new_thread("say Here\npause all")).collect();
    for thread in &threads {
        ide.wait_text(*thread, "agent: Here");
    }
    world.agent.release("all");
    for thread in threads {
        ide.finish(thread);
    }
    assert_eq!(world.agent.count(|did| *did == Did::Start), 1);
}

#[test]
fn what_the_agent_does_is_shown() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("run echo hi");
    let call = ide.messages(thread).iter().find_map(|message| match &message.body {
        MessageBody::Tool(call) => Some(call.clone()),
        _ => None,
    });
    assert_eq!(call.unwrap().detail.trim_end(), "$ echo hi\n\nhi");
    assert!(ide.shows(thread, "Done: echo hi"));
}

#[test]
fn a_call_that_ends_after_the_turn_stays_in_its_place() {
    let world = World::new();
    world.agent.hold("linger");
    let mut ide = world.ide();
    let thread = ide.run_new("linger\nsay In background");
    world.agent.release("linger");
    ide.until("the end of the call", |ide| {
        ide.messages(thread).iter().any(|message| {
            matches!(&message.body, MessageBody::Tool(call) if call.detail.contains("Passed"))
        })
    });
    assert_eq!(
        ide.shown(thread),
        ["user: linger\nsay In background", "Done: Tests", "agent: In background"]
    );
    ide.open_thread(thread);
}

#[test]
fn the_model_changes_from_the_next_message_on() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say Hi");
    assert_eq!(ide.threads[&thread].model.as_deref(), Some("opus"));
    ide.send(Command::SetModel { thread, model: "haiku".into() });
    ide.run(thread, "say Again");
    assert_eq!(ide.threads[&thread].model.as_deref(), Some("haiku"));
    let changed = |did: &Did| matches!(did, Did::Model { model, .. } if model == "haiku");
    assert_eq!(world.agent.count(changed), 1);
    ide.open_thread(thread);
    ide.expect("the models", |event| {
        matches!(event, Event::Models { available, .. } if available.iter().map(|m| m.name.as_str()).eq(["Opus", "Haiku"]))
            .then_some(())
    });
}

#[test]
fn images_and_comments_say_where_they_come_from() {
    let world = World::new();
    let image = world.path("photo.png");
    std::fs::write(&image, b"\x89PNG\r\n\x1a\n").unwrap();
    let mut ide = world.ide();
    let thread = ide.run_new("say Hi");
    ide.send(Command::SendPrompt { thread, text: "say Nice".into(), images: vec![image] });
    ide.wait_text(thread, "user: say Nice\n\nAttached: photo.png");
    ide.wait_text(thread, "agent: Nice");
    ide.finish(thread);
    let text = "Too long".into();
    ide.send(Command::CommentLine { thread, path: "app.txt".into(), line: 2, text });
    ide.wait_text(thread, "user: In `app.txt`, line 2:\n\nToo long");
    ide.wait_text(thread, "You said: Too long");
    ide.finish(thread);
}

#[test]
fn loading_again_never_goes_back_in_time() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say Hi");
    for _ in 0..30 {
        ide.send(Command::Load);
        ide.say(thread, "say Again");
        ide.send(Command::Load);
        ide.finish(thread);
        // Whatever the last list said, the thread ended.
        ide.send(Command::ListWorktrees);
        ide.expect("the answer", |event| {
            matches!(event, Event::Worktrees { .. }).then_some(())
        });
        assert_eq!(ide.state(thread), ThreadState::Finished);
    }
}
