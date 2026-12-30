//! The last question before work is lost.

use overworld_core::model::WorktreeInfo;
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog};

use super::cleaning::{Loss, asked, delete_asked, delete_label};
use crate::format::{bytes, count};
use crate::state::State;
use crate::theme::Look;

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) {
    let going = asked(s);
    if going.is_empty() {
        return;
    }
    let checking = s.worktree.cleaning.checking;
    let loss = Loss::total(going.iter().copied());
    let back = bytes(going.iter().map(|w| w.size_bytes).sum());
    let (losing, safe): (Vec<&WorktreeInfo>, Vec<&WorktreeInfo>) = going.iter().partition(|w| !Loss::of(w).is_none());

    let title = match going.as_slice() {
        [one] => format!("Apagar {}?", one.worktree.branch),
        many => format!("Apagar {} worktrees?", many.len()),
    };
    let intro = if losing.is_empty() {
        format!("Nada se perde: o trabalho já foi enviado ou integrado. {back} voltam para o disco.")
    } else {
        "O que está abaixo só existe nessas pastas. Depois de apagar, não dá para recuperar.".to_owned()
    };
    let words = |w: String| text(w).font(t.ty.ui).color(t.c.text_muted).w_full().wrap();
    let mut body = col().w_full().gap(12.0).child(words(intro));
    if !losing.is_empty() {
        body = body.child(
            col()
                .role("list")
                .w_full()
                .border_sides([1.0, 0.0, 1.0, 0.0], t.c.border_base)
                .py(4.0)
                .children(losing.iter().map(|w| lost(s, t, w))),
        );
        let others = match safe.len() {
            0 => "",
            1 => "Da outra nada se perde. ",
            _ => "Das outras nada se perde. ",
        };
        body = body.child(words(format!("{others}{back} voltam para o disco.")));
    }
    let footer = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancelar")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.worktree.cleaning.asking = None)
                .build(t)
                .key("keep-worktrees")
                .autofocus(),
        )
        .child(
            Button::new(if checking { "Conferindo o que mudou".to_owned() } else { delete_label(going.len(), loss) })
                .variant(ButtonVariant::Danger)
                .disabled(checking)
                .on_press(delete_asked)
                .build(t)
                .key("delete-asked"),
        );
    Dialog::alert("delete-worktrees", title)
        .open(true)
        .width(520.0)
        .fit()
        .body_padded(true)
        .body_scrollable(true)
        .close_button(false)
        .child(body)
        .footer(footer)
        .on_close(|s: &mut State| s.worktree.cleaning.asking = None)
        .build(t, layer);
}

/// One worktree and what goes with it.
fn lost(s: &State, t: Look, w: &WorktreeInfo) -> El {
    let owner = match w.thread.and_then(|id| s.thread(id)) {
        Some(thread) => thread.title.clone(),
        None => "Criada fora do Overworld".to_owned(),
    };
    let loss = Loss::of(w);
    let files = (loss.files > 0).then(|| format!("{} sem commit", count(loss.files, "arquivo", "arquivos")));
    let commits = (loss.commits > 0).then(|| count(loss.commits, "commit por enviar", "commits por enviar"));
    let pieces = files.into_iter().chain(commits);
    row()
        .role("listitem")
        .w_full()
        .py(8.0)
        .gap(16.0)
        .items_start()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(w.worktree.branch.clone()).font(t.ty.mono).color(t.c.text_base).truncate_middle())
                .child(text(owner).font(t.ty.text_small).color(t.c.text_muted).truncate()),
        )
        .child(col().gap(2.0).items_end().children(
            pieces.map(|p| text(p).font(t.ty.text_small_medium.lh(20.0)).color(t.c.danger.fg)),
        ))
}
