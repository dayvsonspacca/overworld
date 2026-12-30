//! Everything a working folder changed since a commit.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use overworld_core::model::FileDiff;

use crate::command::{git, records, resolve, to_path};
use crate::files::{is_binary, is_env, untracked};

const SHOWN_LIMIT: u64 = 1024 * 1024;
const LARGE: &str = "arquivo grande demais para mostrar";
const SUBMODULE: &str = "160000";

/// What git says about a changed path.
#[derive(Default)]
struct Change {
    /// Object and whether it is a submodule. `None` for a new file.
    before: Option<(String, bool)>,
    deleted: bool,
    added: usize,
    removed: usize,
}

/// One version of a file.
#[derive(Clone)]
enum Side {
    Missing,
    Text(String),
    /// What it is, and its size in bytes.
    Omitted(&'static str, u64),
    Submodule(String),
}

/// Compares `base` with the folder as it is now, commits, staged, unstaged and
/// untracked files together. Does not touch the index.
pub fn diff(dir: &Path, base: &str) -> Result<Vec<FileDiff>> {
    let base = resolve(dir, &format!("{base}^{{tree}}"))?
        .with_context(|| format!("Não achei o commit {base} para comparar."))?;
    let output = git(dir)
        .args(["diff", "--raw", "--numstat", "-z", "--no-abbrev"])
        .args(["--no-renames", "--no-ext-diff", "--no-textconv"])
        .args(["--no-relative", "--ignore-submodules=dirty", &base, "--"])
        .output()?;
    let mut changes = parse(&output);
    // An untracked file may also be in `base`, when only the index lost it.
    for path in untracked(dir)?.iter().filter(|path| !is_env(path)) {
        let path = path.strip_suffix(b"/").unwrap_or(path);
        let change = changes.entry(path.to_vec()).or_default();
        change.deleted = false;
        change.added = count_lines(&dir.join(to_path(path)));
    }

    let blobs = read_blobs(dir, &changes)?;
    let mut files = Vec::with_capacity(changes.len());
    for (path, change) in changes {
        let before = match change.before {
            None => Side::Missing,
            Some((commit, true)) => Side::Submodule(commit),
            Some((object, false)) => blobs.get(&object).cloned().unwrap_or(Side::Missing),
        };
        let after = if change.deleted {
            Side::Missing
        } else {
            read_side(&dir.join(to_path(&path)))
        };
        let (before, mut after) = show(before, after);
        // Git may keep LF in the repository and CRLF in the folder. If it does
        // not see every line as changed, the endings are not part of the change.
        if !before.contains("\r\n")
            && (before.is_empty() || change.removed < before.lines().count())
        {
            after = after.replace("\r\n", "\n");
        }
        files.push(FileDiff {
            path: String::from_utf8_lossy(&path).into_owned(),
            before,
            after,
            added: change.added,
            removed: change.removed,
        });
    }
    Ok(files)
}

/// Reads `--raw` records, a `:` header followed by a path, and `--numstat`
/// ones, `<added>\t<removed>\t<path>`.
fn parse(output: &[u8]) -> BTreeMap<Vec<u8>, Change> {
    let mut changes: BTreeMap<Vec<u8>, Change> = BTreeMap::new();
    let mut parts = records(output);
    while let Some(part) = parts.next() {
        if let Some(header) = part.strip_prefix(b":") {
            let Some(path) = parts.next() else { break };
            let header = String::from_utf8_lossy(header);
            let fields: Vec<&str> = header.split(' ').collect();
            let [mode, _, object, _, state] = fields[..] else {
                continue;
            };
            let change = changes.entry(path.to_vec()).or_default();
            if object.bytes().any(|byte| byte != b'0') {
                change.before = Some((object.to_owned(), mode == SUBMODULE));
            }
            change.deleted = state == "D";
        } else {
            let mut fields = part.splitn(3, |byte| *byte == b'\t');
            // Binary files have "-" instead of a number.
            let mut number = || -> usize {
                let field = fields.next().unwrap_or_default();
                String::from_utf8_lossy(field).parse().unwrap_or(0)
            };
            let (added, removed) = (number(), number());
            if let Some(path) = fields.next() {
                let change = changes.entry(path.to_vec()).or_default();
                change.added = change.added.max(added);
                change.removed = change.removed.max(removed);
            }
        }
    }
    changes
}

/// Reads the old version of every file with two processes in total. Large ones
/// come back only as a size.
fn read_blobs(dir: &Path, changes: &BTreeMap<Vec<u8>, Change>) -> Result<HashMap<String, Side>> {
    let mut wanted: Vec<&str> = changes
        .values()
        .filter_map(|change| match &change.before {
            Some((object, false)) => Some(object.as_str()),
            _ => None,
        })
        .collect();
    // Two files with the same content share the object.
    wanted.sort_unstable();
    wanted.dedup();
    let mut blobs = HashMap::new();
    if wanted.is_empty() {
        return Ok(blobs);
    }
    let sizes = git(dir)
        .args(["cat-file", "--batch-check"])
        .input(wanted.join("\n") + "\n")
        .text()?;
    let mut small = String::new();
    for line in sizes.lines() {
        // "<object> blob <size>"
        let mut fields = line.split(' ');
        let (Some(object), Some("blob"), Some(size)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let size = size.parse()?;
        if size > SHOWN_LIMIT {
            blobs.insert(object.to_owned(), Side::Omitted(LARGE, size));
        } else {
            small.push_str(object);
            small.push('\n');
        }
    }
    let output = git(dir)
        .args(["cat-file", "--batch"])
        .input(small)
        .output()?;
    let mut rest = &output[..];
    while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        let mut fields = header.split(' ');
        let object = fields.next().unwrap_or_default();
        let size: usize = fields.nth(1).unwrap_or_default().parse()?;
        let start = end + 1;
        let content = rest
            .get(start..start + size)
            .context("O git devolveu um arquivo incompleto.")?;
        blobs.insert(object.to_owned(), text_or_binary(content));
        rest = rest.get(start + size + 1..).unwrap_or_default();
    }
    Ok(blobs)
}

fn text_or_binary(content: &[u8]) -> Side {
    if is_binary(content) {
        Side::Omitted("arquivo binário", content.len() as u64)
    } else {
        Side::Text(String::from_utf8_lossy(content).into_owned())
    }
}

fn read_side(path: &Path) -> Side {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return Side::Missing;
    };
    // Git stores the target of a link, and following it could leave the folder.
    if metadata.is_symlink() {
        return fs::read_link(path).map_or(Side::Missing, |target| {
            Side::Text(target.to_string_lossy().into_owned())
        });
    }
    if metadata.is_dir() {
        let commit = resolve(path, "HEAD").ok().flatten();
        return Side::Submodule(commit.unwrap_or_default());
    }
    if metadata.len() > SHOWN_LIMIT {
        return Side::Omitted(LARGE, metadata.len());
    }
    match fs::read(path) {
        Ok(content) => text_or_binary(&content),
        Err(_) => Side::Omitted("arquivo que não pôde ser lido", metadata.len()),
    }
}

