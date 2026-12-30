//! Where the user writes: text, images, cited files, the model, and the button that sends or stops.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use overworld_core::engine::Command;
use overworld_core::model::{Thread, ThreadId, ThreadState, Usage};
use rune::{El, FileDialogOptions, Key, KeyEvent, TextEdit, Tx, col, icon, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Menu, MenuItem, Placement, TextArea,
    TextAreaMetrics,
};

use super::{Fit, mention, question, skills, transcript};
use crate::components::icon_button;
use crate::icons;
use crate::screens::connections::{model_label, model_name};
use crate::state::State;
use crate::theme::Look;

/// Key of the box, which popups anchor to.
pub const BOX: &str = "composer";
pub const IMAGES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];
/// Share of the context from which the user should know.
const NEARLY_FULL: u64 = 85;

/// A message not sent yet. Each thread keeps its own.
#[derive(Default)]
pub struct Draft {
    pub edit: TextEdit,
    pub images: Vec<PathBuf>,
    /// Which file of the mention list is current.
    pub mention_row: usize,
    /// The `@` whose list the user closed.
    pub mention_closed: Option<usize>,
    /// Which skill of the list is current, and whether the user closed the list.
    pub skill_row: usize,
    pub skills_closed: bool,
}

impl Draft {
    fn is_empty(&self) -> bool {
        self.edit.text.trim().is_empty() && self.images.is_empty()
    }
}

fn draft(s: &mut State, thread: ThreadId) -> &mut Draft {
    s.chat.drafts.entry(thread).or_default()
}

pub fn focus(s: &mut State, thread: ThreadId) {
    draft(s, thread).edit.focused = true;
}

/// Adds the images among `paths`, each one once.
pub fn attach(s: &mut State, thread: ThreadId, paths: &[PathBuf]) {
    let draft = draft(s, thread);
    for path in paths {
        if is_image(path) && !draft.images.contains(path) {
            draft.images.push(path.clone());
        }
    }
    draft.edit.focused = true;
}

fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|e| IMAGES.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

fn send(s: &mut State, thread: ThreadId, tx: &mut Tx) {
    if s.chat.drafts.get(&thread).is_none_or(Draft::is_empty) {
        return;
    }
    let Draft { edit, images, .. } = std::mem::take(draft(s, thread));
    s.send(Command::SendPrompt { thread, text: edit.text.trim().to_owned(), images });
    focus(s, thread);
    tx.scroll_to_bottom(transcript::KEY);
}

/// Stops the turn. Returns whether there was one.
pub fn stop(s: &mut State, thread: ThreadId) -> bool {
    let working = s.thread(thread).is_some_and(|x| x.state == ThreadState::Working);
    if working {
        s.send(Command::Cancel { thread });
    }
    working
}

fn on_key(s: &mut State, thread: ThreadId, event: &KeyEvent, tx: &mut Tx) -> bool {
    if mention::on_key(s, thread, event) || skills::on_key(s, thread, event) {
        return true;
    }
    // The field would only lose the focus.
    if event.key == Key::Escape {
        stop(s, thread);
        return true;
    }
    answers(s, thread, event, tx)
}

/// With nothing written, the keys belong to the question.
fn answers(s: &mut State, thread: ThreadId, event: &KeyEvent, tx: &mut Tx) -> bool {
    s.chat.drafts.get(&thread).is_none_or(Draft::is_empty) && question::on_key(s, thread, event, tx)
}

fn pick_images(s: &mut State, thread: ThreadId, tx: &mut Tx) {
    focus(s, thread);
    let options = FileDialogOptions {
        title: "Attach images".into(),
        filters: vec![("Images".into(), IMAGES.iter().map(|e| (*e).to_owned()).collect())],
        ..FileDialogOptions::default()
    };
    tx.open_files(options, move |s: &mut State, answer, _| match answer {
        Ok(paths) => attach(s, thread, &paths.unwrap_or_default()),
        Err(error) => s.error = Some(format!("Could not open the file picker: {error}")),
    });
}

