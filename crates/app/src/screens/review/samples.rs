//! States of the review that take a few steps to reach, for snapshots. Each expects it open.

use overworld_core::engine::{Event, HandoffError, HandoffErrorKind};
use overworld_core::model::{Delivery, FileDiff, ThreadId};
use rune::TextEdit;
use rune_kit::diff::{LineRange, LineRef, Side};

use super::handoff::{self, Action, Stage};
use crate::state::{Route, State};

fn here(s: &State) -> Option<ThreadId> {
    match s.route {
        Route::Thread(id) => Some(id),
        Route::Home | Route::NewThread | Route::Settings | Route::Library => None,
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
        s.review.of(id).error = Some("Could not find commit 4f2c9e1 to compare with.".into());
    }
}

pub fn unchanged(s: &mut State) {
    if let Some(id) = here(s) {
        s.apply(Event::Diff { thread: id, result: Ok(Vec::new()) });
    }
}

pub fn split(s: &mut State) {
    s.review.set_split(true);
}

/// A draft under a line of the second file.
pub fn comment(s: &mut State) {
    let Some(id) = here(s) else { return };
    s.review.comment(id, LineRange::line(1, LineRef::new(Side::New, 12)));
    s.review.write_first(id, "The lifetime should come from the settings, not from the caller.");
}

pub fn form(s: &mut State) {
    if let Some(id) = here(s) {
        handoff::open(s, id);
    }
}

fn stopped(action: Action, kind: HandoffErrorKind, message: &str) -> Stage {
    Stage::Failed(action, HandoffError { kind, message: message.into() })
}

pub fn conflict(s: &mut State) {
    form(s);
    if let Some(id) = here(s) {
        handoff::choose(s, id, Delivery::Merge);
    }
    let error = "Conflict with main in src/session.rs and Cargo.toml. The merge was undone.";
    stage(s, stopped(Action::Deliver(Delivery::Merge), HandoffErrorKind::Conflict, error));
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
    let error = "The branch overworld/login-screen changed on both computers. Nothing was overwritten.";
    stage(s, stopped(Action::Push, HandoffErrorKind::Diverged, error));
}

/// As long as git gets when a hook speaks.
pub fn long_error(s: &mut State) {
    form(s);
    let files: String = (1..=30).map(|i| format!("\n  src/screens/account/field_{i:02}.rs: formatting")).collect();
    let error = format!("The pre-commit hook refused the commit:{files}");
    stage(s, stopped(Action::Deliver(Delivery::PullRequest), HandoffErrorKind::Other, &error));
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
    let lock: String = (0..1_400).map(|i| format!("package {i}\n")).collect();
    let mut files = vec![
        file("assets/product.webp".into(), "(binary file, 212 KB)", "(binary file, 96 KB)", 0, 0),
        file("fixtures/orders.json".into(), "", "(file too large to show, 4.2 MB)", 81_204, 0),
        file("Cargo.lock".into(), "", &lock, 1_400, 0),
        file("web/legacy.ts".into(), "export const legacy = true\n", "", 0, 1),
        file("web/.gitkeep".into(), "", "", 0, 0),
    ];
    for i in 1..=14 {
        let path = format!("crates/shop/src/screens/account/addresses/form/field_{i:02}.rs");
        let after = format!("pub const ORDER: u8 = {i};\n");
        files.push(file(path, "pub const ORDER: u8 = 0;\n", &after, 1, 1));
    }
    s.apply(Event::Diff { thread: id, result: Ok(files) });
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
