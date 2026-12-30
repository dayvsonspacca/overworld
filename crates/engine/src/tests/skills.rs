use std::fs;
use std::path::{Path, PathBuf};

use overworld_core::engine::{Command, Event};
use overworld_core::skill::{Skill, SkillDraft, SkillId};

use super::fake::Did;
use super::ide::Ide;
use super::world::{World, read, write};

fn draft(name: &str) -> SkillDraft {
    SkillDraft {
        id: SkillId::new(),
        name: name.into(),
        description: format!("Use for {name}"),
        body: format!("How to {name}"),
        add: vec![],
        remove: vec![],
    }
}

fn listed(ide: &mut Ide) -> Vec<Skill> {
    ide.expect("the skills", |event| match event {
        Event::Skills(skills) => Some(skills.clone()),
        _ => None,
    })
}

fn save(ide: &mut Ide, draft: &SkillDraft) -> Skill {
    ide.send(Command::SaveSkill(draft.clone()));
    listed(ide).into_iter().find(|skill| skill.id == draft.id).unwrap()
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder.join("skills")).unwrap();
    let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn sessions(world: &World) -> usize {
    world.agent.count(|did| matches!(did, Did::New { .. } | Did::Resume { .. }))
}

#[test]
fn an_old_version_comes_back_with_its_files() {
    let world = World::new();
    let mut ide = world.open();
    let from = world.path("Meus arquivos/ação");
    write(&from, "run.sh", "one");
    let first = save(&mut ide, &SkillDraft { add: vec![from.join("run.sh"), from.clone()], ..draft("rust") });
    assert_eq!(first.files, ["ação/run.sh", "run.sh"]);

    let change = SkillDraft { id: first.id, body: "New".into(), remove: vec!["run.sh".into()], ..draft("rust") };
    let second = save(&mut ide, &change);
    assert_eq!((second.version, second.files.as_slice()), (2, &["ação/run.sh".to_owned()][..]));

    ide.send(Command::RestoreSkillVersion { skill: first.id, version: 1 });
    let third = &listed(&mut ide)[0];
    assert_eq!((third.version, &third.body, &third.files), (3, &first.body, &first.files));
    ide.send(Command::ListSkillVersions { skill: first.id });
    let versions = ide.expect("the versions", |event| match event {
        Event::SkillVersions { versions, .. } => {
            Some(versions.iter().map(|version| version.number).collect::<Vec<_>>())
        }
        _ => None,
    });
    assert_eq!(versions, [3, 2, 1]);
    ide.send(Command::ReadSkillVersion { skill: first.id, version: 2 });
    let shown = ide.expect("the version", |event| match event {
        Event::SkillVersion(skill) => Some(skill.clone()),
        _ => None,
    });
    assert_eq!(shown, second);
}

#[test]
fn what_cannot_be_saved_leaves_nothing_behind() {
    let world = World::new();
    let mut ide = world.open();
    save(&mut ide, &draft("rust"));
    let missing = SkillDraft { add: vec![world.path("nothing.txt")], ..draft("tests") };
    let outside = SkillDraft { remove: vec!["../../../overworld.db".into()], ..draft("tests") };
    let text = SkillDraft { add: vec![world.path("skill.md")], ..draft("tests") };
    for (wrong, why) in [
        (draft("Not Valid"), "lowercase"),
        (draft("rust"), "already has this name"),
        (missing, "Could not read"),
        (outside, "not a file of this skill"),
        (text, "writes by itself"),
    ] {
        let error = ide.refused(Command::SaveSkill(wrong.clone()));
        assert!(error.contains(why), "{error}");
        let folder = world.path("data/skills").join(wrong.id.0.to_string()).join("1");
        assert!(!folder.exists(), "{why}");
    }
    assert!(world.path("data/overworld.db").exists());
}

