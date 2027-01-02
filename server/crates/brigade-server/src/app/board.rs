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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use brigade_board::Board;
use brigade_board::act::{Act, Key, MAX_FILES, Made, Reason, Refusal};
use brigade_board::board::TextOf;
use brigade_board::change::{MAX_LABEL, clean_label};
use brigade_board::decisions::place;
use brigade_board::elsewhere::{LET_GO, PersonElsewhere, STANDS_DONE};
use brigade_board::files::MAX_FILES_IN_CHANGE;
use brigade_board::item::Item;
use brigade_board::marks::{Questions, Still, start_of};
use brigade_board::people::Gateway;
use brigade_board::releases::Dropped;
use brigade_board::stands::DONE;
use brigade_board::time::Instant as Moment;
use brigade_board::view::{LIMITS, PROJECT_LIMITS, ProjectRow};
use brigade_board::write::Refused;
use brigade_board::write::{Author, File};
use brigade_connect::apart::apart;
use brigade_connect::arrive::{BoardComes, Here, Left, ListGoes, Numbered, PersonComes, Why};
use brigade_connect::attached::{Hang, hang, has_some_to_go};
use brigade_connect::back::Stayed;
use brigade_connect::copies::{self, Copies, Waiting};
use brigade_connect::follow::{Apart, CameIn, Differs, came_in, differs};
use brigade_connect::jira::JIRA;
use brigade_connect::jira::differs::differs as differs_of;
use brigade_connect::made::{QUIET_AT_MOST, Silent, silent};
use brigade_connect::past::{MOST_ARCHIVED, Of as Past, archived_here, missing, room_for_archived};
use brigade_connect::right::{KnownAs, goes_with, put_right};
use brigade_connect::source::{End, ReleasesAre, Source, SourceBoard, Tool};
use brigade_connect::trello::TRELLO;
use brigade_connect::{Answers, Shown, arrive, connection_of, numbers};
use brigade_core::access::Reader;
use brigade_core::board::Change;
use brigade_core::connections::{
    Bringing, Brought, Connection, Followed, MOST_SPACES, Space, Stage, Told, Whole,
};
use brigade_core::limits::{MAX_BOARD_CHANGES, MAX_CHANGE_BYTES};
use brigade_core::people::{Carries, Known, gateway_of, instant};
use brigade_core::state::Sentence;
use brigade_core::trials::{FILES, TIMELINE, Trial};
use brigade_core::{Code, Error};
use ring::digest::{SHA256, digest};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex as Turn, OwnedMutexGuard, Semaphore};

use super::arrivals::{Far, Held, Stands};
use super::filed::say_files;
use super::follower::Standing;
use crate::boards::Stand;
use crate::engine::{self, AtWork, BoardAsk, Carried, Client, ConnectionAsk, MemberAsk, Put};
use crate::jira::SpacesNow;
use crate::note::{note, now};
use crate::said;
use crate::store::Store;
use crate::tool;
use crate::trello::workspaces::ThereNow;
use crate::trello::{Together, Trouble};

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

/// How long after a session's lease somebody who waits looks again.
const ONCE_OVER: Duration = Duration::from_millis(50);

/// How often an act is judged at most while changes of others come between.
const TRIES: usize = 8;

/// The most work items a search answers with, and the most requirements beside them.
const MOST_FOUND: usize = 50;

/// How much of what came from another tool, and of what is another here than there, the page of the tool lists.
const MOST_CAME: usize = 20;
const MOST_APART: usize = 100;

/// How many of the texts that a field has had one answer gives, and after how many bytes of them it gives no more.
const MOST_TEXTS: usize = 40;
const MOST_BYTES_OF_TEXTS: usize = 256 * 1024;

/// A part of an answer as it is written, and the position after which it reads so.
struct Written {
    text: String,
    at: u64,
}

/// The parts of a board that are no work item's, by their names in an answer.
const PARTS: [&str; 8] = [
    "lists",
    "past_lists",
    "finished_list",
    "roadmap",
    "people",
    "projects",
    "asked",
    "replies",
];

/// A team's board, folded.
#[derive(Default)]
pub struct Fold {
    /// The team whose board it is.
    team_ref: String,
    /// The name of the board it is of.
    name: String,
    board: Board,
    position: u64,
    cursor: String,
    rows: BTreeMap<String, Written>,
    parts: [Option<Written>; 8],
    /// The position after which each project's page may read differently, by its id.
    pages: BTreeMap<String, u64>,
    /// Before this position the fold does not know what else a change made read differently.
    floor: u64,
}

/// What the server says beside a board, which is no change of it.
#[derive(Clone, Copy, Default)]
struct Beside<'a> {
    /// What the sessions on the roster say of their work.
    sentences: &'a [Sentence],
    /// The persons who can read the board no more.
    gone: &'a [String],
}

impl<'a> Beside<'a> {
    fn of(board: &'a engine::Board) -> Self {
        Self {
            sentences: &board.sentences,
            gone: &board.gone,
        }
    }
}

/// Which that is, as an answer names it and a browser asks for what is new: a name of its own for each roster that says
/// something else, or says it since another time, and for each other set of persons who are gone.
fn name_of(Beside { sentences, gone }: Beside<'_>) -> String {
    let mut all = json!(gone).to_string();
    for Sentence {
        person_id,
        label,
        text,
        at,
        ..
    } in sentences
    {
        all.push_str(&json!([person_id, label, text, at.map(|at| at.0)]).to_string());
    }
    let hash = digest(&SHA256, all.as_bytes());
    hash.as_ref()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A project as the frame names it. An open page of it is read again when `changed` is higher than the position it was
/// read at.
#[derive(Serialize)]
struct Named<'a> {
    #[serde(flatten)]
    row: ProjectRow<'a>,
    changed: u64,
}

/// Whether the files on the cards of a board that is looked at can come.
#[derive(Clone, Copy, Debug)]
pub enum FilesThere {
    /// The server keeps no files.
    None,
    /// It does, and the team has them off.
    Off,
    /// They can: into so much room, and none that is larger than `most`.
    Come { room: u64, most: u64 },
}

/// What hangs on the cards that would come.
#[derive(Serialize)]
struct HangsThere {
    /// How many links come with them, and how many of those lead to a card that comes too.
    #[serde(skip_serializing_if = "is_none")]
    links: usize,
    #[serde(skip_serializing_if = "is_none")]
    links_here: usize,
    /// Whether files could come, were they on for the team.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_off: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<FilesToCome>,
}

#[derive(Serialize)]
struct FilesToCome {
    #[serde(flatten)]
    hang: Hang,
    room: u64,
    most: u64,
    /// Whether they come if the board is brought as it is shown.
    comes: bool,
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

/// What stands beside the board that would come.
#[derive(Serialize)]
struct LookBeside<'a> {
    tool: &'a str,
    boards: &'a [BoardComes],
    lists: &'a [ListGoes],
    people: &'a [PersonComes],
    colours: &'a BTreeMap<String, String>,
    left: &'a [Left],
    /// How many cards there is room for, beside those that are here.
    room: usize,
    /// The first number of work that is made here from then on, where that is far above the cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    numbers_from: Option<i64>,
    /// Whether the cards get new numbers as well, because the team follows another board.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    numbers_anew: bool,
    /// Where each list goes, for whoever brings it as they see it.
    shown: Shown,
    hangs: HangsThere,
    /// What its tool alone has to say of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    there: Option<Value>,
    /// What becomes of the copies of its cards that are here already, where there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    copies: Option<&'a Copies>,
}

