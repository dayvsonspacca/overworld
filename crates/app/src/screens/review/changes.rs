//! A thread's diff as the screen holds it, and what stays in place when a newer one replaces it.

use std::collections::HashMap;

use overworld_core::model::FileDiff;
use rune_kit::diff::{self, DiffMode, DiffRowKind, DiffState, Expand, LineRef, Side};

/// A file with more changed lines than this starts folded. It is nearly always generated.
const LONG: usize = 1_000;

/// A line of a file, which a newer diff may move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub path: String,
    pub at: LineRef,
}

#[derive(Default)]
pub struct Changes {
    /// As the engine sent them, to notice what a newer diff changed.
    files: Vec<FileDiff>,
    pub diff: DiffState,
}

/// Files whose text changed between two diffs, before and after.
#[derive(Default)]
pub struct Moves(HashMap<String, (String, String)>);

impl Moves {
    /// Where the line of `spot` is now. Lines of the old side never move.
    #[must_use]
    pub fn follow(&self, path: &str, at: LineRef) -> LineRef {
        match self.0.get(path) {
            Some((before, after)) if at.side == Side::New => {
                LineRef::new(Side::New, follow(&diff::FileDiff::from_texts(path, before, after), at.line))
            }
            _ => at,
        }
    }
}

/// Where `line` of the old side of `change` ended up: itself, what replaced it, or the line above.
fn follow(change: &diff::FileDiff, line: u32) -> u32 {
    let mut shift = 0_i64;
    for hunk in &change.hunks {
        if line < hunk.first(Side::Old) {
            break;
        }
        if let Some(i) = hunk.lines.iter().position(|l| l.old == Some(line)) {
            let (above, below) = hunk.lines.split_at(i);
            return hunk.lines[i]
                .new
                .or_else(|| hunk.lines[i].pair.and_then(|p| hunk.lines.get(p)?.new))
                .or_else(|| above.iter().rev().find_map(|l| l.new))
                .or_else(|| below.iter().find_map(|l| l.new))
                .unwrap_or_else(|| hunk.first(Side::New).max(1));
        }
        shift += i64::from(hunk.new_count) - i64::from(hunk.old_count);
    }
    u32::try_from(i64::from(line) + shift).unwrap_or(1).max(1)
}

impl Changes {
    #[must_use]
    pub fn new(files: Vec<FileDiff>, mode: DiffMode) -> Self {
        let mut diff = DiffState::new(files.iter().map(read).collect());
        diff.set_wrap(true);
        diff.set_mode(mode);
        for (i, file) in files.iter().enumerate() {
            diff.set_collapsed(i, file.added + file.removed > LONG);
        }
        Self { files, diff }
    }

    #[must_use]
    pub fn files(&self) -> &[FileDiff] {
        &self.files
    }

    /// Shows a newer diff with the same files folded and the same ranges open. `None` when
    /// nothing changed.
    pub fn refresh(&mut self, files: Vec<FileDiff>) -> Option<Moves> {
        if files == self.files {
            return None;
        }
        let kept: HashMap<&str, usize> = self.files.iter().enumerate().map(|(i, f)| (f.path.as_str(), i)).collect();
        let from: Vec<Option<usize>> = files.iter().map(|f| kept.get(f.path.as_str()).copied()).collect();
        let mut views = Vec::with_capacity(files.len());
        let mut next = Vec::with_capacity(files.len());
        let mut moves = Moves::default();
        for (file, from) in files.iter().zip(&from) {
            let same = from.filter(|&i| self.files[i] == *file);
            next.push(same.map_or_else(|| read(file), |i| self.diff.files()[i].clone()));
            views.push(from.map(|i| (self.diff.collapsed(i), self.diff.opened_ranges(i), open_gaps(&self.diff, i))));
            if let (None, Some(i)) = (same, from) {
                moves.0.insert(file.path.clone(), (self.files[*i].after.clone(), file.after.clone()));
            }
        }
        self.diff.set_files(next);
        for (i, view) in views.into_iter().enumerate() {
            let Some((collapsed, ranges, gaps)) = view else {
                self.diff.set_collapsed(i, files[i].added + files[i].removed > LONG);
                continue;
            };
            // The ranges only fit if there are as many as before. If not, those open in full
            // are found again by the line they start at, which the old side keeps.
            if !self.diff.set_opened_ranges(i, &ranges) {
                for at in gaps {
                    self.reveal(i, at);
                }
            }
            self.diff.set_collapsed(i, collapsed);
        }
        self.files = files;
        Some(moves)
    }

