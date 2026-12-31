//! Named states for snapshots: `overworld --scene NAME --snap out.png`.

use overworld_core::engine::{AgentStatus, Command, Event, UpdateStatus};
use overworld_core::model::{
    Provider, PullRequestLink, PullRequestState, Thread, ThreadId, ThreadState, Tool,
};
use rune::Tx;

use crate::{demo, desktop};
use crate::screens::chat::samples;
use crate::screens::review::samples as review;
use crate::screens::settings::samples as settings;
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
    ("home-error", |s| s.apply(Event::Error { command: None, message: "Could not read the database: the disk is full.".into() })),
    ("home-others", |s| {
        wait_for_user(s, &["Shell shortcuts", "Measure", "Upgrade"]);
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
    ("stopped", |s| s.fatal = Some("Could not open the database: the disk is full (os error 28)".into())),
    ("chat-error", |s| {
        open(s, "Login screen");
        s.apply(Event::Error { command: None, message: "Could not change the model: the agent did not answer.".into() });
    }),
    ("chat-merged", |s| ending(s, PullRequestState::Merged, false)),
    ("chat-closed", |s| ending(s, PullRequestState::Merged, true)),
    ("chat-pull-request", |s| ending(s, PullRequestState::Open, false)),
    ("thread-menu", |s| {
        ending(s, PullRequestState::Open, false);
        s.ending.menu_open = true;
    }),
    ("close-refused", |s| {
        open(s, "Login screen");
        let thread = demo::thread_named(s, "Login screen").unwrap_or_else(ThreadId::new);
        let message = "The worktree has work that would be lost: 2 uncommitted file(s) and 0 unpushed commit(s).";
        s.apply(Event::Error { command: Some(Command::CloseThread { thread, discard_changes: false }), message: message.into() });
    }),
    ("delete-thread", |s| {
        open(s, "Login screen");
        s.ending.ask_delete(s.current().map(|t| t.id));
    }),
    ("sidebar-closed", |s| {
        ending(s, PullRequestState::Merged, true);
        s.shell.closed_projects.extend(s.projects.iter().map(|p| p.id));
    }),
    ("first-use", |s| first_use(s, AgentStatus::SignedOut)),
    ("first-use-downloading", |s| first_use(s, AgentStatus::Downloading { percent: 42 })),
    ("first-use-ready", |s| first_use(s, AgentStatus::Ready)),
    ("first-use-unavailable", |s| {
        first_use(s, AgentStatus::Unavailable("could not download: no internet connection.".into()));
    }),
    ("update", |s| s.apply(Event::Update(UpdateStatus::Available { version: "0.0.13".into() }))),
    ("update-installed", |s| s.apply(Event::Update(UpdateStatus::Installed { version: "0.0.13".into() }))),
    ("signed-out", |s| s.apply(Event::Agent { provider: Provider::default(), status: AgentStatus::SignedOut })),
    ("settings", settings::opened),
    ("settings-rail", |s| {
        shell::toggle_sidebar(s);
        settings::opened(s);
    }),
    ("settings-menu", |s| s.shell.menu_open = true),
    ("settings-signed-out", |s| {
        s.apply(Event::Agent { provider: Provider::default(), status: AgentStatus::SignedOut });
        settings::opened(s);
    }),
    ("settings-no-models", settings::no_models),
    ("settings-models", settings::models),
    ("settings-withdrawn", settings::withdrawn),
    ("settings-removing", settings::removing),
    ("settings-refused", settings::refused),
    ("settings-add-refused", |s| {
        settings::opened(s);
        new_thread::add_folder(s, "/home/ana/Downloads".into(), true);
        s.pump();
    }),
    ("settings-adding", |s| {
        settings::opened(s);
        new_thread::wait_for_project(s, "/home/ana/Projects/notes".into(), true);
    }),
    ("settings-many", settings::many),
    ("settings-long", settings::long),
    ("new-thread", |s| new_thread::start(s, None)),
    ("new-thread-branches", |s| branches(s, "web-shop")),
    ("new-thread-refused", |s| {
        new_thread::start(s, None);
        new_thread::add_folder(s, "/home/ana/Downloads".into(), true);
        s.pump();
    }),
    ("new-thread-no-remote", |s| branches(s, "dotfiles")),
    ("chat", |s| open(s, "Login screen")),
    ("chat-working", |s| open(s, "Cart")),
    ("chat-failed", |s| open(s, "Pix webhook")),
    ("chat-plain", |s| open(s, "How does Rune")),
    ("chat-chosen", |s| chat(s, "Login screen", samples::chosen)),
    ("chat-answered", |s| chat(s, "Login screen", samples::answered)),
    ("chat-groups", |s| chat(s, "Login screen", samples::groups)),
    ("chat-unfolded", |s| chat(s, "Login screen", samples::unfolded)),
    ("chat-models", |s| chat(s, "How does Rune", samples::models)),
    ("chat-citing", |s| chat(s, "How does Rune", samples::citing)),
    ("chat-draft", |s| chat(s, "Login screen", samples::draft)),
    ("chat-offered", |s| chat(s, "Cart", samples::offered)),
    ("chat-sent", |s| chat(s, "Gate", samples::sent)),
    ("chat-long", |s| chat(s, "Login screen", samples::long)),
    ("chat-empty", |s| chat(s, "How does Rune", samples::empty)),
    ("chat-loading", |s| chat(s, "How does Rune", samples::loading)),
    ("explorer", |s| explorer(s, |s| explorer::samples::opened(s, &["src/session.rs", "src/screens/login.rs"]))),
    ("explorer-none", |s| tool(s, Tool::Explorer)),
    ("explorer-main", |s| {
        open(s, "How does Rune");
        shell::show_tool(s, Tool::Explorer);
        s.pump();
        explorer::samples::opened(s, &["README.md"]);
    }),
    ("explorer-unreadable", |s| explorer(s, |s| explorer::samples::opened(s, &["assets/logo.svg", "Cargo.toml"]))),
    ("explorer-tabs", |s| {
        explorer(s, |s| {
            let files = ["src/screens/mod.rs", "Cargo.toml", "README.md", "src/session.rs", "src/screens/login.rs", "tests/session.rs", "web/cart.ts"];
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
        open(s, "How does Rune");
        shell::show_tool(s, Tool::Review);
    }),
];

fn quit(s: &mut State) {
    desktop::request_quit(s, &mut Tx::default());
    s.pump();
}

fn first_use(s: &mut State, status: AgentStatus) {
    *s = demo::first_use_state();
    s.apply(Event::Agent { provider: Provider::default(), status });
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

/// The thread "Login screen" with a pull request in `state`.
fn ending(s: &mut State, state: PullRequestState, closed: bool) {
    open(s, "Login screen");
    if let Some(mut thread) = s.current().cloned() {
        let url = "https://github.com/ana/web-shop/pull/42".to_owned();
        thread.pull_request = Some(PullRequestLink { url, state });
        thread.closed = closed;
        if closed {
            thread.worktree = None;
        }
        s.apply(Event::ThreadChanged(thread));
    }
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
    open(s, "Login screen");
    shell::show_tool(s, tool);
    s.pump();
}

fn review(s: &mut State, then: fn(&mut State)) {
    tool(s, Tool::Review);
    then(s);
}
