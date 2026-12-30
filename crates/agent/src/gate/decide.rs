//! The rules by tool.

use serde_json::Value;

use super::ground::{Change, Ground, worktree_is_ours};
use super::place::Machine;
use super::syntax::Dialect;
use super::{Decision, Scope, command};

/// Decides on the JSON that Claude Code gives to a `PreToolUse` hook. Changes nothing, but looks
/// at the disk to follow links and to know the current branch.
pub fn decide(hook_input: &Value, scope: &Scope) -> Decision {
    decide_on(&Machine::current(), hook_input, scope)
}

pub(super) fn decide_on(machine: &Machine, hook_input: &Value, scope: &Scope) -> Decision {
    let text = |key: &str| hook_input.get(key).and_then(Value::as_str);
    let input = |key: &str| hook_input.pointer("/tool_input")?.get(key)?.as_str();

    let ground = Ground::new(machine, scope, text("scratchpad_dir"));
    let folder = text("cwd").map_or_else(
        || ground.base().clone(),
        |cwd| machine.place(cwd, ground.base()),
    );
    let run = |dialect| match input("command") {
        Some(command) => command::judge(&ground, command, dialect, &folder),
        None => unreadable(),
    };

    match text("tool_name").unwrap_or_default() {
        "" => unreadable(),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            match input("file_path").or_else(|| input("notebook_path")) {
                Some(path) => ground.change(&machine.place(path, &folder), Change::Write),
                None => unreadable(),
            }
        }
        "Bash" => run(Dialect::Posix),
        "PowerShell" => run(Dialect::PowerShell),
        "Monitor" if input("command").is_some() => run(Dialect::Posix),
        "Monitor" => {
            Decision::Ask("The agent is about to follow an address on the internet.".into())
        }
        "EnterWorktree" | "ExitWorktree" => worktree_is_ours(&ground),
        "Agent" | "Task" => match input("isolation") {
            Some("worktree") => worktree_is_ours(&ground),
            Some("remote") => Decision::Ask(
                "The agent is about to start a subagent outside this computer.".into(),
            ),
            _ => Decision::Allow,
        },
        "Read"
        | "Glob"
        | "Grep"
        | "LS"
        | "LSP"
        | "NotebookRead"
        | "WebFetch"
        | "WebSearch"
        | "TodoWrite"
        | "TodoRead"
        | "AskUserQuestion"
        | "ToolSearch"
        | "Skill"
        | "EnterPlanMode"
        | "ExitPlanMode"
        | "BashOutput"
        | "KillShell"
        | "SendMessage"
        | "SubagentHandback"
        | "ReportFindings"
        | "ListMcpResourcesTool"
        | "ReadMcpResourceTool"
        | "ReadMcpResourceDirTool"
        | "WaitForMcpServers"
        | "CronList" => Decision::Allow,
        tool if tool.starts_with("Task") || tool.starts_with("mcp__overworld__") => Decision::Allow,
        "CronCreate" => ask("schedule a task for later"),
        "ScheduleWakeup" => ask("schedule its own continuation"),
        "RemoteTrigger" => ask("use the scheduled tasks of your Claude account"),
        "PushNotification" => ask("send you a notification"),
        tool => ask(&format!("use the tool {tool}")),
    }
}

fn ask(what: &str) -> Decision {
    Decision::Ask(format!("The agent is about to {what}."))
}

fn unreadable() -> Decision {
    Decision::Deny(
        "The IDE did not understand this action and blocked it. Try another way, or tell the user what you need to do."
            .into(),
    )
}
