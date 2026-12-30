//! The fields of a skill.

use overworld_core::engine::Command;
use overworld_core::skill::{LONG_BODY, description_problem, name_problem};
use rune::{El, FileDialogOptions, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, TextArea, TextInput};

use super::{Draft, history, remove};
use crate::components::{icon_button, ruled};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

const WIDTH: f32 = 720.0;
const FIELD_LINES: (usize, usize) = (12, 28);

/// Why it cannot be saved as it is, once there is something to say.
fn blocked(draft: &Draft) -> Option<&'static str> {
    let command = draft.command();
    name_problem(&command.name).or_else(|| description_problem(&command.description))
}

pub fn save(s: &mut State) {
    let changed = s.library.is_changed();
    let Some(draft) = s.library.draft.as_mut().filter(|draft| changed && !draft.saving && blocked(draft).is_none())
    else {
        return;
    };
    draft.saving = true;
    let command = Command::SaveSkill(draft.command());
    s.library.problem = None;
    s.library.notice = None;
    s.send(command);
}

fn draft(s: &mut State) -> &mut Draft {
    s.library.draft.get_or_insert_with(Draft::new)
}

pub fn view(s: &State, t: Look, d: &Draft) -> El {
    let changed = s.library.is_changed();
    let name = TextInput::new(&d.name)
        .width(None)
        .label("Name")
        .placeholder("write-tests")
        .on_edit(|s: &mut State| &mut draft(s).name)
        .on_submit(|s: &mut State, _: &mut Tx| save(s))
        .build(t)
        .key("skill-name");
    let description = TextArea::new(&d.description)
        .width(None)
        .auto_grow(2, 6)
        .label("Description")
        .placeholder("How I write tests in Rust. Use when adding or changing tests.")
        .on_edit(|s: &mut State| &mut draft(s).description)
        .on_submit(|s: &mut State, _: &mut Tx| save(s))
        .build(t)
        .key("skill-description");
    let body = TextArea::new(&d.body)
        .width(None)
        .auto_grow(FIELD_LINES.0, FIELD_LINES.1)
        .return_inserts_newline(true)
        .scroll_bar(true)
        .label("Instructions")
        .placeholder("What the agent should do, in Markdown")
        .on_edit(|s: &mut State| &mut draft(s).body)
        .on_submit(|s: &mut State, _: &mut Tx| save(s))
        .build(t)
        .key("skill-body");
    let lines = d.body.text.lines().count();
    let long = (lines > LONG_BODY)
        .then(|| format!("{lines} lines. The agent follows shorter skills better: move details to files."));

    let fields = col()
        .w_full()
        .max_w(WIDTH)
        .gap(20.0)
        .children(s.library.notice.as_ref().map(|notice| self::notice(t, notice)))
        .child(field(t, "Name", "Lowercase letters, numbers and hyphens. Type /name in a message to use it.", name))
        .child(field(t, "Description", "What it does and when to use it. The agent decides by this text.", description))
        .child(field(
            t,
            "Instructions",
            long.as_deref().unwrap_or("What the agent reads when it uses the skill."),
            body,
        ))
        .child(files(s, t, d));
    col()
        .key(format!("editor-{:?}", d.id))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("skill-page")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_margin(24.0)
                .child(col().w_full().items_center().px(24.0).pt(20.0).pb(32.0).child(fields)),
        )
        .child(foot(t, d, changed))
}

fn notice(t: Look, words: &str) -> El {
    row()
        .key("notice")
        .role("status")
        .w_full()
        .pl(12.0)
        .pr(6.0)
        .py(6.0)
        .gap(12.0)
        .center_y()
        .radius(t.radius.md)
        .fill(t.c.layer_01)
        .child(text(words.to_owned()).font(t.ty.ui).color(t.c.text_muted).grow(1.0).min_w(0.0).wrap())
        .child(icon_button(t, &icons::CLOSE, "Dismiss", |s, _| s.library.notice = None))
}

fn field(t: Look, name: &'static str, about: &str, control: El) -> El {
    col()
        .key(name)
        .w_full()
        .gap(6.0)
        .child(text(name).font(t.ty.ui_medium).color(t.c.text_base))
        .child(control)
        .child(text(about.to_owned()).font(t.ty.text_xsmall).color(t.c.text_muted).w_full().wrap())
}

