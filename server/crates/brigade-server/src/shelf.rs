//! Where the whole files of a store stand: a folder, or a bucket of S3 with a folder of what was asked for last.
//!
//! What comes in pieces, and what is counted of the files, is the store's and on the server's own disk in either case. Here is only what
//! came whole, under the name of its team's folder and its own. It is never written over.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, DirBuilder, File, FileTimes, OpenOptions};
use std::io::{ErrorKind, Seek as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use hyper::body::Bytes;

use crate::bucket::{Bucket, Failed};
use crate::outbound::Takes;
use crate::store::{free_at, id_in};

/// The most bytes that stay on the server's disk of the files of a bucket: those that were asked for last. One file may be longer.
const NEAR_BYTES: u64 = if cfg!(test) { 100 } else { 1 << 30 };

/// How the names of what is on its way from the bucket begin.
const ON_ITS_WAY: &str = "new-";

pub enum Shelf {
    Folder(PathBuf),
    Bucket(Box<Far>),
}

/// A bucket, and what the server has of it at hand.
pub struct Far {
    pub bucket: Bucket,
    /// The files that were asked for last.
    near: PathBuf,
    /// Held while one more is put there, and what is too much is taken away.
    room: Mutex<()>,
    next: AtomicU64,
    /// How many bytes are on their way from the bucket, or are to be.
    on_its_way: AtomicU64,
    /// What each team has there, with its size. This server alone changes it, so it is listed once.
    there: Mutex<HashMap<String, Sizes>>,
}

/// The names of a team's files, and how many bytes each has.
pub type Sizes = BTreeMap<String, u64>;

pub fn make_directory(path: &Path) -> std::io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

pub fn sync_directory(path: &Path) -> std::io::Result<()> {
    File::open(path)?.sync_all()
}

/// Writes a small file beside its name and moves it into place, so that one with that name is always whole.
pub fn write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let beside = path.with_extension("new");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&beside)?;
    file.write_all(content)?;
    file.sync_all()?;
    fs::rename(&beside, path)?;
    path.parent().map_or(Ok(()), sync_directory)
}

