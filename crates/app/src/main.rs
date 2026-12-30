//! The Overworld desktop app.

use rune::tok::{self, type_};
use rune::{AppSpec, Cx, El, col, text};

#[derive(Default)]
struct State;

fn view(_: &State, cx: &mut Cx<State>) -> El {
    let t = tok::theme(cx.system_dark());
    col().w_full().h_full().center().fill(t.bg)
        .child(text("Overworld").font(type_::TITLE).color(t.text))
}

fn main() {
    rune::run(AppSpec::<State> {
        ..AppSpec::new("Overworld", (1280.0, 800.0), State::default, view)
    });
}
