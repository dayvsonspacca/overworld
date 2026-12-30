//! States of the Explorer that take a few steps to reach, for snapshots. Each expects its tool
//! open.

use std::fmt::Write as _;

use overworld_core::engine::Event;
use overworld_core::model::{ThreadId, Tool};
use rune::TextEdit;

use super::files::{Files, Listing};
use crate::state::{Route, State};

fn here(s: &State) -> Option<ThreadId> {
    match s.route {
        Route::Thread(id) => Some(id),
        Route::Home | Route::NewThread | Route::Settings | Route::Library => None,
    }
}

/// The agent opens files.
pub fn opened(s: &mut State, files: &[&str]) {
    let Some(thread) = here(s) else { return };
    let files = files.iter().map(|f| (*f).to_owned()).collect();
    s.apply(Event::OpenTool { thread, tool: Tool::Explorer, files });
    s.pump();
}

pub fn filtered(s: &mut State, words: &str) {
    let Some(id) = here(s) else { return };
    let files = s.explorer.files_mut(id);
    files.filter = TextEdit::new(words);
    files.refilter();
}

/// Before any answer arrives.
pub fn loading(s: &mut State) {
    let Some(id) = here(s) else { return };
    let files = s.explorer.files_mut(id);
    *files = Files::default();
    files.open("src/session.rs");
}

pub fn unlisted(s: &mut State) {
    let Some(id) = here(s) else { return };
    let files = s.explorer.files_mut(id);
    *files = Files::default();
    files.listing = Listing::Failed("the folder no longer exists.".into());
}

/// A file of 10 thousand lines.
pub fn long(s: &mut State) {
    let Some(thread) = here(s) else { return };
    opened(s, &["src/orders.rs"]);
    let mut text = String::new();
    for i in 0..2_000 {
        writeln!(text, "/// Adds up order {i}.\npub fn total_{i}(items: &[Item]) -> Cents {{\n    items.iter().map(|item| item.price * item.quantity).fold(Cents::ZERO, |total, price| total + price) // and a very long line\n}}\n").ok();
    }
    s.apply(Event::FileContent { thread, path: "src/orders.rs".into(), content: Ok(text) });
}
