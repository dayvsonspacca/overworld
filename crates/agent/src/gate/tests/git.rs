use super::*;

#[test]
fn worktrees_belong_to_the_ide() {
    let rows = [
        ("git worktree add ../y", Deny),
        ("cd x && git worktree add ../y", Deny),
        ("git -C x worktree add ../y", Deny),
        ("git -c a.b=c --no-pager worktree add ../y -b z", Deny),
        ("git worktree remove ../y", Deny),
        ("git worktree move ../y ../z", Deny),
        ("git worktree prune", Deny),
        ("bash -c \"git worktree add ../y\"", Deny),
        ("echo $(git worktree add ../y)", Deny),
        ("GIT_DIR=x git worktree   add ../y", Deny),
        ("/usr/bin/git worktree add ../y", Deny),
        ("git worktree add ../y 'aspas abertas", Deny),
        ("a=(b c); (git -C x worktree prune)", Deny),
        ("git worktree list", Allow),
        ("echo 'git worktree add'", Allow),
    ];
    in_worktree(rows);
    in_main(rows);
}

#[test]
fn reading_the_history_needs_no_worktree() {
    in_main([
        ("git status", Allow),
        ("git --no-pager log --oneline -5 | cat", Allow),
        ("git diff HEAD~1 -- src/a.rs", Allow),
        ("git show HEAD:src/a.rs", Allow),
        ("git branch", Allow),
        ("git branch --list 'feat/*'", Allow),
        ("git branch -a --contains abc", Allow),
        ("git branch --show-current", Allow),
        ("git blame a.rs", Allow),
        ("git ls-files | head", Allow),
        ("git grep foo", Allow),
        ("git rev-parse --show-toplevel", Allow),
        ("git remote -v", Allow),
        ("git tag", Allow),
        ("git tag -l 'v*'", Allow),
        ("git stash list", Allow),
        ("git config user.name", Allow),
        ("git config --get remote.origin.url", Allow),
        ("git fetch origin", Allow),
        ("git -C ~/outra log", Allow),
        ("gh pr view 12 --json title", Allow),
        ("gh pr list", Allow),
        ("gh api repos/a/b/pulls", Allow),
        ("glab mr list", Allow),
    ]);
}

#[test]
fn changing_the_main_folder_needs_a_worktree() {
    in_main([
        ("git add -A && git commit -m x", Move),
        ("git commit -m x && git push", Move),
        ("git branch novo", Move),
        ("git branch -d velho", Move),
        ("git checkout -b novo", Move),
        ("git switch outro", Move),
        ("git stash", Move),
        ("git tag v1", Move),
        ("git pull", Move),
        ("git config user.name Ana", Move),
        ("git diff --output=a.patch", Move),
        ("git atalho", Move),
    ]);
}

#[test]
fn publishing_is_asked() {
    let rows = [
        ("git push", Ask),
        ("git push -u origin feat/x", Ask),
        ("git push --force", Ask),
        ("git push --dry-run", Allow),
        ("gh pr create --fill", Ask),
        ("gh pr merge 12 --squash", Ask),
        ("glab mr create", Ask),
        ("glab mr merge 3", Ask),
        ("gh auth token", Ask),
        ("gh issue create -t x", Ask),
        ("gh api -X POST repos/a/b/issues", Ask),
    ];
    in_worktree(rows);
    in_main(rows);
    in_worktree([
        ("git commit -m x && git push", Ask),
        ("git push origin x 'aspas abertas", Ask),
        ("a=(b c); git commit -m x; git push; echo ok", Ask),
        ("a=(b c); (git -C x -c y=z push)", Ask),
        ("a=(b c); git commit -m push", Allow),
    ]);
}

