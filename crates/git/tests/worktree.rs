mod common;

use std::fs;

use common::{Sandbox, commit, git, read, try_git, write};

#[test]
fn creates_a_branch_from_the_given_commit_without_upstream() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let first = git(&main, &["rev-parse", "HEAD"]);
    commit(&main, "a", "a");
    let path = sandbox.path("dados/avaliação 1");

    let worktree = sandbox
        .repo()
        .create_worktree(&path, "tarefa/ação", "HEAD~1")
        .unwrap();
    assert_eq!(worktree.base, first);
    assert_eq!(worktree.path, path);
    assert_eq!(git(&path, &["rev-parse", "HEAD"]), first);
    assert_eq!(git(&path, &["branch", "--show-current"]), "tarefa/ação");
    assert!(
        !try_git(&path, &["rev-parse", "@{upstream}"])
            .status
            .success()
    );
    assert_eq!(sandbox.repo().worktrees().unwrap(), [worktree]);
}

#[test]
fn copies_only_untracked_env_files_next_to_tracked_ones() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    commit(&main, "app/módulo x/src/a.rs", "a");
    commit(&main, "público/.env", "rastreado");
    write(&main, ".env", "raiz");
    write(&main, "app/módulo x/.env", "módulo");
    write(&main, "público/.env", "mudado aqui");
    write(&main, "node_modules/pkg/.env", "não");
    write(&main, "app/.env/bin/python", "ambiente do python");

    let path = sandbox.path("wt");
    sandbox.repo().create_worktree(&path, "x", "HEAD").unwrap();
    assert_eq!(read(&path, ".env"), "raiz");
    assert_eq!(read(&path, "app/módulo x/.env"), "módulo");
    assert_eq!(read(&path, "público/.env"), "rastreado");
    assert!(!path.join("node_modules").exists());
    assert!(!path.join("app/.env").exists());
}

#[test]
fn refuses_names_and_folders_in_use() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo();
    let path = sandbox.path("wt");
    let error = |branch: &str, from: &str| {
        let error = repo.create_worktree(&path, branch, from).unwrap_err();
        assert!(!path.exists());
        error.to_string()
    };
    assert!(error("main", "HEAD").contains("already exists"));
    assert!(error("com espaço", "HEAD").contains("valid branch name"));
    assert!(error("-x", "HEAD").contains("valid branch name"));
    assert!(error("x", "nada").contains("Could not find the commit"));

    write(&path, "importante", "x");
    let error = repo.create_worktree(&path, "x", "HEAD").unwrap_err();
    assert!(error.to_string().contains("already exists"));
    assert_eq!(read(&path, "importante"), "x");
}

#[cfg(unix)]
#[test]
fn failure_after_the_checkout_leaves_nothing_behind() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&main, ".env", "segredo");
    fs::set_permissions(main.join(".env"), fs::Permissions::from_mode(0o000)).unwrap();
    let path = sandbox.path("wt");
    let result = sandbox.repo().create_worktree(&path, "x", "HEAD");
    // Root reads everything, so there is nothing to see there.
    if result.is_err() {
        assert!(!path.exists());
        assert_eq!(git(&main, &["branch", "--list", "x"]), "");
    }
}

#[test]
fn continues_a_branch_of_the_remote() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let start = git(&main, &["rev-parse", "HEAD"]);
    let other = sandbox.clone("casa");
    git(&other, &["switch", "-qc", "feat/ação"]);
    let tip = commit(&other, "novo", "x");
    git(&other, &["push", "-q", "origin", "HEAD"]);
    write(&main, ".env", "daqui");

    let path = sandbox.path("wt");
    let worktree = sandbox
        .repo()
        .worktree_from_remote(&path, "feat/ação")
        .unwrap();
    assert_eq!(worktree.branch, "feat/ação");
    assert_eq!(worktree.base, start);
    assert_eq!(git(&path, &["rev-parse", "HEAD"]), tip);
    let upstream = git(&path, &["rev-parse", "--abbrev-ref", "@{upstream}"]);
    assert_eq!(upstream, "origin/feat/ação");
    assert_eq!(read(&path, ".env"), "daqui");
    // Listing it later finds the same starting point.
    assert_eq!(sandbox.repo().worktrees().unwrap(), [worktree]);

    let again = sandbox
        .repo()
        .worktree_from_remote(&sandbox.path("wt2"), "feat/ação");
    assert!(again.unwrap_err().to_string().contains("is already open"));
}