fn is_none<T>(found: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match found {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl From<Failed> for std::io::Error {
    fn from(failed: Failed) -> Self {
        let kind = match &failed {
            Failed::NotThere => ErrorKind::NotFound,
            Failed::IsThere => ErrorKind::AlreadyExists,
            Failed::NotAllowed(_) => ErrorKind::PermissionDenied,
            Failed::Other(_) => ErrorKind::Other,
        };
        Self::new(kind, failed.to_string())
    }
}

/// The files of a folder that have the name of one, with their sizes; none for a folder that is not there.
pub fn sizes_in(folder: &Path) -> std::io::Result<Sizes> {
    let mut sizes = Sizes::new();
    for one in is_none(fs::read_dir(folder))?.into_iter().flatten() {
        let one = one?;
        let (name, about) = (one.file_name().to_string_lossy().into_owned(), one.metadata()?);
        if about.is_file() && id_in(&name).is_some() {
            sizes.insert(name, about.len());
        }
    }
    Ok(sizes)
}

/// Writes what comes to a file, on a thread that may wait.
struct To(File);

impl Takes for To {
    type Refused = std::io::Error;

    // The bucket's own runtime does nothing but this.
    async fn takes(&mut self, bytes: Bytes) -> std::io::Result<()> {
        self.0.write_all(&bytes)
    }
}

impl Shelf {
    /// A bucket, with what is at hand of it under `state`.
    pub fn far(bucket: Bucket, state: &Path) -> Self {
        Self::Bucket(Box::new(Far {
            bucket,
            near: state.join("near"),
            room: Mutex::default(),
            next: AtomicU64::default(),
            on_its_way: AtomicU64::default(),
            there: Mutex::default(),
        }))
    }

    /// Called once by the one server that uses it, before it asks for a file. Nothing is at hand then: what was may be deleted since.
    ///
    /// # Errors
    /// When its folder cannot be made.
    pub fn ready(&self) -> std::io::Result<()> {
        let Self::Bucket(far) = self else {
            return Ok(());
        };
        is_none(fs::remove_dir_all(&far.near))?;
        make_directory(&far.near)
    }

    /// Where it is, as the operator writes it.
    pub fn says(&self) -> String {
        match self {
            Self::Folder(root) => root.display().to_string(),
            Self::Bucket(far) => far.bucket.address.to_string(),
        }
    }

    /// A small text beside the files of all teams, or none.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn text(&self, name: &str) -> std::io::Result<Option<String>> {
        is_none(match self {
            Self::Folder(root) => fs::read_to_string(root.join(name)),
            Self::Bucket(far) => far.bucket.text(name).map_err(std::io::Error::from),
        })
    }

    /// [`Self::text`] for a start that can do without a bucket's answer: asked once, and waited for shortly.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn text_soon(&self, name: &str) -> std::io::Result<Option<String>> {
        match self {
            Self::Folder(_) => self.text(name),
            Self::Bucket(far) => is_none(far.bucket.text_soon(name).map_err(std::io::Error::from)),
        }
    }

    /// # Errors
    /// When it cannot be written.
    pub fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        match self {
            Self::Folder(root) => write(&root.join(name), text.as_bytes()),
            Self::Bucket(far) => Ok(far.bucket.write(name, text)?),
        }
    }

    /// Whether the disk of `folder`, which is the store's own, has room for so many bytes. What is at hand of a bucket gives way to them.
    ///
    /// # Errors
    /// When that cannot be told.
    pub fn has_room(&self, folder: &Path, more: u64) -> std::io::Result<bool> {
        match self {
            Self::Folder(_) => Ok(free_at(folder)? >= more),
            Self::Bucket(far) => far.make_room(more, u64::MAX),
        }
    }

    /// The names of the teams' folders.
    ///
    /// # Errors
    /// When they cannot be read.
    pub fn teams(&self) -> std::io::Result<Vec<String>> {
        match self {
            Self::Folder(root) => {
                let all = is_none(fs::read_dir(root))?.into_iter().flatten().flatten();
                let folders = all.filter(|one| one.path().is_dir());
                Ok(folders
                    .map(|one| one.file_name().to_string_lossy().into_owned())
                    .collect())
            }
            Self::Bucket(far) => {
                let all = far.bucket.list("", true)?;
                let folders = all.iter().filter_map(|one| one.name.strip_suffix('/'));
                Ok(folders.map(str::to_owned).collect())
            }
        }
    }

    /// The files of a team.
    ///
    /// # Errors
    /// When they cannot be read.
    pub fn sizes(&self, team: &str) -> std::io::Result<Sizes> {
        match self {
            Self::Folder(root) => sizes_in(&root.join(team)),
            Self::Bucket(far) => far.sizes(team, Clone::clone),
        }
    }

    /// # Errors
    /// When that cannot be told.
    pub fn has(&self, team: &str, name: &str) -> std::io::Result<bool> {
        match self {
            Self::Folder(root) => Ok(root.join(team).join(name).is_file()),
            Self::Bucket(far) => far.sizes(team, |sizes| sizes.contains_key(name)),
        }
    }

    /// A file, for reading.
    ///
    /// # Errors
    /// `NotFound` when it is not here, or that it cannot be read.
    pub fn open(&self, team: &str, name: &str) -> std::io::Result<File> {
        match self {
            Self::Folder(root) => File::open(root.join(team).join(name)),
            Self::Bucket(far) => far.open(team, name),
        }
    }

    /// Takes the whole file that is at `from`, of which nothing is left there. Its bytes are on the disk, and `print` is theirs. Says whether
    /// it is there now: not when something else has its name.
    ///
    /// # Errors
    /// When it cannot be kept; then it is still at `from`.
    pub fn keep(&self, team: &str, name: &str, from: &Path, print: &str) -> std::io::Result<bool> {
        match self {
            Self::Folder(root) => {
                let folder = root.join(team);
                fs::rename(from, folder.join(name))?;
                sync_directory(&folder)?;
                Ok(true)
            }
            Self::Bucket(far) => far.keep(team, name, from, print),
        }
    }

    /// Deletes a file; one that is not here is none.
    ///
    /// # Errors
    /// When it cannot be deleted.
    pub fn delete(&self, team: &str, name: &str) -> std::io::Result<()> {
        match self {
            Self::Folder(root) => is_none(fs::remove_file(root.join(team).join(name))).map(|_| ()),
            Self::Bucket(far) => far.delete(team, name),
        }
    }

    /// Deletes everything of a team.
    ///
    /// # Errors
    /// When not all of it could be deleted.
    pub fn remove(&self, team: &str) -> std::io::Result<()> {
        match self {
            Self::Folder(root) => is_none(fs::remove_dir_all(root.join(team))).map(|_| ()),
            Self::Bucket(far) => {
                // Its name goes last: a run that broke off finds the rest again.
                let mut all = far.bucket.list(&format!("{team}/"), false)?;
                all.sort_by_key(|one| one.name.ends_with("/team"));
                for one in all {
                    far.forget(&one.name.replace('/', "-"))?;
                    far.gone(far.bucket.delete(&one.name)?);
                }
                far.held().remove(team);
                Ok(())
            }
        }
    }

    /// Lets go of what is at hand of files that are elsewhere.
    pub fn clear(&self) {
        let Self::Bucket(far) = self else { return };
        for (path, _, _) in far.at_hand() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Counts a file's bytes for as long as it is on its way.
struct Coming<'a>(&'a AtomicU64, u64);

