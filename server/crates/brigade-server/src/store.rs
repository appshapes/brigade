//! The bytes of the files on a team's work items: a folder for each team, one file for each, and what the server remembers of
//! those that no work item names.
//!
//! What the board says of a file is anyone's text ([`brigade_board::files`]). What is here is not: a file came whole, with the
//! print that it was announced with, and what kind it is was read from its bytes. Its bytes never change.
//!
//! - It comes in pieces. The next one goes where the file ends, so an upload that broke off goes on, also after a restart, and
//!   a piece that is sent twice is there once.
//! - One that no work item names goes after [`KEPT_NIGHTS`] nights: one that was taken away, one that nobody put on a work
//!   item, and one that an older copy of the board does not know. The nights are counted and not the time, so that a clock that
//!   is wrong for an hour deletes nothing.
//! - The folder has a mark, and the data directory the same one. A server whose folder is another, or a disk that is not
//!   there, does not start: it would otherwise begin an empty one, and lose every file from sight.
//! - The whole files can stand in a bucket of S3 instead ([`crate::shelf`]). The folder then has what comes and what is counted, and the
//!   mark is in the bucket.
//! - What is counted of the files is beside them and not in the data directory, which can be put back from a copy that knows
//!   nothing of what was done since.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::change::valid_id;
use brigade_board::files::{FileFields, valid_print};
use brigade_core::hash::{sha256_hex, sha256_hex_of};
use brigade_core::{Error, Timestamp, picture};
use brigade_log::disk;
use nix::sys::statvfs::statvfs;
use ring::digest::{Context, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::app::filed::OF_A_TEAM;
use crate::bucket::{Address, Bucket, Failed};
use crate::shelf::{Shelf, Sizes, make_directory, sizes_in, sync_directory, write};

/// The longest piece of a file, in bytes.
pub const MAX_PIECE: usize = 512 << 10;

/// The longest small version of a picture.
pub const MAX_SMALL: u64 = 200 << 10;

/// The longest text that opens in place.
pub const MAX_TEXT: u64 = 512 << 10;

/// The night in which a file goes that no work item names, by their count. The first can come right after it was let go of, so
/// before the 31st are 30 days at least.
const KEPT_NIGHTS: u32 = 31;

/// How long lies between two nights at least, in seconds.
const NIGHT_SECONDS: i64 = 24 * 60 * 60;

/// How long the pieces of a file are kept that none came after.
const UNFINISHED: Duration = Duration::from_secs(2 * 24 * 60 * 60);

const HOUR_SECONDS: i64 = 60 * 60;

/// What a disk keeps free at least: this, or a tenth of it where that is less. A full disk ends the server.
const FREE_BYTES: u64 = 2 << 30;

/// The files' folder in the data directory, and what is noted there of the folder.
const FILES: &str = "files";

/// The folder in the data directory for what comes and what is counted, when the whole files are in a bucket.
const STATE: &str = "file-state";
const PLACE: &str = "file-place.json";

/// In the folder: its mark, which data directory it belongs to, when the last night was, and what a server holds that uses it.
const MARK: &str = "mark";
const WHOSE: &str = "server";
const NIGHT: &str = "night";
const LOCK: &str = "lock";

/// Where a file's pieces come together, in its team's folder.
const COMING: &str = "coming";

/// How many files somebody can add in an hour, however small they are.
const FILES_AN_HOUR: u64 = 4000;

/// In a team's folder: whose files they are, and how many nights each had no work item.
const TEAM: &str = "team";
const NIGHTS: &str = "nights.json";

/// In a team's folder: which files the server lacked when the team moved here, without those that have come since.
const LACKED: &str = "lacked.json";

/// How many bytes of a file are read at once.
const READ_BYTES: usize = 128 << 10;

/// What the operator set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub at: At,
    /// The most bytes of a file, of a team's files, and of those that somebody adds in an hour.
    pub most: Most,
}

/// Where the files are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum At {
    /// The folder in the data directory.
    #[default]
    Data,
    /// Another folder.
    Folder(PathBuf),
    Bucket(Address),
}

impl At {
    /// Its name in the note of the places that were left: a data directory that moves takes the folder in it along.
    fn noted(&self, data: &Path) -> String {
        match self {
            Self::Bucket(address) => address.to_string(),
            Self::Folder(folder) if *folder != data.join(FILES) => folder.display().to_string(),
            _ => FILES.to_owned(),
        }
    }

    /// The folder of the server's own disk that a server on `data` uses for them.
    fn root(&self, data: &Path) -> PathBuf {
        match self {
            Self::Data => data.join(FILES),
            Self::Folder(folder) => folder.clone(),
            Self::Bucket(_) => data.join(STATE),
        }
    }

    /// As the operator writes it.
    pub fn says(&self, data: &Path) -> String {
        match self {
            Self::Bucket(address) => address.to_string(),
            at => at.root(data).display().to_string(),
        }
    }

    fn shelf(&self, data: &Path) -> Result<Shelf, String> {
        let root = self.root(data);
        match self {
            Self::Bucket(address) => {
                let noted = read::<Place>(&data.join(PLACE));
                let noted = noted.filter(|noted| noted.bucket.as_ref() == Some(&address.to_string()));
                let known = noted.and_then(|noted| noted.region);
                Bucket::at(address.clone(), known).map(|bucket| Shelf::far(bucket, &root))
            }
            _ => Ok(Shelf::Folder(root)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Most {
    pub file: u64,
    pub team: u64,
    pub hour: u64,
}

impl Most {
    pub const DEFAULT: Self = Self {
        file: 25_000_000,
        team: 5_000_000_000,
        hour: 250_000_000,
    };
}

/// Who sends a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sender<'a> {
    /// Somebody, by their account, and the file's print as they gave it.
    Account(&'a str, &'a str),
    /// An owner of the team, by the same two: what they bring of [`Store::exempt`]'s list is no bytes of their hour.
    Owner(&'a str, &'a str),
    /// The server itself, which fetches it from another tool: nobody's bytes of an hour, and what its print is it reads itself.
    Server,
}

/// A piece of a file, and what the whole of it was announced as.
#[derive(Clone, Debug)]
pub struct Piece<'a> {
    pub team_ref: &'a str,
    pub by: Sender<'a>,
    /// The upload's own name: a UUID that whoever sends it made, or what the file is in the other tool.
    pub upload: &'a str,
    /// The id under which the board names the file already, when it is one that this server lacks. The caller has held `by` to what
    /// the board says of it.
    pub named: Option<&'a str>,
    /// Whether it is the small version of a picture and not the picture.
    pub is_small: bool,
    pub size: u64,
    /// Where it begins.
    pub at: u64,
    pub bytes: &'a [u8],
}

/// How far a file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Came {
    /// This much of it is here.
    Far(u64),
    /// All of it, and what it is.
    Whole(FileFields),
}

/// What the data directory says of the files' folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    mark: String,
    /// The folder, where it is not the one in the data directory: a copy of the directory has its own of those.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<PathBuf>,
    /// The bucket, where it is one: `s3://<bucket>/<prefix>`. A server that knows of none finds no folder with the mark, and does not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bucket: Option<String>,
    /// The bucket's region, so that a server can start while S3 says nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    region: Option<String>,
    /// What the bucket has of the last start on it, by this server: a copy that is older than that has another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    /// Whether a file was ever kept there. Before that, nothing can be lost from sight.
    is_used: bool,
    /// The places that the files were moved away from. They still have the mark, and what was there then.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    left: BTreeSet<String>,
}

impl Place {
    fn of(at: &At, shelf: &Shelf, mark: String, is_used: bool, left: BTreeSet<String>) -> Self {
        Self {
            mark,
            region: match shelf {
                Shelf::Bucket(far) => Some(far.bucket.region().to_owned()),
                Shelf::Folder(_) => None,
            },
            start: None,
            left,
            folder: match at {
                At::Folder(folder) => Some(folder.clone()),
                _ => None,
            },
            bucket: match at {
                At::Bucket(address) => Some(address.to_string()),
                _ => None,
            },
            is_used,
        }
    }

    fn at(&self) -> Result<At, String> {
        match (&self.bucket, &self.folder) {
            (Some(bucket), _) => Address::read(bucket).map(At::Bucket),
            (None, Some(folder)) => Ok(At::Folder(folder.clone())),
            (None, None) => Ok(At::Data),
        }
    }
}

/// What the server read of a file's bytes as it came.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    size: u64,
    kind: String,
    pub print: String,
    wide: u32,
    high: u32,
}

/// A team's files.
struct Team {
    shelf: Arc<Shelf>,
    /// The name of its folder, which is `folder` on this disk.
    name: String,
    folder: PathBuf,
    /// How many nights each had no work item, for those that had none in the last one.
    nights: BTreeMap<String, u32>,
    /// What those are that came or were asked for since the last night.
    known: HashMap<String, Facts>,
    /// How many bytes all of them have.
    bytes: u64,
    /// Those that are coming, by their name in the folder, as they were announced.
    coming: HashMap<String, (u64, String)>,
}

/// Whose files came when, and how many bytes they were announced with.
type Added = HashMap<String, Vec<(Timestamp, u64)>>;

/// What the server knows of the files that somebody says are gone for good.
#[derive(Debug, PartialEq, Eq)]
pub struct Marked {
    pub not_here: BTreeSet<String>,
    /// Those of them of which it cannot tell so far.
    pub waits: BTreeSet<String>,
}

pub struct Store {
    /// What comes and what is counted; with a folder, the whole files too.
    root: PathBuf,
    shelf: Arc<Shelf>,
    /// What the shelf has of the server that uses it: its data directory, its machine and this start.
    whose: String,
    /// Whether the shelf has that yet: not while S3 is away.
    is_told: AtomicBool,
    /// Held as long as the server uses the folder.
    _lock: Held,
    place_at: PathBuf,
    place: Place,
    is_used: AtomicBool,
    pub most: Most,
    teams: Mutex<HashMap<String, Arc<Mutex<Team>>>>,
    added: Mutex<Added>,
    /// How much is done at once with the files of each team.
    turns: Mutex<HashMap<String, Arc<Semaphore>>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A sentence for the log. It has the folder's path, and nothing of a file's.
fn failed(error: &std::io::Error) -> Error {
    crate::note::note(&format!(
        "a file of a work item could not be kept or read: {error}"
    ));
    Error::unavailable("The server cannot keep or read files at the moment.")
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// A lock that ends with this. It is let go by name: a process that is being started has a copy of every open file until
/// it runs its own program, and a lock that is only closed lasts as long as the last copy.
struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Two servers on one folder would each delete what the other's work items have.
fn lock(root: &Path) -> Result<Held, String> {
    let failed = |error: std::io::Error| format!("{} could not be used for files: {error}", root.display());
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(root.join(LOCK));
    let file = file.map_err(failed)?;
    match file.try_lock() {
        Ok(()) => Ok(Held(file)),
        Err(TryLockError::WouldBlock) => Err(format!(
            "another server keeps its files in {}: each server has a folder of its own",
            root.display()
        )),
        Err(TryLockError::Error(error)) => Err(failed(error)),
    }
}

/// The name of a team's folder: its reference can be any text.
fn named(team_ref: &str) -> String {
    let mut name = sha256_hex(team_ref);
    name.truncate(32);
    name
}

/// The name in its team's folder of a file, or of its small version.
fn name_of(id: &str, is_small: bool) -> String {
    if is_small {
        format!("{id}.small")
    } else {
        id.to_owned()
    }
}

/// The id of the file that has this name in its team's folder; none for what is no file of a work item.
pub fn id_in(name: &str) -> Option<&str> {
    let id = name.strip_suffix(".small").unwrap_or(name);
    valid_id(id).then_some(id)
}

/// Whether bytes are a text that a person can read in place.
fn is_text(bytes: &[u8]) -> bool {
    let odd = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r');
    bytes.len() as u64 <= MAX_TEXT && std::str::from_utf8(bytes).is_ok_and(|text| !text.contains(odd))
}

/// What a file's first bytes say it is, for one that a browser shows as a picture; none for everything else.
#[must_use]
pub fn shown(first: &[u8]) -> Option<&'static str> {
    picture::shown(first).map(|(kind, _, _)| kind)
}

/// How many of a file's first bytes tell whether it is a picture: before that a JPEG has parts of 64 KB each.
const TOLD_BY: usize = 1 << 20;

fn first_of(file: &File) -> std::io::Result<Vec<u8>> {
    let (mut first, mut long) = (vec![0; TOLD_BY], 0);
    while long < TOLD_BY {
        match file.read_at(&mut first[long..], long as u64)? {
            0 => break,
            read => long += read,
        }
    }
    first.truncate(long);
    Ok(first)
}

/// What a whole file is, by its bytes alone.
pub fn facts(file: &File) -> std::io::Result<Facts> {
    let size = file.metadata()?.len();
    let first = first_of(file)?;
    let (kind, wide, high) = match picture::shown(&first) {
        Some((kind, wide, high)) => (kind, wide, high),
        None if size <= MAX_TEXT && is_text(&first) => ("text/plain", 0, 0),
        None => ("", 0, 0),
    };
    let mut hash = Context::new(&SHA256);
    let (mut at, mut bytes) = (0, vec![0; READ_BYTES]);
    loop {
        let read = file.read_at(&mut bytes, at)?;
        if read == 0 {
            break;
        }
        hash.update(&bytes[..read]);
        at += read as u64;
    }
    let digits: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(Facts {
        size,
        kind: kind.to_owned(),
        print: format!("sha256:{digits}"),
        wide,
        high,
    })
}

/// A file as it is given out.
pub struct Opened {
    pub file: Arc<File>,
    pub size: u64,
    /// The kind of picture it is, for one that a browser shows.
    pub shown: Option<&'static str>,
}

fn no_room(message: &str, reason: &str) -> Result<(), Error> {
    let conflict = brigade_core::Code::Conflict;
    Err(Error::act_refused(conflict, message, reason, "size"))
}

/// A number of bytes as a person reads it: "25 MB".
fn in_words(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        _ => match (bytes / 1_000_000, bytes / 100_000 % 10) {
            (whole, 0) => format!("{whole} MB"),
            (whole, tenth) => format!("{whole}.{tenth} MB"),
        },
    }
}

