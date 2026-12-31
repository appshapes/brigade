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
//! - What is counted of the files is beside them and not in the data directory, which can be put back from a copy that knows
//!   nothing of what was done since.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::change::valid_id;
use brigade_board::files::{FileFields, valid_print};
use brigade_core::hash::{sha256_hex, sha256_hex_of};
use brigade_core::{Error, Timestamp, picture};
use nix::sys::statvfs::statvfs;
use ring::digest::{Context, SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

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

/// How many bytes of a file are read at once.
const READ_BYTES: usize = 128 << 10;

/// What the operator set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// The folder, where it is not the one in the data directory.
    pub folder: Option<PathBuf>,
    /// The most bytes of a file, of a team's files, and of those that somebody adds in an hour.
    pub most: Most,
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
    /// Whether a file was ever kept there. Before that, nothing can be lost from sight.
    is_used: bool,
}

/// What the server read of a file's bytes as it came.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Facts {
    size: u64,
    kind: String,
    print: String,
    wide: u32,
    high: u32,
}

/// A team's files.
struct Team {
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

pub struct Store {
    root: PathBuf,
    /// Held as long as the server uses the folder.
    _lock: File,
    place_at: PathBuf,
    place: Place,
    is_used: AtomicBool,
    pub most: Most,
    teams: Mutex<HashMap<String, Arc<Mutex<Team>>>>,
    added: Mutex<Added>,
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

fn make_directory(path: &Path) -> std::io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

fn sync_directory(path: &Path) -> std::io::Result<()> {
    File::open(path)?.sync_all()
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Writes a small file beside its name and moves it into place, so that one with that name is always whole.
fn write(path: &Path, content: &[u8]) -> std::io::Result<()> {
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

/// Two servers on one folder would each delete what the other's work items have.
fn lock(root: &Path) -> Result<File, String> {
    let failed = |error: std::io::Error| format!("{} could not be used for files: {error}", root.display());
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(root.join(LOCK));
    let file = file.map_err(failed)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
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
fn id_in(name: &str) -> Option<&str> {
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
fn facts(path: &Path) -> std::io::Result<Facts> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    let first = first_of(&file)?;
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
        let folder = store.root.join(named(team_ref));
        let mut bytes = 0;
        for within in [folder.clone(), folder.join(COMING)] {
            match fs::read_dir(&within) {
                Ok(all) => {
                    for one in all {
                        let one = one.map_err(|error| failed(&error))?;
                        let about = one.metadata().map_err(|error| failed(&error))?;
                        let is_one = about.is_file() && id_in(&one.file_name().to_string_lossy()).is_some();
                        bytes += if is_one { about.len() } else { 0 };
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(failed(&error)),
            }
        }
        let nights = read(&folder.join(NIGHTS)).unwrap_or_default();
        Ok(Self {
            folder,
            nights,
            known: HashMap::new(),
            bytes,
            coming: HashMap::new(),
        })
    }

    fn write_nights(&self) -> Result<(), Error> {
        let text = serde_json::to_vec(&self.nights).map_err(|error| failed(&error.into()))?;
        write(&self.folder.join(NIGHTS), &text).map_err(|error| failed(&error))
    }

    /// What a file is that is here: read once, because reading one takes as long as it is large.
    fn is(&mut self, id: &str, is_small: bool) -> std::io::Result<Facts> {
        let name = name_of(id, is_small);
        if let Some(is) = self.known.get(&name) {
            return Ok(is.clone());
        }
        let is = facts(&self.folder.join(&name))?;
        self.known.insert(name, is.clone());
        Ok(is)
    }

    fn has(&self, id: &str, is_small: bool) -> bool {
        self.folder.join(name_of(id, is_small)).is_file()
    }

    /// Deletes a file with its small version.
    fn delete(&mut self, id: &str) -> std::io::Result<()> {
        for name in [name_of(id, true), name_of(id, false)] {
            let path = self.folder.join(name);
            let size = fs::metadata(&path).map_or(0, |about| about.len());
            match fs::remove_file(&path) {
                Ok(()) => self.bytes = self.bytes.saturating_sub(size),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// What a whole file is that no work item names yet, as a change says it.
    fn fields(&self, id: &str, facts: &Facts) -> FileFields {
        let number = |number: u64| i64::try_from(number).unwrap_or(i64::MAX);
        FileFields {
            id: id.to_owned(),
            size: number(facts.size),
            kind: facts.kind.clone(),
            print: facts.print.clone(),
            wide: facts.wide.into(),
            high: facts.high.into(),
            small: facts.wide > 0 && self.has(id, true),
            ..FileFields::default()
        }
    }
}

impl Store {
    /// The files' folder of a server, made on its first start.
    ///
    /// # Errors
    /// A sentence for the operator, when it cannot be made, or is not the one that the server's files are in.
    pub fn open(data: &Path, setting: &Setting) -> Result<Self, String> {
        let root = setting.folder.clone().unwrap_or_else(|| data.join(FILES));
        let failed =
            |error: std::io::Error| format!("{} could not be used for files: {error}", root.display());
        let place_at = data.join(PLACE);
        let noted = read::<Place>(&place_at);
        let there = match fs::read_to_string(root.join(MARK)) {
            Ok(mark) => Some(mark),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(failed(error)),
        };
        // Refused before anything is made: a folder that is made where another belongs would stand in its way.
        if let Some(noted) = noted.as_ref().filter(|noted| noted.is_used)
            && there.as_ref() != Some(&noted.mark)
        {
            let before = noted.folder.clone().unwrap_or_else(|| data.join(FILES));
            let what = if before == root {
                format!(
                    "the files of this server's work items are not in {}",
                    root.display()
                )
            } else {
                format!(
                    "the files of this server's work items are in {}, and not in {}",
                    before.display(),
                    root.display()
                )
            };
            return Err(format!(
                "{what}. If a disk is not there, mount it; if the folder was moved, name its new place with --files; if a copy of \
                 the data directory was put back, put the files' folder back too. If the files are lost, delete {} and start \
                 again: the work items then say which files they had",
                place_at.display()
            ));
        }
        make_directory(&root).map_err(failed)?;
        let lock = lock(&root)?;
        let mark = match there {
            Some(mark) => mark,
            None => {
                let mark = new_mark()?;
                write(&root.join(MARK), mark.as_bytes()).map_err(failed)?;
                mark
            }
        };
        let whose = fs::canonicalize(data).map_err(failed)?;
        write(&root.join(WHOSE), whose.as_os_str().as_encoded_bytes()).map_err(failed)?;
        let place = Place {
            // An older copy of the data directory can be from before the first file.
            is_used: noted.as_ref().is_some_and(|noted| noted.is_used) || !teams_in(&root).is_empty(),
            folder: setting.folder.clone(),
            mark,
        };
        let store = Self {
            root,
            _lock: lock,
            place_at,
            is_used: AtomicBool::new(place.is_used),
            place,
            most: setting.most,
            teams: Mutex::default(),
            added: Mutex::default(),
        };
        if noted.as_ref() != Some(&store.place) {
            store
                .write_place(store.place.is_used)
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

    /// Where the files are, for the server's log.
    pub fn says(&self) -> String {
        format!("the files on the work items are in {}", self.root.display())
    }

    /// The files of a server that is not running, wherever it kept them; none for one that never kept any.
    ///
    /// # Errors
    /// As [`Self::open`]'s, and when the folder is another server's: a copy of a data directory names the folder of the
    /// one it was made of.
    pub fn of(data: &Path) -> Result<Option<Self>, String> {
        let place = read::<Place>(&data.join(PLACE)).unwrap_or_default();
        let root = place.folder.clone().unwrap_or_else(|| data.join(FILES));
        if !place.is_used && teams_in(&root).is_empty() {
            return Ok(None);
        }
        if let Some(folder) = &place.folder {
            let whose = fs::read(folder.join(WHOSE)).unwrap_or_default();
            let own = fs::canonicalize(data).unwrap_or_default();
            if whose != own.as_os_str().as_encoded_bytes() {
                return Err(format!(
                    "its files are in {}, which is the folder of the server on {}. If that server was moved here, start it once \
                     first",
                    folder.display(),
                    String::from_utf8_lossy(&whose)
                ));
            }
        }
        let setting = Setting {
            folder: place.folder,
            most: Most::DEFAULT,
        };
        Self::open(data, &setting).map(Some)
    }

    fn team(&self, team_ref: &str) -> Result<Arc<Mutex<Team>>, Error> {
        let mut teams = held(&self.teams);
        if let Some(team) = teams.get(team_ref) {
            return Ok(Arc::clone(team));
        }
        let team = Arc::new(Mutex::new(Team::open(self, team_ref)?));
        teams.insert(team_ref.to_owned(), Arc::clone(&team));
        Ok(team)
    }

    /// The id that an upload's file has: the same for each of its pieces, and nobody else's.
    fn id_of(piece: &Piece<'_>) -> String {
        let (kind, account) = match piece.by {
            Sender::Account(account, _) => ("brigade file", account),
            Sender::Server => ("brigade file of another tool", ""),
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
        Ok(self.most_fetched().saturating_sub(had).min(self.free()?))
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
            Sender::Account(..) => self.most.team,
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
    // The fields are 64 bits wide on Linux and narrower on macOS: idle on one, the conversions are needed on the other.
    #[allow(clippy::useless_conversion)]
    fn free(&self) -> Result<u64, Error> {
        let disk = statvfs(&self.root).map_err(|error| failed(&error.into()))?;
        let block = u64::from(disk.fragment_size());
        let (free, whole) = (
            u64::from(disk.blocks_available()) * block,
            u64::from(disk.blocks()) * block,
        );
        Ok(free.saturating_sub(FREE_BYTES.min(whole / 10)))
    }

    /// Refuses that many bytes more when the disk has no room for them.
    fn disk_has(&self, more: u64) -> Result<(), Error> {
        if self.free()? < more {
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
            Sender::Account(_, print) => print,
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
        let (id, broken) = (Self::id_of(piece), |error: std::io::Error| failed(&error));
        let name = name_of(&id, piece.is_small);
        let (path, coming) = (team.folder.join(&name), team.folder.join(COMING).join(&name));
        if path.is_file() {
            // The last piece came twice, or somebody asks how far a file is that is here.
            let is = team.is(&id, piece.is_small).map_err(broken)?;
            return if is_named(&is) {
                Ok(Came::Whole(team.fields(&id, &is)))
            } else {
                Err(Error::conflict(
                    "Another file was sent under this name.",
                    "another_file",
                ))
            };
        }
        let had = fs::metadata(&coming).map_or(0, |about| about.len());
        match team.coming.get(&name) {
            Some((size, had)) if (*size, had.as_str()) != (piece.size, print) => {
                return Err(Error::conflict(
                    "Another file was sent under this name.",
                    "another_file",
                ));
            }
            Some(_) => {}
            None if had > piece.size => {
                return Err(Error::conflict(
                    "Another file was sent under this name.",
                    "another_file",
                ));
            }
            None => {
                self.has_room(&team, piece, had)?;
                if let Sender::Account(account, _) = piece.by {
                    self.count(account, piece.size, now)?;
                }
                if !self.is_used.load(Ordering::SeqCst) {
                    self.write_place(true).map_err(broken)?;
                    self.is_used.store(true, Ordering::SeqCst);
                }
                make_directory(&team.folder.join(COMING)).map_err(broken)?;
                sync_directory(&self.root).map_err(broken)?;
                let whose = team.folder.join(TEAM);
                if !whose.is_file() {
                    write(&whose, piece.team_ref.as_bytes()).map_err(broken)?;
                }
                team.coming.insert(name.clone(), (piece.size, print.to_owned()));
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
        file.sync_all().map_err(broken)?;
        let is = facts(&coming).map_err(broken)?;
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
            team.coming.remove(&name);
            return Err(refused);
        }
        fs::rename(&coming, &path).map_err(broken)?;
        sync_directory(&team.folder).map_err(broken)?;
        team.coming.remove(&name);
        team.known.insert(name, is.clone());
        Ok(Came::Whole(team.fields(&id, &is)))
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
            if team.has(id, false) {
                let is = team.is(id, false).map_err(|error| failed(&error))?;
                found.push(team.fields(id, &is));
            }
        }
        team.spare(ids)?;
        Ok(found)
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
            if !team.has(id, false) {
                return Err(Error::no_such_file());
            }
            let is = team.is(id, false).map_err(|error| failed(&error))?;
            team.fields(id, &is)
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
        if !team.has(id, false) {
            return Err(not_here());
        }
        team.spare(std::slice::from_ref(id))
    }

    /// A file's bytes, for somebody who was found to be allowed to have them.
    ///
    /// # Errors
    /// `not_found` when it is not here.
    pub fn give(&self, team_ref: &str, id: &str, is_small: bool) -> Result<Opened, Error> {
        let path = self.root.join(named(team_ref)).join(name_of(id, is_small));
        let opened = File::open(path).and_then(|file| {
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
        let path = self.root.join(NIGHT);
        let last = fs::read_to_string(&path)
            .ok()
            .and_then(|text| text.trim().parse::<i64>().ok());
        let now = now.0.div_euclid(1_000_000_000);
        let since = last.map(|last| now.saturating_sub(last));
        // One that lies ahead was written with a wrong clock: it is counted from now on.
        if since.is_none_or(|since| !(0..NIGHT_SECONDS).contains(&since)) {
            write(&path, now.to_string().as_bytes()).map_err(|error| failed(&error))?;
        }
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
        let mut here = BTreeSet::new();
        for one in fs::read_dir(&team.folder).into_iter().flatten().flatten() {
            if let Some(id) = id_in(&one.file_name().to_string_lossy()) {
                here.insert(id.to_owned());
            }
        }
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
        if team.nights != nights {
            team.nights = nights;
            team.write_nights()?;
        }
        team.forget_unfinished();
        Ok(gone)
    }

    /// Deletes all that is here of a team that is no more on the server.
    ///
    /// # Errors
    /// A sentence for the operator.
    pub fn remove(&self, team_ref: &str) -> Result<(), String> {
        held(&self.teams).remove(team_ref);
        match fs::remove_dir_all(self.root.join(named(team_ref))) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(format!("its files could not be deleted: {error}"))
            }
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
        let mut is_new = false;
        for id in ids {
            is_new |= self.nights.remove(id).is_some();
        }
        if is_new { self.write_nights() } else { Ok(()) }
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

/// The teams that have a folder in the files' folder.
fn teams_in(root: &Path) -> Vec<String> {
    let all = fs::read_dir(root).into_iter().flatten().flatten();
    all.filter_map(|one| fs::read_to_string(one.path().join(TEAM)).ok())
        .collect()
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

    use super::*;

    const DAY: i64 = 24 * 60 * 60;

    fn scratch(name: &str) -> PathBuf {
        let data = std::env::temp_dir().join(format!("brigade-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        make_directory(&data).unwrap();
        data
    }

    fn setting(most: Most) -> Setting {
        Setting { folder: None, most }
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn what_the_server_fetches_counts_for_nobody_and_leaves_people_room() {
        let data = scratch("fetched");
        let most = Most {
            file: 1000,
            team: 1000,
            hour: 1,
        };
        let store = Store::open(&data, &Setting { folder: None, most }).unwrap();
        let bytes = [7_u8; 600];
        let piece = |upload: &'static str, size: usize, at: usize, end: usize| Piece {
            team_ref: "harbour",
            by: Sender::Server,
            upload,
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_data_directory_from_before_the_first_file_finds_the_files_again() {
        let data = scratch("before-files");
        let elsewhere = scratch("before-files-elsewhere");
        for folder in [None, Some(elsewhere.clone())] {
            let setting = Setting {
                folder: folder.clone(),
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
        fs::remove_dir_all(data).unwrap();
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
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_server_does_not_start_on_another_folder_than_its_files_are_in() {
        let data = scratch("place");
        let (first, second) = (data.join("first"), data.join("second"));
        let on = |folder: &Path| {
            let setting = Setting {
                folder: Some(folder.to_owned()),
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
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_copy_of_a_data_directory_has_no_hold_on_the_files_of_the_first() {
        for is_apart in [false, true] {
            let both = scratch(if is_apart { "copy-apart" } else { "copy" });
            let (live, copy, apart) = (both.join("live"), both.join("copy"), both.join("apart"));
            make_directory(&live).unwrap();
            make_directory(&copy).unwrap();
            let setting = Setting {
                folder: is_apart.then_some(apart),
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
            fs::remove_dir_all(both).unwrap();
        }
    }
}
