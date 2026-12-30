//! Buttons with the app's own meaning. Everything else uses rune-kit's `Button` directly.

use rune::{Cursor, El, Icon, Tx, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant};

use crate::state::State;
use crate::theme::Theme;

/// The action that ends the user's turn: answer, approve, deliver.
pub fn turn_button(
    t: &Theme,
    label: &str,
    enabled: bool,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let button = row()
        .key(label.to_owned())
        .role("button")
        .h(32.0)
        .px(14.0)
        .center()
        .radius(t.radius.md)
        .fill(if enabled { t.turn } else { t.c.layer_03 })
        .child(text(label.to_owned()).font(t.ty.ui_medium).color(if enabled { t.turn_ink } else { t.c.text_faint }));
    if enabled {
        button
            .focusable(true)
            .cursor(Cursor::Pointer)
            .hover(t.turn_ink.alpha(0.10))
            .focus_ring(2.0, 2.0, t.c.border_focus)
            .on_press(f)
    } else {
        button.disabled(true)
    }
}

/// A quiet icon-only button. `help` names it for the tooltip and screen readers.
pub fn icon_button(
    t: &Theme,
    glyph: &'static Icon,
    help: &str,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    IconButton::new(glyph)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .help(help)
        .on_press(f)
        .build(t)
        .key(help.to_owned())
}

/// A toggle for the tools beside the chat, with an optional detail at the end. Without room for
/// its name (`named`), the tooltip says it.
pub fn icon_toggle(
    t: &Theme,
    glyph: &'static Icon,
    label: &str,
    named: bool,
    on: bool,
    detail: Option<El>,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let ink = if on { t.c.text_base } else { t.c.text_muted };
    let mut toggle = row();
    if !named {
        toggle = toggle.help(label.to_owned());
    }
    toggle
        .key(label.to_owned())
        .role("button")
        .label(label.to_owned())
        .a11y_selected(on)
        .h(28.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(t.radius.md)
        .fill(if on { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
        .hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, 0.0, t.c.border_focus)
        .on_press(f)
        .child(icon(glyph, 16.0).color(ink))
        .children(named.then(|| text(label.to_owned()).font(t.ty.text_small_medium).color(ink)))
        .children(detail)
}