/// Texts for both versions. When one cannot be shown, neither is, because the
/// comparison would mean nothing.
fn show(before: Side, after: Side) -> (String, String) {
    let omitted = matches!(before, Side::Omitted(..)) || matches!(after, Side::Omitted(..));
    let show = |side: Side| match side {
        Side::Missing => String::new(),
        Side::Text(text) if omitted => format!("(arquivo de texto, {})", size(text.len() as u64)),
        Side::Text(text) => text,
        Side::Omitted(what, bytes) => format!("({what}, {})", size(bytes)),
        Side::Submodule(commit) => format!("(outro repositório git, no commit {commit})"),
    };
    (show(before), show(after))
}

fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        format!("{},{} MB", bytes / MB, bytes % MB * 10 / MB)
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} bytes")
    }
}

/// Lines git would report as added. Binary files have none.
fn count_lines(path: &Path) -> usize {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(metadata) if metadata.is_symlink() => return 1,
        _ => return 0,
    }
    let Ok(mut file) = File::open(path) else {
        return 0;
    };
    let mut buffer = vec![0; 64 * 1024];
    let (mut lines, mut last, mut first_read) = (0, b'\n', true);
    // Stops at the first read of most large files, which are binary.
    while let Ok(read @ 1..) = file.read(&mut buffer) {
        let chunk = &buffer[..read];
        if first_read && is_binary(chunk) {
            return 0;
        }
        first_read = false;
        lines += chunk.iter().filter(|byte| **byte == b'\n').count();
        last = chunk[read - 1];
    }
    lines + usize::from(last != b'\n')
}
