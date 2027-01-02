//! Work that was made here, as a card there (work item 762).
//!
//! A card is made for a work item whose own word names the board, or that was made after an owner of the team said that new work goes
//! there too, and never for one of which somebody said that it stays here alone. Whether anything goes to the board at all is asked before
//! this, and right before each request.
//!
//! Trello takes no name of ours for a request, so one that was not answered can have made the card. The server therefore asks for one card at
//! a time and writes down which cards it was answered with. After a lost answer its account's own acts say which card that was: the one that
//! it has no answer for ([`settled`]), whatever its title, its list or its board is by now. Nothing of what the card says is asked for that.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::Fields;
use brigade_board::elsewhere::{Elsewhere, LET_GO, OnCard, STANDS_OPEN, Theirs};
use brigade_board::item::Item;
use brigade_board::stands::OPEN;
use brigade_board::text::same_without_case;
use brigade_board::time::Instant;
use brigade_board::write::{File, Refused};
use serde::{Deserialize, Serialize};

use crate::arrive::{tags_each, write_as};
use crate::back::{
    Along, Back, Field, InList, Marker, Row, Stayed, Stays, Went, is_person, lists_for, person_there,
    place_in, set_at, with_files,
};
pub use crate::follow::CLOCKS;
use crate::right::KnownAs;
use crate::source::{Label, SourceBoard};
use crate::withheld::{clean, has_password};

/// How long after a request that was not answered the card can still come to be there, in seconds.
pub const MADE_WITHIN: i64 = 60;

/// After how many seconds a card is there or never comes. Nothing else is asked for before, so whatever came later was asked for by somebody
/// else, as after a copy of the server's data was put back.
pub const OVER_AFTER: i64 = MADE_WITHIN + CLOCKS;

/// From how long before the request the account's acts are looked through, in seconds: a card that is there and was made too early for it is seen
/// then, and not taken for one that is not there.
pub const LOOKED_BACK: i64 = 10 * 60;

/// How many changes a work item has to have room for, so that it can say that it has a card: one that could not would leave a card of nobody's.
const ROOM: usize = 10;

/// How many of them say that it has a card, with its number.
const SAYS_SO: usize = 2;

/// A card that is made there, or was and is not yet known to its work item. It has none of its words.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Making {
    /// When the work item was read for it: what was changed here since is not on the card.
    pub at: Instant,
    /// The card, once it is known which it is.
    pub card: Made,
    /// What tells each field, as the card has it, from what stands in it later.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<Field, u64>,
    /// The comments that it had: they stay here.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub notes: BTreeSet<u64>,
    /// The id of the list that it was made in, those of the people it was given to, and what tells the tags that it got labels for. What
    /// is another on the card later somebody there did.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub tags: BTreeSet<u64>,
    /// What tells its title and its text as they were asked for: a file of ours is there by its name, and that is nobody's change.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<u64>,
    /// Since when files went to its board, where they did when it was asked for: all that the work item has go onto it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Instant>,
    /// What its work item has that it was not made with: that goes to it once it is there, whenever it was set here.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub owes: BTreeSet<Field>,
}

/// Every field that a work item can have changed since.
const FIELDS: [Field; 7] = [
    Field::Title,
    Field::Text,
    Field::List,
    Field::Place,
    Field::Person,
    Field::Tags,
    Field::State,
];

impl Making {
    fn of(item: &Item, marks: &Marker) -> Self {
        Self {
            fields: FIELDS.map(|field| (field, marks.field("", item, field))).into(),
            notes: item
                .comments
                .iter()
                .map(|one| marks.note("", &one.change))
                .collect(),
            ..Self::default()
        }
    }

    /// Whether a field is as the card has it.
    pub(crate) fn has(&self, item: &Item, marks: &Marker, field: Field) -> bool {
        self.fields.get(&field) == Some(&marks.field("", item, field))
    }

    /// The moment as of which its work item knows the card: all that was changed here later goes there. It is when the work item was read, or
    /// before what came here after that from a machine whose clock is behind.
    pub(crate) fn as_of(&self, item: &Item, marks: &Marker) -> Instant {
        let fields = FIELDS.into_iter().filter(|field| !self.has(item, marks, *field));
        let fields = fields.filter_map(|field| set_at(item, field));
        let notes = item
            .comments
            .iter()
            .filter(|one| one.theirs.is_none() && one.decision.is_none());
        let notes = notes.filter(|one| !self.notes.contains(&marks.note("", &one.change)));
        let since = fields.chain(notes.map(|one| one.at)).min();
        let since = since.filter(|since| *since <= self.at).map(right_before);
        since.unwrap_or(self.at)
    }

