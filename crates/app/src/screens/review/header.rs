//! The strip over the diff: how much changed, a way to each file, and handing the work over.

use overworld_core::model::{Thread, ThreadId, ThreadState};
use rune::{Cursor, El, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Placement, Popover, SegmentedControl, TextInput, popover};

use super::handoff::{self, Action};
use super::{Fit, diff};
use crate::components::{diff_stat, icon_button, turn_button};
use crate::format::count;
use crate::icons;
use crate::screens::shell;
use crate::state::State;
use crate::theme::Look;

/// The same as the thread's header, which it continues.
const HEIGHT: f32 = 48.0;
/// From this many files on, the list can be filtered.
const MANY: usize = 10;

pub fn view(s: &State, t: Look, thread: &Thread, fit: Fit, layer: &mut Vec<El>) -> El {
    let id = thread.id;
    let files = s.review.files(id);
    let mut line = row()
        .key("review-header")
        .w_full()
        .h(HEIGHT)
        .pl(16.0)
        .pr(10.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted);
    if !fit.tight || files.is_empty() {
        line = line.child(text("Review").font(t.ty.ui_medium).color(t.c.text_base));
    }
    if let Some((added, removed)) = s.review.totals(id).filter(|_| !files.is_empty()) {
        line = line.child(jump(s, t, id, layer)).child(diff_stat(t, added, removed));
    }
    line = line.child(row().grow(1.0));
    if fit.split && !files.is_empty() {
        line = line.child(modes(s, t)).child(row().w(4.0));
    }
    if thread.worktree.is_some() && !files.is_empty() {
        line = line.child(send(s, t, thread, fit)).child(deliver(s, t, thread));
    }
    line.child(icon_button(t, &icons::CLOSE, "Fechar a Review", |s, _| shell::hide_tool(s)))
}

fn modes(s: &State, t: Look) -> El {
    SegmentedControl::icons_only(
        &[("Uma coluna", &icons::UNIFIED), ("Lado a lado", &icons::SPLIT)],
        Some(usize::from(s.review.split)),
    )
    .label("Como mostrar o diff")
    .on_pick(|s: &mut State, i, _: &mut Tx| s.review.set_split(i == 1))
    .build(t)
}

/// "Subir": commits what is pending and sends the branch, to go on in another machine.
fn send(s: &State, t: Look, thread: &Thread, fit: Fit) -> El {
    let id = thread.id;
    let remote = handoff::has_remote(s, id);
    let busy = is_busy(s, thread);
    let branch = thread.worktree.as_ref().map(|w| w.branch.clone()).unwrap_or_default();
    let help = match (remote, busy) {
        (false, _) => "O projeto não tem repositório remoto".to_owned(),
        (true, Some(why)) => why.to_owned(),
        (true, None) => format!("Envia {branch} para continuar em outro PC"),
    };
    let off = !remote || busy.is_some();
    if fit.tight {
        return IconButton::new(&icons::UPLOAD)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .disabled(off)
            .help(format!("Subir. {help}"))
            .on_press(move |s: &mut State| handoff::run(s, id, Action::Push))
            .build(t)
            .key("push");
    }
    Button::new("Subir")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::UPLOAD, 14.0).color(ink))
        .disabled(off)
        .on_press(move |s: &mut State| handoff::run(s, id, Action::Push))
        .build(t)
        .key("push")
        .help(help)
}

/// Why nothing can be handed over right now.
fn is_busy(s: &State, thread: &Thread) -> Option<&'static str> {
    if thread.state == ThreadState::Working {
        return Some("Espere o agente terminar o turno");
    }
    s.review.get(thread.id).is_some_and(|r| r.handoff.is_running()).then_some("Espere a entrega em andamento")
}

