//! Work that was made here, as a card there (work item 762).
//!
//! A card is made for a work item whose own word names the board, or that was made after an owner of the team said that new work goes
//! there too, and never for one of which somebody said that it stays here alone. Whether anything goes to the board at all is asked before
//! this, and right before each request.
//!
//! A tool takes no name of ours for a request, so one that was not answered can have made the card. What is being made is therefore
//! remembered before it is asked for ([`Making`]). The next look tells that card from everybody else's: this server's account made it, it was not
//! there before, and no work item has it. The board's history says so too of a card that somebody archived or deleted since ([`Told`]). Only when
//! neither knows of one some time after is it asked for again.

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

use crate::arrive::{known_cards, tags_each, write_as};
use crate::back::{
    Back, Field, MOST_THERE, Marker, Row, Stays, is_person, lists_for, person_there, place_in, set_at,
};
use crate::right::KnownAs;
use crate::source::{Label, SourceBoard, SourceCard};
use crate::withheld::{clean, clean_under};

/// How long after a request that was not answered the card can still come to be there, in seconds.
pub const MADE_WITHIN: i64 = 60;

/// How far the tool's clock and this one can be apart for a card that was asked for to be told by when it was made, in seconds. It leaves out what
/// is much older alone: what was there right before is known by its id.
pub const APART: i64 = 10 * 60;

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
    /// What tells its title from others.
    pub title: u64,
    /// The card, where the tool said which it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Made>,
    /// What tells each field, as the card has it, from what stands in it later.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<Field, u64>,
    /// The comments that it had: they stay here.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub notes: BTreeSet<u64>,
    /// The open cards of no work item that were there before it was asked for: it is none of them.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub before: BTreeSet<String>,
    /// The id of the list that it was made in, those of the people it was given to, and what tells the tags that it got labels for. What
    /// is another on the card later somebody there did.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub tags: BTreeSet<u64>,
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
    fn of(item: &Item, marks: &Marker, before: BTreeSet<String>) -> Self {
        Self {
            title: title_of(marks, &item.title),
            fields: FIELDS.map(|field| (field, marks.field("", item, field))).into(),
            notes: item
                .comments
                .iter()
                .map(|one| marks.note("", &one.change))
                .collect(),
            before,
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
            place: (is_as_read(Field::List) && is_as_read(Field::Place)).then(|| item.stands_at()),
            elsewhere: Some(from),
            ..Fields::default()
        }
    }

    /// Whether a card can be the one that was asked for, by when it was made.
    fn can_be(&self, id: &str, at: Instant) -> bool {
        let times = self.at.seconds - APART..=self.at.seconds + MADE_WITHIN + APART;
        times.contains(&at.seconds) && !self.before.contains(id)
    }

    /// Whether a card that the account made, on the very board that this was asked for on, is rather this one than another board's.
    #[must_use]
    pub fn is_rather(&self, told: &Told, key: &[u8]) -> bool {
        self.card.is_none() && title_of(&Marker::new(key), &told.title) == self.title
    }

    /// Whether a card of which nobody knows whose it is can be the one that is being made, on whatever board it is.
    pub(crate) fn is_perhaps(&self, card: &SourceCard, marks: &Marker) -> bool {
        match &self.card {
            Some(made) => made.id == card.id,
            None => {
                let is_titled = title_of(marks, &card.title) == self.title;
                (is_titled || card.is_own) && self.can_be(&card.id, card.made_at)
            }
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

/// A card that the server's account made, as the board's history has it, whatever became of it since.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub card: Made,
    pub title: String,
    pub at: Instant,
}

/// Why there is none for a work item, and which of its fields that is of.
pub type WhyNot = (Stays, Option<Field>);

/// A card to be made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewCard {
    pub title: String,
    pub text: String,
    /// The id of its list there, and where in it.
    pub list: String,
    pub place: f64,
    pub people: Vec<String>,
    pub labels: Vec<String>,
}

/// Whether a work item is to have a card on that board. `new_work`: since when what is made here goes there too.
fn is_due(item: &Item, back: &Back<'_>, new_work: Option<Instant>) -> bool {
    let is_asked = match &item.goes_to {
        // What was said before its owner let changes go there does not go, as nothing else from before does.
        Some(to) => to.board_id == back.board && item.ours.goes_to.is_some_and(|at| at > back.since),
        None => new_work.is_some_and(|since| item.created_at > since),
    };
    is_asked && item.elsewhere.is_none() && item.state == OPEN && !item.is_roadmap()
}

/// The work items that are to have a card on that board and that none is being made for, the lowest number first: each by its id, with its
/// number and what tells its words from others.
#[must_use]
pub fn due_new(board: &Board, back: &Back<'_>, new_work: Option<Instant>) -> Vec<(String, i64, u64)> {
    let marks = Marker::new(back.key);
    let mut all: Vec<_> = { board.items() }
        .filter(|item| is_due(item, back, new_work))
        // One that can say nothing any more says so, and is asked for no second time.
        .filter(|item| is_full(item) || !back.went.making.contains_key(&item.id))
        .map(|item| (item.id.clone(), item.number, marks.words(item)))
        .collect();
    all.sort_by_key(|(_, number, _)| *number);
    all
}

