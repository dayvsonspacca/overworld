mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{Sandbox, commit, git, try_git, write};
use overworld_core::model::Worktree;
use overworld_git::{Repo, WorktreeStatus, dir_size};

fn worktree(sandbox: &Sandbox, name: &str) -> (Repo, Worktree) {
    let repo = sandbox.repo();
    let worktree = repo
        .create_worktree(&sandbox.path(name), name, "HEAD")
        .unwrap();
    (repo, worktree)
}

fn counts(status: &WorktreeStatus) -> (usize, usize, bool) {
    (
        status.uncommitted_files,
        status.unpushed_commits,
        status.merged,
    )
}

fn branch_exists(sandbox: &Sandbox, name: &str) -> bool {
    let name = format!("refs/heads/{name}");
    try_git(&sandbox.main(), &["rev-parse", "--verify", "-q", &name])
        .status
        .success()
}

#[test]
fn status_counts_what_exists_only_here() {
    let sandbox = Sandbox::with_origin();
    write(&sandbox.main(), ".env", "x");
    let (repo, tree) = worktree(&sandbox, "tarefa");
    // A branch without commits of its own is not "merged".
    assert_eq!(counts(&repo.status(&tree).unwrap()), (0, 0, false));

    commit(&sandbox.main(), "z", "main andou");
    assert_eq!(counts(&repo.status(&tree).unwrap()), (0, 0, false));

    write(&tree.path, "leia.txt", "mudou");
    write(&tree.path, "pasta/a b.txt", "novo");
    write(&tree.path, "pasta/ç.txt", "novo");
    assert_eq!(counts(&repo.status(&tree).unwrap()), (3, 0, false));

    git(&tree.path, &["add", "leia.txt", "pasta"]);
    git(&tree.path, &["commit", "-qm", "x"]);
    assert_eq!(counts(&repo.status(&tree).unwrap()), (0, 1, false));

    git(&tree.path, &["push", "-q", "origin", "tarefa"]);
    assert_eq!(counts(&repo.status(&tree).unwrap()), (0, 0, false));
}

#[test]
fn status_recognises_real_and_squash_merges() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    let (repo, real) = worktree(&sandbox, "real");
    let (_, squash) = worktree(&sandbox, "squash");
    commit(&real.path, "a", "1");
    commit(&squash.path, "b", "1");
    commit(&squash.path, "b", "2");
    commit(&main, "c", "main andou");
    git(&main, &["merge", "-q", "--no-edit", "real"]);
    git(&main, &["merge", "-q", "--squash", "squash"]);
    git(&main, &["commit", "-qm", "squash"]);
    commit(&main, "d", "main andou de novo");

    assert_eq!(counts(&repo.status(&real).unwrap()), (0, 0, true));
    assert_eq!(counts(&repo.status(&squash).unwrap()), (0, 2, true));
    write(&squash.path, "b", "3");
    assert_eq!(counts(&repo.status(&squash).unwrap()), (1, 2, false));
}

#[test]
fn status_recognises_a_merge_made_on_the_server() {
    let sandbox = Sandbox::with_origin();
    let (repo, tree) = worktree(&sandbox, "tarefa");
    commit(&tree.path, "a", "1");
    let other = sandbox.clone("casa");
    commit(&other, "a", "1");
    git(&other, &["push", "-q", "origin", "main"]);
    assert!(!repo.status(&tree).unwrap().merged);
    git(&sandbox.main(), &["fetch", "-q"]);
    assert!(repo.status(&tree).unwrap().merged);
}

#[test]
fn status_recognises_a_merged_branch_that_came_from_the_remote() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let start = git(&main, &["rev-parse", "HEAD"]);
    let other = sandbox.clone("casa");
    git(&other, &["switch", "-qc", "tarefa"]);
    commit(&other, "a", "1");
    git(&other, &["push", "-q", "origin", "tarefa"]);
    let repo = sandbox.repo();
    repo.worktree_from_remote(&sandbox.path("wt"), "tarefa")
        .unwrap();
    git(&main, &["merge", "-q", "--no-ff", "--no-edit", "tarefa"]);
    let main_moved = commit(&main, "b", "1");
    git(
        &main,
        &["push", "-q", "origin", &format!("{main_moved}:main")],
    );

    let tree = repo.worktrees().unwrap().remove(0);
    assert_eq!(tree.base, start);
    assert!(repo.status(&tree).unwrap().merged);
    repo.remove_worktree(&tree.path, false).unwrap();
    assert!(!branch_exists(&sandbox, "tarefa"));
}