impl Team {
    fn open(store: &Store, team_ref: &str) -> Result<Self, Error> {
        let name = named(team_ref);
        let folder = store.root.join(&name);
        let sum = |sizes: std::io::Result<Sizes>| sizes.map(|sizes| sizes.values().sum::<u64>());
        let bytes = sum(store.shelf.sizes(&name)).map_err(|error| failed(&error))?
            + sum(sizes_in(&folder.join(COMING))).map_err(|error| failed(&error))?;
        let nights = store.shelf.text(&format!("{name}/{NIGHTS}"));
        let nights = nights.map_err(|error| failed(&error))?.unwrap_or_default();
        let nights = serde_json::from_str(&nights).unwrap_or_default();
        Ok(Self {
            shelf: Arc::clone(&store.shelf),
            name,
            folder,
            nights,
            known: HashMap::new(),
            bytes,
            coming: HashMap::new(),
        })
    }

    /// Writes the counts first, and has them only then: a count that is known here alone would be the old one again after a start, and
    /// nothing would write it a second time.
    fn count_nights(&mut self, nights: BTreeMap<String, u32>) -> Result<(), Error> {
        if self.nights != nights {
            let text = serde_json::to_string(&nights).map_err(|error| failed(&error.into()))?;
            let written = self.shelf.write(&format!("{}/{NIGHTS}", self.name), &text);
            written.map_err(|error| failed(&error))?;
            self.nights = nights;
        }
        Ok(())
    }

    /// What the server lacked when the team moved here and lacks still; none for a team of which that was never asked. Read each time:
    /// it is asked for once in each file that somebody brings along.
    fn lacked(&self) -> Result<Option<BTreeSet<String>>, Error> {
        let text = self.shelf.text(&format!("{}/{LACKED}", self.name));
        let text = text.map_err(|error| failed(&error))?;
        // One that cannot be read frees nothing.
        Ok(text.map(|text| serde_json::from_str(&text).unwrap_or_default()))
    }

    fn write_lacked(&self, lacked: &BTreeSet<String>) -> Result<(), Error> {
        let text = serde_json::to_string(lacked).map_err(|error| failed(&error.into()))?;
        let written = self.shelf.write(&format!("{}/{LACKED}", self.name), &text);
        written.map_err(|error| failed(&error))
    }

    /// What a file is that is here: read once, because reading one takes as long as it is large.
    fn is(&mut self, id: &str, is_small: bool) -> std::io::Result<Facts> {
        let name = name_of(id, is_small);
        if let Some(is) = self.known.get(&name) {
            return Ok(is.clone());
        }
        let is = facts(&self.shelf.open(&self.name, &name)?)?;
        self.known.insert(name, is.clone());
        Ok(is)
    }

    fn has(&self, id: &str, is_small: bool) -> Result<bool, Error> {
        let has = self.shelf.has(&self.name, &name_of(id, is_small));
        has.map_err(|error| failed(&error))
    }

    /// Deletes a file with its small version.
    fn delete(&mut self, id: &str) -> std::io::Result<()> {
        for name in [name_of(id, true), name_of(id, false)] {
            if let Some(size) = self.shelf.sizes(&self.name)?.get(&name) {
                self.shelf.delete(&self.name, &name)?;
                self.bytes = self.bytes.saturating_sub(*size);
            }
        }
        Ok(())
    }

    /// What a whole file is that no work item names yet, as a change says it.
    fn fields(&self, id: &str, facts: &Facts) -> Result<FileFields, Error> {
        let number = |number: u64| i64::try_from(number).unwrap_or(i64::MAX);
        Ok(FileFields {
            id: id.to_owned(),
            size: number(facts.size),
            kind: facts.kind.clone(),
            print: facts.print.clone(),
            wide: facts.wide.into(),
            high: facts.high.into(),
            small: facts.wide > 0 && self.has(id, true)?,
            ..FileFields::default()
        })
    }
}

impl Store {
    /// The files of a server, their folder made on its first start.
    ///
    /// # Errors
    /// A sentence for the operator, when it cannot be made, or is not the one that the server's files are in.
    pub fn open(data: &Path, setting: &Setting) -> Result<Self, String> {
        Self::on(data, setting, setting.at.shelf(data)?, true)
    }

    /// `is_served` when messages and boards wait for it.
    fn on(data: &Path, setting: &Setting, shelf: Shelf, is_served: bool) -> Result<Self, String> {
        let root = setting.at.root(data);
        let failed = |error: std::io::Error| format!("{} could not be used for files: {error}", shelf.says());
        let place_at = data.join(PLACE);
        let noted = read::<Place>(&place_at);
        // Messages and boards do not wait for S3: a server that had files there before starts without them, and has them once it answers.
        let is_same = |noted: &Place| noted.is_used && noted.at().as_ref() == Ok(&setting.at);
        // So does one whose role may not go in any more.
        let known = noted.as_ref().filter(|noted| is_same(noted));
        let known = known.filter(|_| matches!(shelf, Shelf::Bucket(_)));
        let away = |error: &std::io::Error| {
            crate::note::note(&format!(
                "{} is not there as it should be: {error}. The server starts without it. Until it is, a file may not open or be added, and \
                 none is deleted",
                shelf.says()
            ));
        };
        shelf.hurry(is_served && known.is_some());
        let (there, mut is_away) = match (shelf.text(MARK), known) {
            (Ok(there), _) => (there, false),
            (Err(error), Some(noted)) => {
                away(&error);
                (Some(noted.mark.clone()), true)
            }
            (Err(error), None) => return Err(failed(error)),
        };
        // Refused before anything is made: a folder that is made where another belongs would stand in its way.
        if let Some(noted) = noted.as_ref().filter(|noted| noted.is_used)
            && (there.as_ref() != Some(&noted.mark) || noted.left.contains(&setting.at.noted(data)))
        {
            let (before, now) = (noted.at()?.says(data), shelf.says());
            let lost = format!(
                "If the files are lost, delete {} and start again: the work items then say which files they had",
                place_at.display()
            );
            return Err(if before == now {
                format!(
                    "the files of this server's work items are not in {now}. If a disk is not there, mount it; if a copy of the data \
                     directory was put back, put the files' folder back too. {lost}"
                )
            } else {
                format!(
                    "the files of this server's work items are in {before}, and not in {now}. Name that place again with --files, or \
                     move them with brigade-server --move-files; if the folder was moved by hand, name its new place. {lost}"
                )
            });
        }
        make_directory(&root).map_err(failed)?;
        let lock = lock(&root)?;
        shelf.ready().map_err(failed)?;
        let mark = match there {
            Some(mark) => mark,
            None => {
                let mark = new_mark()?;
                shelf.write(MARK, &mark).map_err(failed)?;
                mark
            }
        };
        let own = own(data, &shelf).map_err(failed)?;
        let start = match &shelf {
            Shelf::Folder(_) => None,
            Shelf::Bucket(_) => Some(new_start()?),
        };
        let whose = whose_is(&own, start.as_deref());
        if !is_away {
            let told = shelf.write(WHOSE, &whose);
            match (told.and_then(|()| find_teams(&shelf, &root)), known) {
                (Ok(()), _) => {}
                // A part of S3 is away, or a part of the rights: that is looked at again before a night.
                (Err(error), Some(_)) => {
                    away(&error);
                    is_away = true;
                }
                (Err(error), None) => return Err(failed(error)),
            }
        }
        shelf.hurry(false);
        // An older copy of the data directory can be from before the first file.
        let is_used = noted.as_ref().is_some_and(|noted| noted.is_used) || !teams_in(&root).is_empty();
        let left = noted.as_ref().map(|noted| noted.left.clone());
        let place = Place {
            start,
            ..Place::of(&setting.at, &shelf, mark, is_used, left.unwrap_or_default())
        };
        let store = Self {
            root,
            shelf: Arc::new(shelf),
            whose,
            is_told: AtomicBool::new(!is_away),
            _lock: lock,
            place_at,
            is_used: AtomicBool::new(is_used),
            place,
            most: setting.most,
            teams: Mutex::default(),
            added: Mutex::default(),
            turns: Mutex::default(),
        };
        if noted.as_ref() != Some(&store.place) {
            store
                .write_place(is_used)
                .map_err(|error| format!("{} could not be written: {error}", store.place_at.display()))?;
        }
        Ok(store)
    }

    fn write_place(&self, is_used: bool) -> std::io::Result<()> {
        let place = Place {
            is_used,
            ..self.place.clone()
        };
        write(&self.place_at, &serde_json::to_vec(&place)?)
    }

    /// The places for work with a team's files.
    pub fn turns_of(&self, team_ref: &str) -> Arc<Semaphore> {
        let mut turns = held(&self.turns);
        let own = turns.entry(team_ref.to_owned());
        Arc::clone(own.or_insert_with(|| Arc::new(Semaphore::new(OF_A_TEAM))))
    }

    /// Where the files are, for the server's log.
    pub fn says(&self) -> String {
        format!("the files on the work items are in {}", self.shelf.says())
    }

    /// Whether a server keeps files, or did before its operator turned that off.
    pub fn had_any(data: &Path) -> bool {
        let Some(place) = read::<Place>(&data.join(PLACE)) else {
            return data.join(PLACE).try_exists().unwrap_or(true)
                || !teams_in(&At::Data.root(data)).is_empty();
        };
        place.is_used || place.at().is_ok_and(|at| !teams_in(&at.root(data)).is_empty())
    }

    /// The files of a server that is not running, wherever it kept them; none for one that never kept any.
    ///
    /// # Errors
    /// As [`Self::open`]'s, and when the folder is another server's: a copy of a data directory names the folder of the
    /// one it was made of.
    pub fn of(data: &Path) -> Result<Option<Self>, String> {
        let place = read::<Place>(&data.join(PLACE)).unwrap_or_default();
        let at = place.at()?;
        if !place.is_used && teams_in(&at.root(data)).is_empty() {
            return Ok(None);
        }
        let shelf = at.shelf(data)?;
        if at != At::Data {
            let failed = |error| format!("{} could not be read: {error}", shelf.says());
            let whose = shelf.text(WHOSE).map_err(failed)?.unwrap_or_default();
            let own = own(data, &shelf).map_err(failed)?;
            if whose != whose_is(&own, place.start.as_deref()) {
                return Err(format!(
                    "its files are in {}, where the server on {} started last. If that is this one, moved here or put back from a copy, start \
                     it once first",
                    shelf.says(),
                    whose.lines().take(2).collect::<Vec<_>>().join(", on ")
                ));
            }
        }
        let setting = Setting {
            at,
            most: Most::DEFAULT,
        };
        Self::on(data, &setting, shelf, false).map(Some)
    }

