//! First use: Claude's download and sign-in, and the first project. Claude's status outside this
//! screen lives here too: the sidebar's footer and the note under the composer.

use overworld_core::engine::{AgentStatus, Command, Event};
use overworld_core::model::ThreadState;
use rune::{Cursor, Cx, El, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Progress};

use super::new_thread;
use crate::components::{page, state_mark};
use crate::desktop;
use crate::state::State;
use crate::theme::Look;

const STEPS: f32 = 560.0;

#[derive(Default)]
pub struct Ui {
    /// The browser has the sign-in, and the engine has not said how it went.
    signing_in: bool,
}

pub fn on_event(s: &mut State, event: &Event) {
    if matches!(event, Event::Agent(_) | Event::Error { command: Some(Command::SignIn), .. }) {
        s.first_use.signing_in = false;
    }
}

/// Where Claude stands, for the user.
enum Claude<'a> {
    Unknown,
    Downloading(u8),
    SignedOut,
    SigningIn,
    Ready,
    Unavailable(&'a str),
}

fn claude(s: &State) -> Claude<'_> {
    match &s.agent {
        _ if s.first_use.signing_in => Claude::SigningIn,
        None => Claude::Unknown,
        Some(AgentStatus::Downloading { percent }) => Claude::Downloading(*percent),
        Some(AgentStatus::SignedOut) => Claude::SignedOut,
        Some(AgentStatus::Ready) => Claude::Ready,
        Some(AgentStatus::Unavailable(reason)) => Claude::Unavailable(reason),
    }
}

/// Whether Claude can take a message, as far as the interface knows.
pub fn claude_ready(s: &State) -> bool {
    matches!(s.agent, None | Some(AgentStatus::Ready))
}

/// Whether the app still lacks something it cannot work without.
pub fn needed(s: &State) -> bool {
    s.loaded && s.projects.is_empty()
}

/// The next step to have Claude: the sign-in in the browser, or another look when it is not even
/// running.
fn sign_in(s: &mut State, _: &mut Tx) {
    if matches!(claude(s), Claude::Unavailable(_)) {
        s.agent = None;
        s.send(Command::CheckAgent);
        return;
    }
    s.first_use.signing_in = true;
    s.send(Command::SignIn);
}

pub fn view(s: &State, t: Look, cx: &mut Cx<State>, _: &mut Vec<El>) -> El {
    let top = row()
        .w_full()
        .h(48.0)
        .pl(16.0)
        .pr(10.0)
        .center_y()
        .justify_between()
        .child(text("Overworld").font(t.ty.ui_medium).color(t.c.text_base))
        .child(
            Button::new("Quit")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .help("Quit Overworld (Ctrl+Q)")
                .on_press(desktop::request_quit)
                .build(t)
                .key("quit"),
        );
    let intro = col()
        .w_full()
        .gap(8.0)
        .child(text("Set up Overworld").role("heading").font(t.title).color(t.c.text_base))
        .child(
            text("You talk to Claude in threads, and each one works on its own copy of your code.")
                .font(t.ty.body)
                .color(t.c.text_muted)
                .w_full()
                .wrap(),
        );
    let steps = col().w_full().gap(28.0).child(claude_step(s, t)).child(project_step(s, t));
    let body = col().w_full().max_w(STEPS).gap(36.0).child(intro).child(steps);
    col()
        .key("first-use")
        .w_full()
        .h_full()
        .fill(t.c.bg_base)
        .child(top)
        .child(col().w_full().grow(1.0).min_h(0.0).child(page(cx, "steps", col().items_center().child(body))))
}

fn claude_step(s: &State, t: Look) -> El {
    match claude(s) {
        Claude::Unknown => step(t, state_mark(t, &ThreadState::Working), "Looking for Claude", "", None),
        Claude::Downloading(percent) => step(
            t,
            state_mark(t, &ThreadState::Working),
            "Downloading Claude",
            "This happens only once. Meanwhile, you can choose the project.",
            Some(text(format!("{percent}%")).font(tabular(t.ty.ui)).color(t.c.text_muted)),
        )
        .child(
            row().w_full().pl(28.0).child(
                Progress::new(Some(f32::from(percent) / 100.0))
                    .height(4.0)
                    .color(t.working)
                    .track_color(t.c.layer_02)
                    .build(t)
                    .label("Claude download"),
            ),
        ),
        Claude::SignedOut => step(
            t,
            to_do(t),
            "Sign in to Claude",
            "Anthropic\u{2019}s official sign-in, in your browser. Overworld never sees your password.",
            Some(action(t, "Sign in to Claude", true, sign_in)),
        ),
        Claude::SigningIn => step(
            t,
            state_mark(t, &ThreadState::Working),
            "Finish signing in in the browser",
            "This screen moves on by itself when you are done.",
            Some(action(t, "Open again", false, sign_in)),
        ),
        Claude::Ready => step(t, state_mark(t, &ThreadState::Finished), "Claude connected", "", None),
        Claude::Unavailable(reason) => step(
            t,
            state_mark(t, &ThreadState::Failed(String::new())),
            "Claude is unavailable",
            &sentence(reason),
            Some(action(t, "Try again", true, sign_in)),
        ),
    }
}

