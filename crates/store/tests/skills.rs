mod common;

use common::Fixture;
use overworld_core::skill::{Skill, SkillId};

fn skill(name: &str) -> Skill {
    Skill {
        id: SkillId::new(),
        version: 1,
        name: name.into(),
        description: "Usar em código Rust".into(),
        body: "# Título\n\"aspas\"".into(),
        files: vec!["scripts/ação.sh".into()],
        saved_at: 1_000,
    }
}

#[test]
fn every_version_stays() {
    let fixture = Fixture::new();
    let first = skill("rust");
    fixture.store.save_skill(&first).unwrap();
    let second = Skill { version: 2, name: "better-rust".into(), files: vec![], saved_at: 2_000, ..first.clone() };
    fixture.store.save_skill(&second).unwrap();

    let store = fixture.reopen();
    assert_eq!(store.skills().unwrap(), [second.clone()]);
    assert_eq!(store.skill_version(first.id, 1).unwrap(), first);
    let numbers: Vec<_> = store.skill_versions(first.id).unwrap().iter().map(|v| (v.number, v.at)).collect();
    assert_eq!(numbers, [(2, 2_000), (1, 1_000)]);
    assert!(store.skill_version(first.id, 3).is_err());
    // Two windows with the same version open.
    let error = store.save_skill(&second).unwrap_err();
    assert!(format!("{error:#}").contains("changed meanwhile"), "{error:#}");
}

#[test]
fn a_name_belongs_to_one_skill_until_it_is_deleted() {
    let fixture = Fixture::new();
    let (first, other) = (skill("rust"), skill("rust"));
    fixture.store.save_skill(&first).unwrap();
    let error = fixture.store.save_skill(&other).unwrap_err();
    assert!(format!("{error:#}").contains("already has this name"), "{error:#}");
    assert!(fixture.store.skill_versions(other.id).unwrap().is_empty());

    fixture.store.delete_skill(first.id).unwrap();
    fixture.store.save_skill(&other).unwrap();
    assert_eq!(fixture.store.skills().unwrap(), [other]);
    assert_eq!(fixture.store.skill_version(first.id, 1).unwrap(), first);
    assert!(fixture.store.delete_skill(first.id).is_err());
    assert!(fixture.store.save_skill(&Skill { version: 2, ..first }).is_err());
}

#[test]
fn skills_come_by_name() {
    let fixture = Fixture::new();
    for name in ["tests", "a11y", "rust"] {
        fixture.store.save_skill(&skill(name)).unwrap();
    }
    let names: Vec<_> = fixture.store.skills().unwrap().into_iter().map(|skill| skill.name).collect();
    assert_eq!(names, ["a11y", "rust", "tests"]);
}
