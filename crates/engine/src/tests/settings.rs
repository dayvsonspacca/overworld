use overworld_core::engine::{Command, Event};
use overworld_core::model::{Settings, ThreadId};

use super::fake::Did;
use super::ide::Ide;
use super::world::World;

fn prefer(model: Option<&str>) -> Command {
    Command::ChangeSettings(Settings { default_model: model.map(Into::into) })
}

/// Every pair of settings and models that was told, in order.
fn told(ide: &Ide) -> Vec<(Option<&str>, Vec<&str>)> {
    let told = ide.log.iter().filter_map(|event| match event {
        Event::Settings { settings, models } => {
            Some((settings.default_model.as_deref(), models.iter().map(|model| model.id.as_str()).collect()))
        }
        _ => None,
    });
    told.collect()
}

fn model(ide: &Ide, thread: ThreadId) -> Option<&str> {
    ide.threads[&thread].model.as_deref()
}

#[test]
fn the_settings_come_first_and_again_when_something_changes() {
    let world = World::new();
    let mut ide = world.ide();
    let at = |wanted: fn(&Event) -> bool| ide.log.iter().position(wanted).unwrap();
    let settings = at(|event| matches!(event, Event::Settings { .. }));
    assert!(settings < at(|event| matches!(event, Event::Threads(_))));
    assert_eq!(told(&ide), [(None, vec![])]);

    ide.run_new("say Hi");
    ide.run_new("say Hi again");
    ide.send(prefer(Some("haiku")));
    ide.run_nothing();
    let models = vec!["opus", "haiku"];
    let all = [(None, vec![]), (None, models.clone()), (Some("haiku"), models.clone())];
    assert_eq!(told(&ide), all);

    ide.quit();
    assert_eq!(told(&world.open()), [(Some("haiku"), models)]);
}

#[test]
fn settings_that_cannot_be_read_are_the_default_ones() {
    let world = World::new();
    let mut ide = world.ide();
    ide.send(prefer(Some("haiku")));
    ide.run_nothing();
    ide.quit();
    super::world::write(&world.path("data"), "settings.json", "{ \"default_mod");
    let mut ide = world.open();
    assert_eq!(told(&ide), [(None, vec![])]);
    ide.send(prefer(Some("opus")));
    ide.run_nothing();
    ide.quit();
    assert_eq!(told(&world.open()), [(Some("opus"), vec![])]);
}

#[test]
fn settings_that_cannot_be_saved_do_not_change() {
    let world = World::new();
    let mut ide = world.ide();
    // Nothing can take the place of a folder.
    super::world::write(&world.path("data"), "settings.json/file", "");
    let error = ide.refused(prefer(Some("haiku")));
    assert!(error.contains("Could not save"), "{error}");
    assert_eq!(told(&ide), [(None, vec![])]);
    let thread = ide.run_new("say Hi");
    assert_eq!(model(&ide, thread), Some("opus"));
}

#[test]
fn a_new_thread_starts_with_the_default_model() {
    let world = World::new();
    let mut ide = world.ide();
    let before = ide.run_new("write a.txt 1");
    ide.send(prefer(Some("haiku")));
    let thread = ide.new_thread("say Hi");
    assert_eq!(model(&ide, thread), Some("haiku"));
    ide.finish(thread);
    assert_eq!(model(&ide, thread), Some("haiku"));
    let used = |did: &Did| matches!(did, Did::Model { model, .. } if model == "haiku");
    assert_eq!(world.agent.count(used), 1);

    ide.run(before, "say Again");
    assert_eq!(model(&ide, before), Some("opus"));

    ide.send(Command::Push { thread: before });
    ide.expect("the push", |event| matches!(event, Event::Pushed { .. }).then_some(()));
    let branch = ide.worktree(before).unwrap().branch;
    let mut laptop = Ide::start(&world.path("laptop-data"), &world.agent);
    let project = laptop.add_project(&world.clone("laptop"));
    laptop.send(prefer(Some("haiku")));
    laptop.send(Command::ContinueBranch { project, branch });
    let there = laptop.created();
    laptop.finish(there);
    assert_eq!(model(&laptop, there), Some("haiku"));
}

#[test]
fn a_default_model_that_no_longer_exists() {
    let world = World::new();
    let mut ide = world.ide();
    ide.send(prefer(Some("old")));
    let thread = ide.new_thread("say One\nwrite a.txt 1");
    assert_eq!(model(&ide, thread), Some("old"));
    ide.finish(thread);
    assert_eq!(model(&ide, thread), Some("opus"));
    let told = |ide: &Ide| ide.shown(thread).iter().filter(|line| line.contains("default model old")).count();
    assert_eq!(told(&ide), 1);
    ide.run(thread, "say Two");
    assert!(ide.shows(thread, "agent: Two"));
    assert_eq!(told(&ide), 1);
    ide.open_thread(thread);
}

#[test]
fn the_default_model_waits_for_an_agent_that_cannot_start() {
    let world = World::new();
    world.agent.break_install(Some("No space left"));
    let mut ide = world.ide();
    ide.send(prefer(Some("old")));
    let thread = ide.new_thread("say One");
    ide.rest(thread);
    assert_eq!(model(&ide, thread), Some("old"));
    ide.quit();
    // Also when the first session opens only after a restart.
    world.agent.break_install(None);
    let mut ide = world.open();
    ide.retry(thread);
    ide.finish(thread);
    assert_eq!(model(&ide, thread), Some("opus"));
}

#[test]
fn a_model_picked_for_the_thread_is_never_exchanged() {
    let world = World::new();
    world.agent.break_install(Some("No space left"));
    let mut ide = world.ide();
    ide.send(prefer(Some("haiku")));
    let thread = ide.new_thread("say One");
    ide.rest(thread);
    ide.send(Command::SetModel { thread, model: "old".into() });
    ide.run_nothing();
    ide.quit();
    world.agent.break_install(None);
    let mut ide = world.open();
    ide.retry(thread);
    ide.rest(thread);
    assert_eq!(model(&ide, thread), Some("old"));
    assert!(!ide.shows(thread, "default model"));
}
