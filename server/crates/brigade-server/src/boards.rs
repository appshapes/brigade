//! The boards' files: for each team that has one, every change of its board in one file, in order.
//!
//! The log is what makes a change durable. A file here holds what the log let go of, so that the state's
//! snapshot need not: the snapshot names, for each team, the file, its position and the running hash there
//! ([`Mark`]). The rules that keep the two together:
//!
//! - A change is written here when its record is applied, before the log has it. Nothing answers for it yet, and
//!   a start cuts off whatever follows the snapshot's position and writes it again from the log.
//! - The files are synced before a snapshot is written, because the log lets go of what a snapshot covers.
//! - A start holds each file against the snapshot's position and hash, and stops at one that does not match: it
//!   never goes on with half a board.
//! - A file whose team was removed stays until no kept snapshot names it, because a start may use an older one.
//!
//! In memory are the places of the changes and their hashes, and no content.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use brigade_board::files::said_gone_for_good;
use brigade_core::board::{
    CURSOR_HASH_DIGITS, Change, Mark, NOT_YOURS, Pieces, cursor, read_cursor, refusal,
};
use brigade_core::hash::sha256_hex;
use brigade_core::record::Event;
use brigade_core::{Entry, Error, State, Timestamp, limits};
use brigade_log::disk;
use serde_json::{Value, json};

use crate::note::note;

/// Where one change is in its board's file, and what is held against a push and a cursor.
#[derive(Clone)]
struct Place {
    offset: u64,
    length: usize,
    /// The SHA-256 of the content.
    content: String,
    /// The part of the running hash up to this change that a cursor carries.
    hash: String,
}

/// One team's board.
struct Board {
    path: PathBuf,
    file: Arc<File>,
    /// How long the file is: the next change goes here.
    end: u64,
    mark: Mark,
    places: Vec<Place>,
    by_path: HashMap<String, usize>,
    /// Whether something was written since the last sync.
    written: bool,
}

/// Every board the server keeps.
pub struct Boards {
    dir: PathBuf,
    /// By team.
    held: HashMap<String, Board>,
    /// A change whose pieces are still arriving.
    pieces: Pieces,
    /// The files no team has any more, which a kept snapshot may still name.
    gone: Vec<PathBuf>,
    /// What each principal pushed lately, in bytes, a minute at a time. In memory alone: a restart forgives it.
    pushed: BTreeMap<String, VecDeque<(Timestamp, usize)>>,
}

/// What a push comes to: the answer, and the changes that are new, for the log.
pub struct Pushed {
    pub result: Value,
    pub fresh: Vec<Change>,
}

fn failed(path: &Path, what: &str, error: &dyn std::fmt::Display) -> String {
    format!("the board file {} could not be {what}: {error}", path.display())
}

/// Has the disk hold a board's file.
fn to_disk(file: &File, path: &Path) -> std::io::Result<()> {
    disk::sync_all(file)?;
    #[cfg(test)]
    tests::ON_DISK.with_borrow_mut(|on_disk| {
        on_disk.insert(path.to_owned(), file.metadata().map_or(0, |file| file.len()));
    });
    #[cfg(not(test))]
    let _ = path;
    Ok(())
}

/// One change as a line of a board's file.
fn line(change: &Change) -> Result<Vec<u8>, String> {
    let mut line = serde_json::to_vec(change).map_err(|error| error.to_string())?;
    line.push(b'\n');
    Ok(line)
}

