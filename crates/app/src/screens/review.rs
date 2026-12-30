//! Review: the thread's diff, line comments and delivery.

use overworld_core::engine::Event;
use rune::{Cx, El, col, text};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui;

pub fn on_event(_: &mut State, _: &Event) {}

pub fn view(_: &State, t: Look, _: &mut Cx<State>, _: &mut Vec<El>) -> El {
    col().w_full().h_full().center().child(text("review").font(t.ty.ui).color(t.c.text_faint))
}

/// The tool was just shown for `thread`.
pub fn opened(_: &mut State, _: overworld_core::model::ThreadId) {}

impl Ui {
    /// Lines added and removed in `thread`, once its diff is known.
    pub fn totals(&self, _thread: overworld_core::model::ThreadId) -> Option<(usize, usize)> {
        None
    }
}
