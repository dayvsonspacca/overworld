mod common;

use std::path::Path;

use common::{Sandbox, commit, git, read, try_git, write};
use overworld_git::{MergeOutcome, commit_all};

/// Everything a merge could disturb.
fn snapshot(dir: &Path) -> (String, String, String) {
    (
        git(dir, &["rev-parse", "main"]),
        git(dir, &["status", "--porcelain", "-uall"]),
        git(dir, &["diff", "HEAD"]),
    )
}

/// A branch `tarefa` with two commits, and `main` checked out.
fn with_branch() -> Sandbox {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    git(&main, &["switch", "-qc", "tarefa"]);
    commit(&main, "ação nova.txt", "1");
    commit(&main, "leia.txt", "um\nda tarefa\ntrês\n");
    git(&main, &["switch", "-q", "main"]);
    sandbox
}

#[test]
fn commits_everything_but_env_files() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    assert!(!commit_all(&main, "nada").unwrap());
    write(&main, ".env", "SEGREDO");
    write(&main, "pasta/funda/.env", "SEGREDO");
    write(&main, "venv/.env/x", "SEGREDO");
    assert!(!commit_all(&main, "nada").unwrap());

    git(&main, &["add", "-f", ".env", "pasta/funda/.env"]);
    write(&main, "pasta/funda/a ç.txt", "x");
    write(&main, ".env.example", "modelo");
    std::fs::remove_file(main.join("leia.txt")).unwrap();
    let message = "feat: ação\n\n# não é comentário\n- item";
    assert!(commit_all(&main, message).unwrap());

    assert_eq!(git(&main, &["log", "-1", "--format=%B"]), message);
    let tree = git(&main, &["ls-tree", "-r", "--name-only", "-z", "HEAD"]);
    assert_eq!(tree, ".env.example\0pasta/funda/a ç.txt\0");
    assert_eq!(read(&main, ".env"), "SEGREDO");
    assert_eq!(read(&main, "pasta/funda/.env"), "SEGREDO");
    assert!(commit_all(&main, " ").is_err());
}

#[test]
fn tracked_env_keeps_its_committed_version() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    commit(&main, ".env", "PADRAO=1");
    write(&main, ".env", "SEGREDO=1");
    write(&main, "a", "a");
    assert!(commit_all(&main, "x").unwrap());
    assert_eq!(git(&main, &["show", "HEAD:.env"]), "PADRAO=1");
    assert_eq!(read(&main, ".env"), "SEGREDO=1");
}

#[test]
fn commit_concludes_a_merge_only_after_conflicts_are_solved() {
    let sandbox = with_branch();
    let main = sandbox.main();
    git(&main, &["switch", "-q", "tarefa"]);
    commit(&main, ".env", "PUBLICADO=1");
    git(&main, &["switch", "-q", "main"]);
    commit(&main, "leia.txt", "um\nda main\ntrês\n");
    assert!(!try_git(&main, &["merge", "tarefa"]).status.success());
    let error = commit_all(&main, "merge").unwrap_err().to_string();
    assert!(error.contains("leia.txt"));
    write(&main, "leia.txt", "um\ndas duas\ntrês\n");
    assert!(commit_all(&main, "merge").unwrap());
    assert_eq!(
        git(&main, &["rev-list", "--parents", "-1", "HEAD"])
            .split(' ')
            .count(),
        3
    );
    // It was already in the other branch, so the merge must not remove it.
    assert_eq!(git(&main, &["show", "HEAD:.env"]), "PUBLICADO=1");
}

#[test]
fn conflicts_without_markers_are_not_solved_by_accident() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&main, "logo.png", "\0base");
    write(&main, ".env", "A=1\nB=1\nC=1\nD=1\nE=1\n");
    commit(&main, "a.rs", "base");
    git(&main, &["switch", "-qc", "tarefa"]);
    write(&main, "logo.png", "\0tarefa");
    write(&main, ".env", "A=1\nB=1\nC=1\nD=1\nE=2\n");
    commit(&main, "a.rs", "editado");
    git(&main, &["switch", "-q", "main"]);
    write(&main, "logo.png", "\0main");
    write(&main, ".env", "A=2\nB=1\nC=1\nD=1\nE=1\n");
    git(&main, &["rm", "-q", "a.rs"]);
    git(&main, &["commit", "-qam", "apaga"]);
    assert!(!try_git(&main, &["merge", "tarefa"]).status.success());

    let error = commit_all(&main, "merge").unwrap_err().to_string();
    assert!(error.contains("a.rs, logo.png"), "{error}");
    git(&main, &["add", "logo.png"]);
    std::fs::remove_file(main.join("a.rs")).unwrap();
    assert!(commit_all(&main, "merge").unwrap());
    // Git merged both changes to the published `.env`, and both must stay.
    let env = git(&main, &["show", "HEAD:.env"]);
    assert_eq!(env, "A=2\nB=1\nC=1\nD=1\nE=2");
}

#[test]
fn first_commit_of_an_orphan_worktree() {
    let sandbox = Sandbox::new();
    git(
        &sandbox.main(),
        &["worktree", "add", "-q", "--orphan", "-b", "nova", "../wt"],
    );
    let path = sandbox.path("wt");
    let repo = sandbox.repo();
    write(&path, "a", "a\n");
    write(&path, ".env", "SEGREDO");
    git(&path, &["add", ".env"]);
    let worktree = repo.worktrees().unwrap().remove(0);
    assert_eq!(repo.status(&worktree).unwrap().uncommitted_files, 1);
    assert_eq!(
        overworld_git::diff(&path, &worktree.base).unwrap()[1].path,
        "a"
    );
    assert!(commit_all(&path, "primeiro").unwrap());
    assert_eq!(git(&path, &["ls-tree", "--name-only", "HEAD"]), "a");
}

