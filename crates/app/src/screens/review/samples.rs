//! States of the review that take a few steps to reach, for snapshots. Each expects it open.

use overworld_core::engine::Event;
use overworld_core::model::{Delivery, FileDiff, ThreadId};
use rune::TextEdit;
use rune_kit::diff::{LineRange, LineRef, Side};

use super::handoff::{self, Action, Stage};
use crate::state::{Route, State};

fn here(s: &State) -> Option<ThreadId> {
    match s.route {
        Route::Thread(id) => Some(id),
        Route::Home | Route::NewThread => None,
    }
}

fn stage(s: &mut State, stage: Stage) {
    if let Some(id) = here(s) {
        s.review.of(id).handoff.stage = stage;
    }
}

pub fn loading(s: &mut State) {
    if let Some(id) = here(s) {
        s.review.of(id).changes = None;
    }
}

pub fn failed(s: &mut State) {
    loading(s);
    if let Some(id) = here(s) {
        s.review.of(id).error = Some("Não achei o commit 4f2c9e1 para comparar.".into());
    }
}

pub fn unchanged(s: &mut State) {
    if let Some(id) = here(s) {
        s.apply(Event::Diff { thread: id, files: Vec::new() });
    }
}

pub fn split(s: &mut State) {
    s.review.set_split(true);
}

/// A draft under a line of the second file.
pub fn comment(s: &mut State) {
    let Some(id) = here(s) else { return };
    s.review.comment(id, LineRange::line(1, LineRef::new(Side::New, 12)));
    s.review.write_first(id, "A validade devia vir da configuração, não de quem constrói.");
}

pub fn form(s: &mut State) {
    if let Some(id) = here(s) {
        handoff::open(s, id);
    }
}

pub fn conflict(s: &mut State) {
    form(s);
    if let Some(id) = here(s) {
        handoff::choose(s, id, Delivery::Merge);
    }
    let error = "Há conflito com a main em src/sessao.rs e Cargo.toml. O merge foi desfeito.";
    stage(s, Stage::Failed(Action::Deliver(Delivery::Merge), error.into()));
}

pub fn running(s: &mut State) {
    stage(s, Stage::Running(Action::Deliver(Delivery::PullRequest)));
}

pub fn request(s: &mut State) {
    form(s);
    if let Some(id) = here(s) {
        handoff::deliver(s, id);
    }
    s.pump();
}

pub fn merged(s: &mut State) {
    if let Some(id) = here(s) {
        handoff::choose(s, id, Delivery::Merge);
    }
    request(s);
}

pub fn diverged(s: &mut State) {
    let error = "A branch overworld/tela-de-login mudou nos dois PCs. Nada foi sobrescrito.";
    stage(s, Stage::Failed(Action::Push, error.into()));
}

/// As long as git gets when a hook speaks.
pub fn long_error(s: &mut State) {
    form(s);
    let files: String = (1..=30).map(|i| format!("\n  src/telas/conta/campo_{i:02}.rs: formatação")).collect();
    let error = format!("O hook de pre-commit recusou o commit:{files}");
    stage(s, Stage::Failed(Action::Deliver(Delivery::PullRequest), error));
}

/// Files without text, long paths, and more files than fit in the list.
pub fn many(s: &mut State) {
    let Some(id) = here(s) else { return };
    let file = |path: String, before: &str, after: &str, added, removed| FileDiff {
        path,
        before: before.into(),
        after: after.into(),
        added,
        removed,
    };
    let lock: String = (0..1_400).map(|i| format!("pacote {i}\n")).collect();
    let mut files = vec![
        file("assets/produto.webp".into(), "(arquivo binário, 212 KB)", "(arquivo binário, 96 KB)", 0, 0),
        file("fixtures/pedidos.json".into(), "", "(arquivo grande demais para mostrar, 4,2 MB)", 81_204, 0),
        file("Cargo.lock".into(), "", &lock, 1_400, 0),
        file("web/antigo.ts".into(), "export const antigo = true\n", "", 0, 1),
        file("web/.gitkeep".into(), "", "", 0, 0),
    ];
    for i in 1..=14 {
        let path = format!("crates/loja/src/telas/conta/enderecos/formulario/campo_{i:02}.rs");
        let after = format!("pub const ORDEM: u8 = {i};\n");
        files.push(file(path, "pub const ORDEM: u8 = 0;\n", &after, 1, 1));
    }
    s.apply(Event::Diff { thread: id, files });
}

pub fn file_list(s: &mut State) {
    s.review.files_open = true;
}

impl super::Ui {
    fn write_first(&mut self, thread: ThreadId, words: &str) {
        if let Some(edit) = self.of(thread).comments.newest() {
            *edit = TextEdit::new(words);
            edit.focused = true;
        }
    }
}
