//! The strip over a conversation: where you are, and the tools that open beside it.

use overworld_core::model::{Thread, Tool};
use rune::{El, icon, row, text};

use super::toggle_tool;
use crate::components::{diff_stat, icon_toggle};
use crate::icons;
use crate::screens::ending;
use crate::state::State;
use crate::theme::Look;

pub const HEIGHT: f32 = 48.0;
/// Narrower than this, the thread's title needs the room of the tools' names.
const NAMED: f32 = 560.0;
const WITH_BRANCH: f32 = 720.0;

pub fn view(s: &State, t: Look, thread: &Thread, width: f32, layer: &mut Vec<El>) -> El {
    let named = width >= NAMED;
    let project = s.project(thread.project).map(|p| p.name.clone()).unwrap_or_default();
    let place = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(text(thread.title.clone()).font(t.ty.ui_medium).color(t.c.text_base).truncate())
        .children(named.then(|| text(project).font(t.ty.text_small).color(t.c.text_faint)));
    let place = match &thread.worktree {
        Some(w) if s.open_tool().is_none() && width >= WITH_BRANCH => place.child(
            row()
                .gap(4.0)
                .center_y()
                .shrink()
                .child(icon(&icons::BRANCH, 14.0).color(t.c.icon_faint))
                .child(text(w.branch.clone()).font(t.ty.small.mono()).color(t.c.text_faint).truncate_middle()),
        ),
        _ => place,
    };
    let open = s.open_tool();
    let toggle = |glyph, label, tool, detail| {
        icon_toggle(t, glyph, label, named, open == Some(tool), detail, move |s, _| toggle_tool(s, tool))
    };
    let changes = s.review.totals(thread.id).map(|(a, r)| diff_stat(t, a, r));
    row()
        .key("thread-header")
        .w_full()
        .h(HEIGHT)
        .pl(20.0)
        .pr(10.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(place)
        .children(ending::pull_request(t, thread))
        .child(
            row()
                .gap(2.0)
                .center_y()
                .child(toggle(&icons::FILES, "Explorer", Tool::Explorer, None))
                .child(toggle(&icons::BRANCH, "Worktrees", Tool::Worktree, None))
                .child(toggle(&icons::REVIEW, "Review", Tool::Review, changes))
                .child(ending::menu(s, t, thread, layer)),
        )
}
