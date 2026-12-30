//! Overworld's look on top of rune-kit's tokens. `DESIGN.md` explains the choices.

use std::ops::Deref;
use std::sync::OnceLock;

use rune::{Color, Shadow, TextStyle, oklch, oklcha};
use rune_kit::{
    BySize, ButtonMetrics, IconButtonMetrics, Kit, PaletteFocus, PaletteSeed, Radius, StateColors,
};

/// Fonts bundled with the app: sans, mono.
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
];
pub const FAMILIES: (&str, &str) = ("Atkinson Hyperlegible Next", "JetBrains Mono");

/// The widest a line of chat prose gets.
pub const PROSE: f32 = 720.0;

/// A `Kit` plus the colours that say whose turn it is. Derefs to the kit, so `&Theme` works
/// wherever a component takes `&Kit`.
#[derive(Debug)]
pub struct Theme {
    kit: Kit,
    /// The user's turn: a fill, the ink on it, a quiet tint, and the colour as text or icon.
    pub turn: Color,
    pub turn_ink: Color,
    pub turn_soft: Color,
    pub turn_text: Color,
    /// States of a thread, as icon colours.
    pub working: Color,
    pub done: Color,
    pub failed: Color,
    pub idle: Color,
    pub title: TextStyle,
}

impl Deref for Theme {
    type Target = Kit;
    fn deref(&self) -> &Kit {
        &self.kit
    }
}

/// How views receive the theme.
pub type Look = &'static Theme;

#[must_use]
pub fn theme(dark: bool) -> Look {
    static DARK: OnceLock<Theme> = OnceLock::new();
    static LIGHT: OnceLock<Theme> = OnceLock::new();
    if dark { DARK.get_or_init(|| build(true)) } else { LIGHT.get_or_init(|| build(false)) }
}

/// The neutrals' hue: graphite leaning to green.
const HUE: f32 = 172.0;

