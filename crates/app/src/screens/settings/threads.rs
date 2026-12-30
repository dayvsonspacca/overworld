//! The model new threads start with.

use overworld_core::engine::Command;
use overworld_core::model::Settings;
use rune::{El, icon};
use rune_kit::{Button, ButtonVariant, Menu, MenuItem, Placement};

use super::section;
use crate::components::problem;
use crate::icons;
use crate::screens::connections::model_label;
use crate::state::State;
use crate::theme::Look;

const NO_CHOICE: &str = "Let the agent choose";

fn choose(s: &mut State, model: Option<String>) {
    s.settings.models_open = false;
    s.settings.unsaved = None;
    // Even when it is what is saved: another choice may be on its way.
    s.send(Command::ChangeSettings(Settings { default_model: model }));
}

/// The model saved, when it is not among those of the agent.
fn withdrawn(s: &State) -> Option<&String> {
    s.settings.saved.default_model.as_ref().filter(|saved| !s.settings.models.iter().any(|model| model.id == **saved))
}

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) -> El {
    let ui = &s.settings;
    let (about, control) = if ui.models.is_empty() && ui.saved.default_model.is_none() {
        ("The agent chooses the model. Its models appear here once a thread has started.", None)
    } else if !ui.models.is_empty() && withdrawn(s).is_some() {
        ("The agent no longer offers this model.", Some(models(s, t, layer)))
    } else {
        ("The model new threads start with.", Some(models(s, t, layer)))
    };
    section(t, "Threads", Some(about), control)
        .children(ui.unsaved.as_ref().map(|(_, error)| problem(t, error, |s| s.settings.unsaved = None)))
}

fn models(s: &State, t: Look, layer: &mut Vec<El>) -> El {
    let ui = &s.settings;
    let saved = ui.saved.default_model.as_ref();
    let name = saved.map_or(NO_CHOICE, |id| model_label(&ui.models, id)).to_owned();
    let trigger = Button::new(name.clone())
        .variant(ButtonVariant::Neutral)
        .trailing_with(|ink| icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .on_press(|s: &mut State| s.settings.models_open = !s.settings.models_open)
        .build(t)
        .key("default-model")
        .label(format!("Model of new threads: {name}"));
    let item = |label: &str, model: Option<String>| {
        MenuItem::new(label.to_owned())
            .key(model.clone().unwrap_or_default())
            .radio(saved == model.as_ref())
            .on_select(move |s: &mut State| choose(s, model.clone()))
    };
    let mut menu = Menu::new("default-models")
        .label("Model of new threads")
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .open(ui.models_open)
        .on_close(|s: &mut State| s.settings.models_open = false)
        .item(item(NO_CHOICE, None))
        .separator();
    for id in ui.models.iter().map(|model| &model.id).chain(withdrawn(s)) {
        menu = menu.item(item(model_label(&ui.models, id), Some(id.clone())));
    }
    menu.build(t, layer)
}

#[cfg(test)]
mod tests {
    use overworld_core::engine::Event;

    use super::*;
    use crate::demo;

    #[test]
    fn a_choice_reaches_the_threads_created_after_it() {
        let mut s = demo::state();
        for (model, expected) in [(Some("haiku"), "haiku"), (None, "opus")] {
            choose(&mut s, model.map(String::from));
            s.send(Command::NewThread { project: s.projects[3].id, prompt: expected.into() });
            s.pump();
            assert_eq!(s.settings.saved.default_model.as_deref(), model);
            let created = s.threads.iter().find(|x| x.title == expected).and_then(|x| x.model.as_deref());
            assert_eq!(created, Some(expected));
        }
    }

    #[test]
    fn a_model_the_agent_withdrew_is_still_shown() {
        let mut s = demo::state();
        assert_eq!(withdrawn(&s), None);
        let settings = Settings { default_model: Some("Opus 4.8".into()) };
        s.apply(Event::Settings { settings, models: s.settings.models.clone() });
        assert_eq!(withdrawn(&s).map(String::as_str), Some("Opus 4.8"));
    }
}
