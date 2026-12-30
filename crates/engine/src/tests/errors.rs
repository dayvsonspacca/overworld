use overworld_core::engine::{AgentStatus, Command, Event};
use overworld_core::model::{Provider, ThreadState};

use super::fake::Did;
use super::ide::Ide;
use super::world::World;

fn failure(state: ThreadState) -> String {
    let ThreadState::Failed(reason) = state else {
        panic!("it is {state:?}");
    };
    reason
}

fn sign_in(ide: &mut Ide) {
    ide.send(Command::SignIn(Provider::default()));
    ide.expect("the sign in", |event| {
        (*event == Event::Agent { provider: Provider::default(), status: AgentStatus::Ready }).then_some(())
    });
}

#[test]
fn signing_in_and_trying_again() {
    let world = World::new();
    world.agent.sign(false);
    let mut ide = world.ide();
    let thread = ide.new_thread("say Hi");
    assert_eq!(failure(ide.rest(thread)), "Connect the agent again to go on.");
    assert!(ide.log.contains(&Event::Agent { provider: Provider::default(), status: AgentStatus::SignedOut }));
    assert!(world.agent.prompts().is_empty());
    sign_in(&mut ide);
    ide.retry(thread);
    ide.finish(thread);
    assert_eq!(ide.shown(thread), ["user: say Hi", "agent: Hi"]);
}

#[test]
fn a_login_that_ends_in_the_middle() {
    let world = World::new();
    let mut ide = world.ide();
    let other = ide.run_new("say Here");
    let thread = ide.new_thread("say One\nexpire\nsay Two");
    assert_eq!(failure(ide.rest(thread)), "Connect the agent again to go on.");
    // The user closes the page the first time.
    world.agent.hold("browser");
    let from = ide.log.len();
    ide.send(Command::SignIn(Provider::default()));
    ide.run_nothing();
    assert!(!ide.log[from..].contains(&Event::Agent { provider: Provider::default(), status: AgentStatus::Ready }));
    world.agent.release("browser");
    sign_in(&mut ide);
    ide.retry(thread);
    ide.finish(thread);
    assert!(ide.shows(thread, "agent: Two"));
    // It does not go on with the agent that was signed out.
    ide.run(other, "say Still here");
}

#[test]
fn trying_again_repeats_the_message_or_goes_on() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.new_thread("fail Limit reached");
    assert_eq!(failure(ide.rest(thread)), "Internal error: Limit reached");
    ide.retry(thread);
    ide.rest(thread);
    ide.say(thread, "say One\nfail Overloaded\nsay Two");
    assert_eq!(failure(ide.rest(thread)), "Internal error: Overloaded");
    ide.retry(thread);
    ide.finish(thread);
    assert!(ide.shows(thread, "agent: Two"));
    let prompts = world.agent.prompts();
    assert_eq!(prompts[1].1, "fail Limit reached");
    assert!(prompts[3].1.starts_with("Your last turn was interrupted"));
}

#[test]
fn a_failure_with_a_message_in_line_is_not_lost() {
    let world = World::new();
    world.agent.hold("first");
    let mut ide = world.ide();
    let thread = ide.new_thread("say One\npause first\nfail Limit reached");
    ide.wait_text(thread, "agent: One");
    ide.say(thread, "say Two");
    ide.run_nothing();
    world.agent.release("first");
    ide.finish(thread);
    assert!(ide.shows(thread, "agent: Two"));
    assert!(ide.shows(thread, "notice: The turn failed: Internal error: Limit reached"), "{:#?}", ide.shown(thread));
}

#[test]
fn an_agent_that_dies_is_started_again() {
    let world = World::new();
    world.agent.hold("linger");
    world.agent.hold("death");
    let mut ide = world.ide();
    let other = ide.run_new("say Here");
    let thread = ide.new_thread("linger\nsay One\npause death\ndie");
    ide.wait_text(thread, "agent: One");
    world.agent.release("death");
    let reason = failure(ide.rest(thread));
    assert!(reason.contains("The agent"), "{reason}");
    assert!(ide.shows(thread, "Failed: Tests"), "{:?}", ide.shown(thread));
    for thread in [thread, other] {
        ide.run(thread, "say Back");
        assert!(ide.shows(thread, "agent: Back"));
    }
    assert_eq!(world.agent.count(|did| *did == Did::Start), 2);
    assert_eq!(world.agent.count(|did| matches!(did, Did::New { .. })), 2);
    ide.open_thread(thread);
}

#[test]
fn a_resume_that_fails_keeps_the_conversation() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say One");
    ide.quit();
    world.agent.break_resume(Some("Too slow"));
    let mut ide = world.open();
    ide.say(thread, "say Two");
    assert!(failure(ide.rest(thread)).contains("Too slow"));
    world.agent.break_resume(None);
    ide.send(Command::Retry { thread });
    ide.wait_text(thread, "agent: Two");
    ide.finish(thread);
    assert!(!ide.shows(thread, "starts over"));
    assert_eq!(world.agent.count(|did| matches!(did, Did::New { .. })), 1);
    assert_eq!(world.agent.count(|did| matches!(did, Did::Resume { .. })), 1);
}

#[test]
fn a_conversation_that_the_agent_deleted_starts_over() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say One");
    ide.quit();
    world.agent.forget_conversations();
    let mut ide = world.open();
    ide.run(thread, "say Two");
    ide.open_thread(thread);
    assert!(ide.shows(thread, "The agent no longer has this conversation"));
    assert!(ide.shows(thread, "agent: Two"));
    ide.quit();
    // The new one is the one that goes on.
    let mut ide = world.open();
    ide.run(thread, "say Three");
    let notices = ide.shown(thread).into_iter().filter(|line| line.contains("starts over"));
    assert_eq!(notices.count(), 0);
}

#[test]
fn an_agent_that_cannot_be_installed() {
    let world = World::new();
    world.agent.break_install(Some("No space left"));
    let mut ide = world.ide();
    let thread = ide.new_thread("say Hi");
    assert_eq!(failure(ide.rest(thread)), "No space left");
    assert!(ide.log.contains(&Event::Agent { provider: Provider::default(), status: AgentStatus::Unavailable("No space left".into()) }));
    world.agent.break_install(None);
    ide.retry(thread);
    ide.finish(thread);
}

#[test]
fn a_model_that_no_longer_exists() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say One");
    ide.send(Command::SetModel { thread, model: "old".into() });
    ide.say(thread, "say Two");
    let reason = failure(ide.rest(thread));
    assert!(reason.contains("Could not use the model old"), "{reason}");
    ide.send(Command::SetModel { thread, model: "haiku".into() });
    ide.retry(thread);
    ide.finish(thread);
    assert!(ide.shows(thread, "agent: Two"));
}
