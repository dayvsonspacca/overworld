//! Worktree: every worktree, and which ones can go.

mod bar;
mod cleaning;
mod confirm;
mod list;
pub mod samples;

use overworld_core::engine::Event;
use overworld_core::model::{ThreadId, ThreadState, Tool, WorktreeInfo};
use rune::{Cx, El, col, row, text};
use rune_kit::{Button, ControlSize};

use self::cleaning::Cleaning;
use super::shell;
use crate::components::icon_button;
use crate::format::{bytes, count};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// Same as the header of the thread beside it, so the two lines meet.
const HEADER: f32 = 48.0;
/// Under this width what is pending goes below the branch.
const NARROW: f32 = 540.0;

#[derive(Default)]
pub struct Ui {
    listing: Listing,
    cleaning: Cleaning,
    menu: Option<list::Menu>,
}

#[derive(Default)]
enum Listing {
    #[default]
    Loading,
    Ready(Vec<WorktreeInfo>),
    Failed(String),
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Worktrees(rows) => {
            cleaning::listed(&mut s.worktree.cleaning, rows);
            s.worktree.listing = Listing::Ready(rows.clone());
            // Said here already, so not over the whole window too.
            if s.open_tool() == Some(Tool::Worktree) && s.error == s.worktree.cleaning.error {
                s.error = None;
            }
        }
        Event::Error(error) => {
            if cleaning::failed(&mut s.worktree.cleaning, error) {
                // Some may be gone already.
                cleaning::refresh(s);
            } else if matches!(s.worktree.listing, Listing::Loading) {
                s.worktree.listing = Listing::Failed(error.clone());
            }
        }
        Event::ThreadChanged(now) => {
            let ended = now.state != ThreadState::Working
                && s.thread(now.id).is_some_and(|before| before.state == ThreadState::Working);
            if ended && s.open_tool() == Some(Tool::Worktree) {
                refresh(s);
            }
        }
        _ => {}
    }
}

/// The tool was just shown for `thread`.
pub fn opened(s: &mut State, _: ThreadId) {
    if s.worktree.cleaning.running.is_none() {
        (s.worktree.cleaning.done, s.worktree.cleaning.error) = (None, None);
    }
    refresh(s);
}

/// The list on screen stays until the new one arrives.
fn refresh(s: &mut State) {
    if matches!(s.worktree.listing, Listing::Failed(_)) {
        s.worktree.listing = Listing::Loading;
    }
    cleaning::refresh(s);
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, layer: &mut Vec<El>) -> El {
    let narrow = cx.layout_with("worktree", |r| r[2] < NARROW).unwrap_or(false);
    let body = match &s.worktree.listing {
        Listing::Loading => list::loading(t),
        Listing::Failed(error) => message(t, "Não deu para listar as worktrees", error).child(
            Button::new("Tentar de novo")
                .control_size(ControlSize::Small)
                .on_press(|s: &mut State| refresh(s))
                .build(t)
                .key("retry-worktrees"),
        ),
        Listing::Ready(rows) if rows.is_empty() => message(
            t,
            "Nenhuma worktree",
            "O Overworld cria uma quando uma thread vai mudar código, para o trabalho dela não se misturar com o seu.",
        ),
        Listing::Ready(_) => list::view(s, t, narrow, layer),
    };
    confirm::view(s, t, layer);
    col()
        .key("worktree")
        .w_full()
        .h_full()
        .child(header(s, t))
        .child(col().w_full().grow(1.0).min_h(0.0).child(body))
        .children(bar::view(s, t))
}

fn header(s: &State, t: Look) -> El {
    let rows = cleaning::rows(s);
    let total = (!rows.is_empty()).then(|| {
        let size = bytes(rows.iter().map(|w| w.size_bytes).sum());
        let words = format!("{}, {size} no disco", count(rows.len(), "pasta", "pastas"));
        text(words).font(t.ty.text_small.features("'tnum' 1")).color(t.c.text_muted).truncate()
    });
    row()
        .w_full()
        .h(HEADER)
        .pl(16.0)
        .pr(10.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(text("Worktree").font(t.ty.ui_medium).color(t.c.text_base))
        .child(row().grow(1.0).min_w(0.0).children(total))
        .child(icon_button(t, &icons::RETRY, "Atualizar a lista", |s, _| refresh(s)))
        .child(icon_button(t, &icons::CLOSE, "Fechar Worktree", |s, _| shell::hide_tool(s)))
}

/// A state of the whole list, in the middle of it.
fn message(t: Look, title: &str, detail: &str) -> El {
    let line = |words: &str| text(words.to_owned()).w_full().max_w(340.0).wrap().align(rune::Align::Center);
    col()
        .w_full()
        .h_full()
        .center()
        .px(24.0)
        .gap(8.0)
        .child(line(title).font(t.ty.ui_medium).color(t.c.text_base))
        .child(line(detail).font(t.ty.text_small).color(t.c.text_muted))
}