impl Board {
    /// A board that holds nothing, in a new file. One of the same name is what an earlier run wrote of a board
    /// whose opening is now read from the log again, and it is written over.
    fn new(dir: &Path, name: &str) -> Result<Self, String> {
        let path = dir.join(name);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|error| failed(&path, "made", &error))?;
        Ok(Self {
            path,
            file: Arc::new(file),
            end: 0,
            mark: Mark::new(name),
            places: Vec::new(),
            by_path: HashMap::new(),
            written: true,
        })
    }

    /// Reads a board's file up to what a snapshot says of it, and cuts off the rest.
    fn read(dir: &Path, wanted: &Mark) -> Result<Self, String> {
        let path = dir.join(&wanted.file);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| failed(&path, "opened", &error))?;
        let mut board = Self {
            mark: Mark::new(&wanted.file),
            places: Vec::new(),
            by_path: HashMap::new(),
            end: 0,
            written: false,
            file: Arc::new(file),
            path,
        };
        let mut reader = BufReader::new(
            board
                .file
                .try_clone()
                .map_err(|error| failed(&board.path, "read", &error))?,
        );
        let mut line = Vec::new();
        while board.mark.position < wanted.position {
            line.clear();
            let length = reader
                .read_until(b'\n', &mut line)
                .map_err(|error| failed(&board.path, "read", &error))?;
            let Ok(change) = serde_json::from_slice::<Change>(&line) else {
                break;
            };
            board.take(&change, length);
        }
        if board.mark != *wanted {
            return Err(format!(
                "the board file {} does not hold what the snapshot says of it: {} changes with the hash {}, and \
                 it has {} with {}. Put back a copy of the whole data directory; the members' machines push what \
                 the copy lacks",
                board.path.display(),
                wanted.position,
                &wanted.hash[..CURSOR_HASH_DIGITS.min(wanted.hash.len())],
                board.mark.position,
                &board.mark.hash[..CURSOR_HASH_DIGITS],
            ));
        }
        board
            .file
            .set_len(board.end)
            .map_err(|error| failed(&board.path, "cut", &error))?;
        Ok(board)
    }

    /// Notes a change whose line of `length` bytes is the file's next.
    fn take(&mut self, change: &Change, length: usize) {
        self.mark.advance(change);
        self.by_path.insert(change.path.clone(), self.places.len());
        self.places.push(Place {
            offset: self.end,
            length,
            content: sha256_hex(&change.content),
            hash: self.mark.hash[..CURSOR_HASH_DIGITS].to_owned(),
        });
        self.end += length as u64;
    }

    fn write(&mut self, change: &Change) -> Result<(), String> {
        let line = line(change).map_err(|error| failed(&self.path, "written", &error))?;
        self.file
            .write_all_at(&line, self.end)
            .map_err(|error| failed(&self.path, "written", &error))?;
        self.written = true;
        self.take(change, line.len());
        Ok(())
    }

    fn change(&self, place: &Place) -> Result<Change, Error> {
        change_at(&self.file, &self.path, place)
    }

    /// Where a cursor stands, when it is one of this board: its hash is the one there.
    fn position_of(&self, cursor: &str) -> Option<usize> {
        let (position, hash) = read_cursor(cursor)?;
        let position = usize::try_from(position).ok()?;
        match position.checked_sub(1) {
            None => Some(0),
            Some(at) => (self.places.get(at)?.hash == hash).then_some(position),
        }
    }
}

/// Reads one change back. One that is not what was written is handed to nobody: a member's machine would keep
/// it. The operator is told which file it is, and the member that there is a fault.
fn change_at(file: &File, path: &Path, place: &Place) -> Result<Change, Error> {
    let mut line = vec![0; place.length];
    let read = file
        .read_exact_at(&mut line, place.offset)
        .map_err(|error| error.to_string())
        .and_then(|()| serde_json::from_slice::<Change>(&line).map_err(|error| error.to_string()))
        .and_then(|change| {
            let same = sha256_hex(&change.content) == place.content;
            same.then_some(change)
                .ok_or_else(|| "a change in it is not what was written".to_owned())
        });
    read.map_err(|why| {
        note(&failed(path, "read", &why));
        Error::internal("the server could not read the team's board")
    })
}

/// How far a team's board goes, for a reader that folds it.
pub struct Stand {
    /// The board's own name, which no other board and no later one of the same team has.
    pub board: String,
    /// How many changes it has.
    pub position: u64,
    pub cursor: String,
    /// The position of the reader's own cursor; none for a cursor that is not this board's.
    pub from: Option<u64>,
}

