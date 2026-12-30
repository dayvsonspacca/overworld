//! The panel under the diff: how to deliver, what is running, and how it ended.

use overworld_core::model::{Delivery, ThreadId, ThreadState};
use rune::{Color, Cursor, El, Key, KeyEvent, Transition, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, CopyButton, TextArea, popover};

use super::diff;
use super::handoff::{self, Action, Stage};
use crate::components::{icon_button, state_mark, turn_button};
use crate::icons;
use crate::state::State;
use crate::theme::Look;

pub fn view(s: &State, t: Look, thread: ThreadId) -> Option<El> {
    let stage = &s.review.get(thread)?.handoff.stage;
    let body = match stage {
        Stage::Closed => return None,
        Stage::Form => form(s, t, thread, None),
        Stage::Failed(Action::Deliver(_), error) => form(s, t, thread, Some(error)),
        Stage::Running(action) => running(s, t, thread, *action),
        Stage::Done(action, result) => done(s, t, thread, *action, result),
        Stage::Failed(action, error) => failed(s, t, thread, *action, error),
    };
    Some(
        col()
            .key("handoff")
            .w_full()
            .fill(t.c.bg_base)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.c.border_muted)
            .transition(Transition::opacity())
            .child(body),
    )
}

fn form(s: &State, t: Look, thread: ThreadId, error: Option<&str>) -> El {
    let how = handoff::chosen(s, thread);
    let remote = handoff::has_remote(s, thread);
    let branch = branch(s, thread);
    let Some(state) = s.review.get(thread).map(|r| &r.handoff) else { return el() };
    let request = if remote {
        format!("Envia {branch} e pede a revisão no remoto. A main não muda.")
    } else {
        "O projeto não tem repositório remoto para receber o PR.".to_owned()
    };
    let options = col()
        .key("options")
        .role("radiogroup")
        .label("Como entregar")
        .w_full()
        .gap(2.0)
        .child(option(t, thread, Delivery::PullRequest, how, remote, "Abrir PR", &request))
        .child(option(
            t,
            thread,
            Delivery::Merge,
            how,
            true,
            "Merge na main",
            "Junta tudo em um commit na main deste PC. Você decide depois se envia.",
        ));

    let (label, action) = match how {
        Delivery::PullRequest => ("Mensagem do commit. A primeira linha é o título do PR.", "Abrir PR"),
        Delivery::Merge => ("Mensagem do commit", "Fazer merge"),
    };
    let field = TextArea::new(&state.message)
        .width(None)
        .auto_grow(1, 8)
        .return_inserts_newline(true)
        .label("Mensagem do commit")
        .placeholder("O que esta entrega muda")
        .on_edit(move |s: &mut State| &mut s.review.of(thread).handoff.message)
        // The field would only let go of the keyboard.
        .on_key_preview(move |s: &mut State, event, tx| on_key(s, thread, event, tx))
        .on_submit(move |s: &mut State, tx: &mut Tx| leave(s, thread, tx, handoff::deliver))
        .build(t)
        .key("commit-message");

    let busy = handoff::busy(s, thread);
    let ready = busy.is_none() && !state.message.text.trim().is_empty();
    let mut foot = row().w_full().gap(8.0).center_y().child(
        text(busy.unwrap_or("O que está sem commit entra junto. Ctrl+Enter entrega."))
            .font(t.ty.text_xsmall)
            .color(t.c.text_muted)
            .grow(1.0)
            .min_w(0.0)
            .wrap(),
    );
    if let Some(error) = error.filter(|e| handoff::is_conflict(e)) {
        foot = foot.child(resolve(t, thread, Action::Deliver(how), error));
    }
    let foot = foot.child(turn_button(t, action, ready, move |s, tx| leave(s, thread, tx, handoff::deliver)));

    let mut body = col()
        .key("form")
        .role("group")
        .label("Entregar")
        .w_full()
        .px(8.0)
        .pt(8.0)
        .pb(12.0)
        .gap(8.0)
        .on_key(move |s: &mut State, event, tx| on_key(s, thread, event, tx))
        .child(head(t, thread, "Entregar"));
    if let Some(error) = error {
        body = body.child(problem(t, error).px(8.0));
    }
    body.child(options).child(
        col()
            .w_full()
            .px(8.0)
            .gap(6.0)
            .child(text(label).font(t.ty.text_small).color(t.c.text_muted))
            .child(field)
            .child(foot.pt(6.0)),
    )
}

/// What takes the form away gives the keyboard to the diff, or the next key would press
/// whichever button is left near.
fn leave(s: &mut State, thread: ThreadId, tx: &mut Tx, act: fn(&mut State, ThreadId)) {
    act(s, thread);
    if !s.review.get(thread).is_some_and(|r| r.handoff.is_choosing()) {
        tx.focus(diff::key(thread), false);
    }
}

