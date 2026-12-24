//! A team's board as the app reads it: folded once, kept beside the engine, and gone on with from there.
//!
//! The engine says who a browser is and which changes a board has; it reads and folds none of them, because every
//! message of every team waits for that one thread. A fold is made at the first request for its board, on a thread
//! that answers no other request, goes on with each later change, and is let go of after an hour in which nobody asked. A
//! team that does not use the app has none.
//!
//! Each work item is kept as the text an answer has it in, with the position of the last change after which it reads
//! differently. So a browser is answered with what changed after its own position, and nothing is compared or
//! written again for it.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use brigade_board::Board;
use brigade_board::view::LIMITS;
use brigade_core::Error;
use brigade_core::access::Reader;
use brigade_core::board::Change;
use serde::Serialize;
use serde_json::json;
use tokio::sync::{Mutex as Turn, OwnedMutexGuard, Semaphore};

use crate::boards::Stand;
use crate::engine::{self, BoardAsk, Client};
use crate::note::note;

/// How long a fold is kept that nobody asks for.
const KEPT: Duration = Duration::from_secs(60 * 60);

/// How many boards are read, folded or searched at once: the machine's other work goes on beside them.
const AT_ONCE: usize = 4;

/// How many requests wait for a change at once, of one person in one team and of everybody. The server has 1,024
/// connections, and the members' sessions wait on them too.
const WAITING_OF_ONE: usize = 16;
const WAITING_OF_ALL: usize = 512;

/// How long somebody is told to wait who has more waiting than that, in milliseconds.
const COME_AGAIN_MS: u64 = 15_000;

/// The most work items a search answers with.
const MOST_FOUND: usize = 50;

/// A part of an answer as it is written, and the position after which it reads so.
struct Written {
    text: String,
    at: u64,
}

/// The parts of a board that are no work item's, by their names in an answer.
const PARTS: [&str; 5] = ["lists", "past_lists", "finished_list", "roadmap", "people"];

/// A team's board, folded.
#[derive(Default)]
pub struct Fold {
    /// The name of the board it is of.
    name: String,
    board: Board,
    position: u64,
    cursor: String,
    rows: BTreeMap<String, Written>,
    parts: [Option<Written>; 5],
    /// Before this position the fold does not know what else a change made read differently.
    floor: u64,
}

/// What cannot be written as JSON is nothing of a board's; the server says so and goes on.
fn text(value: &impl Serialize) -> Result<String, Error> {
    serde_json::to_string(value).map_err(|_| Error::internal("the server could not write its answer"))
}

impl Fold {
    /// Goes on to `stand`, with the changes between.
    fn take(&mut self, stand: &Stand, changes: &[Change]) -> Result<(), Error> {
        if self.name != stand.board {
            *self = Self {
                name: stand.board.clone(),
                ..Self::default()
            };
        }
        if stand.position == self.position && self.position > 0 {
            return Ok(());
        }
        let (first, before) = (self.position == 0, self.position);
        let mut touched: BTreeMap<&str, u64> = BTreeMap::new();
        let mut of_people = 0;
        for (change, position) in changes.iter().zip(before + 1..) {
            let mut parts = change.path.split('/');
            match (parts.next(), parts.next()) {
                (Some("items"), Some(id)) => drop(touched.insert(id, position)),
                (Some("people"), _) => of_people = position,
                _ => {}
            }
        }
        let files = changes
            .iter()
            .map(|change| (change.path.as_str(), change.content.as_bytes()));
        self.board.put(files);
        self.position = stand.position;
        self.cursor.clone_from(&stand.cursor);
        // What a work item is told as depends on the people as well, and on nothing else that is not its own.
        if first || of_people > 0 {
            for item in self.board.items() {
                let text = text(&item.row())?;
                let at = touched.get(item.id.as_str()).copied();
                match self.rows.get_mut(&item.id) {
                    Some(row) if row.text == text && at.is_none() => {}
                    _ => {
                        let at = at.unwrap_or(stand.position);
                        self.rows.insert(item.id.clone(), Written { text, at });
                    }
                }
            }
        } else {
            for (id, at) in touched {
                if let Some(item) = self.board.item(id) {
                    let text = text(&item.row())?;
                    self.rows.insert(id.to_owned(), Written { text, at });
                }
            }
        }
        if first {
            // An earlier fold may have read differently for a change of the people, and nobody knows where. And one of a
            // board past the cap may have had a work item that this one has not.
            self.floor = if self.board.is_past_the_cap() {
                stand.position
            } else {
                of_people
            };
        }
        // Past the most that a board shows a work item can fall out of it, and no answer says that one is gone.
        if self.rows.len() != self.board.items().count() {
            let board = &self.board;
            self.rows.retain(|id, _| board.item(id).is_some());
            self.floor = stand.position;
        }
        let frame = self.board.frame();
        let parts = [
            text(&frame.lists)?,
            text(&frame.past_lists)?,
            text(&frame.finished_list)?,
            text(&frame.roadmap)?,
            text(&frame.people)?,
        ];
        for (had, text) in self.parts.iter_mut().zip(parts) {
            if had.as_ref().is_none_or(|had| had.text != text) {
                let at = stand.position;
                *had = Some(Written { text, at });
            }
        }
        Ok(())
    }