/// Keys pressed while something else in the chat has the focus: words go to the message. Space,
/// Enter and the arrows stay with what has the focus.
pub fn on_stray_key(s: &mut State, thread: ThreadId, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Escape => stop(s, thread),
        Key::Text(typed) if !event.mods.cmd && !event.mods.alt && !typed.trim().is_empty() => {
            if answers(s, thread, event, tx) {
                return true;
            }
            draft(s, thread).edit.insert(typed);
            focus(s, thread);
            mention::edited(s, thread);
            skills::edited(s, thread);
            true
        }
        _ => false,
    }
}

/// Types an `@` for whoever does not know the key.
fn start_mention(s: &mut State, thread: ThreadId) {
    let edit = &mut draft(s, thread).edit;
    let glued = edit.text[..edit.focus.min(edit.anchor)].chars().next_back().is_some_and(|c| !c.is_whitespace());
    edit.insert(if glued { " @" } else { "@" });
    edit.focused = true;
    mention::edited(s, thread);
}

/// The kit with the message in the size of the conversation, not of a form.
fn writing(t: Look) -> &'static Kit {
    static KITS: [OnceLock<Kit>; 2] = [OnceLock::new(), OnceLock::new()];
    KITS[usize::from(t.dark)].get_or_init(|| {
        let mut kit = Kit::clone(t);
        kit.metrics.text_area = Some(TextAreaMetrics { style: t.ty.body, padding: 8.0 });
        kit
    })
}

pub fn view(s: &State, t: Look, thread: &Thread, fit: Fit, layer: &mut Vec<El>) -> El {
    let id = thread.id;
    let blank = Draft::default();
    let draft = s.chat.drafts.get(&id).unwrap_or(&blank);
    let working = thread.state == ThreadState::Working;
    let hint = match (question::pending(s, id).is_some(), working) {
        (true, _) => "Or write something else",
        (_, true) => "Write the next message",
        _ => "Write a message",
    };
    let field = TextArea::new(&draft.edit)
        .plain()
        .width(None)
        .auto_grow(1, 12)
        .scroll_bar(true)
        .label("Message")
        .placeholder(hint)
        .on_edit(move |s: &mut State| &mut self::draft(s, id).edit)
        .on_change(move |s: &mut State, _: &mut Tx| {
            mention::edited(s, id);
            skills::edited(s, id);
        })
        .on_key_preview(move |s: &mut State, event, tx| on_key(s, id, event, tx))
        .on_input_paste(move |s: &mut State, content, _| {
            let images = content.files().iter().any(|p| is_image(p));
            if images {
                attach(s, id, content.files());
            }
            images
        })
        .on_submit(move |s: &mut State, tx: &mut Tx| send(s, id, tx))
        .build(writing(t));

    let mut tools = row()
        .w_full()
        .gap(2.0)
        .center_y()
        .child(icon_button(t, &icons::PAPERCLIP, "Attach image", move |s, tx| pick_images(s, id, tx)))
        .child(icon_button(t, &icons::AT, "Mention a file (@)", move |s, _| start_mention(s, id)))
        .child(row().grow(1.0));
    if let Some(usage) = thread.usage {
        tools = tools.children(context(t, usage, fit));
    }
    tools = tools.children(model(s, t, thread, layer)).child(row().w(6.0));
    if working {
        let stop = IconButton::new(&icons::STOP)
            .variant(IconButtonVariant::Neutral)
            .help("Stop (Esc)")
            .on_press(move |s: &mut State| {
                stop(s, id);
            })
            .build(t)
            .key("stop");
        tools = tools.child(stop);
    }
    if !working || !draft.is_empty() {
        tools = tools.child(row().w(if working { 4.0 } else { 0.0 })).child(send_button(t, id, !draft.is_empty()));
    }

    let mut parts = col()
        .key(BOX)
        .w_full()
        .radius(t.radius.xl)
        .fill(t.c.layer_01)
        .border(1.0, t.c.border_muted);
    if !draft.images.is_empty() {
        parts = parts.child(images(t, id, &draft.images));
    }
    parts
        .child(col().w_full().px(super::INSET - 8.0).pt(4.0).child(field))
        .child(row().w_full().px(8.0).pb(8.0).pt(2.0).child(tools))
}

