//! What each tool call is for the conversation.

use std::borrow::Cow;

use agent_client_protocol::v1::schema::{self as acp, Meta};
use serde_json::Value;

use crate::adapter::{Act, Refusal, input};

/// Name of the tool as the agent calls it, which the adapter also puts in the metadata.
pub(super) fn name(meta: Option<&Meta>) -> Option<&str> {
    meta?.get("claudeCode")?.get("toolName")?.as_str()
}

fn tool_name(call: &acp::ToolCall) -> &str {
    let named = call.name.as_deref().or_else(|| name(call.meta.as_ref()));
    named.unwrap_or_default()
}

pub(super) fn act(call: &acp::ToolCall) -> Act {
    let path = || input(call, "file_path").or_else(|| input(call, "notebook_path"));
    match tool_name(call) {
        "Read" => Act::Read { path: path() },
        "Edit" | "Write" | "NotebookEdit" => Act::Edit { path: path() },
        "Bash" | "PowerShell" | "BashOutput" | "KillShell" => Act::Run {
            command: input(call, "command"),
            description: input(call, "description"),
        },
        "Glob" | "Grep" | "ToolSearch" => Act::Search,
        "WebFetch" => Act::OpenPage { address: input(call, "url") },
        "WebSearch" => Act::SearchWeb { query: input(call, "query") },
        "ExitPlanMode" => Act::StartPlan { plan: input(call, "plan") },
        "AskUserQuestion" => Act::AskUser,
        _ => match Act::plain(call) {
            Act::Read { .. } => Act::Read { path: path() },
            Act::Edit { .. } => Act::Edit { path: path() },
            other => other,
        },
    }
}

/// The adapter writes titles such as `Read src/main.rs`. Those without a path or a query are
/// reworded to match.
pub(super) fn title(call: &acp::ToolCall) -> Option<Cow<'static, str>> {
    match (tool_name(call), call.title.as_str()) {
        ("Read", "Read File") => Some("Read file".into()),
        ("Write", "Preparing file…") => Some("Write file".into()),
        ("WebSearch", "Web search") => Some("Search the web".into()),
        ("Skill", _) => {
            let skill = input(call, "skill")?;
            // The folder of the skill comes first.
            let name = skill.rsplit(':').next().unwrap_or_default();
            Some(format!("Use skill {name}").into())
        }
        _ => None,
    }
}

pub(super) fn refusal(meta: Option<&Meta>) -> Option<Refusal> {
    let details = meta?.get("claudeCode")?;
    match details.get("nonExecutionKind").and_then(Value::as_str) {
        Some("user-rejected") => Some(Refusal::User),
        Some("interrupted" | "cancelled") => None,
        Some(_) => Some(Refusal::Rule),
        None => details
            .pointer("/toolResponse/decisionReasonType")
            .is_some_and(Value::is_string)
            .then_some(Refusal::Rule),
    }
}

pub(super) fn refusal_reason(text: &str) -> &str {
    text.strip_prefix("PreToolUse:")
        .and_then(|rest| Some(rest.split_once(" hook error: ")?.1))
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_refusal_from_the_metadata() {
        let read = |details: Value| {
            let meta = json!({ "claudeCode": details });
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
    fn knows_a_tool_by_its_name_and_the_others_by_their_kind() {
        let call = |value: Value| -> acp::ToolCall { serde_json::from_value(value).unwrap() };
        let edit = json!({ "toolCallId": "1", "title": "Edit a.rs",
            "_meta": { "claudeCode": { "toolName": "Edit" } }, "rawInput": { "file_path": "/a.rs" } });
        let path = Some("/a.rs".to_owned());
        assert_eq!(act(&call(edit)), Act::Edit { path: path.clone() });
        let other = json!({ "toolCallId": "1", "title": "x", "name": "mcp__x__y", "kind": "read",
            "rawInput": { "file_path": "/a.rs" } });
        assert_eq!(act(&call(other)), Act::Read { path });
    }
}