    /// What the card says of the work item, with where it is. A text that is another here by now goes there like any other change.
    pub(crate) fn says(&self, item: &Item, marks: &Marker, from: Elsewhere) -> Fields {
        let is_as_read = |field| self.has(item, marks, field);
        let said = |field, text: &String, is_settled: bool| {
            (is_as_read(field) && is_settled && !text.is_empty()).then(|| text.clone())
        };
        let is_its_list = from.list_key == item.list;
        Fields {
            title: said(Field::Title, &item.title, item.title_beside.is_empty()),
            description: said(Field::Text, &item.description, item.description_beside.is_empty()),
            list: (is_its_list && is_as_read(Field::List)).then(|| item.list.clone()),
            place: (is_as_read(Field::List)
                && is_as_read(Field::Place)
                && !self.owes.contains(&Field::Place))
            .then(|| item.stands_at()),
            elsewhere: Some(from),
            ..Fields::default()
        }
    }

    /// The tags of its labels when it was made, though somebody there or here took one off since: `now` are those of its labels now. Only
    /// what tells them is remembered, so one that is on nothing any more is not known.
    pub(crate) fn tags(&self, board: &Board, marks: &Marker, now: &[String]) -> Vec<String> {
        let mut had: Vec<String> = Vec::new();
        for tag in now.iter().chain(board.items().flat_map(|item| &item.tags)) {
            if had.len() == self.tags.len() {
                break;
            }
            if self.tags.contains(&marks.tag("", tag)) && !had.iter().any(|one| same_without_case(one, tag)) {
                had.push(tag.clone());
            }
        }
        had
    }

    /// The comments here that do not go to the card, though they are later than [`Self::as_of`] says.
    pub(crate) fn stay(&self, item: &Item, marks: &Marker, card: &str) -> Vec<u64> {
        let had = item.comments.iter();
        let had = had.filter(|one| self.notes.contains(&marks.note("", &one.change)));
        had.map(|one| marks.note(card, &one.change)).collect()
    }
}

fn right_before(at: Instant) -> Instant {
    match at.nanos.checked_sub(1) {
        Some(nanos) => Instant { nanos, ..at },
        None => Instant {
            seconds: at.seconds - 1,
            nanos: 999_999_999,
        },
    }
}

/// What a tool says of a card that it just made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Made {
    pub id: String,
    pub number: i64,
    pub link: String,
}

/// A card that the server's account made, as its own acts have it, whatever became of it since.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub card: Made,
    /// The board and the list that it was made on, as the tool says it now.
    pub board: String,
    pub list: String,
    pub at: Instant,
}

/// What the account's own acts say of the one card that was asked for and not answered for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled {
    /// It can still come.
    NotYet,
    NotMade,
    Is(Made),
    /// Nothing tells which it is, so it is none of them.
    Unclear,
}

/// Which of the cards that the account made is the one that was asked for: the only one that no answer was had for. Where there are more it is
/// none of them, and where that one was there before the request began (`since`, by the tool's clock) or came too long after it, or was made on
/// another list of that very board.
/// `known` are those that an answer was had for, or that were there when another was settled. `is_over`: it would be there by now.
#[must_use]
pub fn settled(
    all: &[Told],
    known: &BTreeSet<String>,
    (board, list, since): (&str, &str, Instant),
    is_over: bool,
) -> Settled {
    let left = all.iter().filter(|told| !known.contains(&told.card.id));
    // Two pages overlap when it makes one between them.
    let left: BTreeMap<&str, &Told> = left.map(|told| (told.card.id.as_str(), told)).collect();
    let can_be = |told: &Told| {
        // Of one that is on another board by now, that says nothing.
        let is_list_said = told.board == board && !told.list.is_empty();
        let is_in_time = (-CLOCKS..=OVER_AFTER).contains(&(told.at.seconds - since.seconds));
        is_in_time && (!is_list_said || told.list == list)
    };
    match &left.values().collect::<Vec<_>>()[..] {
        [told] if can_be(told) => Settled::Is(told.card.clone()),
        _ if !is_over => Settled::NotYet,
        [] => Settled::NotMade,
        _ => Settled::Unclear,
    }
}

