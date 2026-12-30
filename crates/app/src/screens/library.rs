//! The skills of the user: the list, and the one being written.

mod editor;
mod history;
mod list;
mod remove;
pub mod samples;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use overworld_core::engine::{Command, Event};
use overworld_core::model::ThreadId;
use overworld_core::skill::{Skill, SkillDraft, SkillId};
use rune::{El, FileDialogOptions, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::{first_use, shell};
use crate::components::problem;
use crate::icons;
use crate::state::{Route, State};
use crate::theme::Look;

const BACK: &str = "library-back";

#[derive(Default)]
pub struct Ui {
    pub skills: Vec<Skill>,
    /// What is being written. Stays when the user goes elsewhere.
    draft: Option<Draft>,
    history: Option<history::Ui>,
    asking: Option<remove::Asking>,
    /// Why the last action failed.
    problem: Option<String>,
    /// About what was just imported.
    notice: Option<String>,
    back: Route,
}

/// A skill as the fields have it.
struct Draft {
    id: SkillId,
    /// The version it started from. `None` for a new skill.
    version: Option<u32>,
    name: TextEdit,
    description: TextEdit,
    body: TextEdit,
    add: Vec<PathBuf>,
    remove: Vec<String>,
    /// Sent, and not answered yet.
    saving: bool,
}

impl Draft {
    fn new() -> Self {
        Self {
            id: SkillId::new(),
            version: None,
            name: TextEdit::default(),
            description: TextEdit::default(),
            body: TextEdit::default(),
            add: Vec::new(),
            remove: Vec::new(),
            saving: false,
        }
    }

    fn of(skill: &Skill) -> Self {
        Self {
            id: skill.id,
            version: Some(skill.version),
            name: TextEdit::new(&skill.name),
            description: TextEdit::new(&skill.description),
            body: TextEdit::new(&skill.body),
            ..Self::new()
        }
    }

    fn command(&self) -> SkillDraft {
        SkillDraft {
            id: self.id,
            name: self.name.text.trim().into(),
            description: self.description.text.trim().into(),
            body: self.body.text.trim().into(),
            add: self.add.clone(),
            remove: self.remove.clone(),
        }
    }
}

impl Ui {
    fn saved(&self, id: SkillId) -> Option<&Skill> {
        self.skills.iter().find(|skill| skill.id == id)
    }

    /// Whether something written would be lost.
    fn is_changed(&self) -> bool {
        let Some(draft) = &self.draft else {
            return false;
        };
        let now = draft.command();
        if !now.add.is_empty() || !now.remove.is_empty() {
            return true;
        }
        let (name, description, body) =
            self.saved(draft.id).map_or(("", "", ""), |old| (&old.name, &old.description, &old.body));
        (now.name.as_str(), now.description.as_str(), now.body.as_str()) != (name, description, body)
    }

    fn show(&mut self, skill: Option<SkillId>) {
        self.draft = skill.and_then(|id| self.saved(id)).map(Draft::of);
        self.history = None;
        self.problem = None;
    }

    fn listed(&mut self, skills: &[Skill]) {
        let changed = self.is_changed();
        self.skills = skills.to_vec();
        let Some(draft) = &self.draft else { return };
        let (id, version) = (draft.id, draft.version);
        match self.saved(id) {
            // Saved, or an old version brought back.
            Some(skill) if Some(skill.version) != version && (draft.saving || !changed) => {
                self.draft = Some(Draft::of(skill));
            }
            None if version.is_some() => self.show(self.skills.first().map(|skill| skill.id)),
            _ => {}
        }
    }
}

pub fn on_event(s: &mut State, event: &Event) {
    match event {
        Event::Skills(skills) => {
            s.library.listed(skills);
            history::refresh(s);
        }
        Event::SkillImported { skill, ignored } => {
            s.library.show(Some(*skill));
            s.library.notice = (!ignored.is_empty())
                .then(|| format!("Imported without what Overworld does not use: {}.", ignored.join(", ")));
        }
        Event::SkillVersions { skill, versions } => history::listed(s, *skill, versions),
        Event::SkillVersion(skill) => history::read(s, skill),
        Event::Error { command: Some(command), message } => {
            if let (Command::SaveSkill(_), Some(draft)) = (command, &mut s.library.draft) {
                draft.saving = false;
            }
            if explains(s, Some(command)) {
                s.library.problem = Some(message.clone());
            }
        }
        _ => {}
    }
}

/// Whether this screen says why `command` failed.
pub fn explains(s: &State, command: Option<&Command>) -> bool {
    s.route == Route::Library
        && matches!(
            command,
            Some(
                Command::SaveSkill(_)
                    | Command::DeleteSkill { .. }
                    | Command::ImportSkill { .. }
                    | Command::ListSkillVersions { .. }
                    | Command::ReadSkillVersion { .. }
                    | Command::RestoreSkillVersion { .. }
            )
        )
}

pub fn open(s: &mut State, tx: &mut Tx) {
    if s.route == Route::Library || first_use::needed(s) {
        return;
    }
    // The settings may lead back here.
    s.library.back = if s.route == Route::Settings { Route::Home } else { s.route };
    s.library.problem = None;
    s.library.notice = None;
    if s.library.draft.is_none() {
        s.library.show(s.library.skills.first().map(|skill| skill.id));
    }
    shell::go(s, Route::Library);
    tx.focus_when_shown(BACK, false);
}

/// The thread asked for before coming here was created: it is where the user goes back to.
pub fn thread_created(s: &mut State, thread: ThreadId) {
    if matches!(s.library.back, Route::Home | Route::NewThread) {
        s.library.back = Route::Thread(thread);
    }
}

fn close(s: &mut State) {
    match s.library.back {
        Route::Thread(id) if s.thread(id).is_some() => s.open_thread(id),
        Route::NewThread => shell::go(s, Route::NewThread),
        _ => shell::go(s, Route::Home),
    }
}

/// Goes to another skill, or to a new one, asking first when something would be lost.
fn leave(s: &mut State, to: remove::Next) {
    if s.library.is_changed() {
        s.library.asking = Some(remove::Asking::Discard(to));
    } else {
        remove::go(s, to);
    }
}

fn choose_import(s: &mut State, tx: &mut Tx) {
    s.library.problem = None;
    let options = FileDialogOptions { title: "Choose the folder of a skill".into(), ..FileDialogOptions::default() };
    tx.open_folder(options, |s: &mut State, answer, _| match answer {
        Ok(Some(path)) => leave(s, remove::Next::Import(path)),
        Ok(None) => {}
        Err(error) => s.library.problem = Some(format!("Could not open the folder picker: {error}")),
    });
}

pub fn view(s: &State, t: Look, layer: &mut Vec<El>) -> El {
    remove::view(s, t, layer);
    let ui = &s.library;
    let error = ui.problem.as_ref().or(s.error.as_ref());
    let mut main = col().grow(1.0).min_w(0.0).h_full();
    if let Some(error) = error {
        let shown = problem(t, error, |s| {
            s.error = None;
            s.library.problem = None;
        });
        main = main.child(row().w_full().px(24.0).pt(12.0).child(shown));
    }
    main = main.child(match (&ui.draft, &ui.history) {
        (Some(draft), Some(history)) => history::view(s, t, draft, history),
        (Some(draft), None) => editor::view(s, t, draft),
        (None, _) => empty(t),
    });
    let mut body = row().w_full().grow(1.0).min_h(0.0);
    if !ui.skills.is_empty() || ui.draft.is_some() {
        body = body.child(list::view(s, t));
    }
    col()
        .key("library")
        .w_full()
        .h_full()
        .on_escape(|s: &mut State, _: &mut Tx| close(s))
        .child(header(t))
        .child(body.child(main))
}

fn header(t: Look) -> El {
    let back = Button::new("Back")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::ARROW_LEFT, 14.0).color(ink))
        .help("Back (Esc)")
        .on_press(close)
        .build(t)
        .key(BACK);
    row()
        .w_full()
        .h(shell::HEADER)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.c.border_muted)
        .child(back)
        .child(text("Skills").role("heading").font(t.ty.ui_medium).color(t.c.text_base))
}

fn empty(t: Look) -> El {
    let about = "A skill teaches the agent how you do something: your code style, how you write tests, \
                 how you prepare a release. The agent reads it when the work calls for it, in every project.";
    let buttons = row()
        .mt(8.0)
        .gap(8.0)
        .child(
            Button::new("New skill")
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut State| leave(s, remove::Next::New))
                .build(t)
                .key("first-skill"),
        )
        .child(Button::new("Import a folder").on_press(choose_import).build(t).key("first-import"));
    let words = col()
        .w_full()
        .max_w(460.0)
        .gap(8.0)
        .child(text("No skills yet").role("heading").font(t.ty.body_medium).color(t.c.text_base))
        .child(text(about).font(t.ty.ui).color(t.c.text_muted).w_full().wrap())
        .child(buttons);
    col().key("no-skills").w_full().grow(1.0).px(32.0).center().child(words)
}
