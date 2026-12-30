//! States of the page for scenes.

use overworld_core::engine::Event;
use overworld_core::skill::SkillId;
use rune::Tx;

use super::remove::{self, Next};
use super::{editor, history, leave};
use crate::state::State;

pub fn opened(s: &mut State) {
    super::open(s, &mut Tx::default());
}

pub fn empty(s: &mut State) {
    s.apply(Event::Skills(Vec::new()));
    opened(s);
}

fn first(s: &State) -> Option<SkillId> {
    s.library.skills.first().map(|skill| skill.id)
}

pub fn changed(s: &mut State) {
    opened(s);
    if let Some(draft) = &mut s.library.draft {
        draft.name = rune::TextEdit::new("Release Notes");
    }
    editor::add(s, ["/home/ana/Templates/changelog.md".into()].into_iter());
}

pub fn discarding(s: &mut State) {
    changed(s);
    leave(s, Next::New);
}

pub fn new(s: &mut State) {
    opened(s);
    leave(s, Next::New);
}

pub fn versions(s: &mut State) {
    opened(s);
    if let Some(id) = first(s) {
        history::open(s, id);
        s.pump();
    }
}

pub fn deleting(s: &mut State) {
    opened(s);
    s.library.asking = first(s).map(remove::Asking::Delete);
}

pub fn imported(s: &mut State) {
    opened(s);
    remove::go(s, Next::Import("/home/ana/Downloads/pdf-forms".into()));
    s.pump();
}

pub fn refused(s: &mut State) {
    opened(s);
    remove::go(s, Next::Import("/home/ana/Downloads".into()));
    s.pump();
}
