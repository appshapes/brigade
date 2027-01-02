//! What was changed here of work that came from another tool, as what is to be changed there.
//!
//! No list is kept of what waits. What has to go is read from the team's board each time it went on: a field of a work item goes
//! when somebody here set it last after the owner had turned the way back on, and it is another than the tool said last
//! (`brigade_board::elsewhere::Said`). Once it has gone, the card is read again, and [`crate::follow()`] says of it what is so there now.
//! So nothing is missed after a stop, and nothing that the tool or this server wrote is ever sent.
//!
//! What has gone already is remembered all the same ([`Went`]): a tool can give a text back in another form than it took it, and that
//! would go for ever. Whoever remembers nothing sends such a field once more. Of the comments the card says which of ours it has, as
//! long as nobody changed them there.
//!
//! It has no word of any tool's: what a request to one looks like is that tool's module's.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::elsewhere::{
    ARCHIVED, Elsewhere, PersonElsewhere, STANDS_DONE, STANDS_OPEN, SaidText, Theirs,
};
use brigade_board::item::{Comment, Item};
use brigade_board::people::Person;
use brigade_board::stands::{DONE, LATER, OPEN};
use brigade_board::text::same_without_case;
use brigade_board::time::Instant;
use ring::hmac;
use serde::{Deserialize, Serialize};

use crate::apart::apart;
use crate::arrive::{come_whole, known_cards, tags_each};
use crate::follow::goes_on;
use crate::made::Making;
use crate::right::KnownAs;
use crate::source::{
    Deed, Does, Given, Label, SourceBoard, SourceCard, SourcePerson, Stands, To, Tool, Ways, When,
};
use crate::withheld::{clean, has_password};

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
    /// By the card, what stands in its title or its text there since ours took the place of another, where the team's board has
    /// something else as the last that the tool said.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub there: BTreeMap<String, BTreeMap<Field, u64>>,
    /// By the card, the forms that the tool gave to titles and texts of ours: none of them is anybody's words.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub forms: BTreeMap<String, Vec<u64>>,
    /// By the card, the tags that ours put on it or took off it there, until it was read with them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, BTreeSet<u64>>,
    /// By the card, where ours puts it, by a way or in its list, until it was read. A tool where cards go by ways does not say who did that.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub steps: BTreeMap<String, Stepped>,
    /// The cards that a title or a text of ours goes to, until it was read who wrote there in the moment before it.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub texts: BTreeSet<String>,
    /// By the card, whom ours takes off it, until all of that has gone: once some of it did, the card says otherwise who had it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub off: BTreeMap<String, Off>,
    /// By the id of a work item that was made here, the card that is made for it there, until the work item says that it has one.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub making: BTreeMap<String, Making>,
    /// By the card that was made for a work item here while files went there: those that it had by then go too.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub along: BTreeMap<String, Along>,
    /// By the card that was made for a work item here, what of that it was not made with and does not have yet: it goes whenever it was set.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub owes: BTreeMap<String, BTreeSet<Field>>,
}

/// Where a change of ours puts a card at a tool that does not say who did it.

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stepped {
    /// The open list that it stands in then. None where it has ended.

    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    /// Whether the work is not going to be done then.
    pub is_dropped: bool,
    /// When somebody here last said what it carries: what they say later is not undone by it, and goes next.
    pub at: Instant,
}

impl Stepped {
    /// Whether a card that was read stands where it leads.
    fn is_there(&self, card: &SourceCard) -> bool {
        match &self.list {
            Some(list) => *list == card.list,
            None if self.is_dropped => card.stands == Stands::Dropped,
            None => is_done(card),
        }
    }
}

/// What of a work item from before its card was made goes onto it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Along {
    /// The word of the board's owner by which files went there then. By another one only later files go.
    pub since: Instant,
    /// What tells the text that the card was made with, where a file of ours stands by its name alone in it. None until the card was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<u64>,
}

/// Whom a change of ours takes off a card.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Off {
    /// What tells the change from another.
    pub of: u64,
    pub who: BTreeSet<u64>,
}

/// How many forms of the texts of one card are remembered.
const MOST_FORMS: usize = 8;

/// What a look saw of a card that something of ours went to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// What stands in a title or a text there, or that this is what the team's board has as the tool's.
    pub there: BTreeMap<Field, Option<u64>>,
    pub forms: Vec<u64>,
    /// What tells the text that it was made with, where its work item learned of it before anybody read it.
    pub made_with: Option<u64>,
    /// Its labels were read with what ours did to them.
    pub is_tagged: bool,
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
    /// Since when its files go there, where they do.
    pub files: Option<Instant>,
    pub went: &'a Went,
    /// Who somebody there is by the server's own word, which goes before the board's files.
    pub known: Option<&'a KnownAs>,
    /// What the marks in `went` are made with.
    pub key: &'a [u8],
    /// The files that are on their way to their cards, by their ids here: a text that shows one of them waits for it.
    pub waits: &'a BTreeSet<String>,
}

impl Back<'_> {
    fn is_waiting(&self, text: &str) -> bool {
        self.waits
            .iter()
            .any(|id| text.contains(&format!("](file:{id})")))
    }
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
    /// Its title is a line or a link alone, of which the tool would make something else than a card.
    NoCard,
    /// The work item takes no more changes, so that it could not say of a card that this is its own.
    Full,
    /// Trello has not answered for a card yet, this one's or another's: it gets its card after that.
    Waits,
    /// An answer was lost, and nothing tells whether it has a card.
    Unclear,
    /// The server cannot read what it wrote down of the cards that it asked for.
    Unread,
    /// It has no card after some minutes, and nothing that is known says why.
    NotMade,
    /// A fault of ours while its card was read.
    Fault,
    /// The card cannot go there from where it is.
    NoWay,
    /// It can once something is filled in on it there, and then goes by itself.
    AsksFirst,
    /// Something is to be filled in while it goes, which only somebody there can do.
    AsksDuring,
    /// It was dropped here, and the board's owner named nothing that dropped work goes to there.
    NotNamed,
    /// It was done here, and what the board's owner named for that is not there any more: they have to name another.
    DoneAgain,
    /// The same of one that was dropped here.
    DroppedAgain,
    /// It was dropped here, and a card of its kind has nothing of that name there.
    KindLacksIt,
    /// A new card of that kind wants something filled in there that nobody here can know.
    Wants,
}

