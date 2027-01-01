//! A team's board as the server keeps it (the contract's section 3d): a set of change files, each with a
//! position.
//!
//! The rules here are those of the exchange alone: which file the server takes, what its position and the running
//! hash up to it are, and how a change becomes records. What the changes add up to is `brigade-board`'s, and
//! nothing here reads one: a file of a shape this build does not know is kept and handed on as it came.
//!
//! The state holds a [`Mark`] of each board and none of its changes: those are in the server's own files, which
//! follow the same records (`brigade-server`'s `boards` module).

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::execute::Request;
use crate::hash::{Entropy, sha256_hex};
use crate::json::Document;
use crate::limits;
use crate::people::{self, Seen};
use crate::record::{Entry, Event, LONGEST_ENCODED_BYTES, Record};
use crate::state::State;
use crate::time::Timestamp;

/// The path of a push.
pub const PUSH_PATH: &str = "/v1/board/push";
/// The path of a read of what is new.
pub const CHANGES_PATH: &str = "/v1/board/changes";

/// The paths of a file on a work item: a piece of one that is given, a piece of one that is asked for, and which of those that the
/// board names are not here (section 3g).
pub const FILE_PUSH_PATH: &str = "/v1/file/push";
pub const FILE_READ_PATH: &str = "/v1/file/read";
pub const FILE_MISSING_PATH: &str = "/v1/file/missing";

/// One change file: its path below the board's folder, and its content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The path, of the form [`takes_path`] holds it to.
    pub path: String,
    /// The content.
    pub content: String,
}

/// Whether a path is one of a board: one or two directories of `a-z`, `0-9` and `-`, of 32 characters at most
/// and none of them a device's name on Windows, and then a change file's name.
///
/// So no path leaves the folder on any machine, and no two differ by the case of a letter alone.
#[must_use]
pub fn takes_path(path: &str) -> bool {
    let mut parts = path.split('/').rev();
    let Some(name) = parts.next() else {
        return false;
    };
    let directories: Vec<&str> = parts.collect();
    (1..=2).contains(&directories.len())
        && directories.iter().all(|directory| takes_directory(directory))
        && takes_name(name)
}

fn takes_directory(name: &str) -> bool {
    let device = matches!(name, "con" | "prn" | "aux" | "nul")
        || name
            .strip_prefix("com")
            .or_else(|| name.strip_prefix("lpt"))
            .is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit());
    (1..=limits::MAX_BOARD_DIRECTORY_CHARS).contains(&name.len())
        && !device
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A change file's name: nine digits, thirteen, and eight small hexadecimal ones.
fn takes_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    name.len() == 37
        && name.ends_with(".json")
        && bytes[..32].iter().enumerate().all(|(at, byte)| match at {
            9 | 23 => *byte == b'-',
            0..=22 => byte.is_ascii_digit(),
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(byte),
        })
}

/// Why the server does not take a change: its path is none of a board's, its content is longer than any reader
/// of a board takes, or its content is not one whole JSON document.
///
/// The first content of a path stays for good and is written over every other copy, so a file that a crash cut
/// short, or left full of NUL bytes, must not be the first. Only the form is judged, at any depth: what the
/// document says is its reader's to know, and one of a later build passes.
#[must_use]
pub fn refusal(change: &Change) -> Option<&'static str> {
    if !takes_path(&change.path) {
        Some("path")
    } else if change.content.len() > limits::MAX_CHANGE_BYTES {
        Some("too_long")
    } else if serde_json::from_str::<serde::de::IgnoredAny>(&change.content).is_err() {
        Some("not_json")
    } else {
        None
    }
}

/// Why a server takes a change no more that says of a file it has that it is gone for good: only the server says that of one (ADR 0158).
pub const NOT_YOURS: &str = "not_yours";

/// How far a board goes: how many changes it has, and one hash over all their paths and contents in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The name of the server's file that holds the changes. It is random, so that a board that is gone and a
    /// later one of the same team never share a file, and the running hash begins with it.
    pub file: String,
    /// The position of the last change; the first change has position 1.
    pub position: u64,
    /// The running hash up to it.
    pub hash: String,
}

