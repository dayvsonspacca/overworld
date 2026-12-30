use overworld_core::engine::{AgentStatus, Command, Event};
use overworld_core::model::Provider;

use super::world::{World, commit};

#[test]
fn a_project_is_added_once() {
    let world = World::new();
    let mut ide = world.open();
    assert!(ide.projects.is_empty());
    let id = ide.add_project(&world.main());
    commit(&world.main(), "src/lib.rs", "");
    ide.send(Command::AddProject { path: world.main().join("src") });
    ide.expect("the projects again", |event| {
        matches!(event, Event::Projects(_)).then_some(())
    });
    assert_eq!(ide.projects.len(), 1);
    assert_eq!((ide.projects[0].id, ide.projects[0].name.as_str()), (id, "shop"));
}

#[test]
fn two_requests_at_once_add_one_project() {
    let world = World::new();
    let path = world.repository("local");
    let mut ide = world.open();
    for _ in 0..6 {
        ide.send(Command::AddProject { path: path.clone() });
    }
    for _ in 0..6 {
        ide.expect("the projects", |event| matches!(event, Event::Projects(_)).then_some(()));
    }
    assert_eq!(ide.projects.len(), 1);
}

#[test]
fn a_folder_without_a_repository_is_refused() {
    let world = World::new();
    let mut ide = world.open();
    let path = world.path("");
    let error = ide.refused(Command::AddProject { path });
    assert!(error.contains("not a Git repository"), "{error}");
    assert!(ide.projects.is_empty());
}

#[test]
fn a_second_clone_is_refused_unless_the_first_is_gone() {
    let world = World::new();
    let clone = world.clone("shop-again");
    let mut ide = world.ide();
    let id = ide.project();
    let error = ide.refused(Command::AddProject { path: clone.clone() });
    assert!(error.contains("already here"), "{error}");

    std::fs::remove_dir_all(world.main()).unwrap();
    assert_eq!(ide.add_project(&clone), id);
    assert_eq!(ide.projects.len(), 1);
}

#[test]
fn a_thread_needs_a_project() {
    let world = World::new();
    let mut ide = world.open();
    let project = overworld_core::model::ProjectId::new();
    ide.refused(Command::NewThread { project, prompt: "say Hi".into() });
    assert!(ide.threads.is_empty());
}

#[test]
fn the_agent_is_checked_again_when_asked() {
    let world = World::new();
    world.agent.break_install(Some("No space left"));
    let mut ide = world.open();
    let status = |ide: &mut super::ide::Ide, command, wanted: AgentStatus| {
        ide.send(command);
        ide.expect("the status", |event| (*event == Event::Agent { provider: Provider::default(), status: wanted.clone() }).then_some(()));
    };
    status(&mut ide, Command::CheckAgent(Provider::default()), AgentStatus::Unavailable("No space left".into()));
    world.agent.break_install(None);
    world.agent.sign(false);
    status(&mut ide, Command::CheckAgent(Provider::default()), AgentStatus::SignedOut);
    status(&mut ide, Command::CheckAgent(Provider::default()), AgentStatus::SignedOut);
    status(&mut ide, Command::SignIn(Provider::default()), AgentStatus::Ready);
    status(&mut ide, Command::SignIn(Provider::default()), AgentStatus::Ready);
}