/// Why there is none for a work item, and which of its fields that is of.
pub type WhyNot = (Stays, Option<Field>);

/// A card to be made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewCard {
    pub title: String,
    pub text: String,
    /// The id of its list there, and where in it.
    pub list: String,
    pub place: InList,
    pub people: Vec<String>,
    pub labels: Vec<String>,
}

/// Since when a work item is to have a card on that board: since that was said of it, or since it was made where all of it goes there, and not before it
/// was opened again. None where it has one, or is to have none there. `since` is when changes began to go there, and `new_work` when what is made here did.
fn due_since(item: &Item, board: &str, since: Instant, new_work: Option<Instant>) -> Option<Instant> {
    let at = match &item.goes_to {
        // What was said before its owner let changes go there does not go, as nothing else from before does.
        Some(to) => { item.ours.goes_to }.filter(|at| to.board_id == board && *at > since)?,
        None => Some(item.created_at).filter(|at| new_work.is_some_and(|since| *at > since))?,
    };
    let is_to = item.elsewhere.is_none() && item.state == OPEN && !item.is_roadmap();
    is_to.then(|| item.ours.state.map_or(at, |opened| at.max(opened)))
}

fn is_due(item: &Item, back: &Back<'_>, new_work: Option<Instant>) -> bool {
    due_since(item, back.board, back.since, new_work).is_some()
}

/// After so many seconds without a card, a work item says so, whatever the reason.
pub const QUIET_AT_MOST: i64 = 300;

/// How a board stands for the work that waits for a card on it.
pub struct Silent<'a> {
    pub board: &'a str,
    pub name: &'a str,
    /// Since when what changes here goes there, and what is made here.
    pub since: Instant,
    pub new_work: Option<Instant>,
    /// The server began to look at it, was in step with it again or made a card there within these minutes, or it cannot be read now.
    pub is_known: bool,
    /// The work items whose card is on its way, by their ids.
    pub on_their_way: &'a BTreeSet<String>,
    pub now: Instant,
}

/// What is said of every work item that is to have a card on a board and has none for minutes, where `said` has nothing of it. It is worked out from
/// what is so, and not from anything that was noticed, so nothing waits and says nothing, for whatever reason.
#[must_use]
pub fn silent(board: &Board, said: &[Stayed], of: &Silent<'_>) -> Vec<Stayed> {
    let is_said: BTreeSet<i64> = said.iter().map(|one| one.number).collect();
    let says = |item: &Item| {
        let since = due_since(item, of.board, of.since, of.new_work)?;
        if is_said.contains(&item.number) {
            return None;
        }
        let is_known = of.is_known || of.on_their_way.contains(&item.id);
        let waits = of.now.seconds - since.seconds;
        // Of one from a machine whose clock is ahead nobody can tell how long it waits.
        if waits < -QUIET_AT_MOST || waits >= QUIET_AT_MOST && is_known {
            return Some(Stayed::new(item.number, Stays::Waits, None));
        }
        (waits >= QUIET_AT_MOST).then(|| Stayed {
            on: Some(of.name.to_owned()),
            asked_at: Some(of.now.rfc3339()),
            goes_to_at: item.ours.goes_to.map(Instant::rfc3339),
            ..Stayed::new(item.number, Stays::NotMade, None)
        })
    };
    board.items().filter_map(says).collect()
}

/// A work item that is to have a card there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct New {
    pub id: String,
    pub number: i64,
    /// What tells its words from others.
    pub words: u64,
    /// When somebody said last where it goes.
    pub word: Option<Instant>,
    /// When the work item was made.
    pub made: Instant,
    /// It can say nothing any more, also not that it has a card.
    pub is_full: bool,
}

/// The work items that are to have a card on that board and that were given none yet, the lowest number first.
#[must_use]
pub fn due_new(board: &Board, back: &Back<'_>, new_work: Option<Instant>) -> Vec<New> {
    let marks = Marker::new(back.key);
    let mut all: Vec<_> = { board.items() }
        .filter(|item| is_due(item, back, new_work))
        // One that can say nothing any more says so, and is asked for no second time.
        .filter(|item| is_full(item) || !back.went.making.contains_key(&item.id))
        .map(|item| new_of(item, &marks))
        .collect();
    all.sort_by_key(|new| new.number);
    all
}

