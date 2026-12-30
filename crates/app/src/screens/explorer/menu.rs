//! The menu of a row of the tree and of a tab.

use overworld_core::model::ThreadId;
use rune::{El, PointerPress, Tx};
use rune_kit::{MenuItem, context_menu};

use super::{close, root};
use crate::state::State;
use crate::theme::Look;

pub struct Menu {
    pub thread: ThreadId,
    pub path: String,
    pub place: Place,
    pub at: PointerPress,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Tree,
    Tab,
}

/// `body` with the menu it opened, if any.
pub fn around(s: &State, t: Look, body: El, layer: &mut Vec<El>) -> El {
    let open = s.explorer.menu.as_ref();
    let mut menu = context_menu("explorer-menu", body, open.map(|m| m.at)).on_close(|s: &mut State| s.explorer.menu = None);
    if let Some(Menu { thread, path, place, .. }) = open {
        let id = *thread;
        let whole = s.thread(id).and_then(|x| root(s, x)).map(|r| r.join(path).display().to_string());
        let copy = |label: &str, words: String| {
            MenuItem::new(label).on_select_tx(move |s: &mut State, tx: &mut Tx| {
                tx.copy(&words);
                s.explorer.menu = None;
            })
        };
        if let Some(whole) = whole {
            menu = menu.item(copy("Copiar caminho", whole));
        }
        menu = menu.item(copy("Copiar caminho relativo", path.clone()));
        if *place == Place::Tab {
            let (this, kept) = (path.clone(), path.clone());
            let alone = s.explorer.files(id).tabs.len() < 2;
            menu = menu
                .separator()
                .item(MenuItem::new("Fechar").shortcut("Ctrl+W").on_select(move |s: &mut State| {
                    close(s, id, &this);
                    s.explorer.menu = None;
                }))
                .item(MenuItem::new("Fechar as outras").disabled(alone).on_select(move |s: &mut State| {
                    s.explorer.files_mut(id).close_others(&kept);
                    super::load(s, id);
                    s.explorer.menu = None;
                }));
        }
    }
    menu.build(t, layer).w_full().h_full()
}