fn build(dark: bool) -> Theme {
    let pick = |d: Color, l: Color| if dark { d } else { l };
    let base = pick(oklch(0.222, 0.010, HUE), oklch(0.988, 0.003, HUE));
    let text = pick(oklch(0.935, 0.008, 120.0), oklch(0.255, 0.014, HUE));
    let sky = pick(oklch(0.775, 0.095, 228.0), oklch(0.500, 0.105, 236.0));
    let mut k = Kit::from_palette_focus(PaletteSeed { bg: base, fg: text, accent: sky }, PaletteFocus::Accent);

    let c = &mut k.c;
    c.page = base;
    c.bg_base = base;
    c.bg_deep = pick(oklch(0.184, 0.009, HUE), oklch(0.950, 0.007, HUE));
    c.layer_01 = pick(oklch(0.258, 0.011, HUE), oklch(0.962, 0.006, HUE));
    c.layer_02 = pick(oklch(0.300, 0.012, HUE), oklch(0.912, 0.008, HUE));
    c.layer_03 = pick(oklch(0.345, 0.013, HUE), oklch(0.880, 0.010, HUE));
    c.layer_04 = pick(oklch(0.430, 0.014, HUE), oklch(0.780, 0.012, HUE));
    c.bg_button_neutral = pick(c.layer_02, Color::WHITE);
    c.text_muted = pick(oklch(0.735, 0.012, 150.0), oklch(0.455, 0.014, HUE));
    c.text_faint = pick(oklch(0.610, 0.012, 160.0), oklch(0.570, 0.012, HUE));
    c.icon_muted = c.text_muted;
    c.icon_faint = c.text_faint;
    c.border_muted = text.alpha(if dark { 0.075 } else { 0.10 });
    c.border_base = text.alpha(if dark { 0.12 } else { 0.15 });
    c.hover = text.alpha(0.055);
    c.pressed = text.alpha(0.095);
    // The kit lights the top of solid buttons with `white`. Ours are flat.
    c.white = c.bg_contrast;
    c.scrim = Color::BLACK.alpha(if dark { 0.5 } else { 0.28 });

    let state = |hue: f32, chroma: f32| StateColors {
        bg: pick(oklch(0.290, chroma * 0.30, hue), oklch(0.950, chroma * 0.22, hue)),
        fg: pick(oklch(0.800, chroma * 0.85, hue), oklch(0.470, chroma, hue)),
        border: pick(oklch(0.420, chroma * 0.50, hue), oklch(0.850, chroma * 0.45, hue)),
        icon: pick(oklch(0.765, chroma, hue), oklch(0.530, chroma, hue)),
    };
    c.success = state(152.0, 0.140);
    c.danger = state(27.0, 0.150);
    c.warning = state(78.0, 0.135);
    c.info = state(232.0, 0.095);

    k.radius = Radius { xs: 3.0, sm: 4.0, md: 6.0, lg: 8.0, xl: 10.0 };
    let ring = |c: Color| Shadow { spread: 1.0, color: c, ..Shadow::default() };
    let drop = |y: f32, blur: f32, a: f32| Shadow { y, blur, color: Color::BLACK.alpha(a), ..Shadow::default() };
    k.elevation.button_neutral = vec![ring(k.c.border_muted)];
    k.elevation.button_contrast = vec![];
    k.elevation.floating = vec![drop(6.0, 20.0, if dark { 0.42 } else { 0.14 }), ring(k.c.border_base)];
    k.elevation.overlay = vec![drop(16.0, 48.0, if dark { 0.50 } else { 0.20 }), ring(k.c.border_base)];
    k.elevation = k.elevation.with_input(vec![ring(k.c.border_base)]);

    let ui = TextStyle::new(14.0, 400.0).lh(20.0);
    let body = TextStyle::new(15.0, 400.0).lh(24.0);
    let small = TextStyle::new(12.0, 400.0).lh(16.0);
    let medium = |s: TextStyle| TextStyle { weight: 550.0, ..s };
    k.ty.ui = ui;
    k.ty.ui_medium = medium(ui);
    k.ty.ui_compact = ui.lh(16.0);
    k.ty.small = small;
    k.ty.small_medium = medium(small);
    k.ty.body = body;
    k.ty.body_medium = medium(body);
    k.ty.text_small = TextStyle::new(13.0, 400.0).lh(18.0);
    k.ty.text_small_medium = medium(k.ty.text_small);
    k.ty.text_xsmall = small;
    k.ty.text_xsmall_medium = medium(small);
    k.ty.mono = TextStyle::new(13.0, 400.0).mono().lh(20.0);

    let button = |height, padding_x, radius, icon| ButtonMetrics { height, padding_x, radius, icon };
    k.metrics.button = Some(BySize {
        mini: button(22.0, 7.0, 4.0, 12.0),
        small: button(28.0, 10.0, 6.0, 14.0),
        regular: button(32.0, 13.0, 6.0, 16.0),
        large: button(36.0, 16.0, 8.0, 16.0),
        extra_large: button(40.0, 18.0, 8.0, 18.0),
    });
    let square = |size, radius, icon| IconButtonMetrics { size, radius, icon };
    k.metrics.icon_button = Some(BySize {
        mini: square(22.0, 4.0, 12.0),
        small: square(28.0, 6.0, 16.0),
        regular: square(32.0, 6.0, 16.0),
        large: square(36.0, 8.0, 18.0),
        extra_large: square(40.0, 8.0, 18.0),
    });

    let turn = pick(oklch(0.825, 0.150, 82.0), oklch(0.810, 0.155, 82.0));
    Theme {
        turn,
        turn_ink: oklch(0.240, 0.045, 75.0),
        turn_soft: oklcha(0.810, 0.150, 82.0, if dark { 0.065 } else { 0.15 }),
        turn_text: pick(turn, oklch(0.495, 0.110, 68.0)),
        working: sky,
        done: k.c.success.icon,
        failed: k.c.danger.icon,
        idle: k.c.text_faint,
        title: TextStyle::new(22.0, 600.0).lh(28.0),
        kit: k.legible_text(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_meets_contrast_in_both_themes() {
        for dark in [true, false] {
            let t = theme(dark);
            for surface in [t.c.bg_base, t.c.bg_deep, t.c.layer_01] {
                assert!(t.c.text_base.contrast(surface) >= 7.0);
                assert!(t.c.text_muted.contrast(surface) >= 4.5);
                assert!(t.turn_text.contrast(surface) >= 4.5, "turn, dark: {dark}");
                assert!(t.working.contrast(surface) >= 4.5, "working, dark: {dark}");
            }
            assert!(t.turn_ink.contrast(t.turn) >= 7.0);
        }
    }
}
