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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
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

/// How many nights a file is kept that no work item names. The first can come right after it was let go of, so 31 are 30 days at
/// least.
const KEPT_NIGHTS: u32 = 31;

/// How long lies between two nights at least, in seconds.
const NIGHT_SECONDS: i64 = 24 * 60 * 60;

/// How long the pieces of a file are kept that none came after.
const UNFINISHED: Duration = Duration::from_secs(2 * 24 * 60 * 60);

const HOUR_SECONDS: i64 = 60 * 60;

/// What a disk keeps free at least: this, or a tenth of it where that is less. A full disk ends the server.
const FREE_BYTES: u64 = 2 << 30;

/// The files' folder in the data directory, and the one of what the server remembers of them.
const FILES: &str = "files";
const NOTES: &str = "file-notes";

/// The mark's name, in both.
const MARK: &str = "mark";

/// Where the server notes in which folder the files are.
const PLACE: &str = "place";

/// Where a file's pieces come together, in its team's folder.
const COMING: &str = "coming";

/// How many files somebody can add in an hour, however small they are.
const FILES_AN_HOUR: u64 = 4000;

/// Whose files are in a folder, in that folder: a data directory that was put back from a copy can have forgotten it.
const TEAM: &str = "team";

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

/// A piece of a file, and what the whole of it was announced as.
#[derive(Clone, Debug)]
pub struct Piece<'a> {
    pub team_ref: &'a str,
    pub account: &'a str,
    /// The upload's own name, a UUID that whoever sends it made.
    pub upload: &'a str,
    /// Whether it is the small version of a picture and not the picture.
    pub is_small: bool,
    pub size: u64,
    pub print: &'a str,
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

/// What is remembered of a file that no work item names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Nameless {
    nights: u32,
    /// What it is, for one that was not named yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    is: Option<Facts>,
}

/// What the server read of a file's bytes as it came.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Facts {
    size: u64,
    kind: String,
    print: String,
    wide: u32,
    high: u32,
}

/// What is remembered of a team's files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Notes {
    nameless: BTreeMap<String, Nameless>,
}

/// A team's files.
struct Team {
    folder: PathBuf,
    notes_at: PathBuf,
    notes: Notes,
    /// How many bytes all of them have.
    bytes: u64,
    /// Those that are coming, by their name in the folder, as they were announced.
    coming: HashMap<String, (u64, String)>,
}

/// Whose files came when, and how many bytes they were announced with.
type Added = HashMap<String, Vec<(Timestamp, u64)>>;

pub struct Store {
    root: PathBuf,
    notes: PathBuf,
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

/// A number of bytes as a person reads it: "25 MB".
fn in_words(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        _ => format!("{} MB", bytes / 1_000_000),
    }
}

