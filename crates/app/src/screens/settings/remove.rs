//! Taking a project off the list: the question, and the engine's answer.

use overworld_core::engine::Command;
use overworld_core::model::{Project, ProjectId};
use rune::{El, row, text};
use rune_kit::{Button, ButtonVariant, Dialog};

use crate::state::State;
use crate::theme::Look;

#[derive(Default)]
pub struct Ui {
    asking: Option<ProjectId>,
    /// Sent, and not answered yet.
    waiting: Option<ProjectId>,
    refused: Option<(ProjectId, String)>,
}

impl Ui {
    pub fn listed(&mut self, projects: &[Project]) {
        let gone = |id: ProjectId| projects.iter().all(|p| p.id != id);
        self.asking.take_if(|id| gone(*id));
        self.waiting.take_if(|id| gone(*id));
        self.refused.take_if(|(id, _)| gone(*id));
    }

    pub fn refused(&mut self, project: ProjectId, reason: &str) {
        self.waiting.take_if(|id| *id == project);
        self.refused = Some((project, reason.to_owned()));
    }

    #[cfg(test)]
    pub fn asks(&self) -> bool {
        self.asking.is_some()
    }

    pub fn waits(&self, project: ProjectId) -> bool {
        self.waiting == Some(project)
    }

    /// Why `project` is still on the list.
    pub fn problem(&self, project: ProjectId) -> Option<&str> {
        self.refused.as_ref().filter(|(id, _)| *id == project).map(|(_, reason)| reason.as_str())
    }
}

pub fn ask(s: &mut State, project: ProjectId) {
    s.settings.removal.refused = None;
    s.settings.removal.asking = Some(project);
}

pub fn dismiss(s: &mut State) {
    s.settings.removal.refused = None;
}

fn cancel(s: &mut State) {
    s.settings.removal.asking = None;
}

pub fn confirm(s: &mut State) {
    if let Some(project) = s.settings.removal.asking.take() {
        s.settings.removal.waiting = Some(project);
        s.send(Command::RemoveProject { project });
    }
}

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) {
    let Some(project) = s.settings.removal.asking.and_then(|id| s.project(id)) else { return };
    let promise = "Nothing is deleted: the folder, its worktrees and its conversations stay. \
                   Add the folder again to bring them back.";
    let footer = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(cancel)
                .build(t)
                .key("keep-project")
                .autofocus(),
        )
        .child(
            Button::new("Remove project")
                .variant(ButtonVariant::Contrast)
                .on_press(confirm)
                .build(t)
                .key("remove-project"),
        );
    Dialog::alert("remove", format!("Remove {} from the list?", project.name))
        .open(true)
        .width(460.0)
        .fit()
        .body_padded(true)
        .close_button(false)
        .child(text(promise).font(t.ty.ui).color(t.c.text_muted).w_full().wrap())
        .footer(footer)
        .on_close(cancel)
        .build(t, layer);
}
