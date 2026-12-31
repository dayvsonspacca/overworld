//! The frame around every screen: sidebar, the thread's header, and the tool on the right.

mod header;
mod sidebar;
mod update;

use std::collections::{HashMap, HashSet};

use overworld_core::engine::Event;
use overworld_core::model::{ProjectId, ThreadId, Tool};
use rune::{Cx, El, Spring, col, icon, row, text};
use rune_kit::shell::SplitPane;
use rune_kit::{Button, ButtonVariant};

use super::{chat, ending, explorer, first_use, home, new_thread, review, settings, worktree};
use crate::components::problem;
use crate::state::{Route, State};
use crate::theme::Look;
use crate::{desktop, icons};

pub use header::HEIGHT as HEADER;

const RAIL: f32 = 52.0;
const SIDEBAR: f32 = 264.0;
/// Under this width the open sidebar would leave the chat too narrow.
const MIN_CHAT: f32 = 400.0;
const MIN_TOOL: f32 = 380.0;

pub struct Ui {
    pub sidebar_open: bool,
    /// The sidebar closed because a tool opened, so it comes back when the tool goes.
    minimized_by_tool: bool,
    /// Share of the space the chat takes when a tool is open.
    pub split: f32,
    /// The tool each thread had open.
    pub tools: HashMap<ThreadId, Tool>,
    /// A tool the agent wanted to open while the user was in another one.
    pub offered: HashMap<ThreadId, Tool>,
    pub folded_projects: HashSet<ProjectId>,
    /// Projects showing every thread in the sidebar.
    pub full_projects: HashSet<ProjectId>,
    /// Projects showing their closed threads in the sidebar.
    pub closed_projects: HashSet<ProjectId>,
    pub menu_open: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            minimized_by_tool: false,
            split: 0.48,
            tools: HashMap::new(),
            offered: HashMap::new(),
            folded_projects: HashSet::new(),
            full_projects: HashSet::new(),
            closed_projects: HashSet::new(),
            menu_open: false,
        }
    }
}

pub fn on_event(s: &mut State, event: &Event) {
    if let Event::OpenTool { thread, tool, .. } = event {
        let on_screen = s.route == Route::Thread(*thread);
        match s.shell.tools.get(thread) {
            Some(open) if open != tool && on_screen => {
                s.shell.offered.insert(*thread, *tool);
            }
            _ if on_screen => show_tool(s, *tool),
            _ => {
                s.shell.tools.insert(*thread, *tool);
            }
        }
    }
}

/// Opens `tool` beside the current thread and makes room for it.
pub fn show_tool(s: &mut State, tool: Tool) {
    let Route::Thread(id) = s.route else { return };
    s.shell.tools.insert(id, tool);
    s.shell.offered.remove(&id);
    if s.shell.sidebar_open {
        s.shell.sidebar_open = false;
        s.shell.minimized_by_tool = true;
    }
    match tool {
        Tool::Explorer => explorer::opened(s, id),
        Tool::Worktree => worktree::opened(s, id),
        Tool::Review => review::opened(s, id),
    }
}

pub fn hide_tool(s: &mut State) {
    let Route::Thread(id) = s.route else { return };
    s.shell.tools.remove(&id);
    restore_sidebar(s);
}

pub fn toggle_tool(s: &mut State, tool: Tool) {
    if s.open_tool() == Some(tool) { hide_tool(s) } else { show_tool(s, tool) }
}

pub fn toggle_sidebar(s: &mut State) {
    s.shell.sidebar_open = !s.shell.sidebar_open;
    s.shell.minimized_by_tool = false;
}

/// Leaves the thread for a screen without tools.
pub fn go(s: &mut State, route: Route) {
    s.route = route;
    restore_sidebar(s);
}

fn restore_sidebar(s: &mut State) {
    if std::mem::take(&mut s.shell.minimized_by_tool) {
        s.shell.sidebar_open = true;
    }
}

