//! Projects, threads and worktrees of the demo.

use std::collections::HashMap;
use std::path::PathBuf;

use overworld_core::engine::AgentStatus;
use overworld_core::model::{
    CleanupReason, Message, Project, ProjectId, Thread, ThreadId, ThreadState, Timestamp, Usage,
    Worktree, WorktreeInfo,
};

use super::chat;

pub const MODELS: [&str; 4] = ["Claude Opus 5.6", "Claude Sonnet 5.6", "Claude Haiku 5.5", "Claude Fable 5"];

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

pub struct Data {
    pub projects: Vec<Project>,
    pub threads: Vec<Thread>,
    pub messages: HashMap<ThreadId, Vec<Message>>,
    pub worktrees: Vec<WorktreeInfo>,
    pub agent: AgentStatus,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            threads: Vec::new(),
            messages: HashMap::new(),
            worktrees: Vec::new(),
            agent: AgentStatus::SignedOut,
        }
    }
}

struct Seed {
    project: usize,
    title: &'static str,
    state: ThreadState,
    age: i64,
    branch: Option<&'static str>,
}

fn seeds() -> Vec<Seed> {
    use ThreadState::{Finished, Idle, WaitingForUser, Working};
    let seed = |project, title, state, age, branch| Seed { project, title, state, age, branch };
    vec![
        seed(0, "Tela de login", WaitingForUser, 2 * MINUTE, Some("tela-de-login")),
        seed(0, "Carrinho perde itens ao recarregar", Working, 20_000, Some("carrinho-perde-itens")),
        seed(1, "Portão recusa worktree criada pelo agente", Finished, 14 * MINUTE, Some("portao-worktree")),
        seed(2, "Webhook do Pix chega duplicado", ThreadState::Failed("a conexão com o Claude caiu".into()), 48 * MINUTE, Some("pix-duplicado")),
        seed(0, "Trocar Webpack por Vite", Idle, 3 * HOUR, Some("vite")),
        seed(1, "Como o Rune desenha texto?", Idle, 5 * HOUR, None),
        seed(2, "Relatório mensal em CSV", WaitingForUser, 7 * HOUR, Some("relatorio-csv")),
        seed(3, "Atalhos do Hyprland para o notebook", Idle, DAY + 2 * HOUR, None),
        seed(1, "Medir memória com 20 threads abertas", Idle, 2 * DAY, Some("medir-memoria")),
        seed(0, "Página de produto lenta no celular", Idle, 4 * DAY, Some("produto-lento")),
        seed(2, "Atualizar para o Axum 0.9", Idle, 16 * DAY, Some("axum-0-9")),
    ]
}

impl Data {
    #[must_use]
    pub fn sample(now: Timestamp) -> Self {
        let home = PathBuf::from("/home/dayvson/Projetos");
        let project = |name: &str, remote: bool| Project {
            id: ProjectId::new(),
            name: name.into(),
            path: home.join(name),
            remote: remote.then(|| format!("github.com/dayvson/{name}")),
        };
        let projects = vec![
            project("loja-web", true),
            project("overworld", true),
            project("api-pagamentos", true),
            project("dotfiles", false),
        ];
        let mut threads = Vec::new();
        let mut messages = HashMap::new();
        for (i, seed) in seeds().into_iter().enumerate() {
            let project = &projects[seed.project];
            let id = ThreadId::new();
            let at = now - seed.age;
            messages.insert(id, chat::conversation(seed.title, at));
            threads.push(Thread {
                id,
                project: project.id,
                parent: None,
                title: seed.title.into(),
                state: seed.state,
                model: Some(MODELS[0].into()),
                worktree: seed.branch.map(|b| worktree(&project.name, b)),
                updated_at: at,
                usage: Some(Usage { context_used: 18_000 + 9_500 * i as u64, context_size: 200_000 }),
            });
        }
        let worktrees = worktrees(&projects, &threads);
        Self { projects, threads, messages, worktrees, agent: AgentStatus::Ready }
    }
}

fn worktree(project: &str, branch: &str) -> Worktree {
    Worktree {
        path: PathBuf::from(format!("/home/dayvson/.local/share/overworld/worktrees/{project}/{branch}")),
        branch: format!("overworld/{branch}"),
        base: "4f2c9e1".into(),
    }
}

fn worktrees(projects: &[Project], threads: &[Thread]) -> Vec<WorktreeInfo> {
    const MB: u64 = 1024 * 1024;
    let sizes = [412, 388, 2_310, 1_740, 655, 1_020, 2_150, 401, 1_690];
    let mut rows: Vec<WorktreeInfo> = threads
        .iter()
        .filter_map(|t| t.worktree.clone().map(|w| (t, w)))
        .enumerate()
        .map(|(i, (t, worktree))| WorktreeInfo {
            project: t.project,
            thread: Some(t.id),
            uncommitted_files: match i { 0 => 4, 1 => 2, 5 => 1, _ => 0 },
            unpushed_commits: match i { 0 => 2, 2 => 3, 6 => 5, _ => 0 },
            cleanup: match i {
                4 => Some(CleanupReason::Merged),
                8 => Some(CleanupReason::Abandoned { days: 16 }),
                _ => None,
            },
            worktree,
            size_bytes: sizes[i % sizes.len()] * MB,
        })
        .collect();
    rows.push(WorktreeInfo {
        project: projects[0].id,
        thread: None,
        worktree: Worktree {
            path: PathBuf::from("/home/dayvson/Projetos/loja-web-teste"),
            branch: "teste-antigo".into(),
            base: "a81d03b".into(),
        },
        size_bytes: 903 * MB,
        uncommitted_files: 3,
        unpushed_commits: 1,
        cleanup: Some(CleanupReason::Abandoned { days: 41 }),
    });
    rows
}
