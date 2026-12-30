//! Downloads, checks and finds the Claude adapter, which brings Claude Code with it.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

const VERSION: &str = "v0.120.1";
const ACP: &str = if cfg!(windows) {
    "claude-agent-acp.exe"
} else {
    "claude-agent-acp"
};
const CLAUDE: &str = if cfg!(windows) {
    "claude.exe"
} else {
    "claude"
};

/// The two executables of an installed adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub acp: PathBuf,
    pub claude: PathBuf,
}

/// Where an archive comes from and what it must hash to.
#[derive(Clone, Debug)]
pub struct Release {
    pub url: String,
    pub sha256: String,
}

impl Release {
    /// The pinned release for this system.
    pub fn current() -> Result<Self> {
        let (file, sha256) = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            (
                "claude-agent-acp-linux-x64.tar.gz",
                "2822464cf5d98510b2e46c8dee2586e0947236dc78f5e28d3cd47ea698a2327f",
            )
        } else if cfg!(all(windows, target_arch = "x86_64")) {
            (
                "claude-agent-acp-windows-x64.zip",
                "feb1396b8a1d9db2b535350752d8f5529fd6f2da94f3d5b719b9f4b9e2522f6f",
            )
        } else {
            bail!("O agente do Claude só está disponível para Linux e Windows de 64 bits (x86-64)");
        };
        Ok(Self {
            url: format!(
                "https://github.com/agentclientprotocol/claude-agent-acp/releases/download/{VERSION}/{file}"
            ),
            sha256: sha256.into(),
        })
    }
}

/// Installs the adapter under `data_dir` when it is not there yet. Blocks.
///
/// `on_progress` receives the percentage, from 0 to 100, only when it changes.
pub fn ensure(data_dir: &Path, on_progress: impl Fn(u8)) -> Result<Adapter> {
    if let Some(adapter) = installed(data_dir) {
        return Ok(adapter);
    }
    ensure_from(data_dir, &Release::current()?, on_progress)
}

/// Same as [`ensure`], from another source.
pub fn ensure_from(
    data_dir: &Path,
    release: &Release,
    on_progress: impl Fn(u8),
) -> Result<Adapter> {
    // Two threads must not write to the same partial file.
    static INSTALLING: Mutex<()> = Mutex::new(());
    let _turn = INSTALLING.lock().unwrap_or_else(PoisonError::into_inner);

    if let Some(adapter) = installed(data_dir) {
        return Ok(adapter);
    }
    let root = data_dir.join("adapter");
    fs::create_dir_all(&root)
        .with_context(|| format!("Não foi possível criar a pasta {}", root.display()))?;

    let archive = root.join(format!("{VERSION}.partial"));
    let downloaded = download(release, &archive, &on_progress).and_then(|()| {
        install(
            &archive,
            &root.join(VERSION),
            &root.join(format!("{VERSION}.new")),
        )
    });
    let _ = fs::remove_file(&archive);
    downloaded?;

    on_progress(100);
    installed(data_dir).context("A instalação do agente do Claude ficou incompleta")
}

fn installed(data_dir: &Path) -> Option<Adapter> {
    let dir = data_dir.join("adapter").join(VERSION);
    let adapter = Adapter {
        acp: dir.join(ACP),
        claude: dir.join(CLAUDE),
    };
    (adapter.acp.is_file() && adapter.claude.is_file()).then_some(adapter)
}

/// Writes the archive to `to`, hashing on the way. The file only survives if the hash matches.
fn download(release: &Release, to: &Path, on_progress: &impl Fn(u8)) -> Result<()> {
    const FAILED: &str = "Não foi possível baixar o agente do Claude";

    // No limit on the whole download, which is large: only on silence.
    let http: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into();
    let response = http.get(&release.url).call().context(FAILED)?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
        .filter(|total| *total > 0);

    let mut body = response.into_body().into_reader();
    let mut file = File::create(to)
        .with_context(|| format!("Não foi possível escrever em {}", to.display()))?;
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
            .with_context(|| format!("Não foi possível escrever em {}", to.display()))?;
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
    if !actual.eq_ignore_ascii_case(&release.sha256) {
        bail!(
            "O agente do Claude foi baixado com defeito e descartado. Tente de novo (esperado {}, recebido {actual})",
            release.sha256
        );
    }
    Ok(())
}

/// Extracts beside the destination and renames, so nobody sees half an install.
fn install(archive: &Path, destination: &Path, staging: &Path) -> Result<()> {
    remove_dir(staging)?;
    let extracted = extract(archive, staging)
        .context("Não foi possível extrair o agente do Claude")
        .and_then(|()| {
            for name in [ACP, CLAUDE] {
                let path = staging.join(name);
                if !path.is_file() {
                    bail!("O pacote do agente do Claude veio sem `{name}`");
                }
                // On disk before the rename, or a power cut could leave empty executables behind.
                // Windows only syncs what is open for writing.
                OpenOptions::new()
                    .read(true)
                    .write(cfg!(windows))
                    .open(path)
                    .and_then(|file| file.sync_all())
                    .with_context(|| format!("Não foi possível gravar `{name}`"))?;
            }
            // Only an incomplete install can be there: a complete one was returned earlier.
            remove_dir(destination)?;
            fs::rename(staging, destination)
                .context("Não foi possível concluir a instalação do agente do Claude")
        });
    if extracted.is_err() {
        let _ = fs::remove_dir_all(staging);
    }
    extracted
}

fn remove_dir(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("Não foi possível limpar {}", path.display()))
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
