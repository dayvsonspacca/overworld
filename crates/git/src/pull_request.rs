//! Opens a pull request with `gh`, or gives the page where the user does it.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};
use overworld_core::model::PullRequestState;

use crate::command::{Finished, Run};
use crate::repo::{RemoteUrl, Repo, normalize_remote};

/// Servers refuse longer addresses.
const URL_LIMIT: usize = 7000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullRequest {
    /// Ready, or one that already existed for the branch.
    Created { url: String },
    /// A filled in page for the user to confirm.
    Compose { url: String },
}

/// Asks for a pull request from a branch that was already pushed.
pub fn open_pull_request(dir: &Path, branch: &str, title: &str, body: &str) -> Result<PullRequest> {
    let repo = Repo::open(dir)?;
    let remote = repo
        .remote_url()
        .context("The project has no remote called origin.")?;
    let remote = without_ssh_alias("ssh", remote);
    let base = repo.default_branch()?;
    if signed_in("gh", &remote) {
        return create(OsStr::new("gh"), &remote, &base, branch, title, body);
    }
    let url = compose_url(&remote, &base, branch, title, body)?;
    Ok(PullRequest::Compose { url })
}

/// Asks the site whether the pull request is still open. Uses the network.
pub fn pull_request_state(url: &str) -> Result<PullRequestState> {
    state_with(OsStr::new("gh"), url)
}

fn state_with(program: &OsStr, url: &str) -> Result<PullRequestState> {
    let asked = gh(program)
        .args(["pr", "view", url, "--json", "state", "--jq", ".state"])
        .run()?;
    if !asked.ok() {
        bail!("`gh` could not read the pull request: {}", asked.stderr.trim());
    }
    match asked.text().trim() {
        "OPEN" => Ok(PullRequestState::Open),
        "MERGED" => Ok(PullRequestState::Merged),
        "CLOSED" => Ok(PullRequestState::Closed),
        other => bail!("`gh` gave an unknown state for the pull request: {other}"),
    }
}

/// People with two accounts name hosts such as `github-work` in the SSH
/// settings. Only SSH knows the real one.
fn without_ssh_alias(program: impl AsRef<OsStr>, remote: String) -> String {
    let Some(url) = RemoteUrl::parse(&remote) else {
        return remote;
    };
    if url.scheme.as_deref().is_some_and(|scheme| scheme != "ssh") {
        return remote;
    }
    let settings = Run::new(program).args(["-G", "--", &url.host]).run();
    let host = settings.ok().filter(Finished::ok).and_then(|settings| {
        let text = settings.text();
        let host = text.lines().find_map(|line| line.strip_prefix("hostname "));
        host.map(str::to_owned)
    });
    match host {
        Some(host) => format!("ssh://{host}/{}", url.path),
        None => remote,
    }
}

fn gh(program: impl AsRef<OsStr>) -> Run {
    Run::new(program)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1")
}

/// Whether `gh` is installed and has a login for the host. Does not use the
/// network.
fn signed_in(program: impl AsRef<OsStr>, remote: &str) -> bool {
    let Some(remote) = RemoteUrl::parse(remote) else {
        return false;
    };
    let token = gh(program)
        .args(["auth", "token", "--hostname", &remote.host])
        .run();
    token.is_ok_and(|token| token.ok())
}

fn create(
    program: &OsStr,
    remote: &str,
    base: &str,
    branch: &str,
    title: &str,
    body: &str,
) -> Result<PullRequest> {
    // Naming the repository keeps `gh` from asking which remote to use.
    let created = gh(program)
        .args(["pr", "create", "--repo", &normalize_remote(remote)])
        .args(["--base", base, "--head", branch])
        .args(["--title", title, "--body-file", "-"])
        .input(body)
        .run()?;
    let already_exists = created.stderr.contains("already exists");
    if !created.ok() && !already_exists {
        bail!(
            "`gh` did not create the pull request: {}",
            created.stderr.trim()
        );
    }
    let output = if already_exists {
        created.stderr
    } else {
        created.text()
    };
    let url = output
        .split_whitespace()
        .rfind(|word| word.starts_with("https://") && word.contains("/pull/"))
        .context("`gh` did not give the address of the pull request.")?;
    Ok(PullRequest::Created {
        url: url.to_owned(),
    })
}

