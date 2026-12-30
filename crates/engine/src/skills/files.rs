//! Copies of the supporting files. Links are left out: they could bring anything of the machine.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use super::markdown;

/// Every version keeps a copy, so a folder chosen by mistake has to be refused.
const MAX_FILES: usize = 2_000;
const MAX_BYTES: u64 = 50 * 1024 * 1024;

pub fn create(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("Could not create {}", folder.display()))
}

/// Does nothing when there is no such folder.
pub fn remove(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("Could not remove {}", folder.display()))
        }
        _ => Ok(()),
    }
}

/// Copies what is in `from`.
pub fn copy_into(from: &Path, to: &Path) -> Result<()> {
    copy(from, to, &mut Room::new())
}

/// Copies one file or folder, with its name, over what `to` had with that name.
pub fn add(path: &Path, to: &Path) -> Result<()> {
    let name = path.file_name().with_context(|| format!("{} has no name", path.display()))?;
    ensure!(
        !name.eq_ignore_ascii_case(markdown::FILE),
        "{} is the text of the skill, which Overworld writes by itself.",
        markdown::FILE
    );
    let to = to.join(name);
    if path.is_dir() {
        return copy(path, &to, &mut Room::new());
    }
    Room::new().take(path)?;
    fs::copy(path, &to).with_context(|| format!("Could not copy {}", path.display()))?;
    Ok(())
}

/// Every file inside, with `/`, in order.
pub fn list(folder: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    walk(folder, "", &mut files).with_context(|| format!("Could not read {}", folder.display()))?;
    files.sort();
    Ok(files)
}

fn walk(folder: &Path, prefix: &str, files: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().with_context(|| format!("The name {} cannot be used", name.display()))?;
        let path = format!("{prefix}{name}");
        if entry.file_type()?.is_dir() {
            walk(&entry.path(), &format!("{path}/"), files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

struct Room {
    files: usize,
    bytes: u64,
}

impl Room {
    fn new() -> Self {
        Self { files: MAX_FILES, bytes: MAX_BYTES }
    }

    fn take(&mut self, file: &Path) -> Result<()> {
        let size = fs::metadata(file).with_context(|| format!("Could not read {}", file.display()))?.len();
        match (self.files.checked_sub(1), self.bytes.checked_sub(size)) {
            (Some(files), Some(bytes)) => (self.files, self.bytes) = (files, bytes),
            _ => bail!("A skill can have at most {MAX_FILES} files and {} MB.", MAX_BYTES / 1024 / 1024),
        }
        Ok(())
    }
}

fn copy(from: &Path, to: &Path, room: &mut Room) -> Result<()> {
    let failed = || format!("Could not copy {}", from.display());
    create(to)?;
    for entry in fs::read_dir(from).with_context(failed)? {
        let entry = entry.with_context(failed)?;
        let (path, name) = (entry.path(), entry.file_name());
        let kind = entry.file_type().with_context(failed)?;
        if kind.is_dir() && name != ".git" {
            copy(&path, &to.join(name), room)?;
        } else if kind.is_file() {
            room.take(&path)?;
            fs::copy(&path, to.join(name)).with_context(|| format!("Could not copy {}", path.display()))?;
        }
    }
    Ok(())
}