/// The changes of a board after a position, still in its file: whoever has this reads them on a thread of its own.
/// What is in the file is never written again, and a board that is removed meanwhile is read to its end.
pub struct Unread {
    file: Arc<File>,
    path: PathBuf,
    places: Vec<Place>,
}

impl Unread {
    /// # Errors
    /// `internal` when one is not what was written.
    pub fn read(&self) -> Result<Vec<Change>, Error> {
        let read = |place| change_at(&self.file, &self.path, place);
        self.places.iter().map(read).collect()
    }
}

impl Boards {
    /// Reads the boards a snapshot's state names. What the log holds after it is given to [`Self::follow`].
    ///
    /// # Errors
    /// A sentence for the operator, naming the file that is not what the snapshot says.
    pub fn open(dir: &Path, state: &State) -> Result<Self, String> {
        let mut held = HashMap::new();
        for team in state.teams.values() {
            if let Some(mark) = &team.board {
                held.insert(team.team_ref.clone(), Board::read(dir, mark)?);
            }
        }
        Ok(Self {
            dir: dir.to_owned(),
            held,
            pieces: Pieces::default(),
            gone: Vec::new(),
            pushed: BTreeMap::new(),
        })
    }

    /// Finds the files that no team has, once the log was read to its end: what an earlier run left of a team
    /// that was removed, or of a board whose opening never reached the log.
    ///
    /// # Errors
    /// When the directory cannot be read.
    pub fn find_the_gone(&mut self) -> Result<(), String> {
        let unread = |error: std::io::Error| format!("reading the boards' directory: {error}");
        for entry in fs::read_dir(&self.dir).map_err(unread)? {
            let path = entry.map_err(unread)?.path();
            // Only what has a board's name: whatever else is there is not the server's to remove.
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let ours = name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
            if ours && !self.held.values().any(|board| board.path == path) && !self.gone.contains(&path) {
                self.gone.push(path);
            }
        }
        Ok(())
    }

    /// Follows one entry of the log: writes the changes that are whole with it, begins a board, and lets go of
    /// a removed team's.
    ///
    /// # Errors
    /// When a file could not be written. The state then holds what the file does not.
    pub fn follow(&mut self, entry: &Entry) -> Result<(), String> {
        for record in &entry.records {
            match &record.event {
                Event::BoardOpened { team_ref, file } => {
                    let board = Board::new(&self.dir, file)?;
                    self.held.insert(team_ref.clone(), board);
                }
                Event::TeamRemoved { team_ref } => {
                    if let Some(board) = self.held.remove(team_ref) {
                        self.gone.push(board.path);
                    }
                }
                event => {
                    let (held, mut wrote) = (&mut self.held, Ok(()));
                    self.pieces.take(event, &mut |team_ref, change| {
                        if wrote.is_ok()
                            && let Some(board) = held.get_mut(team_ref)
                        {
                            wrote = board.write(change);
                        }
                    });
                    wrote?;
                }
            }
        }
        Ok(())
    }

    /// Reads every change of a team's board, in order.
    ///
    /// # Errors
    /// When the board could not be read.
    pub fn each(&self, team_ref: &str, take: &mut dyn FnMut(&Change)) -> Result<(), String> {
        let Some(board) = self.held.get(team_ref) else {
            return Ok(());
        };
        for place in &board.places {
            let change = board.change(place);
            take(&change.map_err(|_| format!("the board file {} could not be read", board.path.display()))?);
        }
        Ok(())
    }

