mod common;

use common::{Sandbox, commit, git};
use overworld_git::{MergeOutcome, catch_up, commit_message, commit_note, diff};

#[test]
fn a_note_goes_with_or_without_changes() {
    let sandbox = Sandbox::new();
    let dir = &sandbox.main();
    commit_note(dir, "first\n\n# ação").unwrap();
    assert_eq!(
        commit_message(dir, "HEAD").unwrap().trim(),
        "first\n\n# ação"
    );
    common::write(dir, "new.txt", "x");
    commit_note(dir, "second").unwrap();
    assert_eq!(commit_message(dir, "HEAD").unwrap().trim(), "second");
    assert_eq!(git(dir, &["status", "--porcelain"]), "");
    assert!(commit_message(dir, "nothing").is_err());
}

#[test]
fn a_delivered_branch_delivers_again_on_the_same_lines() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo();
    let from = repo.head().unwrap();
    let tree = repo
        .create_worktree(&sandbox.path("tree"), "work", &from)
        .unwrap();
    for (content, deliveries) in [("one\n", 1), ("two\n", 2)] {
        commit(&tree.path, "same.txt", content);
        let MergeOutcome::Merged { commit } = repo.squash_merge("work", "deliver").unwrap() else {
            panic!("delivery {deliveries} did not merge");
        };
        catch_up(&tree.path, &commit).unwrap();
        let now = repo.worktrees().unwrap().remove(0);
        assert_eq!(diff(&tree.path, &now.base).unwrap(), []);
        assert!(repo.status(&now).unwrap().merged);
    }
    assert_eq!(common::read(&sandbox.main(), "same.txt"), "two\n");
}

#[test]
fn the_newer_commit_is_the_later_one_of_the_same_history() {
    let sandbox = Sandbox::new();
    let (dir, repo) = (&sandbox.main(), sandbox.repo());
    let one = repo.head().unwrap();
    let two = commit(dir, "two.txt", "2");
    assert_eq!(repo.newer(&one, &two).unwrap(), two);
    assert_eq!(repo.newer(&two, &one).unwrap(), two);
    assert_eq!(repo.newer(&one, &"0".repeat(40)).unwrap(), one);
}