    /// The parts that read differently after a position, as members of an answer.
    fn parts_after(&self, position: u64) -> String {
        let mut members = String::new();
        for (name, part) in PARTS.iter().zip(&self.parts) {
            if let Some(part) = part.as_ref().filter(|part| part.at > position || position == 0) {
                members.push_str(&format!(",\"{name}\":{}", part.text));
            }
        }
        members
    }

    /// The whole board but the texts.
    fn whole(&self, team_ref: &str, reader: &Reader, build: &str) -> Result<String, Error> {
        let mut answer = format!(
            "{{\"team_ref\":{},\"team_name\":{},{},\"limits\":{}{},\"items\":[",
            text(&team_ref)?,
            text(&reader.team_name)?,
            self.stands(reader, build)?,
            text(&LIMITS)?,
            self.parts_after(0),
        );
        let rows = self.board.by_number().into_iter();
        listed(&mut answer, rows.filter_map(|item| self.rows.get(&item.id)));
        answer.push_str("]}");
        Ok(answer)
    }

    /// What is another than it was at the position `from`; none when the fold does not know that.
    fn since(&self, from: u64, reader: &Reader, build: &str) -> Result<Option<String>, Error> {
        if from < self.floor || from > self.position {
            return Ok(None);
        }
        let mut answer = format!("{{{}", self.stands(reader, build)?);
        if from < self.position {
            answer.push_str(&self.parts_after(from));
        }
        answer.push_str(",\"items\":[");
        listed(&mut answer, self.rows.values().filter(|row| row.at > from));
        answer.push_str("]}");
        Ok(Some(answer))
    }

    /// Who reads, with which build of the app, and up to where.
    fn stands(&self, reader: &Reader, build: &str) -> Result<String, Error> {
        Ok(format!(
            "\"you\":{},\"app\":{},\"position\":{},\"cursor\":{}",
            text(&reader.person_id)?,
            text(&build)?,
            self.position,
            text(&self.cursor)?,
        ))
    }

    fn item(&self, id: &str) -> Result<String, Error> {
        let item = self.board.item(id).ok_or_else(Error::no_such_work_item)?;
        Ok(format!(
            "{{\"position\":{},\"item\":{}}}",
            self.position,
            text(&item.whole())?
        ))
    }

    fn found(&self, query: &str) -> Result<String, Error> {
        let (found, more) = self.board.search(query, MOST_FOUND);
        let mut answer = json!({"found": found});
        if more {
            answer["more"] = json!(true);
        }
        text(&answer)
    }
}

fn listed<'a>(answer: &mut String, rows: impl Iterator<Item = &'a Written>) {
    for (index, row) in rows.enumerate() {
        if index > 0 {
            answer.push(',');
        }
        answer.push_str(&row.text);
    }
}

/// What a browser asks of a board.
pub enum Question {
    Board,
    Item(String),
    /// What changed after a cursor.
    Changes(String),
    Search(String),
}

struct Kept {
    fold: Arc<Turn<Fold>>,
    asked_at: Instant,
}

/// The folds of the boards that somebody asked for lately.
pub struct Folds {
    kept: Mutex<HashMap<String, Kept>>,
    at_once: Semaphore,
    waiting: Mutex<HashMap<(String, String), usize>>,
    /// Which build of the app this server has.
    build: String,
}