fn project_step(s: &State, t: Look) -> El {
    if let Some(path) = new_thread::adding(s) {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        return step(t, state_mark(t, &ThreadState::Working), &format!("Opening {name}"), "", None);
    }
    // One main button at a time: Claude's comes first when it waits for the user.
    let main = !matches!(claude(s), Claude::SignedOut | Claude::Unavailable(_));
    step(
        t,
        to_do(t),
        "Choose your first project",
        "A folder with a Git repository.",
        Some(action(t, "Add project", main, new_thread::add_project)),
    )
    .children(new_thread::add_problem(s, t))
}

/// One thing to have ready: its sign, what it is, and what to do about it.
fn step(t: Look, mark: El, title: &str, about: &str, side: Option<El>) -> El {
    let mut what = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title.to_owned()).font(t.ty.body_medium).color(t.c.text_base).w_full().wrap());
    if !about.is_empty() {
        what = what.child(text(about.to_owned()).font(t.ty.ui).color(t.c.text_muted).w_full().wrap());
    }
    col().w_full().gap(12.0).child(
        row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(row().h(24.0).center_y().child(mark))
            .child(what)
            .children(side.map(|side| row().ml(12.0).my(-4.0).min_h(32.0).center_y().child(side))),
    )
}

/// The sign of what waits for the user.
fn to_do(t: Look) -> El {
    row().size(16.0, 16.0).center().label("Needs you").child(el().size(14.0, 14.0).radius(7.0).border(2.0, t.turn))
}

fn action(t: Look, label: &'static str, main: bool, f: fn(&mut State, &mut Tx)) -> El {
    Button::new(label)
        .variant(if main { ButtonVariant::Contrast } else { ButtonVariant::Neutral })
        .on_press(f)
        .build(t)
        .key(label)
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

/// Claude's status in one line, for the sidebar's footer. A press deals with what is missing.
pub fn agent_line(s: &State, t: Look) -> El {
    let quiet = |label: String| text(label).font(tabular(t.ty.small)).color(t.c.text_faint);
    let waits = |label: &'static str, help: &str, color| {
        row()
            .key("claude")
            .role("button")
            .h(28.0)
            .px(8.0)
            .ml(-8.0)
            .center_y()
            .radius(t.radius.md)
            .hover(t.c.hover)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2.0, 0.0, t.c.border_focus)
            .help(help.to_owned())
            .on_press(sign_in)
            .child(text(label).font(t.ty.small_medium).color(color))
    };
    match claude(s) {
        Claude::Unknown => quiet("Looking for Claude".into()),
        Claude::Downloading(percent) => quiet(format!("Downloading Claude, {percent}%")),
        Claude::SignedOut => waits("Sign in to Claude", "Anthropic\u{2019}s official sign-in, in the browser", t.turn_text),
        Claude::SigningIn => waits("Finish signing in in the browser", "Open the browser again", t.working),
        Claude::Ready => quiet("Claude connected".into()),
        Claude::Unavailable(reason) => {
            waits("Claude unavailable, try again", &sentence(reason), t.failed)
        }
    }
}

/// Why Claude cannot take a message yet, and what to do about it. Goes under the composer.
pub fn obstacle(s: &State, t: Look) -> Option<El> {
    let (mark, message, label) = match claude(s) {
        Claude::Unknown | Claude::Ready => return None,
        Claude::Downloading(percent) => (
            state_mark(t, &ThreadState::Working),
            format!("Downloading Claude, {percent}%. You can already write the message."),
            None,
        ),
        Claude::SignedOut => {
            (to_do(t), "Sign in to Claude to create the thread.".to_owned(), Some("Sign in to Claude"))
        }
        Claude::SigningIn => {
            (state_mark(t, &ThreadState::Working), "Finish signing in in the browser.".to_owned(), Some("Open again"))
        }
        Claude::Unavailable(reason) => (
            state_mark(t, &ThreadState::Failed(String::new())),
            format!("Claude is unavailable. {}", sentence(reason)),
            Some("Try again"),
        ),
    };
    let button = label.map(|label| {
        Button::new(label).control_size(ControlSize::Small).on_press(sign_in).build(t).key("obstacle-action")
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
                text(message)
                    .font(tabular(t.ty.ui))
                    .color(t.c.text_muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .my(4.0)
                    .wrap(),
            )
            .children(button),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn only_a_project_is_needed_to_leave_the_first_use() {
        let mut s = demo::loading_state();
        assert!(!needed(&s), "nothing is known before the engine answers");
        s.apply(Event::Projects(Vec::new()));
        assert!(needed(&s));
        let mut s = demo::state();
        s.apply(Event::Agent(AgentStatus::SignedOut));
        assert!(!needed(&s));
    }

    #[test]
    fn the_sign_in_waits_for_the_browser_until_the_engine_answers() {
        let mut s = demo::state();
        s.agent = Some(AgentStatus::SignedOut);
        assert!(!claude_ready(&s));
        sign_in(&mut s, &mut Tx::default());
        assert!(matches!(claude(&s), Claude::SigningIn));
        s.pump();
        assert!(matches!(claude(&s), Claude::Ready));
    }

    #[test]
    fn trying_again_does_not_claim_the_browser_opened() {
        let mut s = demo::state();
        s.agent = Some(AgentStatus::Unavailable("no internet".into()));
        sign_in(&mut s, &mut Tx::default());
        assert!(matches!(claude(&s), Claude::Unknown), "looking again");
        s.pump();
        assert!(matches!(claude(&s), Claude::Ready));
    }
}
