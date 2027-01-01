//! Has the disk hold what was written.
//!
//! Every sync of the server goes through here, and `clippy.toml` refuses one that does not. What the two functions ask for is
//! [`File::sync_all`] and [`File::sync_data`], but for one case: a debug build on macOS. There both of those have the drive empty its
//! whole queue, everybody's writes included, so the server's tests and whatever else runs on the machine wait for each other. A debug
//! build asks for macOS's plain `fsync` instead, which hands the data to the drive and does not wait until the drive has it for good. What
//! that gives up matters when the power goes, and not when a process ends. Nothing that ships is a debug build (ADR 0146).
#![allow(clippy::disallowed_methods)]

use std::fs::File;
use std::io::Result;

/// Whether this build waits until the drive has for good what it was given.
pub const WAITS_FOR_THE_DRIVE: bool = !cfg!(all(target_os = "macos", debug_assertions));

/// Has the disk hold a file, or what a directory lists.
///
/// # Errors
/// When the disk does not take it. What it holds is not known then, and a later call would not say.
pub fn sync_all(file: &File) -> Result<()> {
    if WAITS_FOR_THE_DRIVE {
        file.sync_all()
    } else {
        handed_over(file)
    }
}

/// The same of what a file has in it alone, and not of its times.
///
/// # Errors
/// As [`sync_all`].
pub fn sync_data(file: &File) -> Result<()> {
    if WAITS_FOR_THE_DRIVE {
        file.sync_data()
    } else {
        handed_over(file)
    }
}

/// The plain `fsync`, asked again when a signal came between, as the standard library does it.
fn handed_over(file: &File) -> Result<()> {
    loop {
        match nix::unistd::fsync(file) {
            Err(nix::errno::Errno::EINTR) => {}
            other => return other.map_err(Into::into),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use brigade_scratch::Scratch;

    use super::*;

    /// What ships asks for the full sync of a file and of a directory, which a debug build on macOS does nowhere else.
    #[test]
    fn the_disk_takes_a_file_and_a_directory_both_ways() {
        let scratch = Scratch::new("log-disk");
        let path = scratch.join("file");
        let mut file = File::create(&path).unwrap();
        file.write_all(b"held").unwrap();
        let directory = File::open(&*scratch).unwrap();
        for one in [&file, &directory] {
            one.sync_all().unwrap();
            handed_over(one).unwrap();
            sync_all(one).unwrap();
        }
        file.sync_data().unwrap();
        sync_data(&file).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"held");
    }
}