fn send_button(t: Look, id: ThreadId, enabled: bool) -> El {
    IconButton::new(&icons::ARROW_UP)
        .variant(IconButtonVariant::Contrast)
        .disabled(!enabled)
        .help("Send (Enter)")
        .on_press(move |s: &mut State, tx: &mut Tx| send(s, id, tx))
        .build(t)
        .key("send")
}

fn images(t: Look, thread: ThreadId, paths: &[PathBuf]) -> El {
    let chips = paths.iter().enumerate().map(|(i, path)| {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let remove = IconButton::new(&icons::CLOSE)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Mini)
            .help(format!("Remove {name}"))
            .on_press(move |s: &mut State| {
                let images = &mut draft(s, thread).images;
                if i < images.len() {
                    images.remove(i);
                }
            })
            .build(t);
        row()
            .key(format!("{}", path.display()))
            .max_w(240.0)
            .h(28.0)
            .pl(8.0)
            .pr(3.0)
            .gap(6.0)
            .center_y()
            .radius(t.radius.md)
            .fill(t.c.layer_02)
            .child(icon(&icons::IMAGE, 16.0).color(t.c.icon_muted))
            .child(row().min_w(0.0).shrink().child(text(name).font(t.ty.text_small).color(t.c.text_base).truncate_middle()))
            .child(remove)
    });
    row().key("images").w_full().flex_wrap().gap(6.0).px(8.0).pt(8.0).children(chips)
}

/// How much of the context is used. Quiet until there is little left.
fn context(t: Look, usage: Usage, fit: Fit) -> Option<El> {
    if usage.context_size == 0 {
        return None;
    }
    let share = (usage.context_used * 100 / usage.context_size).min(100);
    let full = share >= NEARLY_FULL;
    let words = match (full, fit.narrow) {
        (true, false) => format!("Context almost full: {share}%"),
        (true, true) => format!("Context: {share}%"),
        (false, false) => format!("Context {share}%"),
        (false, true) => format!("{share}%"),
    };
    let thousands = |n: u64| n.div_ceil(1000);
    let help = format!(
        "{}k of {}k context tokens used",
        thousands(usage.context_used),
        thousands(usage.context_size)
    );
    let font = if full { t.ty.text_xsmall_medium } else { t.ty.text_xsmall };
    Some(
        row().key("context").px(6.0).h(28.0).center_y().help(help).child(
            text(words)
                .font(font.features("'tnum' 1"))
                .color(if full { t.c.text_base } else { t.c.text_muted }),
        ),
    )
}

fn model(s: &State, t: Look, thread: &Thread, layer: &mut Vec<El>) -> Option<El> {
    let id = thread.id;
    let models = s.models.get(&id).filter(|m| !m.is_empty())?;
    let current = thread.model.as_deref().map_or("Model", |id| model_label(models, id));
    let trigger = Button::new(current.to_owned())
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .trailing_with(|ink| icon(&icons::CHEVRON_DOWN, 12.0).color(ink))
        .on_press(|s: &mut State| s.chat.models_open = !s.chat.models_open)
        .build(t)
        .key("model")
        .help("Change model");
    let mut menu = Menu::new("models")
        .trigger(trigger)
        .placement(Placement::TopEnd)
        .open(s.chat.models_open)
        .on_close(|s: &mut State| s.chat.models_open = false);
    for model in models {
        let picked = model.id.clone();
        menu = menu.item(
            MenuItem::new(model_name(&model.name).to_owned())
                .key(model.id.clone())
                .radio(Some(&model.id) == thread.model.as_ref())
                .on_select(move |s: &mut State| {
                    s.send(Command::SetModel { thread: id, model: picked.clone() });
                    s.chat.models_open = false;
                    focus(s, id);
                }),
        );
    }
    Some(menu.build(t, layer))
}
