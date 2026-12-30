//! What only the files on disk can tell.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;

struct Disk {
    _root: tempfile::TempDir,
    main: PathBuf,
    worktree: PathBuf,
    outside: PathBuf,
}

fn disk() -> Disk {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    let folder = |name: &str| {
        let folder = path.join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    };
    let (main, worktree, outside) = (folder("main"), folder("wt/src"), folder("fora"));
    let worktree = worktree.parent().unwrap().to_owned();
    let git_dir = main.join(".git/worktrees/t1");
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
    fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", git_dir.display()),
    )
    .unwrap();
    Disk {
        _root: root,
        main,
        worktree,
        outside,
    }
}

impl Disk {
    fn decide(&self, tool: &str, input: Value) -> Decision {
        let mut machine = Machine::current();
        // The folders of the test are inside it.
        machine.temp.clear();
        let scope = Scope {
            main_dir: self.main.clone(),
            worktree: Some(self.worktree.clone()),
        };
        let input = call(tool, input, &self.worktree.to_string_lossy());
        decide_on(&machine, &input, &scope)
    }

    fn write(&self, path: impl AsRef<Path>) -> Answer {
        answer(&self.decide("Write", json!({ "file_path": path.as_ref() })))
    }
}

#[cfg(unix)]
#[test]
fn links_count_as_where_they_lead() {
    use std::os::unix::fs::symlink;

    let disk = disk();
    symlink(&disk.outside, disk.worktree.join("fora")).unwrap();
    symlink("../main", disk.worktree.join("principal")).unwrap();
    symlink("src", disk.worktree.join("dentro")).unwrap();
    symlink(disk.main.join("ainda-nao"), disk.worktree.join("solto")).unwrap();
    symlink("volta", disk.worktree.join("volta")).unwrap();
    symlink(&disk.worktree, disk.outside.join("wt")).unwrap();

    assert_eq!(disk.write("fora/novo/a.rs"), Ask);
    assert_eq!(disk.write("principal/a.rs"), Deny);
    assert_eq!(disk.write("dentro/novo/a.rs"), Allow);
    assert_eq!(disk.write("solto"), Deny);
    assert_eq!(disk.write("fora/../main/a.rs"), Deny);
    assert_eq!(disk.write(disk.outside.join("wt/a.rs")), Allow);

    let remove = |command: &str| answer(&disk.decide("Bash", json!({ "command": command })));
    // The link goes away, and not what it leads to.
    assert_eq!(remove("rm principal"), Allow);
    assert_eq!(remove("mv fora dentro/x"), Allow);
    assert_eq!(remove("rm -r principal/"), Deny);
    assert_eq!(remove("rm principal/a.rs"), Deny);

    // Only has to end.
    disk.write("volta/a.rs");
}

#[test]
fn new_files_in_new_folders() {
    let disk = disk();
    assert_eq!(disk.write("a/b/c.rs"), Allow);
    assert_eq!(disk.write("a/b/../../../main/c.rs"), Deny);
}

#[test]
fn knows_the_branch_of_the_worktree() {
    let disk = disk();
    let bash = |command: &str| disk.decide("Bash", json!({ "command": command }));
    assert_eq!(answer(&bash("git merge y")), Allow);
    let push = reason(bash("git push"));
    assert!(push.contains("the branch feat/x"), "{push}");

    // Left there by an earlier command.
    let head = disk.main.join(".git/worktrees/t1/HEAD");
    fs::write(head, "ref: refs/heads/main\n").unwrap();
    assert_eq!(answer(&bash("cd src && git merge y")), Ask);
    assert_eq!(answer(&bash("git checkout feat/x && git merge y")), Allow);
}