/// The work items without a card that say that they were made after `at`, by the clocks of the machines that made them.
#[must_use]
pub fn made_after(board: &Board, at: Instant) -> BTreeSet<String> {
    { board.items() }
        .filter(|item| item.elsewhere.is_none() && item.created_at > at)
        .map(|item| item.id.clone())
        .collect()
}

fn new_of(item: &Item, marks: &Marker) -> New {
    New {
        id: item.id.clone(),
        number: item.number,
        words: marks.words(item),
        word: item.ours.goes_to,
        made: item.created_at,
        is_full: is_full(item),
    }
}

/// One of which nobody knows whether it has a card on that board, where that is still to be said: somebody can have ended it meanwhile, put it on
/// another board, which says it then, or said that it stays here. `asked`: the board that was asked for it, which says it of one that is meant for
/// none.
#[must_use]
pub fn not_known(board: &Board, back: &Back<'_>, id: &str, asked: &str) -> Option<New> {
    let item = board.item(id)?;
    let meant_for = item.goes_to.as_ref().map_or(asked, |to| &to.board_id);
    let is_there = meant_for == back.board;
    let is_said = is_there && item.elsewhere.is_none() && item.state == OPEN && !item.is_roadmap();
    is_said.then(|| new_of(item, &Marker::new(back.key)))
}

/// Whether one that a card is being made for is still to have it.
#[must_use]
pub fn is_still_due(board: &Board, back: &Back<'_>, new_work: Option<Instant>, id: &str) -> bool {
    board.item(id).is_some_and(|item| is_due(item, back, new_work))
}

/// Whether the card that was made for a work item is another one's by now, and so not to be its own too: a server of before brought it with its
/// board while this one was not told of it.
pub(crate) fn is_anothers(board: &Board, making: &Making) -> bool {
    let of = |item: &Item| { item.elsewhere.as_ref() }.is_some_and(|from| from.id == making.card.id);
    board.items().any(of)
}

/// What is known by now of the work items that a card was being made for, as after a stop between what the board says and what is kept beside
/// it. Nothing is written for it.
#[must_use]
pub fn known_by_now(board: &Board, back: &Back<'_>) -> Learned {
    let marks = Marker::new(back.key);
    let mut out = Learned::default();
    for (id, making) in &back.went.making {
        let item = board.item(id);
        if let Some((item, from)) = item.and_then(|item| Some((item, item.elsewhere.as_ref()?))) {
            out.known.insert(id.clone());
            out.stay.extend(making.stay(item, &marks, &from.id));
            out.forms.insert(from.id.clone(), making.forms.clone());
            if from.id == making.card.id && from.board_id == back.board && from.stands == STANDS_OPEN {
                out.goes_along(making);
            }
        } else if is_anothers(board, making) {
            out.anothers.insert(id.clone(), making.card.id.clone());
        }
    }
    out
}

/// Whether a work item takes so many changes no more that it could say of a card that this is its own.
#[must_use]
pub fn is_full(item: &Item) -> bool {
    !item.takes_more(SAYS_SO)
}