    #[must_use]
    pub fn index(&self, path: &str) -> Option<usize> {
        self.files.iter().position(|f| f.path == path)
    }

    /// Whether a line of the old side is still in the file, so the new side has it too.
    #[must_use]
    pub fn stays(&self, file: usize, line: u32) -> bool {
        self.diff.files().get(file).is_some_and(|change| {
            let mut lines = change.hunks.iter().flat_map(|h| &h.lines);
            !lines.any(|l| l.old == Some(line) && l.new.is_none())
        })
    }

    /// The line of the new side in the place of one of the old side.
    #[must_use]
    pub fn today(&self, file: usize, line: u32) -> u32 {
        self.diff.files().get(file).map_or(line, |change| follow(change, line))
    }

    /// Opens whatever hides a line.
    pub fn reveal(&mut self, file: usize, at: LineRef) {
        self.diff.set_collapsed(file, false);
        let Some(change) = self.diff.files().get(file) else { return };
        let gap = change.hunks.iter().take_while(|h| h.first(at.side) <= at.line).count();
        let inside = gap > 0 && change.hunks[gap - 1].lines.iter().any(|l| number(l, at.side) == Some(at.line));
        if !inside {
            self.diff.expand(file, gap, Expand::All);
        }
    }

    /// The first line on screen, to come back to. `None` at the very top.
    #[must_use]
    pub fn top(&self) -> Option<Spot> {
        let first = self.diff.visible_rows().start;
        if first == 0 {
            return None;
        }
        // The sticky header covers the first rows.
        let covered = if self.diff.sticky_file().is_some() { 2 } else { 0 };
        let row = (first + covered..self.diff.row_count())
            .filter_map(|i| self.diff.row_meta(i))
            .find(|r| r.kind == DiffRowKind::Line)?;
        let at = match (row.new_line, row.old_line) {
            (Some(n), _) => LineRef::new(Side::New, n),
            (None, Some(n)) => LineRef::new(Side::Old, n),
            (None, None) => return None,
        };
        Some(Spot { path: self.files.get(row.file)?.path.clone(), at })
    }
}

fn number(line: &diff::Line, side: Side) -> Option<u32> {
    if side == Side::Old { line.old } else { line.new }
}

/// The first line of each unchanged range of `file` that is open in full.
fn open_gaps(diff: &DiffState, file: usize) -> Vec<LineRef> {
    let hunks = &diff.files()[file].hunks;
    (0..=hunks.len())
        .filter_map(|gap| {
            let start = match gap.checked_sub(1) {
                Some(above) => hunks[above].lines.iter().filter_map(|l| l.old).max()? + 1,
                None => 1,
            };
            let closed = diff.hidden(file, gap) != Some(0);
            let empty = hunks.get(gap).is_some_and(|h| h.first(Side::Old) <= start);
            (!closed && !empty).then_some(LineRef::new(Side::Old, start))
        })
        .collect()
}

fn read(file: &FileDiff) -> diff::FileDiff {
    let path = || Some(file.path.clone());
    let new = file.before.is_empty();
    let deleted = file.after.is_empty() && !new;
    let hidden = omitted(file).is_some();
    let text = |s: &'_ str| if hidden { String::new() } else { s.to_owned() };
    diff::FileDiff::between(
        (!new).then(path).flatten(),
        (!deleted).then(path).flatten(),
        &text(&file.before),
        &text(&file.after),
    )
}

/// How the notes of the engine start.
const OMITTED: [&str; 5] =
    ["binary file, ", "text file, ", "file too large to show, ", "file that could not be read, ", "another Git repository, "];

