//! Explorer: the files of the thread's worktree, or of the project's main folder. Read-only.

mod code;
mod files;
mod menu;
pub mod samples;
mod tabs;
mod tree;

use std::collections::HashMap;
use std::path::PathBuf;

use overworld_core::engine::{Command, Event};
use overworld_core::model::{Thread, ThreadId, ThreadState, Tool};
use rune::{Align, Cx, El, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::shell::SplitPane;

use self::files::Files;
use super::shell;
use crate::components::icon_button;
use crate::icons;
use crate::state::{Route, State};
use crate::theme::Look;

/// Same as the header of the thread beside it, so the two lines meet.
const HEADER: f32 = 48.0;
/// The strip under the header: the filter on one side, the tabs on the other.
const STRIP: f32 = 40.0;
/// Under this width there is room for the tree or for a file, not for both.
const NARROW: f32 = 480.0;
const MIN_TREE: f32 = 160.0;
const MIN_CODE: f32 = 280.0;
const TREE_SHARE: f32 = 0.34;

pub struct Ui {
    threads: HashMap<ThreadId, Files>,
    /// What a thread that never opened the Explorer has.
    none: Files,
    tree_open: bool,
    tree_share: f32,
    menu: Option<menu::Menu>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            threads: HashMap::new(),
            none: Files::default(),
            tree_open: true,
            tree_share: TREE_SHARE,
            menu: None,
        }
    }
}

impl Ui {
    fn files(&self, thread: ThreadId) -> &Files {
        self.threads.get(&thread).unwrap_or(&self.none)
    }

    fn files_mut(&mut self, thread: ThreadId) -> &mut Files {
        self.threads.entry(thread).or_default()
    }
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Files { thread, entries } => {
            if let Some(files) = s.explorer.threads.get_mut(thread) {
                files.list(entries);
            }
        }
        Event::FileContent { thread, path, content } => {
            if let Some(files) = s.explorer.threads.get_mut(thread) {
                files.read(path, content);
            }
        }
        // Whoever asked for the diff, it says which files changed.
        Event::Diff { thread, result: Ok(files) } => {
            s.explorer.files_mut(*thread).changed = files.iter().map(|f| f.path.clone()).collect();
        }
        Event::OpenTool { thread, tool: Tool::Explorer, files } if !files.is_empty() => {
            let root = s.thread(*thread).and_then(|t| root(s, t));
            let paths = files.iter().map(|f| files::relative(f, root.as_deref()));
            let paths = paths.collect();
            // The agent may have just written what it wants to show.
            let open = s.explorer.files_mut(*thread);
            open.outdate();
            open.open_all(paths);
            load(s, *thread);
        }
        Event::ThreadChanged(now) => {
            let Some(before) = s.thread(now.id) else { return };
            let ended = before.state == ThreadState::Working && now.state != ThreadState::Working;
            let moved = before.worktree.as_ref().map(|w| &w.path) != now.worktree.as_ref().map(|w| &w.path);
            let showing = s.route == Route::Thread(now.id) && s.open_tool() == Some(Tool::Explorer);
            // Out of sight, `opened` does it later.
            if (ended || moved) && showing {
                opened(s, now.id);
            }
        }
        Event::Error { command: Some(Command::ListFiles { thread }), message } => {
            if let Some(files) = s.explorer.threads.get_mut(thread) {
                files.list_failed(message);
            }
        }
        _ => {}
    }
}

/// The tool was just shown for `thread`, or its files may have changed. What is on screen stays
/// until the answers arrive.
pub fn opened(s: &mut State, thread: ThreadId) {
    s.explorer.files_mut(thread).outdate();
    s.send(Command::ListFiles { thread });
    load(s, thread);
}

/// Asks for the file on screen, unless it is already up to date.
fn load(s: &mut State, thread: ThreadId) {
    if let Some(path) = s.explorer.files_mut(thread).wanted() {
        s.send(Command::ReadFile { thread, path });
    }
}

fn open(s: &mut State, thread: ThreadId, path: &str) {
    s.explorer.files_mut(thread).open(path);
    load(s, thread);
}

