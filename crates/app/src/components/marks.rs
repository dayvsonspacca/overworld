//! Small signs that name a thread's state, a project or the size of a change.

use overworld_core::model::ThreadState;
use rune::{El, Icon, LoopSpec, TextStyle, el, icon, row, text};

use crate::icons;
use crate::theme::Theme;

static WORKING: Icon = Icon {
    name: "ow-state-working",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.500" stroke="currentColor" stroke-width="2" fill="none" opacity="0.25"/><path d="M8 2.500a5.500 5.500 0 0 1 5.500 5.500" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none"/>"#,
};

/// The sign of a thread's state, in a 16-point box. Colour and shape both change.
#[must_use]
pub fn state_mark(t: &Theme, state: &ThreadState) -> El {
    let mark = match state {
        ThreadState::Working => {
            icon(&WORKING, 14.0).key("spin").color(t.working).looping(LoopSpec::rotation(1.1))
        }
        ThreadState::WaitingForUser => el()
            .size(14.0, 14.0)
            .radius(7.0)
            .center()
            .fill(t.turn)
            .child(text("?").font(TextStyle { size: 11.0, weight: 700.0, ..t.ty.small }.lh(14.0)).color(t.turn_ink)),
        ThreadState::Finished => icon(&icons::CHECK, 16.0).color(t.done),
        ThreadState::Failed(_) => icon(&icons::ALERT, 16.0).color(t.failed),
        ThreadState::Idle => el().size(5.0, 5.0).radius(2.5).fill(t.idle),
    };
    row().size(16.0, 16.0).center().label(state_label(state)).child(mark)
}

/// The sign of what waits for the user to do it.
#[must_use]
pub fn to_do(t: &Theme) -> El {
    row().size(16.0, 16.0).center().label("Needs you").child(el().size(14.0, 14.0).radius(7.0).border(2.0, t.turn))
}

#[must_use]
pub fn state_label(state: &ThreadState) -> &'static str {
    match state {
        ThreadState::Working => "Working",
        ThreadState::WaitingForUser => "Waiting for you",
        ThreadState::Finished => "Finished",
        ThreadState::Idle => "Idle",
        ThreadState::Failed(_) => "Failed",
    }
}

/// A project's two letters: "ws" for "web-shop".
#[must_use]
pub fn project_mark(t: &Theme, name: &str, size: f32) -> El {
    let mut words = name.split(['-', '_', ' ', '.']).filter_map(|w| w.chars().next());
    let first = words.next();
    let letters: String = match (first, words.next()) {
        (Some(a), Some(b)) => [a, b].iter().collect(),
        _ => name.chars().take(2).collect(),
    };
    row()
        .size(size, size)
        .radius(t.radius.sm)
        .center()
        .fill(t.c.layer_02)
        .child(text(letters.to_lowercase()).font(t.ty.small_medium.mono().lh(size)).color(t.c.text_muted))
}

/// "+12 −4", in the colours of a diff. Draws nothing for an empty change.
#[must_use]
pub fn diff_stat(t: &Theme, added: usize, removed: usize) -> El {
    let part = |sign: &str, n: usize, color| {
        text(format!("{sign}{n}")).font(t.ty.small.mono()).color(color)
    };
    let mut stat = row().gap(6.0).center_y();
    if added > 0 {
        stat = stat.child(part("+", added, t.done));
    }
    if removed > 0 {
        stat = stat.child(part("\u{2212}", removed, t.failed));
    }
    stat
}