fn on_key(s: &mut State, thread: ThreadId, event: &KeyEvent, tx: &mut Tx) -> bool {
    let leaves = event.key == Key::Escape;
    if leaves {
        leave(s, thread, tx, handoff::close);
    }
    leaves
}

fn option(t: Look, thread: ThreadId, this: Delivery, chosen: Delivery, enabled: bool, label: &str, detail: &str) -> El {
    let on = this == chosen;
    let ring = if on { t.c.text_base } else { t.c.text_faint };
    let mark = row()
        .size(16.0, 16.0)
        .center()
        .radius(8.0)
        .border(1.5, ring)
        .children(on.then(|| el().size(8.0, 8.0).radius(4.0).fill(t.c.text_base)));
    let line = row()
        .key(label.to_owned())
        .role("radio")
        .a11y_selected(on)
        .label(label.to_owned())
        .w_full()
        .px(8.0)
        .py(8.0)
        .gap(10.0)
        .radius(t.radius.md)
        .child(row().h(20.0).center_y().child(mark))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(label.to_owned()).font(t.ty.ui_medium).color(t.c.text_base))
                .child(text(detail.to_owned()).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap_anywhere()),
        );
    if !enabled {
        return line.opacity(0.55);
    }
    line.hover(t.c.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.c.border_focus)
        .on_press(move |s: &mut State, _: &mut Tx| handoff::choose(s, thread, this))
}

fn head(t: Look, thread: ThreadId, title: &str) -> El {
    row()
        .w_full()
        .h(28.0)
        .pl(8.0)
        .center_y()
        .justify_between()
        .child(text(title.to_owned()).font(t.ty.ui_medium).color(t.c.text_base))
        .child(icon_button(t, &icons::CLOSE, "Fechar (Esc)", move |s, tx| leave(s, thread, tx, handoff::close)))
}

fn running(s: &State, t: Look, thread: ThreadId, action: Action) -> El {
    let branch = branch(s, thread);
    let doing = match action {
        Action::Deliver(Delivery::PullRequest) => "Commitando e abrindo o PR".to_owned(),
        Action::Deliver(Delivery::Merge) => "Commitando e fazendo o merge na main".to_owned(),
        Action::Push => format!("Commitando e enviando {branch}"),
        Action::Pull => format!("Trazendo as mudanças do remoto para {branch}"),
        Action::PushMain => "Enviando a main".to_owned(),
    };
    row()
        .key("running")
        .role("status")
        .w_full()
        .min_h(52.0)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .child(state_mark(t, &ThreadState::Working))
        .child(text(doing).font(t.ty.ui).color(t.c.text_base).min_w(0.0).wrap_anywhere())
}

fn done(s: &State, t: Look, thread: ThreadId, action: Action, result: &str) -> El {
    let link = result.trim().starts_with("https://") || result.trim().starts_with("http://");
    // Without `gh`, the result is the page where the user finishes the PR.
    let created = result.contains("/pull/") || result.contains("/merge_requests/") && !result.contains("/merge_requests/new");
    let (title, detail) = match action {
        Action::Deliver(Delivery::PullRequest) if link && !created => {
            ("Branch enviada. Falta criar o PR no navegador.", String::new())
        }
        Action::Deliver(Delivery::PullRequest) => ("PR aberto", String::new()),
        Action::Deliver(Delivery::Merge) if handoff::has_remote(s, thread) => {
            ("Merge feito", format!("{} Ela ainda não foi enviada ao remoto.", sentence(result)))
        }
        Action::Deliver(Delivery::Merge) => ("Merge feito", sentence(result)),
        Action::Push => (
            "Branch enviada",
            format!("{result} está no remoto. No outro PC, abra uma nova thread e escolha \u{201c}Continuar de uma branch\u{201d}."),
        ),
        Action::Pull => ("Mudanças do remoto trazidas", format!("{result} tem o que foi feito nos dois PCs.")),
        Action::PushMain => ("Main enviada", "O remoto já tem esta entrega.".to_owned()),
    };
    let mut words = words(t, title);
    if link {
        words = words.child(address(t, result.trim()));
    }
    if !detail.is_empty() {
        words = words.child(text(detail).font(t.ty.text_small).color(t.c.text_muted).w_full().wrap_anywhere().selectable(true));
    }
    let button = |label: &str| Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Small);
    let next = match action {
        Action::Deliver(Delivery::PullRequest) if link => {
            let url = result.trim().to_owned();
            let label = if created { "Abrir no navegador" } else { "Criar no navegador" };
            Some(
                button(label)
                    .leading_with(|ink| icon(&icons::EXTERNAL, 14.0).color(ink))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if tx.open_url(&url).is_err() {
                            s.error = Some(format!("Não deu para abrir {url}"));
                        }
                    }),
            )
        }
        Action::Deliver(Delivery::Merge) if handoff::has_remote(s, thread) => Some(
            button("Enviar a main")
                .leading_with(|ink| icon(&icons::UPLOAD, 14.0).color(ink))
                .on_press(move |s: &mut State| handoff::run(s, thread, Action::PushMain)),
        ),
        Action::Pull => Some(button("Subir").disabled(handoff::busy(s, thread).is_some()).on_press(move |s: &mut State| handoff::run(s, thread, Action::Push))),
        _ => None,
    };
    outcome(t, thread, icon(&icons::CHECK, 16.0).color(t.done), words)
        .role("status")
        .children(next.map(|b| row().pl(34.0).pr(8.0).child(b.build(t))))
}