#[test]
fn last_activity_follows_uncommitted_files() {
    let sandbox = Sandbox::new();
    let (repo, tree) = worktree(&sandbox, "tarefa");
    let now = SystemTime::now();
    let millis = |time: SystemTime| time.duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let activity = repo.status(&tree).unwrap().last_activity;
    assert!((activity - millis(now)).abs() < 60_000);

    write(&tree.path, "novo", "x");
    let later = now + Duration::from_secs(3600);
    let file = std::fs::File::options()
        .write(true)
        .open(tree.path.join("novo"))
        .unwrap();
    file.set_modified(later).unwrap();
    assert_eq!(repo.status(&tree).unwrap().last_activity, millis(later));
}

#[test]
fn removal_refuses_to_lose_work() {
    let sandbox = Sandbox::new();
    write(&sandbox.main(), ".env", "x");
    let (repo, tree) = worktree(&sandbox, "tarefa");
    let refused = || {
        repo.remove_worktree(&tree.path, false)
            .unwrap_err()
            .to_string()
    };

    write(&tree.path, "novo", "x");
    assert!(refused().contains("1 arquivo(s) sem commit"));
    git(&tree.path, &["add", "novo"]);
    git(&tree.path, &["commit", "-qm", "x"]);
    assert!(refused().contains("1 commit(s) não enviado(s)"));
    assert!(tree.path.join("novo").exists());

    repo.remove_worktree(&tree.path, true).unwrap();
    assert!(!tree.path.exists());
    assert!(!branch_exists(&sandbox, "tarefa"));
}

#[test]
fn removal_deletes_the_branch_only_when_merged() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let (repo, merged) = worktree(&sandbox, "integrada");
    let (_, pushed) = worktree(&sandbox, "enviada");
    commit(&merged.path, "a", "1");
    git(&main, &["merge", "-q", "--squash", "integrada"]);
    git(&main, &["commit", "-qm", "squash"]);
    commit(&pushed.path, "b", "1");
    git(&pushed.path, &["push", "-q", "origin", "enviada"]);

    repo.remove_worktree(&merged.path, false).unwrap();
    repo.remove_worktree(&pushed.path, false).unwrap();
    assert!(!branch_exists(&sandbox, "integrada"));
    assert!(branch_exists(&sandbox, "enviada"));
    assert!(repo.worktrees().unwrap().is_empty());
}

#[test]
fn removal_refuses_what_is_not_a_linked_worktree() {
    let sandbox = Sandbox::new();
    let (repo, tree) = worktree(&sandbox, "tarefa");
    let refused =
        |path: &std::path::Path| repo.remove_worktree(path, true).unwrap_err().to_string();
    assert!(refused(&sandbox.main()).contains("pasta principal"));
    write(&sandbox.path("minha"), "x", "x");
    assert!(refused(&sandbox.path("minha")).contains("não é uma worktree"));
    write(&tree.path, "sub/x", "x");
    assert!(refused(&tree.path.join("sub")).contains("não é uma worktree"));

    let path = tree.path.to_str().unwrap();
    git(
        &sandbox.main(),
        &["worktree", "lock", "--reason", "em uso", path],
    );
    let message = refused(&tree.path);
    assert!(message.contains("travada") && message.contains("em uso"));
    assert!(sandbox.main().join("leia.txt").exists() && tree.path.exists());
}

#[test]
fn removal_keeps_the_default_branch_and_cleans_missing_folders() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    git(&main, &["switch", "-qc", "outra"]);
    git(&main, &["worktree", "add", "-q", "../wt", "main"]);
    let repo = sandbox.repo();
    commit(&sandbox.path("wt"), "a", "1");
    assert!(!repo.status(&repo.worktrees().unwrap()[0]).unwrap().merged);
    repo.remove_worktree(&sandbox.path("wt"), true).unwrap();
    assert!(branch_exists(&sandbox, "main"));

    let (repo, gone) = worktree(&sandbox, "sumiu");
    commit(&gone.path, "b", "1");
    std::fs::remove_dir_all(&gone.path).unwrap();
    // The commit is still only in the branch.
    assert!(repo.remove_worktree(&gone.path, false).is_err());
    repo.remove_worktree(&gone.path, true).unwrap();
    assert!(!branch_exists(&sandbox, "sumiu"));
}

#[cfg(unix)]
#[test]
fn dir_size_does_not_follow_links() {
    let sandbox = Sandbox::new();
    let dir = sandbox.path("medida");
    write(&dir, "a/b", [0; 1000]);
    write(&dir, "c", [0; 24]);
    write(&sandbox.path("fora"), "grande", vec![0; 500_000]);
    assert_eq!(dir_size(&dir), 1024);
    std::os::unix::fs::symlink(sandbox.path("fora"), dir.join("link")).unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("a/volta")).unwrap();
    assert!(dir_size(&dir) < 2048);
    assert_eq!(dir_size(&sandbox.path("nada")), 0);
}
