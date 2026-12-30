//! The open files, one tab each.

use overworld_core::model::ThreadId;
use rune::{Cx, El, row};
use rune_kit::shell::{TabItem, TabOrientation, TabOverflow, TabReorder, TabStrip};

use super::menu::{Menu, Place};
use super::{STRIP, close, load};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

const STRIP_KEY: &str = "explorer-tabs";

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, id: ThreadId) -> El {
    let files = s.explorer.files(id);
    let bar = row()
        .w_full()
        .h(STRIP)
        .px(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted);
    if files.tabs.is_empty() {
        return bar;
    }
    let items = files.tabs.iter().map(|tab| {
        let path = tab.path.clone();
        let title = files.title(&path);
        TabItem::new(path.clone(), title.clone())
            .icon(&icons::FILE)
            .help(path.clone())
            .close_label(format!("Fechar {title}"))
            .on_secondary_press(move |s: &mut State, at, _| {
                s.explorer.menu = Some(Menu { thread: id, path: path.clone(), place: Place::Tab, at });
            })
    });
    let strip = TabStrip::new(STRIP_KEY, TabOrientation::Horizontal)
        .tabs(items)
        .active(files.active.as_deref())
        .viewport_width(cx.layout_size(STRIP_KEY).map(|size| size[0]))
        .overflow(TabOverflow::Scroll { fade_width: 20.0 })
        .tab_min_width(72.0)
        .tab_max_width(200.0)
        .row_height(28.0)
        .title_font(t.ty.text_small)
        .overflow_chevrons(false)
        .scroll_x_wheel(true)
        .gap(2.0)
        .close_icon(&icons::CLOSE)
        .drag_state(&files.strip, move |s: &mut State| &mut s.explorer.files_mut(id).strip)
        .on_select(move |s: &mut State, path, _| {
            s.explorer.files_mut(id).show(path);
            load(s, id);
        })
        .on_close(move |s: &mut State, path, _| close(s, id, path))
        .on_reorder(move |s: &mut State, moved: TabReorder, _| {
            let tabs = &mut s.explorer.files_mut(id).tabs;
            if moved.from < tabs.len() && moved.to < tabs.len() {
                let tab = tabs.remove(moved.from);
                tabs.insert(moved.to, tab);
            }
        })
        .build(t);
    bar.child(strip)
}
