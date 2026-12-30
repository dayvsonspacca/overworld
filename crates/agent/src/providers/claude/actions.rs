//! What each tool is for the gate.

use serde_json::Value;

use crate::gate::{Action, Intent, Shell};

/// From the JSON that a `PreToolUse` hook receives.
pub(super) fn intent(hook_input: &Value) -> Intent {
    let text = |key: &str| Some(hook_input.get(key)?.as_str()?.to_owned());
    // Where the agent is told to write its plans.
    let mut drafts = vec!["~/.claude/plans".to_owned()];
    drafts.extend(text("scratchpad_dir"));
    Intent {
        call: text("tool_use_id"),
        folder: text("cwd"),
        drafts,
        action: action(hook_input),
    }
}

fn action(hook_input: &Value) -> Action {
    let input = |key: &str| hook_input.pointer("/tool_input")?.get(key)?.as_str();
    let run = |shell| match input("command") {
        Some(command) => Action::Run(command.into(), shell),
        None => Action::Unreadable,
    };
    let ask = |what: &str| Action::Ask(what.into());

    match hook_input["tool_name"].as_str().unwrap_or_default() {
        "" => Action::Unreadable,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            match input("file_path").or_else(|| input("notebook_path")) {
                Some(path) => Action::Write(path.into()),
                None => Action::Unreadable,
            }
        }
        "Bash" => run(Shell::Posix),
        "PowerShell" => run(Shell::PowerShell),
        "Monitor" if input("command").is_some() => run(Shell::Posix),
        "Monitor" => ask("follow an address on the internet"),
        "EnterWorktree" | "ExitWorktree" => Action::ChangeWorktree,
        "Agent" | "Task" => match input("isolation") {
            Some("worktree") => Action::ChangeWorktree,
            Some("remote") => ask("start a subagent outside this computer"),
            _ => Action::Free,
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
        | "CronList" => Action::Free,
        // The last are ours, by the name given to the MCP server.
        tool if tool.starts_with("Task") || tool.starts_with("mcp__overworld__") => Action::Free,
        "CronCreate" => ask("schedule a task for later"),
        "ScheduleWakeup" => ask("schedule its own continuation"),
        "RemoteTrigger" => ask("use the scheduled tasks of your account"),
        "PushNotification" => ask("send you a notification"),
        tool => Action::Ask(format!("use the tool {tool}")),
    }
}
