//! What changed at a board there since it was read last, as changes of the team's board.
//!
//! The tool's history is not followed: it leaves things out, and a call that tells of a change can be lost. What the tool
//! answers now is held against what it answered last. Of that the server keeps no text but a [`Print`] of each card, and
//! what the tool said last of a work item is on the board itself (`brigade_board::elsewhere::Said`). Where a print is as it
//! was, the tool changed nothing, whatever is so here. A print counts only beside the changes that the tool had made of the work item
//! when it was taken: a server that ended before it kept a new one, and a copy of another day, leave prints that are of another
//! moment than the board. Without a print the board judges alone.
//!
//! A field that the tool did not change is left as it is here, so what was moved or given to somebody here stands. A text that
//! was changed on both sides stands twice. A card that is merely missing from an answer did not end: the tool has to say so.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::board::TextOf;
use brigade_board::change::{Fields, MAX_ITEMS, MAX_LISTS, MAX_TAGS};
use brigade_board::elsewhere::{
    Added, DELETED, Elsewhere, FOR_SOME, LET_GO, MOVED, STANDS_DONE, STANDS_OPEN, UNREADABLE,
};
use brigade_board::item::Item;
use brigade_board::lists::List;
use brigade_board::place::Place;
use brigade_board::stands::{DONE, DROPPED, LATER, OPEN};
use brigade_board::text::{line, lower, same_without_case};
use brigade_board::time::Instant;
use brigade_board::versions::{Had, Over};
use brigade_board::write::{File, Refused};
use ring::hmac;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::arrive::{
    Answers, Arrival, CardComes, Here, ListGoes, MOST_CARDS, Numbered, Settled, Why, arrive_with, as_here,
    board_name, going_on, id_of, is_open, known_cards, name_of, note_text, open_lists, signed, tags_of,
};
use crate::back::{Field, Marker, Seen, Went, set_at, shows_ours};
use crate::copies::without_copied;
use crate::lists::Plan;
use crate::made::{self, Making};
use crate::numbers;
use crate::releases;
use crate::source::{
    Deed, Does, Gone, How, Is, Kept, Means, NotHere, Piece, Source, SourceBoard, SourceCard, SourceList,
    SourceNote, SourcePerson, Stands, Writers,
};
use crate::withheld::looked_through;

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
pub struct Print {
    parts: [u64; PARTS],
    /// The changes that the tool had made of the work item by then ([`brigade_board::elsewhere::Said::so_far`]).
    beside: u64,
}

impl Print {
    #[must_use]
    pub fn of(self, part: Part) -> u64 {
        self.parts[part as usize]
    }
}

impl Serialize for Print {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let all = self.parts.iter().chain([&self.beside]);
        let text: String = all.map(|part| format!("{part:016x}")).collect();
        to.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Print {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let (mut parts, mut beside) = ([0; PARTS], 0);
        for (at, part) in parts.iter_mut().chain([&mut beside]).enumerate() {
            let digits = text.get(at * 16..(at + 1) * 16);
            let read = digits.and_then(|digits| u64::from_str_radix(digits, 16).ok());
            *part = read.ok_or_else(|| serde::de::Error::custom("no print of a card"))?;
        }
        Ok(Self { parts, beside })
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
    /// What went there of what was changed here.
    pub went: &'a Went,
    /// The cards that can be other work items' of the team: each is left alone until that is settled.
    pub awaited: &'a Awaited,
    /// From when until when the account that reads the board wrote to it for another team, which is somebody else's doing.
    pub for_others: &'a [(Instant, Option<Instant>)],
}

/// The cards of which it is not known yet whose they are, or whose work items do not know them yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Awaited {
    /// When a card was asked for, by the tool's clock, that is not answered for: whatever the account made since can be that one.
    pub since: Option<Instant>,
    /// Those that are not, because an answer was had for them, or they were there before.
    pub known: BTreeSet<String>,
    /// Those that were made for work items on other boards of the team, wherever they are by now.
    pub cards: BTreeSet<String>,
    /// The accounts of the server that can have asked for it, as it has another one by now; nothing where that is not known.
    pub accounts: Option<BTreeSet<String>>,
}

impl Awaited {
    /// Whether nothing is said of a card yet, which was made at that moment. `by`: whoever made it, where that is somebody else than the
    /// account that the server has now.
    #[must_use]
    pub fn has(&self, card: &str, made_at: Instant, by: Option<&SourcePerson>) -> bool {
        let is_ours = |by: &SourcePerson| self.accounts.as_ref().is_none_or(|all| all.contains(&by.id));
        let can_be = |since: Instant| {
            made_at.seconds >= since.seconds - CLOCKS && !self.known.contains(card) && by.is_none_or(is_ours)
        };
        self.cards.contains(card) || self.since.is_some_and(can_be)
    }
}

/// How far the tool's clock can be from the server's, in seconds.
pub const CLOCKS: i64 = 10;

/// How long after a time in which it wrote for another team something of that can still come to be there, in seconds: a request that was
/// on its way, and the clocks.
const LATE: i64 = 30;

/// Whether what the server's account did at a time, it did for another team, which wrote there in `times`.
#[must_use]
pub fn is_for_others(at: Instant, times: &[(Instant, Option<Instant>)]) -> bool {
    let near = |at: Instant, by: i64| Instant {
        seconds: at.seconds + by,
        ..at
    };
    times.iter().any(|(since, until)| {
        near(*since, -CLOCKS) <= at && until.is_none_or(|until| at <= near(until, LATE))
    })
}

