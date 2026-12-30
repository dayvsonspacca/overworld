//! The agents Overworld can use: the list with how each one stands, and what the rest of the app
//! says when none of them can take a message.

use overworld_core::engine::{AgentStatus, Command, Event};
use overworld_core::model::{Model, Provider, ThreadState};
use rune::{El, TextStyle, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Progress};

use crate::components::{ruled, state_mark, to_do};
use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui {
    /// The browser has the sign-in, and the engine has not said how it went.
    signing_in: Option<Provider>,
}

pub fn on_event(s: &mut State, event: &Event) {
    let answered = match event {
        Event::Agent { provider, .. } | Event::Error { command: Some(Command::SignIn(provider)), .. } => provider,
        _ => return,
    };
    if s.connections.signing_in == Some(*answered) {
        s.connections.signing_in = None;
    }
}

/// Where a connection stands, for the user.
#[derive(Debug, PartialEq)]
enum Link<'a> {
    Unknown,
    Downloading(u8),
    SignedOut,
    SigningIn,
    Ready,
    Unavailable(&'a str),
}

fn link(s: &State, provider: Provider) -> Link<'_> {
    if s.connections.signing_in == Some(provider) {
        return Link::SigningIn;
    }
    match s.agents.get(&provider) {
        None => Link::Unknown,
        Some(AgentStatus::Downloading { percent }) => Link::Downloading(*percent),
        Some(AgentStatus::SignedOut) => Link::SignedOut,
        Some(AgentStatus::Ready) => Link::Ready,
        Some(AgentStatus::Unavailable(reason)) => Link::Unavailable(reason),
    }
}

/// Whether some agent can take a message.
pub fn connected(s: &State) -> bool {
    Provider::ALL.iter().any(|p| link(s, *p) == Link::Ready)
}

/// Whether a message can be written, as far as the interface knows.
pub fn usable(s: &State) -> bool {
    s.agents.is_empty() || s.agents.values().any(|status| *status == AgentStatus::Ready)
}

/// The connection that keeps the user from working, when no other one replaces it.
fn missing(s: &State) -> Option<(Provider, Link<'_>)> {
    if connected(s) {
        return None;
    }
    Provider::ALL.iter().map(|p| (*p, link(s, *p))).find(|(_, link)| *link != Link::Unknown)
}

/// Whether a connection waits for the user to do something about it.
pub fn waits_for_user(s: &State) -> bool {
    matches!(missing(s), Some((_, Link::SignedOut | Link::Unavailable(_))))
}

/// The next step to have the agent: the sign-in in the browser, or another look when it is not
/// even running.
fn connect(s: &mut State, provider: Provider) {
    if matches!(link(s, provider), Link::Unavailable(_)) {
        s.agents.remove(&provider);
        s.send(Command::CheckAgent(provider));
        return;
    }
    s.connections.signing_in = Some(provider);
    s.send(Command::SignIn(provider));
}

/// Every agent there is to connect to, one per line.
pub fn list(s: &State, t: Look) -> El {
    ruled(t, Provider::ALL.iter().map(|provider| line(s, t, *provider))).key("connections")
}

fn line(s: &State, t: Look, provider: Provider) -> El {
    let link = link(s, provider);
    let (status, ink, action) = match &link {
        Link::Unknown => ("Checking".to_owned(), t.c.text_muted, None),
        Link::Downloading(percent) => {
            (format!("Downloading, {percent}%. This happens only once."), t.c.text_muted, None)
        }
        Link::SignedOut => ("Not connected".to_owned(), t.c.text_muted, Some(("Connect", true))),
        Link::SigningIn => ("Finish signing in in the browser".to_owned(), t.c.text_muted, Some(("Open again", false))),
        Link::Ready => ("Connected".to_owned(), t.done, None),
        Link::Unavailable(reason) => (sentence(reason), t.failed, Some(("Try again", true))),
    };
    let button = action.map(|(label, main)| {
        Button::new(label)
            .variant(if main { ButtonVariant::Contrast } else { ButtonVariant::Neutral })
            .on_press(move |s: &mut State| connect(s, provider))
            .build(t)
            .key(label)
    });
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(provider.name()).font(t.ty.ui_medium).color(t.c.text_base))
        .child(text(status).font(tabular(t.ty.small)).color(ink).w_full().wrap());
    let mut line = col().key(provider.name()).w_full().px(16.0).py(12.0).gap(10.0).child(
        row().w_full().min_h(40.0).gap(12.0).center_y().child(words).children(button),
    );
    if let Link::Downloading(percent) = link {
        line = line.child(
            Progress::new(Some(f32::from(percent) / 100.0))
                .height(4.0)
                .color(t.working)
                .track_color(t.c.layer_02)
                .build(t)
                .label(format!("{} download", provider.name())),
        );
    }
    line
}