impl Mark {
    /// A board that holds nothing yet.
    #[must_use]
    pub fn new(file: &str) -> Self {
        Self {
            file: file.to_owned(),
            position: 0,
            hash: sha256_hex(file),
        }
    }

    /// Goes one change further.
    pub fn advance(&mut self, change: &Change) {
        self.position += 1;
        self.hash = sha256_hex(&format!(
            "{}\n{}\n{}",
            self.hash,
            change.path,
            sha256_hex(&change.content)
        ));
    }

    /// The cursor that stands for everything up to here.
    #[must_use]
    pub fn cursor(&self) -> String {
        cursor(self.position, &self.hash)
    }
}

/// The cursor of a board that holds nothing: it stands for the beginning of every board.
pub const BEGINNING: &str = "b1.0";

/// The cursor of a position, with the running hash there.
#[must_use]
pub fn cursor(position: u64, hash: &str) -> String {
    if position == 0 {
        BEGINNING.to_owned()
    } else {
        format!("b1.{position}.{}", &hash[..CURSOR_HASH_DIGITS])
    }
}

/// How much of the running hash a cursor carries: 128 bits.
pub const CURSOR_HASH_DIGITS: usize = 32;

/// The position a cursor names and what it carries of the hash there; `None` for a text that is no cursor.
#[must_use]
pub fn read_cursor(cursor: &str) -> Option<(u64, &str)> {
    if cursor == BEGINNING {
        return Some((0, ""));
    }
    let (position, hash) = cursor.strip_prefix("b1.")?.split_once('.')?;
    let position = position.parse().ok().filter(|position| *position > 0)?;
    Some((position, hash))
}

/// A change whose pieces are still arriving.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pieces(Option<(String, u32, Change)>);

impl Pieces {
    /// Takes one event, and hands `take` each change that is whole with it, with its team.
    ///
    /// The pieces of a change are entries one after another. A server that ended between two of them never
    /// answered for the change: what it left is dropped when another change begins, and a piece that does not go
    /// on where the last one ended begins nothing.
    pub fn take(&mut self, event: &Event, take: &mut dyn FnMut(&str, &Change)) {
        match event {
            Event::BoardChanged {
                team_ref, changes, ..
            } => {
                self.0 = None;
                changes.iter().for_each(|change| take(team_ref, change));
            }
            Event::BoardPiece {
                team_ref,
                change,
                piece,
                last,
                ..
            } => {
                let held = match self.0.take() {
                    _ if *piece == 0 => Some((team_ref.clone(), 0, change.clone())),
                    Some((team, before, mut held))
                        if team == *team_ref && before + 1 == *piece && held.path == change.path =>
                    {
                        held.content.push_str(&change.content);
                        Some((team, *piece, held))
                    }
                    _ => None,
                };
                match held {
                    Some((team, _, change)) if *last => take(&team, &change),
                    held => self.0 = held,
                }
            }
            _ => {}
        }
    }
}

/// How many bytes of an entry the content of its changes may take as JSON: the rest is for the names around it,
/// of which a team's reference is the longest.
const ENTRY_CONTENT_BYTES: usize = LONGEST_ENCODED_BYTES - 16 * 1024;

/// What the names around one change take of an entry, over its path and its content.
const AROUND_A_CHANGE: usize = 32;

/// How long a character is inside a JSON text as this server writes one.
fn written_length(character: char) -> usize {
    match character {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        '\0'..='\u{1f}' => 6,
        _ => character.len_utf8(),
    }
}

