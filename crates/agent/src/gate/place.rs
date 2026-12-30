//! Paths as the agent writes them, turned into something that can be compared.

use std::fs;
use std::path::{Path, PathBuf};

/// More links than this in a path only happen in a loop.
const MAX_LINKS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum System {
    Unix,
    Windows,
}

/// The computer the paths belong to.
pub(super) struct Machine {
    pub(super) system: System,
    pub(super) home: String,
    pub(super) temp: Vec<String>,
    /// Whether to look at the files. Off for the rules of another system.
    on_disk: bool,
}

/// An absolute path without `.` or `..`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// `/`, `C:/` or, for what is in the network, `//`.
    root: String,
    parts: Vec<String>,
}

impl Machine {
    pub(super) fn current() -> Self {
        let (system, home) = if cfg!(windows) {
            (System::Windows, "USERPROFILE")
        } else {
            (System::Unix, "HOME")
        };
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let mut temp = vec![text(&std::env::temp_dir())];
        if system == System::Unix {
            temp.extend(["/tmp".into(), "/var/tmp".into()]);
        }
        Self {
            system,
            home: std::env::var_os(home).map_or_else(String::new, |home| text(home.as_ref())),
            temp,
            on_disk: true,
        }
    }

    #[cfg(test)]
    pub(super) fn pretend(system: System, home: &str, temp: &[&str]) -> Self {
        Self {
            system,
            home: home.into(),
            temp: temp.iter().map(|path| (*path).into()).collect(),
            on_disk: false,
        }
    }

    pub(super) fn root(&self) -> Place {
        let root = match self.system {
            System::Unix => "/",
            System::Windows => "C:/",
        };
        Place {
            root: root.into(),
            parts: Vec::new(),
        }
    }

    /// Where `path` leads when used inside `base`, following links. It may not exist yet.
    pub(super) fn place(&self, path: &str, base: &Place) -> Place {
        let path = self.normal(&self.expand_home(path), base);
        let (root, rest) = self.split_root(&path);
        let mut place = if root.is_empty() {
            base.clone()
        } else {
            Place {
                root: root.into(),
                parts: Vec::new(),
            }
        };

        let mut pending: Vec<String> = parts(rest).rev().map(str::to_owned).collect();
        let mut links = 0;
        while let Some(part) = pending.pop() {
            match part.as_str() {
                "." => continue,
                ".." => {
                    place.parts.pop();
                    continue;
                }
                _ => place.parts.push(part),
            }
            if !self.on_disk || links == MAX_LINKS {
                continue;
            }
            if let Ok(target) = fs::read_link(place.path()) {
                links += 1;
                place.parts.pop();
                let target = self.normal(&target.to_string_lossy(), base);
                let (root, rest) = self.split_root(&target);
                if !root.is_empty() {
                    place.root = root.into();
                    place.parts.clear();
                }
                pending.extend(parts(rest).rev().map(str::to_owned));
            }
        }
        if cfg!(windows) && self.on_disk && place.parts.iter().any(|part| part.contains('~')) {
            return self.long_name(place);
        }
        place
    }

    /// The file or link itself, and not where a link leads. For what removes or renames.
    pub(super) fn entry(&self, path: &str, base: &Place) -> Place {
        let start = path.rfind(self.separators()).map_or(0, |at| at + 1);
        let (folder, name) = path.split_at(start);
        let named = !matches!(name, "" | "." | "..") && self.expand_home(path) != self.home;
        if !named {
            return self.place(path, base);
        }
        let folder = if folder.is_empty() { "." } else { folder };
        self.place(folder, base).join(name)
    }

    /// Undoes the short names of Windows, such as `C:\Users\DAYVSO~1`.
    fn long_name(&self, place: Place) -> Place {
        for known in (0..=place.parts.len()).rev() {
            let (existing, missing) = place.parts.split_at(known);
            let existing = Place {
                root: place.root.clone(),
                parts: existing.to_vec(),
            };
            if let Ok(found) = existing.path().canonicalize() {
                let found = self.normal(&found.to_string_lossy(), &place);
                let (root, rest) = self.split_root(&found);
                let missing = missing.iter().map(String::as_str);
                return Place {
                    root: root.into(),
                    parts: parts(rest).chain(missing).map(str::to_owned).collect(),
                };
            }
        }
        place
    }

    fn expand_home(&self, path: &str) -> String {
        let names: &[&str] = match self.system {
            System::Unix => &["~", "$HOME", "${HOME}"],
            System::Windows => &["~", "$HOME", "${HOME}", "%USERPROFILE%"],
        };
        for name in names {
            if let Some(rest) = path.strip_prefix(name)
                && (rest.is_empty() || rest.starts_with(self.separators()))
            {
                return format!("{}{rest}", self.home);
            }
        }
        path.into()
    }

