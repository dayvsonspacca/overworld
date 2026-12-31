//! What "Push" writes for the other machine, since the conversation does not go along.
//!
//! It is the message of the branch's last commit, so it needs nothing but git.

use overworld_core::model::{Message, MessageBody, Thread};

/// Says that the message is ours, and where the part for the agent begins.
const MARK: &str = "Overworld-Resume:";
const MAX_REQUEST: usize = 1_500;
const MAX_ANSWER: usize = 3_000;

pub(crate) fn write(thread: &Thread, messages: &[Message]) -> String {
    let mut request = None;
    let mut answer = None;
    for message in messages.iter().rev() {
        match &message.body {
            MessageBody::Agent { text } if answer.is_none() => answer = Some(text),
            MessageBody::User { text } => {
                request = Some(text);
                break;
            }
            _ => {}
        }
    }
    let mut note = format!("wip: {}\n\n{MARK}\n", thread.title);
    if let Some(request) = request {
        note.push_str(&format!("\nLast request:\n{}\n", cut(request, MAX_REQUEST)));
    }
    if let Some(answer) = answer {
        note.push_str(&format!("\nWhere it stopped:\n{}\n", cut(answer, MAX_ANSWER)));
    }
    note
}

/// Title and summary, when the commit message was written by [`write`].
pub(crate) fn read(message: &str) -> Option<(String, String)> {
    let (head, summary) = message.split_once(MARK)?;
    let title = head.trim();
    let title = title.strip_prefix("wip:").unwrap_or(title).trim();
    Some((title.to_owned(), summary.trim().to_owned()))
}

fn cut(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.into();
    }
    // The end says more about where the work stopped.
    let skipped = text.chars().count() - max;
    let end: String = text.chars().skip(skipped).collect();
    format!("[…] {end}")
}

#[cfg(test)]
mod tests {
    use overworld_core::model::{MessageId, ProjectId, ThreadId, ThreadState};

    use super::*;

    #[test]
    fn what_is_written_is_read() {
        let thread = Thread {
            id: ThreadId::new(),
            project: ProjectId::new(),
            parent: None,
            title: "Tela de avaliação".into(),
            state: ThreadState::Idle,
            model: None,
            worktree: None,
            updated_at: 0,
            usage: None,
            pull_request: None,
            closed: false,
        };
        let say = |body| Message {
            id: MessageId::new(),
            at: 0,
            body,
        };
        let messages = [
            say(MessageBody::User { text: "old".into() }),
            say(MessageBody::User { text: "Add stars".into() }),
            say(MessageBody::Agent { text: format!("{}## Done\nThe form is missing", "x".repeat(4_000)) }),
            say(MessageBody::Notice { text: "nothing".into() }),
        ];
        let note = write(&thread, &messages);
        assert!(note.starts_with("wip: Tela de avaliação\n"));
        let (title, summary) = read(&note).unwrap();
        assert_eq!(title, "Tela de avaliação");
        assert!(summary.contains("Add stars") && !summary.contains("old"));
        assert!(summary.ends_with("The form is missing"));
        assert!(note.len() < 5_000);
        assert_eq!(read("feat: something"), None);
    }
}
