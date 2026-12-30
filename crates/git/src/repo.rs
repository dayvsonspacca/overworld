//! Finds a repository and answers basic questions about it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, bail};

use crate::command::{Run, config, git, is_ancestor, resolve};
use crate::worktree::entries;

/// `git merge-tree --write-tree` first shipped in this version.
const OLDEST_GIT: (u32, u32) = (2, 38);

/// A repository, seen from its main checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub(crate) root: PathBuf,
}

impl Repo {
    /// Opens from any folder of the repository. A linked worktree leads to the
    /// main checkout.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.is_dir() {
            bail!("The folder {} does not exist.", path.display());
        }
        check_version()?;
        let found = git(path)
            .args(["rev-parse", "--path-format=absolute"])
            .args(["--git-dir", "--git-common-dir"])
            .run()?;
        if !found.ok() {
            if found.stderr.contains("not a git repository") {
                bail!("The folder {} is not a Git repository.", path.display());
            }
            bail!(found.explain());
        }
        let text = found.text();
        let mut lines = text.lines();
        let is_main = lines.next() == lines.next();
        let root = if is_main {
            let top = git(path).args(["rev-parse", "--show-toplevel"]).run()?;
            top.ok().then(|| PathBuf::from(top.text()))
        } else {
            let main = entries(path)?.into_iter().next();
            main.filter(|entry| !entry.bare).map(|entry| entry.path)
        };
        let Some(root) = root else {
            bail!(
                "The repository of {} has no main working folder.",
                path.display()
            );
        };
        if resolve(&root, "HEAD^{commit}")?.is_none() {
            bail!(
                "The repository {} has no commits yet. Make the first one and open it again.",
                root.display()
            );
        }
        Ok(Self { root })
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The address of `origin`.
    #[must_use]
    pub fn remote_url(&self) -> Option<String> {
        origin_url(&self.root).ok().flatten()
    }

    pub fn default_branch(&self) -> Result<String> {
        const ORIGIN: &str = "refs/remotes/origin/";
        let origin_head = git(&self.root)
            .args(["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"])
            .run()?;
        if origin_head.ok() {
            let target = origin_head.text();
            // The branch it names may have been deleted since the clone.
            if let Some(name) = target.strip_prefix(ORIGIN)
                && resolve(&self.root, &target)?.is_some()
            {
                return Ok(name.to_owned());
            }
        }
        for name in ["main", "master"] {
            for prefix in ["refs/heads/", ORIGIN] {
                if resolve(&self.root, &format!("{prefix}{name}"))?.is_some() {
                    return Ok(name.to_owned());
                }
            }
        }
        current_branch(&self.root)?.context("Could not find the default branch of the repository.")
    }

    /// Which of two commits comes later in the same line of history, or `one` when neither does.
    pub fn newer(&self, one: &str, other: &str) -> Result<String> {
        let later = resolve(&self.root, &format!("{other}^{{commit}}"))?.is_some()
            && is_ancestor(&self.root, one, other)?;
        Ok(if later { other } else { one }.to_owned())
    }

    /// Commit checked out in the main checkout.
    pub fn head(&self) -> Result<String> {
        resolve(&self.root, "HEAD^{commit}")?.context("The repository has no commits.")
    }
}

/// `None` when detached.
pub(crate) fn current_branch(dir: &Path) -> Result<Option<String>> {
    let head = git(dir).args(["symbolic-ref", "--quiet", "HEAD"]).run()?;
    // The short form is not used because a tag of the same name changes it.
    let name = head.text();
    Ok(name.strip_prefix("refs/heads/").map(str::to_owned))
}

/// `None` when there is no `origin`.
pub(crate) fn origin_url(dir: &Path) -> Result<Option<String>> {
    if config(dir, "remote.origin.url")?.is_none() {
        return Ok(None);
    }
    // Unlike the raw value, this applies the `insteadOf` rules of the user.
    git(dir)
        .args(["remote", "get-url", "origin"])
        .text()
        .map(Some)
}

fn check_version() -> Result<()> {
    static RECENT: OnceLock<()> = OnceLock::new();
    if RECENT.get().is_some() {
        return Ok(());
    }
    let text = Run::new("git").arg("--version").text()?;
    if parse_version(&text).is_some_and(|version| version < OLDEST_GIT) {
        let (major, minor) = OLDEST_GIT;
        bail!("The installed Git is too old ({text}). Install {major}.{minor} or newer.");
    }
    RECENT.get_or_init(|| ());
    Ok(())
}

fn parse_version(text: &str) -> Option<(u32, u32)> {
    let mut numbers = text.strip_prefix("git version ")?.split('.');
    Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
}

/// The parts of a remote address that identify it, never its credentials.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RemoteUrl {
    /// `None` for the `host:path` form.
    pub scheme: Option<String>,
    pub host: String,
    pub port: Option<String>,
    /// Without the first `/` and the last `.git`.
    pub path: String,
}

impl RemoteUrl {
    /// `None` for a local path.
    pub fn parse(url: &str) -> Option<Self> {
        let url = url.trim();
        let (scheme, authority, path) = if let Some((scheme, rest)) = url.split_once("://") {
            let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
            (Some(scheme.to_ascii_lowercase()), authority, path)
        } else {
            let first_slash = url.find(['/', '\\']).unwrap_or(url.len());
            // An IPv6 host has colons of its own, inside brackets.
            let host_end = url[..first_slash].find(']').unwrap_or(0);
            let colon = host_end + url[host_end..first_slash].find(':')?;
            // A single letter is a Windows drive.
            if colon == 1 {
                return None;
            }
            (None, &url[..colon], &url[colon + 1..])
        };
        if scheme.as_deref() == Some("file") {
            return None;
        }
        let host = authority.rsplit('@').next().unwrap_or(authority);
        let (host, port) = match host.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => (name, Some(port)),
            _ => (host, None),
        };
        // Addresses that offer SSH on the HTTPS port.
        let host = match host.to_ascii_lowercase().as_str() {
            "ssh.github.com" => "github.com".to_owned(),
            "altssh.gitlab.com" => "gitlab.com".to_owned(),
            other => other.to_owned(),
        };
        if host.is_empty() {
            return None;
        }
        let path = path.split(['?', '#']).next().unwrap_or(path);
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        Some(Self {
            scheme,
            host,
            port: port.filter(|port| !port.is_empty()).map(str::to_owned),
            path: path.trim_end_matches('/').to_owned(),
        })
    }
}

/// The same `host/owner/repo` for every way of writing a remote address. A
/// local path stays as is.
#[must_use]
pub fn normalize_remote(url: &str) -> String {
    match RemoteUrl::parse(url) {
        Some(remote) => format!("{}/{}", remote.host, remote.path),
        None => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_every_platform() {
        assert_eq!(parse_version("git version 2.56.0"), Some((2, 56)));
        assert_eq!(parse_version("git version 2.45.1.windows.1"), Some((2, 45)));
        assert_eq!(
            parse_version("git version 2.39.5 (Apple Git-154)"),
            Some((2, 39))
        );
        assert_eq!(parse_version("other"), None);
    }
}
