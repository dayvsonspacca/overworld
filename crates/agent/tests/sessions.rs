//! Conversations with a fake agent.

mod fake;

use std::time::Duration;

use overworld_agent::{
    Agent, Guard, Opened, Prompt, PromptError, Session, SessionOptions, StopReason, Update,
};
use overworld_core::model::{Model, Question, ToolKind, ToolState};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

fn options(cwd: &str) -> SessionOptions {
    SessionOptions {
        cwd: cwd.into(),
        model: None,
        guard: None,
        mcp_servers: Vec::new(),
    }
}

async fn open() -> Opened {
    let agent = Agent::over(fake::start(), &fake::Fake).await.unwrap();
    agent.open(options("/projeto")).await.unwrap()
}

async fn prompt(session: &Session, text: &str) -> Result<StopReason, PromptError> {
    let prompt = Prompt {
        text: text.into(),
        images: Vec::new(),
    };
    timeout(Duration::from_secs(5), session.prompt(prompt))
        .await
        .expect("the turn never ended")
}

/// What is already in the channel, without the updates of opening the session.
fn arrived(updates: &mut UnboundedReceiver<Update>) -> Vec<Update> {
    std::iter::from_fn(|| updates.try_recv().ok())
        .filter(|update| !matches!(update, Update::Models { .. } | Update::Title(_)))
        .collect()
}

fn text(updates: &mut UnboundedReceiver<Update>) -> String {
    let texts = arrived(updates)
        .into_iter()
        .filter_map(|update| match update {
            Update::Text(text) => Some(text),
            _ => None,
        });
    texts.collect()
}

async fn question(updates: &mut UnboundedReceiver<Update>) -> Question {
    let next = async {
        loop {
            if let Update::Question(question) = updates.recv().await.unwrap() {
                return question;
            }
        }
    };
    timeout(Duration::from_secs(5), next)
        .await
        .expect("no question arrived")
}

#[tokio::test]
async fn opens_with_models_and_asks_permission_by_itself() {
    let agent = Agent::over(fake::start(), &fake::Fake).await.unwrap();
    let options = SessionOptions {
        model: Some("haiku".into()),
        ..options("/projeto")
    };
    let Opened {
        session,
        mut updates,
    } = agent.open(options).await.unwrap();
    assert_eq!(session.id(), "s1");
    assert!(agent.is_alive());

    let models = |current: &str| Update::Models {
        current: Some(current.into()),
        available: [("opus", "Opus"), ("haiku", "Haiku")]
            .map(|(id, name)| Model { id: id.into(), name: name.into() })
            .to_vec(),
    };
    assert_eq!(updates.recv().await, Some(models("opus")));
    assert_eq!(updates.recv().await, Some(Update::Title("Título".into())));
    assert_eq!(updates.recv().await, Some(models("haiku")));
    assert!(session.set_model("inexistente").await.is_err());
}

#[tokio::test]
async fn an_agent_that_cannot_wait_for_the_gate_is_not_used_with_it() {
    let agent = Agent::over(fake::start(), &fake::Fake).await.unwrap();
    let guarded = || SessionOptions {
        guard: Some(Guard {
            exe: "/ide".into(),
            args: Vec::new(),
        }),
        ..options("/projeto")
    };
    for opened in [
        agent.open(guarded()).await,
        agent.resume("s1", guarded()).await,
    ] {
        let Some(PromptError::Failed(reason)) = opened.err() else {
            panic!("the session was opened");
        };
        assert!(reason.contains("cannot be stopped"), "{reason}");
    }
}

#[tokio::test]
async fn text_arrives_before_the_turn_ends() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    assert_eq!(prompt(&session, "texto").await, Ok(StopReason::EndTurn));
    let expected = ["Olá", ", mundo", "\n\nFim"].map(|text| Update::Text(text.into()));
    assert_eq!(arrived(&mut updates), expected);

    prompt(&session, "texto").await.unwrap();
    assert_eq!(text(&mut updates), "Olá, mundo\n\nFim");
}

#[tokio::test]
async fn tool_patches_become_whole_calls() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    prompt(&session, "ferramenta").await.unwrap();
    let calls: Vec<_> = arrived(&mut updates)
        .into_iter()
        .map(|update| match update {
            Update::Tool(call) => call,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        calls.len(),
        3,
        "a patch that changes nothing is not sent: {calls:?}"
    );
    let last = calls.last().unwrap();
    assert_eq!((last.key.as_str(), last.title.as_str()), ("t1", "ls"));
    assert_eq!(
        (last.kind, last.state),
        (ToolKind::Command, ToolState::Done)
    );
    assert_eq!(last.detail, "$ ls\n\na.rs");
}

#[tokio::test]
async fn permission_is_answered() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    let turn = tokio::spawn({
        let session = session.clone();
        async move { prompt(&session, "permissão").await }
    });
    let question = question(&mut updates).await;
    assert_eq!(question.text, "The agent wants to run:\n\ngit push");
    let labels: Vec<_> = question
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(labels, ["Allow", "Deny"]);

    assert!(session.answer(question.id, "sempre".into()).await.is_err());
    session.answer(question.id, "sim".into()).await.unwrap();
    assert_eq!(turn.await.unwrap(), Ok(StopReason::EndTurn));
    assert!(text(&mut updates).contains("\"sim\""));
    assert!(session.answer(question.id, "sim".into()).await.is_err());
}

