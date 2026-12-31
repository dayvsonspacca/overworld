//! `major.minor.patch`, compared number by number.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Reads `0.0.12` or the tag `v0.0.12`. `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|part| part.parse::<u64>().ok());
        let version = Self { major: parts.next()??, minor: parts.next()??, patch: parts.next()?? };
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_and_tags() {
        let v = Version { major: 0, minor: 0, patch: 12 };
        assert_eq!(Version::parse("0.0.12"), Some(v));
        assert_eq!(Version::parse("v0.0.12\n"), Some(v));
        assert_eq!(v.to_string(), "0.0.12");
        for wrong in ["", "0.0", "0.0.1.2", "0.0.x", "latest"] {
            assert_eq!(Version::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn compares_by_number_and_not_by_text() {
        let older = Version::parse("0.0.9");
        let newer = Version::parse("0.0.10");
        assert!(newer > older);
        assert!(Version::parse("1.0.0") > Version::parse("0.99.99"));
    }
}
