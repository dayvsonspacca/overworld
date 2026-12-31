//! New versions of Overworld: which one runs, whether a newer one was released, and installing it
//! over the running program.

mod install;
mod release;
mod version;

pub use install::{install, replace};
pub use release::{Release, latest, parse};
pub use version::Version;

/// The version this program was released as. `None` for a build made from the source, which never
/// updates itself: a newer release would replace the developer's own build.
#[must_use]
pub fn current() -> Option<Version> {
    option_env!("OVERWORLD_VERSION").and_then(Version::parse)
}

/// The name of the released archive for this system, which holds the program alone. `None` where
/// no release is made.
pub const ASSET: Option<&str> = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("overworld-x86_64-linux.tar.gz")
} else {
    None
};

/// The program's name inside the archive.
const PROGRAM: &str = "overworld";
