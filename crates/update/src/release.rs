//! Asks the project's site for its latest release.

use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::{ASSET, Version, current};

const LATEST: &str = "https://api.github.com/repos/dayvsonspacca/overworld/releases/latest";

/// A released version and where its archive for this system is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub archive: String,
    /// A text file with the archive's SHA-256 first.
    pub checksum: String,
}

/// The latest release, when it is newer than this program. `None` too for a build made from the
/// source, on a system without releases, and before the first release. Blocks.
pub fn latest() -> Result<Option<Release>> {
    let (Some(running), Some(asset)) = (current(), ASSET) else {
        return Ok(None);
    };
    let response = crate::install::http(Duration::from_secs(30))
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call();
    let body = match response {
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        response => response
            .context("Could not look for a new version")?
            .into_body()
            .read_to_string()
            .context("Could not look for a new version")?,
    };
    Ok(parse(&body, asset)?.filter(|release| release.version > running))
}

/// Reads the site's answer about a release. `None` while the release lacks the archive of this
/// system, as it does for a moment after it is published.
pub fn parse(body: &str, asset: &str) -> Result<Option<Release>> {
    let release: Value = serde_json::from_str(body).context("The answer about the new version is not valid")?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    let version = Version::parse(tag).with_context(|| format!("The latest release has no version: `{tag}`"))?;
    let url_of = |name: &str| {
        release["assets"]
            .as_array()?
            .iter()
            .find(|file| file["name"].as_str() == Some(name))?["browser_download_url"]
            .as_str()
            .map(str::to_owned)
    };
    let (Some(archive), Some(checksum)) = (url_of(asset), url_of(&format!("{asset}.sha256"))) else {
        return Ok(None);
    };
    Ok(Some(Release { version, archive, checksum }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSET: &str = "overworld-x86_64-linux.tar.gz";

    fn answer(tag: &str, files: &[&str]) -> String {
        let assets: Vec<Value> = files
            .iter()
            .map(|name| serde_json::json!({ "name": name, "browser_download_url": format!("https://example.com/{name}") }))
            .collect();
        serde_json::json!({ "tag_name": tag, "assets": assets }).to_string()
    }

    #[test]
    fn finds_the_archive_and_its_checksum() {
        let body = answer("v0.0.7", &[ASSET, "overworld-x86_64-linux.tar.gz.sha256", "other.zip"]);
        let release = parse(&body, ASSET).expect("valid").expect("complete");
        assert_eq!(release.version, Version { major: 0, minor: 0, patch: 7 });
        assert_eq!(release.archive, "https://example.com/overworld-x86_64-linux.tar.gz");
        assert_eq!(release.checksum, "https://example.com/overworld-x86_64-linux.tar.gz.sha256");
    }

    #[test]
    fn a_release_still_uploading_is_not_offered() {
        let body = answer("v0.0.7", &[ASSET]);
        assert_eq!(parse(&body, ASSET).expect("valid"), None);
    }

    #[test]
    fn a_tag_that_is_not_a_version_is_an_error() {
        assert!(parse(&answer("nightly", &[]), ASSET).is_err());
        assert!(parse("not json", ASSET).is_err());
    }
}
