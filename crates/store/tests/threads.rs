mod common;

use common::{Fixture, message, thread};
use overworld_core::model::{
    MessageBody, ProjectId, PullRequestLink, PullRequestState, Thread, ThreadId, ThreadState,
    Usage, Worktree,
};
use uuid::Uuid;

fn changed_at(fixture: &Fixture) -> i64 {
    fixture
        .raw()
        .query_row("SELECT changed_at FROM threads", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn round_trips_every_state() {
    let fixture = Fixture::new();
    let project = fixture.saved_project().id;
    let states = [
        ThreadState::Working,
        ThreadState::WaitingForUser,
        ThreadState::Finished,
        ThreadState::Idle,
        ThreadState::Failed("The \"agent\" fell:\nsem conexão".into()),
    ];
    let mut expected = Vec::new();
    for (state, updated_at) in states.into_iter().zip((1..=5).rev()) {
        let thread = Thread {
            state,
            updated_at,
            ..thread(project)
        };
        fixture.store.save_thread(&thread).unwrap();
        expected.push(thread);
    }
    assert_eq!(fixture.reopen().threads().unwrap(), expected);
}

#[test]
fn round_trips_every_field() {
    let fixture = Fixture::new();
    let parent = fixture.saved_thread();
    let mut child = Thread {
        parent: Some(parent.id),
        title: "Ação rápida".into(),
        model: Some("opus".into()),
        worktree: Some(Worktree {
            path: "/home/joão/minhas worktrees/x".into(),
            branch: "thread/ação".into(),
            base: "abc123".into(),
        }),
        updated_at: 2_000,
        usage: Some(Usage {
            context_used: 12,
            context_size: u64::MAX,
        }),
        pull_request: Some(PullRequestLink {
            url: "https://github.com/me/app/pull/7".into(),
            state: PullRequestState::Merged,
        }),
        closed: true,
        ..thread(parent.project)
    };
    fixture.store.save_thread(&child).unwrap();
    assert_eq!(
        fixture.store.threads().unwrap(),
        [child.clone(), parent.clone()]
    );

    child.worktree = None;
    child.usage = None;
    child.model = None;
    child.parent = None;
    child.pull_request = None;
    child.closed = false;
    fixture.store.save_thread(&child).unwrap();
    assert_eq!(fixture.store.threads().unwrap(), [child, parent]);
}

#[test]
fn lists_the_last_updated_first() {
    let fixture = Fixture::new();
    let mut first = fixture.saved_thread();
    let second = Thread {
        updated_at: 2_000,
        ..thread(first.project)
    };
    fixture.store.save_thread(&second).unwrap();
    assert_eq!(
        fixture.store.threads().unwrap(),
        [second.clone(), first.clone()]
    );

    first.updated_at = 3_000;
    fixture.store.save_thread(&first).unwrap();
    assert_eq!(fixture.store.threads().unwrap(), [first, second]);
}

#[test]
fn lists_only_threads_of_this_machine() {
    let fixture = Fixture::new();
    let thread = fixture.saved_thread();
    let raw = fixture.raw();
    let other = Uuid::now_v7();
    raw.execute(
        "INSERT INTO machines (id, changed_at) VALUES (?1, 1)",
        [other.as_bytes()],
    )
    .unwrap();
    raw.execute("UPDATE threads SET machine_id = ?1", [other.as_bytes()])
        .unwrap();
    assert!(fixture.store.threads().unwrap().is_empty());

    // Saving does not take the thread from its owner.
    fixture.store.save_thread(&thread).unwrap();
    assert!(fixture.store.threads().unwrap().is_empty());
}

#[test]
fn bumps_only_what_changed() {
    let fixture = Fixture::new();
    let mut thread = fixture.saved_thread();
    let before = changed_at(&fixture);
    fixture.store.save_thread(&thread).unwrap();
    fixture.store.set_session(thread.id, None).unwrap();
    assert_eq!(changed_at(&fixture), before);

    thread.state = ThreadState::Working;
    fixture.store.save_thread(&thread).unwrap();
    let saved = changed_at(&fixture);
    assert!(saved > before);

    fixture.store.set_session(thread.id, Some("s")).unwrap();
    assert!(changed_at(&fixture) > saved);
}

#[test]
fn keeps_the_session_apart_from_the_thread() {
    let fixture = Fixture::new();
    let mut thread = fixture.saved_thread();
    let store = &fixture.store;
    assert_eq!(store.session(thread.id).unwrap(), None);

    store.set_session(thread.id, Some("sessão-1")).unwrap();
    thread.title = "Outro".into();
    store.save_thread(&thread).unwrap();
    let session = fixture.reopen().session(thread.id).unwrap();
    assert_eq!(session.as_deref(), Some("sessão-1"));

    store.set_session(thread.id, None).unwrap();
    assert_eq!(store.session(thread.id).unwrap(), None);
}

#[test]
fn refuses_a_session_for_an_unknown_thread() {
    let fixture = Fixture::new();
    let unknown = ThreadId::new();
    assert!(fixture.store.set_session(unknown, Some("s")).is_err());
    assert_eq!(fixture.store.session(unknown).unwrap(), None);
}

#[test]
fn needs_an_existing_project_and_parent() {
    let fixture = Fixture::new();
    let store = &fixture.store;
    assert!(store.save_thread(&thread(ProjectId::new())).is_err());

    let orphan = Thread {
        parent: Some(ThreadId::new()),
        ..thread(fixture.saved_project().id)
    };
    assert!(store.save_thread(&orphan).is_err());
    assert!(store.threads().unwrap().is_empty());
}

#[test]
fn survives_a_state_from_a_newer_version() {
    let fixture = Fixture::new();
    let thread = Thread {
        state: ThreadState::Working,
        ..fixture.saved_thread()
    };
    fixture.store.save_thread(&thread).unwrap();
    fixture
        .raw()
        .execute(
            r#"UPDATE threads SET state = '{"Sleeping":1}', usage = '{"tokens":1}'"#,
            [],
        )
        .unwrap();
    let expected = Thread {
        state: ThreadState::Idle,
        ..thread
    };
    assert_eq!(fixture.store.threads().unwrap(), [expected]);
}

#[test]
fn remembers_that_the_model_was_picked() {
    let fixture = Fixture::new();
    let mut thread = fixture.saved_thread();
    assert!(!fixture.store.model_picked(thread.id).unwrap());
    fixture.store.set_model_picked(thread.id).unwrap();
    thread.model = Some("opus".into());
    fixture.store.save_thread(&thread).unwrap();
    assert!(fixture.reopen().model_picked(thread.id).unwrap());
    assert_eq!(fixture.store.threads().unwrap(), [thread]);
}

#[test]
fn deletes_a_thread_with_its_messages() {
    let fixture = Fixture::new();
    let parent = fixture.saved_thread();
    let child = Thread {
        parent: Some(parent.id),
        ..thread(parent.project)
    };
    let store = &fixture.store;
    store.save_thread(&child).unwrap();
    let text = MessageBody::User { text: "oi".into() };
    store.save_message(parent.id, &message(text)).unwrap();

    store.delete_thread(parent.id).unwrap();
    let orphan = Thread {
        parent: None,
        ..child
    };
    assert_eq!(fixture.reopen().threads().unwrap(), [orphan]);
    assert!(store.messages(parent.id).unwrap().is_empty());
}
