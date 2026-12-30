mod common;

use std::fs;

use common::{Sandbox, commit, git, write};
use overworld_git::{Repo, normalize_remote};

#[test]
fn opens_from_any_folder_and_from_a_worktree() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&main, "código/a b/x.rs", "x");
    let linked = sandbox.path("outra pasta");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );

    for path in [main.clone(), main.join("código/a b"), linked] {
        assert_eq!(Repo::open(&path).unwrap().root(), main);
    }
    let head = git(&main, &["rev-parse", "HEAD"]);
    assert_eq!(sandbox.repo().head().unwrap(), head);
}

#[test]
fn explains_folders_that_are_not_usable() {
    let sandbox = Sandbox::new();
    let empty = sandbox.path("vazia");
    let error = |path| Repo::open(path).unwrap_err().to_string();
    assert!(error(&empty).contains("does not exist"));
    fs::create_dir(&empty).unwrap();
    assert!(error(&empty).contains("is not a Git repository"));
    git(&empty, &["init", "-q"]);
    assert!(error(&empty).contains("no commits yet"));
    git(&empty, &["init", "-q", "--bare", "nua"]);
    assert!(error(&empty.join("nua")).contains("working folder"));
}

#[test]
fn submodule_opens_as_its_own_repository() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    let origin = sandbox.origin();
    let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
    git(
        &main,
        &[&add[..], &[origin.to_str().unwrap(), "sub"]].concat(),
    );
    assert_eq!(
        Repo::open(main.join("sub")).unwrap().root(),
        main.join("sub")
    );
}

#[test]
fn default_branch_prefers_what_the_remote_says() {
    let sandbox = Sandbox::with_origin();
    let main = sandbox.main();
    assert_eq!(sandbox.repo().default_branch().unwrap(), "main");

    git(&main, &["push", "-q", "origin", "main:develop"]);
    git(&main, &["remote", "set-head", "origin", "develop"]);
    assert_eq!(sandbox.repo().default_branch().unwrap(), "develop");

    // The remote no longer has it.
    git(&main, &["update-ref", "-d", "refs/remotes/origin/develop"]);
    assert_eq!(sandbox.repo().default_branch().unwrap(), "main");
}

#[test]
fn default_branch_falls_back_to_master_and_then_to_the_current_one() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    git(&main, &["branch", "-m", "trunk"]);
    git(&main, &["branch", "master-antiga"]);
    git(&main, &["tag", "trunk"]);
    assert_eq!(sandbox.repo().default_branch().unwrap(), "trunk");
    git(&main, &["branch", "-m", "master-antiga", "master"]);
    assert_eq!(sandbox.repo().default_branch().unwrap(), "master");
}

#[test]
fn remote_url_is_optional() {
    assert_eq!(Sandbox::new().repo().remote_url(), None);
    let url = Sandbox::with_origin().repo().remote_url();
    assert_eq!(url.as_deref(), Some("../origem.git"));
}

#[test]
fn every_form_of_a_remote_is_the_same() {
    for url in [
        "git@github.com:Me/App.git",
        "github.com:Me/App",
        "git@GitHub.com:/Me/App.git/",
        "ssh://git@github.com/Me/App.git",
        "ssh://git@github.com:22/Me/App",
        "ssh://git@ssh.github.com:443/Me/App.git",
        "https://github.com/Me/App",
        "https://github.com/Me/App/",
        "HTTPS://GitHub.com:443/Me/App.git",
        "https://me:ghp_secret@github.com/Me/App.git",
        "https://ghp_secret@github.com/Me/App.git?token=ghp_secret",
        "https://me:p@ss#1@github.com/Me/App.git",
        "git://github.com/Me/App.git\n",
    ] {
        assert_eq!(normalize_remote(url), "github.com/Me/App", "{url}");
    }
    let nested = normalize_remote("git@gitlab.com:group/sub/app.git");
    assert_eq!(nested, "gitlab.com/group/sub/app");
}

#[test]
fn local_remotes_stay_as_they_are() {
    for path in [
        "/srv/git/app.git",
        "../origem.git",
        "./a:b",
        r"C:\git\app.git",
        "C:/git/app.git",
        r"\\server\git\app.git",
        "file:///srv/git/app.git",
    ] {
        assert_eq!(normalize_remote(path), path);
    }
}

#[test]
fn head_follows_new_commits() {
    let sandbox = Sandbox::new();
    let last = commit(&sandbox.main(), "a", "a");
    assert_eq!(sandbox.repo().head().unwrap(), last);
}
