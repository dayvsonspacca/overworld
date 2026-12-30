//! First use: an agent to work with and the first project.

use overworld_core::model::ThreadState;
use rune::{Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::{connections, new_thread};
use crate::components::{page, state_mark, to_do};
use crate::desktop;
use crate::state::State;
use crate::theme::Look;

const STEPS: f32 = 560.0;

/// Whether the app still lacks something it cannot work without.
pub fn needed(s: &State) -> bool {
    s.loaded && s.projects.is_empty()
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
            text("Agents work for you in threads, each on its own copy of your code.")
                .font(t.ty.body)
                .color(t.c.text_muted)
                .w_full()
                .wrap(),
        );
    let steps = col().w_full().gap(32.0).child(agent_step(s, t)).child(project_step(s, t));
    let body = col().w_full().max_w(STEPS).gap(36.0).child(intro).child(steps);
    col()
        .key("first-use")
        .w_full()
        .h_full()
        .fill(t.c.bg_base)
        .child(top)
        .child(col().w_full().grow(1.0).min_h(0.0).child(page(cx, "steps", col().items_center().child(body))))
}

fn agent_step(s: &State, t: Look) -> El {
    let mark = if connections::connected(s) { state_mark(t, &ThreadState::Finished) } else { to_do(t) };
    let about = "Pick the one you use. You sign in on its page, never inside Overworld.";
    step(t, mark, "Connect an agent", about, None).child(row().w_full().pl(28.0).child(connections::list(s, t)))
}

fn project_step(s: &State, t: Look) -> El {
    if let Some(path) = new_thread::adding(s) {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        return step(t, state_mark(t, &ThreadState::Working), &format!("Opening {name}"), "", None);
    }
    // One main button at a time: the agent's comes first when it waits for the user.
    let main = !connections::waits_for_user(s);
    let add = Button::new("Add project")
        .variant(if main { ButtonVariant::Contrast } else { ButtonVariant::Neutral })
        .on_press(new_thread::add_project)
        .build(t)
        .key("add-project");
    step(t, to_do(t), "Choose your first project", "A folder with a Git repository.", Some(add))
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

#[cfg(test)]
mod tests {
    use overworld_core::engine::{AgentStatus, Event};
    use overworld_core::model::Provider;

    use super::*;
    use crate::demo;

    #[test]
    fn only_a_project_is_needed_to_leave_the_first_use() {
        let mut s = demo::loading_state();
        assert!(!needed(&s), "nothing is known before the engine answers");
        s.apply(Event::Projects(Vec::new()));
        assert!(needed(&s));
        let mut s = demo::state();
        s.apply(Event::Agent { provider: Provider::default(), status: AgentStatus::SignedOut });
        assert!(!needed(&s));
    }
}