    /// Has the disk hold everything that was written. It comes before each snapshot.
    ///
    /// # Errors
    /// When a file could not be synced. What it holds is not known then, and a later sync would not say.
    pub fn sync(&mut self) -> Result<(), String> {
        let mut any = false;
        for board in self.held.values_mut().filter(|board| board.written) {
            to_disk(&board.file, &board.path).map_err(|error| failed(&board.path, "synced", &error))?;
            board.written = false;
            any = true;
        }
        if any {
            // A new file is there after a power cut once its directory is.
            File::open(&self.dir)
                .and_then(|dir| disk::sync_all(&dir))
                .map_err(|error| failed(&self.dir, "synced", &error))?;
        }
        Ok(())
    }

    /// Removes the files no team has any more, but for one that a kept snapshot names: `named` says which are.
    /// A name is random, so it is in a snapshot when a team there has that board and never otherwise.
    ///
    /// # Errors
    /// When the snapshots could not be read. What was not looked at yet is found again by the next start.
    pub fn let_go(&mut self, named: &dyn Fn(&str) -> Result<bool, String>) -> Result<(), String> {
        for path in std::mem::take(&mut self.gone) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            match named(&name) {
                // A file that cannot be removed costs disk, and the next start finds it again.
                Ok(false) => drop(fs::remove_file(&path)),
                Ok(true) => self.gone.push(path),
                Err(why) => {
                    self.gone.push(path);
                    return Err(why);
                }
            }
        }
        Ok(())
    }

    /// Holds a push against the team's board and says what it comes to. Nothing is changed by it: the changes
    /// that are new are the caller's to put in the log.
    ///
    /// Of a member's push, `not_here` has the files that they may say are gone for good (ADR 0158); nobody has it for what the server
    /// itself makes.
    ///
    /// # Errors
    /// The failure to answer with: `rate_limited`, and `internal` when the board could not be read.
    pub fn push(
        &mut self,
        team_ref: &str,
        principal_ref: &str,
        changes: Vec<Change>,
        not_here: Option<&BTreeSet<String>>,
        now: Timestamp,
    ) -> Result<Pushed, Error> {
        let board = self.held.get(team_ref);
        let (mut accepted, mut known, mut differs, mut refused) = (vec![], vec![], vec![], vec![]);
        let mut fresh: Vec<Change> = Vec::new();
        let mut fresh_at: HashMap<String, usize> = HashMap::new();
        let mut room = limits::MAX_CHANGE_BYTES;
        for change in changes {
            if let Some(reason) = refusal(&change) {
                refused.push(json!({"path": change.path, "reason": reason}));
                continue;
            }
            // What the board has under the path: a change of this push, or one of its file.
            let earlier = fresh_at.get(&change.path).map(|at: &usize| &fresh[*at]);
            let held =
                board.and_then(|board| Some((board, &board.places[*board.by_path.get(&change.path)?])));
            let (same, length) = match (earlier, held) {
                (Some(has), _) => (has.content == change.content, has.path.len() + has.content.len()),
                (None, Some((_, place))) => (place.content == sha256_hex(&change.content), place.length),
                (None, None) => {
                    let mut said = not_here
                        .map(|_| said_gone_for_good(&change.path, &change.content))
                        .into_iter()
                        .flatten();
                    if said.any(|id| not_here.is_some_and(|ids| !ids.contains(&id))) {
                        refused.push(json!({"path": change.path, "reason": NOT_YOURS}));
                        continue;
                    }
                    accepted.push(change.path.clone());
                    fresh_at.insert(change.path.clone(), fresh.len());
                    fresh.push(change);
                    continue;
                }
            };
            if same {
                known.push(change.path);
            } else if differs.is_empty() || length <= room {
                // As much as an answer holds, and always one: a path that is in no list is pushed again. Only what
                // the answer takes is read, or a short push could have the server read a long board.
                room = room.saturating_sub(length);
                differs.push(match (earlier, held) {
                    (None, Some((board, place))) => board.change(place)?,
                    _ => fresh[fresh_at[&change.path]].clone(),
                });
            }
        }
        let bytes = fresh
            .iter()
            .map(|change| change.path.len() + change.content.len())
            .sum();
        self.within_the_hour(principal_ref, bytes, now)?;
        Ok(Pushed {
            result: json!({"accepted": accepted, "known": known, "differs": differs, "refused": refused}),
            fresh,
        })
    }

    /// Counts what a principal pushes, and refuses it all when the hour has no room for it.
    fn within_the_hour(&mut self, principal_ref: &str, bytes: usize, now: Timestamp) -> Result<(), Error> {
        let window = limits::PRINCIPAL_RATE_WINDOW_SECONDS;
        let start = now.minus_seconds(window);
        self.pushed.retain(|_, minutes| {
            minutes.retain(|(at, _)| *at > start);
            !minutes.is_empty()
        });
        if bytes == 0 {
            return Ok(());
        }
        let most = limits::PUSHED_BYTES_PER_HOUR;
        let minutes = self.pushed.entry(principal_ref.to_owned()).or_default();
        let mut taken: usize = minutes.iter().map(|(_, bytes)| bytes).sum();
        if taken + bytes > most {
            // There is room again once enough of what was pushed first is an hour old.
            let freed_at = minutes
                .iter()
                .find(|(_, bytes_then)| {
                    taken -= bytes_then;
                    taken + bytes <= most
                })
                .map_or(now, |(at, _)| at.plus_seconds(window));
            let wait = u64::try_from(now.millis_until(freed_at)).unwrap_or(0);
            return Err(Error::rate_limited("board_bytes", wait));
        }
        match minutes.back_mut() {
            Some((at, held)) if *at > now.minus_seconds(60) => *held += bytes,
            _ => minutes.push_back((now, bytes)),
        }
        Ok(())
    }

    /// How far a team's board goes, and where the cursor `after` stands in it; none for a team with no board.
    #[must_use]
    pub fn stand(&self, team_ref: &str, after: Option<&str>) -> Option<Stand> {
        let board = self.held.get(team_ref)?;
        Some(Stand {
            board: board.mark.file.clone(),
            position: board.mark.position,
            cursor: board.mark.cursor(),
            from: after
                .and_then(|after| board.position_of(after))
                .map(|position| position as u64),
        })
    }

    /// The changes after a position of the board of that name, or all of them for a reader that has another board.
    #[must_use]
    pub fn unread(&self, team_ref: &str, (name, position): (&str, u64)) -> Option<Unread> {
        let board = self.held.get(team_ref)?;
        let had = if name == board.mark.file { position } else { 0 };
        let had = usize::try_from(had).unwrap_or(usize::MAX);
        Some(Unread {
            file: Arc::clone(&board.file),
            path: board.path.clone(),
            places: board.places.get(had..).unwrap_or_default().to_vec(),
        })
    }

    /// The changes after a cursor, as many as an answer holds.
    ///
    /// # Errors
    /// `internal` when the board could not be read.
    pub fn changes(&self, team_ref: &str, after: Option<&str>, limit: usize) -> Result<Value, Error> {
        let board = self.held.get(team_ref);
        let places = board.map_or(&[][..], |board| &board.places);
        let from = match (after, board) {
            (None, _) => Some(0),
            (Some(after), Some(board)) => board.position_of(after),
            // Of a board that holds nothing only the beginning is known.
            (Some(after), None) => read_cursor(after).filter(|(at, _)| *at == 0).map(|_| 0),
        };
        let (mut changes, mut room) = (Vec::new(), limits::MAX_CHANGE_BYTES);
        let mut to = from.unwrap_or(0);
        if let Some(board) = board {
            for place in places.iter().skip(to).take(limit) {
                // A line is never shorter than the change in it.
                if !changes.is_empty() && place.length > room {
                    break;
                }
                room = room.saturating_sub(place.length);
                changes.push(board.change(place)?);
                to += 1;
            }
        }
        let hash = to.checked_sub(1).map_or("", |at| &places[at].hash);
        Ok(json!({
            "changes": changes,
            "cursor": cursor(to as u64, hash),
            "more": to < places.len(),
            "reset": from.is_none(),
        }))
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use brigade_core::board::Change;
    use brigade_core::{Code, State, Timestamp, limits};
    use brigade_scratch::Scratch;

    use super::{Board, Boards};

    thread_local! {
        /// How much of each board's file this thread had the disk hold.
        pub static ON_DISK: RefCell<BTreeMap<PathBuf, u64>> = const { RefCell::new(BTreeMap::new()) };
    }

    /// What a principal may push in an hour, over all its teams, is counted by what is new, refused whole when it is
    /// too much, and told with the time after which it fits.
    #[test]
    fn an_hour_has_room_for_so_much_of_one_principals_changes() {
        let dir = Scratch::new("boards-rate");
        let mut boards = Boards::open(&dir, &State::default()).unwrap();
        let mebibyte = |n: usize| {
            let path = format!("lists/{n:09}-1767225600000-0000000a.json");
            let content = format!("\"{}\"", "x".repeat((1 << 20) - 2 - path.len()));
            vec![Change { path, content }]
        };
        let start = Timestamp(1_800_000_000_000_000);
        let most = limits::PUSHED_BYTES_PER_HOUR >> 20;
        for n in 0..most {
            let now = start.plus_seconds(n as i64 * 30);
            assert_eq!(
                boards.push("t", "p", mebibyte(n), None, now).unwrap().fresh.len(),
                1
            );
        }
        let now = start.plus_seconds(3000);
        let refused = boards.push("t", "p", mebibyte(most), None, now).err().unwrap();
        assert_eq!(refused.code, Code::RateLimited);
        assert_eq!(refused.details["reason"], "board_bytes");
        // Another principal has an hour of its own, and nothing new costs nothing.
        assert!(boards.push("t", "q", mebibyte(most), None, now).is_ok());
        let nothing = vec![Change {
            path: "x".into(),
            content: "{}".into(),
        }];
        assert!(boards.push("t", "p", nothing, None, now).is_ok());
        // At the time it is told, and not a second before, the push fits.
        let wait = i64::try_from(refused.retry_after_ms.unwrap()).unwrap();
        let at = now.plus_seconds(wait / 1000);
        assert!(
            boards
                .push("t", "p", mebibyte(most), None, at.minus_seconds(1))
                .is_err()
        );
        assert!(boards.push("t", "p", mebibyte(most), None, at).is_ok());
    }

    /// A change that the disk changed while the server ran is handed to nobody, and what the member is told names no
    /// file of the server's. What the board holds elsewhere is still answered.
    #[test]
    fn a_change_the_disk_changed_is_not_handed_on() {
        let dir = Scratch::new("boards-changed");
        let mut boards = Boards::open(&dir, &State::default()).unwrap();
        let mut board = Board::new(&dir, "b").unwrap();
        let change = |n: usize, content: &str| Change {
            path: format!("lists/{n:09}-1767225600000-0000000a.json"),
            content: content.to_owned(),
        };
        for n in 1..=2 {
            board.write(&change(n, r#"{"name":"one"}"#)).unwrap();
        }
        boards.held.insert("t".to_owned(), board);
        let (first, second) = (
            boards.changes("t", None, 1).unwrap(),
            boards.changes("t", None, 2).unwrap(),
        );
        let file = std::fs::read_to_string(dir.join("b")).unwrap();
        std::fs::write(dir.join("b"), file.replacen("one", "two", 1)).unwrap();
        let now = Timestamp(1_800_000_000_000_000);
        for refused in [
            boards.changes("t", None, 2).err(),
            boards.push("t", "p", vec![change(1, "{}")], None, now).err(),
        ] {
            let refused = refused.unwrap();
            assert_eq!(refused.code, Code::Internal);
            assert_eq!(refused.message, "the server could not read the team's board");
        }
        let after = boards.changes("t", first["cursor"].as_str(), 2).unwrap();
        assert_eq!(after["changes"][0], second["changes"][1]);
    }
}
