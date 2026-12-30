//! What changed at a board there since it was read last, as changes of the team's board.
//!
//! The tool's history is not followed: it leaves things out, and a call that tells of a change can be lost. What the tool
//! answers now is held against what it answered last. Of that the server keeps no text but a [`Print`] of each card, and
//! what the tool said last of a work item is on the board itself (`brigade_board::elsewhere::Said`). Where a print is as it
//! was, the tool changed nothing, whatever is so here. Without a print the board judges alone.
//!
//! A field that the tool did not change is left as it is here, so what was moved or given to somebody here stands. A text that
//! was changed on both sides stands twice. A card that is merely missing from an answer did not end: the tool has to say so.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::{Fields, MAX_ITEMS, MAX_LISTS, MAX_TAGS};
use brigade_board::elsewhere::{ARCHIVED, DELETED, Elsewhere, MOVED, STANDS_OPEN};
use brigade_board::item::Item;
use brigade_board::lists::List;
use brigade_board::place::Place;
use brigade_board::stands::{DONE, LATER, OPEN};
use brigade_board::text::{line, lower, same_without_case};
use brigade_board::time::Instant;
use brigade_board::write::{File, Refused};
use ring::hmac;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::arrive::{
    Answers, Arrival, CardComes, Here, ListGoes, MOST_CARDS, Settled, Why, arrive_with, is_open, known_cards,
    name_of, note_text, open_lists, signed, tags_of,
};
use crate::lists::Plan;
use crate::source::{Deed, Does, Is, Source, SourceBoard, SourceCard, SourceNote};

/// A field of a card there that can change by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Title,
    Text,
    List,
    Order,
    People,
    Labels,
    /// Its checklists, its date, that it is complete, and how many files it has.
    Added,
    Notes,
}

const PARTS: usize = 8;

/// What tells whether a card is as it was, and nothing of what it says: a keyed hash of each of its fields, as the tool gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Print([u64; PARTS]);

impl Print {
    #[must_use]
    pub fn of(self, part: Part) -> u64 {
        self.0[part as usize]
    }
}

impl Serialize for Print {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let text: String = self.0.iter().map(|part| format!("{part:016x}")).collect();
        to.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Print {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let mut parts = [0; PARTS];
        for (at, part) in parts.iter_mut().enumerate() {
            let digits = text.get(at * 16..(at + 1) * 16);
            let read = digits.and_then(|digits| u64::from_str_radix(digits, 16).ok());
            *part = read.ok_or_else(|| serde::de::Error::custom("no print of a card"))?;
        }
        Ok(Self(parts))
    }
}

/// The prints of the cards of a board, by their ids there.
pub type Prints = BTreeMap<String, Print>;

/// What the server knows of a board that is here.
#[derive(Clone, Copy, Debug)]
pub struct Following<'a> {
    /// The key of the list here for each list there.
    pub goes: &'a BTreeMap<String, String>,
    /// Since when the board is followed.
    pub since: Instant,
    pub prints: &'a Prints,
    /// What the prints are made with.
    pub key: &'a [u8],
    /// The boards that the team follows, by their ids there: a card that went to one of them is told of by that one.
    pub followed: &'a BTreeSet<String>,
}

/// What comes of a look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub files: Vec<File>,
    /// Where the lists there go by now.
    pub goes: BTreeMap<String, String>,
    /// The prints that are others than they were; none for a card that needs none any more. They count once the files are written.
    pub prints: BTreeMap<String, Option<Print>>,
    /// How many cards changed.
    pub cards: usize,
    /// The cards that are open here and that nothing was said of. None of them is judged: each has to be asked for by itself.
    pub unsure: Vec<String>,
}

impl Changes {
    /// Whether there is nothing to write and nothing to remember.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.prints.is_empty()
    }
}

/// The parts of what is hashed, each behind its length, so that two texts are never one.
struct Hashing(hmac::Context);

impl Hashing {
    fn new(key: &hmac::Key, card: &str, part: Part) -> Self {
        let mut hashing = Self(hmac::Context::with_key(key));
        hashing.0.update(&[part as u8]);
        hashing.text(card);
        hashing
    }

    fn text(&mut self, text: &str) {
        self.number(text.len() as u64);
        self.0.update(text.as_bytes());
    }

    fn number(&mut self, number: u64) {
        self.0.update(&number.to_be_bytes());
    }

    fn end(self) -> u64 {
        let mut first = [0; 8];
        first.copy_from_slice(&self.0.sign().as_ref()[..8]);
        u64::from_be_bytes(first)
    }
}

