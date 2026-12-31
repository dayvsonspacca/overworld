//! Pasted images, which arrive without a file. The agent reads images from disk.

use std::io;
use std::path::PathBuf;

use rune::dirs::AppDirs;

pub struct Pastes {
    folder: PathBuf,
    saved: usize,
}

impl Pastes {
    #[must_use]
    pub fn open(app_id: &str) -> Option<Self> {
        Some(Self::at(AppDirs::new(app_id)?.cache().join("pasted")))
    }

    /// Empties the folder: no draft or turn outlives the app, so nothing needs the old images.
    fn at(folder: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&folder);
        Self { folder, saved: 0 }
    }

    pub fn save(&mut self, png: &[u8]) -> io::Result<PathBuf> {
        std::fs::create_dir_all(&self.folder)?;
        let path = self.folder.join(format!("Pasted image {}.png", self.saved + 1));
        std::fs::write(&path, png)?;
        self.saved += 1;
        Ok(path)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::*;

    pub fn pastes(folder: &tempfile::TempDir) -> Pastes {
        Pastes::at(folder.path().join("pasted"))
    }

    #[test]
    fn images_last_until_the_app_opens_again() {
        let folder = tempfile::tempdir().unwrap();
        let mut first = pastes(&folder);
        let (one, two) = (first.save(b"one").unwrap(), first.save(b"two").unwrap());
        assert_eq!(std::fs::read(&one).unwrap(), b"one");
        assert_eq!(std::fs::read(&two).unwrap(), b"two");
        pastes(&folder);
        assert!(!one.exists() && !two.exists());
    }
}