    /// Whether no other server has started on the same bucket since: two on one folder are told apart by its lock.
    fn is_alone(&self) -> std::io::Result<bool> {
        if matches!(*self.shelf, Shelf::Folder(_)) {
            return Ok(true);
        }
        if !self.is_told.load(Ordering::SeqCst) {
            // It started while S3 was away, and looks now at what a start looks at.
            if self.shelf.text(MARK)?.as_ref() != Some(&self.place.mark) {
                crate::note::note(&format!(
                    "no file is deleted: {} has not the files of this server",
                    self.shelf.says()
                ));
                return Ok(false);
            }
            let there = self.shelf.text(WHOSE)?.unwrap_or_default();
            if started_at(&there) <= started_at(&self.whose) {
                self.shelf.write(WHOSE, &self.whose)?;
            }
            find_teams(&self.shelf, &self.root)?;
            self.is_told.store(true, Ordering::SeqCst);
        }
        let whose = self.shelf.text(WHOSE)?.unwrap_or_default();
        if whose != self.whose {
            crate::note::note(&format!(
                "no file is deleted: another server started on {} since, from {}. Each server has a prefix of its own; a copy of a data \
                 directory is started with --files off",
                self.shelf.says(),
                whose.lines().take(2).collect::<Vec<_>>().join(", on ")
            ));
        }
        Ok(whose == self.whose)
    }

    /// Takes the files of a server that is not running to another place, and notes it when all of them are there. What broke off goes on
    /// when it is run again. Nothing is deleted in the old place.
    ///
    /// # Errors
    /// A sentence for the operator.
    pub fn move_to(data: &Path, at: &At) -> Result<String, String> {
        let Some(from) = Self::of(data)? else {
            return Err("this server never kept a file: start it with --files and the new place".to_owned());
        };
        from.copy_to(data, at, at.shelf(data)?)
    }

    fn copy_to(&self, data: &Path, at: &At, shelf: Shelf) -> Result<String, String> {
        let (before, now) = (self.shelf.says(), shelf.says());
        if before == now {
            return Err(format!("the files are in {now} already"));
        }
        let failed = |error: std::io::Error| format!("the files were not moved to {now}: {error}");
        let there = shelf.text(MARK).map_err(failed)?;
        if there.is_some_and(|mark| mark != self.place.mark) {
            return Err(format!(
                "the files were not moved: {now} has another server's files. Name a place of this server's own"
            ));
        }
        let root = at.root(data);
        make_directory(&root).map_err(failed)?;
        // From one bucket to another it is the same folder, which this store holds already.
        let _lock = (root != self.root).then(|| lock(&root)).transpose()?;
        shelf.ready().map_err(failed)?;
        let teams = self.teams();
        // What this server had there before, when it was there already.
        let mut removed: Vec<String> = Vec::new();
        for name in shelf.teams().map_err(failed)? {
            let whose = shelf.text(&format!("{name}/{TEAM}")).map_err(failed)?;
            removed.extend(whose.filter(|team_ref| named(team_ref) == name && !teams.contains(team_ref)));
        }
        let mut count = 0;
        for team_ref in &teams {
            let name = named(team_ref);
            let new = root.join(&name);
            make_directory(&new).map_err(failed)?;
            shelf.write(&format!("{name}/{TEAM}"), team_ref).map_err(failed)?;
            write(&new.join(TEAM), team_ref.as_bytes()).map_err(failed)?;
            let there = shelf.sizes(&name).map_err(failed)?;
            let here = self.shelf.sizes(&name).map_err(failed)?;
            for (file, size) in &here {
                let size = *size;
                if there.get(file) != Some(&size) {
                    if free_at(&root).map_err(failed)? < size {
                        self.shelf.clear();
                    }
                    if free_at(&root).map_err(failed)? < size {
                        return Err(format!(
                            "the files were not all moved: the disk of {} has no room for the next",
                            root.display()
                        ));
                    }
                    let beside = new.join("moving");
                    let print =
                        copy(&self.shelf.open(&name, file).map_err(failed)?, &beside).map_err(failed)?;
                    if !shelf.keep(&name, file, &beside, &print).map_err(failed)? {
                        return Err(format!(
                            "the files were not all moved: {now} has another file of a name"
                        ));
                    }
                }
                count += 1;
            }
            // What only the new place has was deleted here since, or was lost here. In its first night it goes if no work item has it.
            let at = format!("{name}/{NIGHTS}");
            let text = self.shelf.text(&at).map_err(failed)?.unwrap_or_default();
            let mut nights: BTreeMap<String, u32> = serde_json::from_str(&text).unwrap_or_default();
            let gone = there.keys().filter(|file| !here.contains_key(*file));
            nights.extend(gone.filter_map(|file| Some((id_in(file)?.to_owned(), KEPT_NIGHTS - 1))));
            let nights = serde_json::to_string(&nights).map_err(|error| failed(error.into()))?;
            shelf.write(&at, &nights).map_err(failed)?;
            let lacked = format!("{name}/{LACKED}");
            if let Some(text) = self.shelf.text(&lacked).map_err(failed)? {
                shelf.write(&lacked, &text).map_err(failed)?;
            }
        }
        if let Some(night) = self.shelf.text(NIGHT).map_err(failed)? {
            shelf.write(NIGHT, &night).map_err(failed)?;
        }
        // Last, in this order: a server starts on a place that has its mark.
        let own = own(data, &shelf).map_err(failed)?;
        shelf.write(WHOSE, &own).map_err(failed)?;
        shelf.write(MARK, &self.place.mark).map_err(failed)?;
        let mut left = self.place.left.clone();
        left.insert(self.place.at()?.noted(data));
        left.remove(&at.noted(data));
        let place = Place::of(at, &shelf, self.place.mark.clone(), true, left);
        let place = serde_json::to_vec(&place).map_err(|error| failed(error.into()))?;
        write(&self.place_at, &place).map_err(failed)?;
        let teams = teams.len();
        let removed: String = removed
            .iter()
            .map(|team_ref| {
                format!(
                    "\n{now} still has files of the team {team_ref}, of which {before} has none. If you removed that team, remove it again with \
                     --remove-team, now that the files are there"
                )
            })
            .collect();
        Ok(format!(
            "{count} files of {teams} teams are in {now}. Start the server with --files {now}. What is in {before} is still there: delete it \
             once the server runs, because a file that is removed on a board is deleted in the new place alone{removed}"
        ))
    }

    fn team(&self, team_ref: &str) -> Result<Arc<Mutex<Team>>, Error> {
        if let Some(team) = held(&self.teams).get(team_ref) {
            return Ok(Arc::clone(team));
        }
        // With nothing held, so that no team waits for another's list. Of two that open one, the first is the team's.
        let team = Arc::new(Mutex::new(Team::open(self, team_ref)?));
        let mut teams = held(&self.teams);
        Ok(Arc::clone(teams.entry(team_ref.to_owned()).or_insert(team)))
    }

    /// The id that an upload's file has: the same for each of its pieces, and nobody else's. That of a file which the server fetches has the
    /// places' mark in it, which nobody else knows: a change about it cannot be written before it is here (ADR 0158).
    fn id_of(&self, piece: &Piece<'_>) -> String {
        let (kind, account) = match piece.by {
            Sender::Account(account, _) | Sender::Owner(account, _) => ("brigade file", account),
            Sender::Server => ("brigade file of another tool", self.place.mark.as_str()),
        };
        let of = format!("{kind}\n{}\n{account}\n{}", piece.team_ref, piece.upload);
        let mut id = sha256_hex(&of);
        id.truncate(16);
        id
    }

    /// Whether somebody may add that many bytes more in this hour, and counts them if so. The smallest file counts as
    /// [`FILES_AN_HOUR`]'s part of an hour, so that nobody fills a disk with files that have nothing in them.
    fn count(&self, account: &str, size: u64, now: Timestamp) -> Result<(), Error> {
        let size = size.max(self.most.hour / FILES_AN_HOUR);
        let mut added = held(&self.added);
        added.retain(|_, of_one| {
            of_one.retain(|(at, _)| (0..HOUR_SECONDS).contains(&at.seconds_until(now)));
            !of_one.is_empty()
        });
        let of_one = added.entry(account.to_owned()).or_default();
        let mut over =
            (of_one.iter().map(|(_, size)| size).sum::<u64>() + size).saturating_sub(self.most.hour);
        if over > 0 {
            let mut wait = HOUR_SECONDS;
            for (at, size) in of_one.iter() {
                over = over.saturating_sub(*size);
                if over == 0 {
                    wait = HOUR_SECONDS - at.seconds_until(now);
                    break;
                }
            }
            return Err(Error::rate_limited("files_an_hour", wait.unsigned_abs() * 1000));
        }
        of_one.push((now, size));
        Ok(())
    }

    /// The most bytes of a team's files up to which the server itself adds more: the last tenth stays for the people of the team.
    fn most_fetched(&self) -> u64 {
        self.most.team / 10 * 9
    }

    /// The largest file that it takes.
    pub fn most_of_a_file(&self) -> u64 {
        self.most.file
    }

    /// How many bytes the server itself can still add to a team's files.
    ///
    /// # Errors
    /// `unavailable` when that cannot be read.
    pub fn room(&self, team_ref: &str) -> Result<u64, Error> {
        let team = self.team(team_ref)?;
        let had = held(&team).bytes;
        let left = self.most_fetched().saturating_sub(had);
        let has_room = self.shelf.has_room(&self.root, left);
        Ok(if has_room.map_err(|error| failed(&error))? {
            left
        } else {
            left.min(self.free()?)
        })
    }

    /// Refuses a file before any of it is kept, when there is no room for it.
    fn has_room(&self, team: &Team, piece: &Piece<'_>, had: u64) -> Result<(), Error> {
        let left = piece.size - had;
        let coming: u64 = team
            .coming
            .iter()
            .map(|(name, (size, _))| {
                let had = fs::metadata(team.folder.join(COMING).join(name)).map_or(0, |about| about.len());
                size.saturating_sub(had)
            })
            .sum();
        let most = match piece.by {
            Sender::Account(..) | Sender::Owner(..) => self.most.team,
            Sender::Server => self.most_fetched(),
        };
        if team.bytes + coming + left > most {
            return no_room(
                "The team’s files fill the room this server has for them. A removed file still takes its room for 30 days.",
                "team_full",
            );
        }
        self.disk_has(left + coming)
    }

    /// How many bytes more the disk has room for.
    fn free(&self) -> Result<u64, Error> {
        free_at(&self.root).map_err(|error| failed(&error))
    }

    /// Refuses that many bytes more when the disk has no room for them.
    fn disk_has(&self, more: u64) -> Result<(), Error> {
        let has_room = self.shelf.has_room(&self.root, more);
        if !has_room.map_err(|error| failed(&error))? {
            return no_room("The server’s disk has no room for this file.", "disk_full");
        }
        Ok(())
    }

