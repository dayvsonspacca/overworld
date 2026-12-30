use overworld_core::model::ThreadState;

use super::world::{World, git};

#[test]
fn a_permission_comes_with_the_reason_and_goes_on_after_the_answer() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    let from = ide.log.len();
    ide.say(thread, "run git push -q origin HEAD:refs/heads/mine\nsay Pushed");
    let question = ide.question(thread);
    assert!(question.text.contains("push"), "{}", question.text);
    assert!(question.text.starts_with("The agent "), "{}", question.text);
    let options: Vec<_> = question.options.iter().map(|option| option.label.as_str()).collect();
    assert_eq!(options, ["Allow", "Deny"]);

    let error = {
        let answer = "always".into();
        let (question, thread) = (question.id, thread);
        ide.refused(overworld_core::engine::Command::Answer { thread, question, answer })
    };
    assert!(error.contains("Choose one of the options"), "{error}");
    assert_eq!(ide.state(thread), ThreadState::WaitingForUser);

    ide.answer(thread, question.id, "yes");
    ide.finish(thread);
    assert!(ide.shows(thread, "-> Some(\"yes\")"));
    assert!(ide.shows(thread, "Done: git push"));
    assert!(git(&world.path("origin.git"), &["branch"]).contains("mine"));
    use ThreadState::{Finished, WaitingForUser, Working};
    assert_eq!(ide.states(thread, from), [Working, WaitingForUser, Working, Finished]);
    ide.open_thread(thread);
}

#[test]
fn a_message_sent_meanwhile_does_not_hide_the_question() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.new_thread("ask");
    let question = ide.question(thread);
    ide.say(thread, "say Second");
    ide.run_nothing();
    assert_eq!(ide.state(thread), ThreadState::WaitingForUser);
    ide.answer(thread, question.id, "Red");
    ide.wait_text(thread, "agent: Second");
    ide.finish(thread);
}

#[test]
fn a_denied_permission_does_nothing() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    ide.say(thread, "run git push -q origin HEAD:refs/heads/mine\nsay Fine");
    let question = ide.question(thread);
    ide.answer(thread, question.id, "no");
    ide.finish(thread);
    assert!(ide.shows(thread, "Denied: git push"));
    assert!(ide.shows(thread, "agent: Fine"));
    assert_eq!(git(&world.path("origin.git"), &["branch"]), "* main");
}

#[test]
fn a_withdrawn_question_closes_by_itself() {
    let world = World::new();
    world.claude.hold("withdraw");
    let mut ide = world.ide();
    let thread = ide.new_thread("withdraw\nsay Never mind");
    ide.question(thread);
    world.claude.release("withdraw");
    ide.finish(thread);
    assert!(ide.shows(thread, "notice: Closed without an answer: "));
    ide.open_thread(thread);
}

#[test]
fn every_answer_is_recorded_however_fast_the_agent_is() {
    let world = World::new();
    let mut ide = world.ide();
    for _ in 0..60 {
        let thread = ide.new_thread("ask");
        let question = ide.question(thread);
        ide.answer(thread, question.id, "Red");
        ide.finish(thread);
        assert!(ide.shows(thread, "-> Some(\"Red\")"), "{:?}", ide.shown(thread));
        assert!(ide.shows(thread, "agent: Painting in Red"));
        ide.open_thread(thread);
    }
}

#[test]
fn two_questions_wait_for_two_answers() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.new_thread("together ask & ask");
    let last = ide.question(thread);
    ide.until("both questions", |ide| {
        ide.shown(thread).iter().filter(|line| line.starts_with("question")).count() == 2
    });
    ide.answer(thread, last.id, "Red");
    ide.wait_text(thread, "Some(\"Red\")");
    assert_eq!(ide.state(thread), ThreadState::WaitingForUser);
    let other = ide.question(thread);
    ide.answer(thread, other.id, "Blue");
    ide.finish(thread);
}