impl Stays {
    /// Whether that says why a work item has no card yet, and nothing of one that has.
    #[must_use]
    pub fn is_of_none(self) -> bool {
        matches!(
            self,
            Self::NoCard | Self::Waits | Self::Unclear | Self::Unread | Self::NotMade | Self::Wants
        )
    }
}

/// One field, or a comment where there is none, that does not go.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Stayed {
    pub number: i64,
    pub why: Stays,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
    /// The name of the board that was asked for its card, where that is unclear.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// When that was asked, by the tool's clock: whoever has a card made all the same says so of this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked_at: Option<String>,
    /// When it was said last where it goes, as that was then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goes_to_at: Option<String>,
    /// What is to be filled in there, by the tool's names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<String>,
    /// Of a card that goes by ways, the way that it did not go.
    #[serde(flatten)]
    pub way: Option<Between>,
    /// What the tool calls a card of its kind, where that is why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The tool's own words, where it did not take it and said why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

/// From where to where a card was to go, by the tool's names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Between {
    pub from: String,
    /// None where the tool has no name for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

impl Stayed {
    #[must_use]
    pub const fn new(number: i64, why: Stays, field: Option<Field>) -> Self {
        Self {
            number,
            why,
            field,
            on: None,
            asked_at: None,
            goes_to_at: None,
            asks: Vec::new(),
            way: None,
            kind: None,
            says: None,
        }
    }
}

/// Who or what comes onto a card and goes off it, by their ids there. Whatever else is on it stays, also what somebody there puts on it at
/// this moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turns {
    pub on: Vec<String>,
    pub off: Vec<String>,
}

/// Where a card is to stand in its list there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum InList {
    #[default]
    First,
    /// Right behind this card, by its id there. One that is made in the same go goes by the id of its work item.
    Behind(String),
}

/// What is to be changed of a card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Set {
    pub title: Option<String>,
    pub text: Option<String>,
    /// The id of the list that it goes to.
    pub list: Option<String>,
    /// The way by which it goes there, or to how it stands then, by the tool's id for it: one for both. None where it can go anywhere.
    pub way: Option<String>,
    /// The same in the tool's words, for when it is not taken.
    pub between: Option<Between>,
    /// Where it stands in that list, or in the one that it is in.
    pub place: Option<InList>,

    pub people: Turns,
    /// Everybody who is on it then, in place of `people`, where somebody stays on it: the first there is whom it is given to.
    pub everybody: Option<Vec<String>>,
    pub labels: Turns,
    pub stands: Option<Stands>,
}

/// What goes to one card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goes {
    pub card: String,
    /// The number of its work item here.
    pub number: i64,
    pub set: Set,
    /// What is remembered of it once it has gone.
    pub fields: BTreeMap<Field, u64>,
    /// What is remembered, before it goes, of the tags that it puts on or takes off, and of whom it takes off.
    pub tags: BTreeSet<u64>,
    pub off: Option<Off>,
    /// The same of where it puts it, at a tool that has ways.
    pub step: Option<Stepped>,
    /// The comments, the oldest first, each with what is remembered of it.
    pub notes: Vec<(String, u64)>,
}

/// What goes, what does not, and which comments are there already.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    pub goes: Vec<Goes>,
    pub stays: Vec<Stayed>,
    pub are_there: Vec<u64>,
    /// The numbers here of the cards that this is of.
    pub read: BTreeSet<i64>,
    /// The cards of which the tool did not say where they can go: nothing is known of what stays there.
    pub untold: BTreeSet<String>,
    /// All that was to go when this was said, by the cards: what is written later is not judged by it.
    pub judged: BTreeMap<String, Marks>,
}

impl Way {
    /// Leaves only what is of these cards. A tool can give more than it was asked for, and does not say of those where they can go: what
    /// stays of them, and why, is as it was said last.
    #[must_use]
    pub fn of(mut self, cards: &BTreeSet<String>) -> Self {
        let judged = self.judged.iter().filter(|(card, _)| cards.contains(*card));
        let numbers: BTreeSet<i64> = judged.map(|(_, marks)| marks.number).collect();
        self.goes.retain(|goes| cards.contains(&goes.card));
        self.stays.retain(|one| numbers.contains(&one.number));
        self.read.retain(|number| numbers.contains(number));
        self.untold.retain(|card| cards.contains(card));
        self
    }
}

/// What of one card's work is to go: what tells it from another, and none of its words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub number: i64,
    pub fields: BTreeMap<Field, u64>,
    pub notes: Vec<u64>,
}

impl Marks {
    /// Whether all of it is in what was judged.
    #[must_use]
    pub fn is_in(&self, judged: &Self) -> bool {
        let mut fields = self.fields.iter();
        fields.all(|(field, mark)| judged.fields.get(field) == Some(mark))
            && self.notes.iter().all(|note| judged.notes.contains(note))
    }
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

pub(crate) struct Marker(hmac::Key);

impl Marker {
    pub(crate) fn new(key: &[u8]) -> Self {
        Self(hmac::Key::new(hmac::HMAC_SHA256, key))
    }

    /// Of a title or a text as it stands on a card there.
    pub(crate) fn there(&self, card: &str, field: Field, text: &str) -> u64 {
        let of = if field == Field::Title { "title" } else { "text" };
        self.of(&["there", card, of, text])
    }

    pub(crate) fn tag(&self, card: &str, tag: &str) -> u64 {
        self.of(&["tag", card, &tag.to_lowercase()])
    }

