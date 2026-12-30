//! What the app does outside its window: tray, notifications, single instance and quitting.

use rune::Tx;

use crate::state::State;

pub fn request_quit(_: &mut State, tx: &mut Tx) {
    tx.quit();
}
