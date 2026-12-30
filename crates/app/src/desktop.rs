//! What the app does outside its window: tray, notifications, single instance and quitting.

mod notify;
mod prefs;
mod quit;
mod tray;

use std::collections::HashSet;
use std::time::Duration;

use overworld_core::engine::{Command, Event};
use overworld_core::model::{ThreadId, ThreadState};
use rune::{App, AppHandle, CloseResponse, QuitCleanup, QuitReason, QuitResponse, Tray, Tx};

use crate::state::{Effect, Route, State};

pub use prefs::Prefs;
pub use quit::{request as request_quit, tick, view};

/// How long the engine may take to stop its processes before the app exits anyway.
const STOP: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Ui {
    /// `None` in snapshots and tests: there is no desktop to talk to.
    pub handle: Option<AppHandle<State>>,
    pub prefs: Option<Prefs>,
    tray: Option<Tray>,
    waiting_shown: usize,
    /// Threads with a notification that may still be on screen.
    notified: HashSet<ThreadId>,
    quit: Option<quit::Ask>,
}

/// Gives the process its identity. False when Overworld already runs: its window was brought
/// forward and this process has nothing to do.
#[must_use]
pub fn claim(app_id: &str) -> bool {
    rune::set_app_id(app_id);
    rune::url_schemes([notify::SCHEME]);
    if !rune::single_instance(app_id) {
        return false;
    }
    notify::register(app_id);
    true
}

/// Everything the window needs to live beyond itself.
pub fn attach(app: App<State>, app_id: &'static str, prefs: &Prefs) -> App<State> {
    let handle = app.handle();
    notify::on_click(handle.clone());
    let mut app = app
        .keep_running()
        .on_focus(focus)
        .on_placement(|s, placement, _| {
            if let Some(prefs) = &mut s.desktop.prefs {
                prefs.placement = Some(placement);
            }
            false
        })
        .on_close_request(closing)
        .on_close(|s, _| s.focused = false)
        .on_quit_request_with_reason(|s, reason, tx| {
            if reason == QuitReason::SessionEnd {
                return QuitResponse::Quit;
            }
            request_quit(s, tx);
            QuitResponse::Defer
        })
        .on_quit(|s, _| {
            save_placement(s);
            // The system will not wait for the cleanup below.
            if rune::session_ending() {
                s.engine().send(Command::Quit);
            }
        })
        .on_quit_cleanup(STOP, stop_engine)
        .on_open_url(notify::opened_by_link)
        .on_ready(move |_| handle.update(move |s: &mut State, _| tray::install(s, app_id)));
    if let Some(placement) = prefs.placement {
        app = app.window_placement(placement);
    }
    app
}

fn stop_engine(s: &mut State, cleanup: QuitCleanup, _: &mut Tx) {
    let engine = s.engine();
    std::thread::spawn(move || {
        engine.send(Command::Quit);
        cleanup.finish();
    });
}

fn focus(s: &mut State, focused: bool, tx: &mut Tx) {
    s.focused = focused;
    if focused {
        // What ended while the user was away is seen now.
        if let Some(thread) = s.current().filter(|t| t.state == ThreadState::Finished).map(|t| t.id) {
            s.send(Command::OpenThread { thread });
        }
    }
    run(s, tx);
}

/// Closing keeps the agents working, so the user must know how to come back.
fn closing(s: &mut State, _: &mut Tx) -> CloseResponse {
    save_placement(s);
    let in_tray = s.desktop.tray.as_ref().and_then(Tray::host_shown) == Some(true);
    let known = s.desktop.prefs.as_mut().is_none_or(Prefs::learn_that_closing_hides);
    if !(in_tray && known) {
        notify::still_running(in_tray);
    }
    CloseResponse::Close
}

fn save_placement(s: &mut State) {
    if let Some(prefs) = &mut s.desktop.prefs {
        prefs.save_placement();
    }
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Worktrees { worktrees, unreadable } => quit::checked(s, worktrees, unreadable),
        Event::Error { command: Some(Command::ListWorktrees), message } => quit::unchecked(s, message),
        _ => {}
    }
}

/// Carries out what the last change asked of the system.
pub fn run(s: &mut State, tx: &mut Tx) {
    for effect in std::mem::take(&mut s.effects) {
        match effect {
            Effect::Notify { thread, title, body } => {
                if s.desktop.handle.is_some() {
                    notify::thread(thread, &title, &body);
                    s.desktop.notified.insert(thread);
                }
            }
            Effect::ShowWindow => {
                if let Some(handle) = &s.desktop.handle {
                    handle.open();
                }
            }
            Effect::Quit => tx.quit(),
        }
    }
    if let Route::Thread(id) = s.route
        && s.focused
        && s.desktop.notified.remove(&id)
    {
        notify::withdraw(id);
    }
    tray::refresh(s);
}
