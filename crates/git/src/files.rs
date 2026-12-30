//! Lists and reads the files of a folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use overworld_core::model::FileEntry;

use crate::command::{git, records};

const READ_LIMIT: u64 = 2 * 1024 * 1024;

/// Whether a path is a `.env` or sits inside a folder called `.env`.
pub(crate) fn is_env(path: &[u8]) -> bool {
    path.split(|byte| *byte == b'/').any(|part| part == b".env")
}

/// Same rule git uses.
pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|byte| *byte == 0)
}

/// Changed files of a checkout, including untracked ones but never a `.env`.
pub(crate) fn uncommitted(dir: &Path) -> Result<Vec<Vec<u8>>> {
    let output = git(dir)
        .args(["status", "--porcelain=v1", "-z", "--no-renames"])
        .args(["--untracked-files=all", "--ignore-submodules=none"])
        .output()?;
    Ok(records(&output)
        // Two letters for the state and a space come before the path.
        .filter_map(|record| record.get(3..))
        .filter(|path| !is_env(path))
        .map(<[u8]>::to_vec)
        .collect())
}

pub(crate) fn untracked(dir: &Path) -> Result<Vec<Vec<u8>>> {
    let output = git(dir)
        .args(["ls-files", "-z", "--others", "--exclude-standard"])
        .output()?;
    Ok(records(&output).map(<[u8]>::to_vec).collect())
}

/// Tracked and untracked files that are not ignored, with their folders. Each
/// folder is followed by its contents, folders before files.
pub fn list_files(dir: &Path) -> Result<Vec<FileEntry>> {
    let tracked = git(dir).args(["ls-files", "-z", "--stage"]).output()?;
    let deleted = git(dir).args(["ls-files", "-z", "--deleted"]).output()?;
    let deleted: BTreeSet<&[u8]> = records(&deleted).collect();

    let mut found = BTreeMap::new();
    let mut add = |path: &[u8], is_dir: bool| {
        let path = String::from_utf8_lossy(path);
        for (at, _) in path.match_indices('/') {
            found.insert(path[..at].to_owned(), true);
        }
        found.entry(path.into_owned()).or_insert(is_dir);
    };
    for record in records(&tracked) {
        // "<mode> <object> <stage>\t<path>"
        let Some(tab) = record.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let path = &record[tab + 1..];
        if !deleted.contains(path) {
            add(path, record.starts_with(b"160000"));
        }
    }
    for path in untracked(dir)? {
        // A repository inside this one is listed as a folder.
        match path.strip_suffix(b"/") {
            Some(folder) => add(folder, true),
            None => add(&path, false),
        }
    }

    let mut entries: Vec<FileEntry> = found
        .into_iter()
        .map(|(path, is_dir)| FileEntry { path, is_dir })
        .collect();
    entries.sort_by_cached_key(tree_order);
    Ok(entries)
}

fn tree_order(entry: &FileEntry) -> Vec<(bool, String, String)> {
    let mut parts = entry.path.split('/').peekable();
    let mut key = Vec::new();
    while let Some(part) = parts.next() {
        let is_file = parts.peek().is_none() && !entry.is_dir;
        key.push((is_file, part.to_lowercase(), part.to_owned()));
    }
    key
}

/// Reads a text file, never leaving `dir`.
pub fn read_file(dir: &Path, relative: &str) -> Result<String> {
    let path = inside(dir, relative)?;
    let missing = || format!("Could not open the file {relative}");
    if !fs::metadata(&path).with_context(missing)?.is_file() {
        bail!("{relative} is not a file.");
    }
    let mut bytes = Vec::new();
    File::open(&path)
        .with_context(missing)?
        .take(READ_LIMIT + 1)
        .read_to_end(&mut bytes)
        .with_context(missing)?;
    if is_binary(&bytes) {
        bail!("{relative} is a binary file, and the IDE only shows text.");
    }
    if bytes.len() as u64 > READ_LIMIT {
        bail!("{relative} is over 2 MB, which is too large to show.");
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn inside(dir: &Path, relative: &str) -> Result<PathBuf> {
    // Joining an absolute path would drop `dir`. On Windows, `\x` and `C:x`
    // are not absolute but have a root or a prefix.
    let wanted = Path::new(relative);
    let relative_only = !wanted.has_root()
        && !matches!(
            wanted.components().next(),
            Some(std::path::Component::Prefix(_))
        );
    if relative_only {
        let root = fs::canonicalize(dir)
            .with_context(|| format!("The folder {} does not exist", dir.display()))?;
        let path = fs::canonicalize(root.join(wanted))
            .with_context(|| format!("The file {relative} does not exist"))?;
        if path.starts_with(&root) {
            return Ok(path);
        }
    }
    bail!("{relative} is outside the project folder, and the IDE does not open it.")
}