/// "Entregar". Only one button of the panel has the colour of the user's turn, so this one
/// goes quiet while the form is open and once the work was delivered.
fn deliver(s: &State, t: Look, thread: &Thread) -> El {
    let id = thread.id;
    let busy = is_busy(s, thread);
    let (open, delivered) = s.review.get(id).map_or((false, false), |r| (r.handoff.is_choosing(), r.handoff.delivered));
    if !open && !delivered {
        let button = turn_button(t, "Entregar", busy.is_none(), move |s, _| handoff::open(s, id)).h(28.0);
        return match busy {
            Some(why) => button.help(why),
            None => button,
        };
    }
    Button::new("Entregar")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .disabled(busy.is_some())
        .on_press(move |s: &mut State| if open { handoff::close(s, id) } else { handoff::open(s, id) })
        .build(t)
        .key("deliver-again")
        // As wide as the other one, so nothing moves when they trade places.
        .min_w(82.0)
}

/// The files, as a list to jump from.
fn jump(s: &State, t: Look, thread: ThreadId, layer: &mut Vec<El>) -> El {
    let files = s.review.files(thread);
    let trigger = Button::new(count(files.len(), "arquivo", "arquivos"))
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .trailing_with(|ink| icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .on_press(|s: &mut State| {
            s.review.files_open = !s.review.files_open;
            s.review.filter = TextEdit::default();
            s.review.filter.focused = true;
        })
        .build(t)
        .key("files")
        .help("Ir para um arquivo");
    let wanted = s.review.filter.text.trim().to_lowercase();
    let current = s.review.diff(thread).visible_file();
    let rows = files.iter().enumerate().filter(|(_, f)| f.path.to_lowercase().contains(&wanted)).map(|(i, file)| {
        row()
            .key(format!("go-{i}"))
            .role("button")
            .label(file.path.clone())
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(16.0)
            .center_y()
            .radius(t.radius.md)
            .fill(if i == current { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
            .hover(t.c.hover)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2.0, -2.0, t.c.border_focus)
            .on_press(move |s: &mut State, tx: &mut Tx| go(s, thread, i, tx))
            .child(diff::path(t, &file.path))
            .child(row().grow(1.0))
            .child(diff_stat(t, file.added, file.removed))
    });
    let rows: Vec<El> = rows.collect();
    let list = if rows.is_empty() {
        text("Nenhum arquivo com esse nome.").font(t.ty.ui).color(t.c.text_muted).px(8.0).py(6.0)
    } else {
        popover::fit_scroll(col().role("list").w_full().focus_group().children(rows))
    };
    let mut body = col().w_full().min_h(0.0).max_h(420.0).gap(4.0);
    if files.len() >= MANY {
        body = body.child(
            TextInput::new(&s.review.filter)
                .placeholder("Filtrar arquivos")
                .label("Filtrar arquivos")
                .width(None)
                .on_edit(|s: &mut State| &mut s.review.filter)
                .on_submit(move |s: &mut State, tx: &mut Tx| go_first(s, thread, tx))
                .build(t),
        );
    }
    Popover::new("review-files")
        .trigger(trigger)
        .label("Arquivos mudados")
        .placement(Placement::BottomStart)
        .padding(4.0)
        .width(400.0)
        .open(s.review.files_open)
        .on_close(|s: &mut State| s.review.files_open = false)
        .child(body.child(list))
        .build(t, layer)
}

fn go(s: &mut State, thread: ThreadId, file: usize, tx: &mut Tx) {
    s.review.files_open = false;
    let diff = s.review.diff_mut(thread);
    diff.set_collapsed(file, false);
    diff.scroll_to_file(file, tx);
    tx.focus(diff::key(thread), false);
}

/// Enter in the filter goes to the best match.
fn go_first(s: &mut State, thread: ThreadId, tx: &mut Tx) {
    let wanted = s.review.filter.text.trim().to_lowercase();
    let found = s.review.files(thread).iter().position(|f| f.path.to_lowercase().contains(&wanted));
    if let Some(file) = found {
        go(s, thread, file, tx);
    }
}