/// The print of a card as the tool gave it. Who is on the team's board counts for its people and its comments, because somebody
/// who comes to it later brings theirs along.
fn print(key: &hmac::Key, card: &SourceCard, notes: &[&SourceNote], members: &BTreeSet<&str>) -> Print {
    let hashed = |part: Part, says: &dyn Fn(&mut Hashing)| {
        let mut hashing = Hashing::new(key, &card.id, part);
        says(&mut hashing);
        hashing.end()
    };
    let time = |to: &mut Hashing, at: Instant| {
        to.number(at.seconds.cast_unsigned());
        to.number(u64::from(at.nanos));
    };
    let is_member = |id: &str| u64::from(members.contains(id));
    let mut parts = [0; PARTS];
    parts[Part::Title as usize] = hashed(Part::Title, &|to| to.text(&card.title));
    // What stands under a heading that asks for a password is left out, so the title counts for the text too.
    parts[Part::Text as usize] = hashed(Part::Text, &|to| {
        to.text(&card.title);
        to.text(&card.text);
    });
    parts[Part::List as usize] = hashed(Part::List, &|to| to.text(&card.list));
    parts[Part::Order as usize] = hashed(Part::Order, &|to| {
        to.text(&card.list);
        to.number(card.order);
    });
    parts[Part::People as usize] = hashed(Part::People, &|to| {
        for id in &card.people {
            to.text(id);
            to.number(is_member(id));
        }
    });
    parts[Part::Labels as usize] = hashed(Part::Labels, &|to| {
        for label in &card.labels {
            to.text(&label.name);
            to.text(&label.colour);
        }
    });
    parts[Part::Added as usize] = hashed(Part::Added, &|to| {
        for list in card.checklists.iter().filter(|list| !list.items.is_empty()) {
            to.text(&list.name);
            to.number(list.items.len() as u64);
            for item in &list.items {
                to.text(&item.text);
                to.number(u64::from(item.is_done));
            }
        }
        time(to, card.due.unwrap_or_default());
        to.number(u64::from(card.is_complete));
        to.number(card.files as u64);
        to.text(&card.title);
    });
    parts[Part::Notes as usize] = hashed(Part::Notes, &|to| {
        to.number(card.comments as u64);
        for note in notes {
            to.text(&note.id);
            to.text(&note.text);
            to.number(is_member(&note.by.id));
        }
    });
    Print(parts)
}

/// Says what changed at a board there: `source` has that one board, with all its cards, or with some and of the others where they
/// stand.
///
/// Whoever is new on the board has to be on the team's board before, or is named on their cards alone.
///
/// # Errors
/// When the board refuses a change for another reason than that a work item takes no more, which leaves none of them written.
pub fn follow(source: &Source, here: &Here<'_>, following: &Following<'_>) -> Result<Changes, Refused> {
    let [board] = &source.boards[..] else {
        return Ok(Changes::default());
    };
    let key = hmac::Key::new(hmac::HMAC_SHA256, following.key);
    let members: BTreeSet<&str> = board.people.iter().map(|person| person.id.as_str()).collect();
    let mut notes: BTreeMap<&str, Vec<&SourceNote>> = BTreeMap::new();
    for note in board.notes.iter().filter(|note| !note.is_own) {
        notes.entry(&note.card).or_default().push(note);
    }
    let known = known_cards(source.tool, here.board);
    let open = open_lists(board);
    let mut look = Look {
        source,
        board,
        here,
        following,
        known,
        notes,
        judged: BTreeMap::new(),
    };
    for card in board
        .cards
        .iter()
        .filter(|card| card.is == Is::Work && is_open(card, &open))
    {
        let its = look.notes_of(&card.id);
        let now = print(&key, card, its, &members);
        let had = following.prints.get(&card.id).copied();
        let is_followed = look.known.get(card.id.as_str()).is_some_and(|item| {
            let from = item.elsewhere.as_ref();
            from.is_some_and(|from| {
                from.stands == STANDS_OPEN && from.board_id == board.id && from.connection == here.connection
            })
        });
        if had != Some(now) || !is_followed {
            look.judged.insert(&card.id, (card, had, now));
        }
    }
    look.changes()
}

/// A card that is open there no more, with what changes for it.
type Ended = (String, Vec<File>);

/// A card as it is there now, its print of before and that of now.
type Judged<'a> = (&'a SourceCard, Option<Print>, Print);

struct Look<'a> {
    source: &'a Source,
    board: &'a SourceBoard,
    here: &'a Here<'a>,
    following: &'a Following<'a>,
    known: BTreeMap<&'a str, &'a Item>,
    /// The comments of each card, but for our own, the oldest first.
    notes: BTreeMap<&'a str, Vec<&'a SourceNote>>,
    /// The open cards that are others than they were, by their ids.
    judged: BTreeMap<&'a str, Judged<'a>>,
}

/// Where the lists go, and those that the board has then.
struct Lists {
    goes: BTreeMap<String, String>,
    then: Vec<List>,
    is_changed: bool,
}

/// What one person changed of a work item at once.
#[derive(Default)]
struct Step<'a> {
    by: Option<&'a Deed>,
    set: Fields,
    /// What it changes of where the work item comes from, in this order.
    from: Vec<From>,
}

/// One of the things that are told together of where a work item comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum From {
    List,
    People,
    Tags,
    Added,
    Stands,
}

impl From {
    /// Takes it over from how it is now.
    fn take(self, now: &Elsewhere, into: &mut Elsewhere) {
        match self {
            Self::List => {
                into.list.clone_from(&now.list);
                into.board.clone_from(&now.board);
                into.board_id.clone_from(&now.board_id);
            }
            Self::People => into.people.clone_from(&now.people),
            Self::Tags => into.tags.clone_from(&now.tags),
            Self::Added => {
                into.added.clone_from(&now.added);
                (into.files, into.comments_left) = (now.files, now.comments_left);
                (into.number, into.link) = (now.number, now.link.clone());
            }
            Self::Stands => {
                into.stands.clone_from(&now.stands);
                into.connection.clone_from(&now.connection);
            }
        }
    }
}