/// Goes Home when what was on screen is no longer on the lists.
pub fn leave_what_is_gone(s: &mut State) {
    let gone = match s.route {
        Route::Thread(id) => s.thread(id).is_none(),
        // The setup screen takes over, and what follows it is not the settings.
        Route::Settings => first_use::needed(s),
        Route::Home | Route::NewThread => false,
    };
    if gone {
        go(s, Route::Home);
    }
}

/// Called by `State::open_thread`: brings back the tool the thread had open.
pub fn thread_opened(s: &mut State, id: ThreadId) {
    match s.shell.tools.get(&id).copied() {
        Some(tool) => show_tool(s, tool),
        None => restore_sidebar(s),
    }
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    if let Some(reason) = &s.fatal {
        return stopped(t, reason);
    }
    if first_use::needed(s) {
        return first_use::view(s, t, cx, layer);
    }
    let width = if s.shell.sidebar_open { SIDEBAR } else { RAIL };
    let side = col()
        .key("sidebar")
        .w(width)
        .h_full()
        .fill(t.c.bg_deep)
        .clip_soft(0.0)
        .motion(Spring::new(0.22, 0.0))
        .child(if s.shell.sidebar_open { sidebar::full(s, t, cx, layer) } else { sidebar::rail(s, t) });
    row()
        .w_full()
        .h_full()
        .fill(t.c.bg_base)
        .child(side)
        .child(col().key("main").grow(1.0).min_w(0.0).h_full().child(main_area(s, t, cx, layer)))
}

/// Close to what the layout will give the chat, for deciding what fits in its header.
fn chat_width(s: &State, window: f32) -> f32 {
    let main = window - if s.shell.sidebar_open { SIDEBAR } else { RAIL };
    if s.open_tool().is_some() { (main * s.shell.split).max(MIN_CHAT) } else { main }
}

fn main_area(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let Some(thread) = s.current() else {
        return match s.route {
            Route::NewThread => new_thread::view(s, t, cx, layer),
            Route::Settings => settings::view(s, t, layer),
            Route::Home | Route::Thread(_) => home::view(s, t, cx, layer),
        };
    };
    let chat = col()
        .key("chat-pane")
        .w_full()
        .h_full()
        .child(header::view(s, t, thread, chat_width(s, cx.window_width()), layer))
        .children(s.error.as_deref().map(|error| {
            row().key("error").w_full().px(16.0).pt(8.0).child(problem(t, error, |s| s.error = None))
        }))
        .child(col().grow(1.0).min_h(0.0).w_full().child(chat::view(s, t, cx, layer)));
    ending::confirm(s, t, layer);
    let Some(tool) = s.open_tool() else { return chat };
    let tool = match tool {
        Tool::Explorer => explorer::view(s, t, cx, layer),
        Tool::Worktree => worktree::view(s, t, cx, layer),
        Tool::Review => review::view(s, t, cx, layer),
    };
    SplitPane::horizontal(s.shell.split, chat, tool)
        .key("split")
        .label("Chat width")
        .min_sizes(MIN_CHAT, MIN_TOOL)
        .divider_color(t.c.border_muted)
        .on_change(|s: &mut State, ratio| s.shell.split = ratio)
        .on_double_press(|s: &mut State| s.shell.split = Ui::default().split)
        .build(t)
}

/// The engine did not start: what happened, and the only thing left to do.
fn stopped(t: Look, reason: &str) -> El {
    let words = col()
        .w_full()
        .max_w(460.0)
        .gap(12.0)
        .child(icon(&icons::ALERT, 20.0).color(t.failed))
        .child(text("Overworld could not start").role("heading").font(t.title).color(t.c.text_base))
        .child(text(reason.to_owned()).font(t.ty.body).color(t.c.text_muted).wrap_anywhere().selectable(true))
        .child(
            row().mt(8.0).child(
                Button::new("Quit").variant(ButtonVariant::Contrast).on_press(desktop::request_quit).build(t).key("quit"),
            ),
        );
    col().key("stopped").w_full().h_full().fill(t.c.bg_base).px(32.0).center().child(words)
}