/// What the skill will have once it is saved.
fn files(s: &State, t: Look, d: &Draft) -> El {
    let kept = s.library.saved(d.id).into_iter().flat_map(|skill| &skill.files).filter(|file| !d.remove.contains(file));
    let kept = kept.map(|file| {
        let gone = file.clone();
        line(t, file, None, move |s| draft(s).remove.push(gone.clone()))
    });
    let added = d.add.iter().map(|path| {
        let gone = path.clone();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        line(t, &name, Some("Added when you save"), move |s| draft(s).add.retain(|added| *added != gone))
    });
    let lines: Vec<_> = kept.chain(added).collect();
    let add = |label: &'static str, folder: bool| {
        Button::new(label)
            .control_size(ControlSize::Small)
            .on_press(move |_: &mut State, tx: &mut Tx| pick(folder, tx))
            .build(t)
            .key(label)
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text("Files").font(t.ty.ui_medium).color(t.c.text_base).grow(1.0))
        .child(add("Add files", false))
        .child(add("Add folder", true));
    let about = "Scripts, references and templates. Say in the instructions when to use each one.";
    col()
        .key("files")
        .w_full()
        .gap(8.0)
        .child(head)
        .children((!lines.is_empty()).then(|| ruled(t, lines.into_iter())))
        .child(text(about).font(t.ty.text_xsmall).color(t.c.text_muted).w_full().wrap())
}

fn line(t: Look, name: &str, detail: Option<&str>, remove: impl Fn(&mut State) + 'static) -> El {
    row()
        .key(name.to_owned())
        .w_full()
        .h(36.0)
        .pl(12.0)
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::FILE, 16.0).color(t.c.icon_muted))
        .child(
            text(name.to_owned()).font(t.ty.small.mono()).color(t.c.text_base).grow(1.0).min_w(0.0).truncate_middle(),
        )
        .children(detail.map(|detail| text(detail.to_owned()).font(t.ty.text_xsmall).color(t.c.text_muted)))
        .child(icon_button(t, &icons::CLOSE, &format!("Remove {name}"), move |s, _| remove(s)))
}

fn pick(folder: bool, tx: &mut Tx) {
    let failed = |s: &mut State, error: String| s.library.problem = Some(format!("Could not open the picker: {error}"));
    if folder {
        let options = FileDialogOptions { title: "Add a folder to the skill".into(), ..FileDialogOptions::default() };
        tx.open_folder(options, move |s: &mut State, answer, _| match answer {
            Ok(path) => add(s, path.into_iter()),
            Err(error) => failed(s, error.to_string()),
        });
    } else {
        let options = FileDialogOptions { title: "Add files to the skill".into(), ..FileDialogOptions::default() };
        tx.open_files(options, move |s: &mut State, answer, _| match answer {
            Ok(paths) => add(s, paths.unwrap_or_default().into_iter()),
            Err(error) => failed(s, error.to_string()),
        });
    }
}

pub fn add(s: &mut State, paths: impl Iterator<Item = std::path::PathBuf>) {
    let draft = draft(s);
    for path in paths {
        if !draft.add.contains(&path) {
            draft.add.push(path);
        }
    }
}

fn foot(t: Look, d: &Draft, changed: bool) -> El {
    let reason = blocked(d).filter(|_| changed);
    let id = d.id;
    let mut foot = row()
        .key("skill-foot")
        .w_full()
        .h(56.0)
        .px(24.0)
        .gap(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.c.border_muted);
    if let Some(version) = d.version {
        foot = foot
            .child(
                Button::new("Delete")
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut State| s.library.asking = Some(remove::Asking::Delete(id)))
                    .build(t)
                    .key("delete-skill"),
            )
            .child(
                Button::new(format!("History ({version})"))
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut State| history::open(s, id))
                    .build(t)
                    .key("skill-history"),
            );
    }
    let words = reason.unwrap_or(if changed { "Not saved" } else { "" });
    foot.child(
        text(words).font(t.ty.text_small).color(t.c.text_muted).grow(1.0).min_w(0.0).align(rune::Align::End).wrap(),
    )
    .child(
        Button::new(if d.saving { "Saving" } else { "Save" })
            .variant(ButtonVariant::Contrast)
            .disabled(!changed || d.saving || reason.is_some())
            .on_press(save)
            .build(t)
            .key("save-skill"),
    )
}