impl<'a> Look<'a> {
    fn notes_of(&self, card: &str) -> &[&'a SourceNote] {
        self.notes.get(card).map(Vec::as_slice).unwrap_or_default()
    }

    /// The last that somebody did to a card of one of these kinds.
    fn deed(&self, card: &str, does: &[Does]) -> Option<&'a Deed> {
        let mut last = self.board.deeds.iter().rev();
        last.find(|deed| deed.card == card && does.contains(&deed.does))
    }

    /// The cards that are new here, as many as there is room for.
    fn leave_what_has_no_room(&mut self) {
        let on_board = self.here.board.items().count();
        let room = MOST_CARDS
            .saturating_sub(self.known.len())
            .min(MAX_ITEMS.saturating_sub(on_board));
        let (known, mut new) = (&self.known, 0);
        self.judged.retain(|id, _| {
            known.contains_key(id) || {
                new += 1;
                new <= room
            }
        });
    }

    /// Where each list there goes. One that is new there goes to the one here of its name or gets one of its own, once a card that
    /// changed is in it: a list that somebody took off the board here does not come back by itself.
    fn lists(&self) -> Lists {
        let lists = &self.here.board.lists;
        let is_moved = |card: &&SourceCard| {
            let known = self.known.get(card.id.as_str());
            let (_, had, now) = self.judged[card.id.as_str()];
            known.is_none() || had.is_none_or(|had| had.of(Part::List) != now.of(Part::List))
        };
        let needed: BTreeSet<&str> = self
            .judged
            .values()
            .map(|(card, ..)| *card)
            .filter(is_moved)
            .map(|card| card.list.as_str())
            .collect();
        let mut goes = self.following.goes.clone();
        let mut then = lists.current.clone();
        let mut is_changed = false;
        let mut before: Option<String> = None;
        for list in self.board.lists.iter().filter(|list| !list.is_archived) {
            let is_here = |key: &String| then.iter().any(|had| had.key == *key);
            if !goes.get(&list.id).is_some_and(is_here) && needed.contains(list.id.as_str()) {
                let name = name_of(&list.name, brigade_board::change::MAX_LIST_NAME, "List");
                let named = then.iter().find(|had| same_without_case(&had.name, &name));
                let key = if let Some(named) = named {
                    named.key.clone()
                } else if then.len() < MAX_LISTS
                    && let Ok(new) = lists.named(&[&name])
                    && let Some(new) = new.into_iter().next().filter(|new| {
                        // Its key or its name can be that of a list that was made in this look.
                        !then.iter().any(|had| {
                            had.key == new.key || lower(&had.name) == new.key || lower(&new.name) == had.key
                        })
                    })
                {
                    let behind = then.iter().position(|had| Some(&had.key) == before.as_ref());
                    let key = new.key.clone();
                    then.insert(behind.map_or(0, |at| at + 1), new);
                    is_changed = true;
                    key
                } else {
                    // There is no room for one of its own, so its cards are where those of the list before it are.
                    let first = then.iter().find(|list| !list.hidden).or(then.first());
                    let Some(key) = before.clone().or_else(|| first.map(|list| list.key.clone())) else {
                        continue;
                    };
                    key
                };
                goes.insert(list.id.clone(), key);
            }
            before = goes
                .get(&list.id)
                .filter(|key| then.iter().any(|had| had.key == **key))
                .cloned()
                .or(before);
        }
        Lists {
            goes,
            then,
            is_changed,
        }
    }

    /// The cards that are others than they were, as they would come now: the same code reads a card that is new and one that is
    /// here.
    fn arrival(&self, lists: &Lists) -> Arrival {
        let judged = |card: &&SourceCard| self.judged.contains_key(card.id.as_str());
        let board = SourceBoard {
            cards: self.board.cards.iter().filter(judged).cloned().collect(),
            notes: self
                .board
                .notes
                .iter()
                .filter(|note| self.judged.contains_key(note.card.as_str()))
                .cloned()
                .collect(),
            gone: Vec::new(),
            deeds: Vec::new(),
            ..self.board.clone()
        };
        let there = self.board.lists.iter().filter(|list| !list.is_archived);
        let goes = there.map(|list| ListGoes {
            board: self.board.id.clone(),
            id: list.id.clone(),
            name: name_of(&list.name, brigade_board::change::MAX_LIST_NAME, "List"),
            cards: 0,
            to: lists.goes.get(&list.id).cloned(),
            new: false,
            by: None,
            named: false,
        });
        let settled = Settled {
            plan: Plan {
                goes: goes.collect(),
                lists: lists.then.clone(),
                is_changed: lists.is_changed,
                ..Plan::default()
            },
            // Of all its labels, so that two that would come to one tag are told apart as they were.
            tags: tags_of(&[self.board]),
            since: self.following.since,
        };
        let source = Source {
            tool: self.source.tool,
            boards: vec![board],
        };
        arrive_with(&source, self.here, &Answers::default(), true, Some(settled))
    }

    fn changes(mut self) -> Result<Changes, Refused> {
        self.leave_what_has_no_room();
        let lists = self.lists();
        let mut arrival = self.arrival(&lists);
        let unread: BTreeSet<i64> = arrival
            .left
            .iter()
            .filter(|left| left.why == Why::Unread)
            .filter_map(|left| left.card)
            .collect();
        let cards = std::mem::take(&mut arrival.cards);
        let mut out = Changes {
            files: arrival.files(self.here.board)?,
            goes: lists.goes.clone(),
            ..Changes::default()
        };
        let mut places = self.places(&cards, &lists);
        for mut card in cards {
            let id = card.elsewhere.id.clone();
            let (raw, had, now) = self.judged[id.as_str()];
            let place = places.remove(&id);
            let files = if let Some(item) = self.known.get(id.as_str()).copied() {
                // What is known of a card over whose texts there was a fault is what it said before.
                if unread.contains(&card.number) {
                    Vec::new()
                } else {
                    let files = self.changed(&arrival, item, (&card, raw), (had, now), place);
                    let Some(files) = or_full(files)? else { continue };
                    files
                }
            } else {
                card.fields.place = place;
                arrival.comes(self.here.board, &card)?
            };
            out.cards += usize::from(!files.is_empty());
            out.files.extend(files);
            if had != Some(now) {
                out.prints.insert(id, Some(now));
            }
        }
        // Those that nobody moved and that are not in the order there all the same, as after a look that had no room for one.
        for (card, place) in places {
            let Some(item) = self.known.get(card.as_str()) else {
                continue;
            };
            let step = Step {
                set: Fields {
                    place: Some(place),
                    ..Fields::default()
                },
                ..Step::default()
            };
            let now = item.elsewhere.clone().unwrap_or_default();
            if let Some(files) = or_full(self.write_steps(&arrival, item, vec![step], &now))? {
                out.files.extend(files);
            }
        }
        let (ended, unsure) = self.ended(&arrival, &lists)?;
        out.unsure = unsure;
        for (card, files) in ended {
            out.cards += usize::from(!files.is_empty());
            out.files.extend(files);
            out.prints.insert(card, None);
        }
        Ok(out)
    }

    /// The key of the list that a card is in here then: another one only where it was moved there.
    fn list_then<'b>(&self, card: &'b CardComes) -> (&'b str, bool) {
        let to = card.fields.list.as_deref().unwrap_or_default();
        let is_moved = self.known.get(card.elsewhere.id.as_str()).is_none_or(|item| {
            let (_, had, now) = self.judged[card.elsewhere.id.as_str()];
            is_changed((had, now), Part::List, item.said.list == to)
        });
        (to, is_moved)
    }

    /// The cards that are open there and are work, with the list of each, in their order.
    fn standing(&self) -> Vec<(&'a str, &'a str)> {
        let open = open_lists(self.board);
        let work = self.board.cards.iter();
        let work = work.filter(|card| card.is == Is::Work && is_open(card, &open));
        let work = work.map(|card| (card.id.as_str(), card.list.as_str()));
        if self.board.others.is_empty() {
            return work.collect();
        }
        let lists = self.board.lists.iter().map(|list| list.id.as_str());
        let nth: BTreeMap<&str, usize> = lists.zip(0..).collect();
        let read = self.board.cards.iter();
        let read: BTreeMap<&str, u64> = read.map(|card| (card.id.as_str(), card.order)).collect();
        let others = self.board.others.iter();
        let others = others.filter(|row| !read.contains_key(row.id.as_str()));
        let mut all: Vec<_> = work
            .map(|(id, list)| (nth.get(list), read[id], id, list))
            .chain(others.map(|row| {
                (
                    nth.get(row.list.as_str()),
                    row.order,
                    row.id.as_str(),
                    row.list.as_str(),
                )
            }))
            .collect();
        all.sort_unstable();
        all.into_iter().map(|(_, _, id, list)| (id, list)).collect()
    }

    /// The places of the cards that are not where they were in the order there, in the lists that something changed in: each
    /// between its neighbours there. A card that was moved to another list here is in no such row.
    fn places(&self, cards: &[CardComes], lists: &Lists) -> BTreeMap<String, Place> {
        let mut coming: BTreeMap<&str, (&CardComes, bool)> = BTreeMap::new();
        let mut keys: BTreeSet<&str> = BTreeSet::new();
        for card in cards {
            let id = card.elsewhere.id.as_str();
            let (_, had, now) = self.judged[id];
            let (to, is_moved) = self.list_then(card);
            if is_moved || had.is_none_or(|had| had.of(Part::Order) != now.of(Part::Order)) {
                keys.insert(to);
            }
            coming.insert(id, (card, is_moved));
        }
        let mut rows: BTreeMap<&str, Vec<InRow<'_>>> = BTreeMap::new();
        for (id, list) in self.standing() {
            let Some(key) = lists.goes.get(list).filter(|key| keys.contains(key.as_str())) else {
                continue;
            };
            let one = coming.get(id);
            let is_moved = one.is_some_and(|(_, is_moved)| *is_moved);
            let (item, standing) = match (self.known.get(id), one) {
                (Some(item), _) if is_moved => (item.id.as_str(), None),
                (Some(item), _) if item.list == *key && item.said.list == *key => {
                    (item.id.as_str(), item.standing_there())
                }
                (None, Some(_)) => ("", None),
                _ => continue,
            };
            let is_as_it_was = self.judged.get(id).is_none_or(|(_, had, now)| {
                had.is_some_and(|had| had.of(Part::Order) == now.of(Part::Order))
            });
            rows.entry(key).or_default().push(InRow {
                card: id,
                item,
                standing,
                is_as_it_was,
            });
        }
        let mut places = BTreeMap::new();
        for (key, row) in rows {
            let keep = kept(&row);
            let mut lo = String::new();
            for (at, one) in row.iter().enumerate() {
                if let Some(standing) = one.standing.as_ref().filter(|_| keep.contains(&at)) {
                    lo.clone_from(standing);
                    continue;
                }
                let hi = keep
                    .range(at..)
                    .next()
                    .and_then(|at| row[*at].standing.as_deref());
                let Some(point) = self.here.board.point_between(&lo, hi.unwrap_or_default()) else {
                    continue;
                };
                lo = format!("{point}{}", one.item);
                let place = Place {
                    list: key.to_owned(),
                    at: point,
                };
                places.insert(one.card.to_owned(), place);
            }
        }
        places
    }

    /// What changed of a card that is here.
    fn changed(
        &self,
        arrival: &Arrival,
        item: &Item,
        (card, raw): (&CardComes, &SourceCard),
        (had, now): (Option<Print>, Print),
        place: Option<Place>,
    ) -> Result<Vec<File>, Refused> {
        let of = (had, now);
        let (said, fields, from) = (&item.said, &card.fields, &card.elsewhere);
        let was = item.elsewhere.clone().unwrap_or_default();
        let mut steps: Vec<Step<'_>> = Vec::new();
        let mut step = |does: &[Does], set: Fields, from: &[From]| {
            steps.push(Step {
                by: self.deed(&raw.id, does),
                set,
                from: from.to_vec(),
            });
        };

        // It is open there, whatever was said of it here since.
        if was.stands != STANDS_OPEN || was.connection != from.connection {
            let is_theirs = item.state != OPEN && item.state != LATER && item.state == said.state;
            let state = is_theirs.then(|| OPEN.to_owned());
            let set = Fields {
                state,
                ..Fields::default()
            };
            step(&[Does::Opens], set, &[From::Stands]);
        }
        let title = fields.title.as_deref().unwrap_or_default();
        let is_said = said.title.is(title);
        if is_changed(of, Part::Title, is_said) && !(is_said && item.title == title) {
            let set = Fields {
                title: Some(title.to_owned()),
                ..Fields::default()
            };
            step(&[Does::Titles], set, &[]);
        }
        let text = fields.description.as_deref().unwrap_or_default();
        let is_said = said.description.is(text);
        if is_changed(of, Part::Text, is_said) && !(is_said && item.description == text) {
            let set = Fields {
                description: Some(text.to_owned()),
                ..Fields::default()
            };
            step(&[Does::Describes], set, &[]);
        }
        let (to, is_moved) = self.list_then(card);
        let is_moved = is_moved && !(said.list == to && item.list == to);
        if is_moved || place.is_some() || was.board_id != from.board_id {
            let set = Fields {
                list: is_moved.then(|| to.to_owned()),
                place,
                ..Fields::default()
            };
            step(&[Does::Moves], set, &[From::List]);
        } else if is_changed(of, Part::List, true) {
            step(&[Does::Moves], Fields::default(), &[From::List]);
        }
        let ids = |of: &Elsewhere| of.people.iter().map(|one| one.id.clone()).collect::<Vec<_>>();
        if is_changed(of, Part::People, ids(&was) == ids(from)) {
            let to = fields.assignee_id.clone().unwrap_or_default();
            let is_given = !(to == said.assignee_id && to == item.assignee_id);
            let set = Fields {
                assignee: is_given.then(|| fields.assignee.clone().unwrap_or_default()),
                assignee_id: is_given.then_some(to),
                ..Fields::default()
            };
            step(&[Does::Gives], set, &[From::People]);
        }
        if is_changed(of, Part::Labels, same_tags(&was.tags, &from.tags)) {
            let tags = tags_then(&item.tags, &was.tags, &from.tags);
            let set = Fields {
                tags: (tags != item.tags).then_some(tags),
                ..Fields::default()
            };
            step(&[], set, &[From::Tags]);
        }
        if is_changed(of, Part::Added, was.added == from.added) {
            // Which of the two it was the history does not say, so the last of them did it.
            step(&[Does::Ticks, Does::Dates], Fields::default(), &[From::Added]);
        }
        let mut files = self.write_steps(arrival, item, steps, from)?;
        if had.is_none_or(|had| had.of(Part::Notes) != now.of(Part::Notes)) {
            let more = files.len();
            files.extend(self.notes_then(arrival, item, (card, raw), more)?);
        }
        Ok(files)
    }

    /// One change for each person who did something, in the order in which they did it.
    fn write_steps(
        &self,
        arrival: &Arrival,
        item: &Item,
        mut steps: Vec<Step<'_>>,
        now: &Elsewhere,
    ) -> Result<Vec<File>, Refused> {
        let read_at = self.here.read_at;
        let at = |step: &Step<'_>| step.by.map_or(read_at, |deed| deed.at.min(read_at));
        // What nobody is known to have done comes last.
        steps.sort_by_key(|step| (step.by.is_none(), at(step)));
        let mut files = Vec::new();
        let mut from = item.elsewhere.clone().unwrap_or_default();
        let mut steps = steps.into_iter().peekable();
        while let Some(mut step) = steps.next() {
            let who = |step: &Step<'_>| step.by.map(|deed| deed.by.id.clone());
            while let Some(next) = steps.next_if(|next| who(next) == who(&step)) {
                step.by = next.by;
                step.set = both(step.set, next.set);
                step.from.extend(next.from);
            }
            let mut then = from.clone();
            // Only what is known of it already is told anew: a card that was let go of has all of it.
            for one in &step.from {
                one.take(now, &mut then);
            }
            if then != from {
                step.set.elsewhere = Some(then.clone());
                from = then;
            }
            if step.set == Fields::default() {
                continue;
            }
            let (by, by_id) = step.by.map_or((String::new(), String::new()), |deed| {
                (signed(&deed.by, self.source.tool), deed.by.id.clone())
            });
            let (at, more) = (at(&step), files.len());
            let id = format!("{}:{}", from.id, extent(item) + more);
            let file = arrival.write((&by, ""), at, ("change", &id), |who| {
                who.change_there(item, more, step.set, arrival.theirs("", &by_id, at))
            });
            files.push(file?);
        }
        Ok(files)
    }

    /// The comments that are new, those that say something else, and those that were deleted.
    fn notes_then(
        &self,
        arrival: &Arrival,
        item: &Item,
        (card, raw): (&CardComes, &SourceCard),
        more: usize,
    ) -> Result<Vec<File>, Refused> {
        let there = self.notes_of(&raw.id);
        let here = |id: &str| {
            item.comments.iter().find(|had| {
                let theirs = had.theirs.as_ref();
                theirs.is_some_and(|theirs| theirs.tool == self.source.tool.key && theirs.id == id)
            })
        };
        let heading = line(&raw.title);
        let mut files: Vec<File> = Vec::new();
        for note in there {
            let Some(had) = here(&note.id) else {
                let Some(new) = card.notes.iter().find(|new| new.id == note.id) else {
                    continue;
                };
                files.push(arrival.write((&new.by, ""), new.at, ("note", &new.id), |who| {
                    let theirs = arrival.theirs(&new.id, &new.by_id, new.at);
                    who.comment_on(item, more + files.len(), &new.text, theirs)
                })?);
                continue;
            };
            let text = crate::apart::apart(|| note_text(&heading, &note.text).0);
            let Some(text) = text.filter(|text| *text != had.text) else {
                continue;
            };
            let at = note
                .changed_at
                .unwrap_or(self.here.read_at)
                .min(self.here.read_at);
            let id = format!("{}:{}", note.id, extent(item) + more + files.len());
            let by = signed(&note.by, self.source.tool);
            files.push(arrival.write((&by, ""), at, ("note then", &id), |who| {
                let theirs = arrival.theirs(&note.id, &note.by.id, at);
                who.comment_on(item, more + files.len(), &text, theirs)
            })?);
        }
        // One is gone only where the tool gave all that it says there are.
        let is_whole = there.len() >= raw.comments;
        let gone = item.comments.iter().filter_map(|had| had.theirs.as_ref());
        let gone = gone.filter(|theirs| {
            let is_there = there.iter().any(|note| note.id == theirs.id);
            theirs.tool == self.source.tool.key && !theirs.id.is_empty() && !theirs.deleted && !is_there
        });
        for had in gone.filter(|_| is_whole) {
            let id = format!("{}:{}", had.id, extent(item) + more + files.len());
            files.push(
                arrival.write(("", ""), self.here.read_at, ("note then", &id), |who| {
                    let mut theirs = arrival.theirs(&had.id, "", self.here.read_at);
                    theirs.deleted = true;
                    who.comment_on(item, more + files.len(), "", theirs)
                })?,
            );
        }
        Ok(files)
    }

    /// The cards that were open there and are no more, each with its changes, and those that nothing was said of.
    fn ended(&self, arrival: &Arrival, lists: &Lists) -> Result<(Vec<Ended>, Vec<String>), Refused> {
        let open = open_lists(self.board);
        let gone = self.board.gone.iter().map(|gone| (gone.card.as_str(), gone));
        let gone: BTreeMap<&str, _> = gone.collect();
        let there = self.board.cards.iter().filter(|card| card.is == Is::Work);
        let there: BTreeMap<&str, &SourceCard> = there.map(|card| (card.id.as_str(), card)).collect();
        let finished = self.here.board.finished_list().map(|list| list.key.as_str());
        let is_finished = |key: Option<&str>| key.is_some() && key == finished;
        let said_of = self.board.cards.iter().map(|card| card.id.as_str());
        let others = self.board.others.iter().map(|row| row.id.as_str());
        let said_of: BTreeSet<&str> = said_of.chain(others).collect();
        let (mut all, mut unsure) = (Vec::new(), Vec::new());
        for (id, item) in &self.known {
            let Some(was) = item
                .elsewhere
                .as_ref()
                .filter(|was| was.board_id == self.board.id && was.connection == self.here.connection)
            else {
                continue;
            };
            let mut now = was.clone();
            let mut does = &[Does::Removes][..];
            if let Some(gone) = gone.get(id).filter(|_| !said_of.contains(id)) {
                match &gone.to {
                    Some((board, _)) if self.following.followed.contains(board) => continue,
                    Some((_, name)) => {
                        MOVED.clone_into(&mut now.stands);
                        now.board = name_of(name, brigade_board::elsewhere::MAX_NAME, "");
                        now.list.clear();
                    }
                    None => DELETED.clone_into(&mut now.stands),
                }
            } else if there.get(id).is_some_and(|card| !is_open(card, &open)) {
                ARCHIVED.clone_into(&mut now.stands);
                does = &[Does::Archives];
            } else {
                if was.stands == STANDS_OPEN && !said_of.contains(id) {
                    unsure.push((*id).to_owned());
                }
                continue;
            }
            if now.stands == was.stands || was.stands == brigade_board::elsewhere::LET_GO {
                continue;
            }
            let list = there.get(id).and_then(|card| lists.goes.get(&card.list));
            let is_done = is_finished(Some(&item.list)) || is_finished(list.map(String::as_str));
            // Somebody here worked on it, so that it was deleted there does not end it here.
            let is_ours = item.history.iter().any(|event| event.theirs.is_none());
            let ends = (item.state == OPEN || item.state == LATER) && !(now.stands == DELETED && is_ours);
            let set = Fields {
                state: (ends && is_done).then(|| DONE.to_owned()),
                closed: (ends && !is_done).then_some(true),
                ..Fields::default()
            };
            let step = Step {
                by: self.deed(id, does),
                set,
                from: vec![From::Stands, From::List],
            };
            let files = self.write_steps(arrival, item, vec![step], &now);
            if let Some(files) = or_full(files)? {
                all.push(((*id).to_owned(), files));
            }
        }
        Ok((all, unsure))
    }
}

