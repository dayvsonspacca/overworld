//! Claude Code, through the ACP adapter that brings its CLI.

mod actions;
mod auth;
mod calls;
mod environment;
mod hook;
mod package;

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use agent_client_protocol::v1::schema::{self as acp, Meta};
use anyhow::{Context, Result};
use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::process::Command;

pub(super) use self::hook::run_hook;
use self::package::Executables;
use super::{Backend, Progress};
use crate::adapter::{Act, Adapter, Briefing, Guard, Refusal};
use crate::gate::Intent;
use crate::process::lock;
use crate::{Agent, install};

/// Otherwise the agent only finds a tool through a search, and does not think of it.
pub(super) const ALWAYS_LOAD: &str = "anthropic/alwaysLoad";

pub(super) struct Claude;

impl Adapter for Claude {
    fn can_block(&self) -> bool {
        true
    }

    fn opening(&self, guard: Option<&Guard>, briefing: &Briefing) -> Meta {
        let mut settings = json!({
            "autoMemoryEnabled": false,
            // The other sessions of the user: neither seen nor heard. `SendMessage`
            // stays, because subagents need it too.
            "permissions": { "deny": ["ListAgents"] },
            "crossSessionInbound": "refuse",
            // Only the skills of the user. The first option leaves one behind.
            "disableBundledSkills": true,
            "skillOverrides": { "plugin-authoring": "off" },
            // The text of a skill could have commands that run before the gate sees them.
            "disableSkillShellExecution": true,
        });
        if let Some(guard) = guard {
            // The settings of a project could turn ours off.
            settings["disableAllHooks"] = false.into();
            settings["hooks"] = hook::settings(guard);
        }
        let skills = briefing.skills.iter().map(|folder| json!({ "type": "local", "path": folder }));
        let options = json!({
            // Only the instructions of the project, and nothing installed on the machine.
            "settingSources": ["project"],
            "strictMcpConfig": true,
            "allowDangerouslySkipPermissions": false,
            "settings": settings,
            "plugins": skills.collect::<Vec<_>>(),
        });
        let mut meta = Meta::new();
        meta.insert("claudeCode".into(), json!({ "options": options }));
        // Otherwise a conversation that is resumed goes on with the skills it had before.
        meta.insert("systemPrompt".into(), json!({ "snapshot": false }));
        meta
    }

    fn skill_call(&self, name: &str) -> String {
        format!("/skill:{name}")
    }

    fn intent(&self, input: &Value) -> Intent {
        actions::intent(input)
    }

    fn asking_mode(&self) -> Option<&'static str> {
        Some("default")
    }

    fn tool_name<'a>(&self, meta: Option<&'a Meta>) -> Option<&'a str> {
        calls::name(meta)
    }

    fn act(&self, call: &acp::ToolCall) -> Act {
        calls::act(call)
    }

    fn title(&self, call: &acp::ToolCall) -> Option<Cow<'static, str>> {
        calls::title(call)
    }

    fn refusal(&self, meta: Option<&Meta>) -> Option<Refusal> {
        calls::refusal(meta)
    }

    fn refusal_reason<'a>(&self, text: &'a str) -> &'a str {
        calls::refusal_reason(text)
    }
}

/// What was downloaded to the folder of the IDE.
pub(super) struct Installation {
    data_dir: PathBuf,
    installed: Arc<Mutex<Option<Executables>>>,
}

impl Installation {
    pub(super) fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            installed: Arc::default(),
        }
    }

    /// One at a time, even if whoever asked gave up: the second finds it installed.
    fn executables(&self, progress: Progress) -> BoxFuture<'static, Result<Executables>> {
        let (data_dir, installed) = (self.data_dir.clone(), self.installed.clone());
        let find = move || {
            let mut installed = lock(&installed);
            if let Some(executables) = installed.as_ref() {
                return Ok(executables.clone());
            }
            let folder = install::ensure(&data_dir, &package::PACKAGE, |percent| progress(percent))?;
            Ok(installed.insert(Executables::inside(&folder)).clone())
        };
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(find).await;
            found.context("An internal task failed")?
        })
    }

    fn quietly(&self) -> BoxFuture<'static, Result<Executables>> {
        self.executables(Arc::new(|_| {}))
    }
}

impl Backend for Installation {
    fn install(&self, progress: Progress) -> BoxFuture<'static, Result<()>> {
        let executables = self.executables(progress);
        Box::pin(async move { executables.await.map(drop) })
    }

    fn signed_in(&self) -> BoxFuture<'static, Result<bool>> {
        let executables = self.quietly();
        Box::pin(async move { auth::signed_in(&executables.await?.cli).await })
    }

    fn sign_in(&self) -> BoxFuture<'static, Result<()>> {
        let executables = self.quietly();
        Box::pin(async move { auth::sign_in(&executables.await?.cli).await })
    }

    fn start(&self) -> BoxFuture<'static, Result<Agent>> {
        let executables = self.quietly();
        Box::pin(async move {
            let Executables { acp, cli } = executables.await?;
            let mut command = Command::new(&acp);
            environment::clean(&mut command);
            command.env("CLAUDE_CODE_EXECUTABLE", cli);
            // Not the folder of any project: the sessions say theirs.
            if let Some(folder) = acp.parent() {
                command.current_dir(folder);
            }
            Agent::start(command, &Claude).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_only_has_what_belongs_to_the_project() {
        let guard = Guard {
            exe: "/ide".into(),
            args: vec!["hook".into()],
        };
        for guard in [None, Some(&guard)] {
            let meta = Claude.opening(guard, &Briefing::default());
            assert_eq!(meta["claudeCode"]["options"]["plugins"], json!([]));
            let options = &meta["claudeCode"]["options"];
            assert_eq!(options["settingSources"], json!(["project"]));
            assert_eq!(options["allowDangerouslySkipPermissions"], json!(false));
            assert_eq!(options["settings"]["autoMemoryEnabled"], json!(false));
            let hook = options["settings"].pointer("/hooks/PreToolUse/0/hooks/0/command");
            assert_eq!(hook, guard.map(|_| json!("/ide")).as_ref());
        }
    }

    #[test]
    fn a_session_only_has_the_skills_of_the_user() {
        let briefing = Briefing { skills: Some("/data/skill".into()) };
        let meta = Claude.opening(None, &briefing);
        let options = &meta["claudeCode"]["options"];
        assert_eq!(options["plugins"], json!([{ "type": "local", "path": "/data/skill" }]));
        assert_eq!(options["settings"]["disableBundledSkills"], json!(true));
        assert_eq!(options["settings"]["disableSkillShellExecution"], json!(true));
        assert_eq!(meta["systemPrompt"], json!({ "snapshot": false }));
        // The name of the folder, which the engine chooses.
        assert_eq!(Claude.skill_call("rust"), "/skill:rust");
    }
}
