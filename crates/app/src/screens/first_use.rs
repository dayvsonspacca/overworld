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
    if matches!(event, Event::Agent(_) | Event::Error(_)) {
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

/// Opens the sign-in. It is also how to try again when Claude is unavailable: the engine has to
/// get Claude running before it can sign in.
fn sign_in(s: &mut State, _: &mut Tx) {
    s.first_use.signing_in = matches!(claude(s), Claude::SignedOut | Claude::SigningIn);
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
            Button::new("Sair")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .help("Sair do Overworld (Ctrl+Q)")
                .on_press(desktop::request_quit)
                .build(t)
                .key("quit"),
        );
    let intro = col()
        .w_full()
        .gap(8.0)
        .child(text("Prepare o Overworld").role("heading").font(t.title).color(t.c.text_base))
        .child(
            text("Você conversa com o Claude em threads, e cada uma trabalha em uma cópia separada do seu código.")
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
        Claude::Unknown => step(t, state_mark(t, &ThreadState::Working), "Procurando o Claude", "", None),
        Claude::Downloading(percent) => step(
            t,
            state_mark(t, &ThreadState::Working),
            "Baixando o Claude",
            "Só acontece uma vez. Enquanto isso, você já pode escolher o projeto.",
            Some(text(format!("{percent}%")).font(tabular(t.ty.ui)).color(t.c.text_muted)),
        )
        .child(
            row().w_full().pl(28.0).child(
                Progress::new(Some(f32::from(percent) / 100.0))
                    .height(4.0)
                    .color(t.working)
                    .track_color(t.c.layer_02)
                    .build(t)
                    .label("Download do Claude"),
            ),
        ),
        Claude::SignedOut => step(
            t,
            to_do(t),
            "Entre no Claude",
            "O login é o oficial da Anthropic, no navegador. O Overworld não vê a sua senha.",
            Some(action(t, "Entrar no Claude", true, sign_in)),
        ),
        Claude::SigningIn => step(
            t,
            state_mark(t, &ThreadState::Working),
            "Conclua o login no navegador",
            "Quando terminar, esta tela continua sozinha.",
            Some(action(t, "Abrir de novo", false, sign_in)),
        ),
        Claude::Ready => step(t, state_mark(t, &ThreadState::Finished), "Claude conectado", "", None),
        Claude::Unavailable(reason) => step(
            t,
            state_mark(t, &ThreadState::Failed(String::new())),
            "O Claude não está disponível",
            &sentence(reason),
            Some(action(t, "Tentar de novo", true, sign_in)),
        ),
    }
}

fn project_step(s: &State, t: Look) -> El {
    if let Some(path) = new_thread::adding(s) {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        return step(t, state_mark(t, &ThreadState::Working), &format!("Abrindo {name}"), "", None);
    }
    // One main button at a time: Claude's comes first when it waits for the user.
    let main = !matches!(claude(s), Claude::SignedOut | Claude::Unavailable(_));
    step(
        t,
        to_do(t),
        "Escolha o primeiro projeto",
        "Uma pasta com repositório git.",
        Some(action(t, "Adicionar projeto", main, new_thread::add_project)),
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
    row().size(16.0, 16.0).center().label("Falta você").child(el().size(14.0, 14.0).radius(7.0).border(2.0, t.turn))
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
        Claude::Unknown => quiet("Procurando o Claude".into()),
        Claude::Downloading(percent) => quiet(format!("Baixando o Claude, {percent}%")),
        Claude::SignedOut => waits("Entrar no Claude", "Login oficial da Anthropic, no navegador", t.turn_text),
        Claude::SigningIn => waits("Conclua o login no navegador", "Abrir o navegador de novo", t.working),
        Claude::Ready => quiet("Claude conectado".into()),
        Claude::Unavailable(reason) => {
            waits("Claude indisponível, tentar de novo", &sentence(reason), t.failed)
        }
    }
}

/// Why Claude cannot take a message yet, and what to do about it. Goes under the composer.
pub fn obstacle(s: &State, t: Look) -> Option<El> {
    let (mark, message, label) = match claude(s) {
        Claude::Unknown | Claude::Ready => return None,
        Claude::Downloading(percent) => (
            state_mark(t, &ThreadState::Working),
            format!("Baixando o Claude, {percent}%. Você já pode escrever a mensagem."),
            None,
        ),
        Claude::SignedOut => {
            (to_do(t), "Falta entrar no Claude para criar a thread.".to_owned(), Some("Entrar no Claude"))
        }
        Claude::SigningIn => {
            (state_mark(t, &ThreadState::Working), "Conclua o login no navegador.".to_owned(), Some("Abrir de novo"))
        }
        Claude::Unavailable(reason) => (
            state_mark(t, &ThreadState::Failed(String::new())),
            format!("O Claude não está disponível. {}", sentence(reason)),
            Some("Tentar de novo"),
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
        s.agent = Some(AgentStatus::Unavailable("sem internet".into()));
        sign_in(&mut s, &mut Tx::default());
        assert!(matches!(claude(&s), Claude::Unavailable("sem internet")));
    }
}
