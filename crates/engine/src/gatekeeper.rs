//! Answers the gate for a thread, and gives it a worktree at its first change.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use anyhow::Result;
use futures::FutureExt;
use overworld_agent::gate::{Decision, Handler, Intent, Reply, Request, Scope, decide};
use overworld_core::engine::Event;
use overworld_core::model::{Tool, Worktree};

use crate::core::{Core, blocking, lock, words};
use crate::skills;
use crate::slot::Slot;

const GONE: &str = "Overworld is closing this thread, so the action was blocked.";
const MOVING: &str = "Not applied. Overworld is moving this conversation to its own git worktree, \
    and will ask you to go on there. End your turn now, without trying again.";

/// For a session that was opened in `folder`.
pub(crate) fn handler(core: &Arc<Core>, slot: &Arc<Slot>, folder: PathBuf) -> Handler {
    // Weak, because the gate belongs to the core.
    let (core, slot) = (Arc::downgrade(core), Arc::downgrade(slot));
    Arc::new(move |request| answer(core.clone(), slot.clone(), folder.clone(), request).boxed())
}

async fn answer(core: Weak<Core>, slot: Weak<Slot>, folder: PathBuf, request: Request) -> Reply {
    let both = core.upgrade().zip(slot.upgrade());
    let both = both.filter(|(core, slot)| !core.is_quitting() && !slot.is_hidden());
    let Some((core, slot)) = both else {
        return match request {
            Request::Act(_) => Reply::Decision(Decision::Deny(GONE.into())),
            Request::OpenFiles(_) => Reply::Text(GONE.into()),
        };
    };
    match request {
        Request::Act(intent) => Reply::Decision(judge(&core, &slot, &folder, intent).await),
        Request::OpenFiles(paths) => Reply::Text(open_files(&core, &slot, &paths)),
    }
}

async fn judge(core: &Arc<Core>, slot: &Arc<Slot>, folder: &Path, intent: Intent) -> Decision {
    let worktree = slot.worktree().map(|worktree| worktree.path);
    // The session is still in the old folder: whatever it does now would be repeated.
    if worktree.as_deref().is_some_and(|worktree| worktree != folder) {
        return Decision::Deny(MOVING.into());
    }
    let main_dir = match core.project(slot.project) {
        Ok(project) => project.path,
        Err(error) => return Decision::Deny(words(&error)),
    };
    let skills = Some(skills::folder(&core.data_dir, slot.id));
    let scope = Scope { main_dir, worktree, skills };
    let call = intent.call.clone();
    // Reads the state of git, so it may block.
    let decision = blocking(move || Ok(decide(&intent, &scope))).await;
    match decision {
        Ok(Decision::NeedsWorktree) => give_worktree(core, slot, call.as_deref()).await,
        Ok(Decision::Ask(reason)) => {
            if let (Some(session), Some(call)) = (lock(&slot.session).as_ref(), &call) {
                session.explain_next(call, &reason);
            }
            Decision::Ask(reason)
        }
        Ok(decision) => decision,
        Err(error) => Decision::Deny(words(&error)),
    }
}

async fn give_worktree(core: &Arc<Core>, slot: &Arc<Slot>, call: Option<&str>) -> Decision {
    let _turn = slot.moving.creating.lock().await;
    if slot.worktree().is_none() {
        if let Err(error) = slot.create_worktree(core, call).await {
            let error = words(&error);
            slot.notice(core, format!("Could not create the worktree: {error}"));
            return Decision::Deny(format!(
                "This thread needs its own git worktree before any change, and creating it failed: \
                 {error}. Stop and tell the user."
            ));
        }
        slot.moving.notify.notify_one();
    }
    Decision::Deny(MOVING.into())
}

impl Slot {
    async fn create_worktree(&self, core: &Arc<Core>, call: Option<&str>) -> Result<()> {
        let project = core.project(self.project)?;
        let title = self.thread().title;
        let data_dir = core.data_dir.clone();
        let (worktree, left_behind) = blocking(move || {
            let created = crate::worktrees::create(&data_dir, &project, &title)?;
            let left_behind = crate::worktrees::uncommitted(&project.path);
            Ok((created, left_behind))
        })
        .await?;

        if let Some(call) = call {
            lock(&self.moving.taken).insert(call.to_owned());
        }
        self.replace_tool(core, call, created_words(&worktree, left_behind));
        self.change(core, |thread| thread.worktree = Some(worktree));
        Ok(())
    }
}

fn created_words(worktree: &Worktree, left_behind: usize) -> String {
    let mut text = format!("Worktree created on {}.", worktree.branch);
    let files = match left_behind {
        0 => return text,
        1 => "1 uncommitted file".to_owned(),
        many => format!("{many} uncommitted files"),
    };
    let _ = write!(text, " It does not include {files} of the project folder.");
    text
}

fn open_files(core: &Core, slot: &Slot, paths: &[String]) -> String {
    let folder = match slot.folder(core) {
        Ok(folder) => folder,
        Err(error) => return words(&error),
    };
    let project = core.project(slot.project).map(|project| project.path).ok();
    let mut roots = vec![folder.as_path()];
    roots.extend(project.as_deref());

    let (mut files, mut missing) = (Vec::new(), Vec::new());
    for path in paths {
        match relative(path, &folder, &roots) {
            Some(file) => files.push(file),
            None => missing.push(path.as_str()),
        }
    }
    let mut answer = String::new();
    if !files.is_empty() {
        answer = format!("Shown to the user in the Explorer: {}.", files.join(", "));
        core.emit(Event::OpenTool {
            thread: slot.id,
            tool: Tool::Explorer,
            files,
        });
    }
    if !missing.is_empty() {
        let missing = missing.join(", ");
        let _ = write!(
            answer,
            " Not shown, because they are not files of this project: {missing}."
        );
    }
    answer.trim().to_owned()
}

/// The path from the thread's folder, with `/`, when it is a file in there. A path into one of
/// the `roots` means the same file of the thread's folder.
fn relative(path: &str, folder: &Path, roots: &[&Path]) -> Option<String> {
    let folder = folder.canonicalize().ok()?;
    let given = Path::new(path);
    let relative = if given.is_absolute() {
        let real = given.canonicalize().ok();
        roots.iter().find_map(|root| {
            if let Ok(inside) = given.strip_prefix(root) {
                return Some(inside.to_owned());
            }
            let root = root.canonicalize().ok()?;
            Some(real.as_ref()?.strip_prefix(root).ok()?.to_owned())
        })?
    } else {
        given.to_owned()
    };
    let file = folder.join(relative).canonicalize().ok()?;
    let inside = file.strip_prefix(&folder).ok()?;
    let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
    file.is_file().then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_files_of_the_thread() {
        let dir = tempfile::tempdir().unwrap();
        let (main, tree) = (dir.path().join("main"), dir.path().join("tree"));
        for folder in [&main, &tree] {
            std::fs::create_dir_all(folder.join("src")).unwrap();
            std::fs::write(folder.join("src/ação.rs"), "").unwrap();
        }
        let find = |path: &str| relative(path, &tree, &[&tree, &main]);
        let wanted = Some("src/ação.rs".to_owned());
        assert_eq!(find("src/ação.rs"), wanted);
        assert_eq!(find("./src/../src/ação.rs"), wanted);
        assert_eq!(find(tree.join("src/ação.rs").to_str().unwrap()), wanted);
        assert_eq!(find(main.join("src/ação.rs").to_str().unwrap()), wanted);
        assert_eq!(find("src"), None);
        assert_eq!(find("../main/src/ação.rs"), None);
        assert_eq!(find("/etc/passwd"), None);
    }
}