fn close(s: &mut State, thread: ThreadId, path: &str) {
    s.explorer.files_mut(thread).close(path);
    load(s, thread);
}

fn root(s: &State, thread: &Thread) -> Option<PathBuf> {
    match &thread.worktree {
        Some(w) => Some(w.path.clone()),
        None => s.project(thread.project).map(|p| p.path.clone()),
    }
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let Some(thread) = s.current() else { return col() };
    let id = thread.id;
    let files = s.explorer.files(id);
    let narrow = cx.layout_with("explorer", |r| r[2] < NARROW).unwrap_or(false);
    let tree_shown = if narrow { files.browsing || files.tabs.is_empty() } else { s.explorer.tree_open };

    let content = |cx: &mut Cx<State>| {
        col().key("file").w_full().h_full().child(tabs::view(s, t, cx, id)).child(code::view(s, t, cx, id))
    };
    let body = match (tree_shown, narrow) {
        (true, true) => tree::view(s, t, id),
        (true, false) => SplitPane::horizontal(s.explorer.tree_share, tree::view(s, t, id), content(cx))
            .key("explorer-split")
            .label("File tree width")
            .min_sizes(MIN_TREE, MIN_CODE)
            .divider_color(t.c.border_muted)
            .on_change(|s: &mut State, share| s.explorer.tree_share = share)
            .on_double_press(|s: &mut State| s.explorer.tree_share = TREE_SHARE)
            .build(t),
        (false, _) => content(cx),
    };
    let body = col().w_full().grow(1.0).min_h(0.0).child(body);
    col()
        .key("explorer")
        .w_full()
        .h_full()
        .on_key(move |s: &mut State, event: &KeyEvent, _: &mut Tx| {
            let active = s.explorer.files(id).active.clone();
            match (&event.key, active) {
                (Key::Command('w'), Some(path)) => close(s, id, &path),
                _ => return false,
            }
            true
        })
        .child(header(s, t, thread, tree_shown, narrow))
        .child(menu::around(s, t, body, layer))
}

fn header(s: &State, t: Look, thread: &Thread, tree_shown: bool, narrow: bool) -> El {
    let id = thread.id;
    let path = root(s, thread).unwrap_or_default().display().to_string();
    let (glyph, kind, name) = match &thread.worktree {
        Some(w) => (&icons::BRANCH, "Worktree", w.branch.clone()),
        None => (&icons::HOME, "Main folder", s.project(thread.project).map(|p| p.name.clone()).unwrap_or_default()),
    };
    let place = row()
        .key("place")
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .help(path)
        .child(icon(glyph, 14.0).color(t.c.icon_muted))
        .child(text(kind).font(t.ty.text_small).color(t.c.text_muted))
        .child(text(name).font(t.ty.small.mono()).color(t.c.text_faint).truncate_middle());
    let hint = if tree_shown { "Hide the tree" } else { "Show the tree" };
    let mut bar = row()
        .w_full()
        .h(HEADER)
        .pl(16.0)
        .pr(10.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(text("Explorer").font(t.ty.ui_medium).color(t.c.text_base))
        .child(place);
    // Alone on a narrow panel, the tree has nothing to make room for.
    if !narrow || !s.explorer.files(id).tabs.is_empty() {
        bar = bar.child(icon_button(t, &icons::SIDEBAR, hint, move |s, _| {
            if narrow {
                s.explorer.files_mut(id).browsing = !tree_shown;
            } else {
                s.explorer.tree_open = !tree_shown;
            }
        }));
    }
    bar.child(icon_button(t, &icons::CLOSE, "Close Explorer", |s, _| shell::hide_tool(s)))
}

/// A short message in the middle of a pane, with what to do about it.
fn message(t: Look, title: &str, detail: &str) -> El {
    col()
        .max_w(300.0)
        .px(16.0)
        .gap(4.0)
        .items_center()
        .child(text(title.to_owned()).font(t.ty.ui_medium).color(t.c.text_base).wrap().align(Align::Center))
        .child(text(detail.to_owned()).font(t.ty.text_small).color(t.c.text_muted).wrap_anywhere().align(Align::Center))
}
