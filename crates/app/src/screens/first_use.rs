//! First use: Claude's download and sign-in, and the first project.

use overworld_core::engine::Event;
use rune::{Cx, El, col, text};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui;

pub fn on_event(_: &mut State, _: &Event) {}

pub fn view(_: &State, t: Look, _: &mut Cx<State>, _: &mut Vec<El>) -> El {
    col().w_full().h_full().center().child(text("first_use").font(t.ty.ui).color(t.c.text_faint))
}

/// Whether the app still lacks something it cannot work without.
pub fn needed(s: &State) -> bool {
    s.loaded && s.projects.is_empty()
}

/// Claude's status in one line, for the sidebar's footer.
pub fn agent_line(_: &State, t: Look) -> El {
    text("Claude conectado").font(t.ty.small).color(t.c.text_faint)
}