#[tokio::test]
async fn a_question_says_why_it_is_asked() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    session.explain_next("outra", "Not this one.");
    session.explain_next("t1", "The agent is about to push the branch x.");
    for expected in [
        "The agent is about to push the branch x.\n\nThe agent wants to run:\n\ngit push",
        "The agent wants to run:\n\ngit push",
    ] {
        let turn = tokio::spawn({
            let session = session.clone();
            async move { prompt(&session, "permissão").await }
        });
        let question = question(&mut updates).await;
        assert_eq!(question.text, expected);
        session.answer(question.id, "sim".into()).await.unwrap();
        turn.await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn cancelling_closes_the_open_question() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    let turn = tokio::spawn({
        let session = session.clone();
        async move { prompt(&session, "permissão").await }
    });
    let question = question(&mut updates).await;
    session.cancel().await;
    assert_eq!(turn.await.unwrap(), Ok(StopReason::Cancelled));
    assert!(arrived(&mut updates).contains(&Update::QuestionClosed(question.id)));
    assert!(session.answer(question.id, "sim".into()).await.is_err());
}

#[tokio::test]
async fn a_form_becomes_one_question_after_another() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    let turn = tokio::spawn({
        let session = session.clone();
        async move { prompt(&session, "pergunta").await }
    });
    let color = question(&mut updates).await;
    assert!(color.free_text);
    session.answer(color.id, "Roxo".into()).await.unwrap();

    let databases = question(&mut updates).await;
    assert!(!databases.free_text && databases.text.starts_with("Quais bancos?"));
    assert!(session.answer(databases.id, "MySQL".into()).await.is_err());
    session
        .answer(databases.id, "Redis, Postgres".into())
        .await
        .unwrap();

    turn.await.unwrap().unwrap();
    let answer: serde_json::Value = serde_json::from_str(&text(&mut updates)).unwrap();
    assert_eq!(
        answer,
        serde_json::json!({ "action": "accept", "content": {
            "question_0_custom": "Roxo", "question_1": ["Redis", "Postgres"] } })
    );
}

#[tokio::test]
async fn cancels_and_goes_on() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    let turn = tokio::spawn({
        let session = session.clone();
        async move { prompt(&session, "espera").await }
    });
    while !matches!(updates.recv().await.unwrap(), Update::Text(_)) {}
    session.cancel().await;
    assert_eq!(turn.await.unwrap(), Ok(StopReason::Cancelled));

    assert_eq!(prompt(&session, "texto").await, Ok(StopReason::EndTurn));
    assert_eq!(text(&mut updates), "Olá, mundo\n\nFim");
}

#[tokio::test]
async fn errors_come_in_words() {
    let Opened { session, .. } = open().await;
    let PromptError::Failed(reason) = prompt(&session, "erro").await.unwrap_err() else {
        panic!("not signed out");
    };
    assert!(reason.contains("limite atingido"), "{reason}");
    assert_eq!(
        prompt(&session, "deslogado").await,
        Err(PromptError::SignedOut)
    );
}

#[tokio::test]
async fn opening_signed_out_says_so() {
    let agent = Agent::over(fake::start(), &fake::Fake).await.unwrap();
    let error = agent.open(options("/deslogado")).await.err();
    assert_eq!(error, Some(PromptError::SignedOut));
}

#[tokio::test]
async fn unknown_requests_are_refused() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    prompt(&session, "arquivo").await.unwrap();
    assert_eq!(text(&mut updates), "-32601");
}

#[tokio::test]
async fn resuming_does_not_repeat_the_conversation() {
    let agent = Agent::over(fake::start(), &fake::Fake).await.unwrap();
    let Opened {
        session,
        mut updates,
    } = agent.resume("antiga", options("/worktree")).await.unwrap();
    assert_eq!(session.id(), "antiga");
    prompt(&session, "texto").await.unwrap();
    assert_eq!(text(&mut updates), "Olá, mundo\n\nFim");

    session.close().await;
    let reopened = agent.resume("antiga", options("/worktree")).await.unwrap();
    assert_eq!(
        prompt(&reopened.session, "texto").await,
        Ok(StopReason::EndTurn)
    );
}

#[tokio::test]
async fn a_form_without_fields_is_confirmed_by_the_user() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    for (label, action) in [("Confirm", "accept"), ("Decline", "decline")] {
        let turn = tokio::spawn({
            let session = session.clone();
            async move { prompt(&session, "confirmação").await }
        });
        let question = question(&mut updates).await;
        assert_eq!(question.text, "Apagar o banco?");
        let option = question.options.iter().find(|option| option.label == label);
        let key = option.unwrap().key.clone();
        session.answer(question.id, key).await.unwrap();
        turn.await.unwrap().unwrap();
        assert!(text(&mut updates).contains(action));
    }
}

#[tokio::test]
async fn a_late_patch_does_not_blank_a_finished_call() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    prompt(&session, "ferramenta").await.unwrap();
    arrived(&mut updates);
    prompt(&session, "tardia").await.unwrap();
    assert_eq!(arrived(&mut updates), []);
}

#[tokio::test]
async fn a_message_stopped_before_it_is_sent_never_goes() {
    let Opened {
        session,
        mut updates,
    } = open().await;
    let turn = prompt(&session, "texto");
    tokio::pin!(turn);
    // One poll starts the turn, and leaves it waiting for the content.
    assert!(poll(turn.as_mut()).is_pending());
    session.cancel().await;
    assert_eq!(turn.await, Ok(StopReason::Cancelled));
    assert_eq!(arrived(&mut updates), []);
    assert_eq!(prompt(&session, "texto").await, Ok(StopReason::EndTurn));
}

fn poll<F: Future>(future: std::pin::Pin<&mut F>) -> std::task::Poll<F::Output> {
    future.poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
}

#[tokio::test]
async fn does_not_open_without_the_manual_mode() {
    let agent = Agent::over(fake::start(), &fake::Fake).await.unwrap();
    let error = agent.open(options("/sem-modo")).await.err();
    assert!(matches!(error, Some(PromptError::Failed(_))), "{error:?}");
}
