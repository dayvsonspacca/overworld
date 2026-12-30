//! Drawing the diff: files one under the other, in the colours of the app.

use overworld_core::model::{FileDiff, ThreadId};
use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::diff::{DiffLabel, DiffLook, DiffNumbers, DiffView, FoldRow, LineKind, LineRange};

use super::changes::omitted;
use super::{Fit, comments};
use crate::components::{diff_stat, syntax};
use crate::format::count;
use crate::icons;
use crate::state::State;
use crate::theme::Look;

const HEADER: f32 = 36.0;

/// The key of a thread's diff, so each one scrolls by itself.
#[must_use]
pub fn key(thread: ThreadId) -> String {
    format!("diff-{}", thread.0)
}

pub fn view(s: &State, t: Look, thread: ThreadId, fit: Fit) -> El {
    DiffView::new(move |s: &State| s.review.diff(thread), move |s: &mut State| s.review.diff_mut(thread))
        .key(key(thread))
        .focusable(true)
        .look(look(t))
        .syntax_theme(syntax(t))
        .code_font(t.ty.mono)
        .labels(label)
        .fold_row(FoldRow::LineInfo)
        .line_numbers(if fit.narrow { DiffNumbers::New } else { DiffNumbers::Both })
        .wrap_indent(2)
        .scroll_bar(true)
        .header_height(HEADER)
        .file_header(move |s: &State, file, folded| header(s, t, thread, file, folded))
        .file_note(move |s: &State, file| note(s, t, thread, file))
        .annotation(move |s: &State, mark| comments::view(s, t, thread, &mark.id))
        .on_comment(move |s: &mut State, lines: LineRange, _: &mut Tx| s.review.comment(thread, lines))
        .build(s, t)
}

fn look(t: Look) -> DiffLook {
    DiffLook::from_kit(t)
        .faint(t.c.text_muted)
        .separator(t.c.bg_deep)
        .empty(t.c.bg_deep)
        .border(t.c.border_muted)
        .accent(t.c.bg_contrast, t.c.bg_base)
}

/// Folds or unfolds a file, keeping its header where the pointer is.
fn toggle(s: &mut State, thread: ThreadId, file: usize, tx: &mut Tx) {
    let diff = s.review.diff_mut(thread);
    let stuck = diff.sticky_file() == Some(file);
    diff.set_collapsed(file, !diff.collapsed(file));
    if stuck {
        diff.scroll_to_file(file, tx);
    }
}

fn header(s: &State, t: Look, thread: ThreadId, index: usize, folded: bool) -> El {
    let Some(file) = s.review.files(thread).get(index) else { return row() };
    let chevron = if folded { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN };
    let mut line = row()
        .key("file")
        .role("button")
        .label(format!("{} {}", if folded { "Abrir" } else { "Recolher" }, file.path))
        .expanded(!folded)
        .w_full()
        .h_full()
        .pl(12.0)
        .pr(16.0)
        .gap(8.0)
        .center_y()
        .fill(t.c.layer_01)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.c.border_focus)
        .on_press(move |s: &mut State, tx: &mut Tx| toggle(s, thread, index, tx))
        .child(icon(chevron, 14.0).color(t.c.icon_muted))
        .child(path(t, &file.path));
    if let Some(word) = born_or_gone(file) {
        line = line.child(text(word).font(t.ty.text_xsmall).color(t.c.text_muted));
    }
    line.child(row().grow(1.0)).child(diff_stat(t, file.added, file.removed))
}

/// A path with its name first in weight. Short of room, the folder gives way.
pub fn path(t: Look, path: &str) -> El {
    let (folder, name) = match path.rfind('/') {
        Some(end) => path.split_at(end + 1),
        None => ("", path),
    };
    let mut line = row().min_w(0.0).shrink().help_when_truncated(path.to_owned());
    if !folder.is_empty() {
        line = line.child(
            row().min_w(0.0).shrink().child(text(folder.to_owned()).font(t.ty.mono).color(t.c.text_muted).truncate_head()),
        );
    }
    line.child(text(name.to_owned()).font(t.ty.mono).color(t.c.text_base).nowrap())
}

fn born_or_gone(file: &FileDiff) -> Option<&'static str> {
    match (file.before.is_empty(), file.after.is_empty()) {
        (true, _) => Some("novo"),
        (false, true) => Some("apagado"),
        (false, false) => None,
    }
}

/// In place of the lines, when there are none to show.
fn note(s: &State, t: Look, thread: ThreadId, index: usize) -> El {
    let Some(file) = s.review.files(thread).get(index) else { return row() };
    let words = omitted(file).unwrap_or_else(|| {
        if file.before.is_empty() && file.after.is_empty() {
            "Arquivo vazio.".to_owned()
        } else {
            "O texto é o mesmo de antes.".to_owned()
        }
    });
    row()
        .w_full()
        .min_h(40.0)
        .pl(34.0)
        .pr(16.0)
        .center_y()
        .child(text(words).font(t.ty.text_small).color(t.c.text_muted).min_w(0.0).wrap())
}

/// The words of the diff in Portuguese, on screen and for screen readers.
fn label(label: DiffLabel<'_>) -> Option<String> {
    let lines = |n: u32| count(usize::try_from(n).unwrap_or(usize::MAX), "linha", "linhas");
    Some(match label {
        DiffLabel::List => "Mudanças".into(),
        DiffLabel::Line { kind, number, text } => {
            let kind = match kind {
                LineKind::Added => "adicionada",
                LineKind::Removed => "removida",
                LineKind::Context => "igual",
            };
            let text: String = text.chars().take(400).collect();
            format!("linha {kind} {number}: {text}")
        }
        DiffLabel::CommentLine => "Comentar esta linha".into(),
        DiffLabel::NoNewlineAtEndOfFile => "Sem quebra de linha no fim do arquivo".into(),
        DiffLabel::UnchangedLines(n) | DiffLabel::UnmodifiedLines(n) | DiffLabel::UnchangedLinesBefore { count: n, .. } => {
            format!("{} sem mudança", lines(n))
        }
        DiffLabel::ShowHiddenLines(n) | DiffLabel::ShowAllLines(n) => format!("Mostrar {}", lines(n)),
        DiffLabel::ShowMoreLinesAbove(n) => format!("Mostrar {} acima", lines(n)),
        DiffLabel::ShowMoreLinesBelow(n) => format!("Mostrar {} abaixo", lines(n)),
        DiffLabel::FileSummary { path, additions, deletions, .. } => {
            format!("{path}, {additions} adicionadas, {deletions} removidas")
        }
        _ => return None,
    })
}

/// The shape of a diff while it is on its way.
pub fn loading(t: Look) -> El {
    let bar = |w: f32| rune_kit::Skeleton::new().size(w, 10.0).radius(t.radius.sm).color(t.c.layer_02).build(t);
    let file = |lines: &[f32]| {
        col()
            .w_full()
            .child(row().w_full().h(HEADER).px(16.0).center_y().fill(t.c.layer_01).child(bar(170.0)))
            .children(lines.iter().map(|w| row().h(20.0).pl(56.0).center_y().child(bar(*w))))
            .pb(12.0)
    };
    col()
        .key("loading")
        .w_full()
        .label("Lendo as mudanças")
        .child(file(&[220.0, 300.0, 180.0, 260.0]))
        .child(file(&[140.0, 240.0, 320.0, 200.0, 280.0, 120.0]))
}
