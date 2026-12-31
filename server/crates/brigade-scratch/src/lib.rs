//! A folder for one test, which is gone when the test is over, also when it failed.
//!
//! It is for tests alone: a crate names it under its `dev-dependencies`, and no program links it.

use std::ops::Deref;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// A new, empty folder in the user's temporary folder. Keep it until nothing uses the folder any more: it goes with this.
#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    /// The name is there for whoever looks at the folder while the test runs. Two that have one name are two folders.
    ///
    /// # Panics
    ///
    /// When the folder cannot be made.
    #[must_use]
    #[allow(clippy::disallowed_methods)] // The one place that may ask for it.
    pub fn new(name: &str) -> Self {
        static NTH: AtomicUsize = AtomicUsize::new(0);
        let nth = NTH.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("brigade-test-{name}-{}-{nth}", std::process::id()));
        // An earlier process of this number may have been killed.
        let _ = std::fs::remove_dir_all(&folder);
        // Its owner's alone, as the server makes its own directories.
        let made = std::fs::DirBuilder::new().mode(0o700).create(&folder);
        made.unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
        Self(folder)
    }
}

impl Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A thread of the test may still end, and write a last file meanwhile.
        for _ in 0..100 {
            let _ = std::fs::remove_dir_all(&self.0);
            if !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        eprintln!("the test's folder stays: {}", self.0.display());
    }
}

#[cfg(test)]
mod tests {
    use super::Scratch;

    #[test]
    fn it_goes_with_the_test_also_when_that_fails() {
        let folder = Scratch::new("own");
        std::fs::create_dir(folder.join("in")).unwrap();
        std::fs::write(folder.join("in/file"), "x").unwrap();
        let path = folder.to_path_buf();
        let other = Scratch::new("own");
        assert_ne!(path, other.to_path_buf());
        let failed = std::panic::catch_unwind(move || {
            assert!(!folder.exists(), "this one fails on purpose");
        });
        assert!(failed.is_err());
        assert!(!path.exists() && other.exists());
    }
}