/// The projects whose pages have something of a change in one of the board's directories.
fn pages_with(board: &Board, change: &Change) -> Vec<String> {
    let mut parts = change.path.split('/');
    match (parts.next(), parts.next()) {
        (Some("projects"), Some(id)) => vec![id.to_owned()],
        (Some("requirements"), Some(id)) => {
            // What replaces another changes how that one reads.
            let one = board.requirement(id);
            let other = one.and_then(|one| board.requirement(&one.replaces));
            one.into_iter()
                .chain(other)
                .map(|one| one.project.clone())
                .collect()
        }
        (Some("items"), Some(id)) => board
            .item(id)
            .map(|item| board.pages_of(item))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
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
                team_ref: std::mem::take(&mut self.team_ref),
                name: stand.board.clone(),
                ..Self::default()
            };
        }
        if stand.position == self.position && self.position > 0 {
            return Ok(());
        }
        let (first, before) = (self.position == 0, self.position);
        let mut touched: BTreeMap<&str, u64> = BTreeMap::new();
        // The last position of a change that other work items may read differently for: of the people, of the lists, of
        // the projects, of the releases, and of a roadmap item, with which those under it are put off or in a project.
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
                (Some("people" | "lists" | "projects" | "releases"), _) => of_others = position,
                _ => {}
            }
        }
        let files = changes
            .iter()
            .map(|change| (change.path.as_str(), change.content.as_bytes()));
        let was_under: Vec<(String, u64)> = touched
            .iter()
            .filter_map(|(id, at)| Some((self.board.item(id)?.roadmap.clone(), *at)))
            .collect();
        let places: BTreeSet<String> = changes
            .iter()
            .filter_map(|change| {
                let mut parts = change.path.split('/');
                Some(format!("{}/{}", parts.next()?, parts.next()?))
            })
            .collect();
        let decided = |board: &Board| -> usize { places.iter().map(|at| board.count_decisions(at)).sum() };
        let had_decided = decided(&self.board);
        let mut pages: Vec<String> = Vec::new();
        for change in changes.iter().filter(|_| !first) {
            pages.extend(pages_with(&self.board, change));
        }
        self.board.put(files);
        for change in changes.iter().filter(|_| !first) {
            pages.extend(pages_with(&self.board, change));
        }
        let is_decided = decided(&self.board) != had_decided;
        // A decision can take the place of one that stands elsewhere, which reads differently from then on. Pages need not be
        // looked for: each is another one then.
        let mut elsewhere: Vec<(String, u64)> = Vec::new();
        for (change, position) in changes.iter().zip(before + 1..).filter(|_| is_decided) {
            let mut parts = change.path.split('/');
            if let (Some(dir), Some(id)) = (parts.next(), parts.next()) {
                // That one can have taken the place of one on a third, and so on.
                let mut met = vec![format!("{dir}/{id}")];
                let mut next = 0;
                while let Some(at) = met.get(next).cloned() {
                    next += 1;
                    for other in self.board.bound_at(&at) {
                        if !met.iter().any(|had| had == other) {
                            met.push(other.to_owned());
                        }
                    }
                }
                for other in met.iter().skip(1) {
                    if let Some(("items", id)) = place(other) {
                        elsewhere.push((id.to_owned(), position));
                    }
                }
            }
        }
        for (id, at) in &elsewhere {
            let had = touched.entry(id).or_insert(*at);
            *had = (*at).max(*had);
        }
        self.position = stand.position;
        self.cursor.clone_from(&stand.cursor);
        for (id, at) in &touched {
            if were.contains(id) || is_roadmap(&self.board, id) {
                of_others = of_others.max(*at);
            }
        }
        // A page has names, and how work stands, which each of those changes can make read differently. It has decisions too,
        // from anywhere on the board, and what one reads as is another only once something is decided somewhere.
        if first || of_others > 0 || is_decided {
            pages = self
                .board
                .projects()
                .iter()
                .map(|project| project.record.id.clone())
                .collect();
        }
        for page in pages {
            self.pages.insert(page, stand.position);
        }
        if first || of_others > 0 {
            let parts = self.board.parts();
            if first {
                // Where a roadmap item is on the roadmap can have changed with any work that was ever under it.
                let under: Vec<(&str, u64)> = touched
                    .iter()
                    .filter_map(|(id, at)| Some((self.board.item(id)?, *at)))
                    .flat_map(|(item, at)| item.ever_under().map(move |above| (above, at)))
                    .collect();
                for (above, at) in under {
                    let had = touched.entry(above).or_insert(at);
                    *had = at.max(*had);
                }
            }
            for item in self.board.items() {
                let text = text(&self.board.row(item, &parts))?;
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
            // The roadmap item that a work item was under, or is, can be in another part of the roadmap since.
            let above = touched.iter().filter_map(|(id, at)| {
                let now = self.board.item(id)?.roadmap.as_str();
                Some((now, *at))
            });
            let above: Vec<(String, u64)> = above
                .map(|(id, at)| (id.to_owned(), at))
                .chain(was_under)
                .filter(|(id, _)| !id.is_empty())
                .collect();
            let parts = if above.is_empty() {
                BTreeMap::new()
            } else {
                self.board.parts()
            };
            for (id, at) in touched {
                if let Some(item) = self.board.item(id) {
                    let text = text(&self.board.row(item, &parts))?;
                    self.rows.insert(id.to_owned(), Written { text, at });
                }
            }
            for (id, at) in above {
                if let Some(item) = self.board.item(&id).filter(|item| item.is_roadmap()) {
                    let text = text(&self.board.row(item, &parts))?;
                    match self.rows.get_mut(&id) {
                        Some(row) if row.text == text => {}
                        _ => drop(self.rows.insert(id, Written { text, at })),
                    }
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
        let gateways = Carries::ALL.map(|carries| Gateway {
            kind: carries.as_str().to_owned(),
            name: carries.name().to_owned(),
            says: carries.says().to_owned(),
            ended: false,
        });
        let mut frame = self.board.frame();
        // Who is a gateway says the id, and no file: anybody with a computer in the team can write one.
        for person in &mut frame.people {
            let is_one = gateway_of(&self.team_ref, person.id);
            let its = is_one.and_then(|of| gateways.iter().find(|gateway| gateway.kind == of.as_str()));
            person.gateway = its.map(|its| person.gateway.filter(|had| had.kind == its.kind).unwrap_or(its));
        }
        let named = frame.projects.into_iter().map(|row| Named {
            changed: self.pages.get(row.id).copied().unwrap_or(stand.position),
            row,
        });
        let projects = text(&named.collect::<Vec<_>>())?;
        let parts = [
            text(&frame.lists)?,
            text(&frame.past_lists)?,
            text(&frame.finished_list)?,
            text(&frame.roadmap)?,
            text(&frame.people)?,
            projects,
            text(&frame.asked)?,
            text(&frame.replies)?,
        ];
        for ((had, text), name) in self.parts.iter_mut().zip(parts).zip(PARTS) {
            if had.as_ref().is_none_or(|had| had.text != text) {
                // A board that never had a project, or a question, says nothing of them.
                let ever = match name {
                    "projects" => self.board.has_projects(),
                    "asked" | "replies" => self.board.has_decisions(),
                    _ => true,
                };
                let at = if had.is_none() && text == "[]" && !ever {
                    0
                } else {
                    stand.position
                };
                *had = Some(Written { text, at });
            }
        }
        Ok(())
    }

    /// The parts that read differently after a position, as members of an answer.
    fn parts_after(&self, position: u64) -> String {
        let mut members = String::new();
        for (name, part) in PARTS.iter().zip(&self.parts) {
            if let Some(part) = part.as_ref().filter(|part| part.at > position) {
                members.push_str(&format!(",\"{name}\":{}", part.text));
            }
        }
        members
    }

    /// What the sessions on the roster say of their work and who is gone, as members of an answer: of a session the server
    /// sends its sentence alone, and of somebody who is gone only that.
    fn said(&self, beside: Beside<'_>) -> Result<String, Error> {
        let said = beside.sentences.iter().map(|one| {
            let Sentence {
                person_id,
                label,
                text,
                at,
                ..
            } = one.clone();
            (person_id, label, text, at.map(instant))
        });
        let sayings = text(&self.board.sayings(said))?;
        Ok(format!(
            ",\"sessions\":{{\"name\":\"{}\",\"say\":{sayings}}},\"gone\":{}",
            name_of(beside),
            text(&beside.gone)?
        ))
    }

    /// The whole board but the texts.
    fn whole(
        &self,
        team_ref: &str,
        reader: &Reader,
        build: &str,
        beside: Beside<'_>,
    ) -> Result<String, Error> {
        let mut answer = format!(
            "{{\"team_ref\":{},\"team_name\":{},{},\"limits\":{}{}{},\"items\":[",
            text(&team_ref)?,
            text(&reader.team_name)?,
            self.stands(reader, build)?,
            text(&LIMITS)?,
            self.parts_after(0),
            self.said(beside)?,
        );
        let rows = self.board.by_number().into_iter();
        listed(&mut answer, rows.filter_map(|item| self.rows.get(&item.id)));
        answer.push_str("]}");
        Ok(answer)
    }

    /// What is another than it was at the position `from`; none when the fold does not know that. With `heard`, the name of
    /// what the browser has the sessions say and of who is gone, also what is so now: a change of the board can open or end the work that a
    /// sentence names.
    fn since(
        &self,
        from: u64,
        reader: &Reader,
        build: &str,
        (heard, beside): (Option<&str>, Beside<'_>),
    ) -> Result<Option<String>, Error> {
        if from < self.floor || from > self.position {
            return Ok(None);
        }
        let mut answer = format!("{{{}", self.stands(reader, build)?);
        if from < self.position {
            answer.push_str(&self.parts_after(from));
        }
        if heard.is_some_and(|heard| from < self.position || heard != name_of(beside)) {
            answer.push_str(&self.said(beside)?);
        }
        answer.push_str(",\"items\":[");
        listed(&mut answer, self.rows.values().filter(|row| row.at > from));
        answer.push_str("]}");
        Ok(Some(answer))
    }

    /// Who reads, with which build of the app on which version of the server, and up to where.
    fn stands(&self, reader: &Reader, build: &str) -> Result<String, Error> {
        Ok(format!(
            "\"you\":{},\"app\":{},\"version\":{},\"position\":{},\"cursor\":{}",
            text(&reader.person_id)?,
            text(&build)?,
            text(&crate::VERSION)?,
            self.position,
            text(&self.cursor)?,
        ))
    }

    fn item(&self, id: &str) -> Result<String, Error> {
        let item = self.board.item(id).ok_or_else(Error::no_such_work_item)?;
        let mut whole = self.board.whole(item);
        // A word from before the owner's yes does not count, so whoever shows it has to know when it was said.
        if let Some(at) = item.ours.goes_to {
            whole["goes_to_at"] = json!(at);
        }
        // A link that leads to a card which is here says which work item that is: a page does not have every card's address.
        let links = item.elsewhere.as_ref().map_or(&[][..], |from| &from.links);
        if !links.is_empty() {
            let cards = self.board.cards();
            for (at, link) in links.iter().enumerate() {
                if let Some(to) = cards.linked_to(&link.link) {
                    whole["elsewhere"]["links"][at]["to"] =
                        json!({ "id": to.id, "number": to.number, "title": to.title });
                }
            }
        }
        Ok(format!(
            "{{\"position\":{},\"item\":{}}}",
            self.position,
            text(&whole)?
        ))
    }

    fn project(&self, id: &str) -> Result<String, Error> {
        let project = self.board.project(id).ok_or_else(Error::no_such_project)?;
        Ok(format!(
            "{{\"position\":{},\"limits\":{},\"project\":{}}}",
            self.position,
            text(&PROJECT_LIMITS)?,
            text(&self.board.whole_project(project))?
        ))
    }

    fn requirement(&self, id: &str) -> Result<String, Error> {
        let of = self.board.requirement(id);
        let requirement = of.ok_or_else(Error::no_such_requirement)?;
        Ok(format!(
            "{{\"position\":{},\"requirement\":{}}}",
            self.position,
            text(&self.board.whole_requirement(requirement))?
        ))
    }

    /// The notes of one release: its project's page says only that there are some.
    fn release(&self, id: &str) -> Result<String, Error> {
        let release = self.board.release(id).ok_or_else(Error::no_such_release)?;
        Ok(format!(
            "{{\"position\":{},\"release\":{}}}",
            self.position,
            text(&self.board.notes_of(release))?
        ))
    }

    /// What changed for a project since the start of a day.
    fn changed(&self, id: &str, since: &str) -> Result<String, Error> {
        let project = self.board.project(id).ok_or_else(Error::no_such_project)?;
        let from = start_of(since).ok_or_else(|| Error::refused_value("since", "a day, as 2026-12-24"))?;
        let (rows, more) = self.board.changed_rows(project, from);
        let (finished, finished_more) = self.board.finished_rows(project, from);
        let count = |name: &str, more: usize| {
            if more > 0 {
                format!(",\"{name}\":{more}")
            } else {
                String::new()
            }
        };
        Ok(format!(
            "{{\"position\":{},\"changed\":{}{},\"finished\":{}{}}}",
            self.position,
            text(&rows)?,
            count("more", more),
            text(&finished)?,
            count("finished_more", finished_more),
        ))
    }

    /// What was written on work items from a moment on and before another.
    fn written(&self, from: Moment, until: Moment) -> Result<String, Error> {
        let (rows, more) = self.board.written_rows(from, until);
        let before = if more > 0 {
            format!(",\"more\":{more}")
        } else {
            String::new()
        };
        Ok(format!(
            "{{\"position\":{},\"written\":{}{before}}}",
            self.position,
            text(&rows)?
        ))
    }

    /// What an act comes to on this board. `of` says which act on which board it is, and with the person it makes the
    /// names of the change, so that the act finds that change when it is sent again.
    /// `missing` is why the act cannot be done, unless it was done before.
    fn judge(&self, act: &Act, missing: Option<&Error>, reader: &Reader, of: &str) -> Result<Next, Error> {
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
                return Ok(Next::Answer(self.told(&made, true, 0, None)?));
            }
        }
        if let Some(missing) = missing {
            return Err(missing.clone());
        }
        let key = key_of(&reader.person_id);
        let mut author = Author {
            member: &clean_label(&reader.label),
            person: &reader.person_id,
            session: "",
            at: instant(now()),
            random: &mut |out| key.fill(out),
        };
        let made = act.make(&self.board, &mut author).map_err(|refusal| {
            // As when somebody would take a word back and the card was made meanwhile.
            if let (Reason::HasACard, Act::Onto { id, .. }) = (refusal.reason, act)
                && let Some(item) = self.board.item(id)
                && let Some(from) = &item.elsewhere
            {
                let sentence = format!("{} is on {} already.", item.number, from.board);
                return Error::act_refused(Code::Conflict, &sentence, refusal.reason.word(), refusal.field);
            }
            refused(
                refusal,
                act.crowded(&self.board).map(|item| item.number),
                &act.dropping(&self.board),
            )
        })?;
        let mut made = made;
        let Some(File { path, bytes }) = made.file.take() else {
            let answer = self.told(&made, false, self.position, None)?;
            return Ok(Next::Answer(answer));
        };
        let content =
            String::from_utf8(bytes).map_err(|_| Error::internal("the server could not write a change"))?;
        let change = Change { path, content };
        let before = self.board.questions().map(Box::new);
        Ok(Next::Put(
            reader.person_id.clone(),
            change,
            Box::new(made),
            before,
        ))
    }

    /// What an act touched, as it is now: its work item, or its project by id and its requirement in whole, and what
    /// else reads differently after the position `from`. An act that left a requirement with a question that was not open
    /// `before` says so.
    fn told(
        &self,
        made: &Made,
        changed: bool,
        from: u64,
        before: Option<&Questions>,
    ) -> Result<String, Error> {
        let mut answer = format!("{{\"position\":{},\"changed\":{changed}", self.position);
        if from < self.position {
            answer.push_str(&self.parts_after(from));
        }
        if let Some(id) = &made.item {
            let row = self.rows.get(id).ok_or_else(Error::no_such_work_item)?;
            answer.push_str(&format!(",\"item\":{}", row.text));
        }
        if let Some(id) = &made.project {
            answer.push_str(&format!(",\"project\":{}", text(id)?));
        }
        if let Some(id) = &made.requirement {
            let of = self.board.requirement(id);
            let whole = self
                .board
                .whole_requirement(of.ok_or_else(Error::no_such_requirement)?);
            answer.push_str(&format!(",\"requirement\":{}", text(&whole)?));
        }
        if let Some(release) = made.release.as_deref().and_then(|id| self.board.release(id)) {
            answer.push_str(&format!(
                ",\"release\":{}",
                text(&self.board.release_row(release))?
            ));
        }
        if let Some(said) = &made.said {
            answer.push_str(&format!(",\"said\":{}", text(said)?));
        }
        if let Some(decision) = &made.decision {
            answer.push_str(&format!(",\"decision\":{}", text(decision)?));
        }
        // Nobody's answer is gone without a word of it.
        let one = made
            .requirement
            .as_deref()
            .and_then(|id| self.board.requirement(id));
        let gone_with = one.zip(made.took_back.as_deref());
        let gone_with = gone_with.map(|(one, version)| one.goes_with(version));
        if let Some(gone_with) = gone_with.filter(|with| !with.is_empty()) {
            let gone_with = gone_with.into_iter().map(Still::of).collect::<Vec<_>>();
            answer.push_str(&format!(",\"gone_with\":{}", text(&gone_with)?));
        }
        // Whoever answers is told of what: a cause may have come since they read.
        let answered = before.filter(|_| made.took_back.is_none());
        let answered = answered.zip(made.requirement.as_deref());
        let answered = answered.map(|(before, id)| self.board.happened(self.board.answered(before, id)));
        if let Some(answered) = answered.filter(|answered| !answered.is_empty()) {
            answer.push_str(&format!(",\"answered\":{}", text(&answered)?));
        }
        // A mark turns its own requirement, and says so by the requirement itself.
        let of_a_release = before.filter(|_| made.release.is_some());
        let turned = of_a_release.map(|before| self.board.reads_otherwise(before));
        if let Some(turned) = turned.filter(|turned| !turned.is_empty()) {
            answer.push_str(&format!(",\"turned\":{}", text(&turned)?));
        }
        let to_say = before.map(|before| self.board.asked(self.board.to_say(before)));
        if let Some(to_say) = to_say.filter(|to_say| !to_say.is_empty()) {
            answer.push_str(&format!(",\"to_say\":{}", text(&to_say)?));
        }
        answer.push('}');
        Ok(answer)
    }

    /// The texts that a field has had, the latest first, and how many more there are before these.
    fn texts(&self, of: &str, field: &str, before: Option<&str>) -> Result<String, Error> {
        let (field, unknown): (_, fn() -> Error) = match (of.split_once('/'), field) {
            (Some(("items", id)), "title") => (TextOf::Title(id), Error::no_such_work_item),
            (Some(("items", id)), "description") => (TextOf::Description(id), Error::no_such_work_item),
            (Some(("requirements", id)), "title") => (TextOf::Demand(id), Error::no_such_requirement),
            (Some(("requirements", id)), "text") => (TextOf::RequirementText(id), Error::no_such_requirement),
            (Some(("projects", id)), "text") => (TextOf::ProjectText(id), Error::no_such_project),
            (Some(("projects", id)), "out_of_scope") => (TextOf::OutOfScope(id), Error::no_such_project),
            _ => return Err(Error::refused_value("field", "one that holds a text")),
        };
        let mut texts = self.board.texts(field).ok_or_else(unknown)?;
        if let Some(before) = before {
            let at = texts.iter().position(|one| one.text.version == before);
            texts.truncate(at.ok_or_else(|| Error::refused_value("before", "one of its versions"))?);
        }
        texts.reverse();
        let mut bytes = 0;
        let fits = texts.iter().take(MOST_TEXTS).take_while(|one| {
            let fits = bytes < MOST_BYTES_OF_TEXTS;
            bytes += one.text.text.len();
            fits
        });
        let count = fits.count();
        Ok(format!(
            "{{\"position\":{},\"texts\":{},\"more\":{}}}",
            self.position,
            text(&&texts[..count])?,
            texts.len() - count
        ))
    }

    /// How many files hang on the cards of each board that were put there from here, for the window that ends what goes there.
    fn went(&self, follow: &HashMap<String, Standing>) -> Result<String, Error> {
        let mut went = BTreeMap::<&str, usize>::new();
        for item in self.board.items() {
            let from = item.elsewhere.as_ref().filter(|from| from.stands != LET_GO);
            if let Some(from) = from {
                let there = still_there(item, follow.get(from.board_id.as_str()));
                *went.entry(from.board_id.as_str()).or_default() += there;
            }
        }
        went.retain(|_, went| *went > 0);
        text(&went)
    }

    /// The boards of another tool that the team follows, each with how many of its cards are here, and beside them how many
    /// work items are here from boards that it let go of.
    fn followed(
        &self,
        (connected, told): (Option<&Connection>, &BTreeMap<String, Told>),
        (stand, follow, there, spaces): (
            &HashMap<String, Stands>,
            &HashMap<String, Standing>,
            &ThereNow,
            &SpacesNow,
        ),
    ) -> Result<String, Error> {
        let tool = tool_of(connected);
        let (mut here, mut let_go) = (HashMap::<&str, usize>::new(), HashMap::<&str, usize>::new());
        let mut stayed = HashMap::<&str, usize>::new();
        let mut renumbered = HashMap::<&str, usize>::new();
        let mut others = HashMap::<&str, Vec<Apart<'_>>>::new();
        let mut has_one = BTreeSet::new();
        // The files that were put on cards from here, as far as they are there still.
        let mut went = HashMap::<&str, usize>::new();
        // The work items whose card was made for them, and that have files that are not on it: those go along.
        let mut along = HashMap::<&str, Vec<i64>>::new();
        let goes_since = |board: &str| {
            let gives = connected.and_then(|connected| connected.boards.get(board)?.gives.as_ref());
            gives.map(|gives| instant(gives.since))
        };
        let finished = self.board.finished_list().filter(|_| tool.ended == STANDS_DONE);
        let finished = finished.map(|list| list.key.as_str());
        for item in self.board.items() {
            let Some(from) = item.elsewhere.as_ref() else {
                continue;
            };
            has_one.insert(item.number);
            if from.stands == LET_GO {
                *let_go.entry(from.tool.as_str()).or_default() += 1;
                *stayed.entry(from.board_id.as_str()).or_default() += 1;
            } else {
                *here.entry(from.board_id.as_str()).or_default() += 1;
                let given = { follow.get(from.board_id.as_str()) }.and_then(|its| its.given.as_ref());
                match still_there(item, follow.get(from.board_id.as_str())) {
                    0 => {}
                    some => *went.entry(from.board_id.as_str()).or_default() += some,
                }
                let since = { follow.get(from.board_id.as_str()) }.and_then(|its| its.along.get(&from.id));
                // Once its card was read, the server says of each file by itself whether it goes.
                let is_judged = given.is_some_and(|given| given.along.contains(&item.number));
                if since.is_some()
                    && goes_since(&from.board_id) == since.copied()
                    && !is_judged
                    && has_some_to_go(item)
                {
                    along.entry(from.board_id.as_str()).or_default().push(item.number);
                }
                if from.number != item.number {
                    *renumbered.entry(from.board_id.as_str()).or_default() += 1;
                }
                let Some(mut apart) = differs(item) else {
                    continue;
                };
                // Where finished work stays on the lists for a while, what is done here and stands in the last list there is the same in both.
                // shortcut: a board where such work goes into another list than its last has it on the page still; when a team asks, keep with
                // each space the list that its finished work goes to. What is open there in a list that goes to the last one here is not told then.

                let is_finished = item.state == DONE && finished == Some(item.said.list.as_str());
                apart.what.retain(|what| *what != Differs::Ended || !is_finished);
                if !apart.what.is_empty() {
                    others.entry(from.board_id.as_str()).or_default().push(apart);
                }
            }
        }
        // Two can have one number for a moment.
        for item in self.board.items().filter(|item| item.elsewhere.is_none()) {
            has_one.remove(&item.number);
        }
        let boards = connected.into_iter().flat_map(|connected| &connected.boards);
        let boards: Vec<Value> = boards
            .map(|(id, board)| {
                let mut one = json!({
                    "id": id, "name": board.name, "link": board.link, "by": board.by,
                    "since": board.since.rfc3339(), "is": board.is,
                    "cards": here.get(id.as_str()).copied().unwrap_or_default(),
                });
                if tool == JIRA {
                    one["tool"] = json!(tool.key);
                }
                let writes_back = tool != JIRA || spaces.writes_back;
                // While the operator lets nothing go there, what an owner said of it says nothing.
                let board = &Followed {
                    writes: board.writes.clone().filter(|_| writes_back),
                    ..board.clone()
                };
                let only_reads = match tool == JIRA {
                    true => spaces.writes_back && spaces.only_reads,
                    false => there.only_reads.contains(id),
                };
                if only_reads {
                    one["only_reads"] = json!(true);
                }
                if board.anew {
                    one["anew"] = json!(true);
                } else if let Some(others) = renumbered.get(id.as_str()) {
                    one["renumbered"] = json!(others);
                }
                let stands = stand.get(id).copied().unwrap_or_default();
                if let Some(far) = stands.far {
                    one["of"] = json!(far.of);
                }
                // One that was cut off on its way is worked on no more, so that it is held is known from that alone.
                let is_cut = board.cut.is_some().then_some(Held::By(Trouble::Gone));
                if let Some(held) = stands.held.or(is_cut).filter(|_| board.is == Stage::Arriving) {
                    one["held"] = json!(held.name());
                }
                if board.is == Stage::Here {
                    let mut others = others.remove(id.as_str()).unwrap_or_default();
                    others.sort_by_key(|one| one.number);
                    let mut its = follow.get(id).cloned().unwrap_or_default();
                    // A board that is not read now has what was so then: its work item can have a card since, on another one.
                    its.stays
                        .retain(|one| !(one.why.is_of_none() && has_one.contains(&one.number)));
                    its.stays.extend(self.is_silent((id, board), &its));
                    is_here(&mut one, &board.at_work(tool.key), &its, &others);
                    // Nobody took it from Brigade there, and no code brings it back.
                    if board.has_lost_its_way(tool.key) {
                        one["cut"]["is"] = json!("way_lost");
                    }
                    let goes = one.pointer_mut("/files/goes");
                    if let Some((goes, along)) = goes.zip(along.get(id.as_str())) {
                        goes["along"] = json!(along);
                    }
                    if tool == JIRA {
                        one["space"] = space_here(&self.board, id, its.closed.unwrap_or_default());
                        if writes_back {
                            one["space"]["ends"] = its.ends.iter().map(end_there).collect();
                            if one.get("writes").is_some() {
                                one["writes"]["again_hours"] = json!(spaces.again_hours);
                                if let Some(lacks) = spaces.lacks.get(id) {
                                    one["writes"]["lacks"] = json!(lacks);
                                }
                            }
                        }
                        let copied = copies::were(&self.board, id);
                        if copied > 0 {
                            one["space"]["copied"] = json!(copied);
                        }
                        let waiting = copies::waiting(&self.board, tool, &its.copies);
                        if waiting != Waiting::default() {
                            one["space"]["copies"] = json!(waiting);
                        }
                    }
                    let waits_for = its.waits_for.as_ref().and_then(|id| self.board.item(id));
                    if let Some(item) = waits_for {
                        one["waits_for"] = json!(item.number);
                    }
                    if let Some(went) = went.get(id.as_str()) {
                        one["went"] = json!(went);
                    }
                    if let Some(archived) = its_past(&self.board, tool, (id, board), &its.archived, stands) {
                        one["archived"] = archived;
                    }
                }
                one
            })
            .collect();
        let workspace = connected.map(|connected| connected.workspace_name.as_str());
        let told: Vec<Value> = told
            .iter()
            .flat_map(|(id, told)| {
                // That its archived cards came is the later news of a board, and is kept with it.
                let its = connected.and_then(|connected| connected.boards.get(id));
                let past = its.and_then(|its| its.past.as_ref());
                let came = past.and_then(|past| past.came.filter(|at| *at > told.at).map(|at| (past, at)));
                let archived = { came.filter(|(past, _)| past.items > 0) }.map(|(past, at)| {
                    json!({
                        "id": id, "tool": told.tool, "name": told.name, "is": "archived", "by": past.by,
                        "at": at.rfc3339(), "items": past.items,
                    })
                });
                // What came by one press is told with the others of it all the same.
                if archived.is_some() && told.with.is_none() {
                    return archived.into_iter().chain(None);
                }
                let mut one = json!({
                    "id": id, "tool": told.tool, "name": told.name, "is": told.is, "by": told.by,
                    "at": told.at.rfc3339(), "items": told.items,
                });
                if let Some(with) = &told.with {
                    one["with"] = json!({"workspace": with.workspace, "since": with.since.rfc3339()});
                }
                Some(one).into_iter().chain(archived)
            })
            .collect();
        let came: Vec<CameIn<'_>> = match boards.is_empty() {
            true => Vec::new(),
            false => came_in(&self.board, tool.key, MOST_CAME),
        };
        let let_go = |tool: Tool| let_go.get(tool.key).copied().unwrap_or_default();
        let mut all = json!({
            "now": now().rfc3339(), "workspace": workspace.unwrap_or_default(), "boards": boards, "let_go": let_go(TRELLO), "told": told,
        });
        if let_go(JIRA) > 0 {
            all["let_go_jira"] = json!(let_go(JIRA));
        }
        if tool == JIRA {
            all["most"] = json!(MOST_SPACES);
        }
        if !came.is_empty() {
            all["came"] = json!(came);
        }
        if let Some(link) = connected.and_then(|connected| there.links.get(&connected.workspace)) {
            all["link"] = json!(link);
        }
        if connected.is_some_and(|connected| connected.whole.is_some()) {
            all["is_whole"] = json!(true);
            if connected.is_some_and(|connected| there.admins.contains(&connected.workspace)) {
                all["is_admin"] = json!(true);
            }
            if !there.mail_address.is_empty() {
                all["mail_address"] = json!(there.mail_address);
            }
        }
        let others = connected.into_iter().flat_map(|connected| &connected.others);
        let others: Vec<Value> = others
            .map(|(id, other)| {
                let mut one = json!({
                    "id": id, "name": other.name, "link": other.link, "since": other.since.rfc3339(),
                });
                if let Some(left) = &other.left {
                    one["left"] = json!({"by": left.is, "since": left.since.rfc3339()});
                }
                if let Some(stayed) = stayed.get(id.as_str()) {
                    one["stayed"] = json!(stayed);
                }
                one
            })
            .collect();
        if !others.is_empty() {
            all["others"] = json!(others);
        }
        let began = numbers::began_at(&self.board);
        if !began.is_empty() {
            all["numbers_from"] = json!(began);
        }
        let here = connected.into_iter().flat_map(|connected| &connected.boards);
        let here = here.filter(|(_, board)| board.is == Stage::Here);
        let read = here.map(|(id, _)| follow.get(id).and_then(|its| its.colours.as_ref()));
        // While one was not read yet, as after a start, nothing is said: that a label has no colour would be untrue.
        let read = read.collect::<Option<Vec<_>>>();
        if let Some(read) = read.filter(|read| !read.is_empty()) {
            let mut colours = BTreeMap::new();
            // Of two boards that have one label in two colours it is the first's.
            for (tag, colour) in read.into_iter().flatten() {
                colours.entry(tag).or_insert(colour);
            }
            all["colours"] = json!(colours);
        }
        text(&all)
    }

    /// Of the work that is to have a card on a board and has none for minutes: what is said of each of which nothing else is.
    fn is_silent(&self, (id, board): (&str, &Followed), its: &Standing) -> Vec<Stayed> {
        // While it waits there, that is said of all of it.
        let waits = board.paused.is_some() || board.cut.is_some() || its.bar.is_some();
        let Some(writes) = board.writes.as_ref().filter(|_| !waits) else {
            return Vec::new();
        };
        let now = its.asked.unwrap_or_else(|| instant(now()));
        // One that was behind has its cards made now. None of that is a reason to say nothing: Trello can come and go for hours.
        let lately = [
            its.looks,
            its.made,
            board.went_on.map(instant),
            its.came.map(|(at, _)| at),
        ];
        let mut lately = lately.into_iter().flatten();
        let of = Silent {
            board: id,
            name: &board.name,
            since: instant(writes.since),
            new_work: board.new_work.as_ref().map(|new| instant(new.since)),
            is_known: its.held.is_some()
                || its.looks.is_none()
                || lately.any(|at| now.seconds - at.seconds < QUIET_AT_MOST),
            on_their_way: &its.on_their_way,
            now,
        };
        silent(&self.board, &its.stays, &of)
    }

    fn found(&self, query: &str) -> Result<String, Error> {
        text(&self.board.search(query, MOST_FOUND))
    }
}