/// The place of one request that waits, given back when it ends.
struct Place<'a> {
    folds: &'a Folds,
    of: (String, String),
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut waiting = held(&self.folds.waiting);
        if let Some(count) = waiting.get_mut(&self.of) {
            *count -= 1;
            if *count == 0 {
                waiting.remove(&self.of);
            }
        }
    }
}

/// What a lock holds. Nothing here is half done when its holder ends.
fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Folds {
    pub fn new(build: &str) -> Self {
        Self {
            kept: Mutex::default(),
            at_once: Semaphore::new(AT_ONCE),
            waiting: Mutex::default(),
            build: build.to_owned(),
        }
    }

    /// Lets go of the folds that nobody asked for in an hour.
    pub fn let_go(&self, now: Instant) {
        held(&self.kept).retain(|_, kept| now.duration_since(kept.asked_at) < KEPT);
    }

    fn fold(&self, team_ref: &str) -> Arc<Turn<Fold>> {
        let mut kept = held(&self.kept);
        let kept = kept.entry(team_ref.to_owned()).or_insert_with(|| Kept {
            fold: Arc::default(),
            asked_at: Instant::now(),
        });
        kept.asked_at = Instant::now();
        Arc::clone(&kept.fold)
    }

    /// Answers a browser that asks something of a team's board: the text of the answer's `result`.
    ///
    /// The engine is asked who the browser is in the same step as what is new, so nobody is answered with a change
    /// that came after they were let out.
    ///
    /// # Errors
    /// `unauthenticated` and `unauthorized` for a browser that is not let in, `conflict` for a team that has no
    /// board, and what the question is refused with.
    pub async fn answer(
        &self,
        engine: &Client,
        browser: Option<String>,
        team_ref: &str,
        question: Question,
    ) -> Result<String, Error> {
        let ask = |folded| BoardAsk {
            browser: browser.clone(),
            team_ref: team_ref.to_owned(),
            after: match &question {
                Question::Changes(after) => Some(after.clone()),
                _ => None,
            },
            folded,
        };
        // Before a fold is made or kept for anybody.
        stand_of(&engine.board(ask(None)).await?)?;
        let mut fold: OwnedMutexGuard<Fold> = self.fold(team_ref).lock_owned().await;
        let had = (fold.name.clone(), fold.position);
        let engine::Board {
            reader,
            stand,
            unread,
        } = engine.board(ask(Some(had))).await?;
        let stand = stand.ok_or_else(Error::no_board)?;
        let _one = self.at_once.acquire().await;
        let (build, team_ref) = (self.build.clone(), team_ref.to_owned());
        let answering = tokio::task::spawn_blocking(move || {
            let changes = unread.map_or_else(|| Ok(Vec::new()), |unread| unread.read())?;
            fold.take(&stand, &changes)?;
            match question {
                Question::Board => fold.whole(&team_ref, &reader, &build),
                Question::Item(id) => fold.item(&id),
                Question::Search(query) => fold.found(&query),
                Question::Changes(_) => {
                    let since = stand.from.map(|from| fold.since(from, &reader, &build));
                    Ok(since
                        .transpose()?
                        .flatten()
                        .unwrap_or_else(|| "{\"reset\":true}".to_owned()))
                }
            }
        });
        answering.await.unwrap_or_else(|_| {
            note("a board could not be folded");
            Err(Error::internal("the server could not read the team's board"))
        })
    }

    /// Waits until a team's board goes on from the cursor `after`, for `wait` at most. Whether the browser is still
    /// let in is asked each time that anything on the server changed.
    ///
    /// # Errors
    /// As [`Self::answer`]'s, at once when the browser is let out; and `rate_limited` when too many wait already.
    pub async fn moved(
        &self,
        engine: &Client,
        browser: Option<&String>,
        (team_ref, after): (&str, &str),
        wait: Duration,
        stopping: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<(), Error> {
        let deadline = tokio::time::Instant::now() + wait;
        let mut changes = engine.changes();
        let mut place = None;
        loop {
            changes.borrow_and_update();
            let ask = BoardAsk {
                browser: browser.cloned(),
                team_ref: team_ref.to_owned(),
                after: Some(after.to_owned()),
                folded: None,
            };
            let board = engine.board(ask).await?;
            let stand = stand_of(&board)?;
            if stand.from != Some(stand.position)
                || tokio::time::Instant::now() >= deadline
                || *stopping.borrow()
            {
                return Ok(());
            }
            if place.is_none() {
                place = Some(self.place(team_ref, &board.reader.person_id)?);
            }
            tokio::select! {
                changed = changes.changed() => {
                    if changed.is_err() {
                        return Err(Error::unavailable("the server is stopping"));
                    }
                }
                () = tokio::time::sleep_until(deadline) => {}
                _ = stopping.changed() => {}
            }
        }
    }

    fn place(&self, team_ref: &str, person_id: &str) -> Result<Place<'_>, Error> {
        let mut waiting = held(&self.waiting);
        let of = (team_ref.to_owned(), person_id.to_owned());
        let (theirs, all) = (
            waiting.get(&of).copied().unwrap_or(0),
            waiting.values().sum::<usize>(),
        );
        if theirs >= WAITING_OF_ONE || all >= WAITING_OF_ALL {
            return Err(Error::rate_limited("waiting", COME_AGAIN_MS));
        }
        *waiting.entry(of.clone()).or_default() += 1;
        Ok(Place { folds: self, of })
    }
}

