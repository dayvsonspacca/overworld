use overworld_core::engine::Command;

use super::fake::Did;
use super::world::{World, commit, git, read, write};

#[test]
fn the_first_change_moves_the_thread_to_a_worktree() {
    let world = World::new();
    let main = world.main();
    let mut ide = world.ide();
    let thread = ide.run_new("say Looking\nwrite src/new.txt hi\nsay Done");

    let worktree = ide.worktree(thread).unwrap();
    assert!(worktree.branch.starts_with("overworld/say-looking-"), "{}", worktree.branch);
    assert!(worktree.path.starts_with(world.path("data")));
    assert_eq!(worktree.base, git(&main, &["rev-parse", "HEAD"]));
    assert_eq!(read(&worktree.path, "src/new.txt"), "hi");
    assert_eq!(read(&worktree.path, ".env"), "SECRET=1\n");
    assert_eq!(git(&main, &["status", "--porcelain"]), "");
    assert!(!main.join("src").exists());

    let written = worktree.path.join("src/new.txt");
    assert_eq!(
        ide.shown(thread),
        [
            "user: say Looking\nwrite src/new.txt hi\nsay Done".into(),
            "agent: Looking".into(),
            format!("notice: Worktree created on {}.", worktree.branch),
            format!("Done: Write {}", written.display()),
            "agent: Done".into(),
        ]
    );
    ide.open_thread(thread);

    let did = world.claude.did();
    let Did::New { session, folder } = &did[1] else {
        panic!("{did:?}");
    };
    assert_eq!(*folder, main);
    let (session, folder) = (session.clone(), worktree.path.clone());
    assert_eq!(did[3], Did::Close { session: session.clone() });
    assert_eq!(did[4], Did::Resume { session, folder });
    assert_eq!(world.claude.prompts()[1].0, worktree.path);

    // It happens only once.
    ide.run(thread, "write src/new.txt hello");
    assert_eq!(read(&worktree.path, "src/new.txt"), "hello");
    assert_eq!(ide.worktree(thread), Some(worktree));
    assert_eq!(world.claude.prompts().len(), 3);
}

#[test]
fn only_talking_creates_nothing() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("run cat app.txt\nsay Read");
    assert_eq!(ide.worktree(thread), None);
    assert_eq!(git(&world.main(), &["worktree", "list"]).lines().count(), 1);
}

#[test]
fn tools_at_the_same_time_share_the_worktree() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("together write a.txt 1 & write b.txt 2 & run touch c.txt & write d 4");
    let folder = ide.folder(thread);
    for file in ["a.txt", "b.txt", "c.txt", "d"] {
        assert!(folder.join(file).exists(), "{file}");
    }
    let created = |line: &&String| line.contains("Worktree created");
    assert_eq!(ide.shown(thread).iter().filter(created).count(), 1);
    assert_eq!(git(&world.main(), &["worktree", "list"]).lines().count(), 2);
    assert_eq!(git(&world.main(), &["status", "--porcelain"]), "");
    ide.open_thread(thread);
}

#[test]
fn the_notice_takes_the_place_of_a_call_shown_later() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("hasty write a.txt 1");
    let shown = ide.shown(thread);
    assert!(shown[1].starts_with("notice: Worktree created"), "{shown:?}");
    assert!(shown[2].starts_with("Done: Write"), "{shown:?}");
    assert_eq!(shown.len(), 3, "{shown:?}");
    ide.open_thread(thread);
}

#[test]
fn an_agent_that_does_not_stop_by_itself_is_stopped() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("insist\nwrite a.txt 1\nsay Done");
    assert_eq!(read(&ide.folder(thread), "a.txt"), "1");
    assert_eq!(git(&world.main(), &["status", "--porcelain"]), "");
    assert!(!ide.shows(thread, "You stopped"));
    ide.open_thread(thread);
}

#[test]
fn what_stays_behind_in_the_main_folder_is_mentioned() {
    let world = World::new();
    write(&world.main(), "app.txt", "changed");
    write(&world.main(), "draft.txt", "new");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    assert!(ide.shows(thread, "It does not include 2 uncommitted files of the project folder."));
    assert_eq!(read(&world.main(), "app.txt"), "changed");
    assert_eq!(read(&ide.folder(thread), "app.txt"), "one\ntwo\nthree\n");
}

#[test]
fn a_worktree_that_cannot_be_created_is_explained() {
    let world = World::new();
    let mut ide = world.ide();
    let obstacle = world.path("data").join("worktrees");
    std::fs::write(&obstacle, "").unwrap();
    let thread = ide.run_new("write a.txt 1\nsay Sorry");
    assert_eq!(ide.worktree(thread), None);
    assert!(ide.shows(thread, "notice: Could not create the worktree: "));
    assert!(ide.shows(thread, "Denied: Write"));
    assert_eq!(git(&world.main(), &["status", "--porcelain"]), "");
    assert_eq!(git(&world.main(), &["branch"]), "* main");

    std::fs::remove_file(obstacle).unwrap();
    ide.run(thread, "write a.txt 1");
    assert_eq!(read(&ide.folder(thread), "a.txt"), "1");
}

#[test]
fn the_main_folder_stays_out_of_reach() {
    let world = World::new();
    let main = world.main();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    ide.run(thread, &format!("write {}/b.txt 2\nrun cd {} && touch c.txt", main.display(), main.display()));
    assert_eq!(ide.shown(thread).iter().filter(|line| line.starts_with("Denied")).count(), 2);
    assert_eq!(git(&main, &["status", "--porcelain"]), "");
}

#[test]
fn it_starts_from_the_commit_the_agent_read() {
    let world = World::new();
    git(&world.main(), &["switch", "-qc", "feature"]);
    commit(&world.main(), "feature.txt", "1");
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    assert!(ide.folder(thread).join("feature.txt").exists());
    ide.send(Command::OpenThread { thread });
}
