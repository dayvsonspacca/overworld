//! Downloads, checks and finds the executables of an agent.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

/// What an agent needs on the disk.
#[derive(Clone, Copy, Debug)]
pub struct Package<'a> {
    /// Of its own, inside the folder of the IDE.
    pub folder: &'a str,
    pub version: &'a str,
    /// Names inside the archive. The package is installed when all are there.
    pub executables: &'a [&'a str],
    /// `None` when there is none for this system.
    pub release: Option<Release<'a>>,
}

/// Where an archive comes from and what it must hash to.
#[derive(Clone, Copy, Debug)]
pub struct Release<'a> {
    pub url: &'a str,
    pub sha256: &'a str,
}

/// Installs the package under `data_dir` when it is not there yet, and returns its folder. Blocks.
///
/// `on_progress` receives the percentage, from 0 to 100, only when it changes.
pub fn ensure(
    data_dir: &Path,
    package: &Package<'_>,
    on_progress: impl Fn(u8),
) -> Result<PathBuf> {
    // Two threads must not write to the same partial file.
    static INSTALLING: Mutex<()> = Mutex::new(());
    let _turn = INSTALLING.lock().unwrap_or_else(PoisonError::into_inner);

    let root = data_dir.join(package.folder);
    let destination = root.join(package.version);
    if complete(&destination, package) {
        return Ok(destination);
    }
    let Some(release) = &package.release else {
        bail!("The agent is only available for 64-bit Linux and Windows (x86-64).");
    };
    fs::create_dir_all(&root)
        .with_context(|| format!("Could not create the folder {}", root.display()))?;

    let archive = root.join(format!("{}.partial", package.version));
    let staging = root.join(format!("{}.new", package.version));
    let downloaded = download(release, &archive, &on_progress)
        .and_then(|()| install(&archive, &destination, &staging, package.executables));
    let _ = fs::remove_file(&archive);
    downloaded?;

    on_progress(100);
    if !complete(&destination, package) {
        bail!("The agent was not completely installed. Try again.");
    }
    Ok(destination)
}

fn complete(folder: &Path, package: &Package<'_>) -> bool {
    let mut executables = package.executables.iter();
    executables.all(|name| folder.join(name).is_file())
}

/// Writes the archive to `to`, hashing on the way. The file only survives if the hash matches.
fn download(release: &Release<'_>, to: &Path, on_progress: &impl Fn(u8)) -> Result<()> {
    const FAILED: &str = "Could not download the agent";

    // No limit on the whole download, which is large: only on silence.
    let http: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into();
    let response = http.get(release.url).call().context(FAILED)?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
        .filter(|total| *total > 0);

    let mut body = response.into_body().into_reader();
    let mut file =
        File::create(to).with_context(|| format!("Could not write to {}", to.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    let mut received = 0_u64;
    let mut shown = 0;
    on_progress(0);
    loop {
        let read = body.read(&mut buffer).context(FAILED)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .with_context(|| format!("Could not write to {}", to.display()))?;
        received += read as u64;
        // 100 is only reached once installed.
        let percent = total.map_or(0, |total| (received * 100 / total).min(99) as u8);
        if percent > shown {
            shown = percent;
            on_progress(percent);
        }
    }

    let actual: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(release.sha256) {
        bail!(
            "The download of the agent was damaged and discarded. Try again (expected {}, received {actual}).",
            release.sha256
        );
    }
    Ok(())
}

/// Extracts beside the destination and renames, so nobody sees half an install.
fn install(
    archive: &Path,
    destination: &Path,
    staging: &Path,
    executables: &[&str],
) -> Result<()> {
    remove_dir(staging)?;
    let extracted = extract(archive, staging)
        .context("Could not extract the agent")
        .and_then(|()| {
            for name in executables {
                let path = staging.join(name);
                if !path.is_file() {
                    bail!("The package of the agent came without `{name}`.");
                }
                // On disk before the rename, or a power cut could leave empty executables behind.
                // Windows only syncs what is open for writing.
                OpenOptions::new()
                    .read(true)
                    .write(cfg!(windows))
                    .open(path)
                    .and_then(|file| file.sync_all())
                    .with_context(|| format!("Could not save `{name}`"))?;
            }
            // Only an incomplete install can be there: a complete one was returned earlier.
            remove_dir(destination)?;
            fs::rename(staging, destination).context("Could not finish installing the agent")
        });
    if extracted.is_err() {
        let _ = fs::remove_dir_all(staging);
    }
    extracted
}

fn remove_dir(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("Could not clear {}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn extract(archive: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let gzip = flate2::read::GzDecoder::new(std::io::BufReader::new(File::open(archive)?));
    tar::Archive::new(gzip).unpack(to)?;
    Ok(())
}

#[cfg(windows)]
fn extract(archive: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    zip::ZipArchive::new(std::io::BufReader::new(File::open(archive)?))?.extract(to)?;
    Ok(())
}
