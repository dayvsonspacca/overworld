//! Turns the tool calls of the adapter into something to read.

use agent_client_protocol::v1::schema::{
    self as acp, ContentBlock, Meta, ToolCallContent, ToolCallStatus,
};
use overworld_core::model::{ToolCall, ToolKind, ToolState};
use serde_json::Value;

const MAX_DETAIL: usize = 64 * 1024;
const CUT: &str = "[… cortado]";

/// Why a failed call did not simply run and fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    User,
    /// By a rule or hook, which says why.
    Rule,
    /// The user stopped the turn.
    Stopped,
}

pub(crate) fn translate(call: &acp::ToolCall, refusal: Option<Refusal>) -> ToolCall {
    let kind = kind(call);
    ToolCall {
        key: call.tool_call_id.0.to_string(),
        kind,
        title: title(call, kind),
        state: match call.status {
            ToolCallStatus::Completed => ToolState::Done,
            ToolCallStatus::Failed if matches!(refusal, Some(Refusal::User | Refusal::Rule)) => {
                ToolState::Denied
            }
            ToolCallStatus::Failed => ToolState::Failed,
            _ => ToolState::Running,
        },
        detail: detail(call, kind, refusal),
    }
}

/// Name of the tool in Claude Code, which the adapter also puts in the metadata.
pub(crate) fn name(meta: Option<&Meta>) -> Option<&str> {
    meta?.get("claudeCode")?.get("toolName")?.as_str()
}

/// What the metadata says about a call that was refused instead of running.
pub(crate) fn refusal(meta: Option<&Meta>) -> Option<Refusal> {
    let claude = meta?.get("claudeCode")?;
    match claude.get("nonExecutionKind").and_then(Value::as_str) {
        Some("user-rejected") => Some(Refusal::User),
        Some("interrupted" | "cancelled") => None,
        Some(_) => Some(Refusal::Rule),
        None => claude
            .pointer("/toolResponse/decisionReasonType")
            .is_some_and(Value::is_string)
            .then_some(Refusal::Rule),
    }
}

fn tool_name(call: &acp::ToolCall) -> &str {
    call.name
        .as_deref()
        .or_else(|| name(call.meta.as_ref()))
        .unwrap_or_default()
}

fn kind(call: &acp::ToolCall) -> ToolKind {
    match tool_name(call) {
        "Read" => ToolKind::Read,
        "Edit" | "Write" | "NotebookEdit" => ToolKind::Edit,
        "Bash" | "PowerShell" | "BashOutput" | "KillShell" => ToolKind::Command,
        "Glob" | "Grep" | "ToolSearch" => ToolKind::Search,
        "WebFetch" | "WebSearch" => ToolKind::Web,
        _ => match call.kind {
            acp::ToolKind::Read => ToolKind::Read,
            acp::ToolKind::Edit | acp::ToolKind::Delete | acp::ToolKind::Move => ToolKind::Edit,
            acp::ToolKind::Execute => ToolKind::Command,
            acp::ToolKind::Search => ToolKind::Search,
            acp::ToolKind::Fetch => ToolKind::Web,
            _ => ToolKind::Other,
        },
    }
}

/// The adapter writes titles such as `Read src/main.rs`.
fn title(call: &acp::ToolCall, kind: ToolKind) -> String {
    if kind == ToolKind::Command {
        let mut lines = call.title.trim().lines();
        let first = lines.next().unwrap_or("Terminal");
        return if lines.next().is_some() {
            format!("{first} …")
        } else {
            first.into()
        };
    }
    const VERBS: [(&str, &str, &str); 8] = [
        ("Read", "Read File", "Ler arquivo"),
        ("Read", "Read ", "Ler "),
        ("Edit", "Edit", "Editar"),
        ("Write", "Preparing file…", "Escrever arquivo"),
        ("Write", "Write ", "Escrever "),
        ("WebFetch", "Fetch", "Acessar"),
        ("WebSearch", "Search ", "Pesquisar "),
        ("WebSearch", "Web search", "Pesquisar na web"),
    ];
    let tool = tool_name(call);
    VERBS
        .iter()
        .filter(|(name, ..)| *name == tool)
        .find_map(|(_, english, portuguese)| {
            Some(format!("{portuguese}{}", call.title.strip_prefix(english)?))
        })
        .unwrap_or_else(|| call.title.clone())
}

