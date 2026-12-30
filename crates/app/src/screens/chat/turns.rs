//! How a list of messages becomes the rows of a conversation. No drawing here.

use overworld_core::model::{Message, MessageBody, ToolCall, ToolKind, ToolState};

use crate::format::count;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    User,
    Prose,
    /// Consecutive tool calls.
    Tools,
    Question,
    Notice,
}

/// A row of the transcript: `messages[first..end]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub first: usize,
    pub end: usize,
}

/// Groups `messages` into rows. An agent message with nothing written yet takes no row, so it
/// does not split the tool calls around it.
#[must_use]
pub fn rows(messages: &[Message]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(messages.len());
    for (i, message) in messages.iter().enumerate() {
        let kind = match &message.body {
            MessageBody::User { .. } => Kind::User,
            MessageBody::Agent { text } if text.trim().is_empty() => continue,
            MessageBody::Agent { .. } => Kind::Prose,
            MessageBody::Tool(_) => Kind::Tools,
            MessageBody::Question(_) => Kind::Question,
            MessageBody::Notice { .. } => Kind::Notice,
        };
        match rows.last_mut() {
            Some(last) if kind == Kind::Tools && last.kind == Kind::Tools => last.end = i + 1,
            _ => rows.push(Row { kind, first: i, end: i + 1 }),
        }
    }
    rows
}

/// The tool calls among `messages`.
pub fn calls(messages: &[Message]) -> impl Iterator<Item = &ToolCall> {
    messages.iter().filter_map(|m| match &m.body {
        MessageBody::Tool(call) => Some(call),
        _ => None,
    })
}

/// What a folded group still shows: what is happening now and what did not work. A failure that a
/// `later` run of the same call fixed is not news: alone, it would contradict what comes next.
#[must_use]
pub fn stays_visible<'a>(call: &ToolCall, mut later: impl Iterator<Item = &'a ToolCall>) -> bool {
    match call.state {
        ToolState::Done => false,
        ToolState::Running | ToolState::Denied => true,
        ToolState::Failed => {
            !later.any(|l| l.state == ToolState::Done && l.kind == call.kind && l.title == call.title)
        }
    }
}

/// "Leu 3 arquivos, editou 2 e rodou 1 comando", in the order things first happened. `None` while
/// nothing has finished. A command that failed did run; a refused call did nothing.
#[must_use]
pub fn summary<'a>(calls: impl Iterator<Item = &'a ToolCall>) -> Option<String> {
    let mut groups: Vec<(ToolKind, Vec<&str>)> = Vec::new();
    for call in calls {
        let counts = match call.state {
            ToolState::Done => true,
            ToolState::Failed => call.kind == ToolKind::Command,
            ToolState::Running | ToolState::Denied => false,
        };
        if !counts {
            continue;
        }
        let titles = match groups.iter_mut().find(|(kind, _)| *kind == call.kind) {
            Some((_, titles)) => titles,
            None => &mut groups.push_mut((call.kind, Vec::new())).1,
        };
        // Reading the same file twice is still one file.
        let per_file = matches!(call.kind, ToolKind::Read | ToolKind::Edit);
        if !(per_file && titles.contains(&call.title.as_str())) {
            titles.push(&call.title);
        }
    }
    let mut parts = Vec::with_capacity(groups.len());
    let mut files_named = false;
    for (kind, titles) in &groups {
        let n = titles.len();
        let files = |verb: &str| {
            if files_named { format!("{verb} {n}") } else { format!("{verb} {}", count(n, "arquivo", "arquivos")) }
        };
        parts.push(match kind {
            ToolKind::Read => files("leu"),
            ToolKind::Edit => files("editou"),
            ToolKind::Command => format!("rodou {}", count(n, "comando", "comandos")),
            ToolKind::Search => format!("fez {}", count(n, "busca", "buscas")),
            ToolKind::Web => format!("consultou {}", count(n, "página", "páginas")),
            ToolKind::Other => format!("usou {}", count(n, "ferramenta", "ferramentas")),
        });
        files_named = matches!(kind, ToolKind::Read | ToolKind::Edit);
    }
    let last = parts.pop()?;
    let sentence = if parts.is_empty() { last } else { format!("{} e {last}", parts.join(", ")) };
    Some(capitalised(&sentence))
}

/// What a running call is doing: "Lendo", "Rodando".
#[must_use]
pub fn doing(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::Read => "Lendo",
        ToolKind::Edit => "Editando",
        ToolKind::Command => "Rodando",
        ToolKind::Search => "Buscando",
        ToolKind::Web => "Consultando",
        ToolKind::Other => "Usando",
    }
}

/// The title without the verb some calls bring, since the icon already says it: "Ler src/main.rs".
#[must_use]
pub fn subject(call: &ToolCall) -> &str {
    let verbs: &[&str] = match call.kind {
        ToolKind::Read => &["Ler "],
        ToolKind::Edit => &["Editar ", "Escrever "],
        ToolKind::Web => &["Acessar ", "Pesquisar "],
        ToolKind::Command | ToolKind::Search | ToolKind::Other => &[],
    };
    let title = call.title.trim();
    verbs
        .iter()
        .find_map(|verb| title.strip_prefix(verb))
        .filter(|rest| !rest.starts_with("arquivo"))
        .unwrap_or(title)
}

