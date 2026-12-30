//! Pieces shared by several screens. Whatever only one screen uses stays with it.

mod buttons;
mod code;
mod layout;
mod marks;

pub use buttons::{icon_button, icon_toggle, turn_button};
pub use code::syntax;
pub use layout::{page, problem, ruled};
pub use marks::{diff_stat, project_mark, state_label, state_mark, to_do};
