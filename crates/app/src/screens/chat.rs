//! The conversation of a thread and its composer.

use overworld_core::engine::Event;
use rune::{Cx, El, col, text};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui;

pub fn on_event(_: &mut State, _: &Event) {}

pub fn view(_: &State, t: Look, _: &mut Cx<State>, _: &mut Vec<El>) -> El {
    col().w_full().h_full().center().child(text("chat").font(t.ty.ui).color(t.c.text_faint))
}
