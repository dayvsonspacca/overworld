//! The pinned release of the adapter.

use std::path::{Path, PathBuf};

use crate::install::{Package, Release};

macro_rules! version {
    () => {
        "v0.120.1"
    };
}

macro_rules! url {
    ($file:literal) => {
        concat!(
            "https://github.com/agentclientprotocol/claude-agent-acp/releases/download/",
            version!(),
            "/",
            $file
        )
    };
}

const ACP: &str = if cfg!(windows) {
    "claude-agent-acp.exe"
} else {
    "claude-agent-acp"
};
const CLI: &str = if cfg!(windows) {
    "claude.exe"
} else {
    "claude"
};

pub(super) const PACKAGE: Package<'static> = Package {
    folder: "adapter",
    version: version!(),
    executables: &[ACP, CLI],
    release: if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(Release {
            url: url!("claude-agent-acp-linux-x64.tar.gz"),
            sha256: "2822464cf5d98510b2e46c8dee2586e0947236dc78f5e28d3cd47ea698a2327f",
        })
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some(Release {
            url: url!("claude-agent-acp-windows-x64.zip"),
            sha256: "feb1396b8a1d9db2b535350752d8f5529fd6f2da94f3d5b719b9f4b9e2522f6f",
        })
    } else {
        None
    },
};

#[derive(Clone)]
pub(super) struct Executables {
    pub(super) acp: PathBuf,
    pub(super) cli: PathBuf,
}

impl Executables {
    pub(super) fn inside(folder: &Path) -> Self {
        Self {
            acp: folder.join(ACP),
            cli: folder.join(CLI),
        }
    }
}
