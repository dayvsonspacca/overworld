//! Settings: the agents, the look, the model of new threads and the projects. Every choice
//! applies at once.

mod appearance;
mod projects;
mod remove;
pub mod samples;
#[cfg(test)]
mod tests;
mod threads;

use overworld_core::engine::{Command, Event};
use overworld_core::model::{Model, Settings, ThreadId};
use rune::{El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::{connections, first_use, library, new_thread, shell};
use crate::components::problem;
use crate::icons;
use crate::state::{Route, State};
use crate::theme::Look;

const WIDTH: f32 = 640.0;
const BACK: &str = "settings-back";

#[derive(Default)]
pub struct Ui {
    /// What the engine keeps.
    saved: Settings,
    /// Models the agent offered the last time.
    models: Vec<Model>,
    models_open: bool,
    /// The last choice, when it could not be saved, and why.
    unsaved: Option<(Settings, String)>,
    /// Where the user was before.
    back: Route,
    removal: remove::Ui,
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Settings { settings, models } => {
            s.settings.saved = settings.clone();
            s.settings.models.clone_from(models);
            // Comes also when only the models change.
            s.settings.unsaved.take_if(|(wanted, _)| wanted == settings);
        }
        Event::Projects(projects) => s.settings.removal.listed(projects),
        Event::Error { command: Some(Command::ChangeSettings(wanted)), message } => {
            s.settings.unsaved = Some((wanted.clone(), message.clone()));
        }
        Event::Error { command: Some(Command::RemoveProject { project }), message } => {
            s.settings.removal.refused(*project, message);
        }
        _ => {}
    }
}

/// Whether this screen says why `command` failed next to what the user pressed.
pub fn explains(s: &State, command: Option<&Command>) -> bool {
    s.route == Route::Settings
        && match command {
            Some(Command::ChangeSettings(_)) => true,
            Some(Command::RemoveProject { project }) => s.project(*project).is_some(),
            _ => false,
        }
}

pub fn open(s: &mut State, tx: &mut Tx) {
    // Behind the setup screen it would only appear after the first project.
    if s.route == Route::Settings || first_use::needed(s) {
        return;
    }
    let ui = &mut s.settings;
    ui.back = s.route;
    ui.models_open = false;
    ui.unsaved = None;
    ui.removal.reopened();
    shell::go(s, Route::Settings);
    tx.focus_when_shown(BACK, false);
}

/// Goes back to where the user was, or to Home when that is gone.
pub fn close(s: &mut State) {
    match s.settings.back {
        Route::Thread(id) if s.thread(id).is_some() => s.open_thread(id),
        back @ (Route::NewThread | Route::Library) => shell::go(s, back),
        Route::Home | Route::Thread(_) | Route::Settings => shell::go(s, Route::Home),
    }
}

/// The thread asked for before coming here was created: it is where the user goes back to.
pub fn thread_created(s: &mut State, thread: ThreadId) {
    if matches!(s.settings.back, Route::Home | Route::NewThread) {
        s.settings.back = Route::Thread(thread);
    } else if s.settings.back == Route::Library {
        library::thread_created(s, thread);
    }
}

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) -> El {
    let mut body = col().w_full().max_w(WIDTH).gap(32.0);
    // An error shown beside the control that caused it does not need a second place.
    if let Some(error) = s.error.as_ref().filter(|e| !new_thread::shows_add_problem(s, e)) {
        body = body.child(problem(t, error, |s| s.error = None));
    }
    let body = body
        .child(section(t, "Connections", None, None).child(connections::list(s, t)))
        .child(appearance::view(s, t))
        .child(threads::view(s, t, layer))
        .child(projects::view(s, t));
    remove::view(s, t, layer);
    col()
        .key("settings")
        .w_full()
        .h_full()
        .on_escape(|s: &mut State, _: &mut Tx| close(s))
        .child(header(t))
        .child(
            col()
                .key("settings-page")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_margin(24.0)
                .child(col().w_full().items_center().px(24.0).pt(24.0).pb(32.0).child(body)),
        )
}

fn header(t: Look) -> El {
    let back = Button::new("Back")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::ARROW_LEFT, 14.0).color(ink))
        .help("Back (Esc)")
        .on_press(close)
        .build(t)
        .key(BACK);
    row()
        .w_full()
        .h(shell::HEADER)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(back)
        .child(text("Settings").role("heading").font(t.ty.ui_medium).color(t.c.text_base))
}

/// A group of settings: its name, what the name does not say, and its control on the right.
fn section(t: Look, title: &'static str, about: Option<&str>, control: Option<El>) -> El {
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title).role("heading").font(t.ty.body_medium).color(t.c.text_base))
        .children(about.map(|about| {
            text(about.to_owned()).font(t.ty.ui).color(t.c.text_muted).w_full().wrap()
        }));
    col().key(title).w_full().gap(12.0).child(row().w_full().gap(16.0).center_y().child(words).children(control))
}
