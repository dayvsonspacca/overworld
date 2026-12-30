//! Turns the tool calls of the agent into something to read.

use agent_client_protocol::v1::schema::{
    self as acp, ContentBlock, ToolCallContent, ToolCallStatus,
};
use overworld_core::model::{ToolCall, ToolState};
use serde_json::Value;

use crate::adapter::{Act, Adapter, Refusal};

const MAX_DETAIL: usize = 64 * 1024;
const CUT: &str = "[… truncated]";

pub(crate) fn translate(
    adapter: &dyn Adapter,
    call: &acp::ToolCall,
    refusal: Option<Refusal>,
) -> ToolCall {
    let act = adapter.act(call);
    ToolCall {
        key: call.tool_call_id.0.to_string(),
        kind: act.kind(),
        title: title(adapter, call, &act),
        state: match call.status {
            ToolCallStatus::Completed => ToolState::Done,
            ToolCallStatus::Failed if matches!(refusal, Some(Refusal::User | Refusal::Rule)) => {
                ToolState::Denied
            }
            ToolCallStatus::Failed => ToolState::Failed,
            _ => ToolState::Running,
        },
        detail: detail(adapter, call, &act, refusal),
    }
}

fn title(adapter: &dyn Adapter, call: &acp::ToolCall, act: &Act) -> String {
    if matches!(act, Act::Run { .. }) {
        let mut lines = call.title.trim().lines();
        let first = lines.next().unwrap_or("Terminal");
        return if lines.next().is_some() {
            format!("{first} …")
        } else {
            first.into()
        };
    }
    adapter.title(call).map_or_else(|| call.title.clone(), Into::into)
}