/// What is missing to work, in one line for the sidebar's footer. A press deals with it.
pub fn footer(s: &State, t: Look) -> Option<El> {
    let (provider, link) = missing(s)?;
    let (label, help, color) = match link {
        Link::Unknown | Link::Ready => return None,
        Link::Downloading(percent) => {
            let label = format!("Downloading the agent, {percent}%");
            return Some(text(label).font(tabular(t.ty.small)).color(t.c.text_faint));
        }
        Link::SignedOut => ("Connect an agent", "Opens the sign-in in the browser".to_owned(), t.turn_text),
        Link::SigningIn => ("Finish signing in in the browser", "Open the browser again".to_owned(), t.working),
        Link::Unavailable(reason) => ("Agent unavailable, try again", sentence(reason), t.failed),
    };
    Some(
        row()
            .key("connection")
            .role("button")
            .h(28.0)
            .px(8.0)
            .ml(-8.0)
            .center_y()
            .radius(t.radius.md)
            .hover(t.c.hover)
            .focusable(true)
            .focus_ring(2.0, 0.0, t.c.border_focus)
            .help(help)
            .on_press(move |s: &mut State, _: &mut Tx| connect(s, provider))
            .child(text(label).font(t.ty.small_medium).color(color)),
    )
}

/// Why no message can be sent yet, and what to do about it. Goes under the composer.
pub fn obstacle(s: &State, t: Look) -> Option<El> {
    let (provider, link) = missing(s)?;
    let working = || state_mark(t, &ThreadState::Working);
    let (mark, message, label) = match link {
        Link::Unknown | Link::Ready => return None,
        Link::Downloading(percent) => {
            (working(), format!("Downloading the agent, {percent}%. You can already write the message."), None)
        }
        Link::SignedOut => (to_do(t), "Connect an agent to create the thread.".to_owned(), Some("Connect")),
        Link::SigningIn => (working(), "Finish signing in in the browser.".to_owned(), Some("Open again")),
        Link::Unavailable(reason) => (
            state_mark(t, &ThreadState::Failed(String::new())),
            format!("The agent is unavailable. {}", sentence(reason)),
            Some("Try again"),
        ),
    };
    let button = label.map(|label| {
        Button::new(label)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut State| connect(s, provider))
            .build(t)
            .key("obstacle-action")
    });
    Some(
        row()
            .key("obstacle")
            .w_full()
            .px(12.0)
            .gap(12.0)
            .items_start()
            .child(row().h(28.0).center_y().child(mark))
            .child(
                text(message).font(tabular(t.ty.ui)).color(t.c.text_muted).grow(1.0).min_w(0.0).my(4.0).wrap(),
            )
            .children(button),
    )
}

/// How to call the model `id`: by its name when the agent said it.
pub fn model_label<'a>(models: &'a [Model], id: &'a str) -> &'a str {
    model_name(models.iter().find(|model| model.id == id).map_or(id, |model| &model.name))
}

/// A model's name without its maker's, which is the same for all of them.
pub fn model_name(full: &str) -> &str {
    let bare = Provider::ALL.iter().find_map(|p| full.strip_prefix(p.name())?.strip_prefix(' '));
    bare.unwrap_or(full)
}

/// Digits of one width, so a percentage that grows does not shake its line.
fn tabular(style: TextStyle) -> TextStyle {
    TextStyle { features: "'tnum' 1", ..style }
}

/// `reason` with a capital letter.
fn sentence(reason: &str) -> String {
    let mut chars = reason.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    const ONLY: Provider = Provider::ALL[0];

    #[test]
    fn the_sign_in_waits_for_the_browser_until_the_engine_answers() {
        let mut s = demo::state();
        s.agents.insert(ONLY, AgentStatus::SignedOut);
        assert!(!usable(&s) && waits_for_user(&s));
        connect(&mut s, ONLY);
        assert_eq!(link(&s, ONLY), Link::SigningIn);
        s.pump();
        assert_eq!(link(&s, ONLY), Link::Ready);
    }

    #[test]
    fn trying_again_does_not_claim_the_browser_opened() {
        let mut s = demo::state();
        s.agents.insert(ONLY, AgentStatus::Unavailable("no internet".into()));
        connect(&mut s, ONLY);
        assert_eq!(link(&s, ONLY), Link::Unknown, "looking again");
        s.pump();
        assert_eq!(link(&s, ONLY), Link::Ready);
    }

    #[test]
    fn models_go_without_the_name_of_their_maker() {
        assert_eq!(model_name(&format!("{} Opus 5.6", ONLY.name())), "Opus 5.6");
        assert_eq!(model_name("Default (recommended)"), "Default (recommended)");
        assert_eq!(model_name(&format!("{}tte 1", ONLY.name())), format!("{}tte 1", ONLY.name()));
    }
}
