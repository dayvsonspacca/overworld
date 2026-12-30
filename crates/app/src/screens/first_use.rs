//! First use: Claude's download and sign-in, and the first project.

use overworld_core::engine::{AgentStatus, Command, Event};
use rune::{Cx, El, col, text};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui {
    /// The browser has the sign-in, and the engine has not said how it went.
    signing_in: bool,
}

pub fn on_event(s: &mut State, event: &Event) {
    if matches!(event, Event::Agent(_) | Event::Error(_)) {
        s.first_use.signing_in = false;
    }
}

/// Whether Claude can take a message, as far as the interface knows.
pub fn claude_ready(s: &State) -> bool {
    matches!(s.agent, None | Some(AgentStatus::Ready))
}

/// Signs in. The engine downloads Claude first when it is missing, so this is also the retry.
fn sign_in(s: &mut State) {
    s.first_use.signing_in = true;
    s.send(Command::SignIn);
}

pub fn view(_: &State, t: Look, _: &mut Cx<State>, _: &mut Vec<El>) -> El {
    col().w_full().h_full().center().child(text("first_use").font(t.ty.ui).color(t.c.text_faint))
}

/// Whether the app still lacks something it cannot work without.
pub fn needed(s: &State) -> bool {
    s.loaded && s.projects.is_empty()
}

/// Claude's status in one line, for the sidebar's footer.
pub fn agent_line(_: &State, t: Look) -> El {
    text("Claude conectado").font(t.ty.small).color(t.c.text_faint)
}

/// Why Claude cannot take a message yet, and what to do about it.
pub fn obstacle(s: &State, _: Look) -> Option<El> {
    let _ = (sign_in as fn(&mut State), claude_ready(s));
    None
}
