//! How code is coloured, the same in the conversation, in files and in diffs.

use rune::oklch;
use rune_kit::syntax::{Syntax, SyntaxTheme};

use crate::theme::Theme;

/// Red and yellow are left out: here they mean an error and the user's turn.
#[must_use]
pub fn syntax(t: &Theme) -> SyntaxTheme {
    let ink = |hue: f32, chroma: f32| if t.dark { oklch(0.80, chroma, hue) } else { oklch(0.45, chroma * 1.15, hue) };
    SyntaxTheme::from_kit(t)
        .with(Syntax::Keyword, ink(305.0, 0.090))
        .with(Syntax::Function, ink(250.0, 0.085))
        .with(Syntax::Type, ink(195.0, 0.070))
        .with(Syntax::String, ink(140.0, 0.085))
        .with(Syntax::Number, ink(50.0, 0.080))
        .with(Syntax::Attribute, ink(305.0, 0.060))
        .with(Syntax::Property, t.c.text_base)
        .with(Syntax::Variable, t.c.text_base)
}
