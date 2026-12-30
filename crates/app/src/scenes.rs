//! Named states for snapshots: `overworld --scene NAME --snap out.png`.

use overworld_core::engine::Event;
use overworld_core::model::{ThreadState, Tool};

use crate::demo;
use crate::screens::{new_thread, shell};
use crate::state::State;

type Scene = (&'static str, fn(&mut State));

pub const ALL: &[Scene] = &[
    ("home", |_| {}),
    ("home-rail", |s| shell::toggle_sidebar(s)),
    ("home-loading", |s| *s = demo::loading_state()),
    ("home-empty", |s| {
        s.threads.clear();
        s.new_thread.draft.focused = true;
    }),
    ("home-error", |s| s.apply(Event::Error("Não deu para ler o banco de dados: o disco está cheio.".into()))),
    ("home-others", |s| {
        wait_for_user(s, &["Atalhos", "Medir", "Atualizar"]);
        s.home.others_open = true;
    }),
    ("first-use", |s| *s = demo::first_use_state()),
    ("new-thread", |s| new_thread::start(s, None)),
    ("chat", |s| open(s, "Tela de login")),
    ("chat-working", |s| open(s, "Carrinho")),
    ("chat-failed", |s| open(s, "Webhook")),
    ("chat-plain", |s| open(s, "Como o Rune")),
    ("explorer", |s| tool(s, Tool::Explorer)),
    ("worktree", |s| tool(s, Tool::Worktree)),
    ("review", |s| tool(s, Tool::Review)),
];

fn wait_for_user(s: &mut State, titles: &[&str]) {
    for x in &mut s.threads {
        if titles.iter().any(|title| x.title.starts_with(title)) {
            x.state = ThreadState::WaitingForUser;
        }
    }
}

fn open(s: &mut State, title: &str) {
    if let Some(id) = demo::thread_named(s, title) {
        s.open_thread(id);
    }
    s.pump();
}

fn tool(s: &mut State, tool: Tool) {
    open(s, "Tela de login");
    shell::show_tool(s, tool);
    s.pump();
}