#[test]
fn existing_local_branch_is_reused_only_when_nothing_is_lost() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let repo = sandbox.repo();
    for branch in ["atrás", "divergente"] {
        git(&main, &["switch", "-qc", branch, "main"]);
        commit(&main, "a", "1");
        git(&main, &["push", "-q", "origin", branch]);
    }
    let kept = commit(&main, "b", "só aqui");
    git(&main, &["switch", "-q", "main"]);
    let other = sandbox.clone("casa");
    for branch in ["atrás", "divergente"] {
        git(&other, &["switch", "-q", branch]);
        commit(&other, "c", "de casa");
        git(&other, &["push", "-q", "origin", branch]);
    }

    let path = sandbox.path("wt");
    repo.worktree_from_remote(&path, "atrás").unwrap();
    assert_eq!(read(&path, "c"), "de casa");

    let path = sandbox.path("wt2");
    let error = repo.worktree_from_remote(&path, "divergente").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("both on this computer and on the remote")
    );
    assert!(!path.exists());
    assert_eq!(git(&main, &["rev-parse", "divergente"]), kept);

    let error = repo.worktree_from_remote(&path, "inexistente").unwrap_err();
    assert!(error.to_string().contains("does not exist on the remote"));
}

#[test]
fn folder_deleted_by_hand_does_not_hold_the_branch() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    git(&main, &["push", "-q", "origin", "main:tarefa"]);
    let repo = sandbox.repo();
    let path = sandbox.path("wt");
    repo.worktree_from_remote(&path, "tarefa").unwrap();
    fs::remove_dir_all(&path).unwrap();
    repo.worktree_from_remote(&path, "tarefa").unwrap();
    fs::remove_dir_all(&path).unwrap();
    repo.create_worktree(&path, "nova", "HEAD").unwrap();
}

#[test]
fn simultaneous_requests_do_not_undo_each_other() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo();
    let path = sandbox.path("wt");
    let create = || repo.create_worktree(&path, "x", "HEAD").is_ok();
    let created = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(create)).collect();
        threads
            .into_iter()
            .filter_map(|t| t.join().ok())
            .filter(|ok| *ok)
            .count()
    });
    assert_eq!(created, 1);
    assert_eq!(repo.worktrees().unwrap().len(), 1);
    assert!(path.join("leia.txt").exists());
}

#[test]
fn base_follows_a_branch_that_caught_up_with_main() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let repo = sandbox.repo();
    for (name, args) in [
        ("rebase", &["rebase", "-q", "main"][..]),
        ("merge", &["merge", "-q", "--no-edit", "main"][..]),
    ] {
        let path = sandbox.path(name);
        repo.create_worktree(&path, name, "main").unwrap();
        commit(&path, name, "da tarefa");
        let caught_up = commit(&main, &format!("main {name}"), "x");
        git(&path, args);
        let trees = repo.worktrees().unwrap();
        let tree = trees.iter().find(|tree| tree.branch == name).unwrap();
        assert_eq!(tree.base, caught_up);
        let files = overworld_git::diff(&path, &tree.base).unwrap();
        assert_eq!(files.len(), 1);
    }
}

#[test]
fn lists_worktrees_created_outside_the_ide() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    let start = git(&main, &["rev-parse", "HEAD"]);
    let add = |args: &[&str]| git(&main, &[&["worktree", "add", "-q"], args].concat());
    add(&["-b", "fora", "../fora da ide"]);
    let outside = sandbox.path("fora da ide");
    commit(&outside, "x", "1");
    commit(&outside, "x", "2");
    add(&["--detach", "../solta"]);
    add(&["-b", "sumiu", "../sumiu"]);
    fs::remove_dir_all(sandbox.path("sumiu")).unwrap();
    // Without a reflog, the common commit is used.
    add(&["-b", "sem-reflog", "../sem-reflog"]);
    commit(&sandbox.path("sem-reflog"), "y", "1");
    fs::remove_file(main.join(".git/logs/refs/heads/sem-reflog")).unwrap();
    commit(&main, "z", "main andou");

    let worktrees = sandbox.repo().worktrees().unwrap();
    let mut found: Vec<_> = worktrees
        .iter()
        .map(|w| (w.path.clone(), w.branch.as_str(), w.base.as_str()))
        .collect();
    found.sort();
    let expected = [
        (outside, "fora", &*start),
        (sandbox.path("sem-reflog"), "sem-reflog", &*start),
        (sandbox.path("solta"), "", &*start),
    ];
    assert_eq!(found, expected);
}