/// The events of a push, each list one entry of the log: as many whole changes in an entry as fit, and a change
/// that fits in none as pieces.
#[must_use]
pub fn entries(team_ref: &str, principal_ref: &str, changes: Vec<Change>) -> Vec<Vec<Event>> {
    let mut out = Vec::new();
    let mut together: Vec<Change> = Vec::new();
    let mut taken = 0;
    let changed = |changes: &mut Vec<Change>| {
        vec![Event::BoardChanged {
            team_ref: team_ref.to_owned(),
            principal_ref: principal_ref.to_owned(),
            changes: std::mem::take(changes),
        }]
    };
    for change in changes {
        let length =
            AROUND_A_CHANGE + change.path.len() + change.content.chars().map(written_length).sum::<usize>();
        if !together.is_empty() && taken + length > ENTRY_CONTENT_BYTES {
            out.push(changed(&mut together));
            taken = 0;
        }
        if length <= ENTRY_CONTENT_BYTES {
            taken += length;
            together.push(change);
            continue;
        }
        let pieces = cut(&change.content);
        let count = pieces.len();
        for (piece, content) in pieces.into_iter().enumerate() {
            out.push(vec![Event::BoardPiece {
                team_ref: team_ref.to_owned(),
                principal_ref: principal_ref.to_owned(),
                change: Change {
                    path: change.path.clone(),
                    content: content.to_owned(),
                },
                piece: u32::try_from(piece).unwrap_or(u32::MAX),
                last: piece + 1 == count,
            }]);
        }
    }
    if !together.is_empty() {
        out.push(changed(&mut together));
    }
    out
}

/// A content cut where an entry is full, never inside a character.
fn cut(content: &str) -> Vec<&str> {
    let most = ENTRY_CONTENT_BYTES - 1024;
    let mut pieces = Vec::new();
    let (mut from, mut taken) = (0, 0);
    for (at, character) in content.char_indices() {
        let length = written_length(character);
        if taken + length > most {
            pieces.push(&content[from..at]);
            (from, taken) = (at, 0);
        }
        taken += length;
    }
    pieces.push(&content[from..]);
    pieces
}

/// A request about a board, read and let in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardRequest {
    /// `/v1/board/push`.
    Push {
        /// The team.
        team_ref: String,
        /// The principal that pushes.
        principal_ref: String,
        /// What it pushes.
        changes: Vec<Change>,
    },
    /// `/v1/board/changes`.
    Changes {
        /// The team.
        team_ref: String,
        /// The cursor of an earlier answer.
        after: Option<String>,
        /// The most changes to answer with.
        limit: usize,
    },
}

/// Whether a path is one of the board's two.
#[must_use]
pub fn known_path(path: &str) -> bool {
    matches!(path, PUSH_PATH | CHANGES_PATH)
}

/// Whether a path is one of the three about files.
#[must_use]
pub fn is_of_files(path: &str) -> bool {
    matches!(path, FILE_PUSH_PATH | FILE_READ_PATH | FILE_MISSING_PATH)
}

/// The longest body a request may have (the contract's sections 1 and 3d).
#[must_use]
pub fn longest_body(path: &str) -> usize {
    if path == PUSH_PATH {
        limits::MAX_PUSH_BYTES
    } else {
        limits::MAX_REQUEST_BYTES
    }
}

/// Reads one of the board's two requests, in the order every request is checked: the body's size, that it is
/// one JSON object, the credential, that its principal is an active member of the team it names, and then the
/// rest of it.
///
/// # Errors
/// The failure to answer with.
pub fn read(state: &State, request: Request<'_>) -> Result<BoardRequest, Error> {
    if request.body.len() > longest_body(request.path) {
        return Err(Error::body_over(longest_body(request.path)));
    }
    let document = Document::parse(request.body)?;
    let principal_ref = caller(state, request.caller)?;
    let team_ref = document.named_required_text("team_ref")?;
    is_member(state, principal_ref, &team_ref)?;
    if request.path == PUSH_PATH {
        let changes: Vec<Change> = document.required_list("changes")?;
        let most = limits::MAX_BOARD_CHANGES;
        if changes.len() > most {
            return Err(Error::too_long("changes", most, changes.len(), "changes"));
        }
        let length: usize = changes.iter().map(|change| change.content.len()).sum();
        if changes.len() > 1 && length > limits::MAX_CHANGE_BYTES {
            return Err(Error::too_long(
                "changes",
                limits::MAX_CHANGE_BYTES,
                length,
                "bytes",
            ));
        }
        return Ok(BoardRequest::Push {
            team_ref,
            principal_ref: principal_ref.to_owned(),
            changes,
        });
    }
    let most = limits::MAX_BOARD_CHANGES as i64;
    let limit = document.named_integer("limit", most, 1, most)?;
    waits(&document)?;
    Ok(BoardRequest::Changes {
        team_ref,
        after: document.named_text("after")?.filter(|after| !after.is_empty()),
        limit: usize::try_from(limit).unwrap_or(limits::MAX_BOARD_CHANGES),
    })
}

