use tokio::process::Command;

/// Leaves out what belongs to a session of the agent that the IDE itself may have been started
/// from. Without this, the agent would believe it is a child of that session.
pub(super) fn clean(command: &mut Command) {
    // How the user chose to reach the provider, not session state.
    const KEEP: [&str; 6] = [
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "CLAUDE_CODE_SKIP_BEDROCK_AUTH",
        "CLAUDE_CODE_SKIP_VERTEX_AUTH",
    ];
    let nested = std::env::var_os("CLAUDECODE").is_some();
    for (name, _) in std::env::vars_os() {
        let Some(name) = name.to_str() else { continue };
        let session = matches!(
            name,
            "CLAUDECODE"
                | "CLAUDE_CODE_ENTRYPOINT"
                | "CLAUDE_CODE_EXECUTABLE"
                | "CLAUDE_PID"
                | "CLAUDE_EFFORT"
                | "AI_AGENT"
        ) || name.starts_with("CLAUDE_AGENT_SDK_")
            || (nested && name.starts_with("CLAUDE_CODE_") && !KEEP.contains(&name));
        if session {
            command.env_remove(name);
        }
    }
}
