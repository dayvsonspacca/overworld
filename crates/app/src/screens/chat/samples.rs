//! States of the chat that take a few steps to reach, for snapshots. Each expects its thread open.

use std::path::PathBuf;

use overworld_core::engine::Command;
use overworld_core::model::{
    Message, MessageBody, MessageId, ThreadId, ThreadState, Tool, ToolCall, ToolKind, ToolState, Usage,
};
use rune::TextEdit;

use super::{composer, mention, question, tools, turns};
use crate::state::{Route, State};

fn here(s: &State) -> Option<ThreadId> {
    match s.route {
        Route::Thread(id) => Some(id),
        Route::Home | Route::NewThread => None,
    }
}

fn write(s: &mut State, words: &str) {
    let Some(id) = here(s) else { return };
    let draft = s.chat.drafts.entry(id).or_default();
    draft.edit = TextEdit::new(words);
    draft.edit.focused = true;
    (draft.edit.anchor, draft.edit.focus) = (words.len(), words.len());
    mention::edited(s, id);
    s.pump();
}

/// The question answered, before the agent goes on.
pub fn answered(s: &mut State) {
    let Some(id) = here(s) else { return };
    for message in s.messages.get_mut(&id).into_iter().flatten() {
        if let MessageBody::Question(q) = &mut message.body {
            q.answer = q.options.first().map(|o| o.key.clone());
        }
    }
}

/// An option chosen, not sent.
pub fn chosen(s: &mut State) {
    let Some(q) = here(s).and_then(|id| question::pending(s, id)) else { return };
    let form = question::Form { choice: Some(1), ..question::Form::default() };
    s.chat.forms.insert(q.id, form);
}

/// Every group and every call open.
pub fn unfolded(s: &mut State) {
    groups(s);
    let Some(id) = here(s) else { return };
    let messages = s.messages.get(&id).map_or(&[][..], Vec::as_slice);
    let keys: Vec<String> = messages.iter().map(|m| format!("{:?}", m.id)).collect();
    s.chat.open.extend(keys);
}

/// The groups open, with the calls inside still shut.
pub fn groups(s: &mut State) {
    let Some(id) = here(s) else { return };
    let messages = s.messages.get(&id).map_or(&[][..], Vec::as_slice);
    let keys: Vec<String> = turns::rows(messages).iter().map(|r| tools::group_key(&messages[r.first])).collect();
    s.chat.open.extend(keys);
}

pub fn models(s: &mut State) {
    s.chat.models_open = true;
}

pub fn citing(s: &mut State) {
    write(s, "Move a validade para @s");
}

/// A long draft with images, and the context nearly full.
pub fn draft(s: &mut State) {
    write(
        s,
        "Olha essas duas telas. Na primeira o erro aparece embaixo do botão e empurra o formulário; na segunda ele cobre o campo.\n\nQuero o erro embaixo do campo, sem mover nada.",
    );
    let Some(id) = here(s) else { return };
    let images = ["erro-embaixo-do-botao.png", "Captura de tela de 2026-12-30 14-02-11.png"];
    composer::attach(s, id, &images.map(|n| PathBuf::from("/tmp").join(n)));
    if let Some(thread) = s.threads.iter_mut().find(|t| t.id == id) {
        thread.usage = Some(Usage { context_used: 183_000, context_size: 200_000 });
    }
}

/// The agent offers a tool while another is open.
pub fn offered(s: &mut State) {
    if let Some(id) = here(s) {
        s.shell.offered.insert(id, Tool::Review);
    }
}

pub fn empty(s: &mut State) {
    if let Some(id) = here(s) {
        s.messages.insert(id, Vec::new());
    }
}

pub fn loading(s: &mut State) {
    if let Some(id) = here(s) {
        s.messages.remove(&id);
    }
}

/// A conversation of hundreds of messages, with a pasted log and the answer arriving.
pub fn long(s: &mut State) {
    let Some(id) = here(s) else { return };
    let base = s.messages.get(&id).cloned().unwrap_or_default();
    let list = s.messages.entry(id).or_default();
    list.clear();
    let mut say = |body: MessageBody| list.push(Message { id: MessageId::new(), at: crate::demo::now(), body });
    for _ in 0..60 {
        base.iter().for_each(|m| say(m.body.clone()));
    }
    let log: Vec<String> = (1..60).map(|i| format!("14:02:{i:02} WARN sessao: token {i} não encontrado")).collect();
    say(MessageBody::User { text: format!("Isto aparece no log do servidor:\n\n{}", log.join("\n")) });
    let tool = |title: &str, state| {
        MessageBody::Tool(ToolCall {
            key: title.into(),
            kind: ToolKind::Command,
            title: title.into(),
            state,
            detail: String::new(),
        })
    };
    say(tool("rg --files-with-matches 'token .* não encontrado' src crates web --glob '!target' --sort path", ToolState::Done));
    say(MessageBody::Agent { text: "O aviso sai de um lugar só, em `src/sessao.rs`, quando o cookie é mais velho que".into() });
    if let Some(thread) = s.threads.iter_mut().find(|t| t.id == id) {
        thread.state = ThreadState::Working;
    }
}

/// Sends a prompt, so the whole exchange happens at once.
pub fn sent(s: &mut State) {
    let Some(thread) = here(s) else { return };
    s.send(Command::SendPrompt { thread, text: "Trata também o bloqueio depois de cinco tentativas.".into(), images: Vec::new() });
    s.pump();
}
