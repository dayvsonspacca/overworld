mod common;

use std::path::PathBuf;

use common::{Fixture, project};
use overworld_core::model::{Project, ProjectId};
use uuid::Uuid;

const REMOTE: &str = "github.com/dayvsonspacca/overworld";

fn changed_at(fixture: &Fixture, table: &str) -> i64 {
    fixture
        .raw()
        .query_row(&format!("SELECT changed_at FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

#[test]
fn round_trips_by_name() {
    let fixture = Fixture::new();
    let mut last = project("zed");
    last.remote = Some(REMOTE.into());
    last.path = PathBuf::from("/home/joão/Meus Projetos/ação");
    let first = project("Abacate");
    let middle = project("banana");
    for project in [&last, &middle, &first] {
        fixture.store.save_project(project).unwrap();
    }
    let expected = vec![first, middle, last];
    assert_eq!(fixture.store.projects().unwrap(), expected);
    assert_eq!(fixture.reopen().projects().unwrap(), expected);
}

#[test]
fn updates_in_place() {
    let fixture = Fixture::new();
    let saved = fixture.saved_project();
    let changed = Project {
        id: saved.id,
        name: "Outro nome".into(),
        path: "/outro/lugar".into(),
        remote: Some(REMOTE.into()),
    };
    fixture.store.save_project(&changed).unwrap();
    assert_eq!(fixture.store.projects().unwrap(), [changed]);
}

#[test]
fn bumps_only_what_changed() {
    let fixture = Fixture::new();
    let mut project = fixture.saved_project();
    let shared = changed_at(&fixture, "projects");
    let local = changed_at(&fixture, "project_paths");

    fixture.store.save_project(&project).unwrap();
    assert_eq!(changed_at(&fixture, "projects"), shared);
    assert_eq!(changed_at(&fixture, "project_paths"), local);

    project.path = "/outro".into();
    fixture.store.save_project(&project).unwrap();
    assert_eq!(changed_at(&fixture, "projects"), shared);
    assert!(changed_at(&fixture, "project_paths") > local);

    project.name = "Outro".into();
    fixture.store.save_project(&project).unwrap();
    assert!(changed_at(&fixture, "projects") > shared);
}

#[test]
fn knows_projects_of_other_machines_only_by_remote() {
    let fixture = Fixture::new();
    let id = ProjectId::new();
    let other = Uuid::now_v7();
    let raw = fixture.raw();
    raw.execute(
        "INSERT INTO machines (id, changed_at) VALUES (?1, 1)",
        [other.as_bytes()],
    )
    .unwrap();
    raw.execute(
        "INSERT INTO projects (id, name, remote, changed_at) VALUES (?1, 'Overworld', ?2, 1)",
        rusqlite::params![id.0.as_bytes(), REMOTE],
    )
    .unwrap();
    raw.execute(
        "INSERT INTO project_paths (project_id, machine_id, path, changed_at)
         VALUES (?1, ?2, 'C:\\overworld', 1)",
        [id.0.as_bytes(), other.as_bytes()],
    )
    .unwrap();

    assert!(fixture.store.projects().unwrap().is_empty());
    assert_eq!(fixture.store.project_by_remote(REMOTE).unwrap(), Some(id));
    assert_eq!(fixture.store.project_by_remote("outro").unwrap(), None);

    let here = Project {
        id,
        remote: Some(REMOTE.into()),
        ..project("Overworld")
    };
    fixture.store.save_project(&here).unwrap();
    assert_eq!(fixture.store.projects().unwrap(), [here]);
    let paths: i64 = raw
        .query_row("SELECT count(*) FROM project_paths", [], |row| row.get(0))
        .unwrap();
    assert_eq!(paths, 2);
}

#[cfg(unix)]
#[test]
fn refuses_a_path_that_is_not_text() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let fixture = Fixture::new();
    let mut project = project("Overworld");
    project.path = OsStr::from_bytes(b"/tmp/\xff").into();
    assert!(fixture.store.save_project(&project).is_err());
    assert!(fixture.store.projects().unwrap().is_empty());
}