/// How many changes a work item has.
fn extent(item: &Item) -> usize {
    item.changes()
}

/// A work item that takes no more changes keeps what it has, and is looked at again.
fn or_full<T>(done: Result<T, Refused>) -> Result<Option<T>, Refused> {
    match done {
        Err(Refused::Full) => Ok(None),
        done => done.map(Some),
    }
}

/// Whether the tool changed a part: by the prints, or, without one of before, by whether it says what it said last.
fn is_changed((had, now): (Option<Print>, Print), part: Part, is_said: bool) -> bool {
    had.map_or(!is_said, |had| had.of(part) != now.of(part))
}

/// What two changes of one person set, which never set the same.
fn both(one: Fields, other: Fields) -> Fields {
    Fields {
        title: one.title.or(other.title),
        description: one.description.or(other.description),
        list: one.list.or(other.list),
        place: one.place.or(other.place),
        assignee: one.assignee.or(other.assignee),
        assignee_id: one.assignee_id.or(other.assignee_id),
        tags: one.tags.or(other.tags),
        state: one.state.or(other.state),
        closed: one.closed.or(other.closed),
        ..Fields::default()
    }
}

fn has(tags: &[String], tag: &str) -> bool {
    tags.iter().any(|had| same_without_case(had, tag))
}

fn same_tags(one: &[String], other: &[String]) -> bool {
    one.len() == other.len() && one.iter().all(|tag| has(other, tag))
}

