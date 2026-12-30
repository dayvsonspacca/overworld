//! The tree of files and its filter.

use overworld_core::model::ThreadId;
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{Button, ControlSize, FileNode, Skeleton, TextInput, Tree, TreeItem, TreeStyle};

use super::files::Listing;
use super::menu::{Menu, Place};
use super::{STRIP, open, opened};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

const TREE: &str = "explorer-files";
const FILTER: &str = "explorer-filter";
const ROW: f32 = 26.0;

pub fn view(s: &State, t: Look, id: ThreadId) -> El {
    let files = s.explorer.files(id);
    let body = match &files.listing {
        Listing::Loading => loading(t),
        Listing::Failed(error) => failed(t, id, error),
        Listing::Ready if files.tree.is_empty() => note(t, "Esta pasta ainda não tem arquivos."),
        Listing::Ready if files.tree.visible_len() == 0 => {
            note(t, &format!("Nenhum arquivo com \u{201c}{}\u{201d} no nome.", files.filter.text.trim()))
        }
        Listing::Ready => tree(s, t, id),
    };
    col()
        .key("tree-pane")
        .w_full()
        .h_full()
        .child(filter(s, t, id))
        .child(col().w_full().grow(1.0).min_h(0.0).child(body))
}

fn filter(s: &State, t: Look, id: ThreadId) -> El {
    let field = TextInput::new(&s.explorer.files(id).filter)
        .placeholder("Filtrar arquivos")
        .label("Filtrar arquivos")
        .leading_icon(&icons::SEARCH)
        .clear_button()
        .clear_button_label("Limpar filtro")
        .plain()
        .width(None)
        .on_edit(move |s: &mut State| &mut s.explorer.files_mut(id).filter)
        .on_change(move |s: &mut State, _| s.explorer.files_mut(id).refilter())
        .on_key_preview(move |s: &mut State, event: &KeyEvent, tx: &mut Tx| filter_key(s, id, event, tx))
        .on_submit(move |s: &mut State, _| {
            if let Some(path) = s.explorer.files(id).first_match() {
                open(s, id, &path);
            }
        })
        .build(t)
        .key(FILTER);
    row()
        .w_full()
        .h(STRIP)
        .px(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(field)
}

fn filter_key(s: &mut State, id: ThreadId, event: &KeyEvent, tx: &mut Tx) -> bool {
    let files = s.explorer.files_mut(id);
    match event.key {
        Key::Down => {
            let first = if !files.query().is_empty() {
                files.first_match()
            } else if files.tree.cursor().is_none() {
                files.tree.visible_id(0).map(str::to_owned)
            } else {
                None
            };
            if let Some(first) = first {
                files.tree.select(&first);
            }
            tx.focus(TREE, true);
        }
        Key::Escape if !files.filter.text.is_empty() => {
            files.filter = TextEdit::default();
            files.filter.focused = true;
            files.refilter();
        }
        _ => return false,
    }
    true
}

fn tree(s: &State, t: Look, id: ThreadId) -> El {
    let files = s.explorer.files(id);
    let query = files.query();
    let mut style = TreeStyle::from_kit(t)
        .chevron_only_folders(true)
        .label(t.ty.text_small, t.c.text_base, t.c.text_base)
        .chevron(&icons::CHEVRON_DOWN)
        .hover(t.c.hover)
        .radius(t.radius.sm)
        .guides_on_hover(1.0);
    style.row_height = ROW;
    style.indent = 14.0;
    style.padding = 8.0;
    style.selected = t.c.layer_02;
    let (dim, dot) = (t.c.icon_faint, t.c.text_muted);
    let tree = Tree::new(
        move |s: &State| &s.explorer.files(id).tree,
        move |s: &mut State| &mut s.explorer.files_mut(id).tree,
        FileNode::label,
    )
    .name("Arquivos")
    .style(style)
    .scroll_bar(true)
    .row(move |node, _| {
        let item = TreeItem::new(node.name.clone()).highlight(query.clone());
        if node.dir { item } else { item.icon(&icons::FILE).icon_color(dim) }
    })
    .row_el(move |s: &State, node, _, line| {
        let line = line.help_when_truncated(node.path.clone());
        if s.explorer.files(id).has_change(node) {
            let mark = el().key("changed").size(6.0, 6.0).radius(3.0).fill(dot).label("Mudou nesta thread");
            line.child(row().grow(1.0)).child(mark)
        } else {
            line
        }
    })
    .open_on_click(true)
    .on_open(move |s: &mut State, path, _| open(s, id, path))
    .on_menu(move |s: &mut State, path, at, _| {
        s.explorer.menu = Some(Menu { thread: id, path: path.to_owned(), place: Place::Tree, at });
    })
    .build(s, t)
    .h_full();
    // Mounts again for each file, and brings its row into sight.
    let active = files.active.clone().unwrap_or_default();
    let reveal = el()
        .key(format!("reveal-{id:?}-{active}"))
        .absolute(0.0, 0.0)
        .size(0.0, 0.0)
        .a11y_hidden()
        .inert()
        .on_mount(move |_: &mut State, tx: &mut Tx| tx.scroll_into_view_in(TREE, active.clone()));
    col().w_full().h_full().px(4.0).py(4.0).child(tree).child(reveal)
}

fn note(t: Look, words: &str) -> El {
    text(words.to_owned()).font(t.ty.text_small).color(t.c.text_muted).w_full().px(12.0).py(12.0).wrap_anywhere()
}

fn failed(t: Look, id: ThreadId, error: &str) -> El {
    col().w_full().child(note(t, &format!("Não deu para listar os arquivos: {error}"))).child(
        Button::new("Tentar de novo")
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut State| opened(s, id))
            .build(t)
            .key("retry-files")
            .self_start()
            .ml(12.0),
    )
}

fn loading(t: Look) -> El {
    let bar = |(inset, w): (f32, f32)| {
        row().h(ROW).pl(12.0 + inset).center_y().child(
            Skeleton::new().size(w, 10.0).radius(t.radius.sm).color(t.c.layer_02).build(t),
        )
    };
    let bars = [(0.0, 60.0), (0.0, 84.0), (14.0, 72.0), (14.0, 96.0), (0.0, 52.0), (0.0, 78.0)];
    col().w_full().py(4.0).label("Listando os arquivos").children(bars.map(bar))
}
