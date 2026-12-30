//! Named states for snapshots: `overworld --scene NAME --snap out.png`.

use overworld_core::engine::{AgentStatus, Command, Event};
use overworld_core::model::{Thread, ThreadId, ThreadState, Tool};
use rune::Tx;

use crate::{demo, desktop};
use crate::screens::chat::samples;
use crate::screens::review::samples as review;
use crate::screens::{explorer, new_thread, shell, worktree};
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
    ("home-many", |s| {
        let many: Vec<_> = s.threads.iter().take(9).cloned().collect();
        let project = s.projects[0].id;
        s.threads.extend(many.into_iter().map(|t| Thread { id: ThreadId::new(), project, ..t }));
    }),
    ("quit", quit),
    ("quit-idle", |s| {
        for x in &mut s.threads {
            x.state = ThreadState::Idle;
        }
        quit(s);
    }),
    ("quit-checking", |s| {
        desktop::request_quit(s, &mut Tx::default());
    }),
    ("stopped", |s| s.fatal = Some("Não deu para abrir o banco de dados: o disco está cheio (os error 28)".into())),
    ("chat-error", |s| {
        open(s, "Tela de login");
        s.apply(Event::Error("Não deu para trocar o modelo: o agente não respondeu.".into()));
    }),
    ("first-use", |s| first_use(s, AgentStatus::SignedOut)),
    ("first-use-downloading", |s| first_use(s, AgentStatus::Downloading { percent: 42 })),
    ("first-use-ready", |s| first_use(s, AgentStatus::Ready)),
    ("first-use-unavailable", |s| {
        first_use(s, AgentStatus::Unavailable("não deu para baixar: sem conexão com a internet.".into()));
    }),
    ("signed-out", |s| s.apply(Event::Agent(AgentStatus::SignedOut))),
    ("new-thread", |s| new_thread::start(s, None)),
    ("new-thread-branches", |s| branches(s, "loja-web")),
    ("new-thread-refused", |s| {
        new_thread::start(s, None);
        new_thread::add_folder(s, "/home/dayvson/Downloads".into());
        s.pump();
    }),
    ("new-thread-no-remote", |s| branches(s, "dotfiles")),
    ("chat", |s| open(s, "Tela de login")),
    ("chat-working", |s| open(s, "Carrinho")),
    ("chat-failed", |s| open(s, "Webhook")),
    ("chat-plain", |s| open(s, "Como o Rune")),
    ("chat-chosen", |s| chat(s, "Tela de login", samples::chosen)),
    ("chat-answered", |s| chat(s, "Tela de login", samples::answered)),
    ("chat-groups", |s| chat(s, "Tela de login", samples::groups)),
    ("chat-unfolded", |s| chat(s, "Tela de login", samples::unfolded)),
    ("chat-models", |s| chat(s, "Como o Rune", samples::models)),
    ("chat-citing", |s| chat(s, "Como o Rune", samples::citing)),
    ("chat-draft", |s| chat(s, "Tela de login", samples::draft)),
    ("chat-offered", |s| chat(s, "Carrinho", samples::offered)),
    ("chat-sent", |s| chat(s, "Portão", samples::sent)),
    ("chat-long", |s| chat(s, "Tela de login", samples::long)),
    ("chat-empty", |s| chat(s, "Como o Rune", samples::empty)),
    ("chat-loading", |s| chat(s, "Como o Rune", samples::loading)),
    ("explorer", |s| explorer(s, |s| explorer::samples::opened(s, &["src/sessao.rs", "src/telas/login.rs"]))),
    ("explorer-none", |s| tool(s, Tool::Explorer)),
    ("explorer-main", |s| {
        open(s, "Como o Rune");
        shell::show_tool(s, Tool::Explorer);
        s.pump();
        explorer::samples::opened(s, &["README.md"]);
    }),
    ("explorer-unreadable", |s| explorer(s, |s| explorer::samples::opened(s, &["assets/logo.svg", "Cargo.toml"]))),
    ("explorer-tabs", |s| {
        explorer(s, |s| {
            let files = ["src/telas/mod.rs", "Cargo.toml", "README.md", "src/sessao.rs", "src/telas/login.rs", "tests/sessao.rs", "web/carrinho.ts"];
            explorer::samples::opened(s, &files);
        });
    }),
    ("explorer-filter", |s| explorer(s, |s| explorer::samples::filtered(s, "ses"))),
    ("explorer-no-match", |s| explorer(s, |s| explorer::samples::filtered(s, "webpack"))),
    ("explorer-loading", |s| explorer(s, explorer::samples::loading)),
    ("explorer-unlisted", |s| explorer(s, explorer::samples::unlisted)),
    ("explorer-long", |s| explorer(s, explorer::samples::long)),
    ("worktree", |s| tool(s, Tool::Worktree)),
    ("worktree-selected", |s| worktree(s, worktree::samples::selected)),
    ("worktree-asking", |s| worktree(s, worktree::samples::asking)),
    ("worktree-checking", |s| worktree(s, worktree::samples::checking)),
    ("worktree-running", |s| worktree(s, worktree::samples::running)),
    ("worktree-done", |s| worktree(s, worktree::samples::done)),
    ("worktree-refused", |s| worktree(s, worktree::samples::refused)),
    ("worktree-loading", |s| worktree(s, worktree::samples::loading)),
    ("worktree-none", |s| worktree(s, worktree::samples::none)),
    ("review", |s| tool(s, Tool::Review)),
    ("review-split", |s| review(s, review::split)),
    ("review-comment", |s| review(s, review::comment)),
    ("review-many", |s| review(s, review::many)),
    ("review-files", |s| review(s, review::file_list)),
    ("review-deliver", |s| review(s, review::form)),
    ("review-running", |s| review(s, review::running)),
    ("review-pr", |s| review(s, review::request)),
    ("review-merged", |s| review(s, review::merged)),
    ("review-conflict", |s| review(s, review::conflict)),
    ("review-long-error", |s| review(s, review::long_error)),
    ("review-diverged", |s| review(s, review::diverged)),
    ("review-loading", |s| review(s, review::loading)),
    ("review-failed", |s| review(s, review::failed)),
    ("review-unchanged", |s| review(s, review::unchanged)),
    ("review-no-worktree", |s| {
        open(s, "Como o Rune");
        shell::show_tool(s, Tool::Review);
    }),
];

fn quit(s: &mut State) {
    desktop::request_quit(s, &mut Tx::default());
    s.pump();
}

fn first_use(s: &mut State, claude: AgentStatus) {
    *s = demo::first_use_state();
    s.apply(Event::Agent(claude));
}

fn branches(s: &mut State, project: &str) {
    let id = s.projects.iter().find(|p| p.name == project).map(|p| p.id);
    new_thread::start(s, id);
    new_thread::show_branches(s);
    s.pump();
}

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

fn chat(s: &mut State, title: &str, then: fn(&mut State)) {
    open(s, title);
    then(s);
}

/// The Explorer with the thread's diff known, as when Review has been open.
fn explorer(s: &mut State, then: fn(&mut State)) {
    tool(s, Tool::Explorer);
    if let Some(thread) = s.current().map(|t| t.id) {
        s.send(Command::LoadDiff { thread });
        s.pump();
    }
    then(s);
}

fn worktree(s: &mut State, then: fn(&mut State)) {
    tool(s, Tool::Worktree);
    then(s);
}

fn tool(s: &mut State, tool: Tool) {
    open(s, "Tela de login");
    shell::show_tool(s, tool);
    s.pump();
}

fn review(s: &mut State, then: fn(&mut State)) {
    tool(s, Tool::Review);
    then(s);
}