/// The tags of a work item once those that were taken off there are off and those that were put on there are on. One that was put on
/// or taken off here is left as it is.
fn tags_then(here: &[String], was: &[String], now: &[String]) -> Vec<String> {
    let is_off = |tag: &str| has(was, tag) && !has(now, tag);
    let mut then: Vec<String> = here.iter().filter(|tag| !is_off(tag)).cloned().collect();
    for tag in now {
        if !has(was, tag) && !has(&then, tag) && then.len() < MAX_TAGS {
            then.push(tag.clone());
        }
    }
    then
}

/// A card in its list's order there.
struct InRow<'a> {
    card: &'a str,
    /// Its work item's id, empty for one that is new.
    item: &'a str,
    /// Where the tool put it last, for one that was in that list.
    standing: Option<String>,
    /// Whether the tool orders it as it did, so that others were moved about it.
    is_as_it_was: bool,
}

/// Which of a row keep their places: first those that nobody moved, as they stand to each other, and between them those that fit
/// where they are all the same, as when the tool numbers a whole list anew.
fn kept(row: &[InRow<'_>]) -> BTreeSet<usize> {
    let of = |is_as_it_was: bool, from: usize, to: usize, lo: &str, hi: &str| {
        let row = row.iter().enumerate().take(to).skip(from);
        let row = row.filter(|(_, one)| one.is_as_it_was == is_as_it_was);
        let row = row.filter_map(|(at, one)| Some((at, one.standing.as_deref()?)));
        let fits = |standing: &str| standing > lo && (hi.is_empty() || standing < hi);
        in_order(&row.filter(|(_, standing)| fits(standing)).collect::<Vec<_>>())
    };
    let mut kept = of(true, 0, row.len(), "", "");
    let ends: Vec<usize> = kept.iter().copied().collect();
    let standing = |at: usize| row[at].standing.as_deref().unwrap_or_default();
    for nth in 0..=ends.len() {
        let before = nth.checked_sub(1).map(|nth| ends[nth]);
        let (from, lo) = before.map_or((0, ""), |at| (at + 1, standing(at)));
        let (to, hi) = ends.get(nth).map_or((row.len(), ""), |at| (*at, standing(*at)));
        kept.extend(of(false, from, to, lo, hi));
    }
    kept
}

/// The most of these that stand in their order: the longest row that only goes up.
fn in_order(row: &[(usize, &str)]) -> BTreeSet<usize> {
    // The last of the best row of each length, and the one before each.
    let (mut ends, mut before): (Vec<usize>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
    for (nth, (_, standing)) in row.iter().enumerate() {
        let length = ends.partition_point(|end| row[*end].1 < *standing);
        before.push(length.checked_sub(1).map(|last| ends[last]));
        if length == ends.len() {
            ends.push(nth);
        } else {
            ends[length] = nth;
        }
    }
    let mut kept = BTreeSet::new();
    let mut next = ends.last().copied();
    while let Some(nth) = next {
        kept.insert(row[nth].0);
        next = before[nth];
    }
    kept
}

/// What of a work item is another here than on its card: it was changed here, and the card was not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Differs {
    List,
    /// It is ended here and open there.
    Ended,
    Title,
    Text,
    Person,
}

/// A work item that is another here than on its card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Apart<'a> {
    pub id: &'a str,
    pub number: i64,
    pub title: &'a str,
    /// The name of its list here, and of the card's there.
    pub here: &'a str,
    pub there: &'a str,
    pub state: &'a str,
    pub what: Vec<Differs>,
}

