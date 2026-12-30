//! System notifications, and what a click on one does.

use overworld_core::model::ThreadId;
use rune::{AppHandle, Tx};
use rune_notify::{Click, Identity, Notification};

use crate::state::State;

/// Windows hands a click back as a link on this scheme.
pub const SCHEME: &str = "overworld";
const THREAD: &str = "thread";

pub fn register(app_id: &str) {
    // Without an identity there are no notifications, and everything else works.
    let _ = rune_notify::register(&Identity::new(app_id, "Overworld").activation(SCHEME));
    rune_notify::prepare();
}

fn id(thread: ThreadId) -> String {
    thread.0.to_string()
}

pub fn thread(thread: ThreadId, title: &str, body: &str) {
    rune_notify::post(&Notification::new(id(thread), title).body(body).info(THREAD, id(thread)));
}

pub fn withdraw(thread: ThreadId) {
    rune_notify::remove(&[&id(thread)]);
}

pub fn still_running(in_tray: bool) {
    let body = if in_tray {
        "Os agentes seguem trabalhando. Volte pelo ícone na bandeja, que também tem “Sair”."
    } else {
        "Os agentes seguem trabalhando. Para voltar, abra o Overworld de novo ou clique aqui. “Sair” fica no menu da sidebar."
    };
    rune_notify::post(&Notification::new("closed", "O Overworld continua aberto").body(body));
}

pub fn on_click(handle: AppHandle<State>) {
    rune_notify::on_click(move |click: Click| {
        match click.activation_token() {
            Some(token) => handle.activate(token.to_owned()),
            None => handle.open(),
        }
        handle.update(move |s: &mut State, tx| clicked(s, &click, tx));
    });
}

pub fn opened_by_link(s: &mut State, url: &str, tx: &mut Tx) {
    if let Some(click) = rune_notify::click_from_url(url) {
        clicked(s, &click, tx);
    }
    if let Some(handle) = &s.desktop.handle {
        handle.open();
    }
}

fn clicked(s: &mut State, click: &Click, tx: &mut Tx) {
    let thread = click.get(THREAD).and_then(|wanted| s.threads.iter().find(|t| id(t.id) == wanted)).map(|t| t.id);
    if let Some(thread) = thread {
        s.open_thread(thread);
        super::run(s, tx);
    }
}
