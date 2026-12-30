//! The Overworld desktop app.

mod components;
mod demo;
mod desktop;
mod format;
mod icons;
mod scenes;
mod screens;
mod state;
mod theme;

use std::sync::Arc;
use std::time::Duration;

use overworld_core::engine::Command;
use rune::{App, AppHandle, AppSpec, Cx, El, Key, KeyEvent, Tx};

use screens::{new_thread, shell};
use state::{Appearance, Inbox, Route, State};

/// How often relative times such as "há 5 min" are refreshed.
const CLOCK: Duration = Duration::from_secs(30);

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = match s.appearance {
        Appearance::Dark => true,
        Appearance::Light => false,
        Appearance::System => cx.system_dark(),
    };
    let t = theme::theme(dark);
    cx.focus_ring(2.0, 1.0, t.c.border_focus);
    cx.press_on_return();
    let mut layer = Vec::new();
    let body = shell::view(s, t, cx, &mut layer);
    rune_kit::root(body, layer)
}

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut changed = s.pump();
    let now = demo::now();
    if now - s.now >= 15_000 {
        s.now = now;
        changed = true;
    }
    tx.wake_after(CLOCK);
    changed
}

fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    match key.key {
        Key::Command('b') => shell::toggle_sidebar(s),
        Key::Command('h') => shell::go(s, Route::Home),
        Key::Command('n') => new_thread::start(s, None),
        Key::Command('q') => desktop::request_quit(s, tx),
        _ => return false,
    }
    true
}

fn main() {
    let app = App::new(AppSpec {
        min_size: Some((760.0, 480.0)),
        scenes: scenes::ALL,
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Overworld", (1280.0, 800.0), demo::state, view)
    });
    if rune::is_headless() {
        return app.run();
    }
    let handle = app.handle();
    app.init(move || start(handle)).keep_running().run();
}

fn start(handle: AppHandle<State>) -> State {
    let engine = demo::start(move |event| handle.update(move |s: &mut State, _| s.apply(event)));
    let s = State::new(Arc::new(engine), Inbox::default(), demo::now());
    s.send(Command::Load);
    s
}
