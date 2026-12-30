mod common;

use std::path::{Path, PathBuf};

use common::{Sandbox, commit, git, read, try_git, write};
use overworld_git::{
    PullOutcome, PullRequest, PushOutcome, compose_url, open_pull_request, pull, push,
};

/// `origin` moved: another machine sent a commit to `tarefa` after this one.
fn diverged(theirs: &str, ours: &str) -> (Sandbox, PathBuf) {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    git(&main, &["switch", "-qc", "tarefa"]);
    git(&main, &["push", "-q", "origin", "tarefa"]);
    let other = sandbox.clone("casa");
    git(&other, &["switch", "-q", "tarefa"]);
    commit(&other, theirs, "de casa\n");
    git(&other, &["push", "-q", "origin", "tarefa"]);
    commit(&main, ours, "daqui\n");
    (sandbox, main)
}

#[test]
fn push_sends_the_branch_and_sets_the_upstream() {
    let sandbox = Sandbox::with_origin();
    let path = sandbox.path("wt");
    sandbox
        .repo()
        .create_worktree(&path, "feat/ação", "HEAD")
        .unwrap();
    let tip = commit(&path, "a", "a");
    assert_eq!(push(&path, "feat/ação").unwrap(), PushOutcome::Pushed);
    assert_eq!(git(&sandbox.origin(), &["rev-parse", "feat/ação"]), tip);
    let upstream = git(&path, &["rev-parse", "--abbrev-ref", "@{upstream}"]);
    assert_eq!(upstream, "origin/feat/ação");
    assert_eq!(push(&path, "feat/ação").unwrap(), PushOutcome::UpToDate);
    commit(&path, "a", "b");
    assert_eq!(push(&path, "feat/ação").unwrap(), PushOutcome::Pushed);
    assert!(push(&path, "nada").is_err());
}

#[test]
fn push_never_overwrites_a_remote_that_moved() {
    let (sandbox, main) = diverged("x", "y");
    let theirs = git(&sandbox.origin(), &["rev-parse", "tarefa"]);
    assert_eq!(push(&main, "tarefa").unwrap(), PushOutcome::Diverged);
    // The same once this machine knows about the new commit.
    git(&main, &["fetch", "-q"]);
    assert_eq!(push(&main, "tarefa").unwrap(), PushOutcome::Diverged);
    assert_eq!(git(&sandbox.origin(), &["rev-parse", "tarefa"]), theirs);
}

/// Commits a `.env` even when it is ignored.
fn commit_env(dir: &Path, path: &str, content: &str) {
    write(dir, path, content);
    git(dir, &["add", "-f", path]);
    git(dir, &["commit", "-qm", "env"]);
}

#[test]
fn push_never_sends_an_env() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    // Files of the first commit and paths outside the folder must not be hidden by the settings.
    git(&main, &["config", "log.showRoot", "false"]);
    git(&main, &["config", "diff.relative", "true"]);
    let refused = |dir: &Path, branch: &str, file: &str| {
        let outcome = push(dir, branch).unwrap();
        let PushOutcome::Rejected(reason) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(reason.contains(&format!("have one: {file}.")), "{reason}");
        let sent = try_git(&sandbox.origin(), &["rev-parse", "--verify", branch]);
        assert!(!sent.status.success(), "{branch} was sent");
    };

    git(&main, &["switch", "-qc", "adds"]);
    commit(&main, "src/.env.example", "KEY=");
    commit_env(&main, "app/ação/.env", "KEY=1");
    refused(&main, "adds", "app/ação/.env");
    refused(&main.join("src"), "adds", "app/ação/.env");
    // The content would still go inside the older commit.
    git(&main, &["rm", "-qf", "app/ação/.env"]);
    git(&main, &["commit", "-qm", "remove"]);
    refused(&main, "adds", "app/ação/.env");

    git(&main, &["switch", "-qc", "renames", "main"]);
    commit(&main, "sample", "KEY=1");
    git(&main, &["push", "-q", "origin", "renames:sample"]);
    git(&main, &["mv", "sample", ".env"]);
    git(&main, &["commit", "-qm", "rename"]);
    refused(&main, "renames", ".env");

    git(&main, &["switch", "-qc", "merges", "main"]);
    commit(&main, "b", "b");
    git(&main, &["merge", "-q", "--no-commit", "origin/sample"]);
    commit_env(&main, ".env", "KEY=2");
    refused(&main, "merges", ".env");

    git(&main, &["switch", "-q", "--orphan", "root"]);
    commit_env(&main, ".env", "KEY=3");
    refused(&main, "root", ".env");
}

