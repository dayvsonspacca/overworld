//! The versions of a skill: what each one had, and bringing one back.

use overworld_core::engine::Command;
use overworld_core::skill::{Skill, SkillId, Version};
use rune::{El, ScrollSpec, col, row, text};
use rune_kit::{Button, ButtonVariant};

use super::{Draft, leave, remove::Next};
use crate::format::ago;
use crate::state::State;
use crate::theme::Look;

const WIDTH: f32 = 720.0;

pub struct Ui {
    /// Newest first. Empty until they arrive.
    versions: Vec<Version>,
    shown: Option<Skill>,
}

pub fn open(s: &mut State, skill: SkillId) {
    s.library.history = Some(Ui { versions: Vec::new(), shown: None });
    s.send(Command::ListSkillVersions { skill });
}

pub fn close(s: &mut State) {
    s.library.history = None;
}

/// The skills changed, and maybe the one on screen got a version.
pub fn refresh(s: &mut State) {
    if let (Some(_), Some(draft)) = (&s.library.history, &s.library.draft) {
        s.send(Command::ListSkillVersions { skill: draft.id });
    }
}

fn is_open(s: &State, skill: SkillId) -> bool {
    s.library.draft.as_ref().is_some_and(|draft| draft.id == skill)
}

pub fn listed(s: &mut State, skill: SkillId, versions: &[Version]) {
    if !is_open(s, skill) {
        return;
    }
    let Some(ui) = &mut s.library.history else {
        return;
    };
    let grew = ui.versions.first() != versions.first();
    ui.versions = versions.to_vec();
    if let Some(last) = versions.first().filter(|_| grew) {
        let version = last.number;
        s.send(Command::ReadSkillVersion { skill, version });
    }
}

pub fn read(s: &mut State, skill: &Skill) {
    if is_open(s, skill.id)
        && let Some(ui) = &mut s.library.history
    {
        ui.shown = Some(skill.clone());
    }
}

pub fn view(s: &State, t: Look, d: &Draft, ui: &Ui) -> El {
    let id = d.id;
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text("History").role("heading").font(t.ty.body_medium).color(t.c.text_base).grow(1.0))
        .child(Button::new("Back to editing").on_press(close).build(t).key("close-history"));
    let mut rows = col().key("versions").w_full().gap(1.0);
    for (i, version) in ui.versions.iter().enumerate() {
        let number = version.number;
        let on = ui.shown.as_ref().is_some_and(|shown| shown.version == number);
        rows = rows.child(
            row()
                .key(format!("version-{number}"))
                .role("button")
                .a11y_selected(on)
                .w_full()
                .h(32.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(t.radius.md)
                .fill(if on { t.c.layer_02 } else { t.c.layer_02.alpha(0.0) })
                .hover(t.c.hover)
                .focusable(true)
                .focus_ring(2.0, -2.0, t.c.border_focus)
                .on_press(move |s: &mut State| s.send(Command::ReadSkillVersion { skill: id, version: number }))
                .child(text(format!("Version {number}")).font(t.ty.ui).color(t.c.text_base))
                .children((i == 0).then(|| text("Current").font(t.ty.text_xsmall).color(t.c.text_muted)))
                .child(row().grow(1.0))
                .child(text(ago(s.now, version.at)).font(t.ty.small).color(t.c.text_faint)),
        );
    }
    let page = col()
        .w_full()
        .max_w(WIDTH)
        .gap(16.0)
        .child(head)
        .child(rows)
        .children(ui.shown.as_ref().map(|skill| shown(t, skill, ui.versions.first())));
    col()
        .key("history")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_margin(24.0)
        .child(col().w_full().items_center().px(24.0).pt(20.0).pb(32.0).child(page))
}

fn shown(t: Look, skill: &Skill, last: Option<&Version>) -> El {
    let (id, version) = (skill.id, skill.version);
    let old = last.is_some_and(|last| last.number != version);
    let restore = old.then(|| {
        Button::new(format!("Restore version {version}"))
            .variant(ButtonVariant::Contrast)
            .on_press(move |s: &mut State| leave(s, Next::Restore(id, version)))
            .build(t)
            .key("restore")
    });
    let files = (!skill.files.is_empty())
        .then(|| text(skill.files.join("\n")).font(t.ty.small.mono()).color(t.c.text_muted).w_full().wrap_anywhere());
    let body = if skill.body.is_empty() { "No instructions" } else { &skill.body };
    col()
        .key(format!("shown-{version}"))
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(t.radius.lg)
        .fill(t.c.layer_01)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    text(skill.name.clone()).font(t.ty.ui_medium).color(t.c.text_base).grow(1.0).min_w(0.0).truncate(),
                )
                .children(restore),
        )
        .child(text(skill.description.clone()).font(t.ty.ui).color(t.c.text_muted).w_full().wrap().selectable(true))
        .child(text(body.to_owned()).font(t.ty.mono).color(t.c.text_base).w_full().wrap_anywhere().selectable(true))
        .children(files)
}