#[test]
fn imports_the_folder_of_a_skill_without_its_powers() {
    let world = World::new();
    let mut ide = world.open();
    let folder = world.path("Skills do João/write-pdf");
    write(&folder, "SKILL.md", "---\ndescription: Use when: PDF\nallowed-tools: Bash\nhooks: {}\n---\n# PDF");
    write(&folder, "scripts/run.py", "1");
    write(&folder, ".git/config", "x");
    #[cfg(unix)]
    std::os::unix::fs::symlink(world.main().join(".env"), folder.join("link")).unwrap();

    ide.send(Command::ImportSkill { path: folder.clone() });
    let skill = listed(&mut ide).remove(0);
    let ignored = ide.expect("the import", |event| match event {
        Event::SkillImported { skill: id, ignored } => (*id == skill.id).then(|| ignored.clone()),
        _ => None,
    });
    assert_eq!(ignored, ["allowed-tools", "hooks"]);
    assert_eq!(
        (skill.name.as_str(), skill.description.as_str(), skill.body.as_str()),
        ("write-pdf", "Use when: PDF", "# PDF")
    );
    assert_eq!(skill.files, ["scripts/run.py"]);

    // From the text too, and never two with the same name.
    let error = ide.refused(Command::ImportSkill { path: folder.join("SKILL.md") });
    assert!(error.contains("already has this name"), "{error}");
    let error = ide.refused(Command::ImportSkill { path: world.main() });
    assert!(error.contains("Choose the folder of a skill"), "{error}");
}

#[test]
fn a_session_gets_the_skills_there_are_when_it_opens() {
    let world = World::new();
    let mut ide = world.ide();
    let before = ide.run_new("say Hi");
    assert_eq!(world.agent.skills(), None);

    let file = world.path("extra.txt");
    fs::write(&file, "more").unwrap();
    let rust = save(&mut ide, &SkillDraft { add: vec![file], ..draft("rust") });
    ide.run(before, "say Again");
    assert_eq!(world.agent.skills(), None, "the open session goes on");

    ide.run_new("say Hi");
    let folder = world.agent.skills().unwrap();
    assert_eq!(names(&folder), ["rust"]);
    assert_eq!(read(&folder, "skills/rust/extra.txt"), "more");
    let text = read(&folder, "skills/rust/SKILL.md");
    assert!(text.contains("Use for rust") && text.contains("How to rust"), "{text}");

    save(&mut ide, &draft("tests"));
    ide.send(Command::DeleteSkill { skill: rust.id });
    listed(&mut ide);
    ide.quit();
    let mut ide = world.open();
    ide.run(before, "say Back");
    assert_eq!(names(&world.agent.skills().unwrap()), ["tests"]);
}

#[test]
fn a_skill_asked_by_name_reaches_an_open_session() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say Hi");
    save(&mut ide, &draft("rust"));
    let opened = sessions(&world);

    ide.run(thread, "/rust fix it");
    assert_eq!(sessions(&world), opened + 1);
    assert_eq!(world.agent.prompts().last().unwrap().1, "with rust: fix it");
    assert!(ide.shows(thread, "user: /rust fix it"));
    ide.run(thread, "/rust");
    assert_eq!(world.agent.prompts().last().unwrap().1, "with rust:");
    // Not a skill: it goes as it was written.
    ide.run(thread, "/usr/bin is a folder");
    assert_eq!(world.agent.prompts().last().unwrap().1, "/usr/bin is a folder");
    assert_eq!(sessions(&world), opened + 1);
}

#[test]
fn a_skill_in_use_can_be_saved() {
    let world = World::new();
    let mut ide = world.ide();
    let skill = save(&mut ide, &draft("rust"));
    world.agent.hold("work");
    let thread = ide.new_thread("pause work");
    let folder: PathBuf = loop {
        match world.agent.skills() {
            Some(folder) => break folder,
            None => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
    };
    save(&mut ide, &SkillDraft { id: skill.id, body: "Changed".into(), ..draft("rust") });
    assert!(read(&folder, "skills/rust/SKILL.md").contains("How to rust"));
    world.agent.release("work");
    ide.finish(thread);
}