fn caller<'a>(state: &'a State, caller: Option<&str>) -> Result<&'a str, Error> {
    let known = caller.and_then(|hash| state.principal_of(hash));
    known.ok_or_else(Error::unknown_credential)
}

fn is_member(state: &State, principal_ref: &str, team_ref: &str) -> Result<(), Error> {
    let team = state.teams.get(team_ref);
    if team.is_some_and(|team| team.active(principal_ref)) {
        Ok(())
    } else {
        Err(Error::not_member())
    }
}

/// The principal of a credential, if it is an active member of the team that a request about a file names (the contract's
/// section 3g), in the order of [`read`].
///
/// # Errors
/// `unauthenticated` for a credential that is not known, `invalid_input` when no team is named, and `unauthorized` for whoever is
/// no member of it.
pub fn member(state: &State, credential: Option<&str>, team_ref: &str) -> Result<String, Error> {
    let principal_ref = caller(state, credential)?;
    if team_ref.is_empty() {
        return Err(Error::required("team_ref"));
    }
    is_member(state, principal_ref, team_ref)?;
    Ok(principal_ref.to_owned())
}

/// Whether an installation is an owner's of a team, and whether the team is moving here from another backend: its move is open.
#[must_use]
pub fn owns(state: &State, principal_ref: &str, team_ref: &str, now: Timestamp) -> (bool, bool) {
    state.teams.get(team_ref).map_or((false, false), |team| {
        let ticket = team.move_ticket.as_ref();
        (
            team.is_owner_installation(principal_ref),
            ticket.is_some_and(|ticket| now < ticket.ends_at),
        )
    })
}

fn waits(document: &Document) -> Result<i64, Error> {
    document.named_integer("wait_seconds", 0, 0, limits::RECEIVE_MAX_WAIT_SECONDS)
}

/// How long a read of what is new asked to wait, in seconds; zero for a body that is no such request.
#[must_use]
pub fn wait_seconds(body: &[u8]) -> u64 {
    Document::parse(body)
        .and_then(|document| waits(&document))
        .map_or(0, i64::unsigned_abs)
}

/// Applies events that each stand by themselves, as many in one entry as fit. Each entry that comes back is to be
/// appended to the log, in order.
pub fn pack(state: &mut State, events: Vec<Event>, now: Timestamp) -> Vec<Entry> {
    let mut entries = Vec::new();
    let (mut together, mut taken) = (Vec::new(), 0);
    for event in events {
        let record = Record::new(now, event);
        let length = record.encode().len() + 1;
        if !together.is_empty() && taken + length > ENTRY_CONTENT_BYTES {
            entries.push(state.enter(std::mem::take(&mut together)));
            taken = 0;
        }
        taken += length;
        together.push(record);
    }
    if !together.is_empty() {
        entries.push(state.enter(together));
    }
    entries
}

/// Puts records into the entry that was made last, as far as one entry holds them, and applies them. What it does not hold is entries
/// after it.
pub fn go_on(state: &mut State, entry: &mut Entry, events: Vec<Event>, now: Timestamp) -> Vec<Entry> {
    let mut taken = entry.encode().len();
    let mut events = events.into_iter().peekable();
    while let Some(event) = events.peek() {
        let record = Record::new(now, event.clone());
        taken += record.encode().len() + 1;
        if taken > ENTRY_CONTENT_BYTES {
            break;
        }
        state.go_on(entry, record);
        events.next();
    }
    pack(state, events.collect(), now)
}

