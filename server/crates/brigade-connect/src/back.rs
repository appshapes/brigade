//! What was changed here of work that came from another tool, as what is to be changed there.
//!
//! No list is kept of what waits. What has to go is read from the team's board each time it went on: a field of a work item goes
//! when somebody here set it last after the owner had turned the way back on, and it is another than the tool said last
//! (`brigade_board::elsewhere::Said`). Once it has gone, the card is read again, and [`crate::follow()`] says of it what is so there now.
//! So nothing is missed after a stop, and nothing that the tool or this server wrote is ever sent.
//!
//! What has gone already is remembered all the same ([`Went`]): a tool can give a text back in another form than it took it, and that
//! would go for ever. Whoever remembers nothing sends such a field once more, and no comment twice, because the card says which
//! of ours it has.
//!
//! It has no word of any tool's: what a request to one looks like is that tool's module's.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::elsewhere::{ARCHIVED, Elsewhere, PersonElsewhere, STANDS_OPEN, Theirs};
use brigade_board::item::{Comment, Item};
use brigade_board::stands::{DONE, LATER, OPEN};
use brigade_board::text::same_without_case;
use brigade_board::time::Instant;
use ring::hmac;
use serde::{Deserialize, Serialize};

use crate::apart::apart;
use crate::arrive::{come_whole, known_cards, tags_each};
use crate::source::{Label, SourceBoard, SourceCard, Tool};
use crate::withheld::{clean, clean_under};

/// The longest text that a card or a comment there takes, in characters.
pub const MOST_THERE: usize = 16_384;
/// Between two cards that stand one behind the other there, and behind the last.
const STEP: f64 = 65_536.0;

/// A field of a work item that goes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Title,
    Text,
    List,
    Place,
    Person,
    Tags,
    /// That it ended, or was opened again.
    State,
}

/// What went of the work of one board there: no text, but what tells one from another.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Went {
    /// By the card's id there, what stood in each field that is another there still.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, BTreeMap<Field, u64>>,
    /// The comments.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub notes: BTreeSet<u64>,
}

/// A board there that what is changed here goes to.
#[derive(Clone, Copy, Debug)]
pub struct Back<'a> {
    pub tool: Tool,
    pub connection: &'a str,
    /// The board's id there.
    pub board: &'a str,
    /// The key of the list here for each list there.
    pub goes: &'a BTreeMap<String, String>,
    /// When its owner said yes: nothing from before goes.
    pub since: Instant,
    pub went: &'a Went,
    /// What the marks in `went` are made with.
    pub key: &'a [u8],
}

/// What of a work item is to go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due<'a> {
    pub item: &'a Item,
    /// The card's id there.
    pub card: &'a str,
    /// Each with what tells it from another in its place.
    pub fields: BTreeMap<Field, u64>,
    pub notes: Vec<(&'a Comment, u64)>,
}

/// Why something does not go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stays {
    /// No list there goes to the one that it is in here.
    NoList,
    /// Whoever it is given to here is not on that board.
    NobodyThere,
    /// The title or the text there was left out or cut in part when it came, so that writing it would take the rest away.
    NotWhole,
    TooLong,
    /// Something in it is found to be a password or a key, as in a text that comes from there.
    Password,
    /// The tool did not take it, as from an account that may only read there.
    Refused,
    /// A fault of ours while its card was read.
    Fault,
}

/// One field, or a comment where there is none, that does not go.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Stayed {
    pub number: i64,
    pub why: Stays,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
}

/// What is to be changed of a card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    pub title: Option<String>,
    pub text: Option<String>,
    /// The id of the list that it goes to.
    pub list: Option<String>,
    /// Where it stands there, among the numbers that the tool orders a list by.
    pub place: Option<f64>,
    /// Everybody who is on it then, by their ids there.
    pub people: Option<Vec<String>>,
    /// All its labels then, by their ids.
    pub labels: Option<Vec<String>>,
    pub archived: Option<bool>,
    pub complete: Option<bool>,
}