impl<'a> Coming<'a> {
    fn of(all: &'a AtomicU64, size: u64) -> Self {
        all.fetch_add(size, Ordering::SeqCst);
        Self(all, size)
    }
}

impl Drop for Coming<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(self.1, Ordering::SeqCst);
    }
}

impl Far {
    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<String, Sizes>> {
        self.there.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sizes<T>(&self, team: &str, of: impl FnOnce(&Sizes) -> T) -> std::io::Result<T> {
        if let Some(sizes) = self.held().get(team) {
            return Ok(of(sizes));
        }
        // The list is asked for with nothing held, so that one team does not wait for another's.
        let within = format!("{team}/");
        let all = self.bucket.list(&within, false)?;
        let listed: Sizes = all
            .into_iter()
            .filter_map(|one| Some((one.name.strip_prefix(&within)?.to_owned(), one.size)))
            .filter(|(name, _)| id_in(name).is_some())
            .collect();
        let mut there = self.held();
        Ok(of(there.entry(team.to_owned()).or_insert(listed)))
    }

    /// Every file at hand, with its size and when it was asked for last.
    fn at_hand(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        let all = fs::read_dir(&self.near).into_iter().flatten().flatten();
        all.filter(|one| !one.file_name().to_string_lossy().starts_with(ON_ITS_WAY))
            .filter_map(|one| {
                let about = one.metadata().ok()?;
                Some((one.path(), about.len(), about.modified().ok()?))
            })
            .collect()
    }

    /// Lets go of what was asked for first until no more than `most` bytes are at hand and the disk has room for `more`. Says whether it has.
    fn make_room(&self, more: u64, most: u64) -> std::io::Result<bool> {
        let _held = self.room.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.at_hand();
        all.sort_by_key(|(_, _, at)| *at);
        let mut sum = all.iter().map(|(_, size, _)| size).sum::<u64>();
        for (path, size, _) in all {
            if sum <= most && free_at(&self.near)? >= more {
                return Ok(true);
            }
            // A night, or a deletion, can have been here first.
            is_none(fs::remove_file(path))?;
            sum -= size;
        }
        Ok(free_at(&self.near)? >= more)
    }

    fn forget(&self, near: &str) -> std::io::Result<()> {
        is_none(fs::remove_file(self.near.join(near))).map(|_| ())
    }

    fn open(&self, team: &str, name: &str) -> std::io::Result<File> {
        let not_there = || std::io::Error::new(ErrorKind::NotFound, "no such file");
        let size = self.sizes(team, |sizes| sizes.get(name).copied())?;
        let size = size.ok_or_else(not_there)?;
        let near = format!("{team}-{name}");
        if let Some(file) = is_none(File::open(self.near.join(&near)))? {
            let _ = file.set_times(FileTimes::new().set_modified(SystemTime::now()));
            return Ok(file);
        }
        let _coming = Coming::of(&self.on_its_way, size);
        // What is given out and has no name any more is on the disk as well until the last who reads it is done, and is counted by the
        // disk alone.
        let all_coming = self.on_its_way.load(Ordering::SeqCst);
        if !self.make_room(all_coming, NEAR_BYTES.saturating_sub(size))? {
            return Err(std::io::Error::other(
                "the disk has no room for a file on its way from S3",
            ));
        }
        let next = self.next.fetch_add(1, Ordering::SeqCst);
        let path = self.near.join(format!("{ON_ITS_WAY}{next}"));
        let options = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        let mut to = To(options?);
        let fetched = self.bucket.fetch(&format!("{team}/{name}"), size, &mut to);
        let long = to.0.metadata().map_or(0, |about| about.len());
        let whole = match fetched {
            Ok(()) if long == size => Ok(()),
            Ok(()) => Err(std::io::Error::other("a file did not come whole from S3")),
            Err(failed) => Err(failed.into()),
        };
        // It is open, so that it can be read whatever becomes of its name.
        let done = whole.and_then(|()| fs::rename(&path, self.near.join(&near)));
        match done {
            Ok(()) => {
                // Deleted while it came: then it does not stay at hand.
                if !self.sizes(team, |sizes| sizes.contains_key(name))? {
                    self.forget(&near)?;
                    return Err(not_there());
                }
                to.0.rewind()?;
                Ok(to.0)
            }
            Err(error) => {
                let _ = fs::remove_file(&path);
                Err(error)
            }
        }
    }

    fn keep(&self, team: &str, name: &str, from: &Path, print: &str) -> std::io::Result<bool> {
        let file = Arc::new(File::open(from)?);
        let size = file.metadata()?.len();
        let digits = print.strip_prefix("sha256:").unwrap_or(print);
        let is_new = match self.bucket.put(&format!("{team}/{name}"), &file, size, digits) {
            Ok(()) => true,
            // Also when S3 took it and its answer was lost.
            Err(Failed::IsThere) => false,
            Err(failed) => return Err(failed.into()),
        };
        if is_new {
            self.sizes(team, |_| ())?;
            self.held()
                .entry(team.to_owned())
                .or_default()
                .insert(name.to_owned(), size);
            // The bucket has it: whether it is at hand too decides nothing.
            let is_near = self.make_room(0, NEAR_BYTES.saturating_sub(size));
            if !is_near.is_ok_and(|is_near| is_near)
                || fs::rename(from, self.near.join(format!("{team}-{name}"))).is_err()
            {
                is_none(fs::remove_file(from))?;
            }
            return Ok(true);
        }
        // What is there is known from the bucket alone.
        self.held().remove(team);
        let is_it = self.sizes(team, |sizes| sizes.get(name) == Some(&size))?
            && crate::store::facts(&self.open(team, name)?)?.print == print;
        fs::remove_file(from)?;
        Ok(is_it)
    }

    fn delete(&self, team: &str, name: &str) -> std::io::Result<()> {
        let is_gone = self.bucket.delete(&format!("{team}/{name}"))?;
        self.gone(is_gone);
        if let Some(sizes) = self.held().get_mut(team) {
            sizes.remove(name);
        }
        self.forget(&format!("{team}-{name}"))
    }

    fn gone(&self, is_gone: bool) {
        if !is_gone {
            crate::note::note(&format!(
                "a file was deleted in {}, and the bucket keeps its bytes: the machine's role may not delete a version \
                 (s3:DeleteObjectVersion)",
                self.bucket.address
            ));
        }
    }
}