/// The same, with what the account did for another team told as that of a person who is on the board. None where it did nothing for one.
#[must_use]
pub fn with_others(source: &Source, times: &[(Instant, Option<Instant>)]) -> Option<Source> {
    let is_others = |at: Instant| is_for_others(at, times);
    // What the server remembers of its own steps has nobody's name on it, and was for this team.
    let is_theirs = |deed: &Deed| !deed.by.id.is_empty() && is_others(deed.at);
    let [board] = &source.boards[..] else { return None };
    let deeds = { board.deeds.iter() }.any(|deed| deed.is_own && is_theirs(deed));

    let cards = { board.cards.iter() }.any(|card| card.is_own && is_others(card.made_at));
    let files = { board.cards.iter() }
        .flat_map(|card| &card.attached)
        .any(|one| one.is_own && is_others(one.at));
    if !deeds && !cards && !files && !board.notes.iter().any(|note| note.is_own && is_others(note.at)) {
        return None;
    }
    let mut source = source.clone();
    let board = &mut source.boards[0];
    for deed in &mut board.deeds {
        deed.is_own &= !is_theirs(deed);
    }

    for card in board.cards.iter_mut().filter(|card| is_others(card.made_at)) {
        card.is_own = false;
    }
    let mut account = None;
    let all = board.cards.iter_mut().flat_map(|card| &mut card.attached);
    for one in all.filter(|one| one.is_own && is_others(one.at)) {
        one.is_own = false;
        // Its name is in the history, as far as that was read.
        let by = board.deeds.iter().map(|deed| &deed.by).find(|by| by.id == one.by);
        account = by.cloned().or_else(|| {
            Some(SourcePerson {
                id: one.by.clone(),
                ..SourcePerson::default()
            })
        });
    }
    for note in board
        .notes
        .iter_mut()
        .filter(|note| note.is_own && is_others(note.at))
    {
        note.is_own = false;
        account = Some(note.by.clone());
    }
    // What somebody writes who is not on the board stays there, unless the tool says itself whose does.
    board
        .people
        .extend(account.filter(|_| source.tool.writers == Writers::OnTheBoard));
    Some(source)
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
    /// The cards that went to another board that is followed, each with that board: it has to be looked at for what they are there.
    pub went: Vec<(String, String)>,
    /// The cards that are open here and that nothing was said of, or that ended and were read in part. None of them is judged: each has
    /// to be asked for by itself.
    pub unsure: Vec<String>,
    /// The cards that can be what was made for another work item: nothing is said of them before that is settled.
    pub left_alone: Vec<String>,
    /// What was seen, by the cards, of what went there: [`Went::sees`] takes it in once the files are written.
    pub seen: BTreeMap<String, Seen>,
    /// The work items that know by now of the card that was made for them.
    pub bound: Vec<String>,
    /// What tells the comments that those had before they had a card: they do not go there.
    pub stay: Vec<u64>,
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
fn print(
    key: &hmac::Key,
    card: &SourceCard,
    (notes, told): (&[&SourceNote], &[(&str, NotHere)]),
    members: &BTreeSet<&str>,
    beside: u64,
) -> Print {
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
    // What a tool does not hand over is in no print, so that one from before is as it was.
    parts[Part::List as usize] = hashed(Part::List, &|to| {
        to.text(&card.list);
        for word in [&card.stands_as, &card.ended_as] {
            if !word.is_empty() {
                to.text(word);
            }
        }
    });
    parts[Part::Order as usize] = hashed(Part::Order, &|to| {
        to.text(&card.list);
        to.number(card.order);
        // None at a tool that has no text for it: a print from before is as it was.
        if !card.rank.is_empty() {
            to.text(&card.rank);
        }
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
        if !card.tags.is_empty() {
            to.number(card.tags.len() as u64);
        }
        for word in &card.tags {
            to.text(&word.name);
            to.text(&word.key);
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
        to.number(u64::from(card.says_done));
        to.number(card.files as u64);
        for one in &card.attached {
            if let Kept::Elsewhere(link) = &one.is {
                to.text(&one.name);
                to.text(link);
            }
        }
        to.text(&card.title);
        if !(card.key.is_empty() && card.lines.is_empty()) {
            to.text(&card.key);
            to.text(&format!("{:?}", card.lines));
        }
    });
    parts[Part::Notes as usize] = hashed(Part::Notes, &|to| {
        to.number(card.comments as u64);
        for note in notes {
            to.text(&note.id);
            to.text(&note.text);
            to.number(is_member(&note.by.id));
        }
        // None at a tool that does not say it itself: a print from before is as it was.
        for (id, why) in told {
            to.text(id);
            to.number(match why {
                NotHere::NoActivePerson => 0,
                NotHere::ForSome => 1,
            });
        }
    });
    Print { parts, beside }
}

/// Says what changed at a board there: `source` has that one board, with all its cards, or with some and of the others where they
/// stand.
///
/// Whoever is new on the board has to be on the team's board before, or is named on their cards alone.
///
/// # Errors
/// When the board refuses a change for another reason than that a work item takes no more, which leaves none of them written.
pub fn follow(source: &Source, here: &Here<'_>, following: &Following<'_>) -> Result<Changes, Refused> {
    let looked = looked_through(source);
    let source = looked.as_ref().unwrap_or(source);
    let without_copied = without_copied(source, here.board);
    let source = without_copied.as_ref().unwrap_or(source);
    let with_others = with_others(source, following.for_others);
    let source = with_others.as_ref().unwrap_or(source);
    let [board] = &source.boards[..] else {
        return Ok(Changes::default());
    };
    let key = hmac::Key::new(hmac::HMAC_SHA256, following.key);
    let members: BTreeSet<&str> = board.people.iter().map(|person| person.id.as_str()).collect();
    let mut notes: BTreeMap<&str, Vec<&SourceNote>> = BTreeMap::new();
    let mut own: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for note in &board.notes {
        if note.is_own {
            own.entry(&note.card).or_default().insert(&note.id);
        } else {
            notes.entry(&note.card).or_default().push(note);
        }
    }
    let mut told: BTreeMap<&str, Vec<(&str, NotHere)>> = BTreeMap::new();
    for one in board.stays.iter().filter(|one| one.is == Piece::Note) {
        told.entry(&one.card).or_default().push((&one.id, one.why));
    }
    let known = known_cards(source.tool, here.board);
    let marks = Marker::new(following.key);
    // One that another work item has by now is that one's.
    let is_its = |(_, making): &(&String, &Making)| !made::is_anothers(here.board, making);
    let made = following.went.making.iter().filter(is_its);
    let made: BTreeMap<String, (&str, &Making)> = made
        .map(|(item, making)| (making.card.id.clone(), (item.as_str(), making)))
        .collect();
    let is_unsettled = |card: &&SourceCard| {
        let is_new = is_known(board, card) && !known.contains_key(card.id.as_str());
        let is_whose = !made.contains_key(&card.id);
        is_new && is_whose && { following.awaited }.has(&card.id, card.made_at, card.made_by.as_ref())
    };
    let left_alone = board.cards.iter().filter(is_unsettled);
    let left_alone: BTreeSet<&str> = left_alone.map(|card| card.id.as_str()).collect();
    let open = open_lists(board);
    let mut look = Look {
        left_alone: left_alone.iter().map(|card| (*card).to_owned()).collect(),
        made,
        source,
        board,
        here,
        following,
        known,
        notes,
        own,
        told,
        marks,
        judged: BTreeMap::new(),
        nowhere: BTreeSet::new(),
    };
    // Of one that was read in part, what is not known of it is no news.
    // One that was made for a work item is its card whatever somebody made of it there since.
    let is_read = |card: &&SourceCard| card.is == Is::Work || look.made.contains_key(&card.id);
    let read: Vec<&SourceCard> = { board.cards.iter() }
        .filter(is_read)
        .filter(|card| is_known(board, card) && !left_alone.contains(card.id.as_str()))
        .collect();
    for card in read {
        let its = look.notes_of(&card.id);
        let item = look.known.get(card.id.as_str());
        let beside = item.map_or(0, |item| item.said.so_far);
        let told = look.told.get(card.id.as_str()).map_or(&[][..], Vec::as_slice);
        let now = print(&key, card, (its, told), &members, beside);
        let is_followed = item.is_some_and(|item| {
            let from = item.elsewhere.as_ref();
            from.is_some_and(|from| {
                is_awaited(item, from) && from.board_id == board.id && from.connection == here.connection
            })
        });
        // One that ends now can have been changed right before, and nobody asks for it again.
        if !is_open(card, &open) && !is_followed && !look.made.contains_key(&card.id) {
            continue;
        }
        // What it was on this board says nothing of one that was on another since, or ended.
        let had = following.prints.get(&card.id).copied();
        let had = had.filter(|had| is_followed && had.beside == beside);
        // A text of ours that stands there is told as the tool's, also where that changed nothing there.
        let wrote = following.went.fields.get(&card.id);
        let wrote = wrote.is_some_and(|wrote| {
            [Field::Title, Field::Text]
                .iter()
                .any(|of| wrote.contains_key(of))
        });
        let is_awaited = wrote || following.went.tags.contains_key(&card.id);
        if had != Some(now) || !is_followed || is_awaited {
            look.judged.insert(&card.id, (card, had, now));
        }
    }
    look.changes()
}

/// Whether all of a card was read, and the list that it is in. A list that the board does not name yet was made while it was read.
fn is_known(board: &SourceBoard, card: &SourceCard) -> bool {
    !card.is_in_part && board.lists.iter().any(|list| list.id == card.list)
}

pub(crate) fn goes_on(state: &str) -> bool {
    [OPEN, LATER].contains(&state)
}

/// How a card stands from now on. Which way one went that was not deleted is no word on how it stands after that.
fn stands_now(from: &mut Elsewhere, stands: &str) {
    stands.clone_into(&mut from.stands);
    from.gone.clear();
}

/// How a card stands that is on no board that is followed, and which way it went where it was not deleted.
fn went_how(gone: &Gone) -> (&'static str, &'static str) {
    match gone.how {
        _ if gone.to.is_some() => (MOVED, ""),
        How::AsSaid => (DELETED, ""),
        How::Moved => (MOVED, ""),
        How::ForSome => (DELETED, FOR_SOME),
        How::Unreadable => (DELETED, UNREADABLE),
    }
}

/// Whether a work item goes on until its card ends there: also one whose board was let go of and is followed again, but not one that
/// had ended there before and was opened again here.
fn is_awaited(item: &Item, from: &Elsewhere) -> bool {
    let has_ended_there = !item.said.state.is_empty() && !goes_on(&item.said.state);
    from.stands == STANDS_OPEN || from.stands == LET_GO && goes_on(&item.state) && !has_ended_there
}

/// A card that is open there no more, with what changes for it.
type Ended = (String, Vec<File>);

/// A card as it is there now, its print of before and that of now.
type Judged<'a> = (&'a SourceCard, Option<Print>, Print);

struct Look<'a> {
    source: &'a Source,
    /// The cards that wait until another board knows whether they are its own.
    left_alone: Vec<String>,
    board: &'a SourceBoard,
    here: &'a Here<'a>,
    following: &'a Following<'a>,
    known: BTreeMap<&'a str, &'a Item>,
    /// The comments of each card, but for our own, the oldest first.
    notes: BTreeMap<&'a str, Vec<&'a SourceNote>>,
    /// The ids of our own.
    own: BTreeMap<&'a str, BTreeSet<&'a str>>,
    /// The comments of which the tool says that they stay there, by their cards.
    told: BTreeMap<&'a str, Vec<(&'a str, NotHere)>>,
    marks: Marker,
    /// Those of the cards that were made there for a work item here which does not know it yet, by their ids.
    made: BTreeMap<String, (&'a str, &'a Making)>,
    /// The cards that are others than they were, by their ids: open ones, and those that were open until now.
    judged: BTreeMap<&'a str, Judged<'a>>,
    /// Those of them that are in a list which goes nowhere here, as one that was made and archived since the last look.
    nowhere: BTreeSet<&'a str>,
}