/// What goes to one card.
#[derive(Clone, Debug, PartialEq)]
pub struct Goes {
    pub card: String,
    /// The number of its work item here.
    pub number: i64,
    pub set: Set,
    /// What is remembered of it once it has gone.
    pub fields: BTreeMap<Field, u64>,
    /// The comments, the oldest first, each with what is remembered of it.
    pub notes: Vec<(String, u64)>,
}

/// What goes, what does not, and which comments are there already.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub goes: Vec<Goes>,
    pub stays: Vec<Stayed>,
    pub are_there: Vec<u64>,
    /// The numbers here of the cards that this is of.
    pub read: BTreeSet<i64>,
}

/// What of one card's work is to go: what tells it from another, and none of its words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub number: i64,
    pub fields: BTreeMap<Field, u64>,
    pub notes: Vec<u64>,
}

/// [`due()`] without its words, by the cards.
#[must_use]
pub fn marks(due: &[Due<'_>]) -> BTreeMap<String, Marks> {
    let marks = due.iter().map(|due| {
        let marks = Marks {
            number: due.item.number,
            fields: due.fields.clone(),
            notes: due.notes.iter().map(|(_, mark)| *mark).collect(),
        };
        (due.card.to_owned(), marks)
    });
    marks.collect()
}

struct Marker(hmac::Key);

impl Marker {
    fn of(&self, parts: &[&str]) -> u64 {
        let mut context = hmac::Context::with_key(&self.0);
        for part in parts {
            context.update(&(part.len() as u64).to_be_bytes());
            context.update(part.as_bytes());
        }
        let mut first = [0; 8];
        first.copy_from_slice(&context.sign().as_ref()[..8]);
        u64::from_be_bytes(first)
    }
}

/// Which fields of a work item somebody here set last, and are others there.
fn others(item: &Item, from: &Elsewhere, since: Instant) -> Vec<Field> {
    let (ours, said) = (&item.ours, &item.said);
    let is_new = |at: Option<Instant>| at.is_some_and(|at| at > since);
    let is_open = item.state == OPEN;
    if from.stands == ARCHIVED {
        // Only that it is open again goes to a card that is put away, with where it is then.
        return match is_open && is_new(ours.state) {
            true => vec![Field::State, Field::List],
            false => Vec::new(),
        };
    }
    let is_ended = !is_open && item.state != LATER;
    // Somebody who is known by a label alone is nobody that the tool can have named.
    let is_given = said.assignee_id != item.assignee_id || item.assignee_id.is_empty() && !item.unassigned();
    let same_tags = item.tags.len() == from.tags.len() && { item.tags.iter() }
        .all(|tag| from.tags.iter().any(|had| same_without_case(had, tag)));
    let all = [
        // One of two texts that stand beside each other goes once somebody has chosen.
        (
            Field::Title,
            ours.title,
            !said.title.is(&item.title) && item.title_beside.is_empty(),
        ),
        (
            Field::Text,
            ours.description,
            !said.description.is(&item.description) && item.description_beside.is_empty(),
        ),
        (
            Field::List,
            ours.list,
            said.list != item.list && !item.list.is_empty(),
        ),
        (
            Field::Place,
            ours.place,
            said.list == item.list && item.place.is_some() && said.place != item.place,
        ),
        (Field::Person, ours.assignee, is_given),
        (Field::Tags, ours.tags, !same_tags),
        (Field::State, ours.state, is_ended),
    ];
    let all = all
        .into_iter()
        .filter(|(_, at, is_other)| *is_other && is_new(*at));
    all.map(|(field, ..)| field).collect()
}

/// What has to go, by the number of the work item, whatever stands in the way of it there.
#[must_use]
pub fn due<'a>(board: &'a Board, back: &Back<'_>) -> Vec<Due<'a>> {
    let marks = Marker(hmac::Key::new(hmac::HMAC_SHA256, back.key));
    let mut all = Vec::new();
    for (card, item) in known_cards(back.tool, board) {
        let from = item.elsewhere.as_ref();
        let Some(from) =
            from.filter(|from| from.connection == back.connection && from.board_id == back.board)
        else {
            continue;
        };
        if ![STANDS_OPEN, ARCHIVED].contains(&from.stands.as_str()) {
            continue;
        }
        let went = back.went.fields.get(card);
        let fields = { others(item, from, back.since).into_iter() }
            .map(|field| (field, marks.of(&[card, &stands_in(item, field)])))
            .filter(|(field, mark)| went.and_then(|went| went.get(field)) != Some(mark))
            .collect();
        let notes = { item.comments.iter() }
            .filter(|one| one.theirs.is_none() && one.decision.is_none() && one.at > back.since)
            .map(|one| {
                let at = one.at.rfc3339();
                (one, marks.of(&[card, &at, &one.by_id, &one.session, &one.text]))
            })
            .filter(|(_, mark)| !back.went.notes.contains(mark))
            .collect();
        let due = Due {
            item,
            card,
            fields,
            notes,
        };
        if !due.fields.is_empty() || !due.notes.is_empty() {
            all.push(due);
        }
    }
    all.sort_by_key(|due| (due.item.number, due.card));
    all
}

/// What stands in a field, as a text that is another whenever it is.
fn stands_in(item: &Item, field: Field) -> String {
    match field {
        Field::Title => item.title.clone(),
        Field::Text => item.description.clone(),
        Field::List => item.list.clone(),
        Field::Place => {
            { item.place.as_ref() }.map_or_else(String::new, |place| format!("{} {}", place.list, place.at))
        }
        Field::Person => format!("{} {}", item.assignee_id, item.assignee),
        Field::Tags => item.tags.join(","),
        // One that was ended, opened and ended again goes each time.
        Field::State => format!(
            "{} {}",
            item.state,
            item.ours.state.map_or_else(String::new, Instant::rfc3339)
        ),
    }
}

impl Went {
    /// Forgets the fields that are by now what they are there: the same can go again one day. `due` is asked of `Went::default()`.
    pub fn settle(&mut self, due: &BTreeMap<String, Marks>) {
        self.fields.retain(|card, fields| {
            let still = due.get(card);
            fields.retain(|field, _| still.is_some_and(|due| due.fields.contains_key(field)));
            !fields.is_empty()
        });
        let notes: BTreeSet<u64> = { due.values() }.flat_map(|due| &due.notes).copied().collect();
        self.notes.retain(|mark| notes.contains(mark));
    }
}

/// How a comment of ours stands there: under this server's name, so it says first who wrote it.
#[must_use]
pub fn said_there(comment: &Comment) -> String {
    // A label can be a mail address, which is nobody's business there.
    let who = comment.by.split('@').next().filter(|who| !who.is_empty());
    let who = who.unwrap_or("Somebody");
    let how = if comment.session.is_empty() {
        ""
    } else {
        ", in a coding session"
    };
    format!("{who}{how}:\n\n{}", comment.text)
}

/// What goes to the cards that were read, which `there` has as they are now. `labels` are all that the board has, with their ids. A
/// work item whose card is not among them, or was not read whole, waits.
#[must_use]
pub fn way(board: &Board, back: &Back<'_>, there: &SourceBoard, labels: &[(String, Label)]) -> Way {
    let cards: BTreeMap<&str, &SourceCard> = { there.cards.iter() }
        .filter(|card| !card.is_in_part)
        .map(|card| (card.id.as_str(), card))
        .collect();
    let mut all = Way::default();
    let Some(labels) = apart(|| tags_each(there, labels)) else {
        return all;
    };
    for due in due(board, back) {
        let Some(card) = cards.get(due.card) else {
            continue;
        };
        let one = One {
            board,
            back,
            there,
            labels: &labels,
            due: &due,
            card,
        };
        let number = due.item.number;
        all.read.insert(number);
        let Some(its) = apart(|| one.goes()) else {
            let (why, field) = (Stays::Fault, None);
            all.stays.push(Stayed { number, why, field });
            continue;
        };
        all.goes.extend(its.goes);
        all.stays.extend(its.stays);
        all.are_there.extend(its.are_there);
    }
    all
}

struct One<'a> {
    board: &'a Board,
    back: &'a Back<'a>,
    there: &'a SourceBoard,
    /// Every label of the board: its id, and the tag that it comes to.
    labels: &'a [(String, Label, String)],
    due: &'a Due<'a>,
    card: &'a SourceCard,
}

