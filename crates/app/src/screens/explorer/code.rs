//! The file on screen.

use overworld_core::model::ThreadId;
use rune::{Cx, El, TextEdit, Tx, col, icon, row, text};
use rune_kit::syntax::lang_for_path;
use rune_kit::{Button, CodeEditor, ControlSize, ScrollBar, Skeleton};

use super::files::{Content, Tab, split};
use super::{HEADER, STRIP, load, message};
use crate::components::syntax;
use crate::icons;
use crate::state::State;
use crate::theme::Look;

/// The pane around the code, whose size the code takes.
const PANE: &str = "explorer-code";
/// Over the first line.
const PAD: f32 = 8.0;

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, id: ThreadId) -> El {
    let pane = col().key(PANE).w_full().grow(1.0).min_h(0.0).clip_soft(0.0);
    let Some(tab) = s.explorer.files(id).tab() else {
        return pane.center().child(message(
            t,
            "Nenhum arquivo aberto",
            "Escolha um na árvore, ou peça ao agente no chat: \u{201c}abre o arquivo da tela de login\u{201d}.",
        ));
    };
    match &tab.content {
        Content::Loading => pane.child(loading(t)),
        Content::Failed(error) => pane.center().child(failed(t, id, &tab.path, error)),
        Content::Text(edit) if edit.text.is_empty() => {
            pane.center().child(message(t, "Arquivo vazio", split(&tab.path).1))
        }
        Content::Text(edit) => {
            let size = cx.layout_size(PANE).unwrap_or([0.0, cx.window_height() - HEADER - STRIP]);
            pane.child(code(t, id, tab, edit, size))
        }
    }
}

/// The code and its line numbers in one viewport of both directions. The editor's own viewports
/// leave the horizontal bar at the end of the file, and its gutter loses the alignment to the
/// right in long files.
fn code(t: Look, id: ThreadId, tab: &Tab, edit: &TextEdit, [width, height]: [f32; 2]) -> El {
    let key = format!("code-{id:?}-{}", tab.path);
    let (path, place, back) = (tab.path.clone(), tab.place.clone(), tab.place.scroll_offset());
    let viewport = key.clone();
    let editor = CodeEditor::new(edit)
        .read_only(true)
        .plain()
        .key("editor")
        .label(tab.path.clone())
        .language_opt(lang_for_path(&tab.path).map(str::to_owned))
        .style(t.ty.mono)
        .syntax_theme(syntax(t))
        .line_numbers(false)
        .internal_scroll(false)
        .padding(4.0, PAD)
        .layout_handle(&tab.place)
        // The caret only means something once the user puts it somewhere.
        .highlight_active_line(edit.focused)
        .highlight_matching_brackets(edit.focused)
        .on_edit_opt(move |s: &mut State| {
            let tab = s.explorer.files_mut(id).tabs.iter_mut().find(|t| t.path == path)?;
            match &mut tab.content {
                Content::Text(edit) => Some(edit),
                Content::Loading | Content::Failed(_) => None,
            }
        })
        .build(t);
    let numbers = text(tab.numbers.clone()).font(t.ty.mono).color(t.c.text_faint).by_line();
    let gutter = col()
        .key("numbers")
        .shrink_by(0.0)
        .py(PAD)
        .pl(14.0)
        .pr(12.0)
        .fill(t.c.bg_base)
        .a11y_hidden()
        .sticky_left(0.0)
        .child(numbers);
    col()
        .key(key)
        .w_full()
        .h(height)
        .items_start()
        .scroll_xy()
        .on_scroll_offset(move |at| place.set_scroll_offset(at.offset))
        .child(row().items_start().min_w(width).min_h(height).child(gutter).child(editor.grow(1.0).shrink_by(0.0)))
        .on_mount(move |_: &mut State, tx: &mut Tx| {
            if back != [0.0, 0.0] {
                tx.scroll_to_instant(viewport.clone(), back[0], back[1]);
            }
        })
        .scroll_bars_xy(t)
}

fn failed(t: Look, id: ThreadId, path: &str, error: &str) -> El {
    let title = format!("Não deu para mostrar {}", split(path).1);
    let path = path.to_owned();
    let retry = Button::new("Tentar de novo")
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut State| {
            s.explorer.files_mut(id).retry(&path);
            load(s, id);
        })
        .build(t)
        .key("retry-file");
    col()
        .gap(12.0)
        .items_center()
        .child(icon(&icons::ALERT, 20.0).color(t.failed))
        .child(message(t, &title, error))
        .child(retry)
}

fn loading(t: Look) -> El {
    let bar = |(inset, w): (f32, f32)| {
        row().h(20.0).pl(56.0 + inset).center_y().child(
            Skeleton::new().size(w, 10.0).radius(t.radius.sm).color(t.c.layer_02).build(t),
        )
    };
    let bars = [(0.0, 180.0), (0.0, 140.0), (0.0, 0.0), (0.0, 220.0), (28.0, 160.0), (28.0, 200.0), (0.0, 24.0)];
    col().w_full().py(8.0).label("Abrindo o arquivo").children(bars.map(bar))
}