fn detail(call: &acp::ToolCall, kind: ToolKind, refusal: Option<Refusal>) -> String {
    let failed = call.status == ToolCallStatus::Failed;
    let finished = failed || call.status == ToolCallStatus::Completed;
    let text = match refusal.filter(|_| failed) {
        // What comes is an instruction for the model.
        Some(Refusal::User) => "Recusado por você".into(),
        Some(Refusal::Stopped) => "Interrompido".into(),
        Some(Refusal::Rule) => reason(&text(call)).to_owned(),
        None => text(call),
    };
    if kind == ToolKind::Command
        && let Some(command) = input(call, "command")
    {
        let command = cut(command, MAX_DETAIL / 2);
        // Until there is output, the content is only a description of the command.
        if !finished || text.is_empty() || input(call, "description") == Some(text.as_str()) {
            return format!("$ {command}");
        }
        let room = MAX_DETAIL - command.len() - 4;
        return format!("$ {command}\n\n{}", cut_start(&text, room));
    }
    cut(&text, MAX_DETAIL)
}

/// What a hook said, without what Claude Code puts before it.
fn reason(text: &str) -> &str {
    text.strip_prefix("PreToolUse:")
        .and_then(|rest| Some(rest.split_once(" hook error: ")?.1))
        .unwrap_or(text)
}

fn text(call: &acp::ToolCall) -> String {
    let mut parts = Vec::new();
    for content in &call.content {
        match content {
            ToolCallContent::Diff(change) => {
                parts.push(diff(
                    change.old_text.as_deref().unwrap_or_default(),
                    &change.new_text,
                ));
            }
            ToolCallContent::Content(content) => match &content.content {
                ContentBlock::Text(text) => parts.push(unfence(&text.text).to_owned()),
                ContentBlock::ResourceLink(link) => parts.push(link.uri.clone()),
                ContentBlock::Image(_) => parts.push("[imagem]".into()),
                _ => {}
            },
            _ => {}
        }
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n")
}

/// Output arrives inside a Markdown code block, whose fence grows with the content.
fn unfence(text: &str) -> &str {
    let text = text.trim_matches('\n');
    let fence = &text[..text.len() - text.trim_start_matches('`').len()];
    if fence.len() < 3 {
        return text;
    }
    let inner = text
        .split_once('\n')
        .and_then(|(_, rest)| rest.strip_suffix(fence));
    inner.map_or(text, |inner| inner.trim_end_matches('\n'))
}

/// Removed lines, then added ones, without what is equal around them.
fn diff(before: &str, after: &str) -> String {
    let before: Vec<&str> = before.lines().collect();
    let after: Vec<&str> = after.lines().collect();
    let shorter = before.len().min(after.len());
    let start = (0..shorter)
        .take_while(|at| before[*at] == after[*at])
        .count();
    let end = (0..shorter - start)
        .take_while(|at| before[before.len() - 1 - at] == after[after.len() - 1 - at])
        .count();
    let removed = before[start..before.len() - end]
        .iter()
        .map(|line| format!("- {line}"));
    let added = after[start..after.len() - end]
        .iter()
        .map(|line| format!("+ {line}"));
    removed.chain(added).collect::<Vec<_>>().join("\n")
}

/// Why the agent asks for permission: what is about to run.
pub(crate) fn request(call: &acp::ToolCall) -> String {
    let path = || input(call, "file_path").or_else(|| input(call, "notebook_path"));
    match (kind(call), tool_name(call)) {
        (ToolKind::Command, _) if input(call, "command").is_some() => {
            let command = input(call, "command").unwrap_or_default();
            format!("O agente quer executar:\n\n{}", cut(command, MAX_DETAIL))
        }
        (ToolKind::Edit, _) => {
            let path = path().unwrap_or(&call.title);
            format!(
                "O agente quer alterar {path}\n\n{}",
                cut(&text(call), MAX_DETAIL)
            )
            .trim_end()
            .into()
        }
        (ToolKind::Read, _) => {
            format!("O agente quer ler {}", path().unwrap_or(&call.title))
        }
        (_, "WebFetch") => {
            format!(
                "O agente quer acessar {}",
                input(call, "url").unwrap_or(&call.title)
            )
        }
        (_, "WebSearch") => {
            format!(
                "O agente quer pesquisar na web: {}",
                input(call, "query").unwrap_or_default()
            )
        }
        (_, "ExitPlanMode") => format!(
            "O agente terminou o plano e quer começar.\n\n{}",
            cut(input(call, "plan").unwrap_or_default(), MAX_DETAIL)
        )
        .trim_end()
        .into(),
        _ => {
            let arguments = match &call.raw_input {
                Some(Value::Object(input)) if !input.is_empty() => {
                    serde_json::to_string_pretty(input).unwrap_or_default()
                }
                _ => String::new(),
            };
            let tool = if call.title.is_empty() {
                tool_name(call)
            } else {
                &call.title
            };
            format!(
                "O agente quer usar {tool}\n\n{}",
                cut(&arguments, MAX_DETAIL)
            )
            .trim_end()
            .into()
        }
    }
}

fn input<'a>(call: &'a acp::ToolCall, key: &str) -> Option<&'a str> {
    call.raw_input.as_ref()?.get(key)?.as_str()
}

/// Keeps the start.
fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.into();
    }
    format!(
        "{}\n{CUT}",
        &text[..text.floor_char_boundary(max - CUT.len() - 1)]
    )
}

