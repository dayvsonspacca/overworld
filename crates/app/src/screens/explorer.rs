//! Explorer: the files of the thread's worktree, read-only.

use overworld_core::engine::Event;
use rune::{Cx, El, col, text};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui;

pub fn on_event(_: &mut State, _: &Event) {}

pub fn view(_: &State, t: Look, _: &mut Cx<State>, _: &mut Vec<El>) -> El {
    col().w_full().h_full().center().child(text("explorer").font(t.ty.ui).color(t.c.text_faint))
}

/// The tool was just shown for `thread`.
pub fn opened(_: &mut State, _: overworld_core::model::ThreadId) {}