/// Makes the records of a push and applies them: `file` names the board's file when the team has none yet. Who the
/// changes speak of is known before the changes are, so that a server that ends in between is pushed them again.
/// Each entry that comes back is to be appended to the log, in order.
pub fn commit(
    state: &mut State,
    team_ref: &str,
    principal_ref: &str,
    file: &str,
    changes: Vec<Change>,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Vec<Entry> {
    let Some(team) = state.teams.get(team_ref).filter(|_| !changes.is_empty()) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    if team.board.is_none() {
        events.push(Event::BoardOpened {
            team_ref: team_ref.to_owned(),
            file: file.to_owned(),
        });
    }
    let mut seen = Seen::default();
    changes.iter().for_each(|change| seen.take(change));
    events.extend(people::push(team, &seen, now, entropy));
    let mut made = pack(state, events, now);
    made.extend(
        entries(team_ref, principal_ref, changes)
            .into_iter()
            .map(|events| {
                let records: Vec<Record> = events.into_iter().map(|event| Record::new(now, event)).collect();
                state.enter(records)
            }),
    );
    made
}

#[cfg(test)]
mod tests {
    use super::{Change, Mark, Pieces, cursor, entries, read_cursor, refusal, takes_path};
    use crate::record::{Entry, LONGEST_ENCODED_BYTES, Record};
    use crate::time::Timestamp;

    const NAME: &str = "000000001-1767225600000-0000000a.json";

    fn change(content: &str) -> Change {
        Change {
            path: format!("items/00000000000000aa/{NAME}"),
            content: content.to_owned(),
        }
    }

    #[test]
    fn a_path_has_one_form() {
        for path in [
            "lists",
            "roadmap",
            "items/00000000000000aa",
            "people/x-1",
            "com10",
            "console",
            "a/b",
        ] {
            assert!(takes_path(&format!("{path}/{NAME}")), "{path}");
        }
        let long = "a".repeat(33);
        for path in [
            "",
            "/lists",
            "lists/",
            "a/b/c",
            "..",
            "items/..",
            ".",
            "Items",
            "items/A",
            "it ems",
            "items\\a",
            "con",
            "items/nul",
            "com1",
            "lpt9",
            "com0",
            "aux/b",
            "items/é",
            "a//b",
            ".stfolder",
            long.as_str(),
        ] {
            assert!(!takes_path(&format!("{path}/{NAME}")), "{path}");
        }
        for name in [
            "",
            "x.json",
            "000000001-1767225600000-0000000A.json",
            "000000001-1767225600000-0000000g.json",
            "00000001-1767225600000-0000000a.json",
            "000000001-1767225600000-0000000a.JSON",
            "000000001-1767225600000-0000000a.json~",
            "000000001_1767225600000-0000000a.json",
            "00000000a-1767225600000-0000000a.json",
            "000000001-1767225600000-0000000é.json",
            "000000001-1767225600000-0000000a.json/x",
        ] {
            assert!(!takes_path(&format!("lists/{name}")), "{name}");
        }
        assert!(!takes_path(NAME));
    }

    #[test]
    fn a_content_is_one_whole_json_document_of_any_shape() {
        let deep = format!("{}{}", "[".repeat(500_000), "]".repeat(500_000));
        for content in [
            "{}",
            " {\"schema\": 9, \"x\": [1e999, null]}\n",
            "7",
            "\"\"",
            "{\"a\":1,\"a\":2}",
            "\"\\ud800\"",
            deep.as_str(),
        ] {
            assert_eq!(refusal(&change(content)), None);
        }
        for content in [
            "",
            " ",
            "\0\0\0\0",
            "{",
            "{\"schema\":1,\"title\":\"a",
            "{}{}",
            "{}\0",
            "\u{feff}{}",
            "nul",
            "\"\n\"",
        ] {
            assert_eq!(refusal(&change(content)), Some("not_json"), "{content:?}");
        }
        let long = format!("\"{}\"", "x".repeat((1 << 20) - 2));
        assert_eq!(refusal(&change(&long)), None);
        assert_eq!(refusal(&change(&format!("{long} "))), Some("too_long"));
        let mut elsewhere = change("{}");
        elsewhere.path = format!("../{NAME}");
        assert_eq!(refusal(&elsewhere), Some("path"));
    }

    #[test]
    fn a_cursor_is_read_back_and_nothing_else_is_one() {
        let mut mark = Mark::new("f");
        assert_eq!(read_cursor(&mark.cursor()), Some((0, "")));
        mark.advance(&change("x"));
        assert_eq!(mark.cursor(), cursor(1, &mark.hash));
        assert_eq!(read_cursor(&mark.cursor()), Some((1, &mark.hash[..32])));
        // The same content at the same position is another board under another path.
        let mut elsewhere = Mark::new("f");
        elsewhere.advance(&Change {
            path: format!("later/{NAME}"),
            ..change("x")
        });
        assert_ne!(elsewhere.cursor(), mark.cursor());
        for text in ["", "b1", "b1.", "b1.0.x", "b1.-1.x", "b1.x.y", "c1.1.x", "b1.1"] {
            assert_eq!(read_cursor(text), None, "{text}");
        }
    }

    /// Everything a push may hold fits the log, and comes out of its records as it went in.
    #[test]
    fn every_entry_of_a_push_fits_the_log_and_the_pieces_make_the_change_again() {
        let whole = 1 << 20;
        let pushes = [
            vec![change("{}")],
            vec![change("")],
            vec![change(&"\u{1}".repeat(whole))],
            vec![change(&"\"".repeat(whole))],
            vec![change(&"漢".repeat(whole / 3))],
            vec![change(&"x".repeat(whole))],
            (0..500).map(|_| change(&"\u{1f}".repeat(2000))).collect(),
            vec![
                change("a"),
                change(&"y".repeat(200_000)),
                change("b"),
                change("c"),
            ],
        ];
        // The longest reference a team has here, of the characters JSON writes longest.
        let team_ref = "\u{1}".repeat(256);
        for push in pushes {
            let mut pieces = Pieces::default();
            let mut out = Vec::new();
            for events in entries(&team_ref, "p", push.clone()) {
                let records: Vec<Record> = events
                    .into_iter()
                    .map(|event| Record::new(Timestamp(i64::MAX), event))
                    .collect();
                for record in &records {
                    pieces.take(&record.event, &mut |team, change| {
                        assert_eq!(team, team_ref);
                        out.push(change.clone());
                    });
                }
                let length = Entry {
                    sequence: u64::MAX,
                    records,
                }
                .encode()
                .len();
                // Room for the record that opens a board in the same entry.
                assert!(length + 2048 < LONGEST_ENCODED_BYTES, "{length} bytes");
            }
            assert!(out == push);
            assert_eq!(pieces, Pieces::default());
        }
    }

    /// What a server that ended in the middle of a change left in the log becomes no change.
    #[test]
    fn a_change_with_a_piece_missing_is_none() {
        let long = change(&"x".repeat(300_000));
        let events: Vec<_> = entries("t", "p", vec![long.clone()]).concat();
        assert!(events.len() > 3);
        let whole = |events: &[&crate::record::Event]| {
            let (mut pieces, mut out) = (Pieces::default(), Vec::new());
            for event in events {
                pieces.take(event, &mut |_, change| out.push(change.clone()));
            }
            out
        };
        let all: Vec<_> = events.iter().collect();
        assert!(whole(&all) == [long.clone()]);
        // Ended after the first piece; the change is pushed again.
        assert!(whole(&[&all[..1], &all[..]].concat()) == [long]);
        // A piece in the middle is not there, and the first is not there.
        assert!(whole(&[&all[..1], &all[2..]].concat()).is_empty());
        assert!(whole(&all[1..]).is_empty());
        // Another change comes in between.
        let short = entries("t", "p", vec![change("{}")]).concat();
        assert!(whole(&[&all[..2], &[&short[0]], &all[2..]].concat()) == [change("{}")]);
    }
}