/// How many files of a work item were put on its card from here and hang there still, as far as its board's standing says.
fn still_there(item: &Item, its: Option<&Standing>) -> usize {
    let given = its.and_then(|its| its.given.as_ref());
    let off = { given.and_then(|given| given.items.get(&item.number)) }.map(|at| &at.off);
    let files = item.files.iter().chain(&item.files_gone);
    files
        .filter(|file| !file.went.is_empty() && off.is_none_or(|off| !off.contains(&file.id)))
        .count()
}

/// How a board stands that is here, for the page of the tool: when it was in step last, why it is not now, what is another here
/// than there, and what stayed there.
fn is_here(one: &mut Value, board: &Followed, its: &Standing, others: &[Apart<'_>]) {
    if let Some(paused) = &board.paused {
        one["paused"] = json!({"by": paused.is, "since": paused.since.rfc3339()});
    }
    if let Some(cut) = &board.cut {
        one["cut"] = json!({"is": cut.is, "since": cut.since.rfc3339()});
    }
    if let Some(writes) = &board.writes {
        one["writes"] = json!({"by": writes.is, "since": writes.since.rfc3339()});
        if let Some(bar) = its.bar {
            one["writes"]["bar"] = json!(bar.name());
        }
        // Which list there new work goes to, by its list here; what has none there goes to the first.
        if let Some((_, first)) = its.lists.first() {
            let mut lists = BTreeMap::new();
            for (id, name) in &its.lists {
                if let Some(key) = board.goes.get(id) {
                    lists.entry(key).or_insert(name);
                }
            }
            one["writes"]["to"] = json!({"first": first, "lists": lists});
        }
        if let Some(space) = &board.space {
            one["writes"]["done_to"] = json!(space.done_to);
            one["writes"]["dropped_to"] = json!(space.dropped_to);
            if let Some(id) = &space.new_as {
                let named = its
                    .new_as
                    .as_ref()
                    .filter(|(is, name)| is == id && !name.is_empty());
                one["writes"]["new_as"] = match named {
                    Some((_, name)) => json!({"id": id, "name": name}),
                    // After a start it was not read yet.
                    None => json!({"id": id}),
                };
            }
        }
    }
    if let Some(new_work) = &board.new_work {
        one["new_work"] = json!({"by": new_work.is, "since": new_work.since.rfc3339()});
    }
    if board.writes.is_some() && !its.stays.is_empty() {
        one["stays"] = json!(its.stays);
    }
    if let Some(files) = &its.files {
        one["files"] = files.told(&board.files);
        if board.may_give() {
            // An owner's yes from before files could go names none, and none goes by it.
            let since = board.gives.as_ref();
            // That they go is known before the first of them was looked at after a start.
            let unseen = || {
                since.map_or(
                    json!({}),
                    |since| json!({"by": since.is, "since": since.since.rfc3339()}),
                )
            };
            one["files"]["goes"] = { its.given.as_ref() }.map_or_else(unseen, |given| given.told(since));
        } else if let Some(given) = its.given.as_ref().filter(|given| !given.items.is_empty()) {
            one["files"]["stays"] = given.told(None);
        }
    }
    if let Some(went_on) = board.went_on {
        one["went_on"] = json!(went_on.rfc3339());
    }
    for (name, at) in [("read", its.read), ("changed", its.changed)] {
        if let Some(at) = at {
            one[name] = json!(at.rfc3339());
        }
    }
    if let Some(held) = its.held {
        one["held"] = json!(held.name());
    }
    if let Some((at, cards)) = its.came {
        one["back"] = json!({"at": at.rfc3339(), "cards": cards});
    }
    // How many archived cards are not here is told of the board as it stands now.
    let left = its.left.iter().filter(|left| left.why != Why::ArchivedCards);
    let left: Vec<&Left> = left.collect();
    if !left.is_empty() {
        one["left"] = json!(left);
    }
    if !others.is_empty() {
        one["apart"] = json!(others.iter().take(MOST_APART).collect::<Vec<_>>());
        one["apart_count"] = json!(others.len());
    }
}

/// What ends work in a space, for its owner to choose from: by which no work item of some type can end is said with those types' names.
fn end_there(end: &End) -> Value {
    let mut one = json!({"id": end.id, "name": end.name, "is_dropped": end.is_dropped});
    if let Some(lacks) = end.lacks.as_ref().filter(|lacks| !lacks.is_empty()) {
        one["lacks"] = json!(lacks);
    }
    one
}

/// What the page says of a space beside what it says of a board of any tool: the key of one of its issues, how many of them are closed
/// to us, and what each of several people of one name there has of it here, by their id there.
fn space_here(board: &Board, space: &str, (for_some, hidden): (usize, usize)) -> Value {
    let mut named = BTreeMap::<String, BTreeSet<&str>>::new();
    // What tells two of one name apart here stands behind it.
    let behind = format!(" ({}", JIRA.name);
    let people = board.people.everyone().flat_map(|who| &who.elsewhere);
    for one in people.filter(|one| one.tool == JIRA.key) {
        let name = one.shown.split(&behind).next().unwrap_or_default();
        named.entry(name.to_lowercase()).or_default().insert(&one.id);
    }
    let of_one_name = named.into_values().filter(|ids| ids.len() > 1).flatten();
    let mut has: BTreeMap<&str, (&str, usize)> = of_one_name.map(|id| (id, ("", 0))).collect();
    let mut first = "";
    let here = board.items().filter_map(|item| item.elsewhere.as_ref());
    for from in here.filter(|from| from.board_id == space && from.stands != LET_GO) {
        first = if first.is_empty() { &from.key } else { first };
        for person in &from.people {
            if let Some((key, count)) = has.get_mut(person.id.as_str()) {
                *key = if *count == 0 { &from.key } else { key };
                *count += 1;
            }
        }
    }
    let has = { has.into_iter() }.map(|(id, (key, cards))| (id, json!({"key": key, "cards": cards})));
    let has: BTreeMap<&str, Value> = has.collect();
    json!({"key": first, "for_some": for_some, "hidden": hidden, "has": has})
}

/// The tool that a team is connected to.
fn tool_of(connected: Option<&Connection>) -> Tool {
    let named = connected.and_then(|connected| tool::named(&connected.tool));
    named.unwrap_or(TRELLO)
}

/// How the archived cards of a board that is here stand, where it has any: how many are not here, how many of those can come, and how
/// many came. Of those that are on their way, how many are here of how many. `there` are all that are archived there.
fn its_past(
    board: &Board,
    tool: Tool,
    (id, followed): (&str, &Followed),
    there: &[String],
    stands: Stands,
) -> Option<Value> {
    let its = Past {
        tool,
        board: id,
        since: instant(followed.since),
    };
    let (is_here, missing) = (archived_here(board, its), missing(there, tool, board));
    let room = room_for_archived(board, is_here);
    let mut says = json!({"here": is_here, "there": missing, "can_come": missing.min(room)});
    if missing > room {
        says["stays"] = json!(if is_here + room >= MOST_ARCHIVED {
            "most"
        } else {
            "room"
        });
    }
    if let Some(past) = &followed.past {
        match past.came {
            Some(at) => {
                says["came"] = json!({"by": past.by, "at": at.rfc3339(), "of": past.of, "items": past.items});
                if past.unread > 0 {
                    says["came"]["unread"] = json!(past.unread);
                }
            }
            None => {
                let cards = is_here.saturating_sub(past.had).min(past.of);
                says["comes"] = json!({"cards": cards, "of": past.of});
                if let Some(held) = stands.held.filter(|_| followed.past_that_comes().is_some()) {
                    says["comes"]["held"] = json!(held.name());
                }
            }
        }
    }
    (is_here + missing > 0 || followed.past.is_some()).then_some(says)
}

/// What a look at another tool's work is made of, taken from the team's fold, so that nobody of the team waits while it is made.
pub struct Looking {
    pub board: Board,
    asked: engine::Board,
    stand: Stand,
    /// Where the team's own board stands.
    stands_at: u64,
}

impl Looking {
    fn of(fold: &Fold, asked: &engine::Board, stand: &Stand) -> Self {
        Self {
            board: fold.board.clone(),
            asked: engine::Board {
                reader: asked.reader.clone(),
                stand: None,
                unread: None,
                sentences: asked.sentences.clone(),
                gone: asked.gone.clone(),
                connected: asked.connected.clone(),
                told: BTreeMap::new(),
                known: asked.known.clone(),
                owns: (false, false),
            },
            stand: Stand {
                board: stand.board.clone(),
                position: stand.position.max(1),
                cursor: stand.cursor.clone(),
                from: None,
            },
            stands_at: stand.position,
        }
    }

    /// The changes that put right who is on the cards of a board there, by what an owner of the team has said since.
    pub fn put_right(&self, of: (Tool, &str, &str), at: Moment) -> Result<Vec<File>, Refused> {
        put_right(&self.board, of, &self.asked.known, at)
    }

    /// The people of the team whom somebody there can be, by id and name.
    pub fn people(&self) -> Vec<(&str, &str)> {
        let people = self.board.people.everyone();
        people
            .filter(|person| !self.asked.gone.contains(&person.id))
            .map(|person| (person.id.as_str(), person.name.as_str()))
            .collect()
    }

    /// Who somebody there is by the server's own word.
    pub fn known(&self) -> &KnownAs {
        &self.asked.known
    }

    /// What the work of another tool arrives at.
    pub fn here<'a>(
        &'a self,
        people: &'a [(&'a str, &'a str)],
        connection: &'a str,
        read_at: Moment,
        numbers: Numbered,
    ) -> Here<'a> {
        Here {
            board: &self.board,
            people,
            known: Some(&self.asked.known),
            connection,
            read_at,
            numbers,
        }
    }

    /// Which numbers the cards of what was read there get once they come: their own where nothing else is followed or comes too.
    fn numbers(&self, source: &Source, answers: &Answers) -> Numbered {
        let connected = self.asked.connected.as_ref();
        let asked = answers.boards.as_ref();
        let comes = |id: &String| asked.is_none_or(|asked| asked.contains(id));
        let mut boards = source
            .boards
            .iter()
            .filter(|board| !board.is_closed && comes(&board.id));
        let (first, more) = (boards.next(), boards.next());
        let is_alone = first.is_none_or(|board| connected.is_none_or(|had| had.is_alone(&board.id)));
        match connected {
            _ if more.is_none() && is_alone => Numbered::Kept,
            Some(had) if !had.is_all_anew() => Numbered::Beside,
            _ => Numbered::Anew,
        }
    }

    /// What the engine is told of the boards that the team's owner brings: which they are, where their lists go and who comes with them.
    /// `whole` is the workspace, where they looked at all of it.
    fn bringing(
        &self,
        team_ref: &str,
        (together, answers, whole): (&Together, &Answers, Option<Whole>),
    ) -> Result<Bringing, Error> {
        let source = &together.source;
        let (people, connection) = (self.people(), connection_to(team_ref, source));
        let numbers = self.numbers(source, answers);
        let arrival = arrive(
            source,
            &self.here(&people, &connection, together.read_at(), numbers),
            answers,
        );
        let Some(first) = arrival.boards.iter().find(|board| board.comes) else {
            return Err(Error::refused_value("answers", "about a board that can come"));
        };
        if !arrival.is_as_shown {
            return Err(Error::conflict(
                "The lists here have changed since you looked, so nothing has come yet. Look at it again.",
                "lists_changed",
            ));
        }
        let boards = { arrival.boards.iter() }
            .filter(|board| board.comes)
            .map(|board| {
                let shown = arrival.shown_of(&board.id);
                let reading = { together.readings.iter() }.find(|one| one.board == board.id);
                Brought {
                    board: board.id.clone(),
                    name: board.name.clone(),
                    link: board.link.clone(),
                    goes: shown.goes,
                    made: shown.made,
                    instead: shown.instead,
                    empty: shown.empty,
                    words: reading.map(|one| one.words.clone()).unwrap_or_default(),
                    added: reading.map(|one| one.added.clone()).unwrap_or_default(),
                    space: { source.boards.iter() }
                        .find(|there| there.id == board.id)
                        .and_then(|there| space_of(there, &arrival.copies)),
                }
            });
        let there = source.boards.iter().find(|there| there.id == first.id);
        let known = arrival.people.iter().map(|person| Known {
            elsewhere: PersonElsewhere {
                tool: arrival.tool.key.to_owned(),
                id: person.id.clone(),
                name: person.username.clone(),
                shown: person.shown.clone(),
            },
            // The team tells them apart itself, now and whenever somebody else comes.
            name: person.shown.clone(),
            is: match (person.here, person.is_known) {
                (true, _) => Some(person.person_id.clone()),
                (false, true) => None,
                (false, false) => Some(String::new()),
            },
        });
        Ok(Bringing {
            team_ref: team_ref.to_owned(),
            connection,
            tool: arrival.tool.key,
            workspace: there.map(|there| there.workspace.clone()).unwrap_or_default(),
            workspace_name: first.workspace.clone(),
            boards: boards.collect(),
            whole,
            above: numbers::above(&self.board),
            files: answers.files,
            people: known.collect(),
        })
    }

    /// The board as it would be with the work of another tool on it, made by the code that would write it, and beside it what
    /// becomes of each list and person there and what does not come. Its work items are those that would come alone. Nothing
    /// is kept of it, and nothing on the team's board changes.
    fn answer(
        &self,
        (team_ref, build): (&str, &str),
        (source, answers, read_at): (&Source, &Answers, Moment),
        files: FilesThere,
        mut there: Option<Value>,
    ) -> Result<String, Error> {
        let (people, connection) = (self.people(), connection_to(team_ref, source));
        let arrival = arrive(
            source,
            &self.here(&people, &connection, read_at, self.numbers(source, answers)),
            answers,
        );
        let board = arrival
            .board(&self.board)
            .map_err(|_| Error::internal("a board that was to be looked at could not be made"))?;
        let comes: BTreeSet<String> = arrival.cards.iter().map(|card| arrival.item_of(card)).collect();
        let cards = board.cards();
        let links = arrival.cards.iter().flat_map(|card| &card.elsewhere.links);
        let to = links.map(|link| {
            cards
                .linked_to(&link.link)
                .is_some_and(|item| comes.contains(&item.id))
        });
        let to: Vec<bool> = to.collect();
        let hangs = HangsThere {
            links: to.len(),
            links_here: to.iter().filter(|is_here| **is_here).count(),
            is_off: matches!(files, FilesThere::Off),
            files: match files {
                FilesThere::Come { room, most } => Some(FilesToCome {
                    hang: hang(source, &arrival, &self.board, most),
                    room,
                    most,
                    comes: answers.files != Some(false),
                }),
                FilesThere::None | FilesThere::Off => None,
            },
        };
        let mut then = Fold {
            team_ref: team_ref.to_owned(),
            name: self.stand.board.clone(),
            board,
            ..Fold::default()
        };
        then.take(&self.stand, &[])?;
        then.rows.retain(|id, _| comes.contains(id));
        let whole = then.whole(team_ref, &self.asked.reader, build, Beside::of(&self.asked))?;
        // Whoever has a project of that name already sees what this one is called before they say yes.
        let another = arrival.projects.iter().find(|project| project.is_another);
        if let (Some(there), Some(project)) = (&mut there, another) {
            there["project"] = json!(project.name);
        }
        // What is different here is said of those that come alone.
        let space = source.boards.first().filter(|_| !arrival.stay.is_empty());
        if let (Some(Value::Object(there)), Some(space)) = (&mut there, space)
            && let Value::Object(said) = json!(differs_of(space, &arrival.stay))
        {
            there.extend(said);
        }
        let beside = text(&LookBeside {
            tool: arrival.tool.name,
            boards: &arrival.boards,
            lists: &arrival.lists,
            people: &arrival.people,
            colours: &arrival.colours,
            left: &arrival.left,
            room: arrival.room,
            numbers_from: arrival.begin_at(&self.board),
            numbers_anew: self.numbers(source, answers) != Numbered::Kept,
            shown: arrival.shown(),
            hangs,
            there,
            copies: Some(&arrival.copies).filter(|copies| copies.is_any()),
        })?;
        Ok(format!("{{\"board\":{whole},\"beside\":{beside}}}"))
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
    /// Whose it is, the change to put on the board, what it is about, and what was open before it.
    Put(String, Change, Box<Made>, Option<Box<Questions>>),
}

