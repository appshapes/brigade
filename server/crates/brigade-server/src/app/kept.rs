//! What the server remembers of the boards of other tools that are here, in files of its data directory: for each the prints of its
//! cards, and for all of them when each was last known to be in step.
//!
//! None of it is needed for the cards that are here to stay right, but for a card that was made and that no work item knows of yet. What is
//! being asked for is in a file of its own ([`super::asked`]). Without a print a card is held against what the team's board says that the tool
//! said last. A print says of a card whether it changed and nothing of what is on it: it is a hash with a key, which is made of the
//! server's record key and is in no file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use brigade_board::time::Instant as Moment;
use brigade_connect::Prints;
use brigade_connect::back::Went;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::asked::Asking;
use super::follower::Tried;
use crate::note::note;

/// The directory in the data directory.
const DIRECTORY: &str = "trello";

/// The file that says when each board was last in step.
const READ: &str = "read.json";

/// What is remembered of one board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// When it was looked at last.
    pub looked: Option<Moment>,
    /// When a change of it came here last.
    pub changed: Option<Moment>,
    pub prints: Prints,
    /// What went there of what was changed here.
    #[serde(default)]
    pub went: Went,
    /// The cards that can be what was asked for, by their ids: nothing was said of them yet.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub left_alone: BTreeSet<String>,
    /// The files that the tool did not give, by their ids there.
    #[serde(default)]
    pub tried: BTreeMap<String, Tried>,
}

/// The files.
pub struct Disk {
    directory: PathBuf,
    pub key: [u8; 32],
    /// What is asked for there, of all boards.
    pub asking: Asking,
    /// As the file has it.
    read: Mutex<BTreeMap<String, Moment>>,
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    whole(path).ok().flatten()
}