/// Whether one that a card is being made for is still to have it.
#[must_use]
pub fn is_still_due(board: &Board, back: &Back<'_>, new_work: Option<Instant>, id: &str) -> bool {
    board.item(id).is_some_and(|item| is_due(item, back, new_work))
}

/// Of the work items that a card was being made for, those that have one by now, and what is not to go to it of what they had before it: as
/// after a stop between what the board says and what is kept beside it.
#[must_use]
pub fn known_by_now(board: &Board, back: &Back<'_>) -> (BTreeSet<String>, BTreeSet<u64>) {
    let marks = Marker::new(back.key);
    let (mut known, mut stay) = (BTreeSet::new(), BTreeSet::new());
    for (id, making) in &back.went.making {
        let item = board.item(id);
        if let Some((item, from)) = item.and_then(|item| Some((item, item.elsewhere.as_ref()?))) {
            known.insert(id.clone());
            stay.extend(making.stay(item, &marks, &from.id));
        }
    }
    (known, stay)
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
    placed: &[(String, String, f64)],
) -> Option<Result<(NewCard, Making), WhyNot>> {
    let item = board.item(id).filter(|item| is_due(item, back, new_work))?;
    if !item.takes_more(ROOM) {
        return Some(Err((Stays::Full, None)));
    }
    let is_too_long = |text: &str| text.chars().count() > MOST_THERE;
    let stays = [
        (clean(&item.title).is_held, Stays::Password, Field::Title),
        (
            clean_under(&item.title, &item.description).is_held,
            Stays::Password,
            Field::Text,
        ),
        (is_too_long(&item.title), Stays::TooLong, Field::Title),
        (is_too_long(&item.description), Stays::TooLong, Field::Text),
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
            .map(|(id, list, at)| (id.as_str(), list.clone(), *at))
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
        text: item.description.clone(),
        list: list.to_owned(),
        place: place_in(there, &row, (board, back), list, item),
        people: person.map(|person| person.id.clone()).into_iter().collect(),
        labels: tagged.iter().map(|(id, ..)| id.clone()).collect(),
    };
    let known = known_cards(back.tool, board);
    let open = there.cards.iter().map(|card| &card.id);
    let open = open.chain(there.others.iter().map(|row| &row.id));
    let before = open.filter(|id| !known.contains_key(id.as_str())).cloned();
    let making = Making {
        list: card.list.clone(),
        people: card.people.clone(),
        tags: tagged.iter().map(|(_, _, tag)| marks.tag("", tag)).collect(),
        ..Making::of(item, &marks, before.collect())
    };
    Some(Ok((card, making)))
}

/// Of a title on a card of which nobody knows yet which it is.
fn title_of(marks: &Marker, title: &str) -> u64 {
    marks.there("", Field::Title, title)
}

/// The cards that were being made, by their ids: each with the id of its work item and what is remembered of it.
type Found<'a> = BTreeMap<String, (&'a str, &'a Making)>;

/// Which of the cards that no work item has are those that were being made, and what the history says of those that are not among them.
pub(crate) fn found<'a>(
    making: &'a BTreeMap<String, Making>,
    cards: &[&SourceCard],
    told: &[&Told],
    marks: &Marker,
) -> (Found<'a>, Vec<(String, Made)>) {
    let mut all = BTreeMap::new();
    let mut left: Vec<(&String, &Making)> = Vec::new();
    for (item, making) in making {
        match &making.card {
            Some(made) => drop(all.insert(made.id.clone(), (item.as_str(), making))),
            None => left.push((item, making)),
        }
    }
    let own = cards.iter().filter(|card| card.is_own);
    let mut own: Vec<(Instant, &str, &str)> = own
        .map(|card| (card.made_at, card.id.as_str(), card.title.as_str()))
        .chain({ told.iter() }.map(|told| (told.at, told.card.id.as_str(), told.title.as_str())))
        .filter(|(_, id, _)| !all.contains_key(*id))
        .collect();
    own.sort_unstable();
    let can_be = |(at, id, _): &(Instant, &str, &str), making: &Making| making.can_be(id, *at);
    let mut is = Vec::new();
    left.retain(|(item, making)| {
        let is_it =
            |card: &&(Instant, &str, &str)| can_be(card, making) && title_of(marks, card.2) == making.title;
        let Some(id) = own.iter().find(is_it).map(|card| card.1) else {
            return true;
        };
        // It is among both, with the title of then and that of now.
        own.retain(|card| card.1 != id);
        is.push((id, item.as_str(), *making));
        false
    });
    // Its title can have been changed there since. Where that leaves one of each, they are the same.
    if let [(item, making)] = left[..]
        && let Some(card) = own.first()
        && own.iter().all(|other| other.1 == card.1)
        && can_be(card, making)
    {
        is.push((card.1, item.as_str(), making));
    }
    let mut elsewhere = Vec::new();
    for (id, item, making) in is {
        match told.iter().find(|told| told.card.id == id) {
            Some(told) if !cards.iter().any(|card| card.id == id) => {
                elsewhere.push((item.to_owned(), told.card.clone()));
            }
            _ => drop(all.insert(id.to_owned(), (item, making))),
        }
    }
    (all, elsewhere)
}