    fn person(&self, card: &str, id: &str) -> u64 {
        self.of(&["person", card, id])
    }

    /// Of what a card that is made for a work item would say, and where it would stand.
    pub(crate) fn words(&self, item: &Item) -> u64 {
        let tags = item.tags.join(",");
        let parts = [
            "made",
            &item.id,
            &item.title,
            &item.description,
            &item.list,
            &item.assignee_id,
            &tags,
        ];
        self.of(&parts)
    }

    /// Of a field of a work item, as [`Went::fields`] has it: what stands in it, and when somebody here set it. The same can be set
    /// again one day, and goes again.
    pub(crate) fn field(&self, card: &str, item: &Item, field: Field) -> u64 {
        let at = set_at(item, field).map_or_else(String::new, Instant::rfc3339);
        self.of(&[card, &stands_in(item, field), &at])
    }

    /// Of a comment here that goes to a card, or stays off it.
    pub(crate) fn note(&self, card: &str, change: &str) -> u64 {
        self.of(&["note", card, change])
    }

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

/// Which fields of a work item somebody here set last, and are others there. `is_there`: whether a text of ours is what stands there,
/// where that is another than the tool said last. `owes`: what goes also where it was set before.
fn others(
    item: &Item,
    from: &Elsewhere,
    (since, owes): (Instant, Option<&BTreeSet<Field>>),
    is_there: impl Fn(Field, &str) -> Option<bool>,
) -> Vec<Field> {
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
    // One that is finished there is on its board still, and goes on there when it does here.
    let is_ended = !is_open && item.state != LATER || is_open && from.stands == STANDS_DONE;
    // Somebody who is known by a label alone is nobody that the tool can have named.
    let is_given = said.assignee_id != item.assignee_id || item.assignee_id.is_empty() && !item.unassigned();
    let same_tags = item.tags.len() == from.tags.len() && { item.tags.iter() }
        .all(|tag| from.tags.iter().any(|had| same_without_case(had, tag)));
    let is_other =
        |field: Field, said: &SaidText, text: &str| !said.is(text) || is_there(field, text) == Some(false);
    let all = [
        // One of two texts that stand beside each other goes once somebody has chosen.
        (
            Field::Title,
            ours.title,
            is_other(Field::Title, &said.title, &item.title) && item.title_beside.is_empty(),
        ),
        (
            Field::Text,
            ours.description,
            is_other(Field::Text, &said.description, &item.description) && item.description_beside.is_empty(),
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
    let all = all.into_iter().filter(|(field, at, is_other)| {
        *is_other && (is_new(*at) || owes.is_some_and(|owes| owes.contains(field)))
    });
    all.map(|(field, ..)| field).collect()
}

/// What has to go, by the number of the work item, whatever stands in the way of it there.
#[must_use]
pub fn due<'a>(board: &'a Board, back: &Back<'_>) -> Vec<Due<'a>> {
    let marks = Marker::new(back.key);
    let mut all = Vec::new();
    for (card, item) in known_cards(back.tool, board) {
        let from = item.elsewhere.as_ref();
        let Some(from) =
            from.filter(|from| from.connection == back.connection && from.board_id == back.board)
        else {
            continue;
        };
        if ![STANDS_OPEN, ARCHIVED, STANDS_DONE].contains(&from.stands.as_str()) {
            continue;
        }
        // What was written before the card came onto this board was not written for whoever reads it.
        let since = item.said.on_since.map_or(back.since, |on| on.max(back.since));
        let went = back.went.fields.get(card);
        let there = back.went.there.get(card);
        let is_there = |field: Field, text: &str| {
            let there = there.and_then(|there| there.get(&field))?;
            Some(*there == marks.there(card, field, text))
        };
        let mut others = others(item, from, (since, back.went.owes.get(card)), is_there);
        if !others.contains(&Field::Text) && shows_more(back, (item, from, card)) {
            others.push(Field::Text);
        }
        let fields = { others.into_iter() }
            .filter(|field| back.tool.takes.fields.contains(field))
            .map(|field| (field, marks.field(card, item, field)))
            .filter(|(field, mark)| went.and_then(|went| went.get(field)) != Some(mark))
            .filter(|(field, _)| *field != Field::Text || !back.is_waiting(&item.description))
            .collect();
        let notes = { item.comments.iter() }
            .filter(|one| one.theirs.is_none() && one.decision.is_none() && one.at > since)
            // Those behind one that waits do too: they stand there in the order in which they were written.
            .take_while(|one| !back.is_waiting(&one.text))
            .map(|one| (one, marks.note(card, &one.change)))
            .filter(|(_, mark)| !back.went.notes.contains(mark))
            .filter(|_| back.tool.takes.comment.is_some())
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

/// Whether the text that a card was made with is there still, as far as is known, and would show a file by now that it only names: the files
/// of a work item go onto its card once that is there. By a later yes of the board's owner than the one that it was made by nothing from before
/// goes, and so it does not either.
fn shows_more(back: &Back<'_>, (item, from, card): (&Item, &Elsewhere, &str)) -> bool {
    if from.stands != STANDS_OPEN || !item.description_beside.is_empty() {
        return false;
    }
    let there = back.went.there.get(card);
    let there = there.and_then(|there| there.get(&Field::Text));
    let Some((along, there)) = back.went.along.get(card).zip(there) else {
        return false;
    };
    let forms = forms(&item.description, (item, back.tool, card));
    forms.shows != forms.names && along.text == Some(*there) && back.files == Some(along.since)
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
        Field::State => item.state.clone(),
    }
}

/// When somebody here set a field last.
pub(crate) fn set_at(item: &Item, field: Field) -> Option<Instant> {
    let ours = &item.ours;
    match field {
        Field::Title => ours.title,
        Field::Text => ours.description,
        Field::List => ours.list,
        Field::Place => ours.place,
        Field::Person => ours.assignee,
        Field::Tags => ours.tags,
        Field::State => ours.state,
    }
}

impl Went {
    /// What is asked for `settle`: as if nothing had gone, but with what is known to stand there.
    #[must_use]
    pub fn unsent(&self) -> Self {
        Self {
            there: self.there.clone(),
            along: self.along.clone(),
            owes: self.owes.clone(),
            ..Self::default()
        }
    }

    /// Whether the files of its work item go onto this card because it was made for it, also where that is not yet said of it.
    #[must_use]
    pub fn goes_along(&self, card: &str) -> bool {
        let is_made = |making: &Making| making.files.is_some() && making.card.id == card;
        self.along.contains_key(card) || self.making.values().any(is_made)
    }

    /// Has the tool say of the cards that were read and stand where a way of ours led that it was ours: to another list, to an end, or back
    /// from one. Then it is nobody's news, and what somebody did here meanwhile stands, and goes next.
    pub fn says_whose(&mut self, board: &mut SourceBoard) {
        for card in &board.cards {
            let step = self.steps.remove(&card.id);
            let Some(Stepped { list, at, .. }) = step.filter(|step| step.is_there(card)) else {
                continue;
            };
            let ends = if list.is_some() {
                Does::Opens
            } else {
                Does::Archives
            };
            let all = [Does::Moves, ends];
            board.deeds.extend(all.map(|does| Deed {
                card: card.id.clone(),
                does,
                list: card.list.clone(),
                by: SourcePerson::default(),
                is_own: true,
                at,
                was: None,
                off: None,
            }));
        }
    }

    /// Takes in what a look saw, and forgets the cards that are open there no more, but for the forms of their texts: one that is opened
    /// again has them still.
    pub fn sees(&mut self, changes: &crate::Changes) {
        for (card, seen) in &changes.seen {
            for (field, there) in &seen.there {
                let had = self.there.entry(card.clone()).or_default();
                match there {
                    Some(mark) => had.insert(*field, *mark),
                    None => had.remove(field),
                };
            }
            // Of one that nobody had read when its work item learned of it.
            if let Some(along) = self.along.get_mut(card).filter(|along| along.text.is_none()) {
                along.text = seen.made_with;
            }
            if !seen.forms.is_empty() {
                let had = self.forms.entry(card.clone()).or_default();
                had.retain(|mark| !seen.forms.contains(mark));
                had.extend(&seen.forms);
                had.drain(..had.len().saturating_sub(MOST_FORMS));
            }
            if seen.is_tagged {
                self.tags.remove(card);
            }
        }
        for (card, _) in changes.prints.iter().filter(|(_, print)| print.is_none()) {
            self.there.remove(card);
            self.tags.remove(card);
            self.texts.remove(card);
            self.off.remove(card);
            self.along.remove(card);
            self.owes.remove(card);
        }
        for item in &changes.bound {
            let Some(making) = self.making.remove(item) else {
                continue;
            };
            // One that left the board before anybody read it takes none.
            let card = making.card.id;
            if !making.owes.is_empty() && changes.seen.contains_key(&card) {
                self.owes.insert(card.clone(), making.owes);
            }
            if let Some((since, seen)) = making.files.zip(changes.seen.get(&card)) {
                let text = seen.there.get(&Field::Text).copied().flatten();
                self.along.insert(card, Along { since, text });
            }
        }
        self.there.retain(|_, fields| !fields.is_empty());
    }

    /// Forgets the fields that are by now what they are there: the same can go again one day. `due` is asked of [`Self::unsent`].
    pub fn settle(&mut self, due: &BTreeMap<String, Marks>) {
        self.fields.retain(|card, fields| {
            let still = due.get(card);
            fields.retain(|field, _| still.is_some_and(|due| due.fields.contains_key(field)));
            !fields.is_empty()
        });
        self.owes.retain(|card, owes| {
            let still = due.get(card);
            owes.retain(|field| still.is_some_and(|due| due.fields.contains_key(field)));
            !owes.is_empty()
        });
        let still = |card: &String| due.get(card)?.fields.get(&Field::Person);
        self.off.retain(|card, off| still(card) == Some(&off.of));
        let notes: BTreeSet<u64> = { due.values() }.flat_map(|due| &due.notes).copied().collect();
        self.notes.retain(|mark| notes.contains(mark));
    }
}

/// A work item, with the tool and the id of its card there.
type Of<'a> = (&'a Item, Tool, &'a str);

/// How a comment of ours stands there: under this server's name, so it says first who wrote it.
fn said_there(comment: &Comment, of: Of<'_>) -> Forms {
    // A label can be a mail address, which is nobody's business there.
    let who = comment.by.split('@').next().filter(|who| !who.is_empty());
    let who = who.unwrap_or("Somebody");
    let how = if comment.session.is_empty() {
        ""
    } else {
        ", in a coding session"
    };
    let says = |text: String| format!("{who}{how}:\n\n{text}");
    let forms = forms(&comment.text, of);
    Forms {
        shows: says(forms.shows),
        names: says(forms.names),
    }
}

/// How a text of ours stands there: what comes back of it is a form of our text and nobody's words.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Forms {
    /// With each file of ours that hangs on the card shown as the tool shows its own.
    shows: String,
    /// With the name alone of each. A text that went before its files could is so.
    names: String,
}

impl Forms {
    /// Whether it is the text that stands on that card, whatever addresses its files had when it went.
    fn is(&self, (tool, card): (Tool, &str), text: &str) -> bool {
        let names = |text: &str| (tool.takes.with_names)(card, text).trim().to_owned();
        [&self.shows, &self.names]
            .iter()
            .any(|form| form.trim() == text.trim())
            || names(&self.names) == names(text)
            || (tool.takes.comes_back)(&self.names).trim() == text.trim()
    }

    /// The one that goes: that with the names where the other is too long.
    fn goes(self, most: usize) -> String {
        match self.shows.chars().count() > most {
            true => self.names,
            false => self.shows,
        }
    }
}

fn forms(text: &str, (item, tool, card): Of<'_>) -> Forms {
    let address = |id: &str| {
        let file = item
            .files
            .iter()
            .find(|file| file.id == id && !file.went.is_empty())?;
        (tool.takes.shows)(card, &file.went, &file.name)
    };
    Forms {
        shows: with_files(text, address),
        names: with_files(text, |_| None),
    }
}

/// Whether what stands on a card is a text of ours with a file of ours in it: by its name, or as the tool shows one.
pub(crate) fn shows_ours(ours: &str, of: Of<'_>, there: &str) -> bool {
    let forms = forms(ours, of);
    forms.names != ours && forms.is((of.1, of.2), there)
}

/// A text of ours with the address that each file of ours has there, where it has one, and with its name alone where it has none:
/// `![quay-3.jpg](file:3f2a9c01d4e87b56)` leads nowhere there.
#[must_use]
pub fn with_files(text: &str, address: impl Fn(&str) -> Option<String>) -> String {
    const BEHIND: &str = "](file:";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("![") {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let named = from[2..].split_once(BEHIND).and_then(|(name, behind)| {
            let (id, behind) = (behind.get(..16)?, behind.get(16..)?.strip_prefix(')')?);
            let is_id = id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
            (is_id && !name.contains([']', '\n'])).then_some((name, id, behind))
        });
        if let Some((name, id, behind)) = named {
            match address(id) {
                Some(address) => out.extend(["![", name, "](", &address, ")"]),
                None => out.push_str(name),
            }
            rest = behind;
        } else {
            out.push_str("![");
            rest = &from[2..];
        }
    }
    out + rest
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
    let due = due(board, back);
    all.judged = marks(&due);
    let marks = Marker::new(back.key);
    // Where those of them stand there that go to another place is known only once they were told where.
    let goes = { due.iter() }.filter(|due| {
        let fields = &due.fields;
        fields.contains_key(&Field::List) || fields.contains_key(&Field::Place)
    });
    let mut row = Row {
        moving: goes.map(|due| due.card).collect(),
        placed: Vec::new(),
    };
    for due in &due {
        let Some(card) = cards.get(due.card) else {
            continue;
        };
        let one = One {
            board,
            back,
            there,
            labels: &labels,
            marks: &marks,
            row: &row,
            due,
            card,
        };
        let number = due.item.number;
        all.read.insert(number);
        let Some(its) = apart(|| one.goes()) else {
            let (why, field) = (Stays::Fault, None);
            all.stays.push(Stayed::new(number, why, field));
            continue;
        };
        for Set { list, place, .. } in its.goes.iter().map(|goes| &goes.set) {
            if let Some(place) = place {
                let list = list.as_ref().unwrap_or(&card.list);
                row.placed.push((due.card, list.clone(), place.clone()));
            }
        }
        all.goes.extend(its.goes);
        all.stays.extend(its.stays);
        all.are_there.extend(its.are_there);
        all.untold.extend(its.untold);
    }
    all
}

/// Where the cards of one batch go.
#[derive(Default)]
pub(crate) struct Row<'a> {
    /// All that are to go to another place, by their ids.
    pub(crate) moving: BTreeSet<&'a str>,
    /// Those of them that were told where: the list and the place there, in the order in which they go.
    pub(crate) placed: Vec<(&'a str, String, InList)>,
}

/// The lists there that stand for one here, in their order there.
pub(crate) fn lists_for<'a>(
    there: &'a SourceBoard,
    back: &'a Back<'_>,
    key: &'a str,
) -> impl Iterator<Item = &'a str> + Clone {
    let goes = move |list: &&crate::source::SourceList| {
        !list.is_archived && back.goes.get(&list.id).is_some_and(|to| to == key)
    };
    there.lists.iter().filter(goes).map(|list| list.id.as_str())
}

/// What a work item goes by in a row there: its card, or itself where it has none yet.
fn stands_as<'a>(item: &'a Item, back: &Back<'_>) -> &'a str {
    let from = item.elsewhere.as_ref();
    let from = from.filter(|from| from.tool == back.tool.key);
    from.map_or(item.id.as_str(), |from| from.id.as_str())
}

/// Where a work item goes among the cards of a list there: right behind the one that it is behind here, or before the one that it is
/// before, and last where the list has neither.
pub(crate) fn place_in(
    there: &SourceBoard,
    batch: &Row<'_>,
    (board, back): (&Board, &Back<'_>),
    list: &str,
    item: &Item,
) -> InList {
    let its = stands_as(item, back);
    let cards = { there.cards.iter() }
        .filter(|card| card.stands.is_open())
        .map(|card| {
            (
                (card.order, card.rank.as_str()),
                card.id.as_str(),
                card.list.as_str(),
            )
        });
    let others = { there.others.iter() }
        .map(|row| ((row.order, row.rank.as_str()), row.id.as_str(), row.list.as_str()));
    let mut had = BTreeSet::new();
    let mut stand: Vec<((u64, &str), &str)> = { cards.chain(others) }
        .filter(|(_, id, _)| *id != its && !batch.moving.contains(id) && had.insert(*id))
        .filter(|(_, _, of)| *of == list)
        .map(|(order, id, _)| (order, id))
        .collect();
    stand.sort_unstable();
    let mut row: Vec<&str> = stand.into_iter().map(|(_, id)| id).collect();
    for (id, _, at) in { batch.placed.iter() }.filter(|(_, of, _)| of == list) {
        if *id == its || row.contains(id) {
            continue;
        }
        let nth = match at {
            InList::First => 0,
            InList::Behind(one) => row
                .iter()
                .position(|had| had == one)
                .map_or(row.len(), |nth| nth + 1),
        };
        row.insert(nth, id);
    }
    let mut here: Vec<(String, &str)> = { board.items() }
        .filter(|one| one.list == item.list && [OPEN, LATER].contains(&one.state.as_str()))
        .map(|one| (one.standing(), stands_as(one, back)))
        .collect();
    here.sort();
    let nth = here.iter().position(|(_, one)| *one == its);
    let (before, after) = here.split_at(nth.unwrap_or(here.len()));
    let stands = |one: &str| row.iter().position(|had| *had == one);
    let before = before.iter().rev().find_map(|(_, one)| stands(one));
    let after = after.iter().find_map(|(_, one)| stands(one));
    let at = before.map(|at| at + 1).or(after).unwrap_or(row.len());
    { at.checked_sub(1) }.map_or(InList::First, |at| InList::Behind(row[at].to_owned()))
}

/// Who on the team's board an account there is, by the server's own word or by the board's.
pub(crate) fn person_there(board: &Board, known: Option<&KnownAs>, tool: &str, id: &str) -> Option<String> {
    let said = known.and_then(|known| known.get(&(tool.to_owned(), id.to_owned())));
    let theirs = Theirs {
        tool: tool.to_owned(),
        by: id.to_owned(),
        ..Theirs::default()
    };
    let is_it = |one: &PersonElsewhere| one.tool == tool && one.id == id;
    let has_it = || { board.people.everyone() }.find(|who| who.elsewhere.iter().any(is_it));
    let who = { said.map(String::as_str) }
        .or_else(|| board.people.is_there(&theirs))
        .map(str::to_owned);
    who.or_else(|| has_it().map(|who| who.id.clone()))
}

/// Whether an account there is a person of the team's board.
pub(crate) fn is_person(board: &Board, back: &Back<'_>, id: &str, person: &str) -> bool {
    let people = &board.people;
    let of_there = (back.tool.key.to_owned(), id.to_owned());
    let said = { back.known }.and_then(|known| people.now(known.get(&of_there)?));
    if let Some(said) = said {
        return people.now(person).is_some_and(|person| person.id == said.id);
    }
    let theirs = Theirs {
        tool: back.tool.key.to_owned(),
        by: id.to_owned(),
        ..Theirs::default()
    };
    let of = people.everyone().find(|one| one.id == person);
    let is_known = |one: &PersonElsewhere| one.tool == theirs.tool && one.id == id;
    people.is_there(&theirs) == Some(person) || of.is_some_and(|one| one.elsewhere.iter().any(is_known))
}

/// Whether the work was done there, on its board's lists or off them.
fn is_done(card: &SourceCard) -> bool {
    card.stands == Stands::Done || card.says_done && card.stands.is_open()
}

/// How a card goes at a tool that has ways.
#[derive(Default)]
struct Step {
    way: Option<String>,
    list: Option<String>,
    between: Option<Between>,
}

struct One<'a> {
    marks: &'a Marker,
    row: &'a Row<'a>,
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
        let (item, tool) = (self.due.item, self.back.tool);
        let mut set = Set::default();
        let (mut fields, mut tags) = (BTreeMap::new(), BTreeSet::new());
        for (field, mark) in &self.due.fields {
            match self.set(*field, (&mut set, &mut tags)) {
                Ok(()) => drop(fields.insert(*field, *mark)),
                Err(Some(why)) => all.stays.push(Stayed {
                    asks: self.asks(why),
                    way: self.between(why),
                    kind: (why == Stays::KindLacksIt).then(|| clean(&self.card.kind).text),
                    ..Stayed::new(item.number, why, Some(*field))
                }),
                Err(None) => drop(all.untold.insert(self.card.id.clone())),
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
            let text = said_there(one, (item, tool, self.due.card));
            if let Some(at) = there.iter().position(|had| text.is((tool, &self.card.id), had)) {
                there.swap_remove(at);
            }
        }
        let mut notes = Vec::new();
        for (comment, mark) in &self.due.notes {
            let text = said_there(comment, (item, tool, self.due.card));
            if let Some(at) = there.iter().position(|had| text.is((tool, &self.card.id), had)) {
                there.swap_remove(at);
                all.are_there.push(*mark);
                continue;
            }
            let most = tool.takes.comment.unwrap_or_default();
            let text = text.goes(most);
            let why = match () {
                () if text.chars().count() > most => Stays::TooLong,
                () if has_password(&item.title, &comment.text) => Stays::Password,
                () => {
                    notes.push((text, *mark));
                    continue;
                }
            };
            all.stays.push(Stayed::new(item.number, why, None));
        }
        if set != Set::default() || !notes.is_empty() || !fields.is_empty() {
            all.goes.push(Goes {
                card: self.card.id.clone(),
                number: item.number,
                step: self.puts(&set),

                set,
                off: { self.due.fields.get(&Field::Person) }
                    .filter(|_| fields.contains_key(&Field::Person))
                    .map(|of| self.off(*of)),
                fields,
                tags,
                notes,
            });
        }
        all
    }

    /// What is remembered of where this puts the card.
    fn puts(&self, set: &Set) -> Option<Stepped> {
        let list = match &set.way {
            Some(_) => set.list.clone(),
            None => {
                let is_put = set.place.is_some() && self.card.ways != Ways::Anywhere;
                is_put.then(|| self.card.list.clone())
            }
        };
        let (item, ours) = (self.due.item, &self.due.item.ours);
        (set.way.is_some() || list.is_some()).then(|| Stepped {
            list,
            is_dropped: !goes_on(&item.state) && item.state != DONE,
            at: ours.list.max(ours.state).max(ours.place).unwrap_or_default(),
        })
    }

    /// What a field changes of the card, or why it does not go. None where that is not known before the next reading.
    fn set(&self, field: Field, (set, tags): (&mut Set, &mut BTreeSet<u64>)) -> Result<(), Option<Stays>> {
        let item = self.due.item;
        let takes = self.back.tool.takes;
        let text = |text: &str, there: &str, most: usize, is_whole: bool, is_held: bool| match () {
            () if !is_whole => Err(Stays::NotWhole),
            () if is_held => Err(Stays::Password),
            () if text.chars().count() > most => Err(Stays::TooLong),
            // Somebody there wrote the same, or it was settled for what stands there.
            () => Ok((text != there).then(|| text.to_owned())),
        };
        let (title, description) = come_whole(self.card);
        match field {
            Field::Title => {
                let is_held = clean(&item.title).is_held;
                set.title = text(&item.title, &self.card.title, takes.title, title, is_held)?;
            }
            Field::Text => {
                let ours = forms(&item.description, (item, self.back.tool, self.due.card));
                let is_held = has_password(&item.title, &ours.names);
                // One that went with the names alone does not go once more for its files, but for the one that the card was made with.
                let is_more = { item.elsewhere.as_ref() }
                    .is_some_and(|from| shows_more(self.back, (item, from, self.due.card)));
                let is = |ours: &str| ours == self.card.text || (takes.comes_back)(ours) == self.card.text;
                let is_there = is(&ours.shows) || is(&ours.names) && !is_more;
                let ours = if is_there {
                    self.card.text.clone()
                } else {
                    ours.goes(takes.text)
                };
                let is_whole = description && !self.card.has_lost;
                set.text = text(&ours, &self.card.text, takes.text, is_whole, is_held)?;
            }
            Field::List if self.card.ways != Ways::Anywhere => {
                let step = self.step()?;
                // What has ended stands in no row there.
                if step.way.is_none() || step.list.is_some() {
                    let list = step.list.as_ref().unwrap_or(&self.card.list);
                    set.place = Some(self.place(list));
                }
                (set.way, set.list, set.between) = (step.way, step.list, step.between);
            }
            Field::List => {
                let list = self.list().ok_or(Stays::NoList)?;
                if list != self.card.list {
                    set.list = Some(list.to_owned());
                }
                set.place = Some(self.place(list));
            }
            Field::Place => set.place = Some(self.place(&self.card.list)),

            Field::Person => (set.people, set.everybody) = self.people()?,
            Field::Tags => (set.labels, *tags) = self.labels(),
            Field::State => {
                let stands = match item.state.as_str() {
                    OPEN => Stands::Open,
                    DONE => Stands::Done,
                    _ => Stands::Dropped,
                };
                if self.card.ways == Ways::Anywhere {
                    set.stands = Some(stands);
                } else {
                    let step = self.step()?;
                    set.stands = step.way.is_some().then_some(stands);

                    (set.way, set.list, set.between) = (step.way, step.list, step.between);
                }
            }
        }
        Ok(())
    }

    /// The one step that brings the card to where its work item is, at a tool that has ways: into a list, or to an end, which is the list
    /// for finished work here as well. It asks for nothing that somebody would have to fill in.
    fn step(&self) -> Result<Step, Option<Stays>> {
        let Some(to) = self.leads_to().ok_or(Stays::NoList)? else {
            return Ok(Step::default());
        };
        let Ways::These(ways) = &self.card.ways else {
            return Err(None);
        };
        let mut all = to
            .iter()
            .flat_map(|to| ways.iter().filter(move |way| way.to == *to));
        if let Some(way) = all.clone().find(|way| way.wants.is_empty()) {
            return Ok(Step {
                way: Some(way.id.clone()),
                list: match &way.to {
                    To::List(list) => Some(list.clone()),
                    To::Done | To::Dropped => None,
                },
                between: Some(self.to(&way.to)),
            });
        }
        let first = all.next().ok_or_else(|| match () {
            () if to == [To::Done] && self.there.to_name.contains(&To::Done) => Stays::DoneAgain,
            () if to == [To::Dropped] && self.there.to_name.contains(&To::Dropped) => Stays::DroppedAgain,
            () if to == [To::Dropped] && self.there.dropped_as.is_none() => Stays::NotNamed,
            () if to.iter().all(|to| self.card.kind_lacks.contains(to)) => Stays::KindLacksIt,
            () => Stays::NoWay,
        })?;
        let is_during = first.wants.iter().any(|one| one.when == When::OnlyDuring);
        Err(Some(if is_during {
            Stays::AsksDuring
        } else {
            Stays::AsksFirst
        }))
    }

    /// Where a way would have to lead to, the best first; within that none where the card is there already, and none at all where no list
    /// there stands for the one here.
    fn leads_to(&self) -> Option<Option<Vec<To>>> {
        let (item, card) = (self.due.item, self.card);
        let is_open = goes_on(&item.state);
        let finished = self.board.finished_list().map(|list| list.key.as_str());
        if item.state == DONE || is_open && finished == Some(item.list.as_str()) {
            return Some((!is_done(card)).then(|| vec![To::Done]));
        }
        if !is_open {
            return Some((card.stands != Stands::Dropped).then(|| vec![To::Dropped]));
        }
        let lists: Vec<&str> = lists_for(self.there, self.back, &item.list).collect();
        if lists.is_empty() {
            return None;
        }
        let is_there = card.stands.is_open() && lists.contains(&card.list.as_str());
        Some((!is_there).then(|| lists.into_iter().map(|list| To::List(list.to_owned())).collect()))
    }

    /// From where the card stands to there, in the tool's words.
    fn to(&self, to: &To) -> Between {
        let named = |id: &String| {
            let list = { self.there.lists.iter() }.find(|list| list.id == *id);
            list.map(|list| &list.name)
        };
        let stands = Some(&self.card.stands_as).filter(|word| !word.is_empty());
        let to = match to {
            To::List(list) => named(list),
            To::Done => self.there.done_as.as_ref(),
            To::Dropped => self.there.dropped_as.as_ref(),
        };
        let clean = |name: &String| clean(name).text;
        Between {
            from: { stands.or_else(|| named(&self.card.list)) }.map_or_else(String::new, clean),
            to: to.map(clean),
        }
    }

    /// The same for a card that stays, where it is its way that does not go.
    fn between(&self, why: Stays) -> Option<Between> {
        use Stays::{AsksDuring, AsksFirst, DoneAgain, DroppedAgain, KindLacksIt, NoWay, NotNamed};
        let is_way = matches!(
            why,
            NoWay | AsksFirst | AsksDuring | NotNamed | DoneAgain | DroppedAgain | KindLacksIt
        );
        is_way.then_some(self.to(self.leads_to()??.first()?))
    }

    /// What is to be filled in there before the card can go, or while it does.
    fn asks(&self, why: Stays) -> Vec<String> {
        let (Ways::These(ways), Some(Some(to))) = (&self.card.ways, self.leads_to()) else {
            return Vec::new();
        };
        let when = match why {
            Stays::AsksFirst => When::Before,
            Stays::AsksDuring => When::OnlyDuring,
            _ => return Vec::new(),
        };
        let first = to.iter().find_map(|to| ways.iter().find(|way| way.to == *to));
        let asks = first.into_iter().flat_map(|way| &way.wants);
        asks.filter(|one| one.when == when)
            // As it was named there: only what comes onto the board was looked through.
            .map(|one| clean(&one.field).text)
            .collect()
    }

    /// The list there that stands for the one here: the one that it is in, when that does, else the first.
    fn list(&self) -> Option<&str> {
        let mut all = lists_for(self.there, self.back, &self.due.item.list);
        let first = all.clone().next();
        let its = all.find(|list| *list == self.card.list);
        its.or(first)
    }

    fn place(&self, list: &str) -> InList {
        place_in(self.there, self.row, (self.board, self.back), list, self.due.item)
    }

    /// Whether an account there is a person of the team's board.
    fn is(&self, id: &str, person: &str) -> bool {
        is_person(self.board, self.back, id, person)
    }

    /// Whether somebody who is on the card goes off it, because it was theirs. Where some of this change went already, that was judged
    /// before: by now the card says of somebody else that it is theirs.
    fn goes_off(&self, id: &str) -> bool {
        let mark = self.due.fields.get(&Field::Person);
        let begun = { self.back.went.off.get(&self.card.id) }.filter(|off| Some(&off.of) == mark);
        if let Some(begun) = begun {
            return begun.who.contains(&self.marks.person(&self.card.id, id));
        }
        let from = self.due.item.elsewhere.as_ref();
        let had = from
            .map(|from| from.given(&self.board.people))
            .unwrap_or_default();
        !had.is_empty() && self.is(id, &had)
    }

    /// What is remembered of whom this takes off the card.
    fn off(&self, of: u64) -> Off {
        let begun = { self.back.went.off.get(&self.card.id) }.filter(|off| off.of == of);
        if let Some(begun) = begun {
            return begun.clone();
        }
        let who = { self.card.people.iter() }.filter(|id| self.goes_off(id));
        let who = who.map(|id| self.marks.person(&self.card.id, id)).collect();
        Off { of, who }
    }

    /// Who somebody is at a tool that does not say who is on its board: what is known of its people is whom its cards name. Whether it lets
    /// them have a card it says to the request.
    fn account<'b>(&'b self, who: &'b Person) -> Option<&'b str> {
        if self.back.tool.takes.people != Given::One {
            return None;
        }
        let tool = self.back.tool.key;
        let is_who = |person: &str| self.board.people.now(person).is_some_and(|one| one.id == who.id);
        let mut known = self.back.known.into_iter().flatten();
        let said = known.find(|((of, _), person)| of == tool && is_who(person));
        let mut its = who.elsewhere.iter().filter(|one| one.tool == tool);
        said.map(|((_, id), _)| id.as_str()).or_else(|| {
            its.find(|one| self.is(&one.id, &who.id))
                .map(|one| one.id.as_str())
        })
    }

    /// Whoever it is given to here comes onto it, and whoever it was given to before goes off it.
    fn people(&self) -> Result<(Turns, Option<Vec<String>>), Stays> {
        let item = self.due.item;
        let people = &self.board.people;
        let mut then = Turns::default();
        let mut stays = None;
        if !item.unassigned() {
            let who = people.now(&item.assignee_id).ok_or(Stays::NobodyThere)?;
            let mut on_board = self.there.people.iter().map(|one| one.id.as_str());
            let who = on_board
                .find(|id| self.is(id, &who.id))
                .or_else(|| self.account(who))
                .ok_or(Stays::NobodyThere)?;
            stays = Some(who);
            if !self.card.people.iter().any(|id| id == who) {
                then.on.push(who.to_owned());
            }
        }
        let off = { self.card.people.iter() }.filter(|id| self.goes_off(id));
        then.off
            .extend(off.filter(|id| Some(id.as_str()) != stays).cloned());
        let mut stay = { self.card.people.iter() }
            .filter(|id| !then.off.contains(id) && Some(id.as_str()) != stays)
            .peekable();
        let Some(first) = stays.filter(|_| stay.peek().is_some()) else {
            return Ok((then, None));
        };
        let all: Vec<String> = [first.to_owned()].into_iter().chain(stay.cloned()).collect();
        Ok((Turns::default(), (all != self.card.people).then_some(all)))
    }

    /// The labels that are no tag here any more go off it, and one that a tag here comes from goes onto it. No label is made. With what is
    /// remembered of the tags that this changes there.
    fn labels(&self) -> (Turns, BTreeSet<u64>) {
        let item = self.due.item;
        let from = item
            .elsewhere
            .as_ref()
            .map(|from| from.tags.as_slice())
            .unwrap_or_default();
        let has = |tags: &[String], tag: &str| tags.iter().any(|had| same_without_case(had, tag));
        let mut left = self.card.labels.clone();
        let (mut then, mut tags) = (Turns::default(), BTreeSet::new());
        for (id, label, tag) in self.labels {
            let nth = left.iter().position(|had| had == label);
            if let Some(nth) = nth {
                left.swap_remove(nth);
            }
            let (is_on, is_tag) = (nth.is_some(), has(&item.tags, tag));
            if is_tag == has(from, tag) || is_on == is_tag {
                continue;
            }
            let turns = if is_tag { &mut then.on } else { &mut then.off };
            turns.push(id.clone());
            tags.insert(self.marks.tag(&self.card.id, tag));
        }
        (then, tags)
    }
}