fn stand_of(board: &engine::Board) -> Result<&Stand, Error> {
    board.stand.as_ref().ok_or_else(Error::no_board)
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};

    use super::*;

    fn changes() -> Vec<Change> {
        let files: Value = serde_json::from_str(include_str!("../../../../app/examples/files.json")).unwrap();
        let of = |file: &Value, name: &str| file[name].as_str().unwrap().to_owned();
        let files = files["files"].as_array().unwrap().iter();
        files
            .map(|file| Change {
                path: of(file, "path"),
                content: of(file, "text"),
            })
            .collect()
    }

    fn stand(position: usize) -> Stand {
        Stand {
            board: "1".into(),
            position: position as u64,
            cursor: format!("c{position}"),
            from: None,
        }
    }

    fn reader() -> Reader {
        Reader {
            person_id: "p".into(),
            team_name: "ops".into(),
        }
    }

    /// A fold that went on in steps that end at each of `ends`.
    fn folded(changes: &[Change], ends: &[usize]) -> Fold {
        let mut fold = Fold::default();
        let mut from = 0;
        for end in ends {
            fold.take(&stand(*end), &changes[from..*end]).unwrap();
            from = *end;
        }
        fold
    }

    fn whole(fold: &Fold) -> Map<String, Value> {
        let whole = fold.whole("t", &reader(), "app").unwrap();
        serde_json::from_str(&whole).unwrap()
    }

    /// What the app has after an answer: each member that is there in the place of the one it had, and each work item.
    fn gone_on(mut had: Map<String, Value>, since: Map<String, Value>) -> Map<String, Value> {
        for (name, value) in since {
            if name != "items" {
                had.insert(name, value);
                continue;
            }
            let items = had["items"].as_array_mut().unwrap();
            for item in value.as_array().unwrap() {
                items.retain(|had| had["id"] != item["id"]);
                items.push(item.clone());
            }
            items.sort_by_key(|item| (item["number"].as_u64(), item["id"].as_str().map(str::to_owned)));
        }
        had
    }

    /// From wherever a browser is, and however the server went on from there, what changed makes its board the one
    /// that is read whole.
    #[test]
    fn what_changed_makes_an_older_board_the_new_one() {
        let changes = changes();
        let last = changes.len();
        let (mut followed, mut read_again) = (0, 0);
        for from in 1..=last {
            let had = whole(&folded(&changes, &[from]));
            for to in from..=last {
                let every: Vec<usize> = (1..=to).collect();
                for ends in [vec![to], vec![from, to], every] {
                    let fold = folded(&changes, &ends);
                    let now = whole(&fold);
                    let Some(since) = fold.since(from as u64, &reader(), "app").unwrap() else {
                        read_again += 1;
                        // Whoever is at the fold's last step or later never has to read it all again.
                        assert!(ends.len() == 1 && from < to, "{from} to {to} by {ends:?}");
                        continue;
                    };
                    followed += 1;
                    let mut gone = gone_on(had.clone(), serde_json::from_str(&since).unwrap());
                    let mut now = now;
                    for board in [&mut gone, &mut now] {
                        let items = board["items"].as_array_mut().unwrap();
                        items.sort_by_key(|item| item["id"].as_str().map(str::to_owned));
                    }
                    assert_eq!(
                        Value::Object(gone),
                        Value::Object(now),
                        "{from} to {to} by {ends:?}"
                    );
                }
            }
        }
        assert!(
            followed > read_again && read_again > 0,
            "{followed} and {read_again}"
        );
    }

    #[test]
    fn only_what_changed_is_told() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let position = changes.len() as u64;
        let since = |fold: &Fold, from| fold.since(from, &reader(), "app").unwrap().unwrap();
        assert!(since(&fold, position).ends_with(",\"items\":[]}"));
        let content = json!({"v": 1, "at": "2026-12-24T00:00:00Z", "member": "sam@example.com", "op": "comment",
                             "id": "1767225600000-0000000a", "text": "Seen."});
        let one = Change {
            path: "items/00000000000000b1/000000099-1767225600000-0000000a.json".into(),
            content: content.to_string(),
        };
        fold.take(&stand(changes.len() + 1), &[one]).unwrap();
        let told: Value = serde_json::from_str(&since(&fold, position)).unwrap();
        assert_eq!(told["items"].as_array().unwrap().len(), 1, "{told}");
        assert_eq!(told["items"][0]["id"], "00000000000000b1");
        assert_eq!(told.get("lists"), None);
        assert!(fold.since(position + 2, &reader(), "app").unwrap().is_none());
    }

    /// A work item more than a board shows puts another out, and a fold that began after it cannot say which.
    #[test]
    fn past_the_most_a_board_shows_an_older_one_is_read_again() {
        let one = |n: usize| Change {
            path: format!("items/{n:016x}/000000001-1767225600000-00000001.json"),
            content: format!(
                r#"{{"v":1,"item":"{n:016x}","seq":1,"at":"2026-01-01T00:00:00Z","set":{{"number":{},"title":"t","list":"todo"}}}}"#,
                n + 1
            ),
        };
        let most = 20_000;
        let mut changes: Vec<Change> = (1..=most).map(one).collect();
        let since = |fold: &Fold, from: usize| fold.since(from as u64, &reader(), "app").unwrap();
        assert!(since(&folded(&changes, &[most]), most - 1).is_some());
        changes.push(one(0));
        for ends in [vec![most + 1], vec![most, most + 1]] {
            let fold = folded(&changes, &ends);
            assert_eq!(whole(&fold)["items"].as_array().unwrap().len(), most);
            assert!(since(&fold, most).is_none(), "{ends:?}");
            assert!(since(&fold, most + 1).is_some(), "{ends:?}");
        }
    }

    /// A board that was put in another's place is folded from its first change.
    #[test]
    fn another_board_is_folded_anew() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let mut other = stand(3);
        other.board = "2".into();
        fold.take(&other, &changes[..3]).unwrap();
        assert_eq!(whole(&fold), whole(&folded(&changes, &[3])));
    }

    #[test]
    fn a_fold_is_let_go_of_when_nobody_asks_for_it() {
        let folds = Folds::new("app");
        folds.fold("t");
        let now = Instant::now();
        folds.let_go(now);
        assert_eq!(held(&folds.kept).len(), 1);
        folds.let_go(now + KEPT + Duration::from_secs(1));
        assert_eq!(held(&folds.kept).len(), 0);
    }

    #[test]
    fn no_more_wait_than_may() {
        let folds = Folds::new("app");
        let mut places: Vec<_> = (0..WAITING_OF_ONE)
            .map(|_| folds.place("t", "p").unwrap())
            .collect();
        assert!(folds.place("t", "p").is_err());
        places.push(folds.place("t", "q").unwrap());
        places.remove(0);
        places.push(folds.place("t", "p").unwrap());
        for one in places.len()..WAITING_OF_ALL {
            places.push(folds.place("t", &format!("other {one}")).unwrap());
        }
        assert!(folds.place("t", "last").is_err());
        drop(places);
        assert!(held(&folds.waiting).is_empty());
    }
}