fn detail(
    adapter: &dyn Adapter,
    call: &acp::ToolCall,
    act: &Act,
    refusal: Option<Refusal>,
) -> String {
    let failed = call.status == ToolCallStatus::Failed;
    let finished = failed || call.status == ToolCallStatus::Completed;
    let text = match refusal.filter(|_| failed) {
        // What comes is an instruction for the model.
        Some(Refusal::User) => "Denied by you".into(),
        Some(Refusal::Stopped) => "Stopped".into(),
        Some(Refusal::Rule) => adapter.refusal_reason(&text(call)).to_owned(),
        None => text(call),
    };
    if let Act::Run {
        command: Some(command),
        description,
    } = act
    {
        let command = cut(command, MAX_DETAIL / 2);
        // Until there is output, the content is only a description of the command.
        if !finished || text.is_empty() || description.as_ref() == Some(&text) {
            return format!("$ {command}");
        }
        let room = MAX_DETAIL - command.len() - 4;
        return format!("$ {command}\n\n{}", cut_start(&text, room));
    }
    cut(&text, MAX_DETAIL)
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
                ContentBlock::Image(_) => parts.push("[image]".into()),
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
pub(crate) fn request(adapter: &dyn Adapter, call: &acp::ToolCall) -> String {
    let or_title = |known: Option<String>| known.unwrap_or_else(|| call.title.clone());
    let text = match adapter.act(call) {
        Act::Run {
            command: Some(command),
            ..
        } => {
            return format!("The agent wants to run:\n\n{}", cut(&command, MAX_DETAIL));
        }
        Act::Edit { path } => format!(
            "The agent wants to change {}\n\n{}",
            or_title(path),
            cut(&text(call), MAX_DETAIL)
        ),
        Act::Read { path } => return format!("The agent wants to read {}", or_title(path)),
        Act::OpenPage { address } => {
            return format!("The agent wants to open {}", or_title(address));
        }
        Act::SearchWeb { query } => {
            let query = query.unwrap_or_default();
            return format!("The agent wants to search the web: {query}");
        }
        Act::StartPlan { plan } => format!(
            "The agent finished the plan and wants to start.\n\n{}",
            cut(&plan.unwrap_or_default(), MAX_DETAIL)
        ),
        _ => {
            let arguments = match &call.raw_input {
                Some(Value::Object(input)) if !input.is_empty() => {
                    serde_json::to_string_pretty(input).unwrap_or_default()
                }
                _ => String::new(),
            };
            let name = call.name.as_deref();
            let tool = if call.title.is_empty() {
                name.or_else(|| adapter.tool_name(call.meta.as_ref()))
                    .unwrap_or_default()
            } else {
                &call.title
            };
            format!(
                "The agent wants to use {tool}\n\n{}",
                cut(&arguments, MAX_DETAIL)
            )
        }
    };
    text.trim_end().into()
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
    use overworld_core::model::{Provider, ToolKind};
    use serde_json::json;

    use super::*;
    use crate::providers;

    fn translate(call: &acp::ToolCall, refusal: Option<Refusal>) -> ToolCall {
        super::translate(providers::adapter(Provider::default()), call, refusal)
    }

    fn request(call: &acp::ToolCall) -> String {
        super::request(providers::adapter(Provider::default()), call)
    }

    fn call(value: Value) -> acp::ToolCall {
        serde_json::from_value(value).unwrap()
    }

    fn command(status: &str, output: &str) -> acp::ToolCall {
        call(json!({
            "toolCallId": "1", "name": "Bash", "title": "ls\npwd", "kind": "execute",
            "status": status, "rawInput": { "command": "ls\npwd", "description": "List" },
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
            translate(&command("completed", "List"), None).detail,
            "$ ls\npwd"
        );
    }

    #[test]
    fn says_who_refused() {
        let hook = "```\nPreToolUse:Bash hook error: The IDE takes care of this\n```";
        let shown = |output, refusal| translate(&command("failed", output), refusal);

        let by_rule = shown(hook, Some(Refusal::Rule));
        assert_eq!(by_rule.state, ToolState::Denied);
        assert_eq!(by_rule.detail, "$ ls\npwd\n\nThe IDE takes care of this");

        let by_user = shown("The user doesn't want", Some(Refusal::User));
        assert_eq!(by_user.state, ToolState::Denied);
        assert_eq!(by_user.detail, "$ ls\npwd\n\nDenied by you");

        assert_eq!(
            shown("Exit code 1", Some(Refusal::Stopped)).state,
            ToolState::Failed
        );
        assert_eq!(shown("Exit code 1", None).state, ToolState::Failed);
    }

    #[test]
    fn cuts_long_output_at_the_start() {
        let detail = translate(&command("completed", &"é".repeat(MAX_DETAIL)), None).detail;
        assert!(detail.len() <= MAX_DETAIL);
        assert!(detail.starts_with("$ ls\npwd\n\n[… truncated]\né"));
        assert!(cut(&"é".repeat(MAX_DETAIL), 1001).len() <= 1001);
    }

    #[test]
    fn shows_only_what_an_edit_changed() {
        let edit = call(json!({
            "toolCallId": "1", "title": "Edit a.rs", "kind": "edit", "status": "completed",
            "content": [{ "type": "diff", "path": "/a.rs",
                "oldText": "a\nb\nc\n", "newText": "a\nB\nB2\nc\n" }],
        }));
        let shown = translate(&edit, None);
        assert_eq!(shown.title, "Edit a.rs");
        assert_eq!(shown.detail, "- b\n+ B\n+ B2");
        assert_eq!(diff("a\na\n", "a\n"), "- a");
        assert_eq!(diff("", "a\n"), "+ a");
    }

    #[test]
    fn says_what_a_permission_is_for() {
        let ask = |value: Value| request(&call(value));
        assert_eq!(
            request(&command("pending", "")),
            "The agent wants to run:\n\nls\npwd"
        );
        assert_eq!(
            ask(
                json!({ "toolCallId": "1", "title": "mcp__loja__pagar", "name": "mcp__loja__pagar",
                "rawInput": { "valor": 10 } })
            ),
            "The agent wants to use mcp__loja__pagar\n\n{\n  \"valor\": 10\n}"
        );
        assert_eq!(
            ask(
                json!({ "toolCallId": "1", "title": "Fetch", "name": "WebFetch",
                "rawInput": { "url": "https://rune.dev" } })
            ),
            "The agent wants to open https://rune.dev"
        );
    }
}
