use anyhow::{Context, Result, bail, ensure};
use overworld_core::model::{Message, MessageBody, MessageId, ThreadId, Timestamp};
use rusqlite::{OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use crate::{Store, now};

/// Shown in place of a body that this version cannot read.
const UNREADABLE: &str = "Esta mensagem foi salva por uma versão mais nova do Overworld. Atualize o Overworld para vê-la.";

impl Store {
    /// The messages of the thread, in the order they were first saved.
    ///
    /// One that this version cannot read comes as a notice, and stays intact in
    /// the database.
    pub fn messages(&self, thread: ThreadId) -> Result<Vec<Message>> {
        self.read_messages(thread)
            .context("Não consegui ler as mensagens da thread.")
    }

    fn read_messages(&self, thread: ThreadId) -> rusqlite::Result<Vec<Message>> {
        let connection = self.connection();
        let mut statement = connection.prepare_cached(
            "SELECT id, at, body FROM messages WHERE thread_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map([thread.0.as_bytes()], |row| {
            Ok(Message {
                id: MessageId(Uuid::from_bytes(row.get(0)?)),
                at: row.get(1)?,
                body: serde_json::from_str(row.get_ref(2)?.as_str()?)
                    .unwrap_or_else(|_| unreadable()),
            })
        })?;
        rows.collect()
    }

    /// Adds the message to the end of the thread, or replaces it where it is.
    pub fn save_message(&self, thread: ThreadId, message: &Message) -> Result<()> {
        self.write_message(thread, message)
            .context("Não consegui salvar a mensagem.")
    }

    fn write_message(&self, thread: ThreadId, message: &Message) -> Result<()> {
        let id = message.id.0.as_bytes();
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let saved = transaction
            .prepare_cached("SELECT thread_id, at, body FROM messages WHERE id = ?1")?
            .query_row([id], |row| {
                Ok(Saved {
                    thread: ThreadId(Uuid::from_bytes(row.get(0)?)),
                    at: row.get(1)?,
                    body: serde_json::from_str(row.get_ref(2)?.as_str()?).ok(),
                })
            })
            .optional()?;

        let statement = match saved {
            None => {
                "INSERT INTO messages (id, thread_id, position, at, kind, body, changed_at)
                 VALUES (?1, ?2,
                     (SELECT coalesce(max(position), 0) + 1 FROM messages WHERE thread_id = ?2),
                     ?3, ?4, ?5, ?6)"
            }
            Some(saved) => {
                ensure!(saved.thread == thread, "Ela pertence a outra thread.");
                match saved.body {
                    Some(body) if body == message.body && saved.at == message.at => return Ok(()),
                    Some(_) => {
                        "UPDATE messages SET at = ?3, kind = ?4, body = ?5,
                             changed_at = max(?6, changed_at + 1)
                         WHERE id = ?1 AND thread_id = ?2"
                    }
                    None if message.body == unreadable() => return Ok(()),
                    None => bail!(
                        "Ela foi salva por uma versão mais nova do Overworld e não pode ser alterada por esta."
                    ),
                }
            }
        };
        transaction.prepare_cached(statement)?.execute((
            id,
            thread.0.as_bytes(),
            message.at,
            kind(&message.body),
            serde_json::to_string(&message.body)?,
            now(),
        ))?;
        transaction.commit()?;
        Ok(())
    }
}

struct Saved {
    thread: ThreadId,
    at: Timestamp,
    /// `None` when this version cannot read it.
    body: Option<MessageBody>,
}

fn unreadable() -> MessageBody {
    MessageBody::Notice {
        text: UNREADABLE.into(),
    }
}

fn kind(body: &MessageBody) -> &'static str {
    match body {
        MessageBody::User { .. } => "user",
        MessageBody::Agent { .. } => "agent",
        MessageBody::Tool(_) => "tool",
        MessageBody::Question(_) => "question",
        MessageBody::Notice { .. } => "notice",
    }
}
