//! Opening the real window, with the real engine or with `--demo`.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use overworld_core::engine::{Command, Engine, Event};
use rune::dirs::AppDirs;
use rune::{App, AppHandle, Tx};

use crate::desktop::{self, Pastes, Prefs};
use crate::state::{Inbox, State};
use crate::demo;

const APP_ID: &str = "dev.dayvsonspacca.overworld";
/// Another id, so the demo runs beside the real app and never touches its settings.
const DEMO_ID: &str = "dev.dayvsonspacca.overworld.demo";

pub fn run(app: App<State>) {
    let demo = std::env::args().skip(1).any(|arg| arg == "--demo");
    // Before an update replaces the file, which then no longer has this name.
    let exe = std::env::current_exe().ok();
    let id = if demo { DEMO_ID } else { APP_ID };
    if !desktop::claim(id) {
        return;
    }
    let handle = app.handle();
    let prefs = Prefs::open(id);
    let pastes = Pastes::open(id);
    desktop::attach(app, id, &prefs).init(move || state(handle, prefs, pastes, demo)).run();
    desktop::relaunch_if_asked(exe.as_deref());
}

fn state(handle: AppHandle<State>, prefs: Prefs, pastes: Option<Pastes>, demo: bool) -> State {
    let window = handle.clone();
    let on_event = move |event: Event| {
        window.update(move |s: &mut State, tx: &mut Tx| {
            s.apply(event);
            desktop::run(s, tx);
        });
    };
    let engine: anyhow::Result<Arc<dyn Engine>> = if demo {
        Ok(Arc::new(demo::start(on_event)))
    } else {
        data_dir().and_then(|dir| overworld_engine::start(dir, on_event))
    };
    let (engine, fatal) = match engine {
        Ok(engine) => (engine, None),
        Err(error) => (Arc::new(Absent) as Arc<dyn Engine>, Some(format!("{error:#}"))),
    };
    let mut s = State::new(engine, Inbox::default(), demo::now());
    s.fatal = fatal;
    s.appearance = prefs.appearance();
    s.desktop.handle = Some(handle);
    s.desktop.prefs = Some(prefs);
    s.desktop.pastes = pastes;
    s.send(Command::Load);
    s
}

/// Stays on this machine: on Windows, outside the roaming profile. Not just `overworld`, a folder
/// that another project of the same name already uses.
fn data_dir() -> anyhow::Result<PathBuf> {
    let dirs = AppDirs::new("overworld-ide").context("Could not find the home folder")?;
    Ok(if cfg!(windows) { dirs.state() } else { dirs.data() }.to_owned())
}

/// Stands in when the engine did not start, so the window can say why.
struct Absent;

impl Engine for Absent {
    fn send(&self, _: Command) {}
}