/// The cards that the server's account made, as [`lost`] wants them.
#[derive(Clone, Debug, Default)]
pub struct Own {
    pub sure: Vec<Told>,
    pub left: Vec<Told>,
    pub taken: BTreeSet<String>,
}

/// The cards of those that were asked for and not answered for, each with its work item, wherever they are by now. `sure` are those that
/// the server's account made on this board. `left` can be: they went to another board and nobody said who made them, or the account
/// made them and they are elsewhere. One of those that has the very title is the one. `taken` are the cards of other boards' work items that
/// do not know them yet.
#[must_use]
pub fn lost(board: &Board, back: &Back<'_>, own: &Own) -> Vec<(String, Made)> {
    let Own { sure, left, taken } = own;
    let (marks, known) = (Marker::new(back.key), known_cards(back.tool, board));
    let is_free =
        |told: &&Told| !known.contains_key(told.card.id.as_str()) && !taken.contains(told.card.id.as_str());
    let sure: Vec<&Told> = sure.iter().filter(is_free).collect();
    let (_, mut all) = found(&back.went.making, &[], &sure, &marks);
    let named = back.went.making.values().filter_map(|one| one.card.as_ref());
    let mut taken: BTreeSet<String> = named.map(|made| made.id.clone()).collect();
    taken.extend(all.iter().map(|(_, made)| made.id.clone()));
    for (id, making) in back.went.making.iter().filter(|(_, one)| one.card.is_none()) {
        if all.iter().any(|(item, _)| item == id) {
            continue;
        }
        let is_it = |told: &&Told| {
            let is_titled = title_of(&marks, &told.title) == making.title;
            is_titled && making.can_be(&told.card.id, told.at) && !taken.contains(&told.card.id)
        };
        if let Some(told) = left.iter().filter(is_free).find(is_it) {
            taken.insert(told.card.id.clone());
            all.push((id.clone(), told.card.clone()));
        }
    }
    all
}

/// What the work items learn whose cards were made on a board that cannot be read any more.
#[derive(Debug, Default)]
pub struct Unread {
    pub files: Vec<File>,
    /// Those that know by now that they have a card, or have another one.
    pub known: BTreeSet<String>,
    /// What tells the comments that do not go there.
    pub stay: BTreeSet<u64>,
}

/// The changes that say of the work items whose cards were made there that they have one, on a board that nobody can read now: each stands as it
/// was made. `own`: the cards that the server's account made there, and those that it made elsewhere, as for [`lost`]. `lists`: the names of the lists there, by their ids.
///
/// # Errors
/// When a change is too large, which one that says so little is not.
pub fn on_unread(
    board: &Board,
    back: &Back<'_>,
    (name, lists): (&str, &BTreeMap<String, String>),
    own: &Own,
) -> Result<Unread, Refused> {
    let marks = Marker::new(back.key);
    let mut out = Unread::default();
    let lost = lost(board, back, own);
    for (id, making) in &back.went.making {
        let its = lost.iter().find(|(item, _)| item == id).map(|(_, made)| made);
        let Some(made) = making.card.as_ref().or(its) else {
            continue;
        };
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
        match learns((board, back.known), (item, making, made), &marks, from) {
            Err(Refused::Full) => {}
            file => out.files.push(file?),
        }
    }
    Ok(out)
}

/// Has a work item know its card, which nobody can read here now, as it was made: whom it was given to and its labels are said as they were
/// then, whatever was changed here since, so that what is another there later is news, and what is another here goes there.
///
/// # Errors
/// When the work item takes no more changes.
pub(crate) fn learns(
    (board, known): (&Board, Option<&KnownAs>),
    (item, making, made): (&Item, &Making, &Made),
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
    write_as(&connection, ("", ""), as_of, ("made", &made.id), |who| {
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
/// is brought again, each is the card of its own work item. `own` as for [`lost`].
///
/// # Errors
/// When a change is too large, which one that says so little is not.
pub fn let_go_of_made(board: &Board, back: &Back<'_>, name: &str, own: &Own) -> Result<Vec<File>, Refused> {
    let mut files = Vec::new();
    let marks = Marker::new(back.key);
    let named = back.went.making.iter();
    let named = named.filter_map(|(id, one)| Some((id.clone(), one.card.clone()?)));
    for (id, made) in &named.chain(lost(board, back, own)).collect::<Vec<_>>() {
        let Some(item) = board.item(id).filter(|item| item.elsewhere.is_none()) else {
            continue;
        };
        let now = gone(made, (back.tool.key, back.connection), (back.board, name), LET_GO);
        let making = &back.went.making[id];
        match learns((board, back.known), (item, making, made), &marks, now) {
            Err(Refused::Full) => {}
            file => files.push(file?),
        }
    }
    Ok(files)
}