    /// Takes a piece of a file, and says how much of it is here, or, with the last one, what it is.
    ///
    /// A piece with no bytes asks how far it is. One that begins behind the end is answered with where that is.
    ///
    /// # Errors
    /// `invalid_input` for one that is too large or not what was announced; `conflict` when there is no room, or when what came is
    /// not what was announced, and then it begins anew; `rate_limited` for somebody who added their bytes of the hour.
    pub fn take(&self, piece: &Piece<'_>, now: Timestamp) -> Result<Came, Error> {
        let most = if piece.is_small { MAX_SMALL } else { self.most.file };
        if piece.size > most {
            return Err(Error::act_refused(
                brigade_core::Code::InvalidInput,
                &format!("The largest file this server takes is {}.", in_words(most)),
                "too_large",
                "size",
            ));
        }
        let print = match piece.by {
            Sender::Account(_, print) | Sender::Owner(_, print) => print,
            Sender::Server => "",
        };
        let is_named = |is: &Facts| print.is_empty() || is.print == print;
        if piece.by != Sender::Server && !valid_print(print) {
            return Err(Error::refused_value("print", "sha256: and 64 hexadecimal digits"));
        }
        let end = piece.at.checked_add(piece.bytes.len() as u64);
        if end.is_none_or(|end| end > piece.size) {
            return Err(Error::refused_value("piece", "within the size of the file"));
        }
        let team = self.team(piece.team_ref)?;
        let mut team = held(&team);
        let (own, broken) = (self.id_of(piece), |error: std::io::Error| failed(&error));
        // Two who bring the same file that is lacking have each their own way in, so that neither spoils the other's.
        let way = name_of(&own, piece.is_small);
        let id = piece.named.map_or(own, str::to_owned);
        let name = name_of(&id, piece.is_small);
        let coming = team.folder.join(COMING).join(&way);
        if team.has(&id, piece.is_small)? {
            // The last piece came twice, or somebody asks how far a file is that is here.
            let is = team.is(&id, piece.is_small).map_err(broken)?;
            // Somebody else was faster: what came of this one holds room for nothing.
            if team.coming.remove(&way).is_some()
                && let Ok(about) = fs::metadata(&coming)
            {
                fs::remove_file(&coming).map_err(broken)?;
                team.bytes = team.bytes.saturating_sub(about.len());
            }
            return if is_named(&is) {
                Ok(Came::Whole(team.fields(&id, &is)?))
            } else {
                Err(another())
            };
        }
        let had = fs::metadata(&coming).map_or(0, |about| about.len());
        match team.coming.get(&way) {
            Some((size, had)) if (*size, had.as_str()) != (piece.size, print) => {
                return Err(another());
            }
            Some(_) => {}
            None if had > piece.size => {
                return Err(another());
            }
            None => {
                self.has_room(&team, piece, had)?;
                match piece.by {
                    Sender::Owner(..) if team.lacked()?.is_some_and(|lacked| lacked.contains(&id)) => {}
                    Sender::Account(account, _) | Sender::Owner(account, _) => {
                        self.count(account, piece.size, now)?;
                    }
                    Sender::Server => {}
                }
                if !self.is_used.load(Ordering::SeqCst) {
                    self.write_place(true).map_err(broken)?;
                    self.is_used.store(true, Ordering::SeqCst);
                }
                self.begins(&team, piece.team_ref).map_err(broken)?;
                team.coming.insert(way.clone(), (piece.size, print.to_owned()));
            }
        }
        // What of the piece is not here yet.
        let new = had
            .checked_sub(piece.at)
            .and_then(|known| piece.bytes.get(usize::try_from(known).ok()?..));
        let new = new.unwrap_or_default();
        if new.is_empty() && had < piece.size {
            return Ok(Came::Far(had));
        }
        // Again at each piece, because what comes for other teams takes room too.
        self.disk_has(new.len() as u64)?;
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&coming)
            .map_err(broken)?;
        file.write_all(new).map_err(broken)?;
        team.bytes += new.len() as u64;
        let had = had + new.len() as u64;
        if had < piece.size {
            return Ok(Came::Far(had));
        }
        disk::sync_all(&file).map_err(broken)?;
        let is = File::open(&coming)
            .and_then(|file| facts(&file))
            .map_err(broken)?;
        let refused = if !is_named(&is) {
            Some(Error::conflict(
                "The file did not come as it was sent.",
                "not_as_sent",
            ))
        } else if piece.is_small && is.wide == 0 {
            Some(Error::refused_value("small", "a picture"))
        } else {
            None
        };
        if let Some(refused) = refused {
            fs::remove_file(&coming).map_err(broken)?;
            team.bytes = team.bytes.saturating_sub(had);
            team.coming.remove(&way);
            return Err(refused);
        }
        let is_kept = team.shelf.keep(&team.name, &name, &coming, &is.print);
        let is_kept = is_kept.map_err(broken)?;
        team.coming.remove(&way);
        if !is_kept {
            return Err(another());
        }
        team.known.insert(name, is.clone());
        if piece.named.is_some()
            && let Some(mut lacked) = team.lacked()?
            && lacked.remove(&id)
        {
            team.write_lacked(&lacked)?;
        }
        Ok(Came::Whole(team.fields(&id, &is)?))
    }

    /// Makes a team's folder, with whose it is.
    fn begins(&self, team: &Team, team_ref: &str) -> std::io::Result<()> {
        make_directory(&team.folder.join(COMING))?;
        sync_directory(&self.root)?;
        let whose = team.folder.join(TEAM);
        if !whose.is_file() {
            // In a bucket first: what is only there is found again at the next start.
            self.shelf.write(&format!("{}/{TEAM}", team.name), team_ref)?;
            write(&whose, team_ref.as_bytes())?;
        }
        Ok(())
    }

    /// How many files an owner of a team that moved here can still bring without their hour's bound: those that were `lacking` when
    /// this was first asked with `is_moving`, but for what has come since, and what was `given_up`. That list is made once, and a board that names more files
    /// later adds nothing to it. None while there is no list.
    ///
    /// # Errors
    /// `unavailable` when it cannot be read or written.
    pub fn exempt(
        &self,
        team_ref: &str,
        lacking: &[String],
        given_up: &[String],
        is_moving: bool,
    ) -> Result<Option<usize>, Error> {
        let team = self.team(team_ref)?;
        let team = held(&team);
        if let Some(mut lacked) = team.lacked()? {
            // What cannot come would keep the list from its end: what no work item has any more, and what the owner's command gave up.
            let before = lacked.len();
            lacked.retain(|id| lacking.contains(id) && !given_up.contains(id));
            if lacked.len() < before {
                team.write_lacked(&lacked)?;
            }
            return Ok(Some(lacked.len()));
        }
        if !is_moving {
            return Ok(None);
        }
        self.begins(&team, team_ref).map_err(|error| failed(&error))?;
        team.write_lacked(&lacking.iter().cloned().collect())?;
        Ok(Some(lacking.len()))
    }

    /// What those of the files are that are here, for whoever is about to put them on a work item: each is safe from the coming
    /// nights. One that is not here is passed over.
    ///
    /// # Errors
    /// `unavailable` when they cannot be read, or that cannot be written.
    pub fn new_ones(&self, team_ref: &str, ids: &[String]) -> Result<Vec<FileFields>, Error> {
        let team = self.team(team_ref)?;
        let mut team = held(&team);
        let mut found = Vec::new();
        for id in ids.iter().filter(|id| valid_id(id)) {
            if team.has(id, false)? {
                let is = team.is(id, false).map_err(|error| failed(&error))?;
                found.push(team.fields(id, &is)?);
            }
        }
        team.spare(ids)?;
        Ok(found)
    }

    /// Which of the files that a board names are not here.
    ///
    /// # Errors
    /// `unavailable` when that cannot be told.
    pub fn lacks(&self, team_ref: &str, ids: BTreeSet<String>) -> Result<Vec<String>, Error> {
        let team = self.team(team_ref)?;
        let sizes = held(&team).shelf.sizes(&named(team_ref));
        let sizes = sizes.map_err(|error| failed(&error))?;
        let is_here = |id: &String| sizes.contains_key(&name_of(id, false));
        Ok(ids.into_iter().filter(|id| !is_here(id)).collect())
    }

    /// Which of the files that a pushed change says are gone for good are not here, and for which of these nobody can tell so far (ADR 0158).
    /// A place that is not the server's own at the moment, such as a disk that is not there, has lost nothing. While the team moves here
    /// any file may come, and afterwards those on the list that [`Self::exempt`] keeps. An owner does not wait for these: they move the team.
    ///
    /// # Errors
    /// `unavailable` when it cannot be told of any.
    pub fn marked(
        &self,
        team_ref: &str,
        ids: BTreeSet<String>,
        (is_owner, is_moving): (bool, bool),
    ) -> Result<Marked, Error> {
        // That a bucket is the right one was seen at the start, or is seen here.
        let is_seen = matches!(*self.shelf, Shelf::Bucket(_)) && self.is_told.load(Ordering::SeqCst);
        if !is_seen
            && self.shelf.text(MARK).map_err(|error| failed(&error))?.as_ref() != Some(&self.place.mark)
        {
            return Err(failed(&std::io::Error::other("its place is not there")));
        }
        let team = self.team(team_ref)?;
        // Held for both: a file that comes meanwhile leaves the list.
        let team = held(&team);
        let mut not_here = BTreeSet::new();
        for id in ids {
            if !team.has(&id, false)? {
                not_here.insert(id);
            }
        }
        let mut waits = BTreeSet::new();
        if !is_owner && !not_here.is_empty() {
            let list = team.shelf.text(&format!("{}/{LACKED}", team.name));
            let list = list.map_err(|error| failed(&error))?;
            // Of a list that cannot be read nobody knows what is on it.
            let list = list.map(|list| serde_json::from_str::<BTreeSet<String>>(&list).ok());
            let may_come = |id: &String| match &list {
                _ if is_moving => true,
                Some(Some(list)) => list.contains(id),
                Some(None) => true,
                None => false,
            };
            waits = not_here.iter().filter(|id| may_come(id)).cloned().collect();
        }
        Ok(Marked { not_here, waits })
    }

    /// Of each file whether it is here, and whether its small version is.
    ///
    /// # Errors
    /// `unavailable` when that cannot be told.
    pub fn are_here(&self, team_ref: &str, ids: &[String]) -> Result<Vec<(bool, bool)>, Error> {
        let team = self.team(team_ref)?;
        let team = held(&team);
        ids.iter()
            .map(|id| Ok((team.has(id, false)?, team.has(id, true)?)))
            .collect()
    }

    /// What a file is, and [`MAX_PIECE`] of its bytes from one on, for somebody who was found to be allowed to have them. None are
    /// left at its end.
    ///
    /// # Errors
    /// `not_found` when it is not here.
    pub fn piece(&self, team_ref: &str, id: &str, at: u64) -> Result<(FileFields, Vec<u8>), Error> {
        let is = {
            let team = self.team(team_ref)?;
            let mut team = held(&team);
            if !team.has(id, false)? {
                return Err(Error::file_not_here());
            }
            let is = team.is(id, false).map_err(|error| failed(&error))?;
            team.fields(id, &is)?
        };
        let mut bytes = Vec::new();
        let opened = self.give(team_ref, id, false)?;
        let mut from = &*opened.file;
        from.seek(SeekFrom::Start(at))
            .and_then(|_| from.take(MAX_PIECE as u64).read_to_end(&mut bytes))
            .map_err(|error| failed(&error))?;
        Ok((is, bytes))
    }

    /// Whether a file is here that a work item had, for whoever is about to put it back: it is safe from the coming nights.
    ///
    /// # Errors
    /// `conflict` when it is not.
    pub fn holds(&self, team_ref: &str, id: &String) -> Result<(), Error> {
        let team = self.team(team_ref)?;
        let mut team = held(&team);
        if !team.has(id, false)? {
            return Err(not_here());
        }
        team.spare(std::slice::from_ref(id))
    }

    /// Deletes one file now, with its small version. One that is not here is passed over.
    ///
    /// # Errors
    /// `unavailable` when it could not be deleted.
    pub fn forget(&self, team_ref: &str, id: &str) -> Result<(), Error> {
        let team = self.team(team_ref)?;
        let mut team = held(&team);
        team.delete(id).map_err(|error| failed(&error))?;
        for is_small in [true, false] {
            team.known.remove(&name_of(id, is_small));
        }
        team.spare(&[id.to_owned()])
    }

    /// A file's bytes, for somebody who was found to be allowed to have them.
    ///
    /// # Errors
    /// `not_found` when it is not here.
    pub fn give(&self, team_ref: &str, id: &str, is_small: bool) -> Result<Opened, Error> {
        let opened = self.shelf.open(&named(team_ref), &name_of(id, is_small));
        let opened = opened.and_then(|file| {
            let first = first_of(&file)?;
            Ok(Opened {
                size: file.metadata()?.len(),
                shown: shown(&first),
                file: Arc::new(file),
            })
        });
        opened.map_err(|error| match error.kind() {
            ErrorKind::NotFound => Error::not_found(),
            _ => failed(&error),
        })
    }

    /// Whether a night has gone since the last one, and that one has gone now.
    ///
    /// # Errors
    /// `unavailable` when that cannot be written.
    pub fn night(&self, now: Timestamp) -> Result<bool, Error> {
        let broken = |error: std::io::Error| failed(&error);
        let last = self.shelf.text(NIGHT).map_err(broken)?;
        let last = last.and_then(|text| text.trim().parse::<i64>().ok());
        let now = now.0.div_euclid(1_000_000_000);
        let since = last.map(|last| now.saturating_sub(last));
        // One that lies ahead was written with a wrong clock: it is counted from now on.
        if since.is_some_and(|since| (0..NIGHT_SECONDS).contains(&since)) {
            return Ok(false);
        }
        // What was deleted while another copy of it was on its way is not at hand for longer than a day.
        self.shelf.clear();
        // The night is the bucket's, so only the one that deletes there says when it was.
        if !self.is_alone().map_err(broken)? {
            return Ok(false);
        }
        let written = self.shelf.write(NIGHT, &now.to_string());
        written.map_err(broken)?;
        Ok(since.is_some_and(|since| since >= NIGHT_SECONDS))
    }

    /// The teams that have files here, or had.
    pub fn teams(&self) -> Vec<String> {
        teams_in(&self.root)
    }

    /// One night of a team's files: those that are `named` stay, and of every other it is one night more. Says how many went.
    ///
    /// # Errors
    /// `unavailable` when the folder cannot be read or written.
    pub fn a_night(&self, team_ref: &str, named: &BTreeSet<String>) -> Result<usize, Error> {
        let team = self.team(team_ref)?;
        let mut team = held(&team);
        let sizes = team.shelf.sizes(&team.name).map_err(|error| failed(&error))?;
        let here: BTreeSet<String> = sizes
            .keys()
            .filter_map(|name| id_in(name))
            .map(str::to_owned)
            .collect();
        let mut nights = BTreeMap::new();
        let mut gone = 0;
        for id in here.into_iter().filter(|id| !named.contains(id)) {
            let count = team.nights.get(&id).copied().unwrap_or_default() + 1;
            if count >= KEPT_NIGHTS {
                team.delete(&id).map_err(|error| failed(&error))?;
                gone += 1;
            } else {
                nights.insert(id, count);
            }
        }
        team.known.clear();
        team.count_nights(nights)?;
        team.forget_unfinished();
        Ok(gone)
    }

    /// Deletes all that is here of a team that is no more on the server.
    ///
    /// # Errors
    /// A sentence for the operator.
    pub fn remove(&self, team_ref: &str) -> Result<(), String> {
        held(&self.teams).remove(team_ref);
        let name = named(team_ref);
        let gone = |error: std::io::Error| format!("its files could not be deleted: {error}");
        self.shelf.remove(&name).map_err(gone)?;
        match fs::remove_dir_all(self.root.join(name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(gone(error)),
            _ => Ok(()),
        }
    }

    /// Whether there is anything here of a team.
    pub fn has_team(&self, team_ref: &str) -> bool {
        self.root.join(named(team_ref)).is_dir()
    }
}

