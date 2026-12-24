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
use brigade_board::act::{Act, Key, Reason, Refusal};
use brigade_board::change::{MAX_LABEL, clean_label};
use brigade_board::item::Item;
use brigade_board::view::LIMITS;
use brigade_board::write::{Author, File};
use brigade_core::access::Reader;
use brigade_core::board::Change;
use brigade_core::people::instant;
use brigade_core::{Code, Error};
use ring::digest::{SHA256, digest};
use serde::Serialize;
use serde_json::json;
use tokio::sync::{Mutex as Turn, OwnedMutexGuard, Semaphore};

use crate::boards::Stand;
use crate::engine::{self, BoardAsk, Client, Put};
use crate::note::{note, now};
use crate::said;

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

/// How often an act is judged at most while changes of others come between.
const TRIES: usize = 8;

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
        // The last position of a change that other work items may read differently for: of the people, of the lists, and
        // of a roadmap item, with which those under it are put off.
        let mut of_others = 0;
        let is_roadmap = |board: &Board, id: &str| board.item(id).is_some_and(Item::is_roadmap);
        let were: Vec<&str> = changes
            .iter()
            .filter_map(|change| change.path.strip_prefix("items/")?.split('/').next())
            .filter(|id| is_roadmap(&self.board, id))
            .collect();
        for (change, position) in changes.iter().zip(before + 1..) {
            let mut parts = change.path.split('/');
            match (parts.next(), parts.next()) {
                (Some("items"), Some(id)) => drop(touched.insert(id, position)),
                (Some("people" | "lists"), _) => of_others = position,
                _ => {}
            }
        }
        let files = changes
            .iter()
            .map(|change| (change.path.as_str(), change.content.as_bytes()));
        self.board.put(files);
        self.position = stand.position;
        self.cursor.clone_from(&stand.cursor);
        for (id, at) in &touched {
            if were.contains(id) || is_roadmap(&self.board, id) {
                of_others = of_others.max(*at);
            }
        }
        if first || of_others > 0 {
            for item in self.board.items() {
                let text = text(&self.board.row(item))?;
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
                    let text = text(&self.board.row(item))?;
                    self.rows.insert(id.to_owned(), Written { text, at });
                }
            }
        }
        if first {
            // An earlier fold may have read differently for such a change, and nobody knows where. And one of a
            // board past the cap may have had a work item that this one has not.
            self.floor = if self.board.is_past_the_cap() {
                stand.position
            } else {
                of_others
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
            text(&self.board.whole(item))?
        ))
    }

    /// What an act comes to on this board. `of` says which act on which board it is, and with the person it makes the
    /// names of the change, so that the act finds that change when it is sent again.
    fn judge(&self, act: &Act, reader: &Reader, of: &str) -> Result<Next, Error> {
        let key_of = |person: &str| {
            let hash = digest(&SHA256, format!("brigade act\n{person}\n{of}").as_bytes());
            Key::of(std::array::from_fn(|at| hash.as_ref()[at]))
        };
        // Whoever was somebody else when they sent it first left the file under the id they had then.
        let former = self.board.people.former();
        let were = former.filter_map(|(id, now)| (now == reader.person_id).then_some(id));
        for person in std::iter::once(reader.person_id.as_str()).chain(were) {
            if let Some(made) = act.made(&self.board, person, &key_of(person)) {
                // Nobody knows any more what else it changed then, so the browser is told all of that.
                return Ok(Next::Answer(self.told(made.item.as_deref(), true, 0)?));
            }
        }
        let key = key_of(&reader.person_id);
        let mut author = Author {
            member: &clean_label(&reader.name),
            person: &reader.person_id,
            session: "",
            at: instant(now()),
            random: &mut |out| key.fill(out),
        };
        let made = act
            .make(&self.board, &mut author)
            .map_err(|refusal| refused(refusal, act.crowded(&self.board).map(|item| item.number)))?;
        let Some(File { path, bytes }) = made.file else {
            let answer = self.told(made.item.as_deref(), false, self.position)?;
            return Ok(Next::Answer(answer));
        };
        let content =
            String::from_utf8(bytes).map_err(|_| Error::internal("the server could not write a change"))?;
        let change = Change { path, content };
        Ok(Next::Put(reader.person_id.clone(), change, made.item))
    }

    /// What an act touched, as it is now: its work item, and what else reads differently after the position `from`.
    fn told(&self, item: Option<&str>, changed: bool, from: u64) -> Result<String, Error> {
        let mut answer = format!("{{\"position\":{},\"changed\":{changed}", self.position);
        if from < self.position {
            answer.push_str(&self.parts_after(from));
        }
        if let Some(id) = item {
            let row = self.rows.get(id).ok_or_else(Error::no_such_work_item)?;
            answer.push_str(&format!(",\"item\":{}", row.text));
        }
        answer.push('}');
        Ok(answer)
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

/// What is next with an act.
enum Next {
    /// It is done, or there is nothing to do: the answer.
    Answer(String),
    /// Whose it is, the change to put on the board, and the work item it is about.
    Put(String, Change, Option<String>),
}

/// A refused act as its error, in a sentence for whoever made it. `crowded` is the number of the work item that makes
/// room where there was none.
fn refused(refusal: Refusal, crowded: Option<i64>) -> Error {
    let Refusal { reason, field } = refusal;
    let name = match field {
        "text" => "comment",
        "tags" => "tag",
        "to" => "name",
        "for" => "text of what it waits for",
        "lists" | "name" => "name of a list",
        field => field,
    };
    let most = match field {
        "title" => LIMITS.title,
        "description" => LIMITS.description,
        "text" => LIMITS.comment,
        "tags" => LIMITS.tag,
        "for" => LIMITS.wait,
        "lists" | "name" => LIMITS.list_name,
        _ => MAX_LABEL,
    };
    let sentence = match (reason, field) {
        (Reason::TextChanged, _) => &format!("Somebody changed the {field} while you wrote."),
        (Reason::ListsChanged, _) => {
            "Somebody else has changed the board's lists. Look at them as they are now, and do it again."
        }
        (Reason::NoSuchWorkItem, _) => "The board has no such work item.",
        (Reason::NoSuchList, _) => "The board does not have that list any more.",
        (Reason::NoSuchPerson, _) => "That person is not in the team any more.",
        (Reason::NotARoadmapItem, _) => "That is a work item, and no roadmap item.",
        (Reason::IsARoadmapItem, "place") => "A roadmap item has its place on the roadmap.",
        (Reason::IsARoadmapItem, _) => "A roadmap item goes under none.",
        (Reason::RoadmapItemClosed, _) => "That roadmap item has ended.",
        (Reason::WaitsOnItself, _) => "The two would wait on each other, and neither would ever be done.",
        (Reason::WordsNeeded, _) => "Say in a few words what it waits for.",
        (Reason::Empty, "lists") => "A board has one list at least, and each has a name.",
        (Reason::Empty, _) => &format!("The {name} is empty."),
        (Reason::TooLong, _) => &format!("The {name} has more than {most} characters."),
        (Reason::SecretShaped, _) => {
            "This looks like it has a password or a key in it, and the whole team can read the board. Take it out."
        }
        (Reason::TooMany, "tags") => &format!("A work item has {} tags at most.", LIMITS.tags),
        (Reason::TooMany, "waits_on") => &format!("It can wait on {} things at most.", LIMITS.waits),
        (Reason::TooMany, "lists") => &format!("A board has {} lists at most.", LIMITS.lists),
        (Reason::TooMany, _) => &format!(
            "The roadmap has {} open items, and takes no more.",
            LIMITS.roadmap
        ),
        (Reason::Duplicate, "lists") => "Two lists would have one name.",
        (Reason::Duplicate, "roadmap") => "A roadmap item is named twice.",
        (Reason::Duplicate, _) => "This could not be added. Add it once more.",
        (Reason::NameTaken, _) => "Another list has that name already.",
        (Reason::NeighboursGone, _) => {
            "The work items it was to go between are not in that list any more. Look at the list as it is now, and do it again."
        }
        (Reason::NoRoom, _) => {
            let first = crowded.map_or_else(
                || "Put this one elsewhere in the list.".to_owned(),
                |number| {
                    format!("Put {number} elsewhere in the list and then back where it is now, which makes room, and then this one.")
                },
            );
            &format!("So many work items were put at that spot that there is no room left in it. {first}")
        }
        (Reason::BoardFull, "title") => "The board has as many work items as it can have.",
        (Reason::BoardFull, "id") => "This work item has as many changes as it can have.",
        (Reason::BoardFull, _) => "This was changed as often as the board can hold.",
    };
    let code = match reason {
        Reason::TextChanged | Reason::ListsChanged | Reason::NeighboursGone | Reason::NoRoom => {
            Code::Conflict
        }
        Reason::NoSuchWorkItem => Code::NotFound,
        _ => Code::InvalidInput,
    };
    Error::act_refused(code, sentence, reason.word(), field)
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
    /// Writes a line of the server's log.
    note: Box<dyn Fn(&str) + Send + Sync>,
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
            note: Box::new(note),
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

    /// Goes on with the fold of a team's board to where the board stands, and does `work` with it, on a thread that
    /// answers no other request.
    ///
    /// The engine is asked who the browser is in the same step as what is new, so nobody is answered with a change
    /// that came after they were let out.
    async fn with<T: Send + 'static>(
        &self,
        engine: &Client,
        mut fold: OwnedMutexGuard<Fold>,
        ask: BoardAsk,
        work: impl FnOnce(&Fold, &Reader, &Stand) -> Result<T, Error> + Send + 'static,
    ) -> Result<(OwnedMutexGuard<Fold>, T), Error> {
        let folded = Some((fold.name.clone(), fold.position));
        let board = engine.board(BoardAsk { folded, ..ask }).await?;
        let stand = board.stand.ok_or_else(Error::no_board)?;
        let _one = self.at_once.acquire().await;
        let working = tokio::task::spawn_blocking(move || {
            let changes = board
                .unread
                .map_or_else(|| Ok(Vec::new()), |unread| unread.read())?;
            fold.take(&stand, &changes)?;
            let made = work(&fold, &board.reader, &stand)?;
            Ok((fold, made))
        });
        working.await.unwrap_or_else(|_| {
            note("a board could not be folded");
            Err(Error::internal("the server could not read the team's board"))
        })
    }

    /// Answers a browser that asks something of a team's board: the text of the answer's `result`.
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
        let after = match &question {
            Question::Changes(after) => Some(after.clone()),
            _ => None,
        };
        let ask = BoardAsk {
            browser,
            team_ref: team_ref.to_owned(),
            after,
            folded: None,
        };
        // Before a fold is made or kept for anybody.
        stand_of(&engine.board(ask.clone()).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let (build, team_ref) = (self.build.clone(), team_ref.to_owned());
        let answering = self.with(engine, fold, ask, move |fold, reader, stand| match question {
            Question::Board => fold.whole(&team_ref, reader, &build),
            Question::Item(id) => fold.item(&id),
            Question::Search(query) => fold.found(&query),
            Question::Changes(_) => {
                let since = stand.from.map(|from| fold.since(from, reader, &build));
                Ok(since
                    .transpose()?
                    .flatten()
                    .unwrap_or_else(|| "{\"reset\":true}".to_owned()))
            }
        });
        Ok(answering.await?.1)
    }

    /// Does an act of somebody's, once: the text of the answer's `result`.
    ///
    /// The act is judged against the board as the fold has it, beside the engine, and the engine takes the change it
    /// comes to if the board still stands there and the person is still let in. When a colleague's change came
    /// between, the act is judged again on the board with that one. The team's fold is held throughout, so the acts of
    /// one team are done one after the other and only a push of a member can come between.
    ///
    /// # Errors
    /// As [`Self::answer`]'s; what the act is refused with; `rate_limited` for an account that has pushed its bytes of
    /// the hour; and `unavailable` when the board would not stand still.
    pub async fn act(
        &self,
        engine: &Client,
        browser: Option<String>,
        (team_ref, act_id): (&str, &str),
        act: Act,
    ) -> Result<String, Error> {
        let ask = BoardAsk {
            browser: browser.clone(),
            team_ref: team_ref.to_owned(),
            after: None,
            folded: None,
        };
        stand_of(&engine.board(ask.clone()).await?)?;
        let mut fold = self.fold(team_ref).lock_owned().await;
        let (act, of) = (Arc::new(act), format!("{team_ref}\n{act_id}"));
        let mut team_name = String::new();
        for _ in 0..TRIES {
            let (act, of) = (Arc::clone(&act), of.clone());
            let judging = self.with(engine, fold, ask.clone(), move |fold, reader, _| {
                Ok((fold.judge(&act, reader, &of)?, reader.team_name.clone()))
            });
            let (judged, (next, name)) = judging.await?;
            (fold, team_name) = (judged, name);
            let (person_id, change, item) = match next {
                Next::Answer(answer) => return Ok(answer),
                Next::Put(person_id, change, item) => (person_id, change, item),
            };
            let from = fold.position;
            let put = Put {
                browser: browser.clone(),
                team_ref: team_ref.to_owned(),
                person_id,
                made_of: (fold.name.clone(), from),
                change,
            };
            if engine.put(put).await? {
                let answering = self.with(engine, fold, ask, move |fold, _, _| {
                    fold.told(item.as_deref(), true, from)
                });
                return Ok(answering.await?.1);
            }
        }
        (self.note)(&said::of_a_busy_board(&team_name, team_ref, TRIES));
        Err(Error::unavailable(
            "The board changed again and again while this was written. Try again in a moment.",
        ))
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
            person_id: "00000000000000c1".into(),
            name: "Kim Ortiz".into(),
            account: "a".into(),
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

    /// Does an act on a fold as [`Folds::act`] does, with nobody else about.
    fn does(fold: &mut Fold, act_id: &str, act: &Value) -> Result<Value, Error> {
        let act: Act = serde_json::from_value(act.clone()).unwrap();
        let answer = match fold.judge(&act, &reader(), act_id)? {
            Next::Answer(answer) => answer,
            Next::Put(_, change, item) => {
                let from = fold.position;
                let stand = stand(usize::try_from(from).unwrap() + 1);
                fold.take(&stand, &[change])?;
                fold.told(item.as_deref(), true, from)?
            }
        };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// An act that meets another change at every try is given up after the last one, and may be sent again. The log has
    /// one line of it, with the team, and with nothing of the person or of what they wrote.
    #[test]
    fn an_act_on_a_board_that_never_stands_still_is_to_be_sent_again() {
        let (engine, thread) = engine::never_still(reader);
        let act = serde_json::from_value(json!({"do": "add", "title": "One"})).unwrap();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let mut folds = Folds::new("app");
        let to = Arc::clone(&lines);
        folds.note = Box::new(move |line| held(&to).push(line.to_owned()));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let said = runtime.block_on(async move { folds.act(&engine, None, ("t", "1"), act).await });
        let error = said.unwrap_err();
        assert_eq!((error.code, error.code.retryable()), (Code::Unavailable, true));
        assert!(error.message.contains("again and again"), "{}", error.message);
        assert_eq!(thread.join().unwrap(), TRIES);
        let line = "the board of team ops (t) changed during each of 8 tries to put one change from the app on it; \
                    the app sends that one again";
        assert_eq!(*held(&lines), [line]);
    }

    #[test]
    fn a_spot_with_no_room_says_what_makes_room() {
        let refusal = Refusal {
            reason: Reason::NoRoom,
            field: "place",
        };
        let with = refused(refusal, Some(12));
        assert_eq!(
            (with.code, with.message.contains("Put 12 elsewhere")),
            (Code::Conflict, true)
        );
        assert!(
            refused(refusal, None)
                .message
                .ends_with("Put this one elsewhere in the list.")
        );
    }

    /// The app is built and tested against these answers.
    #[test]
    fn the_acts_of_the_apps_examples_are_answered_as_they_say() {
        let files: Value = serde_json::from_str(include_str!("../../../../app/examples/files.json")).unwrap();
        let first = usize::try_from(files["board"].as_u64().unwrap()).unwrap();
        let changes = changes();
        let examples: Value =
            serde_json::from_str(include_str!("../../../../app/examples/act.json")).unwrap();
        // What is the clock's and the randomness's.
        let plain = |answer: &mut Value, id: &Value| {
            let new = answer["item"]["id"].clone();
            if let Some(item) = answer["item"].as_object_mut() {
                item.remove("updated_at");
                if *id == Value::Null {
                    item.remove("id");
                    item.remove("created_at");
                    // It ends in the id.
                    item.remove("place");
                }
            }
            for named in answer["roadmap"].as_array_mut().into_iter().flatten() {
                if *id == Value::Null && *named == new {
                    *named = json!("new");
                }
            }
        };
        let mut held = 0;
        for example in examples.as_array().unwrap() {
            let (shows, act) = (&example["shows"], &example["asks"]["act"]);
            let mut wanted = example["answers"].clone();
            let error = &wanted["error"];
            // A text that is not in the example, two answers that no act makes, and one of another board.
            if act["text"] == "(left out)"
                || error["code"] == "rate_limited"
                || error["details"]["reason"] == "board_moving"
                || act["list"] == "review"
            {
                continue;
            }
            held += 1;
            let mut fold = folded(&changes, &[first]);
            match does(&mut fold, "a", act) {
                Ok(mut answer) => {
                    plain(&mut answer, &act["id"]);
                    plain(&mut wanted["result"], &act["id"]);
                    assert_eq!(answer, wanted["result"], "{shows}");
                }
                Err(refused) => {
                    let refused: Value = brigade_core::envelope_error(&refused);
                    assert_eq!(refused["error"], *error, "{shows}");
                }
            }
        }
        assert!(held > 18, "{held}");
    }

    /// An act is done once, whatever came after it, and only where its own person did it.
    #[test]
    fn an_act_that_is_sent_again_finds_its_change() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let comment = json!({"do": "comment", "id": "00000000000000b1", "text": "Seen."});
        let close = json!({"do": "close", "id": "00000000000000b1"});
        let one = does(&mut fold, "1", &comment).unwrap();
        assert_eq!(one["changed"], true);
        // The same text by another act is another comment, and a colleague's change comes after it.
        let two = does(&mut fold, "2", &comment).unwrap();
        assert_eq!(
            two["item"]["comments"].as_u64(),
            one["item"]["comments"].as_u64().map(|n| n + 1)
        );
        does(&mut fold, "3", &close).unwrap();
        let again = does(&mut fold, "1", &comment).unwrap();
        assert_eq!(
            (&again["changed"], &again["item"]["closed"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(again["item"]["comments"], two["item"]["comments"]);
        // A new work item is found by its id.
        let add = json!({"do": "add", "title": "One more", "kind": "roadmap"});
        let new = does(&mut fold, "4", &add).unwrap();
        let position = fold.position;
        let again = does(&mut fold, "4", &add).unwrap();
        assert_eq!((&again["item"], fold.position), (&new["item"], position));
        assert_eq!(again["roadmap"], new["roadmap"]);
        // One that changed nothing left nothing, and is judged as the board is by now.
        assert_eq!(does(&mut fold, "5", &close).unwrap()["changed"], false);
        does(&mut fold, "6", &json!({"do": "reopen", "id": "00000000000000b1"})).unwrap();
        assert_eq!(does(&mut fold, "5", &close).unwrap()["changed"], true);
    }

    /// A change of a roadmap item or of a list makes others stand another way, and a browser is told each of them.
    #[test]
    fn whoever_stands_another_way_is_told_too() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let mut had = whole(&fold);
        let mut told = Vec::new();
        for (nth, act) in [
            json!({"do": "state", "id": "00000000000000a1", "is": "later"}),
            json!({"do": "move", "id": "00000000000000b1", "list": "doing"}),
            json!({"do": "state", "id": "00000000000000a1", "is": "open"}),
            json!({"do": "hide-list", "list": "todo"}),
            json!({"do": "unhide-list", "list": "todo"}),
            json!({"do": "lists", "was": ["later", "todo", "doing", "done"], "lists": ["todo", "doing"]}),
        ]
        .iter()
        .enumerate()
        {
            let from = fold.position;
            assert_eq!(
                does(&mut fold, &nth.to_string(), act).unwrap()["changed"],
                true,
                "{act}"
            );
            let since = fold.since(from, &reader(), "app").unwrap().unwrap();
            let since: Map<String, Value> = serde_json::from_str(&since).unwrap();
            told.push(since["items"].as_array().unwrap().len());
            had = gone_on(had, since);
            let mut now = whole(&fold);
            for board in [&mut had, &mut now] {
                let items = board["items"].as_array_mut().unwrap();
                items.sort_by_key(|item| item["id"].as_str().map(str::to_owned));
            }
            assert_eq!(had, now, "{act}");
        }
        // The roadmap item with the two under it; the one taken up; the roadmap item with the other; that one by its
        // list, twice; and those of the two lists that are for finished work now and no more.
        assert_eq!(told, [3, 1, 2, 1, 1, 4]);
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