#[test]
fn squash_merge_makes_one_commit_and_updates_the_folder() {
    let sandbox = with_branch();
    let main = sandbox.main();
    let before = commit(&main, "outro", "main andou");
    write(&main, "solto.txt", "não rastreado");

    let outcome = sandbox
        .repo()
        .squash_merge("tarefa", "feat: tudo\n\ncorpo")
        .unwrap();
    let MergeOutcome::Merged { commit } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(git(&main, &["rev-parse", "main"]), commit);
    assert_eq!(git(&main, &["rev-parse", "main^@"]), before);
    assert_eq!(
        git(&main, &["log", "-1", "--format=%B"]).trim(),
        "feat: tudo\n\ncorpo"
    );
    assert_eq!(read(&main, "ação nova.txt"), "1");
    assert_eq!(read(&main, "leia.txt"), "um\nda tarefa\ntrês\n");
    assert_eq!(git(&main, &["status", "--porcelain"]), "?? solto.txt");

    let again = sandbox.repo().squash_merge("tarefa", "x").unwrap();
    assert_eq!(again, MergeOutcome::NothingToMerge);
}

#[test]
fn conflict_leaves_everything_as_it_was() {
    let sandbox = with_branch();
    let main = sandbox.main();
    commit(&main, "leia.txt", "um\nda main\ntrês\n");
    write(&main, "solto.txt", "não rastreado");
    let before = snapshot(&main);
    let files = vec!["leia.txt".to_owned()];
    let outcome = sandbox.repo().squash_merge("tarefa", "x").unwrap();
    assert_eq!(outcome, MergeOutcome::Conflict { files });
    assert_eq!(snapshot(&main), before);
}

#[test]
fn dirty_main_is_refused_wherever_it_is_checked_out() {
    let sandbox = with_branch();
    let main = sandbox.main();
    write(&main, "leia.txt", "mudança do usuário");
    let before = snapshot(&main);
    let merge = || sandbox.repo().squash_merge("tarefa", "x").unwrap();
    assert_eq!(merge(), MergeOutcome::MainDirty);
    assert_eq!(snapshot(&main), before);

    // Now `main` is in another worktree.
    git(&main, &["stash", "-q"]);
    git(&main, &["switch", "-qc", "outra"]);
    git(&main, &["worktree", "add", "-q", "../wt", "main"]);
    let linked = sandbox.path("wt");
    write(&linked, "leia.txt", "mudança do usuário");
    assert_eq!(merge(), MergeOutcome::MainDirty);
    git(&linked, &["checkout", "-q", "."]);
    assert!(matches!(merge(), MergeOutcome::Merged { .. }));
    assert_eq!(read(&linked, "ação nova.txt"), "1");
    assert_eq!(git(&linked, &["status", "--porcelain"]), "");
}

#[test]
fn main_that_is_not_checked_out_moves_alone() {
    let sandbox = with_branch();
    let main = sandbox.main();
    git(&main, &["switch", "-q", "tarefa"]);
    write(&main, "leia.txt", "em andamento");
    let outcome = sandbox.repo().squash_merge("tarefa", "x").unwrap();
    let MergeOutcome::Merged { commit } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(git(&main, &["rev-parse", "main"]), commit);
    assert_eq!(git(&main, &["show", "main:ação nova.txt"]), "1");
    assert_eq!(read(&main, "leia.txt"), "em andamento");
}

#[test]
fn main_in_the_middle_of_a_rebase_is_refused() {
    let sandbox = with_branch();
    let main = sandbox.main();
    commit(&main, "leia.txt", "um\nda main\ntrês\n");
    assert!(!try_git(&main, &["rebase", "tarefa"]).status.success());
    git(&main, &["branch", "nova", "main~1"]);
    let before = git(&main, &["rev-parse", "main"]);
    git(&main, &["worktree", "add", "-q", "../wt", "nova"]);
    commit(&sandbox.path("wt"), "n", "n");
    let outcome = sandbox.repo().squash_merge("nova", "x").unwrap();
    assert_eq!(outcome, MergeOutcome::MainDirty);
    assert_eq!(git(&main, &["rev-parse", "main"]), before);
}

#[test]
fn untracked_and_ignored_files_are_not_overwritten() {
    let sandbox = with_branch();
    let main = sandbox.main();
    for ignored in [false, true] {
        if ignored {
            write(&main, ".git/info/exclude", "ação*\n");
        }
        write(&main, "ação nova.txt", "do usuário");
        let before = snapshot(&main);
        let error = sandbox.repo().squash_merge("tarefa", "x").unwrap_err();
        assert!(error.to_string().contains("would overwrite"), "{error}");
        assert_eq!(snapshot(&main), before);
        assert_eq!(read(&main, "ação nova.txt"), "do usuário");
    }
}

#[test]
fn merge_explains_impossible_requests() {
    let sandbox = with_branch();
    let repo = sandbox.repo();
    let error = |branch, message| repo.squash_merge(branch, message).unwrap_err().to_string();
    assert!(error("main", "x").contains("default one"));
    assert!(error("nada", "x").contains("does not exist"));
    assert!(error("tarefa", "\n").contains("Write a message"));
}

#[test]
fn signing_setting_is_respected() {
    let sandbox = with_branch();
    let main = sandbox.main();
    git(&main, &["config", "commit.gpgsign", "true"]);
    git(&main, &["config", "gpg.program", "false"]);
    let before = snapshot(&main);
    assert!(sandbox.repo().squash_merge("tarefa", "x").is_err());
    assert_eq!(snapshot(&main), before);
}