#[test]
fn push_accepts_an_env_that_the_remote_already_has() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    git(&main, &["switch", "-qc", "task"]);
    commit(&main, "a", "a");

    let other = sandbox.clone("other");
    commit_env(&other, ".env", "KEY=1");
    commit_env(&other, "app/.env", "KEY=2");
    git(&other, &["push", "-q", "origin", "main"]);

    git(&main, &["fetch", "-q"]);
    git(&main, &["merge", "-q", "--no-edit", "origin/main"]);
    assert_eq!(push(&main, "task").unwrap(), PushOutcome::Pushed);
    commit(&main, "a", "b");
    assert_eq!(push(&main, "task").unwrap(), PushOutcome::Pushed);
    // Removing it sends nothing, not even as part of a merge.
    git(&main, &["rm", "-q", ".env"]);
    git(&main, &["commit", "-qm", "remove"]);
    assert_eq!(push(&main, "task").unwrap(), PushOutcome::Pushed);
    commit(&other, "b", "b");
    git(&other, &["push", "-q", "origin", "main"]);
    git(&main, &["fetch", "-q"]);
    git(&main, &["merge", "-q", "--no-commit", "origin/main"]);
    git(&main, &["rm", "-q", "app/.env"]);
    git(&main, &["commit", "-qm", "merge"]);
    assert_eq!(push(&main, "task").unwrap(), PushOutcome::Pushed);

    // The same content in a new commit, as a squash makes it.
    git(&other, &["switch", "-qc", "feature"]);
    commit_env(&other, ".env", "KEY=3");
    git(&other, &["push", "-q", "origin", "feature"]);
    git(&main, &["fetch", "-q"]);
    git(&main, &["switch", "-q", "main"]);
    git(&main, &["merge", "-q", "--ff-only", "origin/main"]);
    git(&main, &["merge", "-q", "--squash", "origin/feature"]);
    git(&main, &["commit", "-qm", "squash"]);
    assert_eq!(push(&main, "main").unwrap(), PushOutcome::Pushed);
    commit_env(&main, ".env", "KEY=4");
    let outcome = push(&main, "main").unwrap();
    assert!(matches!(outcome, PushOutcome::Rejected(_)), "{outcome:?}");
}

#[test]
fn push_explains_other_refusals() {
    let rejected = |outcome| match outcome {
        PushOutcome::Rejected(reason) => reason,
        other => panic!("{other:?}"),
    };
    let alone = Sandbox::new();
    let outcome = alone.repo().push_default_branch().unwrap();
    assert!(rejected(outcome).contains("no remote"));

    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    git(&main, &["remote", "set-url", "origin", "../sumiu.git"]);
    assert!(rejected(push(&main, "main").unwrap()).contains("sumiu.git"));
}