/// Keeps the end, where a command says how it went.
fn cut_start(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.into();
    }
    format!(
        "{CUT}\n{}",
        &text[text.ceil_char_boundary(text.len() - max + CUT.len() + 1)..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(value: Value) -> acp::ToolCall {
        serde_json::from_value(value).unwrap()
    }

    fn command(status: &str, output: &str) -> acp::ToolCall {
        call(json!({
            "toolCallId": "1", "name": "Bash", "title": "ls\npwd", "kind": "execute",
            "status": status, "rawInput": { "command": "ls\npwd", "description": "Lista" },
            "content": [{ "type": "content", "content": { "type": "text", "text": output } }],
        }))
    }

    #[test]
    fn shows_command_and_output() {
        let shown = translate(&command("completed", "````console\n```\na.rs\n````"), None);
        assert_eq!(shown.kind, ToolKind::Command);
        assert_eq!(shown.title, "ls …");
        assert_eq!(shown.detail, "$ ls\npwd\n\n```\na.rs");
        assert_eq!(
            translate(&command("completed", "Lista"), None).detail,
            "$ ls\npwd"
        );
    }

    #[test]
    fn says_who_refused() {
        let hook = "```\nPreToolUse:Bash hook error: A IDE cuida disso\n```";
        let shown = |output, refusal| translate(&command("failed", output), refusal);

        let by_rule = shown(hook, Some(Refusal::Rule));
        assert_eq!(by_rule.state, ToolState::Denied);
        assert_eq!(by_rule.detail, "$ ls\npwd\n\nA IDE cuida disso");

        let by_user = shown("The user doesn't want", Some(Refusal::User));
        assert_eq!(by_user.state, ToolState::Denied);
        assert_eq!(by_user.detail, "$ ls\npwd\n\nRecusado por você");

        assert_eq!(
            shown("Exit code 1", Some(Refusal::Stopped)).state,
            ToolState::Failed
        );
        assert_eq!(shown("Exit code 1", None).state, ToolState::Failed);
    }

    #[test]
    fn reads_the_refusal_from_the_metadata() {
        let read = |claude: Value| {
            let meta = json!({ "claudeCode": claude });
            refusal(Some(&serde_json::from_value(meta).unwrap()))
        };
        assert_eq!(
            read(json!({ "nonExecutionKind": "permission-rule" })),
            Some(Refusal::Rule)
        );
        assert_eq!(
            read(json!({ "nonExecutionKind": "user-rejected" })),
            Some(Refusal::User)
        );
        assert_eq!(read(json!({ "nonExecutionKind": "interrupted" })), None);
        let denied = json!({ "toolResponse": { "decisionReasonType": "rule" } });
        assert_eq!(read(denied), Some(Refusal::Rule));
        assert_eq!(read(json!({ "toolResponse": "text" })), None);
    }

    #[test]
    fn cuts_long_output_at_the_start() {
        let detail = translate(&command("completed", &"é".repeat(MAX_DETAIL)), None).detail;
        assert!(detail.len() <= MAX_DETAIL);
        assert!(detail.starts_with("$ ls\npwd\n\n[… cortado]\né"));
        assert!(cut(&"é".repeat(MAX_DETAIL), 1001).len() <= 1001);
    }

    #[test]
    fn shows_only_what_an_edit_changed() {
        let edit = call(json!({
            "toolCallId": "1", "title": "Edit a.rs", "kind": "edit", "status": "completed",
            "_meta": { "claudeCode": { "toolName": "Edit" } },
            "content": [{ "type": "diff", "path": "/a.rs",
                "oldText": "a\nb\nc\n", "newText": "a\nB\nB2\nc\n" }],
        }));
        let shown = translate(&edit, None);
        assert_eq!(shown.title, "Editar a.rs");
        assert_eq!(shown.detail, "- b\n+ B\n+ B2");
        assert_eq!(diff("a\na\n", "a\n"), "- a");
        assert_eq!(diff("", "a\n"), "+ a");
    }

    #[test]
    fn says_what_a_permission_is_for() {
        let ask = |value: Value| request(&call(value));
        assert_eq!(
            request(&command("pending", "")),
            "O agente quer executar:\n\nls\npwd"
        );
        assert_eq!(
            ask(
                json!({ "toolCallId": "1", "title": "mcp__loja__pagar", "name": "mcp__loja__pagar",
                "rawInput": { "valor": 10 } })
            ),
            "O agente quer usar mcp__loja__pagar\n\n{\n  \"valor\": 10\n}"
        );
        assert_eq!(
            ask(
                json!({ "toolCallId": "1", "title": "Fetch", "name": "WebFetch",
                "rawInput": { "url": "https://rune.dev" } })
            ),
            "O agente quer acessar https://rune.dev"
        );
    }
}