impl Team {
    /// Counts the nights of these anew.
    fn spare(&mut self, ids: &[String]) -> Result<(), Error> {
        let mut nights = self.nights.clone();
        nights.retain(|id, _| !ids.contains(id));
        self.count_nights(nights)
    }

    /// Deletes the pieces of the files that nobody went on with.
    fn forget_unfinished(&mut self) {
        for one in fs::read_dir(self.folder.join(COMING))
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(about) = one.metadata() else { continue };
            let is_old = about
                .modified()
                .is_ok_and(|at| at.elapsed().is_ok_and(|since| since > UNFINISHED));
            if is_old && fs::remove_file(one.path()).is_ok() {
                self.bytes = self.bytes.saturating_sub(about.len());
            }
        }
        // One that was announced and of which nothing came holds its room no longer either.
        let coming = self.folder.join(COMING);
        self.coming.retain(|name, _| coming.join(name).is_file());
    }
}

/// How many bytes more the disk of a folder has room for.
// The fields are 64 bits wide on Linux and narrower on macOS: idle on one, the conversions are needed on the other.
#[allow(clippy::useless_conversion)]
pub fn free_at(folder: &Path) -> std::io::Result<u64> {
    let disk = statvfs(folder)?;
    let block = u64::from(disk.fragment_size());
    let (free, whole) = (
        u64::from(disk.blocks_available()) * block,
        u64::from(disk.blocks()) * block,
    );
    Ok(free.saturating_sub(FREE_BYTES.min(whole / 10)))
}

/// Which server uses a shelf: its data directory, and for a bucket the machine too, because that is the same from everywhere.
fn own(data: &Path, shelf: &Shelf) -> std::io::Result<String> {
    let data = fs::canonicalize(data)?.to_string_lossy().into_owned();
    Ok(match shelf {
        Shelf::Folder(_) => data,
        Shelf::Bucket(_) => format!("{data}\n{}", nix::unistd::gethostname()?.to_string_lossy()),
    })
}

/// A start on a bucket: when it was, in seconds, and what no other has.
fn new_start() -> Result<String, String> {
    let seconds = crate::note::now().0.div_euclid(1_000_000_000);
    Ok(format!("{seconds}-{}", new_mark()?))
}

/// What a shelf has of the server that uses it.
fn whose_is(own: &str, start: Option<&str>) -> String {
    start.map_or_else(|| own.to_owned(), |start| format!("{own}\n{start}"))
}

/// When the start was that a bucket's note is of; none for one that no server has started on since the files came.
fn started_at(whose: &str) -> Option<i64> {
    whose.lines().nth(2)?.split_once('-')?.0.parse().ok()
}

/// Notes on this disk the teams that a bucket has files of, for a server whose disk is new.
fn find_teams(shelf: &Shelf, root: &Path) -> std::io::Result<()> {
    if matches!(shelf, Shelf::Folder(_)) {
        return Ok(());
    }
    for name in shelf.teams()? {
        let whose = root.join(&name).join(TEAM);
        if whose.is_file() {
            continue;
        }
        if let Some(team_ref) = shelf.text(&format!("{name}/{TEAM}"))?
            && named(&team_ref) == name
        {
            make_directory(&root.join(&name))?;
            write(&whose, team_ref.as_bytes())?;
        }
    }
    Ok(())
}

/// Copies a file, and says its print once the copy is on the disk and has the same.
fn copy(from: &File, to: &Path) -> std::io::Result<String> {
    let mut copy = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(to)?;
    let mut read = from;
    std::io::copy(&mut read, &mut copy)?;
    disk::sync_all(&copy)?;
    let (print, is) = (facts(&copy)?.print, facts(from)?.print);
    if print == is {
        Ok(print)
    } else {
        Err(std::io::Error::other("a file did not come whole"))
    }
}

/// Whether files can be kept in a place: writes, finds, reads and deletes one small one there.
///
/// # Errors
/// A sentence for the operator that says what failed.
pub fn check(at: &At) -> Result<String, String> {
    // It keeps nothing at hand, and so needs no data directory.
    check_on(&at.shelf(Path::new(""))?)
}

/// How the name of what a try writes begins. Nothing that is kept has such a name.
const TRIED: &str = "check-";

fn check_on(shelf: &Shelf) -> Result<String, String> {
    let (says, name) = (shelf.says(), format!("{TRIED}{}", &new_mark()?[..16]));
    let far = match shelf {
        Shelf::Bucket(far) => far,
        Shelf::Folder(folder) => {
            let failed = |error| format!("{} cannot be used for files: {error}", folder.display());
            let free = free_at(folder).map_err(failed)?;
            let path = folder.join(name);
            write(&path, b"brigade").map_err(failed)?;
            fs::remove_file(&path).map_err(failed)?;
            return Ok(format!(
                "files can be kept in {says}: its disk has room for {} of them",
                in_words(free)
            ));
        }
    };
    let bucket = &far.bucket;
    let step = |what: &str, right: &str, done: Result<(), Failed>| {
        done.map_err(|failed| {
            format!("{says} cannot be used for files: {what} did not work ({right}): {failed}")
        })
    };
    let objects = format!("{}/*", says.trim_start_matches("s3://"));
    step(
        "writing",
        &format!("s3:PutObject on {objects}"),
        bucket.put_text(&name, "brigade").map(|_| ()),
    )?;
    // With those that a try left there whose role could not delete.
    let listed = bucket.list(TRIED, false);
    let read = bucket.text(&name).map(|_| ());
    // It is taken away in any case before anything is said.
    let deleted = bucket.delete(&name);
    for left in listed.iter().flatten().filter(|one| one.name != name) {
        let _ = bucket.delete(&left.name);
    }
    let of_bucket = format!("s3:ListBucket on {}", bucket.address.bucket);
    step("listing", &of_bucket, listed.map(|_| ()))?;
    step("reading", &format!("s3:GetObject on {objects}"), read)?;
    let is_gone = deleted.as_ref().is_ok_and(|is_gone| *is_gone);
    step(
        "deleting",
        &format!("s3:DeleteObject on {objects}"),
        deleted.map(|_| ()),
    )?;
    let kept = if is_gone {
        ""
    } else {
        ". But the bucket keeps versions, and the role may not delete one (s3:DeleteObjectVersion): the bytes of a file that is deleted \
         stay in it until a rule of the bucket ends them"
    };
    Ok(format!(
        "files can be kept in {says}: one was written, listed, read and deleted{kept}"
    ))
}

/// The teams that have a folder in the files' folder.
fn teams_in(root: &Path) -> Vec<String> {
    let all = fs::read_dir(root).into_iter().flatten().flatten();
    all.filter_map(|one| fs::read_to_string(one.path().join(TEAM)).ok())
        .collect()
}

fn another() -> Error {
    Error::conflict("Another file was sent under this name.", "another_file")
}

fn not_here() -> Error {
    Error::conflict("The file is not on the server any more.", "file_gone")
}

