use super::*;

fn edit(tool: &str, path: &str, cwd: &str, scope: &Scope) -> Decision {
    let key = if tool == "NotebookEdit" {
        "notebook_path"
    } else {
        "file_path"
    };
    decide_on(&linux(), &call(tool, json!({ key: path }), cwd), scope)
}

#[test]
fn edits_by_path_with_a_worktree() {
    let rows = [
        ("src/a.rs", Allow),
        ("/home/ana/.local/share/overworld/loja/t1/novo/b.rs", Allow),
        ("/home/ana/loja/src/a.rs", Deny),
        ("../../../../../../ana/loja/src/a.rs", Deny),
        ("~/loja/src/a.rs", Deny),
        ("$HOME/loja/src/a.rs", Deny),
        ("~/outra/a.rs", Ask),
        ("/home/ana/loja-antiga/a.rs", Ask),
        ("/home/ana/.local/share/overworld/loja/t10/a.rs", Ask),
        ("/tmp/rascunho.md", Allow),
        ("/tmp/../etc/hosts", Ask),
        (".git", Ask),
        ("/home/ana/loja/.git/config", Ask),
        (".gitignore", Allow),
        (".github/workflows/ci.yml", Allow),
    ];
    for tool in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
        table(rows, |path| edit(tool, path, WORKTREE, &with_worktree()));
    }
}

#[test]
fn edits_by_path_without_a_worktree() {
    let rows = [
        ("src/a.rs", Move),
        ("/home/ana/loja/novo.rs", Move),
        ("~/outra/a.rs", Ask),
        ("/tmp/a", Allow),
        ("/home/ana/loja/.git/hooks/pre-commit", Ask),
    ];
    table(rows, |path| edit("Edit", path, MAIN, &without_worktree()));
}

#[test]
fn relative_paths_start_at_a_subfolder() {
    let cwd = format!("{WORKTREE}/crates/app");
    let rows = [
        ("../../src/a.rs", Allow),
        ("../../../t2/a.rs", Ask),
        ("a.rs", Allow),
    ];
    table(rows, |path| edit("Edit", path, &cwd, &with_worktree()));
}

#[test]
fn a_worktree_may_be_inside_the_main_folder() {
    let scope =
        Scope { main_dir: MAIN.into(), worktree: Some(format!("{MAIN}/.worktrees/t1").into()), ..Scope::default() };
    let rows = [
        ("/home/ana/loja/.worktrees/t1/a.rs", Allow),
        ("/home/ana/loja/a.rs", Deny),
        ("/home/ana/loja/.worktrees/t1/../../a.rs", Deny),
    ];
    table(rows, |path| edit("Edit", path, MAIN, &scope));
}

#[test]
fn a_refused_edit_points_to_the_same_file_in_the_worktree() {
    let refused = edit(
        "Edit",
        "/home/ana/loja/src/a.rs",
        WORKTREE,
        &with_worktree(),
    );
    assert!(reason(refused).contains(&format!("{WORKTREE}/src/a.rs")));
}

#[test]
fn the_scratchpad_of_the_session_is_free() {
    let mut input = call("Write", json!({ "file_path": "/var/c/s/a.md" }), WORKTREE);
    assert_eq!(answer(&decide_on(&linux(), &input, &with_worktree())), Ask);
    input["scratchpad_dir"] = json!("/var/c/s");
    assert_eq!(
        answer(&decide_on(&linux(), &input, &with_worktree())),
        Allow
    );
}

#[test]
fn tools_by_name() {
    let rows = [
        ("Read", Allow),
        ("Glob", Allow),
        ("Grep", Allow),
        ("LS", Allow),
        ("NotebookRead", Allow),
        ("WebFetch", Allow),
        ("WebSearch", Allow),
        ("TodoWrite", Allow),
        ("TaskCreate", Allow),
        ("Agent", Allow),
        ("AskUserQuestion", Allow),
        ("ToolSearch", Allow),
        ("Skill", Allow),
        ("EnterPlanMode", Allow),
        ("ExitPlanMode", Allow),
        ("BashOutput", Allow),
        ("KillShell", Allow),
        ("SendMessage", Allow),
        ("SubagentHandback", Allow),
        ("mcp__overworld__open_files", Allow),
        ("mcp__overworld_falso__x", Ask),
        ("mcp__outro__x", Ask),
        ("EnterWorktree", Deny),
        ("ExitWorktree", Deny),
        ("CronCreate", Ask),
        ("RemoteTrigger", Ask),
        ("ScheduleWakeup", Ask),
        ("PushNotification", Ask),
        ("FerramentaNova", Ask),
        ("", Deny),
    ];
    for scope in [with_worktree(), without_worktree()] {
        table(rows, |tool| {
            let input = call(tool, json!({ "file_path": "/etc/hosts" }), MAIN);
            decide_on(&linux(), &input, &scope)
        });
    }
}

#[test]
fn subagents_do_not_get_a_worktree_of_their_own() {
    let rows = [("worktree", Deny), ("remote", Ask)];
    table(rows, |isolation| {
        let input = call("Agent", json!({ "isolation": isolation }), WORKTREE);
        decide_on(&linux(), &input, &with_worktree())
    });
}

#[test]
fn monitor_follows_the_rules_of_bash() {
    let monitor = |input| {
        let input = call("Monitor", input, WORKTREE);
        answer(&decide_on(&linux(), &input, &with_worktree()))
    };
    assert_eq!(monitor(json!({ "command": "tail -f log" })), Allow);
    assert_eq!(monitor(json!({ "command": "git push" })), Ask);
    assert_eq!(monitor(json!({ "ws": { "url": "wss://x" } })), Ask);
}

#[test]
fn input_that_makes_no_sense_is_not_allowed() {
    for input in [
        json!(null),
        json!({}),
        json!({ "tool_name": 3 }),
        call("Edit", json!({}), WORKTREE),
        call("Bash", json!({ "command": ["ls"] }), WORKTREE),
    ] {
        assert_eq!(
            answer(&decide_on(&linux(), &input, &with_worktree())),
            Deny,
            "{input}"
        );
    }
}
