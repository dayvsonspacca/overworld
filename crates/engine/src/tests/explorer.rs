use overworld_core::engine::{Command, Event};
use overworld_core::model::{FileDiff, ThreadId, Tool};

use super::ide::Ide;
use super::world::{World, commit};

fn files(ide: &mut Ide, wanted: ThreadId) -> Vec<String> {
    ide.send(Command::ListFiles { thread: wanted });
    ide.expect("the files", |event| match event {
        Event::Files { thread, entries } if *thread == wanted => {
            Some(entries.iter().map(|entry| entry.path.clone()).collect())
        }
        _ => None,
    })
}

fn content(ide: &mut Ide, thread: ThreadId, wanted: &str) -> Result<String, String> {
    ide.send(Command::ReadFile { thread, path: wanted.into() });
    ide.expect("the content", |event| match event {
        Event::FileContent { path, content, .. } if path == wanted => Some(content.clone()),
        _ => None,
    })
}

fn diff(ide: &mut Ide, thread: ThreadId) -> Result<Vec<FileDiff>, String> {
    ide.send(Command::LoadDiff { thread });
    ide.expect("the diff", |event| match event {
        Event::Diff { result, .. } => Some(result.clone()),
        _ => None,
    })
}

#[test]
fn the_files_are_those_of_the_thread() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("say Hi");
    assert_eq!(files(&mut ide, thread), [".gitignore", "app.txt"]);
    assert_eq!(content(&mut ide, thread, "app.txt").unwrap(), "one\ntwo\nthree\n");
    assert_eq!(diff(&mut ide, thread), Ok(Vec::new()));

    ide.run(thread, "write src/a.txt 1\nwrite app.txt changed");
    assert_eq!(files(&mut ide, thread), ["src", "src/a.txt", ".gitignore", "app.txt"]);
    assert_eq!(content(&mut ide, thread, "app.txt").unwrap(), "changed");
    let changed = diff(&mut ide, thread).unwrap();
    let changed: Vec<_> = changed.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(changed, ["app.txt", "src/a.txt"]);

    for path in ["../shop/app.txt", "/etc/passwd", "missing"] {
        content(&mut ide, thread, path).unwrap_err();
    }
}

#[test]
fn a_diff_that_fails_says_why() {
    let world = World::new();
    let mut ide = world.ide();
    let thread = ide.run_new("write a.txt 1");
    std::fs::remove_dir_all(ide.folder(thread)).unwrap();
    let error = diff(&mut ide, thread).unwrap_err();
    assert!(error.contains("does not exist"), "{error}");
    let missing = Command::ListFiles { thread };
    ide.refused(missing);
}

fn opened(ide: &mut Ide, wanted: ThreadId) -> Vec<String> {
    ide.expect("the tool", |event| match event {
        Event::OpenTool { thread, tool: Tool::Explorer, files } if *thread == wanted => {
            Some(files.clone())
        }
        _ => None,
    })
}

#[test]
fn the_agent_opens_files_of_the_project_only() {
    let world = World::new();
    let main = world.main();
    commit(&main, "src/lib.rs", "");
    let mut ide = world.ide();
    let absolute = main.join("src/lib.rs");
    let thread = ide.new_thread(&format!("open app.txt ./src/../{} /etc/passwd ghost", "app.txt"));
    assert_eq!(opened(&mut ide, thread), ["app.txt", "app.txt"]);
    ide.finish(thread);
    assert!(ide.shows(thread, "agent: Shown to the user in the Explorer: app.txt, app.txt."));
    assert!(ide.shows(thread, "not files of this project: /etc/passwd, ghost."));

    ide.run(thread, "write src/lib.rs new");
    let inside = ide.folder(thread).join("app.txt");
    ide.say(thread, &format!("open {} {}", absolute.display(), inside.display()));
    // Even with the old address, it is the file of the thread.
    assert_eq!(opened(&mut ide, thread), ["src/lib.rs", "app.txt"]);
    ide.finish(thread);

    let from = ide.log.len();
    ide.run(thread, "open ../nothing");
    let tools = ide.log[from..].iter().filter(|event| matches!(event, Event::OpenTool { .. }));
    assert_eq!(tools.count(), 0);
}