/// A refused act as its error, in a sentence for whoever made it. `crowded` is the number of the work item that makes
/// room where there was none, and `dropping` the lists that are not empty, with how much is in each.
fn refused(refusal: Refusal, crowded: Option<i64>, dropping: &[Dropped<'_>]) -> Error {
    let Refusal { reason, field } = refusal;
    let name = match field {
        "text" => "comment",
        "tags" => "tag",
        "to" => "name",
        "for" => "text of what it waits for",
        "project_name" => "name of a project",
        "project_text" => "opening text",
        "out_of_scope" => "text of what is out of scope",
        "requirement_text" => "text under a demand",
        "mark" => "text of what holds, or of what does not,",
        "release_name" => "name of a release",
        "line" => "name of its line",
        "why" => "text of why",
        "option" => "text of an option",
        "links" => "link",
        "file_name" => "name of a file",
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
        "project_name" => PROJECT_LIMITS.name,
        "project_text" => PROJECT_LIMITS.text,
        "out_of_scope" => PROJECT_LIMITS.out_of_scope,
        "demand" => PROJECT_LIMITS.title,
        "requirement_text" => PROJECT_LIMITS.requirement_text,
        "mark" => PROJECT_LIMITS.mark,
        "release_name" | "line" => PROJECT_LIMITS.release,
        "heading" => PROJECT_LIMITS.heading,
        "question" | "answer" => LIMITS.decision,
        "option" | "why" => LIMITS.option,
        "links" => LIMITS.link,
        _ => MAX_LABEL,
    };
    let sentence = match (reason, field) {
        (Reason::TextChanged, _) => &format!("Somebody changed the {name} while you wrote."),
        (Reason::NoSuchProject, _) => "The board has no such project.",
        (Reason::NoSuchRequirement, _) => "The project has no such requirement.",
        (Reason::LabelTaken, _) => {
            "The project gave this label already. A label is given once, because people cite it."
        }
        (Reason::LabelForm, _) => &format!(
            "A label is one word that begins with a letter, such as R17 or AUTH-3, of {} characters at most.",
            PROJECT_LIMITS.label
        ),
        (Reason::NameForm, "release_name" | "line") => {
            "A release, or its line, cannot be called that: it would read as a day, as several, or as none."
        }
        (Reason::NameForm, _) => "A project cannot be called that. Give it a name in words.",
        (Reason::TooManyLinks, "release") => &format!(
            "A work item goes out in {} releases at most.",
            PROJECT_LIMITS.releases
        ),
        (Reason::NoSuchRelease, _) => "The project has no such release.",
        (Reason::Unfinished, _) => {
            "Work that is to go out in it is not done. Put each such work item in another release, or in none, and then do it again."
        }
        (Reason::NotOut, _) => "It is not out, so it carried nothing yet.",
        (Reason::NotDone, _) => "That work item is not done, so no release carried it.",
        (Reason::NotInRelease, _) => "That work item does not name the release. Put it in the release first.",
        (Reason::NotOnTheLists, _) => "Work that is put off or dropped goes out in no release.",
        (Reason::DayForm, "by") => "Say the day an answer is needed by.",
        (Reason::DayForm, "given") => "Say the day it was decided.",
        (Reason::DayForm, _) => "Say the day it came out.",
        (Reason::DayAhead, "given") => "That day has not come. A decision is written down once it is made.",
        (Reason::NoSuchDecision, "replaces") => {
            "The board has no such decision that another could take the place of."
        }
        (Reason::NoSuchDecision, _) => "The board has no such decision. Look at it as it is now.",
        (Reason::NotAQuestion, _) => "That is a decision, and no question. Write another in its place.",
        (Reason::AnsweredAlready, _) => {
            "Somebody answered this while you wrote. Read their answer, and then say whether yours takes its place."
        }
        (Reason::AskedAlready, _) => "That question is open here already. Answer it there.",
        (Reason::DecisionGone, _) => "Something took the place of that decision. Look at what stands now.",
        (Reason::IsAQuestion, _) => "A question is withdrawn, with a word of why.",
        (Reason::AnswerNeeded, _) => "Say what was decided: choose an option, write it, or both.",
        (Reason::TooManyOptions, _) => &format!("A question has {} options at most.", LIMITS.options),
        (Reason::Version, _) => "Those answers are not the ones that stand. Look at them as they are now.",
        (Reason::TooMany, "links") => &format!("A decision has {} links at most.", LIMITS.links),
        (Reason::Duplicate, "options") => "One option is there twice.",
        (Reason::DayAhead, _) => "That day has not come. A release is out when it is out.",
        (Reason::TooMany, "since") => &format!("A mark names {} releases at most.", PROJECT_LIMITS.releases),
        (Reason::TooMany, "items") => "Those are too many work items for one change of a release.",
        (Reason::TooManyLinks, _) => &format!(
            "A work item serves {0} requirements at most, and breaks {0} at most.",
            PROJECT_LIMITS.links
        ),
        (Reason::WordingOrDemand, _) => {
            "Somebody said that this holds. Say whether it asks for the same in other words, or for something else."
        }
        (Reason::MarkForm, "since") => "Say from which day it is so, or that it was so before this was kept.",
        (Reason::MarkForm, _) => {
            "What holds in part says what does and what does not, and nothing else says either."
        }
        (Reason::SinceAhead, _) => "That day has not come. A mark says what is so: say it when it is.",
        (Reason::NoSuchMark, "corrects") => {
            "That mark does not count any more. Look at the page as it is now."
        }
        (Reason::NoSuchMark, "version") => {
            "Nobody said that of this requirement. Look at the page as it is now."
        }
        (Reason::MarkGone, _) => "That answer counts for nothing already. Look at the page as it is now.",
        (Reason::MarkTakenBack, _) => {
            "That took an answer back, and cannot be taken back itself. Say again whether it holds."
        }
        (Reason::NoSuchMark, _) => "Nobody has said yet whether it holds, so nothing can still be so.",
        (Reason::ListsChanged, _) => {
            "Somebody else has changed the board's lists. Look at them as they are now, and do it again."
        }
        (Reason::ListNotEmpty, _) => {
            let held: Vec<String> = dropping
                .iter()
                .map(|Dropped { list, open, roadmap }| {
                    // The page shows no roadmap item in a list, so it is called what it is.
                    let kinds = [(*open, "work"), (*roadmap, "roadmap")];
                    let held = kinds.iter().filter(|(count, _)| *count > 0).map(|(count, kind)| {
                        let items = if *count == 1 { "item" } else { "items" };
                        format!("{count} {kind} {items}")
                    });
                    format!("{} holds {}", list.name, held.collect::<Vec<_>>().join(" and "))
                })
                .collect();
            &format!(
                "{}, so nothing was taken off the board. The page of the lists asks first, and then takes such a list off.",
                held.join(", ")
            )
        }
        (Reason::NoSuchWorkItem, _) => "The board has no such work item.",
        (Reason::NoSuchList, _) => "The board does not have that list any more.",
        (Reason::NoSuchPerson, _) => "That person is not in the team any more.",
        (Reason::NoSuchFile, "add") => "The file is not on the server any more. Add it again.",
        (Reason::NoSuchFile, _) => "The work item does not have that file.",
        (Reason::NotARoadmapItem, _) => "That is a work item, and no roadmap item.",
        (Reason::IsARoadmapItem, "list") => {
            "A roadmap item is in no list: the work under it says where it is on the roadmap. Say how it ended, put it off, take it up again, or give it another place on the roadmap."
        }
        (Reason::IsARoadmapItem, _) => "A roadmap item goes under none.",
        (Reason::RoadmapItemClosed, _) => "That roadmap item has ended.",
        (Reason::WaitsOnItself, _) => "The two would wait on each other, and neither would ever be done.",
        (Reason::NotHereYet, _) => {
            "They came with another tool and cannot read this board yet, so nothing can be asked of them or wait for them. An owner of the team can invite them."
        }
        (Reason::WordsNeeded, _) => "Say in a few words what it waits for.",
        (Reason::Empty, "lists") => "A board has one list at least, and each has a name.",
        (Reason::Empty, _) => &format!("The {name} is empty."),
        (Reason::TooLong, _) => &format!("The {name} has more than {most} characters."),
        (Reason::SecretShaped, _) => {
            "This looks like it has a password or a key in it, and the whole team can read the board. Take it out."
        }
        (Reason::TooMany, "files") => &format!("A work item has {MAX_FILES} files at most."),
        (Reason::TooMany, "files_at_once") => {
            &format!("At most {MAX_FILES_IN_CHANGE} files go on a work item at once.")
        }
        (Reason::TooMany, "tags") => &format!("A work item has {} tags at most.", LIMITS.tags),
        (Reason::TooMany, "waits_on" | "next") => &format!("It can wait on {} things at most.", LIMITS.waits),
        (Reason::TooMany, "lists") => &format!("A board has {} lists at most.", LIMITS.lists),
        (Reason::TooMany, _) => &format!(
            "The roadmap has {} open items, and takes no more.",
            LIMITS.roadmap
        ),
        (Reason::Duplicate, "lists") => "Two lists would have one name.",
        (Reason::Duplicate, "drop") => "A list is to stay on the board and to go.",
        (Reason::Duplicate, "roadmap") => "A roadmap item is named twice.",
        (Reason::Duplicate, _) => "This could not be added. Add it once more.",
        (Reason::NameTaken, "project_name") => "Another project has that name already.",
        (Reason::NameTaken, "release_name") => "Another release of that line has this name already.",
        (Reason::NameTaken, _) => "Another list has that name already.",
        (Reason::NeighboursGone, "requirement") => {
            "The requirement it was to go beside is not in this project any more. Look at the page as it is now, and do it again."
        }
        (Reason::NoRoom, "requirement" | "demand") => {
            "So many requirements were put at that spot that there is no room left in it. Put one of the two beside it elsewhere and back, and then this one."
        }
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
        (Reason::BoardFull, "project_name") => "The board has as many projects as it can have.",
        (Reason::BoardFull, "demand") => "The board has as many requirements as it can have.",
        (Reason::BoardFull, "release_name") => "The board has as many releases as it can have.",
        (Reason::BoardFull, "release") => "This release has as many changes as it can have.",
        (Reason::BoardFull, "project") => "This project has as many changes as it can have.",
        (Reason::BoardFull, "requirement") => "This requirement has as many changes as it can have.",
        (Reason::BoardFull, "id") => "This work item has as many changes as it can have.",
        (Reason::BoardFull, _) => "This was changed as often as the board can hold.",
        (Reason::NoSuchBoard, _) => "That board is not followed any more.",
        (Reason::HasACard, _) => "This has its card there already.",
    };
    let code = match reason {
        Reason::TextChanged
        | Reason::ListsChanged
        | Reason::ListNotEmpty
        | Reason::NeighboursGone
        | Reason::NoRoom
        | Reason::AnsweredAlready
        | Reason::AskedAlready => Code::Conflict,
        Reason::NoSuchWorkItem
        | Reason::NoSuchProject
        | Reason::NoSuchRequirement
        | Reason::NoSuchMark
        | Reason::NoSuchDecision
        | Reason::NoSuchRelease
        | Reason::NoSuchFile => Code::NotFound,
        _ => Code::InvalidInput,
    };
    Error::act_refused(code, sentence, reason.word(), field)
}

/// What a browser asks of a board.
pub enum Question {
    Board,
    Item(String),
    Project(String),
    Requirement(String),
    Release(String),
    /// What changed for a project since a day.
    Changed(String, String),
    /// What changed after a cursor, and with the name of what the sessions said last, and of who was gone, what is so by now.
    Changes(String, Option<String>),
    /// The name of a file that some work item has, by its id.
    File(String),
    Search(String),
    /// Which boards of another tool the team follows, with how far those are that the server is at work on.
    /// How those stand that are here is beside it.
    Followed(
        HashMap<String, Stands>,
        HashMap<String, Standing>,
        ThereNow,
        SpacesNow,
    ),
    /// How many files hang on the cards of each board that were put there from here, by how those boards stand.
    Went(HashMap<String, Standing>),
    /// What was written on work items from a moment on and before another, for whom the timeline is on.
    Written(Moment, Moment),
    /// The texts that one field of `in` has had: those before the version named last, or all.
    Texts {
        r#in: String,
        field: String,
        before: Option<String>,
    },
}

struct Kept {
    fold: Arc<Turn<Fold>>,
    asked_at: Instant,
}

/// The folds of the boards that somebody asked for lately.
pub struct Folds {
    kept: Mutex<HashMap<String, Kept>>,
    at_once: Arc<Semaphore>,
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
            at_once: Arc::new(Semaphore::new(AT_ONCE)),
            waiting: Mutex::default(),
            build: build.to_owned(),
            note: Box::new(note),
        }
    }

    /// Lets go of the folds that nobody asked for in an hour.
    pub fn let_go(&self, now: Instant) {
        held(&self.kept).retain(|_, kept| now.duration_since(kept.asked_at) < KEPT);
    }

    /// Does `work` on a thread that answers no other request, with no more of them at once than there is room for. The place is
    /// the work's own: whoever asked can hang up, and it goes on.
    async fn at_once<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let place = Arc::clone(&self.at_once).acquire_owned().await;
        let working = tokio::task::spawn_blocking(move || {
            let _place = place;
            work()
        });
        working.await.ok()
    }

    fn fold(&self, team_ref: &str) -> Arc<Turn<Fold>> {
        let mut kept = held(&self.kept);
        let kept = kept.entry(team_ref.to_owned()).or_insert_with(|| Kept {
            fold: Arc::new(Turn::new(Fold {
                team_ref: team_ref.to_owned(),
                ..Fold::default()
            })),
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
        fold: OwnedMutexGuard<Fold>,
        ask: BoardAsk,
        work: impl FnOnce(&Fold, &engine::Board, &Stand) -> Result<T, Error> + Send + 'static,
    ) -> Result<(OwnedMutexGuard<Fold>, T), Error> {
        self.with_asked(engine, fold, Whose::Browser(ask), work).await
    }

    async fn with_asked<T: Send + 'static>(
        &self,
        engine: &Client,
        mut fold: OwnedMutexGuard<Fold>,
        whose: Whose,
        work: impl FnOnce(&Fold, &engine::Board, &Stand) -> Result<T, Error> + Send + 'static,
    ) -> Result<(OwnedMutexGuard<Fold>, T), Error> {
        let folded = Some((fold.name.clone(), fold.position));
        let mut board = match whose {
            Whose::Browser(ask) => engine.board(BoardAsk { folded, ..ask }).await?,
            Whose::Connection(team_ref) => engine.board_for_connection(&team_ref, folded).await?,
            Whose::Member(ask) => engine.board_for_member(MemberAsk { folded, ..ask }).await?,
        };
        let stand = board.stand.take().ok_or_else(Error::no_board)?;
        let working = self.at_once(move || {
            let changes = board
                .unread
                .take()
                .map_or_else(|| Ok(Vec::new()), |unread| unread.read())?;
            fold.take(&stand, &changes)?;
            let made = work(&fold, &board, &stand)?;
            Ok((fold, made))
        });
        working.await.unwrap_or_else(|| {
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
            Question::Changes(after, _) => Some(after.clone()),
            _ => None,
        };
        let trials = match question {
            Question::Written(..) => vec![&TIMELINE],
            Question::Followed(..) => tool::switches(),
            Question::File(_) => vec![&FILES],
            _ => Vec::new(),
        };
        let ask = BoardAsk {
            browser,
            team_ref: team_ref.to_owned(),
            after,
            folded: None,
            trials,
        };
        // Before a fold is made or kept for anybody.
        stand_of(&engine.board(ask.clone()).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let (build, team_ref) = (self.build.clone(), team_ref.to_owned());
        let answering = self.with(engine, fold, ask, move |fold, asked, stand| match question {
            Question::Board => fold.whole(&team_ref, &asked.reader, &build, Beside::of(asked)),
            Question::Item(id) => fold.item(&id),
            Question::Project(id) => fold.project(&id),
            Question::File(id) => {
                let file = fold.board.file(&id).ok_or_else(Error::not_found)?;
                Ok(file.name.clone())
            }
            Question::Requirement(id) => fold.requirement(&id),
            Question::Release(id) => fold.release(&id),
            Question::Changed(id, since) => fold.changed(&id, &since),
            Question::Search(query) => fold.found(&query),
            Question::Written(from, until) => fold.written(from, until),
            Question::Followed(stand, follow, mut there, spaces) => {
                // By which address the account is added there is for whoever can bring a board.
                if !asked.owns.0 {
                    there.mail_address.clear();
                }
                fold.followed(
                    (asked.connected.as_ref(), &asked.told),
                    (&stand, &follow, &there, &spaces),
                )
            }
            Question::Went(follow) => fold.went(&follow),
            Question::Texts { r#in, field, before } => fold.texts(&r#in, &field, before.as_deref()),
            Question::Changes(_, heard) => {
                let said = (heard.as_deref(), Beside::of(asked));
                let since = stand
                    .from
                    .map(|from| fold.since(from, &asked.reader, &build, said));
                Ok(since
                    .transpose()?
                    .flatten()
                    .unwrap_or_else(|| "{\"reset\":true}".to_owned()))
            }
        });
        Ok(answering.await?.1)
    }

    /// The fingerprint that the board gives of a file that some work item has, for a member's request.
    ///
    /// # Errors
    /// As [`Client::board_for_member`]'s, `conflict` for a team that has no board, and `not_found` when none has it.
    pub async fn file_of(&self, engine: &Client, ask: MemberAsk, id: String) -> Result<String, Error> {
        // Before a fold is made or kept for anybody.
        stand_of(&engine.board_for_member(ask.clone()).await?)?;
        let fold = self.fold(&ask.team_ref).lock_owned().await;
        let named = self.with_asked(engine, fold, Whose::Member(ask), move |fold, _, _| {
            let print = fold.board.print_of(&id).ok_or_else(Error::no_such_file)?;
            Ok(print.to_owned())
        });
        Ok(named.await?.1)
    }

    /// The ids of the files that some work item has, for a member's request.
    ///
    /// # Errors
    /// As [`Self::file_of`]'s, and none when there are none.
    pub async fn files_of(&self, engine: &Client, ask: MemberAsk) -> Result<BTreeSet<String>, Error> {
        stand_of(&engine.board_for_member(ask.clone()).await?)?;
        let fold = self.fold(&ask.team_ref).lock_owned().await;
        let whose = Whose::Member(ask);
        let named = self.with_asked(engine, fold, whose, |fold, _, _| Ok(fold.board.files_named()));
        Ok(named.await?.1)
    }

    /// How the work of another tool would look on a team's board, for whom that is on: the text of the answer's `result`. The
    /// team's fold is held only while its board is copied.
    ///
    /// # Errors
    /// As [`Self::answer`]'s, and `not_found` for whoever it is not on for.
    pub async fn look(
        &self,
        engine: &Client,
        browser: Option<String>,
        team_ref: &str,
        (together, files): (Together, FilesThere),
        answers: Answers,
        (trial, there): (&'static Trial, Option<Value>),
    ) -> Result<String, Error> {
        let ask = BoardAsk {
            browser,
            team_ref: team_ref.to_owned(),
            after: None,
            folded: None,
            trials: vec![trial],
        };
        // Before a fold is made or kept for anybody.
        stand_of(&engine.board(ask.clone()).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let taken = self.with(engine, fold, ask, |fold, asked, stand| {
            Ok(Looking::of(fold, asked, stand))
        });
        let (fold, looking) = taken.await?;
        drop(fold);
        let (build, team_ref) = (self.build.clone(), team_ref.to_owned());
        // Nothing of the server's is changed in it, so a fault that is not of one card alone is this look's and no more.
        let working = self.at_once(move || {
            apart(|| {
                let of = (&*together.source, &answers, together.read_at());
                let look = looking.answer((&team_ref, &build), of, files, there)?;
                // The readings by which the same boards are looked at again, or brought here.
                let ids: Vec<&str> = together.readings.iter().map(|one| one.id.as_str()).collect();
                let unread = match &together.unread[..] {
                    [] => String::new(),
                    unread => format!("\"unread\":{},", text(&unread)?),
                };
                let workspace = match &together.workspace {
                    None => String::new(),
                    Some(workspace) => format!("\"workspace\":{},", text(workspace)?),
                };
                let only_reads = match together.only_reads.is_empty() {
                    true => String::new(),
                    false => format!("\"only_reads\":{},", text(&together.only_reads)?),
                };
                let ids = text(&ids)?;
                Ok(format!(
                    "{{\"readings\":{ids},{unread}{only_reads}{workspace}{}",
                    &look[1..]
                ))
            })
        });
        working.await.flatten().unwrap_or_else(|| {
            note("a board of another tool could not be looked at");
            Err(Error::internal(
                "the server could not make the look at that board",
            ))
        })
    }

    /// How many work items go with somebody there when they are somebody else here: the text of the answer's `result`.
    ///
    /// # Errors
    /// As [`Self::look`]'s.
    pub async fn goes_with(
        &self,
        engine: &Client,
        browser: Option<String>,
        team_ref: &str,
        (tool, member): (Tool, String),
    ) -> Result<String, Error> {
        let ask = BoardAsk {
            browser,
            team_ref: team_ref.to_owned(),
            after: None,
            folded: None,
            trials: tool::switch(tool).into_iter().collect(),
        };
        stand_of(&engine.board(ask.clone()).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let counted = self.with(engine, fold, ask, move |fold, _, _| {
            Ok(goes_with(&fold.board, tool, &member))
        });
        Ok(json!({"goes": counted.await?.1}).to_string())
    }

    /// Tells the engine that an owner of the team has the archived cards of a board that is here come too: `cards` of them, as they were
    /// shown. `there` are all that are archived there.
    ///
    /// # Errors
    /// As [`Self::look`]'s, what the engine refuses it with, and `conflict` when it is another number by now.
    pub async fn bring_past(
        &self,
        engine: &Client,
        browser: Option<String>,
        team_ref: &str,
        (tool, board, cards): (Tool, String, usize),
        there: Arc<Vec<String>>,
    ) -> Result<String, Error> {
        let ask = BoardAsk {
            browser: browser.clone(),
            team_ref: team_ref.to_owned(),
            after: None,
            folded: None,
            trials: tool::switch(tool).into_iter().collect(),
        };
        stand_of(&engine.board(ask.clone()).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let id = board.clone();
        let counted = self.with(engine, fold, ask, move |fold, asked, _| {
            let boards = asked.connected.iter().flat_map(|connected| &connected.boards);
            let mut its = boards.filter(|(one, _)| **one == id);
            let its = its.next().and_then(|its| {
                let comes = its.1.past_that_comes().is_some();
                let past = its_past(&fold.board, tool, (its.0, its.1), &there, Stands::default())?;
                let number = |name: &str| {
                    past[name]
                        .as_u64()
                        .and_then(|number| usize::try_from(number).ok())
                };
                Some((comes, number("here")?, number("can_come")?))
            });
            Ok(its)
        });
        let (comes, had, can_come) = counted.await?.1.unwrap_or_default();
        // Whoever presses in a second tab finds them on their way. None is asked for then, so none begins when they are here meanwhile.
        let cards = if comes { 0 } else { cards };
        if !comes && (can_come != cards || cards == 0) {
            return Err(Error::conflict(
                "Another number of archived cards can come by now. Nothing has come yet.",
                "other_number",
            ));
        }
        let bring = ConnectionAsk::Past(browser, team_ref.to_owned(), tool.key, board, (had, cards));
        Ok(engine.connection(bring).await?.to_string())
    }

    /// Tells the engine that the team's owner brings a board as they were shown it. Nothing of it is on the board then but
    /// its people.
    ///
    /// # Errors
    /// As [`Self::look`]'s, and what the engine refuses it with.
    pub async fn bring(
        &self,
        engine: &Client,
        browser: Option<String>,
        team_ref: &str,
        (together, answers, whole): (Together, Answers, Option<Whole>),
    ) -> Result<bool, Error> {
        let tool = together.source.tool;
        let ask = BoardAsk {
            browser: browser.clone(),
            team_ref: team_ref.to_owned(),
            after: None,
            folded: None,
            trials: tool::switch(tool).into_iter().collect(),
        };
        stand_of(&engine.board(ask.clone()).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let taken = self.with(engine, fold, ask, |fold, asked, stand| {
            Ok(Looking::of(fold, asked, stand))
        });
        let (fold, looking) = taken.await?;
        drop(fold);
        let team = team_ref.to_owned();
        let working = self.at_once(move || apart(|| looking.bringing(&team, (&together, &answers, whole))));
        let bringing = working.await.flatten().unwrap_or_else(|| {
            note("a board of another tool could not be brought");
            Err(Error::internal("the server could not bring that board"))
        })?;
        let bring = ConnectionAsk::Bring(browser, Box::new(bringing));
        let brought = engine.connection(bring).await?;
        Ok(brought["is"] == json!(Stage::Arriving))
    }

    /// Writes one pass of what `made` makes of a team's board as it stands. The answer says where the lists went, or
    /// nothing when the board went on under it before all of it was written; and whether any of it was.
    ///
    /// # Errors
    /// `not_on` when the board is not followed any more; `rate_limited` when the connection has written its bytes of the
    /// hour; what could not be made; and `unavailable` when the server is stopping.
    pub async fn carry(
        &self,
        engine: &Client,
        Carrying { of, is_alone, far }: Carrying<'_>,
        made: impl FnOnce(&Looking, Moment) -> Result<Coming, Refused> + Send + 'static,
    ) -> Result<(Option<Went>, bool), Error> {
        let fold = self.fold(&of.team_ref).lock_owned().await;
        let taken = self.with_asked(
            engine,
            fold,
            Whose::Connection(of.team_ref.clone()),
            |fold, asked, stand| Ok(Looking::of(fold, asked, stand)),
        );
        let (fold, looking) = taken.await?;
        // The team's own acts wait only where they left no moment for this.
        let _fold = is_alone.then_some(fold);
        let mut stands = (looking.stand.board.clone(), looking.stands_at);
        let working = self.at_once(move || apart(|| made(&looking, instant(now()))));
        let coming = working.await.flatten().unwrap_or(Err(Refused::Empty));
        let Coming {
            files,
            goes,
            items,
            mut is,
            goes_on,
            is_ours,
            is_past,
        } = coming.map_err(|why| {
            note(&format!(
                "what comes from another tool could not be written: {why:?}"
            ));
            Error::internal("what comes from another tool could not be written")
        })?;
        far(is);
        let mut wrote = false;
        for step in steps(files) {
            let new = step.iter().filter(|change| is_first(&change.path)).count();
            let carried = Carried {
                team_ref: of.team_ref.clone(),
                connection: of.connection.clone(),
                board: of.board.clone(),
                is: of.followed.is,
                made_of: stands,
                is_ours,
                is_past,
                changes: step,
            };
            match engine.carry(carried).await? {
                Some(next) => stands = next,
                None => return Ok((None, wrote)),
            }
            wrote = true;
            is.cards += new;
            far(is);
        }
        Ok(((!goes_on).then_some((goes, items)), wrote))
    }

    /// The ids of the files that some work item of a team's board has.
    ///
    /// # Errors
    /// `not_member` for a team that the server does not have, `conflict` for one with no board, and `internal` when the board
    /// cannot be read.
    pub async fn files_named(&self, engine: &Client, team_ref: &str) -> Result<BTreeSet<String>, Error> {
        let whose = || Whose::Connection(team_ref.to_owned());
        // Before a fold is made or kept for anybody.
        stand_of(&engine.board_for_connection(team_ref, None).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let named = self.with_asked(engine, fold, whose(), |fold, _, _| Ok(fold.board.files_named()));
        Ok(named.await?.1)
    }

    /// The keys at the front of what is on a team's board and can be a copy of a card of `tool`.
    ///
    /// # Errors
    /// As [`Self::files_named`]'s.
    pub async fn copied(
        &self,
        engine: &Client,
        team_ref: &str,
        tool: Tool,
    ) -> Result<BTreeSet<String>, Error> {
        stand_of(&engine.board_for_connection(team_ref, None).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let whose = Whose::Connection(team_ref.to_owned());
        let copied = self.with_asked(engine, fold, whose, move |fold, _, _| {
            Ok(copies::keys_here(&fold.board, tool))
        });
        Ok(copied.await?.1)
    }

    /// Right before an owner has the files go to a board of `tool` that are added here: notes which are here already though their dates lie
    /// ahead, because a machine's clock does. Without it they would go as if somebody had added them after that.
    ///
    /// # Errors
    /// As [`Self::files_named`]'s, and as [`brigade_core::connections::were_before`]'s.
    pub async fn notes_ahead(
        &self,
        engine: &Client,
        browser: Option<String>,
        (team_ref, tool): (&str, &'static str),
    ) -> Result<(), Error> {
        stand_of(&engine.board_for_connection(team_ref, None).await?)?;
        let fold = self.fold(team_ref).lock_owned().await;
        let whose = Whose::Connection(team_ref.to_owned());
        let here = instant(now());
        let ahead = self.with_asked(engine, fold, whose, move |fold, _, _| {
            Ok(fold.board.files_after(here))
        });
        let ahead = ahead.await?.1;
        if !ahead.is_empty() {
            let of = ConnectionAsk::Before(browser, team_ref.to_owned(), tool, ahead);
            engine.connection(of).await?;
        }
        Ok(())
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
        (mut act, store): (Act, Option<&Arc<Store>>),
    ) -> Result<String, Error> {
        let of_files = act.is_of_files();
        let ask = BoardAsk {
            browser: browser.clone(),
            team_ref: team_ref.to_owned(),
            after: None,
            folded: None,
            trials: of_files.then_some(&FILES).into_iter().collect(),
        };
        stand_of(&engine.board(ask.clone()).await?)?;
        let missing = Arc::new(say_files(&mut act, team_ref, store).await?);
        let mut fold = self.fold(team_ref).lock_owned().await;
        let (act, of) = (Arc::new(act), format!("{team_ref}\n{act_id}"));
        let mut team_name = String::new();
        for _ in 0..TRIES {
            let (act, of, missing) = (Arc::clone(&act), of.clone(), Arc::clone(&missing));
            let judging = self.with(engine, fold, ask.clone(), move |fold, asked, _| {
                let reader = &asked.reader;
                Ok((
                    fold.judge(&act, missing.as_ref().as_ref(), reader, &of)?,
                    reader.team_name.clone(),
                ))
            });
            let (judged, (next, name)) = judging.await?;
            (fold, team_name) = (judged, name);
            let (person_id, change, made, before) = match next {
                Next::Answer(answer) => return Ok(answer),
                Next::Put(person_id, change, made, before) => (person_id, change, made, before),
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
                    fold.told(&made, true, from, before.as_deref())
                });
                return Ok(answering.await?.1);
            }
        }
        (self.note)(&said::of_a_busy_board(&team_name, team_ref, TRIES));
        Err(Error::unavailable(
            "The board changed again and again while this was written. Try again in a moment.",
        ))
    }

    /// Waits until a team's board goes on from the cursor `after`, or, for a browser that has `heard` what its sessions say
    /// and who is gone, until that is something else; for `wait` at most. Whether the browser is still
    /// let in is asked each time that anything on the server changed.
    ///
    /// # Errors
    /// As [`Self::answer`]'s, at once when the browser is let out; and `rate_limited` when too many wait already.
    pub async fn moved(
        &self,
        engine: &Client,
        browser: Option<&String>,
        (team_ref, after, heard): (&str, &str, Option<&str>),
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
                trials: Vec::new(),
            };
            let board = engine.board(ask).await?;
            let stand = stand_of(&board)?;
            if stand.from != Some(stand.position)
                || heard.is_some_and(|heard| heard != name_of(Beside::of(&board)))
                || tokio::time::Instant::now() >= deadline
                || *stopping.borrow()
            {
                return Ok(());
            }
            if place.is_none() {
                place = Some(self.place(team_ref, &board.reader.person_id)?);
            }
            // A session that is heard of no more goes from the roster, and nothing is written for it.
            let ends = heard.and_then(|_| board.sentences.iter().map(|said| said.until.0).min());
            let ends = ends.map_or(wait, |until| {
                Duration::from_nanos(u64::try_from(until - now().0).unwrap_or_default()) + ONCE_OVER
            });
            tokio::select! {
                changed = changes.changed() => {
                    if changed.is_err() {
                        return Err(Error::unavailable("the server is stopping"));
                    }
                }
                () = tokio::time::sleep_until(deadline) => {}
                () = tokio::time::sleep(ends) => {}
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

/// Who reads a team's board: a browser, a member's request about a file, or the server for the team's connection to another tool.
enum Whose {
    Browser(BoardAsk),
    Member(MemberAsk),
    Connection(String),
}

/// Where the lists of a board there went, and how many work items are here from it.
pub type Went = (BTreeMap<String, String>, usize);

/// What comes in one pass.
#[derive(Default)]
pub struct Coming {
    pub files: Vec<File>,
    /// The key of the list here for each list there.
    pub goes: BTreeMap<String, String>,
    /// How many work items are here from that board once they are written.
    pub items: usize,
    /// How far it is before them.
    pub is: Far,
    /// Whether there is more to come that can be made only once these are written.
    pub goes_on: bool,
    /// Whether it is what the owner said here, and nothing of the tool's.
    pub is_ours: bool,
    /// Whether they are archived cards that the owner asked for.
    pub is_past: bool,
}

/// For what a pass writes, and how.
pub struct Carrying<'a> {
    pub of: &'a AtWork,
    /// Whether the acts of the team wait until it is through.
    pub is_alone: bool,
    /// Hears how far it is.
    pub far: &'a (dyn Fn(Far) + Send + Sync),
}

/// Whether a change is the first of a work item.
fn is_first(path: &str) -> bool {
    path.starts_with("items/") && path.contains("/000000001-")
}

/// The changes in as many steps as the engine takes them in, in their order. What stands together of one work item goes in one step
/// where it fits into one, and begins one where it does not: somebody else's change can come between two steps, and the server can end.
fn steps(files: Vec<File>) -> Vec<Vec<Change>> {
    let of = |file: &File| {
        let folder = file.path.rsplit_once('/');
        folder.map(|(folder, _)| folder.to_owned())
    };
    let (mut steps, mut room): (Vec<Vec<Change>>, usize) = (Vec::new(), 0);
    for its in files.chunk_by(|one, next| of(one) == of(next)) {
        let bytes: usize = its.iter().map(|file| file.bytes.len()).sum();
        let is_full = |steps: &[Vec<Change>], more: usize| {
            steps
                .last()
                .is_none_or(|step| step.len() + more > MAX_BOARD_CHANGES)
        };
        if is_full(&steps, its.len()) || bytes > room {
            steps.push(Vec::new());
            room = MAX_CHANGE_BYTES;
        }
        for file in its {
            // What is written of a board is text.
            let Ok(content) = String::from_utf8(file.bytes.clone()) else {
                continue;
            };
            if is_full(&steps, 1) || content.len() > room {
                steps.push(Vec::new());
                room = MAX_CHANGE_BYTES;
            }
            room = room.saturating_sub(content.len());
            if let Some(step) = steps.last_mut() {
                step.push(Change {
                    path: file.path.clone(),
                    content,
                });
            }
        }
    }
    steps.retain(|step| !step.is_empty());
    steps
}

/// The id of the connection that a team has, or would have, to the workspace that was read.
fn connection_to(team_ref: &str, source: &Source) -> String {
    let workspace = source.boards.first().map(|board| board.workspace.as_str());
    connection_of(team_ref, source.tool, workspace.unwrap_or_default())
}

/// How a space of Jira was read, so that it is read so again; none of a board of another tool.
fn space_of(there: &SourceBoard, copies: &Copies) -> Option<Space> {
    let dropped = there.ends.iter().filter(|end| end.is_dropped);
    Some(Space {
        versions: there.releases_are? == ReleasesAre::Versions,
        dropped: dropped.map(|end| end.id.clone()).collect(),
        same: { copies.differ.iter() }
            .filter(|one| one.same)
            .map(|one| one.id.clone())
            .collect(),
        ..Space::default()
    })
}

fn stand_of(board: &engine::Board) -> Result<&Stand, Error> {
    board.stand.as_ref().ok_or_else(Error::no_board)
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value, json};

    use super::*;

    /// Somebody else's change can come between two steps, so what belongs to one work item is in one where it fits into one.
    #[test]
    fn a_work_item_goes_in_one_step_where_it_fits_into_one() {
        let of = |item: &str, changes: usize, bytes: usize| {
            let file = |nth: usize| File {
                path: format!("items/{item}/{nth:09}-0.json"),
                bytes: vec![b'x'; bytes],
            };
            (1..=changes).map(file).collect::<Vec<_>>()
        };
        let parted = |files: Vec<File>| -> Vec<usize> { steps(files).iter().map(Vec::len).collect() };
        let small = [of("a", 200, 9), of("b", 200, 9), of("c", 200, 9)].concat();
        assert_eq!(parted(small), [400, 200]);
        let long = [of("a", 100, 9), of("b", MAX_BOARD_CHANGES + 1, 9), of("c", 2, 9)].concat();
        assert_eq!(parted(long), [100, MAX_BOARD_CHANGES, 3]);
        let half = MAX_CHANGE_BYTES / 4;
        assert_eq!(parted([of("a", 3, half), of("b", 2, half)].concat()), [3, 2]);
        assert!(parted(Vec::new()).is_empty());
    }

    fn changes() -> Vec<Change> {
        changes_of("files")
    }

    fn changes_of(which: &str) -> Vec<Change> {
        let files: Value = serde_json::from_str(include_str!("../../../../app/examples/files.json")).unwrap();
        let of = |file: &Value, name: &str| file[name].as_str().unwrap().to_owned();
        let files = files[which].as_array().unwrap().iter();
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
            label: "Kim Ortiz".into(),
            account: "a".into(),
            team_name: "ops".into(),
        }
    }

    /// The made-up boards of `brigade-connect` as the app is told of them: what the app and its stand-in are held to. After a
    /// change that is meant, `BRIGADE_WRITE_ANSWERS=1 cargo test -p brigade-server a_look` writes the example anew.
    #[test]
    fn a_look_is_as_the_apps_example_has_it() {
        // Some files and links hang on its cards: each is on the first that has none.
        let hung = |board: &str| {
            let mut board: Value = serde_json::from_str(board).unwrap();
            let link = |to: &Value| json!({"name": "", "url": to, "isUpload": false});
            let to = [17, 21].map(|at: usize| link(&board["cards"][at]["shortUrl"]));
            let file = |name: &str, bytes: u64, by: &str| json!({"name": name, "fileName": name, "bytes": bytes, "idMember": by, "isUpload": true, "previews": []});
            let kim = board["members"][1]["id"].as_str().unwrap().to_owned();
            let each = [
                vec![
                    file("quay-3.jpg", 210_000, &kim),
                    file("tides.csv", 15_000, &kim),
                    to[0].clone(),
                ],
                vec![file("drone-over-aurvik.mov", 31_000_000, &kim), to[1].clone()],
                vec![
                    file("boarding-pass.pdf", 240_000, &kim),
                    link(&json!("https://ferry.example/plan")),
                ],
                vec![file("notes.txt", 900, "ffffffffffffffffffffff77")],
            ];
            let open = |card: &&mut Value| card["closed"] != true && card["cardRole"].is_null();
            let cards = board["cards"].as_array_mut().unwrap().iter_mut().filter(open);
            for (nth, (card, mut all)) in cards.zip(each).enumerate() {
                for (at, one) in all.iter_mut().enumerate() {
                    one["id"] = json!(format!("6b40000{nth}00000000000000{at:02}"));
                    one["date"] = json!("2026-12-30T10:00:00.000Z");
                }
                card["badges"]["attachments"] = json!(all.len());
                card["attachments"] = json!(all);
            }
            board.to_string()
        };
        let of = |directory: &str, files: FilesThere| {
            let path = format!("../brigade-connect/testdata/boards/{directory}");
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
            let read = |kind: &str| std::fs::read_to_string(path.join(format!("1.{kind}.json"))).unwrap();
            let (mut board, actions) = (read("board"), read("actions"));
            if matches!(files, FilesThere::Come { .. }) {
                board = hung(&board);
            }
            use brigade_connect::trello::{Answered, read as read_trello};
            let answered = Answered {
                board: &board,
                actions: &[&actions],
                ..Answered::default()
            };
            read_trello(&[answered], "aaaaaaaaaaaaaaaaaaaaaa01").unwrap()
        };
        // The open boards of a workspace, which are read together.
        let workspace = {
            use brigade_connect::trello::{Answered, read as read_trello};
            let path = "../brigade-connect/testdata/boards/a-workspace";
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
            let read = |nth: u8, kind: &str| {
                std::fs::read_to_string(path.join(format!("{nth}.{kind}.json"))).unwrap()
            };
            let all = [1, 2, 3].map(|nth| (read(nth, "board"), read(nth, "actions")));
            let actions = all.each_ref().map(|(_, actions)| [actions.as_str()]);
            let answered = [0, 1, 2].map(|nth: usize| Answered {
                board: &all[nth].0,
                actions: &actions[nth],
                ..Answered::default()
            });
            read_trello(&answered, "aaaaaaaaaaaaaaaaaaaaaa01").unwrap()
        };
        let at = Moment::parse("2027-01-02T09:00:00Z").unwrap();
        let mut nth = 0_u8;
        let mut random = |out: &mut [u8]| {
            nth += 1;
            out.fill(nth);
        };
        let mut author = Author {
            member: "Kim Ortiz",
            person: "00000000000000c1",
            session: "",
            at,
            random: &mut random,
        };
        let mut fold = Fold::default();
        for (id, name) in [
            ("00000000000000c1", "Kim Ortiz"),
            ("00000000000000c3", "Dana Whitfield"),
            ("00000000000000c5", "Sam Okafor"),
            ("00000000000000c6", "Per Aas"),
        ] {
            let is = brigade_board::people::Person {
                name: name.to_owned(),
                ..Default::default()
            };
            let file = author.add_person(id, is).unwrap();
            fold.board.put([(file.path.as_str(), file.bytes.as_slice())]);
        }
        let mut busy = Fold {
            board: fold.board.clone(),
            ..Fold::default()
        };
        let lists = busy
            .board
            .lists
            .named(&["todo", "doing", "Review", "done"])
            .unwrap();
        let file = author.set_lists(&busy.board, &lists).unwrap();
        busy.board.put([(file.path.as_str(), file.bytes.as_slice())]);
        for number in 1..=8 {
            let fields = brigade_board::change::Fields {
                title: Some(format!("Ours, the {number}. of them")),
                list: Some("todo".to_owned()),
                ..Default::default()
            };
            let file = author.add_numbered(&busy.board, number, fields).unwrap();
            busy.board.put([(file.path.as_str(), file.bytes.as_slice())]);
        }
        let asked = engine::Board {
            reader: reader(),
            stand: None,
            unread: None,
            sentences: Vec::new(),
            gone: Vec::new(),
            connected: None,
            told: BTreeMap::new(),
            known: BTreeMap::new(),
            owns: (false, false),
        };
        let team = "7c1d1c1e-0b7f-4d0e-9a34-3f0a2f7f5a10";
        let come = FilesThere::Come {
            room: 4_500_000_000,
            most: 25_000_000,
        };
        let told_of =
            |fold: &Fold, source: &Source, said: &Value, files: FilesThere, there: Option<Value>| {
                let answers: Answers = serde_json::from_value(said.clone()).unwrap();
                let look = Looking::of(fold, &asked, &stand(1)).answer(
                    (team, "app-4f1c09aa"),
                    (source, &answers, at),
                    files,
                    there,
                );
                let mut look: Value = serde_json::from_str(&look.unwrap()).unwrap();
                look["board"]["version"] = json!("0.19.0");
                look["readings"] = json!(["5b0c7f1e9a3d42668f10c2b47d95ae31"]);
                look
            };
        let told = |fold: &Fold, directory: &str, said: &Value, files: FilesThere| {
            told_of(fold, &of(directory, files), said, files, None)
        };
        let space = |name: &str, rights: (bool, bool)| {
            let space = crate::jira::tests::of_files(name);
            let there = crate::jira::there(&space, "strait-ferries.example", rights);
            let source = Source {
                tool: brigade_connect::jira::JIRA,
                boards: vec![space],
            };
            // One of them where files come, and one on a server that keeps none.
            let files = if name == "versions" {
                come
            } else {
                FilesThere::None
            };
            told_of(&fold, &source, &json!({}), files, Some(there))
        };
        let example = |shows: &str, answers: Value, result: Value| {
            let mut asks = json!({"team_ref": team});
            if answers == json!({}) {
                asks["boards"] = json!([result["beside"]["boards"][0]["id"]]);
            } else {
                asks["readings"] = result["readings"].clone();
                asks["answers"] = answers;
            }
            json!({"shows": shows, "request": "look", "asks": asks,
                "answers": {"ok": true, "protocol_version": "1", "result": result}})
        };
        let none = json!({});
        let first = told(&fold, "ferry-app", &none, come);
        let jonas = first["beside"]["people"][3]["id"].clone();
        let ideas = first["beside"]["lists"][0]["id"].clone();
        let mut said = json!({"lists": {}, "people": {}});
        said["lists"][ideas.as_str().unwrap()] = json!({"to": "todo"});
        said["people"][jonas.as_str().unwrap()] = json!("00000000000000c6");
        let mut examples = vec![
            example(
                "A made-up board as an empty team would have it.",
                none.clone(),
                first,
            ),
            example(
                "The same for a team that has work.",
                none.clone(),
                told(&busy, "ferry-app", &none, FilesThere::Off),
            ),
            example(
                "The same once somebody said where a list goes and who somebody is.",
                said.clone(),
                told(&busy, "ferry-app", &said, FilesThere::Off),
            ),
            example(
                "A public board with thirty lists.",
                none.clone(),
                told(&fold, "thirty-lists", &none, FilesThere::None),
            ),
        ];
        let mut all = told_of(&fold, &workspace, &none, FilesThere::None, None);
        all["readings"] = json!([1, 2, 3].map(|nth| format!("5b0c7f1e9a3d42668f10c2b47d95ae4{nth}")));
        all["unread"] =
            json!([{"id": "6b2b4d800000000000100009", "name": "Everything since 2019", "why": "too_large"}]);
        all["only_reads"] = json!([all["beside"]["boards"][1]["id"]]);
        all["workspace"] = json!({"id": "cccccccccccccccccccccccc", "name": "Strait Ferries",
            "link": "https://trello.com/w/straitferries", "members": 6});
        let mut workspace = example(
            "A whole workspace: its boards together, one that was not read, and one that Brigade may only read.",
            none.clone(),
            all,
        );
        workspace["asks"] = json!({"team_ref": team, "workspace": "cccccccccccccccccccccccc"});
        let asks = examples[0]["asks"].clone();
        examples.push(
            json!({"shows": "Trello takes its time: it is to be asked for again.", "request": "look", "asks": asks,
                "answers": {"ok": true, "protocol_version": "1", "result": {"still_reading": {"cards": 1200}}}}),
        );
        let refused = brigade_core::envelope_error(&Error::not_on());
        examples.push(
            json!({"shows": "It is not on for the team, or this server has no account at Trello.", "request": "look",
            "asks": asks, "answers": refused}),
        );
        examples.push(workspace);
        for (shows, name, rights) in [
            (
                "A made-up space of Jira whose versions are releases.",
                "versions",
                (false, true),
            ),
            (
                "One whose epics are, on a Jira where everybody can change every space.",
                "epics",
                (true, false),
            ),
        ] {
            let mut one = example(shows, none.clone(), space(name, rights));
            one["asks"]["tool"] = json!("jira");
            examples.push(one);
        }
        let mut written = serde_json::to_string(&examples).unwrap();
        // A line for each work item, person and thing that does not come, so that a change of one is read as one.
        for one in [
            "{\"id\":",
            "{\"shows\":",
            "{\"why\":",
            "{\"board\":",
            "\"beside\":",
        ] {
            written = written.replace(one, &format!("\n{one}"));
        }
        written.push('\n');
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/examples/look.json");
        if std::env::var_os("BRIGADE_WRITE_ANSWERS").is_some() {
            std::fs::write(&path, &written).unwrap();
        }
        assert!(
            std::fs::read_to_string(&path).unwrap_or_default() == written,
            "app/examples/look.json has another answer"
        );
        // Nothing of it is on the board, and the look of nobody else's work has theirs in it.
        assert_eq!(busy.board.items().count(), 8);
        assert_eq!(
            examples[1]["answers"]["result"]["board"]["items"]
                .as_array()
                .unwrap()
                .len(),
            22
        );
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
        let whole = fold.whole("t", &reader(), "app", Beside::default()).unwrap();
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

    /// Anybody with a computer in the team can write a file of a person, and with the highest number it is the one that counts.
    #[test]
    fn no_file_makes_a_gateway_of_a_person_or_a_person_of_a_gateway() {
        let entry = brigade_core::people::id_of_gateway("t", Carries::Slack);
        let ended = brigade_core::people::id_of_gateway("t", Carries::Email);
        let file = |id: &str, person: Value| Change {
            path: format!("people/{id}/000000009-1800000000000-0000000a.json"),
            content: json!({"v": 1, "item": id, "seq": 9, "at": "2027-01-15T08:00:00Z", "person": person})
                .to_string(),
        };
        let gate = |kind: &str| json!({"kind": kind, "name": "Mine", "says": "x", "ended": true});
        let changes = [
            file(
                "00000000000000c1",
                json!({"name": "Kim Ortiz", "gateway": gate("slack")}),
            ),
            file(&entry, json!({"name": "Slack"})),
            file(&ended, json!({"name": "Email", "gateway": gate("email")})),
        ];
        let mut fold = Fold {
            team_ref: "t".into(),
            ..Fold::default()
        };
        fold.take(&stand(changes.len()), &changes).unwrap();
        let people = whole(&fold)["people"].clone();
        let gateway = |id: &str| {
            let mut everyone = people.as_array().unwrap().iter();
            everyone.find(|person| person["id"] == id).unwrap()["gateway"].clone()
        };
        assert_eq!(gateway("00000000000000c1"), Value::Null);
        assert_eq!(gateway(&entry)["name"], "Slack");
        assert_eq!(gateway(&entry).get("ended"), None);
        // Whether one has ended the server writes there, and so does whoever pushes: it takes a gateway from the list, and nobody's place.
        assert_eq!(gateway(&ended)["ended"], json!(true));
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
                    let Some(since) = fold
                        .since(from as u64, &reader(), "app", (None, Beside::default()))
                        .unwrap()
                    else {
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
        does_as(fold, &reader(), act_id, act)
    }

    fn does_as(fold: &mut Fold, reader: &Reader, act_id: &str, act: &Value) -> Result<Value, Error> {
        let act: Act = serde_json::from_value(act.clone()).unwrap();
        let answer = match fold.judge(&act, None, reader, act_id)? {
            Next::Answer(answer) => answer,
            Next::Put(_, change, made, before) => {
                let from = fold.position;
                let stand = stand(usize::try_from(from).unwrap() + 1);
                fold.take(&stand, &[change])?;
                fold.told(&made, true, from, before.as_deref())?
            }
        };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// An act that meets another change at every try is given up after the last one, and may be sent again. The log has
    /// one line of it, with the team, and with nothing of the person or of what they wrote.
    #[test]
    fn an_act_on_a_board_that_never_stands_still_is_to_be_sent_again() {
        let (engine, thread) = engine::never_still(reader);
        let act = (
            serde_json::from_value(json!({"do": "add", "title": "One"})).unwrap(),
            None,
        );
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
        let with = refused(refusal, Some(12), &[]);
        assert_eq!(
            (with.code, with.message.contains("Put 12 elsewhere")),
            (Code::Conflict, true)
        );
        assert!(
            refused(refusal, None, &[])
                .message
                .ends_with("Put this one elsewhere in the list.")
        );
    }

    #[test]
    fn a_list_with_open_work_that_would_go_is_named_with_how_much_it_holds() {
        let list = |name: &str| brigade_board::lists::List {
            key: name.to_lowercase(),
            name: name.to_owned(),
            hidden: false,
        };
        let refusal = Refusal {
            reason: Reason::ListNotEmpty,
            field: "lists",
        };
        let lists = [list("Review"), list("Doing"), list("Parked")];
        let held = |at: usize, open, roadmap| Dropped {
            list: &lists[at],
            open,
            roadmap,
        };
        let said = refused(refusal, None, &[held(0, 1, 0), held(1, 3, 1), held(2, 0, 2)]);
        assert_eq!(said.code, Code::Conflict);
        assert_eq!(
            said.message,
            "Review holds 1 work item, Doing holds 3 work items and 1 roadmap item, \
             Parked holds 2 roadmap items, so nothing was taken off the board. \
             The page of the lists asks first, and then takes such a list off."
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
                for of in ["notes", "given"] {
                    for all in item
                        .get_mut(of)
                        .and_then(Value::as_object_mut)
                        .into_iter()
                        .flat_map(|of| of.values_mut())
                    {
                        for one in all.as_array_mut().unwrap() {
                            let one = one.as_object_mut().unwrap();
                            one.remove("version");
                            one.remove("at");
                        }
                    }
                }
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

    /// And so are those about projects, on the same board with two of them, those about decisions, on that one with some, and those
    /// about the notes of releases, on that one with two.
    #[test]
    fn the_projects_of_the_apps_examples_are_answered_as_they_say() {
        const FILES: &str = include_str!("../../../../app/examples/files.json");
        /// What is the clock's and the randomness's: a time after those of the files, and an id that is in none of them.
        fn plain(value: &mut Value) {
            match value {
                Value::Array(all) => all.iter_mut().for_each(plain),
                Value::Object(all) => all.values_mut().for_each(plain),
                Value::String(text) => {
                    let is_new =
                        |id: &str| id.bytes().all(|byte| byte.is_ascii_hexdigit()) && !FILES.contains(id);
                    // A place ends in the id.
                    let from = text.len().saturating_sub(16);
                    if text.ends_with('Z') && text.get(10..11) == Some("T") && text.as_str() > "2026-12-08" {
                        *text = "now".to_owned();
                    } else if text.len() == 8 && is_new(text) {
                        *text = "new".to_owned();
                    } else if text.len() >= 16 && text.get(from..).is_some_and(is_new) {
                        text.truncate(from);
                        text.push_str("new");
                    }
                }
                _ => {}
            }
        }
        let files: Value = serde_json::from_str(FILES).unwrap();
        let mut changes = changes();
        changes.truncate(usize::try_from(files["board"].as_u64().unwrap()).unwrap());
        changes.extend(changes_of("projects"));
        let of_projects = changes.len();
        changes.extend(changes_of("decisions"));
        let read = |examples: &str| serde_json::from_str::<Vec<Value>>(examples).unwrap();
        let projects = read(include_str!("../../../../app/examples/project.json"));
        let decisions = read(include_str!("../../../../app/examples/decision.json"));
        let mut written = read(include_str!("../../../../app/examples/written.json"));
        // The other is refused before there is a fold.
        written.truncate(1);
        let of_decisions = changes.len();
        changes.extend(changes_of("releases"));
        let releases = read(include_str!("../../../../app/examples/release.json"));
        let all = [
            (of_projects, written),
            (of_projects, projects),
            (of_decisions, decisions),
            (changes.len(), releases),
        ];
        for (end, example) in all
            .into_iter()
            .flat_map(|(end, all)| all.into_iter().map(move |one| (end, one)))
        {
            let mut fold = folded(&changes, &[end]);
            let asks = &example["asks"];
            let read =
                |answer: Result<String, Error>| answer.map(|text| serde_json::from_str(&text).unwrap());
            let answer = match example["request"].as_str().unwrap() {
                "item" => read(fold.item(asks["id"].as_str().unwrap())),
                "project" => read(fold.project(asks["id"].as_str().unwrap())),
                "requirement" => read(fold.requirement(asks["id"].as_str().unwrap())),
                "release" => read(fold.release(asks["id"].as_str().unwrap())),
                "search" => read(fold.found(asks["query"].as_str().unwrap())),
                "texts" => {
                    let said = |name: &str| asks[name].as_str();
                    read(fold.texts(said("in").unwrap(), said("field").unwrap(), said("before")))
                }
                "written" => {
                    let at = |name: &str| Moment::parse(asks[name].as_str().unwrap()).unwrap();
                    read(fold.written(at("from"), at("until")))
                }
                "project-since" => {
                    read(fold.changed(asks["id"].as_str().unwrap(), asks["since"].as_str().unwrap()))
                }
                _ => does(&mut fold, "a", &asks["act"]),
            };
            let (mut answer, name) = match answer {
                Ok(answer) => (answer, "result"),
                Err(refused) => (brigade_core::envelope_error(&refused)["error"].take(), "error"),
            };
            let mut wanted = example["answers"][name].clone();
            plain(&mut answer);
            plain(&mut wanted);
            assert_eq!(answer, wanted, "{}", example["shows"]);
        }
    }

    /// A session that died writes nothing: whoever waits hears that it is gone when its lease is over, and not at the end of
    /// the wait. One that asks for no sentences waits on.
    /// Somebody who asks and hangs up again and again gets no more done at once than anybody.
    #[tokio::test]
    async fn work_keeps_its_place_when_whoever_asked_hangs_up() {
        let folds = Folds::new("app");
        let (begins, began) = std::sync::mpsc::channel();
        let (ends, end) = std::sync::mpsc::channel::<()>();
        {
            let mut asked = Box::pin(folds.at_once(move || {
                begins.send(()).unwrap();
                end.recv().unwrap();
            }));
            // Asked once, and then let go of.
            assert!(
                std::future::poll_fn(|with| std::task::Poll::Ready(asked.as_mut().poll(with).is_pending()))
                    .await
            );
        }
        began.recv().unwrap();
        assert_eq!(folds.at_once.available_permits(), AT_ONCE - 1);
        ends.send(()).unwrap();
        let all = folds.at_once.acquire_many(u32::try_from(AT_ONCE).unwrap()).await;
        assert!(all.is_ok());
    }

    #[tokio::test]
    async fn a_sentence_goes_with_the_lease_of_its_session() {
        // Before the lease begins, so that what is made ready meanwhile counts as well.
        let began = Instant::now();
        let said = Sentence {
            person_id: None,
            label: "dana".into(),
            text: "3: on it.".into(),
            at: None,
            until: now().plus_seconds(1),
        };
        let name = name_of(Beside {
            sentences: std::slice::from_ref(&said),
            gone: &[],
        });
        let engine = engine::that_says(reader, said);
        let (_stop, mut stopping) = tokio::sync::watch::channel(false);
        let folds = Folds::new("app");
        let mut moved = async |heard: Option<&str>, wait| {
            let wait = Duration::from_secs(wait);
            folds
                .moved(&engine, None, ("t", "c", heard), wait, &mut stopping)
                .await
                .unwrap();
            began.elapsed()
        };
        // Where the end of the lease woke nobody, this would take the twenty seconds.
        let took = moved(Some(&name), 20).await;
        assert!((1..19).contains(&took.as_secs()), "{took:?}");
        let took = moved(None, 5).await;
        assert!(took >= Duration::from_secs(5), "{took:?}");
    }

    /// An act is done once, whatever came after it, and only where its own person did it.
    #[test]
    fn an_act_that_is_sent_again_finds_its_change() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let comment = json!({"do": "comment", "id": "00000000000000b1", "text": "Seen."});
        let close = json!({"do": "state", "id": "00000000000000b1", "is": "done"});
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
            (&again["changed"], &again["item"]["state"]),
            (&json!(true), &json!("done"))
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
        does(
            &mut fold,
            "6",
            &json!({"do": "state", "id": "00000000000000b1", "is": "open"}),
        )
        .unwrap();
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
            json!({"do": "lists", "was": ["later", "todo", "doing", "done"], "lists": ["todo", "doing"], "drop": ["later", "done"]}),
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
            let since = fold.since(from, &reader(), "app", (None, Beside::default())).unwrap().unwrap();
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

    /// A project's page says of a release that it has notes, and never what they say, which is asked for one release at a
    /// time. Whoever has the page open reads it again when they change.
    #[test]
    fn the_notes_of_a_release_are_asked_for_alone() {
        let (project, release, bare) = ("00000000000000d7", "00000000000000f7", "00000000000000f8");
        let mut nth = 0;
        let mut change = |place: &str, says: Value| {
            nth += 1;
            let id = place.split('/').nth(1).unwrap();
            let mut says = says;
            says["v"] = json!(1);
            says["seq"] = json!(nth);
            says["item"] = json!(id);
            says["at"] = json!(format!("2026-12-27T10:00:{nth:02}Z"));
            Change {
                path: format!(
                    "{place}/{nth:09}-{}-{nth:08x}.json",
                    1_798_365_600_000_i64 + nth * 1000
                ),
                content: says.to_string(),
            }
        };
        let of = format!("releases/{release}");
        let changes = [
            change(
                &format!("projects/{project}"),
                json!({"project": {"name": "Lantern"}}),
            ),
            change(
                &of,
                json!({"release": {"project": project, "name": "1.0", "published": "2026-12-27"}}),
            ),
            change(
                &format!("releases/{bare}"),
                json!({"release": {"project": project, "name": "1.1"}}),
            ),
            change(&of, json!({"release": {"notes": "Nobody has to act."}})),
        ];
        let mut fold = folded(&changes, &[3]);
        let page = |fold: &Fold| fold.project(project).unwrap();
        let read = |answer: String| serde_json::from_str::<Value>(&answer).unwrap();
        let at = |fold: &Fold| whole(fold)["projects"][0]["changed"].clone();
        assert!(!page(&fold).contains("notes"), "none has any");
        let before = at(&fold);
        fold.take(&stand(4), &changes[3..]).unwrap();
        let rows = read(page(&fold))["project"]["releases"].clone();
        assert_eq!(
            (&rows[0]["has_notes"], rows[1].get("has_notes")),
            (&json!(true), None)
        );
        assert!(!page(&fold).contains("Nobody has to act"));
        assert_ne!(at(&fold), before, "an open page is read again");
        assert_eq!(
            read(fold.release(release).unwrap()),
            json!({"position": 4, "release": {"id": release, "notes": {"text": "Nobody has to act.", "version": "00000004"}}})
        );
        assert_eq!(read(fold.release(bare).unwrap())["release"]["notes"]["text"], "");
        // One rewrites them and another removes them, neither having seen the other's: what was written is there to read.
        let mut both = changes.to_vec();
        for (text, version) in [("Dana's.", "0000000a"), ("", "0000000b")] {
            let mut says = json!({"release": {"notes": text, "over": {"notes": ["00000004"]}}});
            says["v"] = json!(1);
            says["seq"] = json!(5);
            says["item"] = json!(release);
            says["at"] = json!("2026-12-27T10:00:30Z");
            both.push(Change {
                path: format!("{of}/000000005-1798365630000-{version}.json"),
                content: says.to_string(),
            });
        }
        let fold = folded(&both, &[both.len()]);
        let page = read(page(&fold));
        assert_eq!(page["project"]["releases"][0]["has_notes"], true);
        let notes = read(fold.release(release).unwrap())["release"]["notes"].clone();
        assert_eq!(
            (&notes["text"], &notes["beside"][0]["text"]),
            (&json!(""), &json!("Dana's."))
        );
        assert!(fold.release(project).is_err());
    }

    /// Each act on a project is told to whoever follows the board, and its page has what was done; a board where nobody
    /// ever made one says nothing of projects.
    #[test]
    fn a_project_is_made_and_its_page_is_read() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let mut had = whole(&fold);
        assert_eq!(had.get("projects"), None);
        let made = does(&mut fold, "p", &json!({"do": "add-project", "name": "Lantern"})).unwrap();
        let id = made["project"].as_str().unwrap().to_owned();
        assert_eq!(made["projects"][0]["id"], id);
        let add =
            json!({"do": "add-requirement", "project": id, "title": "A note is everywhere", "text": "Soon."});
        let one = does(&mut fold, "r", &add).unwrap();
        let of = one["requirement"]["id"].as_str().unwrap().to_owned();
        assert_eq!(
            (
                &one["requirement"]["label"],
                &one["project"],
                &one["projects"][0]["unsaid"]
            ),
            (&json!("R1"), &json!(id), &json!(1))
        );
        // Sent again it is the same one.
        assert_eq!(
            does(&mut fold, "r", &add).unwrap()["requirement"],
            one["requirement"]
        );
        let (goal, under) = ("00000000000000a1", "00000000000000b1");
        for act in [
            json!({"do": "in-project", "id": goal, "project": id}),
            json!({"do": "serves", "id": goal, "add": [of]}),
            json!({"do": "breaks", "id": under, "add": [of]}),
            json!({"do": "comment-requirement", "id": of, "text": "Seen."}),
            json!({"do": "rename-project", "id": id, "name": "Lamp"}),
        ] {
            assert_eq!(
                does(&mut fold, &act.to_string(), &act).unwrap()["changed"],
                true,
                "{act}"
            );
        }
        let page = fold.project(&id).unwrap();
        let page = &serde_json::from_str::<Value>(&page).unwrap()["project"];
        let row = &page["requirements"][0];
        assert_eq!((&page["name"], &page["releases"]), (&json!("Lamp"), &json!([])));
        assert_eq!(
            (&row["reads"], &row["comments"], &row["text"]["text"]),
            (&json!("unsaid"), &json!(1), &json!("Soon."))
        );
        assert_eq!(
            (&row["served_by"][0]["id"], &row["broken_by"][0]["id"]),
            (&json!(goal), &json!(under))
        );
        let alone: Value = serde_json::from_str(&fold.requirement(&of).unwrap()).unwrap();
        assert_eq!(alone["requirement"]["comments"][0]["text"], "Seen.");
        let row = &fold.rows[under].text;
        assert!(row.contains(&format!("\"in_project\":\"{id}\"")), "{row}");
        // What changed for the project, the latest first, with the work it is about, and what became of the project itself.
        let changed = |fold: &Fold, since: &str| {
            fold.changed(&id, since)
                .map(|said| serde_json::from_str::<Value>(&said).unwrap())
        };
        let since = changed(&fold, "2026-01-01").unwrap();
        let what: Vec<(Value, Value, Value)> = since["changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| {
                let [what, is, requirement] = ["what", "is", "requirement"].map(|key| one[key].clone());
                (what, is, requirement)
            })
            .collect();
        assert_eq!(
            what,
            [
                (json!("project"), json!("renamed"), Value::Null),
                (json!("commented"), Value::Null, json!(of)),
                (json!("broken"), Value::Null, json!(of)),
                (json!("demanded"), json!("new"), json!(of)),
                (json!("project"), json!("new"), Value::Null),
            ]
        );
        assert_eq!(
            (&since["changed"][2]["item"]["id"], &since["more"]),
            (&json!(under), &Value::Null)
        );
        // The work that was finished stands beside it, with the roadmap item it is under and whoever finished it.
        let finished = |fold: &Fold, since: &str| {
            let said = changed(fold, since).unwrap();
            assert_eq!(said["finished_more"], Value::Null);
            let all = said["finished"].as_array().unwrap();
            all.iter().find(|one| one["item"]["id"] == under).cloned()
        };
        assert_eq!(finished(&fold, "2026-01-01"), None);
        let drop = json!({"do": "state", "id": under, "is": "dropped"});
        does(&mut fold, "drop", &drop).unwrap();
        let one = finished(&fold, "2026-01-01").unwrap();
        assert_eq!(
            (&one["item"]["stands"], &one["under"]["id"]),
            (&json!("dropped"), &json!(goal))
        );
        assert!(one["by"].is_string() && one["at"].is_string(), "{one}");
        assert_eq!(finished(&fold, "2099-01-01"), None);
        // What was taken up again is told no more.
        let open = json!({"do": "state", "id": under, "is": "open"});
        does(&mut fold, "open", &open).unwrap();
        assert_eq!(finished(&fold, "2026-01-01"), None);
        assert_eq!(changed(&fold, "2099-01-01").unwrap()["changed"], json!([]));
        assert!(
            changed(&fold, "yesterday").is_err() && fold.changed("00000000000000ff", "2026-01-01").is_err()
        );
        // An open page is read again after what it shows, and after nothing else.
        let read = |fold: &Fold| fold.parts[5].as_ref().unwrap().text.clone();
        for (act, told) in [
            (
                json!({"do": "edit-requirement", "id": of, "title": {"was": "A note is everywhere", "is": "x"}}),
                true,
            ),
            (json!({"do": "comment", "id": under, "text": "Seen."}), true),
            (
                json!({"do": "comment", "id": "00000000000000b4", "text": "Seen."}),
                false,
            ),
            (json!({"do": "state", "id": goal, "is": "later"}), true),
        ] {
            let had = read(&fold);
            does(&mut fold, &format!("page {act}"), &act).unwrap();
            assert_eq!(read(&fold) != had, told, "{act}");
        }
        does(
            &mut fold,
            "d",
            &json!({"do": "drop-project", "id": id, "dropped": true}),
        )
        .unwrap();
        let since = fold
            .since(changes.len() as u64, &reader(), "app", (None, Beside::default()))
            .unwrap()
            .unwrap();
        had = gone_on(had, serde_json::from_str(&since).unwrap());
        let mut now = whole(&fold);
        assert_eq!(now["projects"], json!([]));
        for board in [&mut had, &mut now] {
            let items = board["items"].as_array_mut().unwrap();
            items.sort_by_key(|item| item["id"].as_str().map(str::to_owned));
        }
        assert_eq!(had, now);
        for refused in [
            fold.project("00000000000000ff"),
            fold.requirement("00000000000000ff"),
        ] {
            assert_eq!(refused.unwrap_err().code, Code::NotFound);
        }
    }

    /// What somebody says of a requirement is on its page and counted, an act that puts it in doubt asks at once, and an
    /// answer ends that.
    #[test]
    fn a_requirement_is_marked_and_asked_of_again() {
        let mut fold = folded(&changes(), &[changes().len()]);
        let made = does(&mut fold, "p", &json!({"do": "add-project", "name": "Lantern"})).unwrap();
        let id = made["project"].as_str().unwrap().to_owned();
        let add = |fold: &mut Fold, title: &str| {
            let act = json!({"do": "add-requirement", "project": id, "title": title});
            does(fold, title, &act).unwrap()["requirement"]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let (one, two) = (add(&mut fold, "One"), add(&mut fold, "Two"));
        let (goal, under, other) = ("00000000000000a1", "00000000000000b1", "00000000000000b4");
        let act = |fold: &mut Fold, act: Value| does(fold, &act.to_string(), &act).unwrap();
        act(&mut fold, json!({"do": "serves", "id": goal, "add": [one]}));
        act(&mut fold, json!({"do": "serves", "id": other, "add": [two]}));
        let counts = |answer: &Value, names: [&str; 3]| {
            names.map(|name| answer["projects"][0][name].as_u64().unwrap())
        };
        let said = act(
            &mut fold,
            json!({"do": "mark-requirement", "id": one, "is": "in_part", "does": "a", "does_not": "b", "since": {"before": true}}),
        );
        assert_eq!(counts(&said, ["in_part", "unsaid", "in_doubt"]), [1, 1, 0]);
        assert_eq!(said.get("to_say"), None);
        let row = &said["requirement"];
        assert_eq!(
            (
                &row["reads"],
                &row["mark"]["does_not"],
                &row["mark"]["since"],
                row.get("doubt")
            ),
            (&json!("in_part"), &json!("b"), &json!({"before": true}), None)
        );
        // A work item under the roadmap item that serves it: the page is told too, though the item serves nothing itself.
        let dropped = act(&mut fold, json!({"do": "state", "id": under, "is": "dropped"}));
        assert_eq!(counts(&dropped, ["in_part", "unsaid", "in_doubt"]), [1, 1, 1]);
        let asked = &dropped["to_say"][0];
        assert_eq!(
            (
                &asked["requirement"]["id"],
                &asked["after"][0]["cause"],
                &asked["after"][0]["item"]["id"]
            ),
            (&json!(one), &json!("dropped"), &json!(under))
        );
        assert_eq!(asked["requirement"]["doubt"]["after"], asked["after"]);
        let read = |fold: &Fold| fold.parts[5].as_ref().unwrap().text.clone();
        let had = read(&fold);
        act(&mut fold, json!({"do": "comment", "id": under, "text": "Why."}));
        assert_ne!(read(&fold), had);
        // Work that is done for what nobody has marked asks too, and once.
        let done = act(&mut fold, json!({"do": "state", "id": other, "is": "done"}));
        assert_eq!(done["to_say"].as_array().unwrap().len(), 1);
        assert_eq!(
            (
                &done["to_say"][0]["requirement"]["id"],
                &done["to_say"][0]["done"][0]["id"]
            ),
            (&json!(two), &json!(other))
        );
        let same = act(&mut fold, json!({"do": "same-requirement", "id": one}));
        assert_eq!(
            (
                counts(&same, ["in_part", "unsaid", "in_doubt"]),
                same.get("to_say"),
                &same["answered"][0]["item"]["id"],
                &same["answered"][0]["cause"]
            ),
            ([1, 1, 0], None, &json!(under), &json!("dropped"))
        );
        // An answer that was given in error is taken back by the version that the act gave, and the question is there again.
        let asked = |answer: &Value| answer["to_say"][0]["after"][0]["item"]["id"].clone();
        assert_eq!(same["said"], same["requirement"]["same"]["version"]);
        let take = json!({"do": "take-back-mark", "id": one, "version": same["said"]});
        let back = act(&mut fold, take.clone());
        assert_eq!((asked(&back), back.get("answered")), (json!(under), None));
        assert_eq!((back.get("said"), back.get("gone_with")), (None, None));
        let again = json!({"do": "same-requirement", "id": one});
        let same = does(&mut fold, "again", &again).unwrap();
        assert_ne!(same["said"], take["version"]);
        // With a mark goes what was still so of it, and the answer names each one with whose it was.
        let mark = &same["requirement"]["mark"]["version"];
        let back = act(
            &mut fold,
            json!({"do": "take-back-mark", "id": one, "version": mark}),
        );
        let gone = back["gone_with"].as_array().unwrap();
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0]["version"], same["said"]);
        assert_eq!(gone[0]["by"], same["requirement"]["same"]["by"]);
        assert_eq!(counts(&back, ["in_part", "unsaid", "in_doubt"]), [0, 2, 0]);
        // What takes its place is another requirement, and changes how this one reads once it holds.
        let anew = act(
            &mut fold,
            json!({"do": "edit-requirement", "id": one, "title": {"was": "One", "is": "More"}, "demand": true}),
        );
        let new = anew["requirement"]["id"].as_str().unwrap();
        assert_eq!(
            (&anew["requirement"]["replaces"], &anew["project"]),
            (&json!(one), &json!(id))
        );
        act(
            &mut fold,
            json!({"do": "mark-requirement", "id": new, "is": "holds"}),
        );
        let page: Value = serde_json::from_str(&fold.project(&id).unwrap()).unwrap();
        let rows = page["project"]["requirements"].as_array().unwrap();
        let reads: Vec<&Value> = rows.iter().map(|row| &row["reads"]).collect();
        assert_eq!(reads, ["replaced", "holds", "unsaid"]);
        assert_eq!(rows[0]["replaced_by"], json!([new]));
    }

    /// What goes out in a release is off the lists once that is out, on its project's page and in the board's rows, and what
    /// waited for it or was said ahead of it is told.
    #[test]
    fn a_release_comes_out_with_what_is_done() {
        let mut fold = folded(&changes(), &[changes().len()]);
        let mut key = 0;
        let mut act = |fold: &mut Fold, act: Value| {
            key += 1;
            does(fold, &format!("k{key}"), &act)
        };
        let project =
            act(&mut fold, json!({"do": "add-project", "name": "Lantern"})).unwrap()["project"].clone();
        let add = json!({"do": "add-release", "project": project, "name": "1.0"});
        let added = act(&mut fold, add.clone()).unwrap();
        let release = added["release"]["id"].clone();
        assert_eq!(
            added["projects"][0]["releases"],
            json!([{"id": release, "name": "1.0"}])
        );
        assert_eq!(
            act(&mut fold, add).unwrap_err().message,
            "Another release of that line has this name already."
        );
        let work = act(&mut fold, json!({"do": "add", "title": "Sync"})).unwrap()["item"]["id"].clone();
        let named = act(&mut fold, json!({"do": "releases", "id": work, "add": [release]})).unwrap();
        assert_eq!(named["item"]["releases"], json!([release]));
        let publish = json!({"do": "publish-release", "id": release});
        assert_eq!(
            act(&mut fold, publish.clone()).unwrap_err().message,
            "Work that is to go out in it is not done. Put each such work item in another release, or in none, and then do it again."
        );
        act(&mut fold, json!({"do": "state", "id": work, "is": "done"})).unwrap();
        let before = fold.position;
        let out = act(&mut fold, publish).unwrap();
        assert_eq!(out["release"]["carried"][0]["id"], work);
        assert!(out["release"].get("planned").is_none());
        // The item's own row reads differently, though nobody changed the item.
        let row = &fold.rows[work.as_str().unwrap()];
        assert!(
            row.at > before && row.text.contains("\"shipped\":true"),
            "{}",
            row.text
        );
        let whole: Value = serde_json::from_str(&fold.item(work.as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(
            whole["item"]["in_releases"],
            json!({release.as_str().unwrap(): "carried"})
        );
        let page: Value = serde_json::from_str(&fold.project(project.as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(
            page["project"]["releases"][0]["carried"][0]["number"],
            whole["item"]["number"]
        );
        // Opened again, it is on the lists and no longer what that release carried.
        act(&mut fold, json!({"do": "state", "id": work, "is": "open"})).unwrap();
        let page: Value = serde_json::from_str(&fold.project(project.as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(page["project"]["releases"][0]["again"][0]["id"], work);
    }

    /// Whoever asked in the app is told of the answer that somebody else gave, wherever the question stood, for as long as
    /// that answer stands. Their own answer is none, and of many the last ones are told.
    #[test]
    fn whoever_asked_in_the_app_is_told_of_the_answer() {
        let mut fold = folded(&changes(), &[changes().len()]);
        assert!(!whole(&fold).contains_key("replies"));
        let lee = Reader {
            person_id: "00000000000000c2".into(),
            label: "Lee".into(),
            ..reader()
        };
        let nth = std::cell::Cell::new(0);
        let act = |fold: &mut Fold, who: &Reader, act: Value| {
            nth.set(nth.get() + 1);
            does_as(fold, who, &format!("act {}", nth.get()), &act).unwrap()
        };
        let asks = |fold: &mut Fold, on: &str| {
            let of = json!({"person_id": "00000000000000c2"});
            let options = json!([{"text": "Teal", "recommended": true}, {"text": "Red"}]);
            let ask = json!({"do": "add-decision", "in": on, "question": "Which colour?", "of": of, "options": options});
            act(fold, &reader(), ask)["decision"].clone()
        };
        let on = "items/00000000000000b1";
        let asked = asks(&mut fold, on);
        assert!(!whole(&fold).contains_key("replies"));
        let options = json!([{"text": "Red", "chosen": true}]);
        let answer = json!({"do": "answer-decision", "in": on, "version": asked, "options": options, "why": "It is seen."});
        let answered = act(&mut fold, &lee, answer);
        let told = &answered["replies"];
        assert_eq!(told.as_array().map(Vec::len), Some(1));
        assert_eq!(
            (
                &told[0]["in"],
                &told[0]["to"],
                &told[0]["words"],
                &told[0]["by_id"]
            ),
            (
                &json!(on),
                &json!("00000000000000c1"),
                &json!("Red"),
                &json!("00000000000000c2")
            )
        );
        assert_eq!(told[0]["version"], answered["decision"]);
        let back = json!({"do": "take-back-decision", "in": on, "version": answered["decision"]});
        assert_eq!(act(&mut fold, &lee, back)["replies"], json!([]));
        // A decision that takes the place of the question settles it too. What a session decides is no word of its person's,
        // and a long one is cut.
        let place = json!([{"in": on, "version": asked}]);
        let decides = json!({"do": "add-decision", "in": on, "question": "Which colour then?", "answer": format!("Green. {}", "x".repeat(300)), "replaces": place});
        let decided = act(&mut fold, &lee, decides);
        let told = &decided["replies"][0];
        assert_eq!(
            (&told["version"], &told["by_id"]),
            (&decided["decision"], &json!("00000000000000c2"))
        );
        assert_eq!(
            told["words"].as_str().map(|words| words.chars().count()),
            Some(201)
        );
        assert!(told.get("by_session").is_none());
        let back = json!({"do": "take-back-decision", "in": on, "version": decided["decision"]});
        assert_eq!(act(&mut fold, &lee, back)["replies"], json!([]));
        // Their own answer is no news to them.
        let own = json!({"do": "answer-decision", "in": on, "version": asked, "answer": "Teal."});
        act(&mut fold, &reader(), own);
        assert_eq!(whole(&fold)["replies"], json!([]));
        let mut last = Value::Null;
        for _ in 0..52 {
            let asked = asks(&mut fold, on);
            let answer = json!({"do": "answer-decision", "in": on, "version": asked, "answer": "Teal."});
            last = act(&mut fold, &lee, answer)["decision"].clone();
        }
        let told = whole(&fold)["replies"].clone();
        assert_eq!(
            (told.as_array().map(Vec::len), &told[0]["version"]),
            (Some(50), &last)
        );
    }

    /// The page has a question from the answer to the act that asked it on, and a decision that takes the place of one
    /// elsewhere brings that one's work item along.
    #[test]
    fn a_question_is_asked_and_answered_and_a_decision_replaced_from_elsewhere() {
        let mut fold = folded(&changes(), &[changes().len()]);
        assert!(!whole(&fold).contains_key("asked"));
        let act = |fold: &mut Fold, act: Value| does(fold, &act.to_string(), &act).unwrap();
        let (one, other) = ("items/00000000000000b1", "items/00000000000000b4");
        let me = json!({"person_id": "00000000000000c1"});
        let asked = act(
            &mut fold,
            json!({"do": "add-decision", "in": one, "question": "Which colour?", "of": me}),
        );
        let version = asked["decision"].as_str().unwrap().to_owned();
        assert_eq!(asked["asked"][0]["version"], version);
        assert_eq!(asked["item"]["waits_on"][0]["question"], version);
        let answered = act(
            &mut fold,
            json!({"do": "answer-decision", "in": one, "version": version, "answer": "Teal."}),
        );
        assert_eq!(
            (&answered["asked"], answered["item"].get("waits_on")),
            (&json!([]), None)
        );
        let made = act(
            &mut fold,
            json!({"do": "add-decision", "in": one, "question": "How soon?", "answer": "Now."}),
        );
        let from = fold.position;
        let named = json!([{"in": one, "version": made["decision"]}]);
        act(
            &mut fold,
            json!({"do": "add-decision", "in": other, "question": "How soon?", "answer": "Later.", "replaces": named}),
        );
        let since: Value = serde_json::from_str(
            &fold
                .since(from, &reader(), "app", (None, Beside::default()))
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let ids: Vec<&str> = since["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["00000000000000b1", "00000000000000b4"]);
        let item: Value = serde_json::from_str(&fold.item("00000000000000b1").unwrap()).unwrap();
        let comments = item["item"]["comments"].as_array().unwrap();
        assert_eq!(comments.last().unwrap()["decision"]["reads"], "replaced");
    }

    /// A question that a decision elsewhere settles goes along when a third place has what takes that one's place.
    #[test]
    fn a_question_goes_along_with_what_settles_it_over_three_places() {
        let mut fold = folded(&changes(), &[changes().len()]);
        let places = ["b1", "b4", "b2"].map(|id| format!("items/00000000000000{id}"));
        let ask = json!({"do": "add-decision", "in": places[0], "question": "Which colour?"});
        let mut last = does(&mut fold, "ask", &ask).unwrap()["decision"].clone();
        let mut from = fold.position;
        for (at, on) in places.iter().enumerate().skip(1) {
            from = fold.position;
            let named = json!([{"in": places[at - 1], "version": last}]);
            let act = json!({"do": "add-decision", "in": on, "question": "Which colour?", "answer": on, "replaces": named});
            last = does(&mut fold, on, &act).unwrap()["decision"].clone();
        }
        let since: Value = serde_json::from_str(
            &fold
                .since(from, &reader(), "app", (None, Beside::default()))
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let items = since["items"].as_array().unwrap();
        assert!(
            items.iter().any(|item| item["id"] == "00000000000000b1"),
            "{since}"
        );
        let item: Value = serde_json::from_str(&fold.item("00000000000000b1").unwrap()).unwrap();
        let comments = item["item"]["comments"].as_array().unwrap();
        assert_eq!(
            comments.last().unwrap()["decision"]["settled"][0]["version"],
            last
        );
    }

    /// A project's page has a line of a decision that a requirement of it follows from, wherever that stands: so what becomes
    /// of it there is news of the project, and so is what is decided on work that serves no requirement.
    #[test]
    fn a_page_is_read_again_when_a_decision_that_it_names_or_tells_of_changes() {
        let mut fold = folded(&changes(), &[changes().len()]);
        let made = does(&mut fold, "p", &json!({"do": "add-project", "name": "Lantern"})).unwrap();
        let id = made["project"].as_str().unwrap().to_owned();
        let act = |fold: &mut Fold, act: Value| does(fold, &act.to_string(), &act).unwrap();
        // Work that has nothing to do with the project.
        let far = "items/00000000000000b1";
        let ruled = act(
            &mut fold,
            json!({"do": "add-decision", "in": far, "question": "Who may book?", "answer": "Anybody."}),
        );
        let version = ruled["decision"].as_str().unwrap().to_owned();
        let change = Change {
            path: "requirements/00000000000000e9/000000001-1767243600000-000000e9.json".into(),
            content: json!({"v": 1, "item": "00000000000000e9", "seq": 1, "at": "2026-01-01T05:00:00Z", "by": "kim",
                "requirement": {"project": id, "label": "R1", "title": "Anybody books"}, "decided": {"in": far, "version": version}})
            .to_string(),
        };
        let next = stand(usize::try_from(fold.position).unwrap() + 1);
        fold.take(&next, &[change]).unwrap();
        let line = |fold: &Fold| -> Value {
            let page: Value = serde_json::from_str(&fold.project(&id).unwrap()).unwrap();
            page["project"]["requirements"][0]["decisions"][0].clone()
        };
        assert_eq!(
            (&line(&fold)["answer"], &line(&fold)["reads"]),
            (&json!("Anybody."), &json!("stands"))
        );
        // Another takes its place, on a third work item.
        let named = json!([{"in": far, "version": version}]);
        let other = act(
            &mut fold,
            json!({"do": "add-decision", "in": "items/00000000000000b4", "question": "Who may book?", "answer": "Members.", "replaces": named}),
        );
        assert_eq!(fold.pages[&id], fold.position);
        assert_eq!(line(&fold)["reads"], "replaced");
        act(
            &mut fold,
            json!({"do": "take-back-decision", "in": "items/00000000000000b4", "version": other["decision"]}),
        );
        assert_eq!(
            (fold.pages[&id], &line(&fold)["reads"]),
            (fold.position, &json!("stands"))
        );
        act(
            &mut fold,
            json!({"do": "take-back-decision", "in": far, "version": version}),
        );
        assert_eq!(
            (fold.pages[&id], &line(&fold)["reads"]),
            (fold.position, &json!("taken_back"))
        );
        // Two that are not alike take the place of one, each from where the other was not known: the first reads as apart
        // then, though nothing there names it.
        let put = |fold: &mut Fold, id: &str, dir: &str, n: u32, more: Value| {
            let mut change = json!({"v": 1, "item": id, "seq": n, "at": format!("2026-01-01T{:02}:00:00Z", n - 80), "by": "kim"});
            change
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let path = format!(
                "{dir}/{id}/{n:09}-{}-000000{n}.json",
                1_767_243_600_000_u64 + u64::from(n)
            );
            let next = stand(usize::try_from(fold.position).unwrap() + 1);
            fold.take(
                &next,
                &[Change {
                    path,
                    content: change.to_string(),
                }],
            )
            .unwrap();
        };
        let asked = act(
            &mut fold,
            json!({"do": "add-decision", "in": far, "question": "How long?", "answer": "A year."}),
        );
        let over = json!([{"in": far, "version": asked["decision"]}]);
        put(
            &mut fold,
            "00000000000000b4",
            "items",
            91,
            json!({"decision": {"question": "How long?", "answer": "A month.", "given_by": "kim", "replaces": over}}),
        );
        put(
            &mut fold,
            "00000000000000e9",
            "requirements",
            92,
            json!({"requirement": {"title": "Kept a month"}, "decided": {"in": "items/00000000000000b4", "version": "00000091"}}),
        );
        assert_eq!(line(&fold)["reads"], "stands");
        let item_at = fold.rows["00000000000000b4"].at;
        put(
            &mut fold,
            "00000000000000b2",
            "items",
            93,
            json!({"decision": {"question": "How long?", "answer": "A week.", "given_by": "pat", "replaces": over}}),
        );
        assert_eq!(
            (fold.pages[&id], &line(&fold)["reads"]),
            (fold.position, &json!("apart"))
        );
        assert!(
            fold.rows["00000000000000b4"].at > item_at,
            "whoever has that work item open reads it again"
        );
        // A comment elsewhere is none of the project's news, nor of the work whose decision one there was apart from.
        let was = (fold.pages[&id], fold.rows["00000000000000b4"].at);
        act(
            &mut fold,
            json!({"do": "comment", "id": "00000000000000b2", "text": "Hm."}),
        );
        assert_eq!((fold.pages[&id], fold.rows["00000000000000b4"].at), was);
        // Work under a roadmap item of the project, which serves nothing.
        let goal = act(
            &mut fold,
            json!({"do": "add", "title": "Booking", "kind": "roadmap", "project": id}),
        );
        let work = act(
            &mut fold,
            json!({"do": "add", "title": "The form", "roadmap": goal["item"]["id"]}),
        );
        let on = format!("items/{}", work["item"]["id"].as_str().unwrap());
        act(
            &mut fold,
            json!({"do": "add-decision", "in": on, "question": "Which day first?", "answer": "Arrival."}),
        );
        assert_eq!(fold.pages[&id], fold.position);
        let changed: Value = serde_json::from_str(&fold.changed(&id, "2020-01-01").unwrap()).unwrap();
        let told = changed["changed"].as_array().unwrap();
        assert!(
            told.iter()
                .any(|one| one["what"] == "decided" && one["line"]["answer"] == "Arrival."),
            "{changed}"
        );
    }

    /// Each refusal of an act on a decision has a sentence that a person can act on.
    #[test]
    fn what_a_decision_refuses_is_said_in_its_words() {
        let mut fold = folded(&changes(), &[changes().len()]);
        let on = "items/00000000000000b1";
        let ask = json!({"do": "add-decision", "in": on, "question": "Which colour?"});
        let asked = does(&mut fold, "q", &ask).unwrap()["decision"].clone();
        let made = json!({"do": "add-decision", "in": on, "question": "How soon?", "answer": "Now."});
        let made = does(&mut fold, "d", &made).unwrap()["decision"].clone();
        let add = |more: Value| {
            let mut act = json!({"do": "add-decision", "in": on, "question": "And then?"});
            act.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            act
        };
        for (act, wanted) in [
            (
                ask.clone(),
                "That question is open here already. Answer it there.",
            ),
            (add(json!({"by": "soon"})), "Say the day an answer is needed by."),
            (
                add(json!({"answer": "a", "given": "soon"})),
                "Say the day it was decided.",
            ),
            (
                add(json!({"answer": "a", "given": "2999-01-01"})),
                "That day has not come. A decision is written down once it is made.",
            ),
            (
                add(json!({"next": []})),
                "Say what was decided: choose an option, write it, or both.",
            ),
            (add(json!({"question": ""})), "The question is empty."),
            (
                add(json!({"answer": "a".repeat(4097)})),
                "The answer has more than 4096 characters.",
            ),
            (
                add(json!({"options": [{"text": "a".repeat(1025)}]})),
                "The text of an option has more than 1024 characters.",
            ),
            (
                add(json!({"options": [{"text": "a", "why": "a".repeat(1025)}]})),
                "The text of why has more than 1024 characters.",
            ),
            (
                add(json!({"options": vec![json!({"text": "a"}); 9]})),
                "A question has 8 options at most.",
            ),
            (
                add(json!({"answer": "a", "links": ["a", "b", "c", "d", "e", "f", "g", "h", "i"]})),
                "A decision has 8 links at most.",
            ),
            (
                json!({"do": "answer-decision", "in": on, "version": made, "answer": "a"}),
                "That is a decision, and no question. Write another in its place.",
            ),
            (
                json!({"do": "answer-decision", "in": on, "version": asked, "answer": "a", "over": ["0000ffff"]}),
                "Those answers are not the ones that stand. Look at them as they are now.",
            ),
            (
                json!({"do": "take-back-decision", "in": on, "version": asked}),
                "A question is withdrawn, with a word of why.",
            ),
            (
                json!({"do": "take-back-decision", "in": on, "version": "0000ffff"}),
                "The board has no such decision. Look at it as it is now.",
            ),
        ] {
            assert_eq!(does(&mut fold, "x", &act).unwrap_err().message, wanted, "{act}");
        }
    }

    /// Every refusal of an act on a project has a sentence of its own words.
    #[test]
    fn what_a_project_refuses_is_said_in_its_words() {
        let mut fold = folded(&changes(), &[changes().len()]);
        let made = does(&mut fold, "p", &json!({"do": "add-project", "name": "Lantern"})).unwrap();
        let id = &made["project"];
        let requirement = does(
            &mut fold,
            "r",
            &json!({"do": "add-requirement", "project": id, "title": "One"}),
        )
        .unwrap();
        let of = &requirement["requirement"]["id"];
        for (act, wanted) in [
            (
                json!({"do": "add-project", "name": "lantern"}),
                "Another project has that name already.",
            ),
            (
                json!({"do": "add-project", "name": " "}),
                "The name of a project is empty.",
            ),
            (
                json!({"do": "add-project", "name": "none"}),
                "A project cannot be called that. Give it a name in words.",
            ),
            (
                json!({"do": "edit-project", "id": id, "text": {"was": "x", "is": "y"}}),
                "Somebody changed the opening text while you wrote.",
            ),
            (
                json!({"do": "add-requirement", "project": id, "title": ""}),
                "The demand is empty.",
            ),
            (
                json!({"do": "add-requirement", "project": id, "title": "x", "heading": "h".repeat(201)}),
                "The heading has more than 200 characters.",
            ),
            (
                json!({"do": "add-requirement", "project": id, "title": "x", "label": "R1"}),
                "The project gave this label already. A label is given once, because people cite it.",
            ),
            (
                json!({"do": "add-requirement", "project": id, "title": "x", "label": "R 1"}),
                "A label is one word that begins with a letter, such as R17 or AUTH-3, of 32 characters at most.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "in_part", "does": "x"}),
                "What holds in part says what does and what does not, and nothing else says either.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "holds", "does": "x"}),
                "What holds in part says what does and what does not, and nothing else says either.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "in_part", "does": "x", "does_not": "y".repeat(2001)}),
                "The text of what holds, or of what does not, has more than 2000 characters.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "holds", "since": {"before": false}}),
                "Say from which day it is so, or that it was so before this was kept.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "holds", "since": {"date": "9999-01-01"}}),
                "That day has not come. A mark says what is so: say it when it is.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "holds", "corrects": "00000000"}),
                "That mark does not count any more. Look at the page as it is now.",
            ),
            (
                json!({"do": "same-requirement", "id": of}),
                "Nobody has said yet whether it holds, so nothing can still be so.",
            ),
            (
                json!({"do": "take-back-mark", "id": of, "version": "00000000"}),
                "Nobody said that of this requirement. Look at the page as it is now.",
            ),
            (
                json!({"do": "in-project", "id": "00000000000000b1", "project": "x"}),
                "The board has no such project.",
            ),
            (
                json!({"do": "serves", "id": "00000000000000b1", "add": ["x"]}),
                "The project has no such requirement.",
            ),
            (
                json!({"do": "add-release", "project": id, "name": "none"}),
                "A release, or its line, cannot be called that: it would read as a day, as several, or as none.",
            ),
            (
                json!({"do": "add-release", "project": id, "name": "1", "line": "x".repeat(49)}),
                "The name of its line has more than 48 characters.",
            ),
            (
                json!({"do": "releases", "id": "00000000000000b1", "add": ["x"]}),
                "The project has no such release.",
            ),
            (
                json!({"do": "mark-requirement", "id": of, "is": "holds", "since": {"releases": vec!["x"; 9]}}),
                "A mark names 8 releases at most.",
            ),
        ] {
            assert_eq!(does(&mut fold, "x", &act).unwrap_err().message, wanted, "{act}");
        }
    }

    #[test]
    fn only_what_changed_is_told() {
        let changes = changes();
        let mut fold = folded(&changes, &[changes.len()]);
        let position = changes.len() as u64;
        let since = |fold: &Fold, from| {
            fold.since(from, &reader(), "app", (None, Beside::default()))
                .unwrap()
                .unwrap()
        };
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
        assert!(
            fold.since(position + 2, &reader(), "app", (None, Beside::default()))
                .unwrap()
                .is_none()
        );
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
        let since = |fold: &Fold, from: usize| {
            fold.since(from as u64, &reader(), "app", (None, Beside::default()))
                .unwrap()
        };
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
