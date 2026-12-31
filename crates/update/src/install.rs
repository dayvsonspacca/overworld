//! Downloads a release and puts it in the place of the running program.
//!
//! The new program is written beside the old one and renamed over it, so the file is always
//! whole. The running process keeps the old one until it restarts.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::{PROGRAM, Release};

const FAILED: &str = "Could not download the new version";

pub(crate) fn http(silence: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(silence))
        .timeout_per_read(Some(silence))
        .build()
        .into()
}

/// Downloads `release`, checks it and puts it in place of `exe`. Blocks.
pub fn install(release: &Release, exe: &Path) -> Result<()> {
    let agent = http(Duration::from_secs(60));
    let checksum = agent
        .get(&release.checksum)
        .call()
        .context(FAILED)?
        .into_body()
        .read_to_string()
        .context(FAILED)?;
    let expected = checksum.split_whitespace().next().unwrap_or_default().to_owned();

    let archive = beside(exe, "download")?;
    let downloaded = download(&agent, &release.archive, &archive, &expected).and_then(|()| replace(&archive, exe));
    let _ = fs::remove_file(&archive);
    downloaded
}

/// A hidden file next to `exe`, on the same disk, so that renaming it over `exe` is one step.
fn beside(exe: &Path, what: &str) -> Result<PathBuf> {
    let name = exe.file_name().context("The program has no file name")?.to_string_lossy();
    Ok(exe.with_file_name(format!(".{name}.{what}")))
}

/// Writes the archive at `url` to `to`, hashing on the way. Fails when the hash is not `expected`.
fn download(agent: &ureq::Agent, url: &str, to: &Path, expected: &str) -> Result<()> {
    let response = agent.get(url).call().context(FAILED)?;
    let mut body = response.into_body().into_reader();
    let mut file = File::create(to).with_context(|| format!("Could not write to {}", to.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    loop {
        let read = body.read(&mut buffer).context(FAILED)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read]).with_context(|| format!("Could not write to {}", to.display()))?;
    }
    let actual: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if expected.is_empty() || !actual.eq_ignore_ascii_case(expected) {
        bail!("The download of the new version was damaged and discarded. Try again.");
    }
    Ok(())
}

/// Takes the program out of `archive` and renames it over `exe`.
pub fn replace(archive: &Path, exe: &Path) -> Result<()> {
    let staged = beside(exe, "new")?;
    let placed = extract(archive, &staged).and_then(|()| {
        fs::rename(&staged, exe).with_context(|| format!("Could not replace {}", exe.display()))
    });
    if placed.is_err() {
        let _ = fs::remove_file(&staged);
    }
    placed
}

fn extract(archive: &Path, to: &Path) -> Result<()> {
    const DAMAGED: &str = "The new version could not be read";
    let gzip = flate2::read::GzDecoder::new(std::io::BufReader::new(File::open(archive)?));
    let mut tar = tar::Archive::new(gzip);
    for entry in tar.entries().context(DAMAGED)? {
        let mut entry = entry.context(DAMAGED)?;
        if entry.path().context(DAMAGED)?.as_os_str() != PROGRAM {
            continue;
        }
        let mut file = File::create(to).with_context(|| format!("Could not write to {}", to.display()))?;
        std::io::copy(&mut entry, &mut file).context(DAMAGED)?;
        executable(&file)?;
        // On disk before the rename, or a power cut could leave an empty program behind.
        file.sync_all().context("Could not save the new version")?;
        return Ok(());
    }
    bail!("The new version came without the program.")
}

#[cfg(unix)]
fn executable(file: &File) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o755)).context("Could not make the new version executable")
}

#[cfg(not(unix))]
fn executable(_: &File) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
        let path = dir.join("release.tar.gz");
        let gzip = flate2::write::GzEncoder::new(File::create(&path).expect("archive"), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gzip);
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, name, content).expect("entry");
        tar.into_inner().expect("tar").finish().expect("gzip");
        path
    }

    #[test]
    fn the_program_is_replaced_and_runnable() {
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("overworld");
        fs::write(&exe, b"old").expect("old program");
        replace(&archive(dir.path(), "overworld", b"new"), &exe).expect("replaced");
        assert_eq!(fs::read(&exe).expect("program"), b"new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&exe).expect("program").permissions().mode() & 0o777, 0o755);
        }
        assert!(!dir.path().join(".overworld.new").exists());
    }

    #[test]
    fn an_archive_without_the_program_leaves_the_old_one() {
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("overworld");
        fs::write(&exe, b"old").expect("old program");
        assert!(replace(&archive(dir.path(), "something-else", b"new"), &exe).is_err());
        assert_eq!(fs::read(&exe).expect("program"), b"old");
        assert!(!dir.path().join(".overworld.new").exists());
    }
}
