//! Markdown as the conversation shows it.

use rune::{Color, El, TextStyle, Tx, col, oklch, row, text};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{CodeFrame, ControlSize, CopyButton, Markdown, MarkdownStyle};

use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// How long a copy button says it copied.
pub const COPIED: i64 = 1_600;

/// The agent's answer. `key` names the message; `copied` is the block copied a moment ago.
pub fn answer(t: Look, key: &str, source: &str, streaming: bool, copied: Option<&str>) -> El {
    let owner = key.to_owned();
    let just = copied.map(str::to_owned);
    markdown(source)
        .key("answer")
        .streaming(streaming)
        .code_frame_key((t.dark, copied.filter(|c| c.starts_with(key))))
        .code_frame(move |card, code| framed(t, card, code, &owner, just.as_deref()))
        .render(&style(t))
}

/// What the user wrote. Line breaks stay where they were typed.
pub fn message(t: Look, source: &str) -> El {
    markdown(source).key("said").hard_breaks(true).render(&style(t).code_block(t.c.layer_02, Color::TRANSPARENT))
}

/// The IDE's own words, with room for `names`.
pub fn aside(t: Look, source: &str) -> El {
    markdown(source).key("aside").render(&style(t).body_font(t.ty.text_small).text(t.c.text_muted))
}

fn markdown(source: &str) -> Markdown {
    Markdown::new(source)
        .selectable(true)
        .html_as_text(true)
        .scroll_wide(true)
        .wrap_anywhere(true)
        .on_link_tx(|s: &mut State, url: &str, tx: &mut Tx| {
            if tx.open_url(url).is_err() {
                s.error = Some(format!("Não deu para abrir {url}"));
            }
        })
}

fn style(t: Look) -> MarkdownStyle {
    let heading = |size: f32, lh: f32| TextStyle { size, weight: 620.0, line_height: lh, ..t.ty.body };
    let mut style = MarkdownStyle::from_kit(t)
        .body_font(t.ty.body)
        .heading_font(1, heading(18.0, 26.0))
        .heading_font(2, heading(16.0, 24.0))
        .code_block_font(t.ty.mono)
        .code_block(Color::TRANSPARENT, Color::TRANSPARENT)
        .code_block_padding(14.0, 10.0)
        .code_block_radius(t.radius.xl)
        .code_margin(4.0, 16.0)
        .paragraph_margin(0.0, 12.0)
        .list(24.0, 6.0)
        .list_markers_outside(false)
        .strong_weight(650.0)
        .syntax_theme(syntax(t))
        .link(t.working);
    for level in 3..=6 {
        style = style.heading_font(level, heading(15.0, 24.0)).heading_level_color(level, t.c.text_base);
    }
    for level in 1..=6 {
        style = style.heading_margin(level, 24.0, 8.0);
    }
    style
}

/// Colours of code. Red and yellow are left out: here they mean an error and the user's turn.
fn syntax(t: Look) -> SyntaxTheme {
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

/// A code block on its own surface: the language, a copy button on hover, the code.
fn framed(t: Look, card: El, code: &CodeFrame<'_>, owner: &str, copied: Option<&str>) -> El {
    let id = format!("{owner}/{}", code.index);
    let done = copied == Some(id.as_str());
    let copy = CopyButton::new(code.source)
        .icon(&icons::COPY)
        .copied_icon(&icons::CHECK)
        .copied_color(t.c.text_base)
        .label("Copiar código")
        .copied_label("Copiado")
        .control_size(ControlSize::Mini)
        .copied(done)
        .on_copy(move |s: &mut State, _| s.chat.copied = Some((id.clone(), crate::demo::now())))
        .build(t);
    let head = row()
        .key("head")
        .w_full()
        .h(30.0)
        .pl(14.0)
        .pr(6.0)
        .center_y()
        .justify_between()
        .child(text(code.language.unwrap_or("texto").to_owned()).font(t.ty.text_xsmall).color(t.c.text_muted))
        .child(if done { copy } else { copy.group_opacity(0.0, 1.0) });
    col()
        .key(format!("code-{}", code.index))
        .w_full()
        .radius(t.radius.xl)
        .fill(t.c.layer_01)
        .hover_group()
        .child(head)
        .child(row().w_full().mt(-8.0).child(card))
}