/// How a work item differs from its card, as the tool said that last; none where it does not, or its card is followed no more.
#[must_use]
pub fn differs(item: &Item) -> Option<Apart<'_>> {
    let from = item
        .elsewhere
        .as_ref()
        .filter(|from| from.stands == STANDS_OPEN)?;
    let said = &item.said;
    let is_open = item.state == OPEN || item.state == LATER;
    let what = [
        (
            is_open && !said.list.is_empty() && said.list != item.list,
            Differs::List,
        ),
        (!is_open, Differs::Ended),
        (!said.title.is(&item.title), Differs::Title),
        (!said.description.is(&item.description), Differs::Text),
        (said.assignee_id != item.assignee_id, Differs::Person),
    ];
    let what: Vec<Differs> = what
        .into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, what)| what)
        .collect();
    (!what.is_empty()).then(|| Apart {
        id: &item.id,
        number: item.number,
        title: &item.title,
        here: &item.list_name,
        there: &from.list,
        state: &item.state,
        what,
    })
}

/// Something that came from the tool: a change of a work item, or a comment on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CameIn<'a> {
    pub id: &'a str,
    pub number: i64,
    pub title: &'a str,
    pub at: Instant,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub by: &'a str,
    /// Where it was done, and by whom there.
    pub theirs: &'a brigade_board::elsewhere::Theirs,
    pub what: &'a str,
}