impl Team {
    fn open(store: &Store, team_ref: &str) -> Result<Self, Error> {
        let name = named(team_ref);
        let folder = store.root.join(&name);
        let mut bytes = 0;
        for within in [folder.clone(), folder.join(COMING)] {
            match fs::read_dir(&within) {
                Ok(all) => {
                    for one in all {
                        let one = one.map_err(|error| failed(&error))?;
                        let about = one.metadata().map_err(|error| failed(&error))?;
                        let is_one = about.is_file() && one.file_name() != TEAM;
                        bytes += if is_one { about.len() } else { 0 };
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(failed(&error)),
            }
        }
        let notes_at = store.notes.join(format!("{name}.json"));
        let notes = read(&notes_at).unwrap_or_default();
        Ok(Self {
            folder,
            notes_at,
            notes,
            bytes,
            coming: HashMap::new(),
        })
    }

    fn write_notes(&self) -> Result<(), Error> {
        let text = serde_json::to_vec(&self.notes).map_err(|error| failed(&error.into()))?;
        write(&self.notes_at, &text).map_err(|error| failed(&error))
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
        let notes = data.join(NOTES);
        let (at_root, at_notes) = (root.join(MARK), notes.join(MARK));
        let of = |path: &Path| {
            let failed =
                |error: std::io::Error| format!("{} could not be used for files: {error}", path.display());
            make_directory(path).map_err(failed)?;
            match fs::read_to_string(path.join(MARK)) {
                Ok(mark) => Ok(Some(mark)),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
                Err(error) => Err(failed(error)),
            }
        };
        match (of(&notes)?, of(&root)?) {
            (Some(noted), Some(there)) if noted == there => {}
            // Nothing was kept yet, so nothing can be lost from sight.
            (noted, there) if noted.is_none() || all_notes(&notes).next().is_none() => {
                let mark = there.map_or_else(new_mark, Ok)?;
                let failed = |error| format!("{} could not be used for files: {error}", root.display());
                write(&at_root, mark.as_bytes()).map_err(failed)?;
                write(&at_notes, mark.as_bytes()).map_err(failed)?;
            }
            _ => {
                let before = fs::read_to_string(notes.join(PLACE)).unwrap_or_default();
                return Err(format!(
                    "{} is not the folder that the files of this server's work items are in: that was {before:?}. If the folder was \
                     moved, name its new place with --files; if a disk is not there, mount it; if a copy of the data directory was put \
                     back, put the files' folder back too. If the files are lost, delete {} and start again: the \
                     work items then say which files they had",
                    root.display(),
                    at_notes.display()
                ));
            }
        }
        let place = fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let place = place.to_string_lossy().into_owned();
        if fs::read_to_string(notes.join(PLACE)).ok().as_ref() != Some(&place) {
            let failed = |error| format!("{} could not be written: {error}", notes.display());
            write(&notes.join(PLACE), place.as_bytes()).map_err(failed)?;
        }
        Ok(Self {
            root,
            notes,
            most: setting.most,
            teams: Mutex::default(),
            added: Mutex::default(),
        })
    }

    /// The files of a server that is not running, wherever it kept them; none for one that never kept any.
    ///
    /// # Errors
    /// As [`Self::open`]'s.
    pub fn of(data: &Path) -> Result<Option<Self>, String> {
        let Ok(place) = fs::read_to_string(data.join(NOTES).join(PLACE)) else {
            return Ok(None);
        };
        let setting = Setting {
            folder: Some(PathBuf::from(place)),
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
        let of = format!(
            "brigade file\n{}\n{}\n{}",
            piece.team_ref, piece.account, piece.upload
        );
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

    /// Refuses a file before any of it is kept, when there is no room for it.
    // The fields are 64 bits wide on Linux and narrower on macOS: idle on one, the conversions are needed on the other.
    #[allow(clippy::useless_conversion)]
    fn has_room(&self, team: &Team, piece: &Piece<'_>, had: u64) -> Result<(), Error> {
        let no_room = |message: &str, reason| {
            Err(Error::act_refused(
                brigade_core::Code::Conflict,
                message,
                reason,
                "size",
            ))
        };
        let left = piece.size - had;
        let coming: u64 = team
            .coming
            .iter()
            .map(|(name, (size, _))| {
                let had = fs::metadata(team.folder.join(COMING).join(name)).map_or(0, |about| about.len());
                size.saturating_sub(had)
            })
            .sum();
        if team.bytes + coming + left > self.most.team {
            return no_room(
                "The team’s files fill the room this server has for them.",
                "team_full",
            );
        }
        let disk = statvfs(&self.root).map_err(|error| failed(&error.into()))?;
        let block = u64::from(disk.fragment_size());
        let (free, whole) = (
            u64::from(disk.blocks_available()) * block,
            u64::from(disk.blocks()) * block,
        );
        if free < left + coming + FREE_BYTES.min(whole / 10) {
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
        if !valid_print(piece.print) {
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
            let is = facts(&path).map_err(broken)?;
            return if is.print == piece.print {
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
            Some((size, print)) if (*size, print.as_str()) != (piece.size, piece.print) => {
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
                self.count(piece.account, piece.size, now)?;
                make_directory(&team.folder.join(COMING)).map_err(broken)?;
                sync_directory(&self.root).map_err(broken)?;
                let whose = team.folder.join(TEAM);
                if !whose.is_file() {
                    write(&whose, piece.team_ref.as_bytes()).map_err(broken)?;
                }
                team.coming
                    .insert(name.clone(), (piece.size, piece.print.to_owned()));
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
        let refused = if is.print != piece.print {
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
        if !piece.is_small {
            // Remembered first: a file that is there and that nothing speaks of would be found by the next night all the same.
            let waits = Nameless {
                nights: 0,
                is: Some(is.clone()),
            };
            team.notes.nameless.insert(id.clone(), waits);
            team.write_notes()?;
        }
        fs::rename(&coming, &path).map_err(broken)?;
        sync_directory(&team.folder).map_err(broken)?;
        team.coming.remove(&name);
        Ok(Came::Whole(team.fields(&id, &is)))
    }

    /// What those of the files are that came and that no work item names yet. One that is not here is passed over.
    ///
    /// Each is safe from the coming nights with it, as whoever asks is about to name it.
    ///
    /// # Errors
    /// `unavailable` when that cannot be written.
    pub fn new_ones(&self, team_ref: &str, ids: &[String]) -> Result<Vec<FileFields>, Error> {
        let team = self.team(team_ref)?;
        let mut team = held(&team);
        let of = |id: &String| {
            let is = team
                .notes
                .nameless
                .get(id)?
                .is
                .as_ref()
                .filter(|_| team.has(id, false))?;
            Some(team.fields(id, is))
        };
        let found = ids.iter().filter_map(of).collect();
        team.spare(ids)?;
        Ok(found)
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
        let path = self.notes.join("night");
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
        let all = fs::read_dir(&self.root).into_iter().flatten().flatten();
        all.filter_map(|one| fs::read_to_string(one.path().join(TEAM)).ok())
            .collect()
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
            let name = one.file_name().to_string_lossy().into_owned();
            let is_one = valid_id(name.trim_end_matches(".small"));
            if is_one && one.path().is_file() {
                here.insert(name.trim_end_matches(".small").to_owned());
            }
        }
        let mut nameless = BTreeMap::new();
        let mut gone = Vec::new();
        for id in here.into_iter().filter(|id| !named.contains(id)) {
            let had = team.notes.nameless.get(&id).cloned();
            let mut now = had.map_or_else(Nameless::default, |had| Nameless {
                nights: had.nights + 1,
                ..had
            });
            if now.nights >= KEPT_NIGHTS {
                gone.push(id.clone());
                now.is = None;
            }
            nameless.insert(id, now);
        }
        for id in &gone {
            team.delete(id).map_err(|error| failed(&error))?;
            nameless.remove(id);
        }
        if team.notes.nameless != nameless {
            team.notes.nameless = nameless;
            team.write_notes()?;
        }
        team.forget_unfinished();
        Ok(gone.len())
    }

    /// Deletes all that is here of a team that is no more on the server.
    ///
    /// # Errors
    /// A sentence for the operator.
    pub fn remove(&self, team_ref: &str) -> Result<(), String> {
        held(&self.teams).remove(team_ref);
        let name = named(team_ref);
        let gone = |result: std::io::Result<()>| match result {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(format!("its files could not be deleted: {error}"))
            }
            _ => Ok(()),
        };
        gone(fs::remove_dir_all(self.root.join(&name)))?;
        gone(fs::remove_file(self.notes.join(format!("{name}.json"))))
    }
}

impl Team {
    /// Counts the nights of these anew.
    fn spare(&mut self, ids: &[String]) -> Result<(), Error> {
        let mut is_new = false;
        for id in ids {
            if let Some(waits) = self.notes.nameless.get_mut(id) {
                is_new |= waits.nights > 0;
                waits.nights = 0;
            }
        }
        if is_new { self.write_notes() } else { Ok(()) }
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

/// Where what is remembered of each team's files is.
fn all_notes(notes: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let all = fs::read_dir(notes).into_iter().flatten().flatten();
    all.map(|one| one.path())
        .filter(|path| path.extension().is_some_and(|of| of == "json"))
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
            account: "kim",
            upload,
            is_small: false,
            size: bytes.len() as u64,
            print: &print,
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
            account: "kim",
            upload: "00000000-0000-0000-0000-000000000001",
            is_small: false,
            size: bytes.len() as u64,
            print: &print,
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
            account: "lee",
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
                account: "kim",
                upload,
                is_small: true,
                size: bytes.len() as u64,
                print: &print,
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
            account: "kim",
            upload: "00000000-0000-0000-0000-000000000001",
            is_small: false,
            size: 5,
            print: &print,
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
            account: "lee",
            upload: "00000000-0000-0000-0000-000000000006",
            is_small: false,
            size: 40,
            print: &print,
            at: 0,
            bytes: &[2; 10],
        };
        assert_eq!(store.take(&announced, at(8000)).unwrap(), Came::Far(10));
        assert_eq!(reason(&of(20, 7, 8300).unwrap_err()), "team_full");
        // A server that starts again has counted the same.
        let again = Store::open(&data, &setting(most)).unwrap();
        assert_eq!(
            reason(&send(&again, &upload(8), &[1; 50], 60, at(19_000)).unwrap_err()),
            "team_full"
        );
        whole(send(&again, &upload(8), &[1; 40], 60, at(19_000)));
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_file_that_no_work_item_has_goes_after_so_many_nights() {
        let data = scratch("nights");
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        let ids: Vec<String> = (0..3)
            .map(|nth| {
                whole(send(
                    &store,
                    &upload(nth),
                    &[7, u8::try_from(nth).unwrap()],
                    9,
                    at(0),
                ))
                .id
            })
            .collect();
        let (named, removed, left) = (&ids[0], &ids[1], &ids[2]);
        let here = |store: &Store| {
            ids.iter()
                .map(|id| store.give("team", id, false).is_ok())
                .collect::<Vec<_>>()
        };
        let names = |ids: &[&String]| ids.iter().map(|id| (*id).clone()).collect::<BTreeSet<_>>();
        assert_eq!(store.teams(), ["team"]);
        assert_eq!(
            store
                .new_ones("team", &[named.clone(), "0".repeat(16)])
                .unwrap()
                .len(),
            1
        );
        for _ in 0..20 {
            assert_eq!(store.a_night("team", &names(&[named, removed])).unwrap(), 0);
        }
        // Named by a work item, it is new to nobody; a copy of the board from before gives both back to the count.
        assert!(
            store
                .new_ones("team", std::slice::from_ref(named))
                .unwrap()
                .is_empty()
        );
        for _ in 0..10 {
            assert_eq!(store.a_night("team", &names(&[named])).unwrap(), 0);
        }
        assert_eq!(here(&store), [true; 3]);
        // Counted across a start, and whoever is about to name one has all of the time anew.
        let store = Store::open(&data, &setting(Most::DEFAULT)).unwrap();
        assert_eq!(
            store.new_ones("team", std::slice::from_ref(left)).unwrap().len(),
            1
        );
        for _ in 0..21 {
            assert_eq!(store.a_night("team", &names(&[named])).unwrap(), 0);
        }
        store.holds("team", left).unwrap();
        assert_eq!(store.a_night("team", &names(&[named])).unwrap(), 1);
        assert_eq!(here(&store), [true, false, true]);
        assert_eq!(reason(&store.holds("team", removed).unwrap_err()), "file_gone");
        for _ in 0..29 {
            assert_eq!(store.a_night("team", &names(&[named])).unwrap(), 0);
        }
        assert_eq!(store.a_night("team", &names(&[named])).unwrap(), 1);
        assert_eq!(here(&store), [true, false, false]);
        store.remove("team").unwrap();
        assert_eq!((here(&store), store.teams().len()), (vec![false; 3], 0));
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
        assert!(Store::of(&data).unwrap().is_none());
        // While nothing was kept, the place is free.
        on(&first).unwrap();
        let store = on(&second).unwrap();
        let file = whole(send(&store, &upload(1), b"one", 9, at(0)));
        let Err(refused) = on(&first) else {
            panic!("it started")
        };
        assert!(
            refused.contains("first is not the folder") && refused.contains("second"),
            "{refused}"
        );
        // Moved by hand, it is the same folder; one that is not there, such as a disk that is not mounted, is not.
        fs::rename(&second, data.join("third")).unwrap();
        assert!(on(&second).is_err());
        assert_eq!(given(&on(&data.join("third")).unwrap(), &file.id), b"one");
        assert_eq!(given(&Store::of(&data).unwrap().unwrap(), &file.id), b"one");
        // The way on when the files are lost, which the sentence says.
        fs::remove_file(data.join(NOTES).join(MARK)).unwrap();
        assert!(
            on(&data.join("fourth"))
                .unwrap()
                .give("team", &file.id, false)
                .is_err()
        );
        fs::remove_dir_all(data).unwrap();
    }
}
