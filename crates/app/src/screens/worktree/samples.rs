//! Steps of the cleaning, for snapshots. Each expects its tool open.

use overworld_core::engine::Event;

use super::Listing;
use super::cleaning::{Running, ask, candidates, delete_asked, failed, select_candidates};
use crate::state::State;

pub fn selected(s: &mut State) {
    select_candidates(s);
}

pub fn asking(s: &mut State) {
    select_candidates(s);
    let paths = candidates(s).iter().map(|w| w.worktree.path.clone()).collect();
    ask(s, paths);
    s.pump();
}

/// The confirmation, before the new list.
pub fn checking(s: &mut State) {
    asking(s);
    s.worktree.cleaning.checking = true;
}

/// Deleting, before the answer.
pub fn running(s: &mut State) {
    select_candidates(s);
    let paths = candidates(s).iter().map(|w| w.worktree.path.clone()).collect();
    s.worktree.cleaning.running = Some(Running { paths, bytes: 0, answers: 1 });
}

pub fn done(s: &mut State) {
    asking(s);
    delete_asked(s);
    s.pump();
}

pub fn refused(s: &mut State) {
    running(s);
    failed(&mut s.worktree.cleaning, "The worktree old-test is locked. Unlock it in the terminal before deleting.");
}

pub fn loading(s: &mut State) {
    s.worktree.listing = Listing::Loading;
}

pub fn none(s: &mut State) {
    s.apply(Event::Worktrees { worktrees: Vec::new(), unreadable: Vec::new() });
}