/// The card of one of them as the work item stands now, and why it cannot be made. None where it is to have none by now. `labels` are all
/// that the board has, with their ids; `placed` are those that were made in one go before it, each with its list and its place.
#[must_use]
pub fn new_card(
    board: &Board,
    (back, new_work): (&Back<'_>, Option<Instant>),
    (there, labels): (&SourceBoard, &[(String, Label)]),
    id: &str,
    placed: &[(String, String, InList)],
) -> Option<Result<(NewCard, Making), WhyNot>> {
    let item = board.item(id).filter(|item| is_due(item, back, new_work))?;
    if !item.takes_more(ROOM) {
        return Some(Err((Stays::Full, None)));
    }
    // A file of ours is named there, as in every text that goes.
    let ours = with_files(&item.description, |_| None);
    let takes = back.tool.takes;
    let is_too_long = |text: &str, most: usize| text.chars().count() > most;
    let stays = [
        (clean(&item.title).is_held, Stays::Password, Field::Title),
        (has_password(&item.title, &ours), Stays::Password, Field::Text),
        (
            is_too_long(&item.title, takes.title),
            Stays::TooLong,
            Field::Title,
        ),
        (is_too_long(&ours, takes.text), Stays::TooLong, Field::Text),
    ];
    if let Some((_, why, field)) = stays.into_iter().find(|(is, ..)| *is) {
        return Some(Err((why, Some(field))));
    }
    // Where no list there stands for the one that it is in, it goes to the first there and stays in its list here.
    let mut open = there.lists.iter().filter(|list| !list.is_archived);
    let list = lists_for(there, back, &item.list).next();
    let Some(list) = list.or_else(|| open.next().map(|list| list.id.as_str())) else {
        return Some(Err((Stays::NoList, Some(Field::List))));
    };
    let row = Row {
        moving: BTreeSet::new(),
        placed: { placed.iter() }
            .map(|(id, list, at)| (id.as_str(), list.clone(), at.clone()))
            .collect(),
    };
    let given = { !item.unassigned() }.then(|| board.people.now(&item.assignee_id));
    let person = given.flatten().and_then(|who| {
        let mut on_board = there.people.iter();
        on_board.find(|one| is_person(board, back, &one.id, &who.id))
    });
    let is_tag = |tag: &str| item.tags.iter().any(|had| same_without_case(had, tag));
    let tagged = tags_each(there, labels);
    let tagged: Vec<_> = tagged.into_iter().filter(|(_, _, tag)| is_tag(tag)).collect();
    let marks = Marker::new(back.key);
    let card = NewCard {
        title: item.title.clone(),
        text: ours,
        list: list.to_owned(),
        place: place_in(there, &row, (board, back), list, item),
        people: person.map(|person| person.id.clone()).into_iter().collect(),
        labels: tagged.iter().map(|(id, ..)| id.clone()).collect(),
    };
    let is_made_with = |field: Field| takes.made_with.contains(&field);
    let has = [
        (Field::List, true),
        (Field::Place, item.place.is_some()),
        (Field::Person, !item.unassigned()),
        (Field::Tags, !item.tags.is_empty()),
    ];
    let owes = has
        .into_iter()
        .filter(|(field, has)| *has && !is_made_with(*field));
    let making = Making {
        // Empty: only the card says it, once it is there.
        list: if is_made_with(Field::List) {
            card.list.clone()
        } else {
            String::new()
        },
        people: if is_made_with(Field::Person) {
            card.people.clone()
        } else {
            Vec::new()
        },
        tags: { tagged.iter() }
            .filter(|_| is_made_with(Field::Tags))
            .map(|(_, _, tag)| marks.tag("", tag))
            .collect(),
        owes: owes.map(|(field, _)| field).collect(),
        forms: vec![
            marks.there("", Field::Title, &card.title),
            marks.there("", Field::Text, &card.text),
        ],
        files: back.files,
        ..Making::of(item, &marks)
    };
    Some(Ok((card, making)))
}

/// What became of the work items that a card was made for.
#[derive(Debug, Default)]
pub struct Learned {
    /// Those that know by now that they have a card, or have another one.
    pub known: BTreeSet<String>,
    /// Those whose card is another one's by now, with the card's id: they learn nothing.
    pub anothers: BTreeMap<String, String>,
    /// What tells the comments that do not go there.
    pub stay: BTreeSet<u64>,
    /// By the card, what tells its title and its text as they were asked for.
    pub forms: BTreeMap<String, Vec<u64>>,
    /// By the card, that the files of its work item go onto it.
    pub along: BTreeMap<String, Along>,
    /// By the card, what it was not made with.
    pub owes: BTreeMap<String, BTreeSet<Field>>,
}

impl Learned {
    /// Nobody read the card with this: what stands in it is learned with the next look.
    fn goes_along(&mut self, making: &Making) {
        if !making.owes.is_empty() {
            self.owes.insert(making.card.id.clone(), making.owes.clone());
        }
        if let Some(since) = making.files {
            self.along
                .insert(making.card.id.clone(), Along { since, text: None });
        }
    }

    /// Remembers it: what goes there and what comes from there is told by it from here on.
    pub fn is_kept(self, went: &mut Went) {
        went.making.retain(|id, _| !self.known.contains(id));
        went.notes.extend(self.stay);
        for (card, forms) in self.forms {
            went.forms.entry(card).or_default().splice(0..0, forms);
        }
        went.owes.extend(self.owes);
        for (card, along) in self.along {
            // A look can have been faster.
            let text = went.there.get(&card).and_then(|there| there.get(&Field::Text));
            let along = Along {
                text: text.copied(),
                ..along
            };
            went.along.entry(card).or_insert(along);
        }
    }
}

/// The changes that say of the work items whose cards were made there that they have one, on a board that nobody reads now: each stands as it
/// was made. `lists`: the names of the lists there, by their ids.
///
/// # Errors
/// When a change is too large, which one that says so little is not.
pub fn on_unread(
    board: &Board,
    back: &Back<'_>,
    (name, lists): (&str, &BTreeMap<String, String>),
) -> Result<(Vec<File>, Learned), Refused> {
    let marks = Marker::new(back.key);
    let (mut files, mut out) = (Vec::new(), Learned::default());
    for (id, making) in &back.went.making {
        let made = &making.card;
        let is_known = board.item(id).is_some_and(|item| item.elsewhere.is_some());
        if !is_known && is_anothers(board, making) {
            out.anothers.insert(id.clone(), made.id.clone());
            continue;
        }
        out.known.insert(id.clone());
        let Some(item) = board.item(id) else { continue };
        out.stay.extend(making.stay(item, &marks, &made.id));
        if item.elsewhere.is_some() {
            continue;
        }
        let from = Elsewhere {
            list: lists.get(&making.list).cloned().unwrap_or_default(),
            list_key: back.goes.get(&making.list).cloned().unwrap_or_default(),
            ..gone(
                made,
                (back.tool.key, back.connection),
                (back.board, name),
                STANDS_OPEN,
            )
        };
        match learns((board, back.known), (item, making), &marks, from) {
            Err(Refused::Full) => {}
            file => files.push(file?),
        }
        out.forms.insert(made.id.clone(), making.forms.clone());
        out.goes_along(making);
    }
    Ok((files, out))
}

/// Has a work item know its card, which nobody can read here now, as it was made: whom it was given to and its labels are said as they were
/// then, whatever was changed here since, so that what is another there later is news, and what is another here goes there.
///
/// # Errors
/// When the work item takes no more changes.
pub(crate) fn learns(
    (board, known): (&Board, Option<&KnownAs>),
    (item, making): (&Item, &Making),
    marks: &Marker,
    from: Elsewhere,
) -> Result<File, Refused> {
    let on_card = |id: &String| {
        let there = board.people.known_there(&from.tool, id);
        OnCard {
            id: id.clone(),
            name: there.map(|there| there.name.clone()).unwrap_or_default(),
            person_id: person_there(board, known, &from.tool, id).unwrap_or_default(),
        }
    };
    let theirs = Theirs {
        tool: from.tool.clone(),
        old: true,
        ..Theirs::default()
    };
    let connection = from.connection.clone();
    let from = Elsewhere {
        people: making.people.iter().map(on_card).collect(),
        tags: making.tags(board, marks, &[]),
        ..from
    };
    let (set, as_of) = (making.says(item, marks, from), making.as_of(item, marks));
    write_as(&connection, ("", ""), as_of, ("made", &making.card.id), |who| {
        who.change_there(item, 0, set, theirs)
    })
}

/// Where a work item comes from whose card was not read: it was taken off the board again before that, or the board was let go of.
pub(crate) fn gone(
    made: &Made,
    (tool, connection): (&str, &str),
    (board, name): (&str, &str),
    stands: &str,
) -> Elsewhere {
    Elsewhere {
        tool: tool.to_owned(),
        connection: connection.to_owned(),
        id: made.id.clone(),
        number: made.number,
        link: made.link.clone(),
        board_id: board.to_owned(),
        board: name.to_owned(),
        stands: stands.to_owned(),
        ..Elsewhere::default()
    }
}

/// The changes that say of the work items whose cards were made and not read yet that they have one, on a board that is let go of now: when it
/// is brought again, each is the card of its own work item.
///
/// # Errors
/// When a change is too large, which one that says so little is not.
pub fn let_go_of_made(board: &Board, back: &Back<'_>, name: &str) -> Result<Vec<File>, Refused> {
    let mut files = Vec::new();
    let marks = Marker::new(back.key);
    for (id, making) in &back.went.making {
        let item = board.item(id).filter(|item| item.elsewhere.is_none());
        let Some(item) = item.filter(|_| !is_anothers(board, making)) else {
            continue;
        };
        let whose = (back.tool.key, back.connection);
        let now = gone(&making.card, whose, (back.board, name), LET_GO);
        match learns((board, back.known), (item, making), &marks, now) {
            Err(Refused::Full) => {}
            file => files.push(file?),
        }
    }
    Ok(files)
}