/// The last `most` things that came from the tool after the boards were brought, the newest first.
#[must_use]
pub fn came_in<'a>(board: &'a Board, tool: &str, most: usize) -> Vec<CameIn<'a>> {
    let is_news = |theirs: &&brigade_board::elsewhere::Theirs| theirs.tool == tool && !theirs.old;
    let mut all = Vec::new();
    for item in board.items().filter(|item| item.elsewhere.is_some()) {
        let one = |at, by: &'a str, theirs, what: &'a str| CameIn {
            id: &item.id,
            number: item.number,
            title: &item.title,
            at,
            by,
            theirs,
            what,
        };
        all.extend(item.history.iter().filter_map(|event| {
            let theirs = event.theirs.as_ref().filter(is_news)?;
            Some(one(event.at, &event.by, theirs, &event.what))
        }));
        all.extend(item.comments.iter().filter_map(|note| {
            let theirs = note.theirs.as_ref().filter(is_news)?;
            Some(one(note.at, &note.by, theirs, "commented"))
        }));
    }
    all.sort_by_key(|one| std::cmp::Reverse((one.at, one.number)));
    all.truncate(most);
    all
}

/// The board as it is with what changed.
#[must_use]
pub fn board_then(board: &Board, files: &[File]) -> Board {
    let mut then = board.clone();
    then.put(
        files
            .iter()
            .map(|file| (file.path.as_str(), file.bytes.as_slice())),
    );
    then
}