#[cfg(unix)]
#[test]
fn push_repeats_what_the_server_said() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::with_origin();
    let hook = sandbox.origin().join("hooks/pre-receive");
    write(
        &sandbox.origin(),
        "hooks/pre-receive",
        "#!/bin/sh\necho 'branch protegida' >&2\nexit 1\n",
    );
    std::fs::set_permissions(hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    commit(&sandbox.main(), "a", "a");
    match sandbox.repo().push_default_branch().unwrap() {
        PushOutcome::Rejected(reason) => assert!(reason.contains("branch protegida")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn pull_merges_and_then_push_works() {
    let (sandbox, main) = diverged("x", "y");
    write(&main, ".env", "daqui");
    assert_eq!(pull(&main, "tarefa").unwrap(), PullOutcome::Merged);
    assert_eq!(
        (read(&main, "x"), read(&main, "y")),
        ("de casa\n".into(), "daqui\n".into())
    );
    assert_eq!(pull(&main, "tarefa").unwrap(), PullOutcome::UpToDate);
    assert_eq!(push(&main, "tarefa").unwrap(), PushOutcome::Pushed);
    let tip = git(&main, &["rev-parse", "HEAD"]);
    assert_eq!(git(&sandbox.origin(), &["rev-parse", "tarefa"]), tip);
}

#[test]
fn pull_conflict_is_undone() {
    let (_sandbox, main) = diverged("leia.txt", "leia.txt");
    write(&main, ".env", "daqui");
    let tip = git(&main, &["rev-parse", "HEAD"]);
    let files = vec!["leia.txt".to_owned()];
    assert_eq!(
        pull(&main, "tarefa").unwrap(),
        PullOutcome::Conflict { files }
    );
    assert_eq!(git(&main, &["rev-parse", "HEAD"]), tip);
    assert_eq!(git(&main, &["status", "--porcelain"]), "?? .env");
    assert_eq!(read(&main, "leia.txt"), "daqui\n");
    assert_eq!(read(&main, ".env"), "daqui");
}

#[test]
fn pull_refuses_to_mix_or_replace_local_files() {
    let (_sandbox, main) = diverged(".env", "y");
    write(&main, "y", "sem commit");
    let error = || pull(&main, "tarefa").unwrap_err().to_string();
    assert!(error().contains("uncommitted changes"));
    git(&main, &["checkout", "-q", "y"]);

    // Git alone would replace an ignored file in silence.
    write(&main, ".git/info/exclude", ".env\n");
    write(&main, ".env", "meu segredo");
    assert!(error().contains(".env"));
    assert_eq!(read(&main, ".env"), "meu segredo");
    assert!(
        pull(&main, "main")
            .unwrap_err()
            .to_string()
            .contains("is not on the branch")
    );
}

#[test]
fn pull_leaves_a_merge_in_progress_alone() {
    let (_sandbox, main) = diverged("x", "y");
    git(&main, &["switch", "-qc", "outra", "main"]);
    commit(&main, "y", "outra\n");
    git(&main, &["switch", "-q", "tarefa"]);
    git(
        &main,
        &["merge", "-q", "--no-commit", "-s", "ours", "outra"],
    );
    let error = pull(&main, "tarefa").unwrap_err().to_string();
    assert!(error.contains("merge is in progress"));
    git(&main, &["rev-parse", "MERGE_HEAD"]);
}

#[test]
fn lists_remote_branches_most_recent_first() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let other = sandbox.clone("casa");
    for (branch, date) in [
        ("antiga", "2020"),
        ("apagada", "2021"),
        ("feat/nova", "2022"),
    ] {
        git(&other, &["switch", "-qc", branch, "main"]);
        git(&other, &["config", "user.name", branch]);
        write(&other, "x", branch);
        git(&other, &["add", "x"]);
        let date = format!("{date}-01-01T00:00:00Z");
        let status = std::process::Command::new("git")
            .args(["commit", "-qm", "x"])
            .env("GIT_COMMITTER_DATE", date)
            .current_dir(&other)
            .status();
        assert!(status.unwrap().success());
        git(&other, &["push", "-q", "origin", branch]);
    }
    git(&main, &["fetch", "-q"]);
    git(&main, &["remote", "set-head", "origin", "main"]);
    git(&other, &["push", "-q", "origin", ":apagada"]);
    assert_eq!(
        sandbox.repo().remote_branches().unwrap(),
        ["feat/nova", "antiga"]
    );
    assert!(Sandbox::new().repo().remote_branches().is_err());
}

#[test]
fn compose_page_is_filled_in() {
    let url = |remote| compose_url(remote, "main", "feat/ação 1", "a & b", "x\n#1 ç").unwrap();
    assert_eq!(
        url("git@github.com:me/app.git"),
        "https://github.com/me/app/compare/main...feat/a%C3%A7%C3%A3o%201?expand=1&title=a%20%26%20b&body=x%0A%231%20%C3%A7"
    );
    assert_eq!(
        url("https://me:token@gitlab.example.com:8443/group/sub/app.git"),
        "https://gitlab.example.com:8443/group/sub/app/-/merge_requests/new?merge_request%5Bsource_branch%5D=feat%2Fa%C3%A7%C3%A3o%201&merge_request%5Btarget_branch%5D=main&merge_request%5Btitle%5D=a%20%26%20b&merge_request%5Bdescription%5D=x%0A%231%20%C3%A7"
    );
    assert!(url("ssh://git@gitlab.com:2222/a/b").starts_with("https://gitlab.com/a/b/-/"));

    let long = compose_url("github.com:a/b", "main", "x", "t", &"ç".repeat(9000)).unwrap();
    assert!(long.len() < 7100 && long.ends_with("%E2%80%A6"));
}

#[test]
fn unknown_host_is_named_without_credentials() {
    for remote in ["https://me:segredo@git.exemplo.com/a/b.git", "/srv/b.git"] {
        let error = compose_url(remote, "main", "x", "t", "b")
            .unwrap_err()
            .to_string();
        assert!(error.contains("b.git") || error.contains("git.exemplo.com/a/b"));
        assert!(!error.contains("segredo"));
    }
}

#[test]
fn pull_request_without_a_login_gives_the_page() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    let open = || open_pull_request(&main, "tarefa", "t", "b");
    assert!(open().unwrap_err().to_string().contains("origin"));
    let remote = "https://gitlab.exemplo.invalid/me/app.git";
    git(&main, &["remote", "add", "origin", remote]);
    let url = compose_url(remote, "main", "tarefa", "t", "b").unwrap();
    assert_eq!(open().unwrap(), PullRequest::Compose { url });
}
