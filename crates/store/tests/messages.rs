mod common;

use common::{Fixture, agent, message, thread};
use overworld_core::model::{
    Message, MessageBody, Question, QuestionId, QuestionOption, ThreadId, ToolCall, ToolKind,
    ToolState,
};
use overworld_store::Store;

fn tool(kind: ToolKind, state: ToolState) -> MessageBody {
    MessageBody::Tool(ToolCall {
        key: "toolu_1".into(),
        kind,
        title: "cargo test".into(),
        state,
        detail: "linha 1\nlinha 2 \u{1b}[31m\0 fim".into(),
    })
}

fn row(fixture: &Fixture, message: &Message) -> (String, String, i64) {
    fixture
        .raw()
        .query_row(
            "SELECT kind, body, changed_at FROM messages WHERE id = ?1",
            [message.id.0.as_bytes()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
}

fn set_body(fixture: &Fixture, message: &Message, body: &str) {
    fixture
        .raw()
        .execute(
            "UPDATE messages SET body = ?2 WHERE id = ?1",
            rusqlite::params![message.id.0.as_bytes(), body],
        )
        .unwrap();
}

#[test]
fn round_trips_every_body() {
    let fixture = Fixture::new();
    let thread = fixture.saved_thread().id;
    let mut bodies = vec![
        MessageBody::User {
            text: "Olá, \"mundo\" 👋\n".into(),
        },
        MessageBody::Agent {
            text: "# Título\n```rust\nfn main() {}\n```".into(),
        },
        MessageBody::Notice {
            text: "Worktree criada.".into(),
        },
    ];
    for kind in [
        ToolKind::Read,
        ToolKind::Edit,
        ToolKind::Command,
        ToolKind::Search,
        ToolKind::Web,
        ToolKind::Other,
    ] {
        bodies.push(tool(kind, ToolState::Done));
    }
    for state in [ToolState::Running, ToolState::Failed, ToolState::Denied] {
        bodies.push(tool(ToolKind::Command, state));
    }
    for (detail, answer) in [(None, None), (Some("Detalhe"), Some("a"))] {
        bodies.push(MessageBody::Question(Question {
            id: QuestionId::new(),
            text: "Pode?".into(),
            options: vec![QuestionOption {
                key: "a".into(),
                label: "Sim".into(),
                detail: detail.map(Into::into),
            }],
            free_text: detail.is_some(),
            answer: answer.map(Into::into),
        }));
    }

    let messages: Vec<_> = bodies.into_iter().map(message).collect();
    for message in &messages {
        fixture.store.save_message(thread, message).unwrap();
    }
    assert_eq!(fixture.store.messages(thread).unwrap(), messages);
    assert_eq!(fixture.reopen().messages(thread).unwrap(), messages);
}

#[test]
fn keeps_the_position_when_a_message_grows() {
    let fixture = Fixture::new();
    let thread = fixture.saved_thread().id;
    let mut first = agent("a");
    let mut second = agent("b");
    // The clock may go back between two messages.
    second.at = 1;
    for message in [&first, &second] {
        fixture.store.save_message(thread, message).unwrap();
    }
    for text in ["ab", "abc", "abcd"] {
        first.body = MessageBody::Agent { text: text.into() };
        first.at += 1;
        fixture.store.save_message(thread, &first).unwrap();
    }
    second.body = tool(ToolKind::Read, ToolState::Done);
    fixture.store.save_message(thread, &second).unwrap();
    let third = agent("c");
    fixture.store.save_message(thread, &third).unwrap();

    assert_eq!(row(&fixture, &second).0, "tool");
    assert_eq!(
        fixture.reopen().messages(thread).unwrap(),
        [first, second, third]
    );
}

#[test]
fn separates_threads() {
    let fixture = Fixture::new();
    let first = fixture.saved_thread();
    let second = thread(first.project);
    fixture.store.save_thread(&second).unwrap();
    let message = agent("a");
    fixture.store.save_message(first.id, &message).unwrap();

    assert!(fixture.store.messages(second.id).unwrap().is_empty());
    assert!(fixture.store.save_message(second.id, &message).is_err());
    assert_eq!(fixture.store.messages(first.id).unwrap(), [message]);
}

#[test]
fn needs_an_existing_thread() {
    let fixture = Fixture::new();
    let unknown = ThreadId::new();
    assert!(fixture.store.save_message(unknown, &agent("a")).is_err());
    assert!(fixture.store.messages(unknown).unwrap().is_empty());
}

#[test]
fn bumps_only_what_changed() {
    let fixture = Fixture::new();
    let thread = fixture.saved_thread().id;
    let mut message = agent("a");
    fixture.store.save_message(thread, &message).unwrap();
    let before = row(&fixture, &message).2;
    fixture.store.save_message(thread, &message).unwrap();
    assert_eq!(row(&fixture, &message).2, before);

    message.at += 1;
    fixture.store.save_message(thread, &message).unwrap();
    assert!(row(&fixture, &message).2 > before);
}

#[test]
fn never_loses_a_body_from_a_newer_version() {
    let newer = [
        r#"{"Video":{"url":"x"}}"#,
        r#"{"Tool":{"key":"k","kind":"Dream","title":"","state":"Done","detail":""}}"#,
        "not json",
    ];
    for body in newer {
        let fixture = Fixture::new();
        let store = &fixture.store;
        let thread = fixture.saved_thread().id;
        let messages = [agent("a"), agent("b"), agent("c")];
        for message in &messages {
            store.save_message(thread, message).unwrap();
        }
        set_body(&fixture, &messages[1], body);
        let original = row(&fixture, &messages[1]);

        let read = store.messages(thread).unwrap();
        assert_eq!(read[0], messages[0]);
        assert_eq!(read[2], messages[2]);
        assert_eq!(read[1].id, messages[1].id);
        let MessageBody::Notice { text } = &read[1].body else {
            panic!("expected a notice, got {:?}", read[1].body);
        };
        assert!(text.contains("versão mais nova"), "{text}");

        // Saving back what was read is harmless, and anything else is refused.
        store.save_message(thread, &read[1]).unwrap();
        assert!(store.save_message(thread, &messages[1]).is_err());
        assert_eq!(row(&fixture, &messages[1]), original);
    }
}

#[test]
fn keeps_unknown_fields_of_an_unchanged_message() {
    let fixture = Fixture::new();
    let thread = fixture.saved_thread().id;
    let message = agent("a");
    fixture.store.save_message(thread, &message).unwrap();
    let body = r#"{"Agent":{"text":"a","language":"pt"}}"#;
    set_body(&fixture, &message, body);

    let read = fixture.store.messages(thread).unwrap();
    assert_eq!(read, [message]);
    fixture.store.save_message(thread, &read[0]).unwrap();
    assert_eq!(row(&fixture, &read[0]).1, body);
}

#[test]
fn two_stores_write_to_the_same_file() {
    const EACH: usize = 100;
    let fixture = Fixture::new();
    let thread = fixture.saved_thread().id;
    let other = fixture.reopen();
    let write = |store: &Store| {
        for _ in 0..EACH {
            store.save_message(thread, &agent("a")).unwrap();
        }
    };
    std::thread::scope(|scope| {
        scope.spawn(|| write(&fixture.store));
        scope.spawn(|| write(&fixture.store));
        scope.spawn(|| write(&other));
    });
    let messages = fixture.store.messages(thread).unwrap();
    assert_eq!(messages.len(), 3 * EACH);
    assert_eq!(other.messages(thread).unwrap(), messages);
}