fn new_mark() -> Result<String, String> {
    let mut bytes = [0; 16];
    let random = SystemRandom::new().fill(&mut bytes);
    random.map_err(|_| "the system gives no randomness".to_owned())?;
    Ok(sha256_hex_of(&bytes))
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use brigade_scratch::Scratch;

    use super::*;
    use crate::bucket::standin::StandIn;

    const DAY: i64 = 24 * 60 * 60;

    fn scratch(name: &str) -> Scratch {
        Scratch::new(&format!("store-{name}"))
    }

    fn setting(most: Most) -> Setting {
        Setting { at: At::Data, most }
    }

    fn at(seconds: i64) -> Timestamp {
        Timestamp((1_800_000_000 + seconds) * 1_000_000_000)
    }

    fn print_of(bytes: &[u8]) -> String {
        format!("sha256:{}", sha256_hex_of(bytes))
    }

    fn upload(nth: usize) -> String {
        format!("00000000-0000-0000-0000-{nth:012}")
    }

    /// Sends a whole file in pieces of `long` bytes, as the app does.
    fn send(store: &Store, upload: &str, bytes: &[u8], long: usize, now: Timestamp) -> Result<Came, Error> {
        let print = print_of(bytes);
        let mut piece = Piece {
            team_ref: "team",
            by: Sender::Account("kim", &print),
            upload,
            named: None,
            is_small: false,
            size: bytes.len() as u64,
            at: 0,
            bytes: &[],
        };
        let mut came = store.take(&piece, now)?;
        while let Came::Far(here) = came {
            let from = usize::try_from(here).unwrap();
            piece.at = here;
            piece.bytes = &bytes[from..bytes.len().min(from + long)];
            came = store.take(&piece, now)?;
        }
        Ok(came)
    }

    fn whole(came: Result<Came, Error>) -> FileFields {
        match came.unwrap() {
            Came::Whole(file) => file,
            Came::Far(here) => panic!("only {here}"),
        }
    }

    fn given(store: &Store, id: &str) -> Vec<u8> {
        let opened = store.give("team", id, false).unwrap();
        let mut bytes = Vec::new();
        opened.file.as_ref().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len() as u64, opened.size);
        bytes
    }

    fn reason(error: &Error) -> &str {
        error.details.get("reason").map_or("", String::as_str)
    }

    #[test]
    fn a_file_comes_in_pieces_and_goes_on_where_it_broke_off() {
        let data = scratch("pieces");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let bytes: Vec<u8> = (0..1000_u32).flat_map(u32::to_le_bytes).collect();
        let print = print_of(&bytes);
        let piece = |at: usize, end: usize| Piece {
            team_ref: "team",
            by: Sender::Account("kim", &print),
            upload: "00000000-0000-0000-0000-000000000001",
            named: None,
            is_small: false,
            size: bytes.len() as u64,
            at: at as u64,
            bytes: &bytes[at..end],
        };
        assert_eq!(store.take(&piece(0, 1500), at(0)).unwrap(), Came::Far(1500));
        // Twice, further on than it is, and one that begins before the end: only what is new is taken.
        assert_eq!(store.take(&piece(0, 1500), at(0)).unwrap(), Came::Far(1500));
        assert_eq!(store.take(&piece(2000, 3000), at(0)).unwrap(), Came::Far(1500));
        assert_eq!(store.take(&piece(1000, 2000), at(0)).unwrap(), Came::Far(2000));
        let another = Piece {
            size: 9,
            ..piece(0, 0)
        };
        assert_eq!(reason(&store.take(&another, at(0)).unwrap_err()), "another_file");
        drop(store);
        // The server started again.
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        assert_eq!(store.take(&piece(0, 0), at(0)).unwrap(), Came::Far(2000));
        let came = store.take(&piece(2000, 4000), at(0));
        let file = whole(came.clone());
        assert_eq!((file.size, file.kind.as_str(), &file.print), (4000, "", &print));
        // The last piece was sent again, because its answer was lost.
        assert_eq!(store.take(&piece(2000, 4000), at(0)).unwrap(), came.unwrap());
        assert_eq!(given(&store, &file.id), bytes);
        assert!(store.give("other", &file.id, false).is_err());
        // Another person's upload of the same name is another file.
        let theirs = Piece {
            by: Sender::Account("lee", &print),
            ..piece(0, 4000)
        };
        assert_ne!(whole(store.take(&theirs, at(0))).id, file.id);
    }

    #[test]
    fn a_file_is_what_its_bytes_are() {
        let data = scratch("kinds");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let mut picture = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x04\x92\0\0\x09\xe4\x08\x06\0\0\0".to_vec();
        picture.extend([0; 40]);
        let cases: [(&[u8], &str, bool); 6] = [
            (&picture, "image/png", true),
            (b"<html><script>alert(1)</script>", "text/plain", false),
            (b"", "text/plain", false),
            (b"%PDF-1.7\0", "", false),
            (b"\xff\xfe", "", false),
            (&vec![b'a'; 600 << 10], "", false),
        ];
        for (nth, (bytes, kind, is_shown)) in cases.into_iter().enumerate() {
            let file = whole(send(&store, &upload(nth), bytes, 200 << 10, at(0)));
            assert_eq!(file.kind, kind, "{nth}");
            assert_eq!(
                (file.wide, file.high),
                if is_shown { (1170, 2532) } else { (0, 0) }
            );
            assert_eq!(
                store.give("team", &file.id, false).unwrap().shown.is_some(),
                is_shown
            );
        }

        // A small version is a picture beside the picture, under its id.
        let small = |upload: &str, bytes: &[u8]| {
            let print = print_of(bytes);
            let piece = Piece {
                team_ref: "team",
                by: Sender::Account("kim", &print),
                upload,
                named: None,
                is_small: true,
                size: bytes.len() as u64,
                at: 0,
                bytes,
            };
            store.take(&piece, at(0))
        };
        let id = whole(small(&upload(0), &picture)).id;
        assert!(store.new_ones("team", std::slice::from_ref(&id)).unwrap()[0].small);
        assert!(store.give("team", &id, true).is_ok());
        assert!(small(&upload(1), b"no picture").is_err());
        assert!(small(&upload(3), &vec![0; 300 << 10]).is_err());
    }

    #[test]
    fn a_file_that_did_not_come_as_it_was_sent_begins_anew() {
        let data = scratch("broken");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let print = print_of(b"right");
        let piece = |bytes: &'static [u8]| Piece {
            team_ref: "team",
            by: Sender::Account("kim", &print),
            upload: "00000000-0000-0000-0000-000000000001",
            named: None,
            is_small: false,
            size: 5,
            at: 0,
            bytes,
        };
        assert_eq!(
            reason(&store.take(&piece(b"wrong"), at(0)).unwrap_err()),
            "not_as_sent"
        );
        assert_eq!(
            given(&store, &whole(store.take(&piece(b"right"), at(0))).id),
            b"right"
        );
    }

    /// Nobody knows the id of a file of another tool before it is here, though they know the team and what the tool calls the file: another server
    /// gives it another.
    #[test]
    fn a_file_that_the_server_fetches_has_an_id_that_nobody_can_tell_before() {
        let piece = Piece {
            team_ref: "harbour",
            by: Sender::Server,
            upload: "jira\n1",
            named: None,
            is_small: false,
            size: 2,
            at: 0,
            bytes: b"hi",
        };
        let (one, two) = (scratch("id-one"), scratch("id-two"));
        let id = |data: &Path| {
            let store = Store::open(data, &setting(Most::DEFAULT)).unwrap();
            whole(store.take(&piece, at(0))).id
        };
        let first = id(&one);
        assert_eq!(id(&one), first, "the same after a start");
        assert_ne!(id(&two), first);
    }

    /// What cannot be looked at is not away.
    #[test]
    fn a_file_is_surely_away_only_where_the_servers_own_place_is_there() {
        let data = scratch("surely");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let piece = Piece {
            team_ref: "harbour",
            by: Sender::Server,
            upload: "a",
            named: None,
            is_small: false,
            size: 2,
            at: 0,
            bytes: b"hi",
        };
        let (team, id) = ("harbour", whole(store.take(&piece, at(0))).id);
        let ids = || [id.clone(), "00000000000000aa".to_owned()];
        let lacks = |store: &Store| {
            let said = store.marked(team, ids().into(), (true, false));
            said.map(|said| said.not_here)
        };
        assert_eq!(lacks(&store).unwrap(), BTreeSet::from([ids()[1].clone()]));
        let (there, away) = (store.root.clone(), store.root.with_extension("away"));
        fs::rename(&there, &away).unwrap();
        assert!(lacks(&store).is_err());
        fs::create_dir(&there).unwrap();
        assert!(lacks(&store).is_err());
        fs::remove_dir(&there).unwrap();
        fs::rename(&away, &there).unwrap();
        assert_eq!(lacks(&store).unwrap(), BTreeSet::from([ids()[1].clone()]));
    }

    #[test]
    fn what_the_server_fetches_counts_for_nobody_and_leaves_people_room() {
        let data = scratch("fetched");
        let most = Most {
            file: 1000,
            team: 1000,
            hour: 1,
        };
        let store = Store::open(&data, &Setting { at: At::Data, most }).unwrap();
        let bytes = [7_u8; 600];
        let piece = |upload: &'static str, size: usize, at: usize, end: usize| Piece {
            team_ref: "harbour",
            by: Sender::Server,
            upload,
            named: None,
            is_small: false,
            size: size as u64,
            at: at as u64,
            bytes: &bytes[at..end],
        };
        assert_eq!(store.room("harbour").unwrap(), 900);
        assert_eq!(
            store.take(&piece("a/1", 600, 0, 400), at(0)).unwrap(),
            Came::Far(400)
        );
        // It broke off, and begins anew: what is here already is passed over.
        assert_eq!(
            store.take(&piece("a/1", 600, 0, 200), at(0)).unwrap(),
            Came::Far(400)
        );
        let whole = store.take(&piece("a/1", 600, 200, 600), at(0)).unwrap();
        let Came::Whole(is) = whole.clone() else {
            panic!("not whole");
        };
        assert_eq!(
            is.print,
            format!("sha256:{}", brigade_core::hash::sha256_hex_of(&bytes))
        );
        assert_eq!(store.take(&piece("a/1", 600, 0, 200), at(0)).unwrap(), whole);

        assert_eq!(store.room("harbour").unwrap(), 300);
        let refused = store.take(&piece("a/2", 301, 0, 301), at(0)).unwrap_err();
        assert!(format!("{refused:?}").contains("team_full"), "{refused:?}");
        let Came::Whole(another) = store.take(&piece("a/3", 300, 0, 300), at(0)).unwrap() else {
            panic!("not whole");
        };
        assert_ne!(another.id, is.id);
    }

    #[test]
    fn what_has_no_room_is_refused_before_any_of_it_is_kept() {
        let data = scratch("room");
        let most = Most {
            file: 100,
            team: 250,
            hour: 150,
        };
        let store = Store::open(&data, &setting(most)).unwrap();
        let of =
            |long: usize, nth: usize, seconds| send(&store, &upload(nth), &vec![1; long], 60, at(seconds));
        assert_eq!(
            of(101, 1, 0).unwrap_err().message,
            "The largest file this server takes is 100 bytes."
        );
        whole(of(100, 2, 0));
        // The person's hour, and how long until the first of theirs is an hour old.
        let refused = of(60, 4, 1200).unwrap_err();
        assert_eq!(
            (reason(&refused), refused.retry_after_ms),
            ("files_an_hour", Some(2_400_000))
        );
        whole(of(100, 3, 3700));
        // The team's room, for whoever it is: what is half there holds the rest of its room.
        assert_eq!(reason(&of(100, 5, 8000).unwrap_err()), "team_full");
        let print = print_of(&[2; 40]);
        let announced = Piece {
            team_ref: "team",
            by: Sender::Account("lee", &print),
            upload: "00000000-0000-0000-0000-000000000006",
            named: None,
            is_small: false,
            size: 40,
            at: 0,
            bytes: &[2; 10],
        };
        assert_eq!(store.take(&announced, at(8000)).unwrap(), Came::Far(10));
        assert_eq!(reason(&of(20, 7, 8300).unwrap_err()), "team_full");
        // A server that starts again has counted the same.
        drop(store);
        let again = Store::open(&data, &setting(most)).unwrap();
        assert_eq!(
            reason(&send(&again, &upload(8), &[1; 50], 60, at(19_000)).unwrap_err()),
            "team_full"
        );
        whole(send(&again, &upload(8), &[1; 40], 60, at(19_000)));
    }

    /// A team's files and the days that go by, as the server looks at them: once a day, with a clock that the test moves.
    struct Days {
        store: Store,
        day: i64,
        /// Those that a work item has.
        named: BTreeSet<String>,
    }

    impl Days {
        fn go_to(&mut self, day: i64) {
            while self.day < day {
                self.day += 1;
                assert!(self.store.night(at(self.day * DAY)).unwrap());
                self.store.a_night("team", &self.named).unwrap();
            }
        }

        fn add(&mut self, nth: usize) -> String {
            let bytes = [7, u8::try_from(nth).unwrap()];
            let id = whole(send(&self.store, &upload(nth), &bytes, 9, at(self.day * DAY))).id;
            self.named.insert(id.clone());
            id
        }

        fn is_here(&self, id: &str) -> bool {
            self.store.give("team", id, false).is_ok()
        }
    }

    fn days(data: &Path) -> Days {
        let store = Store::open(data, &setting(Most::DEFAULT)).unwrap();
        assert!(!store.night(at(0)).unwrap());
        Days {
            store,
            day: 0,
            named: BTreeSet::new(),
        }
    }

    #[test]
    fn a_removed_file_is_kept_for_30_days_and_then_deleted() {
        let data = scratch("thirty");
        let mut days = days(&data);
        let (kept, back, gone) = (days.add(1), days.add(2), days.add(3));
        days.go_to(50);
        // Removed on the fiftieth day, right before the night of the next.
        days.named = BTreeSet::from([kept.clone()]);
        days.go_to(79);
        assert!([&kept, &back, &gone].into_iter().all(|id| days.is_here(id)));
        // Put back on day 29, it is whole and stays: the old count is over.
        days.store.holds("team", &back).unwrap();
        days.named.insert(back.clone());
        days.go_to(80);
        assert!(days.is_here(&gone), "30 days are not over");
        days.go_to(81);
        assert!(!days.is_here(&gone));
        assert_eq!(reason(&days.store.holds("team", &gone).unwrap_err()), "file_gone");
        days.go_to(200);
        assert!(days.is_here(&back) && days.is_here(&kept));
        // Removed again, it has all of its days again.
        days.named.remove(&back);
        days.go_to(230);
        assert!(days.is_here(&back));
        days.go_to(231);
        assert!(!days.is_here(&back) && days.is_here(&kept));
    }

    /// The night reads the board first and looks at the files after: one that somebody puts on a work item in between is
    /// not in what it read.
    #[test]
    fn a_file_that_is_put_back_while_the_night_is_at_work_stays() {
        let data = scratch("in-between");
        let mut days = days(&data);
        let (back, new) = (days.add(1), days.add(2));
        days.named.clear();
        days.go_to(30);
        days.store.holds("team", &back).unwrap();
        days.store.new_ones("team", std::slice::from_ref(&new)).unwrap();
        days.go_to(31);
        assert!(days.is_here(&back) && days.is_here(&new));
    }

    #[test]
    fn a_count_that_is_lost_begins_anew_and_one_is_kept_over_a_start() {
        let data = scratch("lost-count");
        let mut before = days(&data);
        let gone = before.add(1);
        before.named.clear();
        before.go_to(20);
        let day = before.day;
        drop(before);
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let mut days = Days {
            store,
            day,
            named: BTreeSet::new(),
        };
        days.go_to(30);
        assert!(days.is_here(&gone));
        // The counts and the day of the last night are lost: nothing goes before 30 days more.
        let day = days.day;
        drop(days);
        fs::remove_file(data.join(FILES).join(named("team")).join(NIGHTS)).unwrap();
        fs::remove_file(data.join(FILES).join(NIGHT)).unwrap();
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        assert!(!store.night(at(day * DAY)).unwrap());
        let mut days = Days {
            store,
            day,
            named: BTreeSet::new(),
        };
        days.go_to(60);
        assert!(days.is_here(&gone));
        days.go_to(61);
        assert!(!days.is_here(&gone));
    }

    #[test]
    fn a_data_directory_from_an_older_copy_brings_no_old_count() {
        let data = scratch("old-copy");
        let mut days = days(&data);
        let file = days.add(1);
        days.named.clear();
        days.go_to(30);
        // What the copy has of the files: the board without this one, and which folder they are in.
        let place = fs::read(data.join(PLACE)).unwrap();
        days.store.holds("team", &file).unwrap();
        days.named.insert(file.clone());
        days.go_to(40);
        fs::write(data.join(PLACE), place).unwrap();
        days.named.clear();
        days.go_to(70);
        assert!(days.is_here(&file));
        days.store.remove("team").unwrap();
        assert!(!days.is_here(&file) && days.store.teams().is_empty() && !days.store.has_team("team"));
    }

    #[test]
    fn a_data_directory_from_before_the_first_file_finds_the_files_again() {
        let data = scratch("before-files");
        let elsewhere = scratch("before-files-elsewhere");
        for folder in [None, Some(elsewhere.to_path_buf())] {
            let setting = Setting {
                at: folder.clone().map_or(At::Data, At::Folder),
                most: Most::DEFAULT,
            };
            let store = Store::open(&data, &setting).unwrap();
            // Nothing was ever kept, so there is nothing to find.
            drop(store);
            assert!(Store::of(&data).unwrap().is_none());
            let before = fs::read(data.join(PLACE)).unwrap();
            let store = Store::open(&data, &setting).unwrap();
            whole(send(&store, &upload(1), b"kept", 9, at(0)));
            drop(store);

            fs::write(data.join(PLACE), before).unwrap();
            let found = Store::of(&data).unwrap().unwrap();
            assert!(found.has_team("team"));
            drop(found);
            // One that a start has seen is asked for by the next.
            let root = folder.unwrap_or_else(|| data.join(FILES));
            let away = root.with_extension("away");
            fs::rename(&root, &away).unwrap();
            assert!(Store::open(&data, &setting).is_err());
            assert!(!root.exists());
            fs::remove_dir_all(away).unwrap();
            fs::remove_file(data.join(PLACE)).unwrap();
        }
    }

    #[test]
    fn a_night_is_counted_once_a_day_and_not_by_a_clock_that_is_wrong() {
        let data = scratch("clock");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        for (seconds, is_one) in [
            (0, false),
            (DAY - 1, false),
            (DAY, true),
            (DAY + 1, false),
            // A year ahead is one night, and so is all the time that the server was off.
            (365 * DAY, true),
            // Back again, the clock is counted from there.
            (2 * DAY, false),
            (3 * DAY - 1, false),
            (3 * DAY, true),
        ] {
            assert_eq!(store.night(at(seconds)).unwrap(), is_one, "{seconds}");
        }
    }

    #[test]
    fn a_server_does_not_start_on_another_folder_than_its_files_are_in() {
        let data = scratch("place");
        let (first, second) = (data.join("first"), data.join("second"));
        let on = |folder: &Path| {
            let setting = Setting {
                at: At::Folder(folder.to_owned()),
                most: Most::DEFAULT,
            };
            Store::open(&data, &setting)
        };
        let refused = |folder: &Path| on(folder).err().unwrap();
        assert!(Store::of(&data).unwrap().is_none());
        // While nothing was kept, the place is free.
        drop(on(&first).unwrap());
        let store = on(&second).unwrap();
        assert!(refused(&second).contains("another server keeps its files in"));
        let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
        drop(store);
        let why = refused(&first);
        assert!(
            why.contains("second, and not in") && why.contains("first."),
            "{why}"
        );
        // Moved by hand, it is the same folder. One that is not there, such as a disk that is not mounted, is not, and none
        // is made in its place.
        let third = data.join("third");
        fs::rename(&second, &third).unwrap();
        let why = refused(&second);
        assert!(
            why.starts_with("the files of this server's work items are not in"),
            "{why}"
        );
        assert!(!second.exists());
        assert_eq!(given(&on(&third).unwrap(), &file.id), b"one");
        assert_eq!(given(&Store::of(&data).unwrap().unwrap(), &file.id), b"one");
        // The way on when the files are lost, which the sentence says.
        fs::remove_file(data.join(PLACE)).unwrap();
        let fourth = on(&data.join("fourth")).unwrap();
        assert!(fourth.give("team", &file.id, false).is_err());
    }

    /// A process that is being started beside it has such a copy, until it runs its own program.
    #[test]
    fn a_store_that_ends_is_free_though_a_copy_of_its_open_lock_is_left() {
        let data = scratch("let-go");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let copy = store._lock.0.try_clone().unwrap();
        assert!(Store::open(&data, &setting(Most::DEFAULT)).is_err());
        drop(store);
        assert!(Store::open(&data, &setting(Most::DEFAULT)).is_ok());
        drop(copy);
    }

    #[test]
    fn a_copy_of_a_data_directory_has_no_hold_on_the_files_of_the_first() {
        for is_apart in [false, true] {
            let both = scratch(if is_apart { "copy-apart" } else { "copy" });
            let (live, copy, apart) = (both.join("live"), both.join("copy"), both.join("apart"));
            make_directory(&live).unwrap();
            make_directory(&copy).unwrap();
            let setting = Setting {
                at: if is_apart { At::Folder(apart) } else { At::Data },
                most: Most::DEFAULT,
            };
            let store = Store::open(&live, &setting).unwrap();
            let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
            fs::copy(live.join(PLACE), copy.join(PLACE)).unwrap();
            // Neither while the server runs nor when it is off: a team that is removed from the copy keeps its files here.
            assert!(Store::of(&copy).is_err());
            drop(store);
            assert!(Store::of(&copy).is_err());
            assert_eq!(given(&Store::of(&live).unwrap().unwrap(), &file.id), b"one");
        }
    }

    fn far(s3: &StandIn) -> Setting {
        Setting {
            at: At::Bucket(s3.bucket("files").address.clone()),
            most: Most::DEFAULT,
        }
    }

    /// A server on `data` that keeps its files in the stand-in's bucket.
    fn open_far(data: &Path, s3: &StandIn) -> Result<Store, String> {
        let setting = far(s3);
        let shelf = Shelf::far(s3.bucket("files"), &setting.at.root(data));
        Store::on(data, &setting, shelf, true)
    }

    fn near(data: &Path) -> usize {
        fs::read_dir(data.join(STATE).join("near")).unwrap().count()
    }

    #[test]
    fn a_bucket_has_the_whole_files_and_the_disk_those_that_were_asked_for_last() {
        let (data, s3) = (scratch("far"), StandIn::start());
        let store = open_far(&data, &s3).unwrap();
        assert_eq!(
            store.says(),
            "the files on the work items are in s3://stand-in/files"
        );
        let files: Vec<String> = (1..=3_u8)
            .map(|nth| whole(send(&store, &upload(nth.into()), &[nth; 60], 25, at(0))).id)
            .collect();
        let name = |id: &str| format!("files/{}/{id}", named("team"));
        assert!(files.iter().all(|id| s3.versions(&name(id)) == 1));
        // The stand-in for a gigabyte is 100 bytes: one file of 60.
        assert_eq!(near(&data), 1);
        for (id, nth) in files.iter().zip(1_u8..) {
            assert_eq!(given(&store, id), [nth; 60]);
        }
        assert_eq!(near(&data), 1);
        // A second look at the last needs no bucket.
        s3.forbid("GET");
        assert_eq!(given(&store, &files[2]), [3; 60]);
        assert!(store.give("team", &files[0], false).is_err());
        s3.allow();

        // Started again, also on a disk that is new: which files there are, the bucket says.
        drop(store);
        fs::remove_dir_all(data.join(STATE)).unwrap();
        let store = open_far(&data, &s3).unwrap();
        assert_eq!((store.teams(), near(&data)), (vec!["team".to_owned()], 0));
        assert_eq!(given(&store, &files[0]), [1; 60]);
        let piece = store.piece("team", &files[1], 50).unwrap();
        assert_eq!((piece.0.size, piece.1), (60, vec![2; 10]));

        // What no work item names goes, and its bytes with it, on the server's disk too.
        let named_ones = BTreeSet::from([files[1].clone(), files[2].clone()]);
        for night in 1..=KEPT_NIGHTS {
            assert_eq!(
                store.a_night("team", &named_ones).unwrap(),
                usize::from(night == KEPT_NIGHTS)
            );
        }
        assert!(store.give("team", &files[0], false).is_err());
        assert_eq!(
            (s3.versions(&name(&files[0])), s3.versions(&name(&files[1]))),
            (0, 1)
        );
        assert_eq!(held(&store.team("team").unwrap()).bytes, 120);

        store.remove("team").unwrap();
        assert_eq!(s3.names(), ["files/mark", "files/server"]);
        assert_eq!((s3.versions("files/mark"), s3.versions("files/server")), (1, 1));
        assert!(!store.has_team("team"));
    }

    #[test]
    fn a_file_that_the_bucket_did_not_take_is_sent_again_and_one_whose_answer_was_lost_is_there() {
        let (data, s3) = (scratch("far-lost"), StandIn::start());
        let store = open_far(&data, &s3).unwrap();
        whole(send(&store, &upload(1), b"first", 9, at(0)));
        s3.forbid("PUT");
        assert!(send(&store, &upload(2), b"second", 9, at(0)).is_err());
        s3.allow();
        let id = whole(send(&store, &upload(2), b"second", 9, at(0))).id;
        assert_eq!(given(&store, &id), b"second");
        // The bucket has it, and this server heard nothing of that.
        s3.lose_the_next();
        let id = whole(send(&store, &upload(3), b"third", 9, at(0))).id;
        assert_eq!(given(&store, &id), b"third");
        assert_eq!(
            fs::read_dir(data.join(STATE).join(named("team")).join(COMING))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn a_copy_of_the_data_directory_that_is_put_back_brings_no_count_of_a_bucket() {
        let (both, s3) = (scratch("far-back"), StandIn::start());
        let (live, copy) = (both.join("live"), both.join("copy"));
        make_directory(&live).unwrap();
        let store = open_far(&live, &s3).unwrap();
        let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
        for _ in 1..KEPT_NIGHTS {
            assert_eq!(store.a_night("team", &BTreeSet::new()).unwrap(), 0);
        }
        let mut copies = std::process::Command::new("cp");
        copies.arg("-Rp").arg(&live).arg(&copy);
        assert!(
            brigade_scratch::start(&mut copies)
                .unwrap()
                .wait()
                .unwrap()
                .success()
        );
        // Put on a work item again after the copy: its days begin anew.
        store.holds("team", &file.id).unwrap();
        drop(store);
        fs::remove_dir_all(&live).unwrap();
        fs::rename(&copy, &live).unwrap();
        let store = open_far(&live, &s3).unwrap();
        assert_eq!(store.a_night("team", &BTreeSet::new()).unwrap(), 0);
        assert_eq!(given(&store, &file.id), b"one");
    }

    #[test]
    fn a_server_that_had_files_in_a_bucket_starts_while_s3_is_away() {
        let (data, s3) = (scratch("far-away"), StandIn::start());
        s3.stumble(100);
        // One that never had any is told at once.
        assert!(open_far(&data, &s3).is_err());
        s3.stumble(0);
        let store = open_far(&data, &s3).unwrap();
        let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
        assert!(!store.night(at(0)).unwrap());
        drop(store);
        s3.stumble(100);
        let store = open_far(&data, &s3).unwrap();
        assert!(store.give("team", &file.id, false).is_err() && store.night(at(DAY)).is_err());
        s3.stumble(0);
        assert_eq!(given(&store, &file.id), b"one");
        assert!(store.night(at(DAY)).unwrap());
        assert_eq!(s3.versions("files/server"), 1);
        drop(store);
        // So it does when only a part of it is away, or of the rights: the mark comes, and what is asked after it does not.
        for (day, not) in (2..).zip(["PUT", "GET list-type", "HEAD", "GET"]) {
            s3.forbid(not);
            let store = open_far(&data, &s3).unwrap_or_else(|why| panic!("{not}: {why}"));
            assert!(store.night(at(day * DAY)).is_err(), "{not}");
            s3.allow();
            assert_eq!(given(&store, &file.id), b"one");
            assert!(store.night(at(day * DAY)).unwrap(), "{not}");
        }
        for calls in 1..6 {
            s3.stumble_after(calls);
            let store = open_far(&data, &s3).unwrap_or_else(|why| panic!("after {calls}: {why}"));
            s3.stumble(0);
            assert_eq!(given(&store, &file.id), b"one");
        }
    }

    /// A count is what the bucket has of it, also when S3 fails in the moment that a file is put back.
    #[test]
    fn a_file_that_is_put_back_while_s3_stumbles_has_its_30_days() {
        let (data, s3) = (scratch("far-spare"), StandIn::start());
        let store = open_far(&data, &s3).unwrap();
        let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
        for _ in 1..KEPT_NIGHTS {
            assert_eq!(store.a_night("team", &BTreeSet::new()).unwrap(), 0);
        }
        s3.forbid("PUT");
        assert!(store.holds("team", &file.id).is_err());
        s3.allow();
        store.holds("team", &file.id).unwrap();
        drop(store);
        let store = open_far(&data, &s3).unwrap();
        assert_eq!(store.a_night("team", &BTreeSet::new()).unwrap(), 0);
        assert_eq!(given(&store, &file.id), b"one");
        drop(store);
    }

    /// One that started without S3 looks at what a start looks at once S3 answers: whose files are there, and who came after it.
    #[test]
    fn a_server_that_started_without_s3_looks_before_it_deletes() {
        let (both, s3) = (scratch("far-later"), StandIn::start());
        let (live, copy) = (both.join("live"), both.join("copy"));
        make_directory(&live).unwrap();
        make_directory(&copy).unwrap();
        let first = open_far(&live, &s3).unwrap();
        whole(send(&first, &upload(1), b"one", 9, at(0)));
        assert!(!first.night(at(0)).unwrap());
        drop(first);
        // Also when the role may not go in any more: messages and boards do not wait for that.
        s3.forbid("GET");
        let first = open_far(&live, &s3).unwrap();
        s3.allow();
        let (mark, bucket) = (first.place.mark.clone(), s3.bucket("files"));
        bucket.write(MARK, "another").unwrap();
        assert!(!first.night(at(DAY)).unwrap());
        bucket.write(MARK, &mark).unwrap();
        // Another started an hour after it.
        let later = format!("/other\nhost\n{}-0", crate::note::now().0 / 1_000_000_000 + 3600);
        bucket.write(WHOSE, &later).unwrap();
        assert!(!first.night(at(DAY)).unwrap());
        assert_eq!(bucket.text(WHOSE).unwrap(), later);
        drop(first);
        // A copy that knows of an older start does not take the files for its own.
        let old = fs::read(live.join(PLACE)).unwrap();
        drop(open_far(&live, &s3).unwrap());
        let whose = |place: &[u8]| {
            let place: Place = serde_json::from_slice(place).unwrap();
            whose_is(
                &own(&live, &Shelf::far(s3.bucket("files"), &live)).unwrap(),
                place.start.as_deref(),
            )
        };
        assert_eq!(
            bucket.text(WHOSE).unwrap(),
            whose(&fs::read(live.join(PLACE)).unwrap())
        );
        assert_ne!(bucket.text(WHOSE).unwrap(), whose(&old));
    }

    /// Back where the files were before, what was deleted since is there still: it goes in the first night, and what a work item has does
    /// not. A team that was removed since is named.
    #[test]
    fn a_move_back_brings_no_deleted_file_back() {
        let (data, s3) = (scratch("move-back"), StandIn::start());
        let folder = setting(Most::DEFAULT);
        let store = Store::open(&data, &folder).unwrap();
        let ids: Vec<String> = (1..=3)
            .map(|nth| whole(send(&store, &upload(nth), upload(nth).as_bytes(), 9, at(0))).id)
            .collect();
        let gone = data.join(FILES).join(named("gone"));
        make_directory(&gone).unwrap();
        fs::write(gone.join(TEAM), "gone").unwrap();
        let to = far(&s3).at;
        store
            .copy_to(&data, &to, Shelf::far(s3.bucket("files"), &to.root(&data)))
            .unwrap();
        drop(store);
        let store = open_far(&data, &s3).unwrap();
        for lost in &ids[1..] {
            store.shelf.delete(&named("team"), lost).unwrap();
        }
        store.remove("gone").unwrap();
        let said = store
            .copy_to(&data, &At::Data, At::Data.shelf(&data).unwrap())
            .unwrap();
        assert!(
            said.contains("files of the team gone, of which s3://stand-in/files has none"),
            "{said}"
        );
        drop(store);
        let store = Store::open(&data, &folder).unwrap();
        // The second was lost and not deleted: a work item has it.
        let has = BTreeSet::from([ids[0].clone(), ids[1].clone()]);
        assert_eq!(store.a_night("team", &has).unwrap(), 1);
        assert_eq!(given(&store, &ids[1]), upload(2).as_bytes());
        assert!(store.give("team", &ids[2], false).is_err());
        drop(store);
    }

    #[test]
    fn a_bucket_is_one_servers_and_the_last_that_started_on_it_deletes() {
        let (both, s3) = (scratch("far-two"), StandIn::start());
        let (live, copy) = (both.join("live"), both.join("copy"));
        make_directory(&live).unwrap();
        make_directory(&copy).unwrap();
        let store = open_far(&live, &s3).unwrap();
        assert!(
            open_far(&live, &s3)
                .err()
                .unwrap()
                .contains("another server keeps its files in")
        );
        let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
        assert!(!store.night(at(0)).unwrap());
        assert!(store.night(at(DAY)).unwrap());
        fs::copy(live.join(PLACE), copy.join(PLACE)).unwrap();
        let second = open_far(&copy, &s3).unwrap();
        assert_eq!(given(&second, &file.id), b"one");
        assert!(!store.night(at(2 * DAY)).unwrap());
        // Started again, the first has it back.
        drop(store);
        let store = open_far(&live, &s3).unwrap();
        assert!(store.night(at(3 * DAY)).unwrap());
        assert!(!second.night(at(0)).unwrap() && !second.night(at(DAY)).unwrap());

        // Another prefix has not its files, and neither has the folder in the data directory.
        drop(store);
        let why = Store::open(&live, &setting(Most::DEFAULT)).err().unwrap();
        assert!(
            why.contains("are in s3://stand-in/files, and not in") && why.contains("--move-files"),
            "{why}"
        );
        let other = far(&s3);
        let shelf = Shelf::far(s3.bucket("others"), &other.at.root(&live));
        assert!(Store::on(&live, &other, shelf, true).is_err());
        assert!(s3.names().iter().all(|name| name.starts_with("files/")));
    }

    #[test]
    fn the_files_move_to_a_bucket_and_back_and_what_broke_off_goes_on() {
        let (data, s3) = (scratch("move"), StandIn::start());
        let folder = setting(Most::DEFAULT);
        let store = Store::open(&data, &folder).unwrap();
        let files: Vec<String> = (1..=3)
            .map(|nth| whole(send(&store, &upload(nth), upload(nth).as_bytes(), 9, at(0))).id)
            .collect();
        let empty = whole(send(&store, &upload(4), b"", 9, at(0))).id;
        store.night(at(0)).unwrap();
        store
            .a_night("team", &BTreeSet::from([files[0].clone()]))
            .unwrap();
        let to = far(&s3).at;
        let shelf = || Shelf::far(s3.bucket("files"), &to.root(&data));
        assert!(
            Store::move_to(&data, &to)
                .unwrap_err()
                .contains("another server keeps its files in")
        );

        s3.lose_after(2);
        assert!(store.copy_to(&data, &to, shelf()).is_err());
        s3.allow();
        // Until all are there, the server starts where they were, and nowhere else.
        assert!(open_far(&data, &s3).is_err());
        let said = store.copy_to(&data, &to, shelf()).unwrap();
        assert!(
            said.starts_with("4 files of 1 teams are in s3://stand-in/files."),
            "{said}"
        );
        drop(store);
        assert!(
            Store::open(&data, &folder)
                .err()
                .unwrap()
                .contains("s3://stand-in/files, and not in")
        );

        let store = open_far(&data, &s3).unwrap();
        for (nth, id) in files.iter().enumerate() {
            assert_eq!(given(&store, id), upload(nth + 1).as_bytes());
        }
        assert_eq!(given(&store, &empty), b"");
        // The nights went along.
        assert_eq!(held(&store.team("team").unwrap()).nights.len(), 3);
        assert!(store.night(at(DAY)).unwrap());

        // Back into a folder of its own, but into none that another server has.
        let other = scratch("move-other");
        drop(Store::open(&other, &folder).unwrap());
        let theirs = At::Folder(other.join(FILES));
        let why = store
            .copy_to(&data, &theirs, theirs.shelf(&data).unwrap())
            .unwrap_err();
        assert!(why.contains("another server's files"), "{why}");
        let apart = At::Folder(data.join("apart"));
        store.copy_to(&data, &apart, apart.shelf(&data).unwrap()).unwrap();
        drop(store);
        let back = Store::of(&data).unwrap().unwrap();
        assert_eq!(given(&back, &files[2]), upload(3).as_bytes());
        // Both places that were left are refused, until the files are moved there again.
        assert!(open_far(&data, &s3).is_err() && Store::open(&data, &folder).is_err());
        back.copy_to(&data, &At::Data, At::Data.shelf(&data).unwrap())
            .unwrap();
        drop(back);
        assert_eq!(
            given(&Store::open(&data, &folder).unwrap(), &files[2]),
            upload(3).as_bytes()
        );
        assert!(open_far(&data, &s3).is_err());
    }

    #[test]
    fn a_place_is_tried_before_it_is_used() {
        let (data, s3) = (scratch("check"), StandIn::start());
        let tried = || check_on(&Shelf::far(s3.bucket("files"), &data));
        assert!(
            tried()
                .unwrap()
                .ends_with("one was written, listed, read and deleted")
        );
        s3.forbid("DELETE versionId");
        assert!(tried().unwrap().contains("s3:DeleteObjectVersion"));
        s3.forbid("DELETE");
        assert!(
            tried()
                .unwrap_err()
                .contains("deleting did not work (s3:DeleteObject on")
        );
        assert_eq!(s3.names().len(), 1);
        s3.allow();
        // What that one had to leave there goes with the next.
        assert!(tried().is_ok());
        assert_eq!(s3.names(), Vec::<String>::new());
        s3.forbid("GET list-type");
        assert!(tried().unwrap_err().contains("s3:ListBucket on stand-in"));
        s3.allow();
        s3.forbid("GET object");
        assert!(tried().unwrap_err().contains("s3:GetObject on stand-in/files/*"));
        s3.forbid("PUT");
        assert!(tried().unwrap_err().contains("s3:PutObject on stand-in/files/*"));
        assert!(
            check(&At::Folder(data.to_path_buf()))
                .unwrap()
                .starts_with("files can be kept in")
        );
        assert!(check(&At::Folder(data.join("none"))).is_err());
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
    }
}
