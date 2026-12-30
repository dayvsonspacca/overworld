//! Projects, threads and worktrees of the demo.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use overworld_core::engine::AgentStatus;
use overworld_core::model::{
    CleanupReason, Message, Model, Project, ProjectId, Settings, Thread, ThreadId, ThreadState, Timestamp, Usage,
    Worktree, WorktreeInfo,
};

use overworld_core::skill::{Skill, SkillId};

use super::chat;

const MODELS: [(&str, &str); 4] =
    [("opus", "Opus 5.6"), ("sonnet", "Sonnet 5.6"), ("haiku", "Haiku 5.5"), ("fable", "Fable 5")];

/// The model the agent uses when nobody chooses.
pub const USUAL_MODEL: &str = MODELS[0].0;

pub fn models() -> Vec<Model> {
    MODELS.map(|(id, name)| Model { id: id.into(), name: name.into() }).to_vec()
}

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

pub struct Data {
    pub projects: Vec<Project>,
    pub threads: Vec<Thread>,
    pub messages: HashMap<ThreadId, Vec<Message>>,
    pub worktrees: Vec<WorktreeInfo>,
    pub agent: AgentStatus,
    pub settings: Settings,
    pub models: Vec<Model>,
    /// Every version of each one, in order.
    pub skills: Vec<Skill>,
    pub deleted_skills: HashSet<SkillId>,
    /// Projects taken off the list. Everything about them stays.
    pub removed: HashSet<ProjectId>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            threads: Vec::new(),
            messages: HashMap::new(),
            worktrees: Vec::new(),
            agent: AgentStatus::SignedOut,
            settings: Settings::default(),
            models: Vec::new(),
            skills: Vec::new(),
            deleted_skills: HashSet::new(),
            removed: HashSet::new(),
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
        seed(0, "Login screen", WaitingForUser, 2 * MINUTE, Some("login-screen")),
        seed(0, "Cart loses items on reload", Working, 20_000, Some("cart-loses-items")),
        seed(1, "Gate refuses worktrees made by the agent", Finished, 14 * MINUTE, Some("gate-worktree")),
        seed(2, "Pix webhook arrives twice", ThreadState::Failed("the connection to the agent dropped".into()), 48 * MINUTE, Some("pix-duplicate")),
        seed(0, "Replace Webpack with Vite", Idle, 3 * HOUR, Some("vite")),
        seed(1, "How does Rune draw text?", Idle, 5 * HOUR, None),
        seed(2, "Monthly report as CSV", WaitingForUser, 7 * HOUR, Some("monthly-csv")),
        seed(3, "Shell shortcuts for the laptop", Idle, DAY + 2 * HOUR, None),
        seed(1, "Measure memory with 20 open threads", Idle, 2 * DAY, Some("measure-memory")),
        seed(0, "Slow product page on phones", Idle, 4 * DAY, Some("slow-product")),
        seed(2, "Upgrade to Axum 0.9", Idle, 16 * DAY, Some("axum-0-9")),
    ]
}

impl Data {
    #[must_use]
    pub fn sample(now: Timestamp) -> Self {
        let home = PathBuf::from("/home/ana/Projects");
        let project = |name: &str, remote: bool| Project {
            id: ProjectId::new(),
            name: name.into(),
            path: home.join(name),
            remote: remote.then(|| format!("github.com/ana/{name}")),
        };
        let projects = vec![
            project("web-shop", true),
            project("overworld", true),
            project("payments-api", true),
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
                model: Some(USUAL_MODEL.into()),
                worktree: seed.branch.map(|b| worktree(&project.name, b)),
                updated_at: at,
                usage: Some(Usage { context_used: 18_000 + 9_500 * i as u64, context_size: 200_000 }),
            });
        }
        let worktrees = worktrees(&projects, &threads);
        Self {
            projects,
            threads,
            messages,
            worktrees,
            agent: AgentStatus::Ready,
            models: models(),
            skills: super::skills::sample(now),
            ..Self::default()
        }
    }
}

fn worktree(project: &str, branch: &str) -> Worktree {
    Worktree {
        path: PathBuf::from(format!("/home/ana/.local/share/overworld/worktrees/{project}/{branch}")),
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
            path: PathBuf::from("/home/ana/Projects/web-shop-test"),
            branch: "old-test".into(),
            base: "a81d03b".into(),
        },
        size_bytes: 903 * MB,
        uncommitted_files: 3,
        unpushed_commits: 1,
        cleanup: Some(CleanupReason::Abandoned { days: 41 }),
    });
    rows
}