impl One<'_> {
    fn goes(&self) -> Way {
        let mut all = Way::default();
        let item = self.due.item;
        let mut set = Set::default();
        let mut fields = BTreeMap::new();
        for (field, mark) in &self.due.fields {
            match self.set(*field, &mut set) {
                Ok(()) => drop(fields.insert(*field, *mark)),
                Err(why) => all.stays.push(Stayed {
                    number: item.number,
                    why,
                    field: Some(*field),
                }),
            }
        }
        // Those of ours that the card has: what went right before the server was stopped is not remembered.
        let mut there: Vec<&str> = { self.there.notes.iter() }
            .filter(|note| note.is_own && note.card == self.card.id)
            .map(|note| note.text.trim())
            .collect();
        let known = { item.comments.iter() }.filter(|one| {
            one.theirs.is_none() && !self.due.notes.iter().any(|(due, _)| std::ptr::eq(*due, *one))
        });
        for one in known {
            let text = said_there(one);
            if let Some(at) = there.iter().position(|had| *had == text.trim()) {
                there.swap_remove(at);
            }
        }
        let mut notes = Vec::new();
        for (comment, mark) in &self.due.notes {
            let text = said_there(comment);
            if let Some(at) = there.iter().position(|had| *had == text.trim()) {
                there.swap_remove(at);
                all.are_there.push(*mark);
                continue;
            }
            let why = match () {
                () if text.chars().count() > MOST_THERE => Stays::TooLong,
                () if clean(&comment.text).is_held => Stays::Password,
                () => {
                    notes.push((text, *mark));
                    continue;
                }
            };
            all.stays.push(Stayed {
                number: item.number,
                why,
                field: None,
            });
        }
        if set != Set::default() || !notes.is_empty() || !fields.is_empty() {
            all.goes.push(Goes {
                card: self.card.id.clone(),
                number: item.number,
                set,
                fields,
                notes,
            });
        }
        all
    }

    fn set(&self, field: Field, set: &mut Set) -> Result<(), Stays> {
        let item = self.due.item;
        let text = |text: &str, is_whole: bool, is_held: bool| match () {
            () if !is_whole => Err(Stays::NotWhole),
            () if is_held => Err(Stays::Password),
            () if text.chars().count() > MOST_THERE => Err(Stays::TooLong),
            () => Ok(Some(text.to_owned())),
        };
        let (title, description) = come_whole(self.card);
        match field {
            Field::Title => set.title = text(&item.title, title, clean(&item.title).is_held)?,
            Field::Text => {
                let is_held = clean_under(&item.title, &item.description).is_held;
                set.text = text(&item.description, description, is_held)?;
            }
            Field::List => {
                let list = self.list().ok_or(Stays::NoList)?;
                if list != self.card.list {
                    set.list = Some(list.to_owned());
                }
                set.place = self.place(list);
            }
            Field::Place => set.place = self.place(&self.card.list),
            Field::Person => set.people = Some(self.people()?),
            Field::Tags => set.labels = self.labels(),
            Field::State => {
                let is_open = item.state == OPEN;
                set.archived = Some(!is_open);
                set.complete = Some(item.state == DONE);
            }
        }
        Ok(())
    }

    /// The list there that stands for the one here: the one that it is in, when that does, else the first.
    fn list(&self) -> Option<&str> {
        let goes = |list: &&crate::source::SourceList| {
            !list.is_archived && self.back.goes.get(&list.id) == Some(&self.due.item.list)
        };
        let mut all = self.there.lists.iter().filter(goes);
        let first = all.clone().next();
        let its = all.find(|list| list.id == self.card.list);
        its.or(first).map(|list| list.id.as_str())
    }

    /// Where it goes among the cards of a list there: right behind the one that it is behind here, or before the one that it is before.
    fn place(&self, list: &str) -> Option<f64> {
        let mut row: Vec<(&str, f64)> = Vec::new();
        let its = { self.there.cards.iter() }
            .filter(|card| !card.is_archived)
            .map(|card| (card.id.as_str(), card.list.as_str(), card.order));
        let others = { self.there.others.iter() }.map(|row| (row.id.as_str(), row.list.as_str(), row.order));
        for (id, _, order) in its.chain(others).filter(|(_, of, _)| *of == list) {
            if id != self.card.id && !row.iter().any(|(had, _)| *had == id) {
                row.push((id, f64::from_bits(order)));
            }
        }
        row.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(b.0)));
        let item = self.due.item;
        let mut here: Vec<(String, &str)> = { self.board.items() }
            .filter(|one| one.list == item.list && [OPEN, LATER].contains(&one.state.as_str()))
            .filter_map(|one| {
                let card = one
                    .elsewhere
                    .as_ref()
                    .filter(|from| from.tool == self.back.tool.key);
                Some((one.standing(), card?.id.as_str()))
            })
            .collect();
        here.sort();
        let nth = here.iter().position(|(_, card)| *card == self.card.id)?;
        let stands = |card: &str| row.iter().position(|(had, _)| *had == card);
        let before = here[..nth].iter().rev().find_map(|(_, card)| stands(card));
        let after = here[nth + 1..].iter().find_map(|(_, card)| stands(card));
        let at = before.map(|at| at + 1).or(after)?;
        let lo = at.checked_sub(1).map(|at| row[at].1);
        Some(match (lo, row.get(at).map(|(_, order)| *order)) {
            (Some(lo), Some(hi)) => lo + (hi - lo) / 2.0,
            (Some(lo), None) => lo + STEP,
            (None, Some(hi)) => hi / 2.0,
            (None, None) => return None,
        })
    }

    /// Everybody who is on it then: whoever it is given to here stands first, and whoever it was given to before is off it.
    fn people(&self) -> Result<Vec<String>, Stays> {
        let item = self.due.item;
        let people = &self.board.people;
        let is = |id: &str, person: &str| {
            let theirs = Theirs {
                tool: self.back.tool.key.to_owned(),
                by: id.to_owned(),
                ..Theirs::default()
            };
            let of = people.everyone().find(|one| one.id == person);
            let is_known = |one: &PersonElsewhere| one.tool == theirs.tool && one.id == id;
            people.is_there(&theirs) == Some(person)
                || of.is_some_and(|one| one.elsewhere.iter().any(is_known))
        };
        let mut then = Vec::new();
        if !item.unassigned() {
            let who = people.now(&item.assignee_id).ok_or(Stays::NobodyThere)?;
            let mut on_board = self.there.people.iter();
            let who = on_board
                .find(|one| is(&one.id, &who.id))
                .ok_or(Stays::NobodyThere)?;
            then.push(who.id.clone());
        }
        let had = item
            .elsewhere
            .as_ref()
            .map(|from| from.given(people))
            .unwrap_or_default();
        let stay = { self.card.people.iter() }.filter(|id| had.is_empty() || !is(id, &had));
        for id in stay {
            if !then.contains(id) {
                then.push(id.clone());
            }
        }
        Ok(then)
    }

    /// Its labels then: those that are no tag here any more are off, and a tag that a label there comes to is on. No label is made.
    /// None where they are so.
    fn labels(&self) -> Option<Vec<String>> {
        let item = self.due.item;
        let from = item
            .elsewhere
            .as_ref()
            .map(|from| from.tags.as_slice())
            .unwrap_or_default();
        let has = |tags: &[String], tag: &str| tags.iter().any(|had| same_without_case(had, tag));
        let mut left = self.card.labels.clone();
        let (mut then, mut is_other) = (Vec::new(), false);
        for (id, label, tag) in self.labels {
            let nth = left.iter().position(|had| had == label);
            let is_on = nth.is_some();
            if let Some(nth) = nth {
                left.swap_remove(nth);
            }
            let stays = is_on && (!has(from, tag) || has(&item.tags, tag));
            let comes = !is_on && has(&item.tags, tag) && !has(from, tag);
            is_other |= comes || is_on && !stays;
            if stays || comes {
                then.push(id.clone());
            }
        }
        is_other.then_some(then)
    }
}
