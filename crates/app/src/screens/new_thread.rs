//! Nova thread: project, first message, or a remote branch to continue.

use overworld_core::engine::Event;
use rune::{Cx, El, col, text};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui;

pub fn on_event(_: &mut State, _: &Event) {}

pub fn view(_: &State, t: Look, _: &mut Cx<State>, _: &mut Vec<El>) -> El {
    col().w_full().h_full().center().child(text("new_thread").font(t.ty.ui).color(t.c.text_faint))
}

/// Opens the screen, with `project` already chosen when it came from one.
pub fn start(s: &mut State, _project: Option<overworld_core::model::ProjectId>) {
    super::shell::go(s, crate::state::Route::NewThread);
}
