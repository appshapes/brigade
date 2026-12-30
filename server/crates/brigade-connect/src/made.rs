//! Work that was made here, as a card there (work item 762).
//!
//! A card is made for a work item whose own word names the board, or that was made after an owner of the team said that new work goes
//! there too, and never for one of which somebody said that it stays here alone. Whether anything goes to the board at all is asked before
//! this, and right before each request.
//!
//! A tool takes no name of ours for a request, so one that was not answered can have made the card. What is being made is therefore
//! remembered before it is asked for ([`Making`]). The next look tells that card from everybody else's: this server's account made it, at that time
//! or later, and no work item has it. Only when a look finds none some time after is it asked for again.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::elsewhere::{DELETED, Elsewhere, MOVED};
use brigade_board::item::Item;
use brigade_board::stands::OPEN;
use brigade_board::text::same_without_case;
use brigade_board::time::Instant;
use serde::{Deserialize, Serialize};

use crate::arrive::tags_each;
use crate::back::{Back, Field, MOST_THERE, Marker, Row, Stays, is_person, lists_for, place_in};
use crate::follow::CLOCKS;
use crate::source::{Label, SourceBoard, SourceCard};
use crate::withheld::{clean, clean_under};

/// How long after a request that was not answered the card can still come to be there, in seconds.
pub const MADE_WITHIN: i64 = 60;

/// How many changes a work item has to have room for, so that it can say that it has a card: one that could not would leave a card of nobody's.
const ROOM: usize = 10;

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
}

/// What a tool says of a card that it just made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Made {
    pub id: String,
    pub number: i64,
    pub link: String,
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
    let has_room = item.takes_more(ROOM);
    is_asked && has_room && item.elsewhere.is_none() && item.state == OPEN && !item.is_roadmap()
}

/// The work items that are to have a card on that board and that none is being made for, the lowest number first: each by its id, with its
/// number and what tells its words from others.
#[must_use]
pub fn due_new(board: &Board, back: &Back<'_>, new_work: Option<Instant>) -> Vec<(String, i64, u64)> {
    let marks = Marker::new(back.key);
    let mut all: Vec<_> = { board.items() }
        .filter(|item| is_due(item, back, new_work) && !back.went.making.contains_key(&item.id))
        .map(|item| (item.id.clone(), item.number, marks.words(item)))
        .collect();
    all.sort_by_key(|(_, number, _)| *number);
    all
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
    let tagged = tagged.into_iter().filter(|(_, _, tag)| is_tag(tag));
    let card = NewCard {
        title: item.title.clone(),
        text: item.description.clone(),
        list: list.to_owned(),
        place: place_in(there, &row, (board, back), list, item),
        people: person.map(|person| person.id.clone()).into_iter().collect(),
        labels: tagged.map(|(id, ..)| id).collect(),
    };
    let making = Making {
        at: Instant::default(),
        title: title_of(&Marker::new(back.key), &item.title),
        card: None,
    };
    Some(Ok((card, making)))
}

/// Of a title on a card of which nobody knows yet which it is.
fn title_of(marks: &Marker, title: &str) -> u64 {
    marks.there("", Field::Title, title)
}

/// Which of the cards that no work item has are those that were being made, by their ids: each with the id of its work item and what is
/// remembered of it.
pub(crate) fn found<'a>(
    making: &'a BTreeMap<String, Making>,
    cards: &[&SourceCard],
    marks: &Marker,
) -> BTreeMap<String, (&'a str, &'a Making)> {
    let mut all = BTreeMap::new();
    let mut left: Vec<(&String, &Making)> = Vec::new();
    for (item, making) in making {
        match &making.card {
            Some(made) => drop(all.insert(made.id.clone(), (item.as_str(), making))),
            None => left.push((item, making)),
        }
    }
    let mut own: Vec<&SourceCard> = { cards.iter().copied() }
        .filter(|card| card.is_own && !all.contains_key(&card.id))
        .collect();
    own.sort_by(|a, b| (a.made_at, &a.id).cmp(&(b.made_at, &b.id)));
    let is_since = |card: &SourceCard, making: &Making| card.made_at.seconds >= making.at.seconds - CLOCKS;
    left.retain(|(item, making)| {
        let is_it =
            |card: &&SourceCard| is_since(card, making) && title_of(marks, &card.title) == making.title;
        let Some(at) = own.iter().position(is_it) else {
            return true;
        };
        all.insert(own.remove(at).id.clone(), (item.as_str(), *making));
        false
    });
    // Its title can have been changed there since. Where that leaves one of each, they are the same.
    if let ([(item, making)], [card]) = (&left[..], &own[..])
        && is_since(card, making)
    {
        all.insert(card.id.clone(), (item.as_str(), *making));
    }
    all
}

/// Where a work item comes from whose card was taken off the board again before it was read.
pub(crate) fn gone(
    made: &Made,
    (tool, connection): (&str, &str),
    (board, name): (&str, &str),
    is_deleted: bool,
) -> Elsewhere {
    Elsewhere {
        tool: tool.to_owned(),
        connection: connection.to_owned(),
        id: made.id.clone(),
        number: made.number,
        link: made.link.clone(),
        board_id: board.to_owned(),
        board: name.to_owned(),
        stands: if is_deleted { DELETED } else { MOVED }.to_owned(),
        ..Elsewhere::default()
    }
}
