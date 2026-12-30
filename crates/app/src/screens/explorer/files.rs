//! What the Explorer holds for one thread: its tree and its open files.

use std::collections::HashSet;
use std::fmt::Write;
use std::path::Path;
use std::rc::Rc;

use overworld_core::model::FileEntry;
use rune::TextEdit;
use rune_kit::shell::TabDragState;
use rune_kit::{CodeLayoutHandle, FileNode, FileTree, TreeModel};

pub type Node = FileNode<()>;

#[derive(Default)]
pub struct Files {
    pub listing: Listing,
    /// What `tree` was built from.
    entries: Vec<FileEntry>,
    pub tree: TreeModel<Node>,
    pub filter: TextEdit,
    pub tabs: Vec<Tab>,
    /// Path of the tab on screen.
    pub active: Option<String>,
    pub strip: TabDragState,
    /// Files that differ from the start of the thread, once someone asked for its diff.
    pub changed: HashSet<String>,
    /// On a narrow panel, the tree is over the file.
    pub browsing: bool,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub enum Listing {
    #[default]
    Loading,
    Ready,
    Failed(String),
}

pub struct Tab {
    pub path: String,
    pub content: Content,
    /// The numbers beside the lines of `content`.
    pub numbers: Rc<str>,
    /// The file may have changed since it was read.
    stale: bool,
    /// Where the file is scrolled to, for when its tab comes back.
    pub place: CodeLayoutHandle,
}

pub enum Content {
    Loading,
    Text(Box<TextEdit>),
    Failed(String),
}

impl Tab {
    fn new(path: String) -> Self {
        Self { path, content: Content::Loading, numbers: Rc::from(""), stale: true, place: CodeLayoutHandle::new() }
    }

    /// New text takes the place of the old one without moving the selection.
    fn put(&mut self, content: &Result<String, String>) {
        let text = match content {
            Ok(text) => text,
            Err(error) => {
                self.content = Content::Failed(error.clone());
                return;
            }
        };
        let mut edit = TextEdit::new(text.clone());
        if let Content::Text(old) = &self.content {
            if old.text == *text {
                return;
            }
            edit.anchor = floor_boundary(text, old.anchor);
            edit.focus = floor_boundary(text, old.focus);
            edit.focused = old.focused;
        }
        self.numbers = numbers(edit.text.split('\n').count());
        self.content = Content::Text(Box::new(edit));
    }
}

/// `1` to `lines`, one per line and padded to the same width.
fn numbers(lines: usize) -> Rc<str> {
    let width = lines.to_string().len().max(2);
    let mut all = String::with_capacity(lines * (width + 1));
    for n in 1..=lines {
        let end = if n == lines { "" } else { "\n" };
        let _ = write!(all, "{n:>width$}{end}");
    }
    all.into()
}

fn floor_boundary(text: &str, at: usize) -> usize {
    (0..=at.min(text.len())).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0)
}

/// `path` as the engine names files: from the root, without `./`.
#[must_use]
pub fn relative(path: &str, root: Option<&Path>) -> String {
    let inside = root.and_then(|r| Path::new(path).strip_prefix(r).ok());
    let path = inside.map_or_else(|| path.to_owned(), |p| p.to_string_lossy().into_owned());
    path.trim_start_matches("./").to_owned()
}

/// The folder and the name of a file: `("src/screens/", "login.rs")`.
#[must_use]
pub fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').map_or(("", path), |(_, name)| path.split_at(path.len() - name.len()))
}

impl Files {
    #[must_use]
    pub fn tab(&self) -> Option<&Tab> {
        let active = self.active.as_deref()?;
        self.tabs.iter().find(|t| t.path == active)
    }

    /// Puts the listing in the tree, which keeps its open folders, its cursor and the filter.
    pub fn list(&mut self, entries: &[FileEntry]) {
        let first = self.listing != Listing::Ready;
        self.listing = Listing::Ready;
        if !first && self.entries == entries {
            return;
        }
        let mut tree = FileTree::new()
            .key("explorer-files")
            .build_entries(entries.iter().map(|e| (e.path.as_str(), (!e.is_dir).then_some(()))));
        for folder in self.entries.iter().filter(|e| e.is_dir) {
            if self.tree.is_expanded(&folder.path) {
                tree.set_expanded(&folder.path, true);
            }
        }
        let cursor = self.tree.cursor().map(str::to_owned);
        self.tree = tree;
        self.entries = entries.to_vec();
        self.refilter();
        match cursor.filter(|c| self.tree.contains(c)) {
            Some(cursor) => self.tree.select(&cursor),
            None => self.locate(),
        }
    }