    pub(super) fn separators(&self) -> &'static [char] {
        match self.system {
            System::Unix => &['/'],
            System::Windows => &['/', '\\'],
        }
    }

    /// One spelling for the many that Windows accepts. Nothing to do on Unix.
    fn normal(&self, path: &str, base: &Place) -> String {
        if self.system == System::Unix {
            return path.into();
        }
        let path = path.replace('\\', "/");
        let path = match path.strip_prefix("//?/").or(path.strip_prefix("//./")) {
            Some(rest) => match rest.strip_prefix("UNC/") {
                Some(share) => format!("//{share}"),
                None => rest.into(),
            },
            None => path,
        };
        if path.starts_with("//") {
            return path;
        }
        let Some(rest) = path.strip_prefix('/') else {
            // `C:` alone and `C:a` are used as if they were at the root of the drive.
            return match path.as_bytes() {
                [drive, b':', after @ ..]
                    if drive.is_ascii_alphabetic() && !after.starts_with(b"/") =>
                {
                    format!("{}:/{}", char::from(*drive), &path[2..])
                }
                _ => path,
            };
        };
        // Git Bash writes `/c/Users` and mounts the temporary folder at `/tmp`.
        let rest = rest.strip_prefix("cygdrive/").unwrap_or(rest);
        let (first, after) = rest.split_once('/').unwrap_or((rest, ""));
        if let [drive] = first.as_bytes()
            && drive.is_ascii_alphabetic()
        {
            return format!("{first}:/{after}");
        }
        if first == "tmp"
            && let Some(temp) = self.temp.first()
        {
            return format!("{}/{after}", temp.replace('\\', "/"));
        }
        format!("{}{path}", base.root.trim_end_matches('/'))
    }

    /// The root is empty in a relative path.
    fn split_root<'a>(&self, path: &'a str) -> (&'a str, &'a str) {
        let length = match (self.system, path.as_bytes()) {
            (System::Windows, [_, b':', b'/', ..]) => 3,
            (System::Windows, [b'/', b'/', ..]) => 2,
            (System::Unix, [b'/', ..]) => 1,
            _ => 0,
        };
        path.split_at(length)
    }

    /// What is left of `place` after `folder`, or `None` when it is somewhere else.
    pub(super) fn inside(&self, place: &Place, folder: &Place) -> Option<String> {
        let mut rest = place.parts.iter();
        let same = self.same(&place.root, &folder.root)
            && folder
                .parts
                .iter()
                .all(|part| rest.next().is_some_and(|other| self.same(part, other)));
        same.then(|| rest.map(String::as_str).collect::<Vec<_>>().join("/"))
    }

    pub(super) fn same(&self, one: &str, other: &str) -> bool {
        match self.system {
            System::Unix => one == other,
            System::Windows => one == other || one.to_lowercase() == other.to_lowercase(),
        }
    }

    /// As the system writes it.
    pub(super) fn show(&self, place: &Place) -> String {
        match self.system {
            System::Unix => place.text(),
            System::Windows => place.text().replace('/', "\\"),
        }
    }

    /// The branch checked out in the repository around `place`.
    pub(super) fn branch(&self, place: &Place) -> Option<String> {
        if !self.on_disk {
            return None;
        }
        let dot_git = place
            .path()
            .ancestors()
            .map(|folder| folder.join(".git"))
            .find(|path| path.exists())?;
        // A file in worktrees, which says where the folder is.
        let folder = match fs::read_to_string(&dot_git) {
            Ok(text) => dot_git
                .parent()?
                .join(text.trim().strip_prefix("gitdir:")?.trim()),
            Err(_) => dot_git,
        };
        let head = fs::read_to_string(folder.join("HEAD")).ok()?;
        Some(head.trim().strip_prefix("ref: refs/heads/")?.to_owned())
    }
}

impl Place {
    pub(super) fn join(&self, relative: &str) -> Self {
        let mut joined = self.clone();
        joined.parts.extend(parts(relative).map(str::to_owned));
        joined
    }

    fn text(&self) -> String {
        format!("{}{}", self.root, self.parts.join("/"))
    }

    fn path(&self) -> PathBuf {
        self.text().into()
    }
}

fn parts(path: &str) -> impl DoubleEndedIterator<Item = &str> {
    path.split('/').filter(|part| !part.is_empty())
}