/// The address of the PR and a way to copy it.
fn address(t: Look, url: &str) -> El {
    let copy = CopyButton::new(url)
        .icon(&icons::COPY)
        .copied_icon(&icons::CHECK)
        .copied_color(t.c.text_base)
        .label("Copiar endereço")
        .copied_label("Copiado")
        .control_size(ControlSize::Mini)
        .build(t);
    let short = url.trim_start_matches("https://").to_owned();
    row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(
            row()
                .min_w(0.0)
                .shrink()
                .child(text(short).font(t.ty.small.mono()).color(t.working).truncate_middle().help_when_truncated(url.to_owned())),
        )
        .child(copy)
}

fn failed(s: &State, t: Look, thread: ThreadId, action: Action, error: &str) -> El {
    let title = match action {
        Action::Deliver(_) => "A entrega parou",
        Action::Push => "A branch não foi enviada",
        Action::Pull => "As mudanças do remoto não entraram",
        Action::PushMain => "A main não foi enviada. O merge continua neste PC.",
    };
    let words = words(t, title).child(reason(t, error, t.c.text_muted));
    let busy = handoff::busy(s, thread);
    let button = |label: &str, next: Action| {
        let button = Button::new(label)
            .disabled(busy.is_some() && next != Action::PushMain)
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut State| handoff::run(s, thread, next))
            .build(t)
            .key(label.to_owned());
        match busy {
            Some(why) => button.help(why),
            None => button,
        }
    };
    let next = if handoff::is_conflict(error) {
        resolve(t, thread, action, error)
    } else if action == Action::Push && handoff::is_diverged(error) {
        button("Trazer mudanças do remoto", Action::Pull)
    } else {
        button("Tentar de novo", action)
    };
    outcome(t, thread, icon(&icons::ALERT, 16.0).color(t.failed), words)
        .role("alert")
        .child(row().pl(34.0).pr(8.0).child(next))
}

fn resolve(t: Look, thread: ThreadId, action: Action, error: &str) -> El {
    let error = error.to_owned();
    Button::new("Pedir ao agente para resolver")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut State| handoff::ask_to_resolve(s, thread, action, &error))
        .build(t)
        .key("resolve")
}

/// How a step ended: a sign, the words, and the way to close it.
fn outcome(t: Look, thread: ThreadId, mark: El, words: El) -> El {
    col().key("outcome").w_full().px(8.0).pt(10.0).pb(12.0).gap(10.0).child(
        row()
            .w_full()
            .pl(8.0)
            .gap(10.0)
            .child(row().h(28.0).center_y().child(mark))
            .child(words)
            .child(icon_button(t, &icons::CLOSE, "Dispensar", move |s, tx| leave(s, thread, tx, handoff::close))),
    )
}

fn words(t: Look, title: &str) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .py(4.0)
        .gap(4.0)
        .child(text(title.to_owned()).font(t.ty.ui_medium).color(t.c.text_base).w_full().wrap())
}

/// The error above the form.
fn problem(t: Look, error: &str) -> El {
    row()
        .key("problem")
        .role("alert")
        .w_full()
        .gap(10.0)
        .child(row().h(20.0).center_y().child(icon(&icons::ALERT, 16.0).color(t.failed)))
        .child(col().grow(1.0).min_w(0.0).child(reason(t, error, t.c.text_base)))
}

/// What git said, which may be long.
fn reason(t: Look, error: &str, ink: Color) -> El {
    let words = text(error.trim().to_owned()).font(t.ty.text_small).color(ink).w_full().wrap_anywhere().selectable(true);
    col().w_full().max_h(120.0).child(popover::fit_scroll(col().w_full().child(words)))
}

fn sentence(words: &str) -> String {
    let words = words.trim().trim_end_matches('.');
    if words.is_empty() { String::new() } else { format!("{words}.") }
}

fn branch(s: &State, thread: ThreadId) -> String {
    let worktree = s.thread(thread).and_then(|t| t.worktree.as_ref());
    worktree.map_or_else(|| "a branch".to_owned(), |w| w.branch.clone())
}
