//! The Overworld desktop app.

mod components;
mod demo;
mod desktop;
mod format;
mod icons;
mod scenes;
mod screens;
mod start;
mod state;
mod theme;

use std::process::ExitCode;
use std::time::Duration;

use rune::{App, AppSpec, Cursor, Cx, El, Key, KeyEvent, Tx};

use screens::{new_thread, settings, shell};
use state::{Appearance, Route, State};

/// How often relative times such as "5 min ago" are refreshed.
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
    cx.press_cursor(Cursor::Pointer);
    let mut layer = Vec::new();
    let body = shell::view(s, t, cx, &mut layer);
    desktop::view(s, t, &mut layer);
    rune_kit::root(body, layer)
}

fn poll(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = s.pump();
    changed |= desktop::tick(s, clock);
    let now = demo::now();
    if now - s.now >= 15_000 {
        s.now = now;
        changed = true;
    }
    desktop::run(s, tx);
    tx.wake_after(CLOCK);
    changed
}

fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    match key.key {
        Key::Command('b') => shell::toggle_sidebar(s),
        Key::Command('h') => shell::go(s, Route::Home),
        Key::Command('n') => new_thread::start(s, None),
        Key::Command(',') => settings::open(s, tx),
        Key::Command('q') => desktop::request_quit(s, tx),
        _ => return false,
    }
    true
}

fn main() -> ExitCode {
    // The agent runs this same executable as its hook: nothing may come before.
    if let Some(code) = overworld_engine::run_hook_if_requested() {
        return code;
    }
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
        app.run();
    } else {
        start::run(app);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;

    #[test]
    fn the_settings_open_by_their_key_and_not_over_the_setup() {
        let key = KeyEvent { key: Key::Command(','), mods: rune::Mods::default() };
        let mut s = demo::state();
        assert!(on_key(&mut s, &key, &mut Tx::default()));
        assert_eq!(s.route, Route::Settings);
        let mut s = demo::first_use_state();
        on_key(&mut s, &key, &mut Tx::default());
        assert_eq!(s.route, Route::Home);
    }

    const CONTROLS: [&str; 10] =
        ["button", "checkbox", "link", "menuitem", "menuitemradio", "option", "radio", "switch", "tab", "treeitem"];

    /// Goes over every control of every scene, as the mouse would.
    #[test]
    fn whatever_can_be_pressed_shows_the_pointer() {
        let (mut seen, mut wrong) = (0, std::collections::BTreeSet::new());
        for (scene, set) in scenes::ALL {
            let mut s = demo::state();
            set(&mut s);
            let mut rt = Runtime::new(s, view, (1280.0, 800.0), Env::new(true, 1.0));
            for _ in 0..3 {
                rt.frame(0.5);
            }
            for e in rt.elements() {
                if e.disabled || !CONTROLS.contains(&e.role) {
                    continue;
                }
                let [left, top, width, height] = e.rect;
                let (x, y) = (left + width / 2.0, top + height / 2.0);
                // Covered by a dialog or scrolled out of sight: the mouse does not reach it.
                if !rt.elements_at(x, y).first().is_some_and(|top| top.path.to_string().starts_with(&e.path)) {
                    continue;
                }
                rt.pointer_move(x, y);
                seen += 1;
                // `Text` is a field inside a choice, such as an answer in the user's own words.
                if !matches!(rt.cursor(), Cursor::Pointer | Cursor::Text) {
                    wrong.insert(format!("{scene}: {} is {:?}", e.path, rt.cursor()));
                }
            }
        }
        assert!(seen > 500, "only {seen} controls found");
        assert!(wrong.is_empty(), "{} of {seen}:\n{}", wrong.len(), wrong.into_iter().collect::<Vec<_>>().join("\n"));
    }
}