/// Why the content of `file` is not shown, if it is not. The engine then sends a note in
/// parentheses in place of each version, such as "(binary file, 12 KB)".
#[must_use]
pub fn omitted(file: &FileDiff) -> Option<String> {
    let note = |text: &str| -> Option<(String, String)> {
        let inner = text.strip_prefix('(')?.strip_suffix(')')?;
        let known = OMITTED.iter().any(|what| inner.starts_with(what));
        let (what, size) = inner.split_once(", ").filter(|_| known && !inner.contains('\n'))?;
        Some((what.to_owned(), size.to_owned()))
    };
    let (before, after) = (note(&file.before), note(&file.after));
    if (before.is_none() && !file.before.is_empty()) || (after.is_none() && !file.after.is_empty()) {
        return None;
    }
    // One of the versions may be plain text, which explains nothing.
    let what = [&after, &before]
        .into_iter()
        .flatten()
        .map(|(what, _)| what)
        .find(|what| *what != "text file")?;
    let mut letters = what.chars();
    let what: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
    Some(match (&before, &after) {
        (Some((_, old)), Some((_, new))) => format!("{what}. Before: {old}. Now: {new}."),
        (Some((_, size)), None) | (None, Some((_, size))) => format!("{what}, {size}."),
        (None, None) => return None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn file(path: &str, before: &str, after: &str) -> FileDiff {
        FileDiff { path: path.into(), before: before.into(), after: after.into(), added: 1, removed: 1 }
    }

    fn numbered(skip: &[u32], extra: &[(u32, &str)]) -> String {
        (1..=60)
            .filter(|n| !skip.contains(n))
            .map(|n| {
                let added: String = extra.iter().filter(|(at, _)| *at == n).map(|(_, t)| format!("{t}\n")).collect();
                format!("{added}line {n}\n")
            })
            .collect()
    }

    #[test]
    fn a_line_is_followed_through_an_edit() {
        let (before, after) = (numbered(&[], &[]), numbered(&[40], &[(10, "new"), (10, "other")]));
        let moves = Moves(HashMap::from([("a.rs".to_owned(), (before, after))]));
        let line = |n| moves.follow("a.rs", LineRef::new(Side::New, n)).line;
        assert_eq!(line(5), 5);
        assert_eq!(line(10), 12);
        assert_eq!(line(30), 32);
        assert_eq!(line(40), 41, "gone, so the line above it");
        assert_eq!(line(60), 61);
        assert_eq!(moves.follow("a.rs", LineRef::new(Side::Old, 30)).line, 30);
        assert_eq!(moves.follow("b.rs", LineRef::new(Side::New, 30)).line, 30);
    }

    #[test]
    fn a_newer_diff_keeps_folds_and_open_ranges() {
        let base = numbered(&[], &[]);
        let one = file("b.rs", &base, &numbered(&[], &[(30, "new")]));
        let mut changes = Changes::new(vec![one.clone(), file("c.rs", "a\n", "b\n")], DiffMode::Unified);
        changes.diff.expand(0, 0, Expand::All);
        changes.diff.set_collapsed(1, true);
        assert!(changes.refresh(changes.files().to_vec()).is_none());

        // A file that sorts first, and one more change where the second range was.
        let two = file("b.rs", &base, &numbered(&[], &[(30, "new"), (55, "end")]));
        changes.refresh(vec![file("a.rs", "", "x\n"), two, file("c.rs", "a\n", "b\n")]).unwrap();
        assert_eq!(changes.index("b.rs"), Some(1));
        assert_eq!(changes.diff.hidden(1, 0), Some(0), "still open");
        assert_ne!(changes.diff.hidden(1, 1), Some(0), "still folded");
        assert!(changes.diff.collapsed(2));
        assert!(!changes.diff.collapsed(0));
    }

    #[test]
    fn a_hidden_line_is_revealed() {
        let base = numbered(&[], &[]);
        let mut changes = Changes::new(vec![file("a.rs", &base, &numbered(&[], &[(30, "new")]))], DiffMode::Unified);
        changes.diff.set_collapsed(0, true);
        changes.reveal(0, LineRef::new(Side::New, 55));
        assert_eq!(changes.diff.hidden(0, 1), Some(0));
        assert_ne!(changes.diff.hidden(0, 0), Some(0));
    }

    #[test]
    fn files_without_text_say_why() {
        let note = |before, after| omitted(&file("x", before, after));
        assert_eq!(note("", "(binary file, 12 KB)").as_deref(), Some("Binary file, 12 KB."));
        assert_eq!(
            note("(text file, 3 KB)", "(file too large to show, 2.0 MB)").as_deref(),
            Some("File too large to show. Before: 3 KB. Now: 2.0 MB.")
        );
        assert_eq!(note("", ""), None);
        assert_eq!(note("(binary file, 1 KB)", "(and now text)"), None);
    }
}
