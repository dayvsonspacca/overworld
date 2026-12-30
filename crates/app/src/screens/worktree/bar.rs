//! The strip where cleaning happens: what may go, what was chosen, and how it went.

use rune::{El, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Spinner};

use super::cleaning::{Loss, candidates, delete_label, delete_selected, select_candidates, selected};
use crate::components::problem;
use crate::format::{bytes, count};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

pub fn view(s: &State, t: Look) -> Option<El> {
    let cleaning = &s.worktree.cleaning;
    let (chosen, forgotten) = (selected(s), candidates(s));
    let line = if let Some(running) = &cleaning.running {
        let words = count(running.paths.len(), "worktree", "worktrees");
        row().gap(10.0).center_y().child(Spinner::new().size(16.0).color(t.c.icon_muted).build(t)).child(words_of(
            t,
            &format!("Apagando {words}"),
            "Pastas grandes demoram um pouco.",
        ))
    } else if !chosen.is_empty() {
        let loss = Loss::total(chosen.iter().copied());
        let back = bytes(chosen.iter().map(|w| w.size_bytes).sum());
        let title = format!("{}, {back} de volta", count(chosen.len(), "selecionada", "selecionadas"));
        let detail = if loss.is_none() { "Nada se perde.".to_owned() } else { format!("{} só existem aqui.", loss.words()) };
        let detail = if loss.files + loss.commits == 1 { detail.replace("existem", "existe") } else { detail };
        row()
            .gap(8.0)
            .center_y()
            .child(words_of(t, &title, &detail))
            .child(
                Button::new("Limpar seleção")
                    .variant(ButtonVariant::GhostMuted)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut State| s.worktree.cleaning.selected.clear())
                    .build(t)
                    .key("unselect"),
            )
            .child(
                Button::new(delete_label(chosen.len(), Loss::default()))
                    .variant(ButtonVariant::Danger)
                    .control_size(ControlSize::Small)
                    .on_press(delete_selected)
                    .build(t)
                    .key("delete-selected"),
            )
    } else if let Some((n, freed)) = cleaning.done {
        let title = count(n, "worktree apagada", "worktrees apagadas");
        row().gap(10.0).center_y().child(icon(&icons::CHECK, 16.0).color(t.done)).child(words_of(
            t,
            &title,
            &format!("{} de volta no disco.", bytes(freed)),
        ))
    } else if !forgotten.is_empty() {
        let back = bytes(forgotten.iter().map(|w| w.size_bytes).sum());
        let title = count(forgotten.len(), "worktree parece esquecida", "worktrees parecem esquecidas");
        let label = if forgotten.len() == 1 { "Selecionar".to_owned() } else { format!("Selecionar as {}", forgotten.len()) };
        row().gap(8.0).center_y().child(words_of(t, &title, &format!("Ocupam {back}."))).child(
            Button::new(label)
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press(select_candidates)
                .build(t)
                .key("select-forgotten"),
        )
    } else if cleaning.error.is_none() {
        return None;
    } else {
        row()
    };
    let error = cleaning.error.as_deref().map(|e| problem(t, e, |s| s.worktree.cleaning.error = None));
    Some(
        col()
            .key("cleaning")
            .w_full()
            .px(16.0)
            .py(10.0)
            .gap(10.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.c.border_muted)
            .children(error)
            .child(line.w_full()),
    )
}

fn words_of(t: Look, title: &str, detail: &str) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(title.to_owned()).font(t.ty.ui_medium).color(t.c.text_base).w_full().wrap())
        .child(text(detail.to_owned()).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap())
}