/// The detail worth opening: without the command line when it only repeats the title.
#[must_use]
pub fn detail(call: &ToolCall) -> &str {
    let detail = call.detail.trim_matches('\n');
    let Some(rest) = detail.strip_prefix("$ ").and_then(|d| d.strip_prefix(call.title.trim())) else {
        return detail;
    };
    if rest.is_empty() || rest.starts_with('\n') { rest.trim_start_matches('\n') } else { detail }
}

/// Lines added and removed by an edit, when its detail is a diff.
#[must_use]
pub fn changed_lines(detail: &str) -> (usize, usize) {
    detail.lines().fold((0, 0), |(added, removed), line| match line.as_bytes().first() {
        Some(b'+') if !line.starts_with("+++") => (added + 1, removed),
        Some(b'-') if !line.starts_with("---") => (added, removed + 1),
        _ => (added, removed),
    })
}

/// First letter in upper case.
#[must_use]
pub fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use overworld_core::model::MessageId;
    use ToolKind::{Command, Edit, Read, Search};
    use ToolState::{Denied, Done, Failed, Running};

    fn call(kind: ToolKind, title: &str, state: ToolState) -> ToolCall {
        ToolCall { key: title.into(), kind, title: title.into(), state, detail: String::new() }
    }

    fn message(body: MessageBody) -> Message {
        Message { id: MessageId::new(), at: 0, body }
    }

    fn said(calls: &[ToolCall]) -> String {
        summary(calls.iter()).unwrap_or_default()
    }

    #[test]
    fn consecutive_calls_share_a_row() {
        let tool = || message(MessageBody::Tool(call(Read, "a.rs", Done)));
        let agent = |text: &str| message(MessageBody::Agent { text: text.into() });
        let list = [message(MessageBody::User { text: "oi".into() }), tool(), agent(""), tool(), agent("Pronto"), tool()];
        let kinds: Vec<_> = rows(&list).iter().map(|r| (r.kind, r.first, r.end)).collect();
        assert_eq!(kinds, [(Kind::User, 0, 1), (Kind::Tools, 1, 4), (Kind::Prose, 4, 5), (Kind::Tools, 5, 6)]);
        assert_eq!(calls(&list[1..4]).count(), 2);
    }

    #[test]
    fn the_summary_reads_as_a_sentence() {
        let done = |kind, title| call(kind, title, Done);
        assert_eq!(
            said(&[done(Read, "a"), done(Read, "b"), done(Read, "c"), done(Edit, "a"), done(Edit, "b"), done(Command, "x")]),
            "Leu 3 arquivos, editou 2 e rodou 1 comando"
        );
        assert_eq!(said(&[done(Search, "x"), done(Read, "a")]), "Fez 1 busca e leu 1 arquivo");
        assert_eq!(
            said(&[done(Read, "a"), done(Command, "x"), done(Edit, "a")]),
            "Leu 1 arquivo, rodou 1 comando e editou 1 arquivo"
        );
        assert_eq!(said(&[done(Command, "x"), done(Command, "x")]), "Rodou 2 comandos");
    }

    #[test]
    fn the_summary_counts_what_happened() {
        assert_eq!(said(&[call(Read, "a", Done), call(Read, "a", Done)]), "Leu 1 arquivo");
        assert_eq!(said(&[call(Command, "x", Failed), call(Edit, "a", Failed)]), "Rodou 1 comando");
        assert_eq!(summary([call(Command, "x", Running), call(Command, "y", Denied)].iter()), None);
    }

    #[test]
    fn a_failure_fixed_by_a_later_run_folds_away() {
        let failed = call(Command, "cargo test", Failed);
        let shows = |later: &[ToolCall]| stays_visible(&failed, later.iter());
        assert!(shows(&[]));
        assert!(shows(&[call(Command, "cargo fmt", Done), call(Command, "cargo test", Failed)]));
        assert!(!shows(&[call(Edit, "a", Done), call(Command, "cargo test", Done)]));
        assert!(stays_visible(&call(Command, "x", Denied), [call(Command, "x", Done)].iter()));
    }

    #[test]
    fn titles_and_details_do_not_repeat_themselves() {
        assert_eq!(subject(&call(Read, "Ler src/main.rs", Done)), "src/main.rs");
        assert_eq!(subject(&call(Read, "Ler arquivo", Done)), "Ler arquivo");
        assert_eq!(subject(&call(Command, "Ler x", Done)), "Ler x");
        let mut ls = call(Command, "ls", Done);
        ls.detail = "$ ls".into();
        assert_eq!(detail(&ls), "");
        ls.detail = "$ ls\n\na.rs\nb.rs".into();
        assert_eq!(detail(&ls), "a.rs\nb.rs");
        ls.detail = "$ ls -la\n\na.rs".into();
        assert_eq!(detail(&ls), "$ ls -la\n\na.rs");
    }

    #[test]
    fn diffs_count_their_lines() {
        assert_eq!(changed_lines("--- a\n+++ b\n@@ -1 +1,2 @@\n-x\n+y\n+z"), (2, 1));
        assert_eq!(changed_lines("- x\n+ y"), (1, 1));
    }
}
