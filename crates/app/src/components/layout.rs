//! The page shared by the screens that hold one column of content.

use rune::{Cx, El, ScrollSpec, col, el, icon, row, text};

use super::icon_button;
use crate::icons;
use crate::state::State;
use crate::theme::{PROSE, Theme};

/// One column in the middle of the screen. It starts at a share of the height, so a short page
/// sits in the upper third of a tall window, and what grows only pushes what is below it.
pub fn page(cx: &Cx<State>, key: &'static str, content: El) -> El {
    let top = (cx.window_height() * 0.14).clamp(24.0, 200.0);
    col().key(key).w_full().h_full().scroll(ScrollSpec::default()).child(
        col()
            .w_full()
            .items_center()
            .px(24.0)
            .pt(top)
            .pb(32.0)
            .child(content.w_full().max_w(PROSE)),
    )
}

/// Lines of one kind in a frame, with a rule between them.
pub fn ruled(t: &Theme, lines: impl Iterator<Item = El>) -> El {
    let mut list = col().w_full().radius(t.radius.lg).border(1.0, t.c.border_muted);
    for (i, line) in lines.enumerate() {
        if i > 0 {
            list = list.child(el().w_full().h(1.0).fill(t.c.border_muted));
        }
        list = list.child(line);
    }
    list
}

/// Something that went wrong, next to where it happened, and how to dismiss it.
pub fn problem(t: &Theme, message: &str, dismiss: impl Fn(&mut State) + 'static) -> El {
    row()
        .key("problem")
        .role("alert")
        .w_full()
        .pl(12.0)
        .pr(6.0)
        .py(6.0)
        .gap(12.0)
        .radius(t.radius.md)
        .fill(t.c.layer_01)
        .child(row().h(28.0).center_y().child(icon(&icons::ALERT, 16.0).color(t.failed)))
        .child(
            text(message.to_owned())
                .font(t.ty.ui)
                .color(t.c.text_base)
                .grow(1.0)
                .min_w(0.0)
                .my(4.0)
                .wrap_anywhere()
                .selectable(true),
        )
        .child(icon_button(t, &icons::CLOSE, "Dismiss", move |s, _| dismiss(s)))
}
