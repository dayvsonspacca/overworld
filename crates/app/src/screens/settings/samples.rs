//! States of the settings for scenes.

use std::path::PathBuf;

use overworld_core::engine::Event;
use overworld_core::model::{Project, ProjectId, Settings};
use rune::Tx;

use super::remove;
use crate::state::State;

pub fn opened(s: &mut State) {
    super::open(s, &mut Tx::default());
}

pub fn no_models(s: &mut State) {
    opened(s);
    s.apply(Event::Settings { settings: Settings::default(), models: Vec::new() });
}

pub fn models(s: &mut State) {
    opened(s);
    s.settings.models_open = true;
}

/// The model saved is no longer among those of the agent.
pub fn withdrawn(s: &mut State) {
    opened(s);
    let models = s.settings.models.clone();
    s.apply(Event::Settings { settings: Settings { default_model: Some("Opus 4.8".into()) }, models });
    s.settings.models_open = true;
}

pub fn removing(s: &mut State) {
    opened(s);
    if let Some(id) = named(s, "dotfiles") {
        remove::ask(s, id);
    }
}

pub fn refused(s: &mut State) {
    opened(s);
    if let Some(id) = named(s, "web-shop") {
        remove::ask(s, id);
        remove::confirm(s);
        s.pump();
    }
}

pub fn many(s: &mut State) {
    opened(s);
    let more = (1..=16).map(|i| project(&format!("service-{i}"), "/home/ana/Projects"));
    s.projects.extend(more);
}

pub fn long(s: &mut State) {
    opened(s);
    let deep = "/home/ana/Documents/Clients/Northwind Traders International/2026/integrations/warehouse/backend";
    s.projects.insert(0, project("northwind-warehouse-integration-backend-with-a-name-that-does-not-fit-the-line", deep));
}

fn named(s: &State, name: &str) -> Option<ProjectId> {
    s.projects.iter().find(|p| p.name == name).map(|p| p.id)
}

fn project(name: &str, folder: &str) -> Project {
    Project { id: ProjectId::new(), name: name.into(), path: PathBuf::from(folder).join(name), remote: None }
}