    pub fn list_failed(&mut self, error: &str) {
        if self.listing == Listing::Loading {
            self.listing = Listing::Failed(error.to_owned());
        }
    }

    pub fn read(&mut self, path: &str, content: &Result<String, String>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            tab.put(content);
        }
    }

    /// Everything may have changed on disk.
    pub fn outdate(&mut self) {
        if matches!(self.listing, Listing::Failed(_)) {
            self.listing = Listing::Loading;
        }
        for tab in &mut self.tabs {
            tab.stale = true;
        }
    }

    /// The file on screen, when it has to be read again. Counts as asked for.
    pub fn wanted(&mut self) -> Option<String> {
        let active = self.active.as_deref()?;
        let tab = self.tabs.iter_mut().find(|t| t.path == active && t.stale)?;
        tab.stale = false;
        Some(tab.path.clone())
    }

    pub fn retry(&mut self, path: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            (tab.content, tab.stale) = (Content::Loading, true);
        }
    }

    pub fn open(&mut self, path: &str) {
        self.open_all(vec![path.to_owned()]);
    }

    /// Opens every path in a tab and shows the first.
    pub fn open_all(&mut self, paths: Vec<String>) {
        let Some(first) = paths.first().cloned() else { return };
        for path in paths {
            if !self.tabs.iter().any(|t| t.path == path) {
                self.tabs.push(Tab::new(path));
            }
        }
        self.show(&first);
    }

    pub fn show(&mut self, path: &str) {
        self.active = Some(path.to_owned());
        self.browsing = false;
        self.locate();
    }

    /// Closes a tab. Its neighbour takes the screen when it was the one there.
    pub fn close(&mut self, path: &str) {
        let Some(at) = self.tabs.iter().position(|t| t.path == path) else { return };
        self.tabs.remove(at);
        if self.active.as_deref() == Some(path) {
            let next = self.tabs.get(at).or(self.tabs.last()).map(|t| t.path.clone());
            self.active = None;
            match next {
                Some(next) => self.show(&next),
                None => self.tree.clear_selection(),
            }
        }
    }

    pub fn close_others(&mut self, path: &str) {
        self.tabs.retain(|t| t.path == path);
        self.show(path);
    }

    /// Selects the file on screen in the tree, with the folders above it open.
    fn locate(&mut self) {
        if let Some(path) = self.active.clone().filter(|p| self.tree.contains(p)) {
            self.tree.expand_to(&path);
            self.tree.select(&path);
        }
    }

    #[must_use]
    pub fn query(&self) -> String {
        self.filter.text.trim().to_lowercase()
    }

    /// Shows only the files with the filter in the name, or in the path when it has a `/`.
    pub fn refilter(&mut self) {
        let query = self.query();
        if query.is_empty() {
            self.tree.clear_filter();
            return;
        }
        let whole = query.contains('/');
        self.tree.filter(|n| {
            !n.dir && if whole { n.path.to_lowercase() } else { split(&n.path).1.to_lowercase() }.contains(&query)
        });
    }

    /// The first file of the filtered tree.
    #[must_use]
    pub fn first_match(&self) -> Option<String> {
        (0..self.tree.visible_len())
            .filter_map(|i| self.tree.row(i))
            .find(|(node, _)| !node.dir)
            .map(|(node, _)| node.path.clone())
    }

    /// What a tab is called: the name, with its folder when another tab has the same name.
    #[must_use]
    pub fn title(&self, path: &str) -> String {
        let (folder, name) = split(path);
        let shared = self.tabs.iter().any(|t| t.path != path && split(&t.path).1 == name);
        match folder.trim_end_matches('/').rsplit('/').next() {
            Some(parent) if shared && !parent.is_empty() => format!("{parent}/{name}"),
            _ => name.to_owned(),
        }
    }

    /// Whether a file, or any file inside a folder, was changed by the thread.
    #[must_use]
    pub fn has_change(&self, node: &Node) -> bool {
        if node.dir {
            let inside = |p: &String| p.strip_prefix(node.path.as_str()).is_some_and(|rest| rest.starts_with('/'));
            self.changed.iter().any(inside)
        } else {
            self.changed.contains(&node.path)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn entries(paths: &[&str]) -> Vec<FileEntry> {
        paths.iter().map(|p| FileEntry { path: p.trim_end_matches('/').into(), is_dir: p.ends_with('/') }).collect()
    }

    fn visible(files: &Files) -> Vec<String> {
        (0..files.tree.visible_len()).filter_map(|i| files.tree.visible_id(i).map(str::to_owned)).collect()
    }

    #[test]
    fn a_new_listing_keeps_the_open_folders_and_the_filter() {
        let mut files = Files::default();
        files.list(&entries(&["src/", "src/main.rs", "web/", "web/a.ts"]));
        files.tree.set_expanded("src", true);
        files.list(&entries(&["src/", "src/lib.rs", "src/main.rs", "web/", "web/a.ts"]));
        assert_eq!(visible(&files), ["src", "src/lib.rs", "src/main.rs", "web"]);

        files.filter = TextEdit::new("MAIN");
        files.refilter();
        files.list(&entries(&["src/", "src/main.rs", "web/", "web/main.ts"]));
        assert_eq!(visible(&files), ["src", "src/main.rs", "web", "web/main.ts"]);
        assert_eq!(files.first_match().as_deref(), Some("src/main.rs"));
    }

    #[test]
    fn opening_several_shows_the_first_and_repeats_none() {
        let mut files = Files::default();
        files.open("b.rs");
        files.open_all(vec!["a.rs".into(), "b.rs".into(), "c.rs".into()]);
        let paths: Vec<&str> = files.tabs.iter().map(|t| t.path.as_str()).collect();
        assert_eq!(paths, ["b.rs", "a.rs", "c.rs"]);
        assert_eq!(files.active.as_deref(), Some("a.rs"));
    }

    #[test]
    fn closing_shows_the_neighbour() {
        let mut files = Files::default();
        files.open_all(vec!["a".into(), "b".into(), "c".into()]);
        files.show("b");
        files.close("b");
        assert_eq!(files.active.as_deref(), Some("c"));
        files.close("c");
        assert_eq!(files.active.as_deref(), Some("a"));
        files.close("a");
        assert_eq!(files.active, None);
    }

    #[test]
    fn only_the_file_on_screen_is_read_and_once() {
        let mut files = Files::default();
        files.open_all(vec!["a".into(), "b".into()]);
        assert_eq!(files.wanted().as_deref(), Some("a"));
        assert_eq!(files.wanted(), None);
        files.show("b");
        assert_eq!(files.wanted().as_deref(), Some("b"));
        files.outdate();
        assert_eq!(files.wanted().as_deref(), Some("b"));
    }

    #[test]
    fn reading_again_keeps_the_selection_inside_the_text() {
        let mut files = Files::default();
        files.open("a");
        files.read("a", &Ok("one line\nanother".into()));
        if let Content::Text(edit) = &mut files.tabs[0].content {
            (edit.anchor, edit.focus) = (4, 14);
        }
        files.read("a", &Ok("an action".into()));
        let Content::Text(edit) = &files.tabs[0].content else { panic!("text") };
        assert_eq!((edit.anchor, edit.focus), (4, "an action".len()));
    }

    #[test]
    fn tabs_with_the_same_name_show_their_folder() {
        let mut files = Files::default();
        files.open_all(vec!["src/screens/mod.rs".into(), "src/main.rs".into()]);
        assert_eq!(files.title("src/screens/mod.rs"), "mod.rs");
        files.open("src/error/mod.rs");
        assert_eq!(files.title("src/screens/mod.rs"), "screens/mod.rs");
        assert_eq!(files.title("src/main.rs"), "main.rs");
    }

    #[test]
    fn paths_of_the_agent_become_relative() {
        let root = Path::new("/w/shop");
        assert_eq!(relative("/w/shop/src/main.rs", Some(root)), "src/main.rs");
        assert_eq!(relative("./src/main.rs", Some(root)), "src/main.rs");
        assert_eq!(relative("src/main.rs", None), "src/main.rs");
    }
}
