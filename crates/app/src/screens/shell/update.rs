//! A newer version of Overworld, offered at the top of the sidebar until the app restarts into it.

use overworld_core::engine::{Command, UpdateStatus};
use rune::{El, Tx};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::desktop;
use crate::state::State;
use crate::theme::Look;

pub fn button(s: &State, t: Look) -> Option<El> {
    let small = |label: &str, variant| Button::new(label.to_owned()).variant(variant).control_size(ControlSize::Small);
    let shown = match s.update.as_ref()? {
        UpdateStatus::Available { version } => small("Update", ButtonVariant::Submit)
            .on_press(|s: &mut State| s.send(Command::InstallUpdate))
            .build(t)
            .help(format!("Install Overworld {version}")),
        UpdateStatus::Installing { version } => {
            small("Updating", ButtonVariant::Loading).build(t).help(format!("Installing Overworld {version}"))
        }
        UpdateStatus::Installed { version } => small("Restart", ButtonVariant::Submit)
            .on_press(restart)
            .build(t)
            .help(format!("Restart into Overworld {version}")),
    };
    Some(shown.key("update"))
}

fn restart(s: &mut State, tx: &mut Tx) {
    s.desktop.relaunch = true;
    desktop::request_quit(s, tx);
}