#[test]
fn the_branch_of_the_thread_is_free() {
    in_worktree([
        ("git add -A && git commit -m 'feat: x'", Allow),
        (
            "git commit -m \"$(cat <<'EOF'\nfeat: it's (done)\n\nCo-Authored-By: X\nEOF\n)\"",
            Allow,
        ),
        ("git merge main", Allow),
        ("git rebase origin/main", Allow),
        ("git pull origin main", Allow),
        ("git fetch origin main", Allow),
        ("git reset --hard HEAD~1", Allow),
        ("git checkout -b outra main", Allow),
        ("git checkout main -- src/a.rs", Allow),
        ("git checkout main -- a.rs && git commit -m x", Allow),
        ("git branch -D velha", Allow),
        ("git branch -u origin/main", Allow),
        ("git diff main...HEAD > /tmp/a.patch", Allow),
        ("git stash && git stash pop", Allow),
        ("git clean -fd", Allow),
        ("cd /tmp && git init x && git -C x commit -m a", Allow),
    ]);
}

#[test]
fn the_default_branch_is_asked() {
    in_worktree([
        ("git checkout main && git merge x", Ask),
        ("git switch master; git cherry-pick abc", Ask),
        ("git checkout main && cd src && git merge x", Ask),
        ("git -C /tmp/x checkout main; git merge x", Allow),
        (
            "git checkout main && git checkout feat && git merge x",
            Allow,
        ),
        ("(git checkout main); git status", Allow),
        ("git checkout main && git log", Allow),
        ("git update-ref refs/heads/main HEAD", Ask),
        ("git update-ref refs/heads/outra HEAD", Allow),
        ("git branch -f main HEAD", Ask),
        ("git branch -D master", Ask),
        ("git branch -M main", Ask),
        ("git checkout -B main", Ask),
        ("git switch -C main", Ask),
        ("git fetch origin x:main", Ask),
        ("git fetch . HEAD:refs/heads/main", Ask),
    ]);
}

#[test]
fn git_in_other_folders() {
    in_worktree([
        ("git -C ~/loja merge x", Deny),
        ("cd ~/loja && git merge x", Deny),
        ("cd ~/loja && git checkout x", Deny),
        (
            "git --git-dir=/home/ana/loja/.git --work-tree ~/loja reset",
            Deny,
        ),
        ("git -C ~/loja status", Allow),
        ("git -C ~/loja push", Ask),
        ("git -C ~/outra commit -m x", Ask),
        ("git clone https://x/y ~/loja/y", Deny),
        ("git clone https://x/y /tmp/y", Allow),
        ("git clone https://x/y ~/y", Ask),
        ("git config --global user.name x", Ask),
        ("git config user.name x", Allow),
    ]);
}

#[test]
fn a_dotenv_is_never_added() {
    in_worktree([
        ("git add .env", Deny),
        ("git add -f .env", Deny),
        ("git add src web/.env", Deny),
        ("git add .env*", Deny),
        ("git add -f .", Deny),
        ("git add --force --all", Deny),
        ("git stage .env", Deny),
        ("git commit -m x .env", Deny),
        ("git update-index --add .env", Deny),
        ("git add .env.example", Allow),
        ("git add . ':!.env'", Allow),
        ("git add -f dist/a.js", Allow),
        ("git rm --cached .env", Allow),
        ("git commit -m 'ignora o .env'", Allow),
        ("git commit -m .env", Allow),
    ]);
}

#[test]
fn questions_say_what_will_happen() {
    let ask = |command| reason(bash(command, &with_worktree()));
    for (command, expected) in [
        (
            "git push -u origin feat/x",
            "enviar a branch feat/x para origin",
        ),
        (
            "git push origin HEAD:main",
            "enviar commits para a branch main de origin",
        ),
        ("git push -f", "sobrescrevendo"),
        (
            "git push origin --delete velha",
            "apagar a branch velha de origin",
        ),
        ("gh pr create", "abrir um PR"),
        ("gh pr merge 1", "merge de um PR"),
        ("git checkout main && git merge x", "branch main"),
        ("rm ~/outra/x", "apagar /home/ana/outra/x"),
    ] {
        let text = ask(command);
        assert!(text.contains(expected), "{command}: {text}");
    }
    let both = ask("git push && gh pr create");
    assert!(both.contains("enviar") && both.contains("PR"), "{both}");
}