/// The creation page of GitHub or GitLab, already filled in.
pub fn compose_url(
    remote: &str,
    base: &str,
    branch: &str,
    title: &str,
    body: &str,
) -> Result<String> {
    let site = RemoteUrl::parse(remote)
        .filter(|url| url.host.contains("github") || url.host.contains("gitlab"));
    let Some(site) = site else {
        bail!(
            "The IDE does not know how to open a pull request on {}. You can open one from the branch {branch} on its site.",
            normalize_remote(remote)
        );
    };
    // The port of an SSH address says nothing about the site.
    let (scheme, port) = match (site.scheme.as_deref(), &site.port) {
        (Some(scheme @ ("http" | "https")), Some(port)) => (scheme, format!(":{port}")),
        (Some("http"), None) => ("http", String::new()),
        _ => ("https", String::new()),
    };
    let root = format!("{scheme}://{}{port}/{}", site.host, encode(&site.path, "/"));
    let (mut url, body_key) = if site.host.contains("github") {
        let (base, branch) = (encode(base, "/"), encode(branch, "/"));
        let title = encode(title, "");
        (
            format!("{root}/compare/{base}...{branch}?expand=1&title={title}"),
            "body",
        )
    } else {
        let field =
            |name: &str, value: &str| format!("merge_request%5B{name}%5D={}", encode(value, ""));
        (
            format!(
                "{root}/-/merge_requests/new?{}&{}&{}",
                field("source_branch", branch),
                field("target_branch", base),
                field("title", title)
            ),
            "merge_request%5Bdescription%5D",
        )
    };
    let _ = write!(url, "&{body_key}=");
    for letter in body.chars() {
        let letter = encode(letter.encode_utf8(&mut [0; 4]), "");
        if url.len() + letter.len() > URL_LIMIT {
            url.push_str(&encode("…", ""));
            break;
        }
        url.push_str(&letter);
    }
    Ok(url)
}

/// Percent-encodes everything but unreserved characters and those in `keep`.
fn encode(text: &str, keep: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        let letter = char::from(byte);
        if letter.is_ascii_alphanumeric() || "-._~".contains(letter) || keep.contains(letter) {
            encoded.push(letter);
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A program that runs the given shell lines instead of using the network.
    fn with_program<T>(script: &str, test: impl FnOnce(&OsStr) -> T) -> T {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gh");
        // Written by another process: a file this one has open for writing
        // cannot be executed, not even through a copy in a fork.
        Run::new("sh")
            .args(["-c", r#"cat > "$0" && chmod +x "$0""#])
            .arg(&path)
            .input(format!("#!/bin/sh\n{script}\n"))
            .output()
            .unwrap();
        test(path.as_os_str())
    }

    fn create_with(script: &str) -> Result<PullRequest> {
        with_program(script, |gh| {
            let remote = "git@github.com:me/app.git";
            create(gh, remote, "main", "feat/x", "Título", "corpo")
        })
    }

    #[test]
    fn created_pull_request_returns_its_address() {
        let script = r#"[ "$4" = github.com/me/app ] && [ "$(cat)" = corpo ] || exit 1
echo https://github.com/me/app/pull/7"#;
        let url = "https://github.com/me/app/pull/7".to_owned();
        assert_eq!(create_with(script).unwrap(), PullRequest::Created { url });
    }

    #[test]
    fn existing_pull_request_is_reused() {
        let script = r#"cat >/dev/null
echo 'a pull request for branch "feat/x" into branch "main" already exists:' >&2
echo https://github.com/me/app/pull/3 >&2
exit 1"#;
        let url = "https://github.com/me/app/pull/3".to_owned();
        assert_eq!(create_with(script).unwrap(), PullRequest::Created { url });
    }

    #[test]
    fn refusal_keeps_the_reason() {
        let error = create_with("cat >/dev/null; echo 'No commits between' >&2; exit 1");
        assert!(
            error
                .unwrap_err()
                .to_string()
                .contains("No commits between")
        );
    }

    #[test]
    fn state_comes_from_the_site() {
        let state = |script: &str| with_program(script, |gh| state_with(gh, "https://github.com/me/app/pull/7"));
        let asks = r#"[ "$3" = https://github.com/me/app/pull/7 ] || exit 1"#;
        assert_eq!(state(&format!("{asks}\necho MERGED")).unwrap(), PullRequestState::Merged);
        assert_eq!(state("echo OPEN").unwrap(), PullRequestState::Open);
        assert_eq!(state("echo CLOSED").unwrap(), PullRequestState::Closed);
        assert!(state("echo 'not found' >&2; exit 1").unwrap_err().to_string().contains("not found"));
    }

    #[test]
    fn ssh_alias_becomes_the_real_host() {
        let script = r#"echo user git; [ "$3" = github-work ] && echo hostname ssh.github.com"#;
        with_program(script, |ssh| {
            let real = |remote: &str| without_ssh_alias(ssh, remote.into());
            let remote = real("git@github-work:me/app.git");
            assert_eq!(normalize_remote(&remote), "github.com/me/app");
            let https = "https://github-work/me/app";
            assert_eq!(real(https), https);
            assert_eq!(real("git@outro:me/app"), "git@outro:me/app");
        });
    }

    #[test]
    fn sign_in_is_checked_for_the_host() {
        let script = r#"[ "$4" = github.com ]"#;
        with_program(script, |gh| {
            assert!(signed_in(gh, "https://github.com/me/app"));
            assert!(!signed_in(gh, "https://gitlab.com/me/app"));
        });
        assert!(!signed_in(
            "gh-that-does-not-exist",
            "https://github.com/me/app"
        ));
    }
}