/// The content of a file, none where there is no such file.
///
/// # Errors
/// When it is there and cannot be read: what is in it is not known then, which is not nothing.
pub(super) fn whole<T: DeserializeOwned>(path: &Path) -> std::io::Result<Option<T>> {
    match fs::read(path) {
        Ok(text) => Ok(Some(serde_json::from_slice(&text)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes a file beside its name and moves it into place, so that one with that name is always whole.
///
/// # Errors
/// A sentence with the directory alone: the name of a file has the id of a board.
pub(super) fn write(path: &Path, content: &impl Serialize) -> Result<(), String> {
    let within = path.parent().unwrap_or(path).display();
    let failed = |error: std::io::Error| format!("a file in {within} could not be written: {error}");
    let text = serde_json::to_vec(content).map_err(|error| failed(error.into()))?;
    let beside = path.with_extension("json.new");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)
        .map_err(failed)?;
    file.write_all(&text)
        .and_then(|()| file.sync_all())
        .map_err(failed)?;
    fs::rename(&beside, path).map_err(failed)?;
    let directory = path
        .parent()
        .map_or(Ok(()), |directory| File::open(directory)?.sync_all());
    directory.map_err(failed)
}

/// Does something with a file beside the requests. That it could not be done is said in the log, and is no trouble for the cards that are
/// here.
pub async fn on_disk(does: impl FnOnce() -> Result<(), String> + Send + 'static) -> bool {
    match tokio::task::spawn_blocking(does).await {
        Ok(Ok(())) => true,
        Ok(Err(why)) => {
            note(&why);
            false
        }
        Err(_) => false,
    }
}

/// The name of a board's file: of the connection, which is a team's own, and the board there.
fn named(connection: &str, board: &str) -> String {
    let is_plain = |text: &str| text.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if is_plain(connection) && is_plain(board) {
        format!("{connection}-{board}")
    } else {
        String::new()
    }
}

impl Disk {
    /// The files in a server's data directory.
    ///
    /// # Errors
    /// A sentence, when the directory cannot be made.
    pub fn open(data: &Path, key: [u8; 32]) -> Result<Self, String> {
        let directory = data.join(DIRECTORY);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)
            .map_err(|error| format!("{} could not be created: {error}", directory.display()))?;
        let had = read(&directory.join(READ)).unwrap_or_default();
        Ok(Self {
            read: Mutex::new(had),
            asking: Asking::open(&directory),
            directory,
            key,
        })
    }

    /// Whether a server had them in its data directory before.
    pub fn is_there(data: &Path) -> bool {
        data.join(DIRECTORY).is_dir()
    }

    #[cfg(test)]
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn path(&self, connection: &str, board: &str) -> PathBuf {
        self.directory.join(format!("{}.json", named(connection, board)))
    }

    /// What is remembered of a board; nothing of one that is new, and where the file cannot be read. The cards that were made on it and that
    /// their work items do not know yet are written down twice.
    pub fn kept(&self, connection: &str, board: &str) -> Kept {
        let mut kept: Kept = read(&self.path(connection, board)).unwrap_or_default();
        for (item, making) in self.asking.made_on(connection, board) {
            kept.went.making.entry(item).or_insert(making);
        }
        // An older server writes the file without that.
        kept.went.asks |= self.asking.has_asked();
        kept
    }

    /// # Errors
    /// A sentence without a word of the board.
    pub fn keep(&self, connection: &str, board: &str, kept: &Kept) -> Result<(), String> {
        write(&self.path(connection, board), kept)
    }

    /// When a board was last known to be in step.
    pub fn read_at(&self, connection: &str, board: &str) -> Option<Moment> {
        let read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        read.get(&named(connection, board)).copied()
    }

    /// Keeps when the boards were last in step, and forgets all of every board that is not among `followed`, both by connection and
    /// board.
    ///
    /// # Errors
    /// A sentence without a word of a board.
    pub fn read_now(
        &self,
        read: &BTreeMap<(String, String), Moment>,
        followed: &BTreeSet<(String, String)>,
    ) -> Result<(), String> {
        let names: BTreeSet<String> = followed.iter().map(|(of, board)| named(of, board)).collect();
        let mut all = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        let mut then = all.clone();
        then.retain(|name, _| names.contains(name));
        then.extend(read.iter().map(|((of, board), at)| (named(of, board), *at)));
        if then != *all {
            write(&self.directory.join(READ), &then)?;
            *all = then;
        }
        drop(all);
        let files = fs::read_dir(&self.directory).into_iter().flatten().flatten();
        for file in files.map(|file| file.path()) {
            let name = file
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            let is_ours = file.extension().is_some_and(|is| is == "json") && name.contains('-');
            if is_ours && !names.contains(name) {
                let _ = fs::remove_file(&file);
            }
        }
        Ok(())
    }
}

/// Whether a board's own file says that a card was asked for there once, or cannot be read.
pub fn has_asked(directory: &Path) -> bool {
    let files = fs::read_dir(directory).into_iter().flatten().flatten();
    let mut boards = files.map(|file| file.path()).filter(|file| {
        let name = file.file_name().and_then(|name| name.to_str());
        name.is_some_and(|name| name.contains('-') && name.ends_with(".json"))
    });
    boards.any(|file| whole::<Kept>(&file).map_or(true, |kept| kept.is_some_and(|kept| kept.went.asks)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_there_after_a_start_and_goes_with_the_board() {
        let data = std::env::temp_dir().join(format!("brigade-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let disk = Disk::open(&data, [7; 32]).unwrap();
        assert_eq!(disk.kept("c1", "b1"), Kept::default());
        let at = Moment::parse("2026-12-30T10:00:00Z").unwrap();
        let kept = Kept {
            left_alone: BTreeSet::new(),
            looked: Some(at),
            changed: None,
            prints: Prints::new(),
            went: Went::default(),
            tried: BTreeMap::new(),
        };
        let of = |board: &str| ("c1".to_owned(), board.to_owned());
        disk.keep("c1", "b1", &kept).unwrap();
        disk.keep("c1", "b2", &kept).unwrap();
        disk.read_now(&[(of("b1"), at)].into(), &[of("b1"), of("b2")].into())
            .unwrap();

        let again = Disk::open(&data, [7; 32]).unwrap();
        assert_eq!(again.kept("c1", "b1"), kept);
        assert_eq!(
            (again.read_at("c1", "b1"), again.read_at("c1", "b2")),
            (Some(at), None)
        );

        fs::write(again.directory.join("ever.json"), "{}").unwrap();
        again.read_now(&BTreeMap::new(), &[of("b2")].into()).unwrap();
        assert!(again.directory.join("ever.json").exists(), "it is no board's");
        assert_eq!(
            (again.kept("c1", "b1"), again.read_at("c1", "b1")),
            (Kept::default(), None)
        );
        assert_eq!(again.kept("c1", "b2"), kept);
        fs::write(again.path("c1", "b2"), "{").unwrap();
        assert_eq!(
            again.kept("c1", "b2"),
            Kept::default(),
            "one that cannot be read is none"
        );
        fs::remove_dir_all(&data).unwrap();
        let why = again.keep("c1", "b2", &kept).unwrap_err();
        assert!(
            why.contains(DIRECTORY) && !why.contains("b2"),
            "the log has no id of a board: {why}"
        );
    }
}