/// Whether a card goes to another list here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goes {
    /// It is where the tool said last.
    Stays,
    Moves,
    /// It was moved there, and then its work item here: the later one holds.
    IsLaterHere,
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
    /// That the server did it itself, for a work item here: whoever did it here did it, and what is so there now is no news.
    is_ours: bool,
    set: Fields,
    /// What it changes of where the work item comes from, in this order.
    from: Vec<From>,
    /// Why the work stands as it does there now, where nobody did that: [`Theirs::why`].
    ///
    /// [`Theirs::why`]: brigade_board::elsewhere::Theirs::why
    why: &'static str,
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
                into.list_key.clone_from(&now.list_key);
                into.board.clone_from(&now.board);
                into.board_id.clone_from(&now.board_id);
            }
            Self::People => into.people.clone_from(&now.people),
            Self::Tags => into.tags.clone_from(&now.tags),
            Self::Added => {
                into.added.clone_from(&now.added);
                (into.files, into.comments_left) = (now.files, now.comments_left);
                into.links.clone_from(&now.links);
                (into.number, into.link) = (now.number, now.link.clone());
                into.key.clone_from(&now.key);
            }
            Self::Stands => {
                into.stands.clone_from(&now.stands);
                into.gone.clone_from(&now.gone);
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

    /// Whether the last that was done to a card of one of these kinds was the server's own doing, for its work item. Then it is no news,
    /// and what stands here since stands: only that it is so there now is written.
    fn is_own(&self, card: &str, does: &[Does]) -> bool {
        self.deed(card, does).is_some_and(|deed| deed.is_own)
    }

    /// A title or a text that somebody gave a card in the moment before one from here took its place, and that nobody here has seen: the
    /// tool cannot be told to write only where nothing was changed. With whoever is known to have written it.
    fn written_over(&self, item: &Item, card: &SourceCard, does: Does) -> Option<(Option<&'a Deed>, String)> {
        let kind = || {
            self.board
                .deeds
                .iter()
                .filter(|deed| deed.card == card.id && deed.does == does)
        };
        let of = match does {
            Does::Titles => TextOf::Title(&item.id),
            _ => TextOf::Description(&item.id),
        };
        let mut had = None;
        // What the account did before the board came here, it did for somebody else, and what stood there by then came with it. A team
        // that lets go of a board and brings it again within minutes loses sight of what its own last write there was over: the tool's
        // history has it.
        let since = self.following.since.seconds - CLOCKS;
        let ours = |deed: &&Deed| deed.is_own && deed.at.seconds >= since;
        kind().filter(ours).find_map(|ours| {
            let was = ours.was.as_ref()?;
            let was = crate::apart::apart(|| match does {
                Does::Titles => as_here(was, "").0,
                _ => as_here(&card.title, was).1,
            })?;
            let had = had.get_or_insert_with(|| self.here.board.texts(of).unwrap_or_default());
            let field = if does == Does::Titles {
                Field::Title
            } else {
                Field::Text
            };
            let is_ours = self.is_form(&card.id, field, &was);
            // It can stand there with a picture of ours by its name.
            let is_one = |had: &Had| {
                had.text.text == was || shows_ours(&had.text.text, (item, self.source.tool, &card.id), &was)
            };
            let is_known = was.is_empty() || is_ours || had.iter().any(is_one);
            let by = kind().rfind(|deed| !deed.is_own && deed.at <= ours.at);
            (!is_known).then_some((by, was))
        })
    }

    /// Whether a title or a text there is a form that the tool gave to one of ours.
    fn is_form(&self, card: &str, field: Field, text: &str) -> bool {
        let forms = self.following.went.forms.get(card);
        // As a card was asked for is remembered from before it had an id.
        let is_one = |forms: &Vec<u64>| {
            ["", card]
                .iter()
                .any(|of| forms.contains(&self.marks.there(of, field, text)))
        };
        forms.is_some_and(is_one)
    }

    /// Whether a text there is one that stood here, with a file of ours in it as it is shown there. What is remembered of its going can be
    /// gone, as after the server was killed or its file was lost.
    fn had_its_picture(&self, item: &Item, card: &str, text: &str) -> bool {
        let had = self.here.board.texts(TextOf::Description(&item.id));
        let had = had.unwrap_or_default();
        had.iter()
            .any(|had| shows_ours(&had.text.text, (item, self.source.tool, card), text))
    }

    /// The title or the text that a card has now, held against ours: what the tool says of it, if anything is to be written, and what is
    /// remembered of it. With it what it is written over, where that is more than what the tool had last. `is_over`: somebody there gave
    /// it another right before ours, which is told by itself.
    fn text_then(
        &self,
        (item, card): (&Item, &str),
        (does, field): (Does, Field),
        (had, now): (Option<Print>, Print),
        (text, is_over): (&str, bool),
        seen: &mut Seen,
    ) -> Option<(String, Vec<String>)> {
        let (ours, version, said, is_settled, part) = match field {
            Field::Title => (
                &item.title,
                &item.title_version,
                &item.said.title,
                item.title_beside.is_empty(),
                Part::Title,
            ),
            _ => {
                let is_settled = item.description_beside.is_empty();
                let version = &item.description_version;
                (
                    &item.description,
                    version,
                    &item.said.description,
                    is_settled,
                    Part::Text,
                )
            }
        };
        let went = self.following.went;
        let mark = self.marks.there(card, field, text);
        let there = went.there.get(card).and_then(|there| there.get(&field));
        let is_own = self.is_own(card, &[does]);
        let is_form = self.is_form(card, field, text);
        if is_over {
            if is_own && !is_form {
                seen.forms.push(mark);
            }
            seen.there.insert(field, Some(mark));
            return None;
        }
        let is_other = had.is_none_or(|had| had.of(part) != now.of(part));
        // While two texts stand here, that ours is there chooses none of them.
        if text == ours && (is_settled || !is_own && there != Some(&mark)) {
            // Both sides have it: it is told as the tool's too, so that what comes next from there is written over it.
            let wrote = went
                .fields
                .get(card)
                .is_some_and(|wrote| wrote.contains_key(&field));
            if !is_other && !wrote {
                return None;
            }
            seen.there.insert(field, None);
            return (!said.is(text)).then(|| (text.to_owned(), Vec::new()));
        }
        // Somebody there who writes after ours means what they write, also where it is what stood there before.
        let is_since = |deed: &Deed| !deed.is_own && set_at(item, field).is_some_and(|ours| ours < deed.at);
        let is_theirs = self.deed(card, &[does]).is_some_and(is_since);
        let wrote = went.fields.get(card).and_then(|wrote| wrote.get(&field));
        let has_gone = is_settled && wrote == Some(&self.marks.field(card, item, field));
        if has_gone && !is_theirs && (is_own || !is_other || there == Some(&mark)) {
            // The tool's own form of what stands here. That it is another is remembered, so that it is no news later.
            if !is_form {
                seen.forms.push(mark);
            }
            seen.there.insert(field, Some(mark));
            return (!said.is(ours)).then(|| (ours.clone(), Vec::new()));
        }
        if has_gone && is_theirs {
            // Ours was there before them, so theirs is written over it, and over what the tool had before.
            seen.there.insert(field, None);
            let over = [version, &said.version]
                .into_iter()
                .filter(|over| !over.is_empty());
            return Some((text.to_owned(), over.cloned().collect()));
        }
        if !is_other || there == Some(&mark) {
            return None;
        }
        // Without a print, what was said already is no news.
        if had.is_none() && (said.is(text) && there.is_none() || is_form) {
            // Its work item learned of the card without a look, and its files go there: what stands there is what the card was made with.
            if field == Field::Text && there.is_none() && went.goes_along(card) {
                seen.there.insert(field, Some(mark));
                seen.made_with = Some(mark);
            }
            return None;
        }
        if is_own || !is_theirs && field == Field::Text && self.had_its_picture(item, card, text) {
            if !is_form {
                seen.forms.push(mark);
            }
            // Of what went from here, a text that stands here otherwise since is not taken back: it goes too.
            seen.there.insert(field, Some(mark));
            return None;
        }
        seen.there.insert(field, None);
        (there.is_some() || !said.is(text)).then(|| (text.to_owned(), Vec::new()))
    }

    /// The tags that a work item had from its card, with those that ours changed there since: what is another than these somebody there
    /// did.
    fn tags_before(&self, card: &str, was: &[String], now: &[String]) -> Vec<String> {
        let ours = self.following.went.tags.get(card);
        let is_ours = |tag: &String| ours.is_some_and(|ours| ours.contains(&self.marks.tag(card, tag)));
        let has = |tags: &[String], tag: &str| tags.iter().any(|had| same_without_case(had, tag));
        let stay = was.iter().filter(|tag| has(now, tag) || !is_ours(tag));
        let more = now.iter().filter(|tag| !has(was, tag) && is_ours(tag));
        stay.chain(more).cloned().collect()
    }

    /// Whether work that is finished there stays on its board's lists for a while.
    fn keeps_finished(&self) -> bool {
        self.source.tool.ended == STANDS_DONE
    }

    /// Whether somebody here changed something later than it was changed there; never where the tool does not say when that was.
    fn is_later_here(&self, ours: Option<Instant>, deed: Option<&Deed>) -> bool {
        ours.zip(deed).is_some_and(|(ours, deed)| ours > deed.at)
    }

    /// The cards that are new here, as many as there is room for.
    fn leave_what_has_no_room(&mut self) {
        let on_board = self.here.board.items().count();
        let room = MOST_CARDS
            .saturating_sub(going_on(&self.known))
            .min(MAX_ITEMS.saturating_sub(on_board));
        // The work item of one that was made for it is here already.
        let (known, made, mut new) = (&self.known, &self.made, 0);
        self.judged.retain(|id, _| {
            known.contains_key(id) || made.contains_key(*id) || {
                new += 1;
                new <= room
            }
        });
    }

    /// Where each list there goes. One that is new there goes to the one here of its name or gets one of its own, once a card that
    /// changed is in it: a list that somebody took off the board here does not come back by itself.
    fn lists(&self) -> Lists {
        let lists = &self.here.board.lists;
        // The work item of one that was made for it stays in its own list.
        let is_new = |card: &&SourceCard| !self.made.contains_key(&card.id);
        let is_moved = |card: &&SourceCard| {
            let known = self.known.get(card.id.as_str());
            let (_, had, now) = self.judged[card.id.as_str()];
            known.is_none()
                || had.map_or_else(
                    || !self.is_where_it_was(card),
                    |had| had.of(Part::List) != now.of(Part::List),
                )
        };
        let needed: BTreeSet<&str> = self
            .judged
            .values()
            .map(|(card, ..)| *card)
            .filter(is_new)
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

    /// Whether a list there has one here: an archived one gets none, and can have had none, or one that was taken off the board here.
    fn is_somewhere(&self, list: &str, lists: &Lists) -> bool {
        let is_archived = self.board.lists.iter().any(|of| of.id == list && of.is_archived);
        let is_here = |key: &String| !is_archived || lists.then.iter().any(|had| had.key == *key);
        lists.goes.get(list).is_some_and(is_here)
    }

    /// The list that a card was made in, or `now`, the one that it is in, where the board has that no more.
    fn list_of<'b>(&'b self, making: &'b Making, now: &'b str) -> &'b str {
        let is_there = self.board.lists.iter().any(|list| list.id == making.list);
        if is_there { &making.list } else { now }
    }

    /// The cards that are others than they were, as they would come now: the same code reads a card that is new and one that is
    /// here.
    fn arrival(&self, lists: &Lists) -> Arrival {
        // One that ends now comes for the last time as it would while it was open.
        let is_judged = |card: &SourceCard| self.judged.contains_key(card.id.as_str());
        let mut opened = self.board.clone();
        opened.cards.retain(is_judged);
        for card in &mut opened.cards {
            card.stands = Stands::Open;
            // As it was made: what somebody there did to it since is told once its work item knows it, as with any other card.
            if let Some((_, making)) = self.made.get(&card.id) {
                card.is = Is::Work;
                card.list = self.list_of(making, &card.list).to_owned();
                if !making.owes.contains(&Field::Person) {
                    card.people.clone_from(&making.people);
                }
            }
        }
        let its: BTreeSet<&str> = opened.cards.iter().map(|card| card.list.as_str()).collect();
        for list in &mut opened.lists {
            list.is_archived &= !its.contains(list.id.as_str());
        }
        let tags = tags_of(&[self.board, &opened]);
        let there = opened.lists.iter().filter(|list| !list.is_archived);
        let goes: Vec<ListGoes> = { there }
            .map(|list| ListGoes {
                board: self.board.id.clone(),
                id: list.id.clone(),
                name: name_of(&list.name, brigade_board::change::MAX_LIST_NAME, "List"),
                cards: 0,
                means: list.means,
                // A card of a list that goes nowhere stays where it is, and comes with the rest of it.
                to: { lists.goes.get(&list.id) }
                    .filter(|_| self.is_somewhere(&list.id, lists))
                    .or(lists.then.first().map(|list| &list.key))
                    .cloned(),
                new: false,
                by: None,
                named: false,
            })
            .collect();
        let board = SourceBoard {
            notes: self
                .board
                .notes
                .iter()
                .filter(|note| self.judged.contains_key(note.card.as_str()))
                .cloned()
                .collect(),
            gone: Vec::new(),
            deeds: Vec::new(),
            ..opened
        };
        let settled = Settled {
            plan: Plan {
                goes,
                lists: lists.then.clone(),
                is_changed: lists.is_changed,
                ..Plan::default()
            },
            // Of all the labels of the board, so that two that would come to one tag are told apart as they were.
            tags,
            since: Some(self.following.since),
            is_past: false,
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
        let mut cards = std::mem::take(&mut arrival.cards);
        for card in &mut cards {
            let Some((&id, item)) = self.known.get_key_value(card.elsewhere.id.as_str()) else {
                continue;
            };
            if self.is_somewhere(&self.judged[id].0.list, &lists) {
                continue;
            }
            self.nowhere.insert(id);
            let was = item.elsewhere.clone().unwrap_or_default();
            card.fields.list = Some(item.list.clone());
            (card.elsewhere.list, card.elsewhere.list_key) = (was.list, was.list_key);
        }
        let mut out = Changes {
            files: arrival.files(self.here.board)?,
            goes: lists.goes.clone(),
            ..Changes::default()
        };
        let mut places = self.places(&cards, &lists);
        let mut is_counted: BTreeSet<String> = BTreeSet::new();
        let mut bound = Vec::new();
        for mut card in cards {
            let id = card.elsewhere.id.clone();
            if let Some((item, making)) = self.made.get(&id) {
                // What is there and here since is told once it is known whose card it is.
                if !self.is_somewhere(self.list_of(making, &self.judged[id.as_str()].0.list), &lists) {
                    card.elsewhere.list_key = String::new();
                }
                if let Some(files) = or_full(self.binds(&arrival, (item, making), &card))? {
                    out.files.extend(files);
                    out.seen.insert(id.clone(), self.as_made(&id, (item, making)));
                    if let Some(item) = self.here.board.item(item) {
                        out.stay.extend(making.stay(item, &self.marks, &id));
                    }
                    bound.push(((*item).to_owned(), id));
                }
                continue;
            }
            let (raw, had, now) = self.judged[id.as_str()];
            let place = places.remove(&id);
            let files = if let Some(item) = self.known.get(id.as_str()).copied() {
                // What is known of a card over whose texts there was a fault is what it said before.
                if unread.contains(&card.number) {
                    Vec::new()
                } else {
                    let files = self.changed(&arrival, item, (&card, raw), (had, now), place);
                    let Some((files, seen)) = or_full(files)? else {
                        continue;
                    };
                    if seen != Seen::default() {
                        out.seen.insert(id.clone(), seen);
                    }
                    files
                }
            } else {
                card.fields.place = place;
                arrival.comes(self.here.board, &card)?
            };
            if !files.is_empty() {
                out.cards += 1;
                is_counted.insert(id.clone());
            }
            out.files.extend(files);
            // Nothing is remembered of one that could not be read whole, so that all of it comes once it can.
            if had != Some(now) && !unread.contains(&card.number) {
                out.prints.insert(id, Some(now));
            }
        }
        // Those that nobody moved and that are not in the order there all the same, as after a look that had no room for one.
        let mut named = self.named_anew();
        let ids: BTreeSet<String> = places.keys().chain(named.keys()).cloned().collect();
        for card in ids {
            let Some(item) = self.known.get(card.as_str()) else {
                continue;
            };
            let step = Step {
                set: Fields {
                    place: places.remove(&card),
                    ..Fields::default()
                },
                from: vec![From::List],
                ..Step::default()
            };
            let was = || item.elsewhere.clone().unwrap_or_default();
            let now = named.remove(&card).unwrap_or_else(was);
            if let Some(files) = or_full(self.write_steps(&arrival, item, vec![step], &now))? {
                out.files.extend(files);
            }
        }
        let then = board_then(self.here.board, &out.files);
        let (ended, unsure) = self.ended(&arrival, &lists, &then)?;
        let followed = self
            .board
            .gone
            .iter()
            .filter_map(|gone| Some((&gone.card, &gone.to.as_ref()?.0)));
        let followed = followed.filter(|(_, board)| self.following.followed.contains(*board));
        let is_written = |card: &String| ended.iter().any(|(id, files)| id == card && !files.is_empty());
        out.went = { followed }
            .filter(|(card, _)| is_written(card))
            .map(|(card, board)| (board.clone(), card.clone()))
            .collect();
        out.unsure = unsure;
        out.left_alone.clone_from(&self.left_alone);
        self.gone_again(&mut bound, &mut out)?;
        for (item, card) in bound {
            if !self.board.gone.iter().any(|gone| gone.card == card) {
                out.unsure.push(card);
            }
            out.bound.push(item);
        }
        for (card, files) in ended {
            out.cards += usize::from(!files.is_empty() && !is_counted.contains(&card));
            out.files.extend(files);
            out.prints.insert(card, None);
        }
        // What a release goes out with is known once it is of all its work.
        if out.unsure.is_empty() {
            let then = board_then(self.here.board, &out.files);
            out.files
                .extend(releases::turn(self.board, &arrival, self.here, then)?);
        }
        if arrival.range.is_some() {
            let then = board_then(self.here.board, &out.files);
            out.files.extend(arrival.lifts(&then)?);
        }
        self.beside_then(&mut out);
        Ok(out)
    }

    /// Has a work item know the card that was made for it, as of the moment it was read for that: what was changed here since goes there
    /// like any other change, and nothing that was written before it. It takes the card's number where that is free, and stands where it
    /// stood.
    fn binds(
        &self,
        arrival: &Arrival,
        (id, making): (&str, &Making),
        card: &CardComes,
    ) -> Result<Vec<File>, Refused> {
        let Some(item) = self.here.board.item(id).filter(|item| item.elsewhere.is_none()) else {
            return Ok(Vec::new());
        };
        let as_of = making.as_of(item, &self.marks);
        // The tag of its kind comes with the card, and nobody there put it on.
        let kind = &self.judged[card.elsewhere.id.as_str()].0.kind;
        let of_kind = { card.elsewhere.tags.iter() }.filter(|tag| same_without_case(tag, kind));
        let of_kind: Vec<String> = of_kind.cloned().collect();
        let tags = making.tags(self.here.board, &self.marks, &card.elsewhere.tags);
        let from = Elsewhere {
            tags: tags_then(&tags, &[], &of_kind),
            ..card.elsewhere.clone()
        };
        let then = tags_then(&item.tags, &[], &of_kind);
        let set = Fields {
            tags: (then != item.tags).then_some(then),
            ..making.says(item, &self.marks, from)
        };
        let of = ("made", card.elsewhere.id.as_str());
        let said = arrival.write(("", ""), as_of, of, |who| {
            who.change_there(item, 0, set, arrival.theirs("", "", Instant::default()))
        })?;
        let is_its_own = self.here.numbers == Numbered::Kept && card.number == card.elsewhere.number;
        let number = (is_its_own && card.number != item.number).then(|| {
            let whose = (self.source.tool, self.here.connection, making.at);
            numbers::gives(item, 1, card.number, whose)
        });
        Ok([said].into_iter().chain(number.transpose()?).collect())
    }

    /// What a card that was just made says is what stood here, in the tool's form of it, unless somebody there wrote something else.
    fn as_made(&self, id: &str, (item, making): (&str, &Making)) -> Seen {
        let card = self.judged[id].0;
        let item = self.here.board.item(item);
        let is_ours = |does: Does| self.deed(id, &[does]).is_none_or(|deed| deed.is_own);
        let of = [
            (Does::Titles, Field::Title, &card.title),
            (Does::Describes, Field::Text, &card.text),
        ];
        let mut seen = Seen::default();
        for (_, field, text) in of.iter().filter(|(does, ..)| is_ours(*does)) {
            let mark = self.marks.there(id, *field, text);
            seen.forms.push(mark);
            // The work item has its own words as what the card says, so that it is in the tool's form of them is remembered beside.
            let ours = item.filter(|item| making.has(item, &self.marks, *field));
            let ours = ours.map(|item| match field {
                Field::Title => &item.title,
                _ => &item.description,
            });
            if ours.is_some_and(|ours| ours != *text) {
                seen.there.insert(*field, Some(mark));
            }
        }
        seen
    }

    /// The work items whose card was taken off the board again before anybody read it: each says so, and gets no other one. Where it is on
    /// another board that is followed, that one says what became of it.
    fn gone_again(&self, bound: &mut Vec<(String, String)>, out: &mut Changes) -> Result<(), Refused> {
        for gone in &self.board.gone {
            let made = self.made.get(&gone.card).copied();
            let Some((id, making)) = made.filter(|_| !bound.iter().any(|(_, card)| *card == gone.card))
            else {
                continue;
            };
            let Some(item) = self.here.board.item(id).filter(|item| item.elsewhere.is_none()) else {
                continue;
            };
            let made = &making.card;
            let name = board_name(self.board, self.source.tool);
            let there = gone.to.as_ref();
            let there = there.filter(|(board, _)| self.following.followed.contains(board));
            let whose = (self.source.tool.key, self.here.connection);
            let from = match there {
                Some((board, name)) => {
                    out.went.push((board.clone(), gone.card.clone()));
                    let name = name_of(name, brigade_board::elsewhere::MAX_NAME, "");
                    made::gone(made, whose, (board, &name), STANDS_OPEN)
                }
                None => {
                    let (stands, way) = went_how(gone);
                    Elsewhere {
                        gone: way.to_owned(),
                        ..made::gone(made, whose, (&self.board.id, &name), stands)
                    }
                }
            };
            let here = (self.here.board, self.here.known);
            let said = made::learns(here, (item, making), &self.marks, from);
            out.files
                .extend(or_full(said.map(|file| vec![file]))?.unwrap_or_default());
            out.stay.extend(making.stay(item, &self.marks, &gone.card));
            bound.push((id.to_owned(), gone.card.clone()));
        }
        Ok(())
    }

    /// The cards that nobody touched and whose list, or board, has another name by now, each with that name.
    fn named_anew(&self) -> BTreeMap<String, Elsewhere> {
        let lists = self.board.lists.iter();
        let lists: BTreeMap<&str, String> = lists
            .map(|list| {
                let name = name_of(&list.name, brigade_board::change::MAX_LIST_NAME, "List");
                (list.id.as_str(), name)
            })
            .collect();
        let board = board_name(self.board, self.source.tool);
        let mut all = BTreeMap::new();
        for (card, list) in self.standing() {
            let was = self.known.get(card).and_then(|item| item.elsewhere.as_ref());
            let Some(was) = was.filter(|was| was.stands == STANDS_OPEN && was.board_id == self.board.id)
            else {
                continue;
            };
            // One that is not in the list that it was in says so itself.
            let is_there = self.following.goes.get(list) == Some(&was.list_key);
            let Some(name) = lists
                .get(list)
                .filter(|_| is_there && !self.judged.contains_key(card))
            else {
                continue;
            };
            if (&was.list, &was.board) != (name, &board) {
                let mut now = was.clone();
                now.list.clone_from(name);
                now.board.clone_from(&board);
                all.insert(card.to_owned(), now);
            }
        }
        all
    }

    /// Has the prints be beside the changes that are written now. One of a card that this look had no need to judge goes along when
    /// its work item was put elsewhere in its list.
    fn beside_then(&self, out: &mut Changes) {
        if out.files.is_empty() {
            return;
        }
        let then = board_then(self.here.board, &out.files);
        for (card, item) in known_cards(self.source.tool, &then) {
            let so_far = item.said.so_far;
            if let Some(print) = out.prints.get_mut(card) {
                print.iter_mut().for_each(|print| print.beside = so_far);
                continue;
            }
            let was = self.known.get(card).map(|item| item.said.so_far);
            let had = self.following.prints.get(card);
            if let Some(had) = had.filter(|had| Some(had.beside) == was && had.beside != so_far) {
                let print = Print {
                    beside: so_far,
                    ..*had
                };
                out.prints.insert(card.to_owned(), Some(print));
            }
        }
    }

    /// Whether a card is in the list that the board has it in there. A list there can be renamed, and two can have one name, so the list
    /// here that it went to says which it was, and the name only where that is not known.
    fn is_where_it_was(&self, card: &SourceCard) -> bool {
        let was = self
            .known
            .get(card.id.as_str())
            .and_then(|item| item.elsewhere.as_ref());
        let Some(was) = was.filter(|was| was.stands == STANDS_OPEN && was.board_id == self.board.id) else {
            return false;
        };
        let went = |list: &str| self.following.goes.get(list) == Some(&was.list_key);
        if !was.list_key.is_empty() && went(&card.list) {
            return true;
        }
        let is_named = |list: &SourceList| {
            list.id == card.list
                && name_of(&list.name, brigade_board::change::MAX_LIST_NAME, "List") == was.list
        };
        // Where no list goes to the one that it had, its list goes to another one here by now.
        self.board.lists.iter().any(is_named)
            && (was.list_key.is_empty() || !self.board.lists.iter().any(|list| went(&list.id)))
    }

    /// The key of the list that a card is in there, and whether its work item goes there.
    ///
    /// What the board itself has of it says whether that is news, and the prints only that it can be: they can be older than what
    /// was written.
    fn list_then<'b>(&self, card: &'b CardComes) -> (&'b str, Goes) {
        let to = card.fields.list.as_deref().unwrap_or_default();
        let id = card.elsewhere.id.as_str();
        let Some(item) = self.known.get(id) else {
            return (to, Goes::Moves);
        };
        if self.nowhere.contains(id) {
            return (to, Goes::Stays);
        }
        let (raw, had, now) = self.judged[id];
        let is_said = item.said.list == to;
        let is_told = (is_said || had.is_none()) && self.is_where_it_was(raw);
        if is_told || !is_changed((had, now), Part::List, is_said) {
            return (to, Goes::Stays);
        }
        let mut moved = self.board.deeds.iter().rev();
        let moved = moved.find(|deed| deed.card == id && deed.does == Does::Moves && deed.list == raw.list);
        // One of ours that is finished there by now goes into the list for it here.
        let is_finished = raw.says_done && self.keeps_finished();
        let is_ours = moved.is_some_and(|moved| moved.is_own) && !is_finished;
        let is_later = is_ours || self.is_later_here(item.ours.list, moved);
        (to, if is_later { Goes::IsLaterHere } else { Goes::Moves })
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
        let read = read.map(|card| (card.id.as_str(), (card.order, card.rank.as_str())));
        let read: BTreeMap<&str, (u64, &str)> = read.collect();
        let others = self.board.others.iter();
        let others = others.filter(|row| !read.contains_key(row.id.as_str()));
        let mut all: Vec<_> = work
            .map(|(id, list)| (nth.get(list), read[id], id, list))
            .chain(others.map(|row| {
                (
                    nth.get(row.list.as_str()),
                    (row.order, row.rank.as_str()),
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
            let (to, goes) = self.list_then(card);
            let is_moved = goes == Goes::Moves;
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
                let new = || id_of(self.here.connection, "card", one.card);
                let item = Some(one.item).filter(|id| !id.is_empty());
                lo = item.map_or_else(|| format!("{point}{}", new()), |id| format!("{point}{id}"));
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
    ) -> Result<(Vec<File>, Seen), Refused> {
        let of = (had, now);
        let (said, fields, from) = (&item.said, &card.fields, &card.elsewhere);
        let was = item.elsewhere.clone().unwrap_or_default();
        let mut steps: Vec<Step<'_>> = Vec::new();
        let is_own = |does: Does| self.is_own(&raw.id, &[does]);

        // It is open there, whatever was said of it here since. When its board was let go of between, nothing but the work item itself says
        // that it had ended there.
        let is_ended = !goes_on(&item.state);
        let is_later = |at: Instant| item.ours.state.is_none_or(|ours| ours < at);
        let had_ended_there = is_ended && item.state == said.state && said.state_at.is_some_and(is_later);
        // It was finished there and goes on there since, after somebody here had ended it.
        let was_finished =
            was.stands == self.source.tool.ended || was.is_complete() || self.is_for_finished(&was.list_key);
        let is_taken_up =
            is_ended && was_finished && !raw.says_done && raw.stands_since.is_some_and(is_later);
        if was.stands != STANDS_OPEN || was.connection != from.connection || had_ended_there || is_taken_up {
            let opens = match self.deed(&raw.id, &[Does::Opens]) {
                Some(deed) => !deed.is_own && !self.is_later_here(item.ours.state, Some(deed)),
                None => item.state == said.state || is_taken_up,
            };
            // That it is open there again is said also where it was opened from here.
            let is_opened_here = !is_ended && is_own(Does::Opens);
            let state = (is_ended && opens || is_opened_here).then(|| match is_ended {
                true => OPEN.to_owned(),
                false => item.state.clone(),
            });
            let set = Fields {
                state,
                ..Fields::default()
            };
            let mut step = self.step(&raw.id, &[Does::Opens], set, &[From::Stands]);
            // What it is part of there is the reason only for one that was finished before it ended, and has been so since.
            let is_still_finished = was.stands == self.source.tool.ended && said.state != DROPPED && {
                raw.stands_since.zip(said.state_at)
            }
            .is_none_or(|(since, ended)| since <= ended);
            if is_still_finished && self.deed(&raw.id, &[Does::Opens]).is_none() {
                step.why = raw.because;
            }
            steps.push(step);
        }
        let mut step = |does: &[Does], set: Fields, from: &[From]| {
            steps.push(self.step(&raw.id, does, set, from));
        };
        let title = fields.title.as_deref().unwrap_or_default();
        let mut seen = Seen::default();
        let title_over = self.written_over(item, raw, Does::Titles);
        let text_over = self.written_over(item, raw, Does::Describes);
        let its = (item, raw.id.as_str());
        let then = (title, title_over.is_some());
        if let Some((title, over)) = self.text_then(its, (Does::Titles, Field::Title), of, then, &mut seen) {
            let over_title = (!over.is_empty()).then(|| Over {
                title: Some(over),
                ..Over::default()
            });
            let set = Fields {
                title: Some(title),
                over: over_title,
                ..Fields::default()
            };
            step(&[Does::Titles], set, &[]);
        }
        let text = fields.description.as_deref().unwrap_or_default();
        let then = (text, text_over.is_some());
        if let Some((text, over)) = self.text_then(its, (Does::Describes, Field::Text), of, then, &mut seen) {
            let over_text = (!over.is_empty()).then(|| Over {
                description: Some(over),
                ..Over::default()
            });
            let set = Fields {
                description: Some(text),
                over: over_text,
                ..Fields::default()
            };
            step(&[Does::Describes], set, &[]);
        }
        let (to, goes) = self.list_then(card);
        let is_moved = goes == Goes::Moves && !(said.list == to && item.list == to);
        let is_elsewhere = had.is_none_or(|had| had.of(Part::Order) != now.of(Part::Order));
        let is_finished = is_moved && self.keeps_finished();
        if is_own(Does::Moves) && is_elsewhere && !is_finished && was.board_id == from.board_id {
            // It is where it stands here, unless it was moved here again since, or got no place there yet.
            let owes = self.following.went.owes.get(&raw.id);
            let has_place = owes.is_none_or(|owes| !owes.contains(&Field::Place));
            let is_there = item.list == to && item.place != said.place;
            let set = Fields {
                place: { item.place.clone() }.filter(|_| is_there && has_place),
                ..Fields::default()
            };
            step(&[Does::Moves], set, &[From::List]);
        } else if goes == Goes::IsLaterHere {
            step(&[Does::Moves], Fields::default(), &[From::List]);
        } else if is_moved || place.is_some() || was.board_id != from.board_id {
            let set = Fields {
                list: is_moved.then(|| to.to_owned()),
                place,
                ..Fields::default()
            };
            step(&[Does::Moves], set, &[From::List]);
        } else if is_changed(of, Part::List, true) || (&was.list, &was.board) != (&from.list, &from.board) {
            step(&[Does::Moves], Fields::default(), &[From::List]);
        }
        if is_changed(of, Part::People, was.people == from.people) {
            let to = fields.assignee_id.clone().unwrap_or_default();
            let is_later = is_own(Does::Gives)
                || self.is_later_here(item.ours.assignee, self.deed(&raw.id, &[Does::Gives]));
            let is_given = to != was.given(&self.here.board.people) && !is_later;
            let set = Fields {
                assignee: is_given.then(|| fields.assignee.clone().unwrap_or_default()),
                assignee_id: is_given.then_some(to),
                ..Fields::default()
            };
            step(&[Does::Gives], set, &[From::People]);
        }
        // Whatever became of ours, the card was read since.
        seen.is_tagged = self.following.went.tags.contains_key(&raw.id);
        if is_changed(of, Part::Labels, same_tags(&was.tags, &from.tags)) {
            let tags = self.tags_before(&raw.id, &was.tags, &from.tags);
            let tags = tags_then(&item.tags, &tags, &from.tags);
            let set = Fields {
                tags: (tags != item.tags).then_some(tags),
                ..Fields::default()
            };
            step(&[], set, &[From::Tags]);
        }
        let mut then = was.clone();
        From::Added.take(from, &mut then);
        // How many comments stayed there goes with the comments.
        let is_other_count =
            std::mem::replace(&mut then.comments_left, was.comments_left) != was.comments_left;
        if is_changed(of, Part::Added, then == was) {
            // A title that is too long stands there whole, and goes with whoever gave it.
            let without = |of: &Elsewhere| {
                let mut of = of.clone();
                of.added.iter_mut().for_each(|added| added.title.clear());
                of.added = of.added.filter(|added| *added != Added::default());
                of
            };
            let is_complete = |of: &Elsewhere| of.added.as_ref().is_some_and(|added| added.complete);
            // Which of the two it was the history does not say, so the last of them did it.
            let is_attached = {
                let (then, was) = (without(&then), without(&was));
                then.added == was.added && (then.links != was.links || then.files != was.files)
            };
            let does = match without(&then) == without(&was) {
                true => &[Does::Titles][..],
                false if is_attached => &[Does::Attaches],
                false if is_complete(&then) != is_complete(&was) => &[Does::Dates],
                false => &[Does::Ticks, Does::Dates],
            };
            step(does, Fields::default(), &[From::Added]);
            // A link that hung there before links came is told of once, and is no news.
            if is_attached
                && self.deed(&raw.id, &[Does::Attaches]).is_none()
                && let Some(step) = steps.last_mut()
            {
                step.is_ours = true;
            }
        } else if is_other_count {
            step(&[], Fields::default(), &[From::Added]);
        }
        // Such a one stands beside ours, until somebody says which it is to be.
        steps.extend(title_over.map(|(by, title)| Step {
            by,
            is_ours: false,
            set: Fields {
                title: Some(title),
                ..Fields::default()
            },
            from: Vec::new(),
            why: "",
        }));
        steps.extend(text_over.map(|(by, text)| Step {
            by,
            is_ours: false,
            set: Fields {
                description: Some(text),
                ..Fields::default()
            },
            from: Vec::new(),
            why: "",
        }));
        let mut files = self.write_steps(arrival, item, steps, from)?;
        if had.is_none_or(|had| had.of(Part::Notes) != now.of(Part::Notes)) {
            let more = files.len();
            files.extend(self.notes_then(arrival, item, (card, raw), more)?);
        }
        Ok((files, seen))
    }

    /// What was done to a card, by whoever did it there, or by nobody who is known.
    fn step(&self, card: &str, does: &[Does], set: Fields, from: &[From]) -> Step<'a> {
        Step {
            by: self.deed(card, does).filter(|deed| !deed.is_own),
            is_ours: self.is_own(card, does),
            set,
            from: from.to_vec(),
            why: "",
        }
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
            let who = |step: &Step<'_>| (step.is_ours, step.by.map(|deed| deed.by.id.clone()));
            while let Some(next) = steps.next_if(|next| who(next) == who(&step)) {
                step.by = next.by;
                step.set = both(step.set, next.set);
                step.why = if next.why.is_empty() { step.why } else { next.why };
                step.from.extend(next.from);
            }
            let mut then = from.clone();
            // Only what is known of it already is told anew: a card that was let go of has all of it.
            for one in &step.from {
                one.take(now, &mut then);
            }
            if then != from {
                step.set.project = self.project_then(item, (&from, &then));
                step.set.elsewhere = Some(then.clone());
                from = then;
            }
            if step.set == Fields::default() {
                continue;
            }
            // A tool can say when it was done and not who did it.
            let by = step.by.map(|deed| &deed.by).filter(|by| !by.id.is_empty());
            let (by, by_id) = by.map_or((String::new(), String::new()), |by| {
                (signed(by, self.source.tool), by.id.clone())
            });
            let (at, more) = (at(&step), files.len());
            let id = format!("{}:{}", from.id, extent(item) + more);
            let file = arrival.write((&by, ""), at, ("change", &id), |who| {
                let mut theirs = arrival.theirs("", &by_id, at);
                theirs.old |= step.is_ours;
                step.why.clone_into(&mut theirs.why);
                who.change_there(item, more, step.set, theirs)
            });
            files.push(file?);
        }
        Ok(files)
    }

    /// The project of a work item whose card went to another board of the team: that board's, unless somebody here had put it into another
    /// project than that of the board which it left.
    fn project_then(&self, item: &Item, (was, now): (&Elsewhere, &Elsewhere)) -> Option<String> {
        let of = |from: &Elsewhere| id_of(self.here.connection, releases::PROJECT, &from.board_id);
        let goes =
            was.connection == now.connection && was.board_id != now.board_id && item.project == of(was);
        Some(of(now)).filter(|project| goes && self.here.board.project(project).is_some())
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
        // One is gone only where the tool gave all that it says there are, and those that this server wrote are among them.
        let own = self.own.get(raw.id.as_str());
        let told = self.told.get(raw.id.as_str()).map_or(&[][..], Vec::as_slice);
        let is_whole = there.len() + own.map_or(0, BTreeSet::len) + told.len() >= raw.comments;
        // What came while its writer's account was active stays when that is closed. What only some may read now goes, whatever else was
        // read.
        let is_told = |id: &str, is: NotHere| told.contains(&(id, is));
        let gone = item.comments.iter().filter_map(|had| had.theirs.as_ref());
        let gone = gone.filter(|theirs| {
            let is_there = there.iter().any(|note| note.id == theirs.id)
                || own.is_some_and(|own| own.contains(theirs.id.as_str()))
                || is_told(&theirs.id, NotHere::NoActivePerson);
            theirs.tool == self.source.tool.key && !theirs.id.is_empty() && !theirs.deleted && !is_there
        });
        for had in gone.filter(|had| is_whole || is_told(&had.id, NotHere::ForSome)) {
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

    /// Whether work that is finished there goes into that list here. Where the tool does not say which list it finishes in, it is the board's.
    fn is_for_finished(&self, key: &str) -> bool {
        let there = { self.board.lists.iter() }.find(|list| list.means == Some(Means::Done));
        match there {
            Some(list) => self.following.goes.get(&list.id).is_some_and(|to| to == key),
            None => self
                .here
                .board
                .finished_list()
                .is_some_and(|list| list.key == key),
        }
    }

    /// The cards that were open there and are no more, each with its changes, and those that not enough was said of. `then` is the board
    /// with what was said of them last.
    fn ended(
        &self,
        arrival: &Arrival,
        lists: &Lists,
        then: &Board,
    ) -> Result<(Vec<Ended>, Vec<String>), Refused> {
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
            let item = then.item(&item.id).unwrap_or(item);
            let Some(was) = item
                .elsewhere
                .as_ref()
                .filter(|was| was.board_id == self.board.id && was.connection == self.here.connection)
            else {
                continue;
            };
            let is_awaited = is_awaited(item, was);
            let mut now = was.clone();
            let (mut does, mut ends_there) = (&[Does::Removes][..], true);
            if let Some(gone) = gone.get(id).filter(|_| !said_of.contains(id)) {
                match &gone.to {
                    // It goes on there. That board says how, and whether it is still open, but it may not be read for a while.
                    Some((board, name)) if self.following.followed.contains(board) => {
                        now.board_id.clone_from(board);
                        now.board = name_of(name, brigade_board::elsewhere::MAX_NAME, "");
                        now.list.clear();
                        now.list_key.clear();
                        ends_there = false;
                    }
                    Some((_, name)) => {
                        stands_now(&mut now, MOVED);
                        now.board = name_of(name, brigade_board::elsewhere::MAX_NAME, "");
                        now.list.clear();
                    }
                    None => {
                        let (stands, way) = went_how(gone);
                        stands_now(&mut now, stands);
                        way.clone_into(&mut now.gone);
                        if stands == MOVED {
                            now.list.clear();
                        }
                        // Who sees it there can work on it still: that it is not shown to us ends nothing here.
                        ends_there = gone.how != How::ForSome;
                    }
                }
            } else if (is_awaited || goes_on(&item.state) && [MOVED, DELETED].contains(&was.stands.as_str()))
                && there.get(id).is_some_and(|card| !is_known(self.board, card))
            {
                // What was said of it right before it ended comes first, and is known once it is read whole; so is how it ended, also
                // of one that had left the board, was opened again here and came back there.
                unsure.push((*id).to_owned());
                continue;
            } else if there.get(id).is_some_and(|card| !is_open(card, &open)) {
                stands_now(&mut now, self.source.tool.ended);
                does = &[Does::Archives];
            } else {
                if is_awaited && !said_of.contains(id) {
                    unsure.push((*id).to_owned());
                }
                continue;
            }
            let is_as_it_was =
                (&now.stands, &now.gone, &now.board_id) == (&was.stands, &was.gone, &was.board_id);
            if is_as_it_was || was.stands == LET_GO && !is_awaited {
                continue;
            }
            let card = there.get(id);
            let list = card.and_then(|card| lists.goes.get(&card.list));
            // Many mark a card as complete and archive it in one step, from whatever list it is in. Where the tool does not say how it
            // ended, the list says it.
            let how = card
                .filter(|_| now.stands == self.source.tool.ended)
                .map(|card| card.stands_in(&open));
            let state = match how {
                Some(Stands::Done) => Some(DONE),
                Some(Stands::Dropped) => Some(DROPPED),
                _ => (is_finished(Some(&item.list)) || is_finished(list.map(String::as_str))).then_some(DONE),
            };
            // Somebody here worked on it, so that it was deleted there does not end it here.
            let is_ours = item.history.iter().any(|event| event.theirs.is_none());
            let is_open = goes_on(&item.state);
            let ends = ends_there && is_open && !(now.stands == DELETED && is_ours);
            let set = Fields {
                state: state.filter(|_| ends).map(str::to_owned),
                closed: (ends && state.is_none()).then_some(true),
                ..Fields::default()
            };
            let by = self.deed(id, does);
            // Somebody here said since how it stands, or it was archived for what they said.
            let is_ours = by.is_some_and(|by| by.is_own);
            // Somebody here took it out of the finished work since it was finished there, and has more to do on it.
            let goes_on_here = !is_finished(Some(&item.list)) && !self.is_for_finished(&item.list) && {
                card.and_then(|card| card.stands_since).zip(item.ours.list)
            }
            .is_some_and(|(since, ours)| ours > since);
            let set = match () {
                () if is_ours => Fields {
                    state: (!is_open).then(|| item.state.clone()),
                    ..Fields::default()
                },
                () if goes_on_here || self.is_later_here(item.ours.state, by) => Fields::default(),
                () => set,
            };
            let why = card.filter(|_| by.is_none() && how == Some(Stands::Done));
            let step = Step {
                by: by.filter(|by| !by.is_own),
                is_ours,
                set,
                from: vec![From::Stands, From::List],
                why: why.map_or("", |card| card.because),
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
pub(crate) fn tags_then(here: &[String], was: &[String], now: &[String]) -> Vec<String> {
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
    /// It is in a release there, and in another here.
    Release,
    NoRelease,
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
    let is_open = goes_on(&item.state);
    // Work that the tool has in no release can be in any here.
    let of = |ids: &[String]| ids.iter().cloned().collect::<BTreeSet<_>>();
    let is_turned = !said.releases.is_empty() && of(&said.releases) != of(&item.releases);
    let is_in_none = item.releases.is_empty();
    let what = [
        (
            is_open && !said.list.is_empty() && said.list != item.list,
            Differs::List,
        ),
        (!is_open, Differs::Ended),
        (!said.title.is(&item.title), Differs::Title),
        (!said.description.is(&item.description), Differs::Text),
        (said.assignee_id != item.assignee_id, Differs::Person),
        (is_turned && !is_in_none, Differs::Release),
        (is_turned && is_in_none, Differs::NoRelease),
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
    /// The board there that its card is on, or was last.
    pub board: &'a str,
}

/// The last `most` things that came from the tool after the boards were brought, the newest first.
#[must_use]
pub fn came_in<'a>(board: &'a Board, tool: &str, most: usize) -> Vec<CameIn<'a>> {
    let is_news = |theirs: &&brigade_board::elsewhere::Theirs| theirs.tool == tool && !theirs.old;
    let mut all = Vec::new();
    for item in board.items() {
        let Some(from) = item.elsewhere.as_ref().filter(|from| from.stands != LET_GO) else {
            continue;
        };
        let one = |at, by: &'a str, theirs, what: &'a str| CameIn {
            id: &item.id,
            number: item.number,
            title: &item.title,
            at,
            by,
            theirs,
            what,
            board: &from.board_id,
        };
        // A comment is in the history as well.
        all.extend(item.history.iter().filter_map(|event| {
            let theirs = event.theirs.as_ref().filter(is_news)?;
            // The order there changes often, and where nobody is known to have changed it there is nothing to say.
            let is_order_alone =
                event.by.is_empty() && event.what.starts_with("placed in ") && !event.what.contains("; ");
            if is_order_alone {
                return None;
            }
            Some(one(event.at, &event.by, theirs, &event.what))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrive::arrive;
    use crate::source::{Commenters, SourceList};
    use crate::trello::TRELLO;

    /// A card is moved while there is a fault over its text: nothing of it comes, and all of it once it can be read.
    #[test]
    fn a_card_that_could_not_be_read_comes_whole_once_it_can() {
        let list = |name: &str| SourceList {
            id: name.to_owned(),
            name: name.to_owned(),
            is_archived: false,
            ..SourceList::default()
        };
        let card = |list: &str, text: &str| SourceCard {
            id: "card1".to_owned(),
            number: 1,
            title: "Quay 1".to_owned(),
            text: text.to_owned(),
            list: list.to_owned(),
            link: String::new(),
            is: Is::Work,
            order: 1,
            stands: Stands::Open,
            is_in_part: false,
            active: String::new(),
            people: Vec::new(),
            labels: Vec::new(),
            unknown_labels: 0,
            checklists: Vec::new(),
            due: None,
            says_done: false,
            files: 0,
            attached: Vec::new(),
            comments: 0,
            made_at: Instant::default(),
            made_by: None,
            is_own: false,
            ..SourceCard::default()
        };
        let source = |card: SourceCard| Source {
            tool: TRELLO,
            boards: vec![SourceBoard {
                id: "ferry".to_owned(),
                name: "Ferry app".to_owned(),
                commenters: Commenters::Members,
                lists: vec![list("Next up"), list("Doing")],
                cards: vec![card],
                ..SourceBoard::default()
            }],
        };
        fn of(board: &Board) -> Here<'_> {
            Here {
                board,
                people: &[],
                known: None,
                connection: "00000000000000ee",
                read_at: Instant::parse("2026-12-30T10:00:00Z").unwrap(),
                numbers: Numbered::Kept,
            }
        }
        let none = Board::default();
        let arrival = arrive(&source(card("Next up", "")), &of(&none), &Answers::default());
        let mut goes = arrival.shown().goes;
        let mut board = arrival.board(&none).unwrap();
        let mut prints = Prints::new();
        let mut looks = |board: &Board, card: SourceCard| {
            let following = Following {
                awaited: &Awaited::default(),
                goes: &goes,
                since: Instant::default(),
                prints: &prints,
                key: b"a key",
                followed: &BTreeSet::new(),
                went: &Went::default(),
                for_others: &[],
            };
            let changes = follow(&source(card), &of(board), &following).unwrap();
            for (card, print) in &changes.prints {
                prints.extend(print.map(|print| (card.clone(), print)));
            }
            goes.clone_from(&changes.goes);
            board_then(board, &changes.files)
        };
        board = looks(&board, card("Next up", ""));
        board = looks(&board, card("Doing", crate::withheld::tests::A_FAULT));
        assert_eq!(board.items().next().unwrap().list_name, "Next up");
        board = looks(&board, card("Doing", "It is mended."));
        let item = board.items().next().unwrap();
        assert_eq!(
            (item.list_name.as_str(), item.description.as_str()),
            ("Doing", "It is mended.")
        );
        // On its way there the same fault keeps that one here, and takes nothing else along.
        let mut random = |out: &mut [u8]| out.fill(7);
        let mut who = brigade_board::write::Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: Instant::parse("2026-12-30T11:00:00Z").unwrap(),
            random: &mut random,
        };
        let set = Fields {
            description: Some(crate::withheld::tests::A_FAULT.to_owned()),
            ..Fields::default()
        };
        let file = who.change(item, Some(set), "").unwrap();
        let board = board_then(&board, &[file]);
        let went = crate::back::Went::default();
        let back = crate::back::Back {
            tool: TRELLO,
            connection: "00000000000000ee",
            board: "ferry",
            goes: &goes,
            since: Instant::default(),
            files: None,
            went: &went,
            known: None,
            key: b"a key",
            waits: &BTreeSet::new(),
        };
        let there = source(card("Doing", "It is mended."));
        let way = crate::back::way(&board, &back, &there.boards[0], &[]);
        assert!(way.goes.is_empty());
        assert_eq!(way.stays[0].why, crate::back::Stays::Fault);
    }
}
