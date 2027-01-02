//! What becomes of the work of another tool on a team's board.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::{
    Fields, MAX_COMMENT, MAX_DESCRIPTION, MAX_ITEMS, MAX_LABEL, MAX_LIST_NAME, MAX_NUMBER, MAX_TAG, MAX_TAGS,
    MAX_TITLE, clean_label,
};
use brigade_board::elsewhere::{
    ARCHIVED, Added, AddedLine, Elsewhere, LET_GO, MAX_LINES, MAX_NAME, OnCard, PersonElsewhere, STANDS_DONE,
    STANDS_OPEN, Theirs, Tick as Ticked, TickList, in_tool, nth_there, numbered_there, with_behind,
};
use brigade_board::item::Item;
use brigade_board::lists::List;
use brigade_board::people::{Person, same_member};
use brigade_board::place::InRow;
use brigade_board::projects::ProjectFields;
use brigade_board::stands::{DONE, DROPPED, OPEN};
pub(crate) use brigade_board::text::cut_at_a_word;
use brigade_board::text::{block, line, lower, same_without_case, without_case};
use brigade_board::time::Instant;
use brigade_board::versions::{Over, TextVersion};
use brigade_board::write::{Author, File, Refused};
use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};

use crate::apart::apart;
use crate::attached::{links, stay};
use crate::copies::{self, Copies, Tied};
use crate::follow::{board_then, goes_on, tags_then};
use crate::lists::{self, Ours, Plan};
pub use crate::lists::{By, Goes, ListGoes, Shown};
use crate::numbers::{self, FAR};
use crate::releases::{self, PROJECT, ProjectComes, ReleaseComes};
use crate::right::KnownAs;
use crate::source::{
    Commenters, Is, Label, Line, Means, NotHere, Other, Piece, Source, SourceBoard, SourceCard, SourceNote,
    SourcePerson, SourceTag, Stands, Tool, Uses, Writers,
};
use crate::withheld::{Cleaned, clean, clean_under, looked_through};

/// How many cards of another tool a board takes, so that a team is never full by them.
pub const MOST_CARDS: usize = 10_000;
/// How many people a board has at most once people came with a board.
pub const MOST_PEOPLE: usize = 500;
/// How many comments of one card come, the newest: a work item takes 2,000 changes in all.
pub const MOST_COMMENTS: usize = 1_000;
/// How many people of one card are named on it.
pub const MOST_ON_CARD: usize = 50;
/// How many ticks of one card come, in how many checklists and how many in one of them, and how long each is and its
/// checklist's name. A work item holds no longer ones.
pub const MOST_TICKS: usize = 300;
pub const MOST_CHECKLISTS: usize = 50;
pub const MOST_IN_CHECKLIST: usize = 200;
pub const MOST_CHECKLIST_NAME: usize = MAX_NAME;
pub const MOST_TICK: usize = 1_000;
/// How many characters the ticks of a card have together: with the longest description they are still one change.
pub const MOST_IN_TICKS: usize = 100_000;

/// What is so on the team's side.
#[derive(Clone, Copy, Debug)]
pub struct Here<'a> {
    pub board: &'a Board,
    /// The ids and the names of the people of the team whom somebody there can be.
    pub people: &'a [(&'a str, &'a str)],
    /// Who somebody there is, by the server's own word, which goes before what the board's files say: every member can write those.
    pub known: Option<&'a KnownAs>,
    /// The id of the connection, of which every id here is made.
    pub connection: &'a str,
    /// When the other tool was read: nothing that comes is younger.
    pub read_at: Instant,
    pub numbers: Numbered,
}

/// Which numbers the cards of a board get here. Each board there has a card 1, so only those of one board can keep theirs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbered {
    /// Their own.
    #[default]
    Kept,
    /// The next ones here, beside a board whose cards keep theirs: far above those, so that none of them takes one that a card there
    /// gets later.
    Beside,
    /// The next ones here, where no board's cards keep theirs.
    Anew,
}

/// What whoever brings the work has said so far.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Answers {
    /// The boards that are to come, by their ids there; none for all.
    pub boards: Option<BTreeSet<String>>,
    /// Where a list goes, by its id there.
    pub lists: BTreeMap<String, Goes>,
    /// Who somebody is, by the id there: a person of the team, or nobody of it when it is empty.
    pub people: BTreeMap<String, String>,
    /// The ids of the cards whose copy here has another title and is theirs all the same, as the owner says.
    pub same: copies::Same,
    /// Whether the files on its open cards come too; none where nothing was asked of them.
    pub files: Option<bool>,
    /// Where the lists go as whoever brings the board was shown it. Nothing else is asked about them then.
    #[serde(skip)]
    pub shown: Option<Shown>,
}

/// A board there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoardComes {
    pub id: String,
    pub name: String,
    pub link: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub workspace: String,
    pub comes: bool,
    /// How many of its cards are work that is open there, and how many of those are here already.
    pub cards: usize,
    #[serde(skip_serializing_if = "none")]
    pub known: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub public: bool,
    /// Who may comment there beside its members.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commenters: Option<&'static str>,
    /// What it uses that has no place here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<&'static str>,
}

fn none(count: &usize) -> bool {
    *count == 0
}

/// Somebody there, and who they are here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PersonComes {
    pub id: String,
    /// The name they have here, which tells them from everybody else.
    pub name: String,
    pub username: String,
    /// The name they are shown by there, and nothing behind it.
    pub shown: String,
    /// Whose work theirs is: a person of the team, or a new one.
    pub person_id: String,
    /// Whether they are a person of the team, and whether that is a guess by the name.
    pub here: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub guessed: bool,
    /// The name of the person whom they came along as before, where the owner says now that they are somebody of the team: those two
    /// persons are one then, for good.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joins: Option<String>,
    /// Whether they are on the board already as somebody who is not here yet.
    #[serde(skip)]
    pub is_known: bool,
}

impl PersonComes {
    /// Whether a person is made for them.
    #[must_use]
    pub fn is_new(&self) -> bool {
        !self.here && !self.is_known
    }
}

/// Which text of a card had something left out of it, so that it is never written back over the whole one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Text {
    Title,
    Description,
    Ticks,
    /// The comment with that id there.
    Comment(String),
}

/// A comment that comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteComes {
    /// Its id there, and its writer's.
    pub id: String,
    pub by_id: String,
    /// Its writer as a change names them, with where they wrote it.
    pub by: String,
    pub at: Instant,
    pub text: String,
}

/// A card that comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardComes {
    /// The id of the work item that it is, when it is here already.
    pub item: Option<String>,
    /// Whether that one is a copy, which is tied to it by this.
    pub is_copy: bool,
    pub number: i64,
    pub fields: Fields,
    pub at: Instant,
    /// Who made it, as a change names them, and their id there: empty where nobody knows.
    pub by: String,
    pub by_id: String,
    /// The oldest first.
    pub notes: Vec<NoteComes>,
    pub elsewhere: Elsewhere,
    /// The texts that something was left out of, or that were cut.
    pub changed: Vec<Text>,
}

/// A copy whose card had ended there before its board came: it is tied to it, and ends here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyEnds {
    pub item: String,
    pub title: String,
    pub is_done: bool,
    pub project: Option<String>,
    pub elsewhere: Elsewhere,
}

/// Why something does not come, or not whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// A board that is closed there, that is of another workspace than the first, or whose cards are more than there is room for.
    ClosedBoard,
    OtherWorkspace,
    TooManyCards,
    /// Lists that hold nothing, and lists of other names that are one here.
    EmptyLists,
    JoinedLists,
    CutList,
    /// Lists there whose names this server gave, to show whose the board is.
    OurLists,
    /// People for whom there is no room, those who are on no card first.
    TooManyPeople,
    /// Cards that are given to somebody who does not come along, by who it is.
    Unassigned,
    /// People of a card past those that are named on it.
    TooManyOnCard,
    /// Cards over whose texts there was a fault: each comes with its number and its link alone.
    Unread,
    LongTitle,
    Password,
    LongText,
    LongTicks,
    /// Labels past the twelfth of a card, and one whose name is another as a tag.
    TooManyLabels,
    ChangedLabel,
    /// Labels of which the tool did not say what they are.
    MissingLabels,
    Files,
    /// Links on a card that cannot be kept here: with a password in the address, with one that is no page's, and those past the most
    /// that a work item has.
    LinkPassword,
    OddLinks,
    TooManyLinks,
    DueDates,
    /// Checklists, which stand beside the text here, and those that hold nothing, which do not come.
    Checklists,
    EmptyChecklists,
    /// Comments by somebody who is not on that board, those before the newest of a card with very many, those that the tool
    /// did not give, and those that this server's own account wrote.
    Strangers,
    OldComments,
    MissingComments,
    OwnComments,
    /// Comments of which the tool says that they stay: no person with an active account wrote them, or it shows them to some people alone.
    CommentsNoPerson,
    CommentsForSome,
    ArchivedCards,
    Lines,
    Mirrors,
    Links,
    Templates,
}

/// One thing that does not come, or not whole. What was held back is never in it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Left {
    pub why: Why,
    /// The name of the board there.
    pub board: String,
    /// The number of the work item here, and its title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<i64>,
    /// What it is called there, where the tool names it otherwise than by a number: `LAN-41`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Whose it is, or what it is called here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What it was called there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<String>,
    /// How many it is, or how long.
    pub count: usize,
}

/// What comes, and what stays behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub tool: Tool,
    pub connection: String,
    pub read_at: Instant,
    pub boards: Vec<BoardComes>,
    pub lists: Vec<ListGoes>,
    /// The lists that the board has then.
    pub lists_then: Vec<List>,
    pub people: Vec<PersonComes>,
    /// Those that are new here, where the tool has releases.
    pub projects: Vec<ProjectComes>,
    pub releases: Vec<ReleaseComes>,
    /// By number.
    pub cards: Vec<CardComes>,
    /// The copies that are tied and end.
    pub ended: Vec<CopyEnds>,
    /// What becomes of the copies that are here, and the ids of the cards that stay there because theirs is not clear.
    pub copies: Copies,
    pub stay: BTreeSet<String>,
    /// The colour that a tag has there.
    pub colours: BTreeMap<String, String>,
    pub left: Vec<Left>,
    /// How many cards there is room for, beside those that are here.
    pub room: usize,
    /// How many work items are here from a board that is followed no more, but for the cards that come.
    pub let_go: usize,
    /// Whether each list goes where it was shown to go. Otherwise a list here is gone since, or there is no room for one.
    pub is_as_shown: bool,
    is_instead: bool,
    is_changing_lists: bool,
    renamed: Option<List>,
    /// Since when the board there is followed: what was there before is no news. None while it is on its way, when all is old.
    since: Option<Instant>,
    /// The round number after which work that is made here is numbered once it has come, where that is another than it is.
    pub(crate) range: Option<i64>,
}

/// What is settled already where a board that is here is read again: where its lists go, and the tags of all its labels.
pub(crate) struct Settled {
    pub plan: Plan,
    pub tags: Tags,
    /// From when on what was done there is news; none of it is where this is none.
    pub since: Option<Instant>,
    /// Whether they are archived cards, for which whoever asks for them has seen that there is room.
    pub is_past: bool,
}

/// Bytes that are the same for one thing of one connection, and others for any other.
fn bytes_of(connection: &str, kind: &str, id: &str) -> [u8; 32] {
    let mut hash = Context::new(&SHA256);
    for part in [connection, kind, id] {
        hash.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let mut out = [0; 32];
    out.copy_from_slice(hash.finish().as_ref());
    out
}

pub(crate) fn id_of(connection: &str, kind: &str, id: &str) -> String {
    bytes_of(connection, kind, id)[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A name on one line, with nothing in it that is held back. One over which there is a fault is none: a list, a person and a
/// label are of many cards, and what they are called stops none of them.
fn read_name(raw: &str) -> Cleaned {
    apart(|| clean(&line(raw))).unwrap_or(Cleaned {
        text: String::new(),
        is_held: true,
    })
}

/// The same, cut to what there is room for, and `or` where nothing is left.
pub(crate) fn name_of(raw: &str, most: usize, or: &str) -> String {
    let name = cut_at_a_word(&read_name(raw).text, most);
    if name.is_empty() { or.to_owned() } else { name }
}

/// Says what becomes of a source on a team's board.
#[must_use]
pub fn arrive(source: &Source, here: &Here<'_>, answers: &Answers) -> Arrival {
    arrive_with(source, here, answers, false, None)
}

/// The same once the people who come are on the team's board: whoever is not does not come along, and is named on their cards.
#[must_use]
pub fn arrive_among(source: &Source, here: &Here<'_>, answers: &Answers) -> Arrival {
    arrive_with(source, here, answers, true, None)
}

pub(crate) fn arrive_with(
    source: &Source,
    here: &Here<'_>,
    answers: &Answers,
    is_among: bool,
    settled: Option<Settled>,
) -> Arrival {
    let looked = looked_through(source);
    let whole = looked.as_ref().unwrap_or(source);
    let mut known = known_cards(whole.tool, here.board);
    // Only when a board is brought: later a copy is tied by its owner's press alone.
    let tied = match settled {
        None => copies::tie(whole, here.board, &answers.same, &known),
        Some(_) => Tied::default(),
    };
    let without = copies::without(whole, &tied.stay);
    let source = without.as_ref().unwrap_or(whole);
    let since = settled.as_ref().and_then(|settled| settled.since);
    for id in source.boards.iter().flat_map(SourceBoard::ids) {
        if let Some(item) = tied.items.get(id) {
            known.insert(id, item);
        }
    }
    let mut arriving = Arriving {
        is_among,
        known,
        since,
        copied: BTreeMap::new(),
        is_past: settled.as_ref().is_some_and(|settled| settled.is_past),
        tags: Tags::default(),
        said: BTreeSet::new(),
        source,
        here,
        answers,
        left: Vec::new(),
    };
    let room = arriving.room();
    let boards = arriving.boards();
    let coming: Vec<&SourceBoard> = source
        .boards
        .iter()
        .zip(&boards)
        .filter(|(_, is)| is.comes)
        .map(|(of, _)| of)
        .collect();
    let comes_whole = |board: &&SourceBoard| coming.iter().any(|one| one.id == board.id);
    let coming_whole: Vec<&SourceBoard> = whole.boards.iter().filter(comes_whole).collect();
    if let Some(source) = once(whole, &coming_whole) {
        return arrive_with(&source, here, answers, is_among, settled);
    }
    let plan = if let Some(settled) = settled {
        arriving.tags = settled.tags;
        settled.plan
    } else {
        arriving.tags = tags_of(&coming);
        arriving.lists(&coming)
    };
    let people = arriving.people(&coming);
    let range = arriving.range(&coming);
    let (projects, releases) = releases::come(&coming, source.tool, here);
    let (cards, colours) = arriving.cards(&coming, &plan, &people, range);
    let ended = arriving.copies_that_end(&coming, &tied, &plan);
    let of_ties = { arriving.copied.iter() }.filter(|(card, _)| tied.items.contains_key(*card));
    let copies = Copies {
        notes: of_ties.map(|(_, count)| count).sum(),
        ..tied.says
    };
    let come: BTreeSet<&str> = cards.iter().filter_map(|card| card.item.as_deref()).collect();
    let let_go = here.board.items().filter(|item| {
        let from = item.elsewhere.as_ref();
        from.is_some_and(|from| from.tool == source.tool.key && from.stands == LET_GO)
            && !come.contains(item.id.as_str())
    });
    let let_go = let_go.count();
    let mut left = arriving.left;
    left.sort();
    Arrival {
        tool: source.tool,
        connection: here.connection.to_owned(),
        read_at: here.read_at,
        boards,
        lists: plan.goes,
        lists_then: plan.lists,
        people,
        projects,
        releases,
        cards,
        ended,
        copies,
        stay: tied.stay,
        colours,
        left,
        room,
        let_go,
        is_as_shown: plan.is_as_shown,
        is_instead: plan.instead,
        is_changing_lists: plan.is_changed,
        renamed: plan.renamed,
        since,
        range,
    }
}

/// The source with each card once, when one is in the answers of two boards that come: it was moved while they were read.
/// The one that is open work is it, and otherwise the first.
fn once(source: &Source, coming: &[&SourceBoard]) -> Option<Source> {
    let mut kept: BTreeMap<&str, (&str, usize, bool)> = BTreeMap::new();
    let mut is_twice = false;
    for board in coming {
        let open = open_lists(board);
        for (at, card) in board.cards.iter().enumerate() {
            let is = (board.id.as_str(), at, card.is == Is::Work && is_open(card, &open));
            let had = kept.entry(&card.id).or_insert(is);
            is_twice |= *had != is;
            if is.2 && !had.2 {
                *had = is;
            }
        }
    }
    if !is_twice {
        return None;
    }
    let mut once = source.clone();
    for board in &mut once.boards {
        if coming.iter().any(|one| one.id == board.id) {
            let mut at = 0;
            board.cards.retain(|card| {
                at += 1;
                let (of, its, _) = kept[card.id.as_str()];
                of == board.id && its == at - 1
            });
        }
    }
    Some(once)
}

/// What the labels of some boards come to, and the tool's own words for their cards.
#[derive(Default)]
pub(crate) struct Tags {
    /// By what each is called.
    all: BTreeMap<String, Tag>,
    /// The names, in small letters, that two things there have: each of those is called by its key too.
    of_two: BTreeSet<String>,
}

impl Tags {
    /// What a word of the tool's own is called: with the key before it where another has its name.
    fn called(&self, word: &SourceTag) -> String {
        let name = line(&word.name);
        if !word.key.is_empty() && (name.is_empty() || self.of_two.contains(&lower(&name))) {
            return line(&format!("{} {name}", word.key));
        }
        name
    }
}

/// The tag that a label comes to.
pub(crate) struct Tag {
    tag: String,
    /// The label's own words, without what was taken out of them.
    whole: String,
    is_held: bool,
}

/// What a label is called: one with no name is its colour.
fn words_of(label: &crate::source::Label) -> String {
    let name = line(&label.name);
    // A comma parts two tags wherever tags are written, so a name of nothing else is none.
    if name.chars().all(|c| c == ',' || c.is_whitespace()) {
        line(&label.colour.replace('_', " "))
    } else {
        name
    }
}

/// The labels that the cards of a board have, each once.
#[must_use]
pub fn labels_of(board: &SourceBoard) -> Vec<Label> {
    let labels = work(board).flat_map(|card| &card.labels).chain(&board.labels);
    let labels: BTreeSet<&Label> = labels.collect();
    labels.into_iter().cloned().collect()
}

/// The tag of every label on the cards that come. Two labels that would come to one tag are told apart by a number, the same
/// whatever the order of the cards is: a label that is a tag as it stands keeps it.
pub(crate) fn tags_of(coming: &[&SourceBoard]) -> Tags {
    let words = || {
        let of_cards = { coming.iter() }
            .flat_map(|board| work(board))
            .flat_map(|card| &card.tags);
        of_cards.chain(coming.iter().flat_map(|board| &board.tags))
    };
    let mut keys: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for word in words().filter(|word| !word.key.is_empty()) {
        keys.entry(lower(&line(&word.name)))
            .or_default()
            .insert(&word.key);
    }
    let of_two = keys.into_iter().filter(|(_, keys)| keys.len() > 1);
    let mut tags = Tags {
        all: BTreeMap::new(),
        of_two: of_two.map(|(name, _)| name).collect(),
    };
    let labels = coming
        .iter()
        .flat_map(|board| work(board))
        .flat_map(|card| &card.labels);
    let labels = labels.chain(coming.iter().flat_map(|board| &board.labels));
    let names = labels.map(words_of).chain(words().map(|word| tags.called(word)));
    let names: BTreeSet<String> = names.filter(|name| !name.is_empty()).collect();
    let mut all: Vec<(bool, String, Tag)> = names
        .into_iter()
        .map(|name| {
            let mut whole = read_name(&name);
            if whole.text.is_empty() {
                "label".clone_into(&mut whole.text);
            }
            let words = line(&whole.text.replace(',', " "));
            let tag = cut_at_a_word(&words, MAX_TAG);
            let is_changed = whole.is_held || tag != whole.text;
            let whole = Tag {
                tag,
                whole: whole.text,
                is_held: whole.is_held,
            };
            (is_changed, name, whole)
        })
        .collect();
    all.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    // The label that each tag stands for, both in small letters, and the last number that was given behind each.
    let mut stands_for: BTreeMap<String, String> = BTreeMap::new();
    let mut given: BTreeMap<String, usize> = BTreeMap::new();
    let mut numbered: BTreeMap<String, String> = BTreeMap::new();
    for (_, name, mut is) in all {
        let (label, first) = (lower(&is.whole), lower(&is.tag));
        if let Some(had) = numbered.get(&label) {
            is.tag.clone_from(had);
        } else if stands_for.entry(first.clone()).or_insert_with(|| label.clone()) != &label {
            let nth = given.entry(first).or_insert(1);
            let words = is.tag.clone();
            loop {
                *nth += 1;
                let behind = format!(" {nth}");
                is.tag = format!("{}{behind}", cut_at_a_word(&words, MAX_TAG - behind.len()));
                if let Entry::Vacant(free) = stands_for.entry(lower(&is.tag)) {
                    free.insert(label.clone());
                    break;
                }
            }
            numbered.insert(label, is.tag.clone());
        }
        tags.all.insert(name, is);
    }
    tags
}

/// The tool's own words for the cards of a board, each once.
#[must_use]
pub fn words_there(board: &SourceBoard) -> Vec<SourceTag> {
    let words = work(board).flat_map(|card| &card.tags).chain(&board.tags);
    let words: BTreeSet<&SourceTag> = words.collect();
    words.into_iter().cloned().collect()
}

/// Each label of a board, which are all of them, with its id and the tag that it comes to.
pub(crate) fn tags_each(
    board: &SourceBoard,
    labels: &[(String, crate::source::Label)],
) -> Vec<(String, crate::source::Label, String)> {
    let whole = SourceBoard {
        cards: Vec::new(),
        labels: labels.iter().map(|(_, label)| label.clone()).collect(),
        tags: words_there(board),
        ..board.clone()
    };
    let tags = tags_of(&[&whole]);
    let tagged = labels.iter().filter_map(|(id, label)| {
        let tag = tags.all.get(&words_of(label))?;
        Some((id.clone(), label.clone(), tag.tag.clone()))
    });
    tagged.collect()
}

/// A title and a text of a card as they would stand here.
pub(crate) fn as_here(title: &str, text: &str) -> (String, String) {
    let heading = line(title);
    (
        cut_at_a_word(&clean(&heading).text, MAX_TITLE),
        cut_at_a_word(&clean_under(&heading, &block(text)).text, MAX_DESCRIPTION),
    )
}

/// Whether the title and the text of a card are here as they stand there, with nothing left out or cut.
pub(crate) fn come_whole(card: &SourceCard) -> (bool, bool) {
    let heading = line(&card.title);
    let title = clean(&heading);
    let text = clean_under(&heading, &block(&card.text));
    (
        !title.is_held && title.text.chars().count() <= MAX_TITLE,
        !text.is_held && text.text.chars().count() <= MAX_DESCRIPTION,
    )
}

/// The work items that are here from a tool, by the ids of their cards there. When two say that they are one card's, the
/// first by its id is.
pub(crate) fn known_cards(tool: Tool, board: &Board) -> BTreeMap<&str, &Item> {
    let mut known: BTreeMap<&str, &Item> = BTreeMap::new();
    for item in board.items() {
        if let Some(from) = item.elsewhere.as_ref().filter(|from| from.tool == tool.key) {
            let had = known.entry(&from.id).or_insert(item);
            if item.id < had.id {
                *had = item;
            }
        }
    }
    known
}

/// How many of them did not end there: what is archived takes no room from what is open, also once its board was let go of.
pub(crate) fn going_on(known: &BTreeMap<&str, &Item>) -> usize {
    let has_ended = |item: &&&Item| {
        let from = item.elsewhere.as_ref();
        from.is_some_and(|from| {
            [ARCHIVED, STANDS_DONE].contains(&from.stands.as_str())
                || from.stands == LET_GO && !goes_on(&item.state)
        })
    };
    known.values().filter(|item| !has_ended(item)).count()
}

/// What a board there is called here.
#[must_use]
pub fn board_name(board: &SourceBoard, tool: Tool) -> String {
    name_of(&board.name, MAX_LABEL, tool.name)
}

struct Arriving<'a> {
    /// Whether the people who come are on the board already, so that nobody new is made.
    is_among: bool,
    /// The work items that are cards of the tool already, or are tied to one by this.
    known: BTreeMap<&'a str, &'a Item>,
    /// From when on what was done there is news; none of it is where this is none.
    since: Option<Instant>,
    /// How many comments of a card are on its work item because they were copied with it, by the card.
    copied: BTreeMap<String, usize>,
    /// The tag of each label.
    tags: Tags,
    /// Whether they are cards that were archived there.
    is_past: bool,
    /// The changed tags that were named, each with its board.
    said: BTreeSet<(String, String)>,
    source: &'a Source,
    here: &'a Here<'a>,
    answers: &'a Answers,
    left: Vec<Left>,
}

/// Whether a card is work that is open there.
pub(crate) fn is_open(card: &SourceCard, open: &BTreeSet<&str>) -> bool {
    card.stands_in(open).is_open()
}

pub(crate) fn open_lists(board: &SourceBoard) -> BTreeSet<&str> {
    board
        .lists
        .iter()
        .filter(|list| !list.is_archived)
        .map(|list| list.id.as_str())
        .collect()
}

/// The cards of a board that are open there and are work, in their order.
fn work(board: &SourceBoard) -> impl Iterator<Item = &SourceCard> {
    let open = open_lists(board);
    board
        .cards
        .iter()
        .filter(move |card| card.is == Is::Work && is_open(card, &open))
}

impl Arriving<'_> {
    fn board_name(&self, board: &SourceBoard) -> String {
        board_name(board, self.source.tool)
    }

    /// Names what stays behind of a board, or comes otherwise than it is there.
    fn leave(&mut self, why: Why, board: &str, count: usize) -> &mut Left {
        self.left.push(Left {
            why,
            board: board.to_owned(),
            card: None,
            key: String::new(),
            title: String::new(),
            name: String::new(),
            of: Vec::new(),
            count,
        });
        self.left.last_mut().expect("one was put there")
    }

    fn leave_of(
        &mut self,
        why: Why,
        board: &str,
        (key, number, title): (&str, i64, &str),
        count: usize,
    ) -> &mut Left {
        let left = self.leave(why, board, count);
        left.card = Some(number);
        key.clone_into(&mut left.key);
        title.clone_into(&mut left.title);
        left
    }

    /// How many cards there is room for, beside those that are here.
    fn room(&self) -> usize {
        let on_board = self.here.board.items().count();
        let left = match self.is_past {
            true => MAX_ITEMS,
            false => MOST_CARDS.saturating_sub(going_on(&self.known)),
        };
        left.min(MAX_ITEMS.saturating_sub(on_board))
    }

    /// Which boards come: whole or not at all, and of one workspace.
    fn boards(&mut self) -> Vec<BoardComes> {
        let mut room = self.room();
        let is_asked = |board: &&SourceBoard| {
            self.answers
                .boards
                .as_ref()
                .is_none_or(|asked| asked.contains(&board.id))
        };
        let mut open = self
            .source
            .boards
            .iter()
            .filter(is_asked)
            .filter(|board| !board.is_closed);
        let workspace = open
            .next()
            .map(|board| board.workspace.as_str())
            .unwrap_or_default();
        let source = self.source;
        let mut boards = Vec::with_capacity(source.boards.len());
        for board in &source.boards {
            let (name, cards) = (self.board_name(board), work(board).count());
            let known = work(board)
                .filter(|card| self.known.contains_key(card.id.as_str()))
                .count();
            let why = if board.is_closed {
                Some(Why::ClosedBoard)
            } else if board.workspace != workspace {
                Some(Why::OtherWorkspace)
            } else {
                (cards - known > room).then_some(Why::TooManyCards)
            };
            let is_asked = self
                .answers
                .boards
                .as_ref()
                .is_none_or(|asked| asked.contains(&board.id));
            if let Some(why) = why.filter(|_| is_asked) {
                self.leave(why, &name, cards);
            }
            let comes = is_asked && why.is_none();
            room -= if comes { cards - known } else { 0 };
            boards.push(BoardComes {
                id: board.id.clone(),
                link: board.link.clone(),
                workspace: name_of(&board.workspace_name, MAX_LABEL, ""),
                comes,
                cards,
                known,
                public: board.is_public,
                commenters: match board.commenters {
                    Commenters::Members => None,
                    Commenters::Workspace => Some("workspace"),
                    Commenters::Anybody => Some("anybody"),
                },
                uses: board.uses.iter().map(|uses| word_of(*uses)).collect(),
                name,
            });
        }
        boards
    }

    fn lists(&mut self, coming: &[&SourceBoard]) -> Plan {
        let mut there = Vec::new();
        for board in coming {
            let mut cards: BTreeMap<&str, usize> = BTreeMap::new();
            for card in work(board) {
                *cards.entry(&card.list).or_default() += 1;
            }
            let of = self.board_name(board);
            if !board.ours.is_empty() {
                let ours = board.ours.iter();
                self.leave(Why::OurLists, &of, board.ours.len()).of =
                    ours.map(|name| name_of(name, MAX_LIST_NAME, "List")).collect();
            }
            for list in board.lists.iter().filter(|list| !list.is_archived) {
                let whole = read_name(&list.name);
                let name = name_of(&list.name, MAX_LIST_NAME, "List");
                if whole.is_held || name != whole.text {
                    self.leave(Why::CutList, &of, whole.text.chars().count())
                        .name
                        .clone_from(&name);
                }
                there.push(ListGoes {
                    board: board.id.clone(),
                    id: list.id.clone(),
                    name,
                    cards: cards.get(list.id.as_str()).copied().unwrap_or_default(),
                    means: list.means,
                    to: None,
                    new: false,
                    by: None,
                    named: false,
                });
            }
        }
        let answers = self.answers;
        // The lists here that hold work of these boards that is followed: they were there for it, or made for it.
        let is_begun = |item: &&Item| {
            item.elsewhere.as_ref().is_some_and(|had| {
                had.connection == self.here.connection
                    && had.stands != LET_GO
                    && coming.iter().any(|board| board.id == had.board_id)
            })
        };
        let begun = self.here.board.items().filter(is_begun);
        let begun = begun.map(|item| item.list.as_str()).collect();
        let ours = Ours::of(self.here.board, answers.shown.as_ref(), begun);
        let plan = lists::plan(there, &answers.lists, answers.shown.as_ref(), &ours);
        let of = coming
            .first()
            .map(|board| self.board_name(board))
            .unwrap_or_default();
        if !plan.empty.is_empty() {
            self.leave(Why::EmptyLists, &of, plan.empty.len())
                .of
                .clone_from(&plan.empty);
        }
        for joined in &plan.joined {
            let left = self.leave(Why::JoinedLists, &of, joined.names.len());
            left.of.clone_from(&joined.names);
            left.name.clone_from(&joined.into);
        }
        plan
    }

    /// Everybody who is on one of the boards, each once.
    fn people(&mut self, coming: &[&SourceBoard]) -> Vec<PersonComes> {
        let is_here = |id: &str| self.here.people.iter().any(|(had, _)| *had == id);
        let mut all: Vec<&SourcePerson> = Vec::new();
        let mut seen = BTreeSet::new();
        for person in coming.iter().flat_map(|board| &board.people) {
            if seen.insert(person.id.as_str()) {
                all.push(person);
            }
        }
        let names: Vec<String> = all
            .iter()
            .map(|person| person_name(person, self.source.tool))
            .collect();
        let alike = |name: &str| names.iter().filter(|other| same_member(other, name)).count();
        let everyone: Vec<&Person> = self.here.board.people.everyone().collect();
        let usernames = self.usernames(&all, &names, &everyone);
        let mut people: Vec<PersonComes> = Vec::with_capacity(all.len());
        for ((person, name), username) in all.iter().zip(&names).zip(&usernames) {
            let said = self.answers.people.get(&person.id);
            let tool = self.source.tool.key;
            let is = { self.here.known }.and_then(|known| known.get(&(tool.to_owned(), person.id.clone())));
            let known = is.and_then(|is| self.here.board.people.now(is)).or_else(|| {
                let mut all = everyone.iter().copied();
                all.find(|had| had.elsewhere.iter().any(|of| of.is(tool, &person.id)))
            });
            if let Some(known) = known.filter(|known| {
                said.is_none_or(|said| *said == known.id || said.is_empty() && known.not_here)
            }) {
                people.push(PersonComes {
                    id: person.id.clone(),
                    name: known.name.clone(),
                    username: username.clone(),
                    shown: name.clone(),
                    here: !known.not_here,
                    person_id: known.id.clone(),
                    guessed: false,
                    joins: None,
                    is_known: known.not_here,
                });
                continue;
            }
            // Whoever is somebody else there is not them, whatever they are called.
            let is_another = |id: &str| {
                let had = self.here.board.people.now(id);
                had.is_some_and(|had| had.elsewhere.iter().any(|of| of.tool == tool))
            };
            let mut same =
                { self.here.people.iter() }.filter(|(id, had)| same_member(had, name) && !is_another(id));
            let guess = same.next().filter(|_| same.next().is_none() && alike(name) == 1);
            let (person_id, guessed) = match said {
                Some(id) if is_here(id) => (Some(id.as_str()), false),
                Some(_) => (None, false),
                None => (guess.map(|(id, _)| *id), guess.is_some()),
            };
            people.push(PersonComes {
                id: person.id.clone(),
                name: name.clone(),
                username: username.clone(),
                shown: name.clone(),
                here: person_id.is_some(),
                person_id: person_id.map_or_else(
                    || id_of(self.here.connection, "person", &person.id),
                    str::to_owned,
                ),
                guessed,
                // As `known_elsewhere` of `brigade-core` has it: of somebody who is known from more than one tool only this goes.
                joins: known
                    .filter(|known| person_id.is_some() && known.not_here && known.elsewhere.len() == 1)
                    .map(|known| known.name.clone()),
                is_known: false,
            });
        }
        // Two people of one name are told apart, and nobody new has the name of somebody who is here. It is what `told_apart` of
        // `brigade-core` makes of them once they are here, as far as the names on the board say it: only the server's own list has
        // who waits under a name, or had it before.
        let tool = self.source.tool.key;
        for person in people.iter_mut().filter(|person| !person.here) {
            let mut others = everyone.iter().filter(|had| had.id != person.person_id);
            let is_named = |had: &Person| same_member(&had.name, &person.shown);
            let is_alike_there = alike(&person.shown) > 1
                || others.clone().any(|had| {
                    let mut there = had.elsewhere.iter().filter(|of| of.tool == tool);
                    there.any(|of| is_named(had) || same_member(&of.shown, &person.shown))
                });
            let is_given = everyone
                .iter()
                .any(|had| had.id == person.person_id && had.named.is_some());
            let mut team = self.here.people.iter();
            let is_taken =
                others.any(|had| is_named(had)) || team.any(|(_, had)| same_member(had, &person.shown));
            let behind = if is_alike_there && !person.username.is_empty() && !is_given {
                person.username.as_str()
            } else if person.is_new() && (is_taken || is_alike_there) {
                self.source.tool.name
            } else {
                continue;
            };
            person.name = with_behind(&person.shown, behind);
        }
        self.few_people(coming, people)
    }

    /// What each signs in with there. Where the tool does not say it and shows two by one name, it is the number that each has here, or gets:
    /// as `number` of `brigade-core` gives them.
    fn usernames(&self, all: &[&SourcePerson], names: &[String], everyone: &[&Person]) -> Vec<String> {
        let tool = self.source.tool.key;
        let there = || {
            { everyone.iter() }
                .flat_map(|had| &had.elsewhere)
                .filter(|of| of.tool == tool)
        };
        let mut usernames: Vec<String> = { all.iter() }
            .map(|person| name_of(&person.username, MAX_LABEL, ""))
            .collect();
        // By the name that they are shown by: who is here with what they have, and where in `all` they are.
        let mut alike: BTreeMap<String, Vec<(&str, Option<usize>)>> = BTreeMap::new();
        for of in there().filter(|of| of.name.is_empty() || nth_there(tool, &of.name).is_some()) {
            let at = all.iter().position(|person| person.id == of.id);
            let shown = at.map_or(&of.shown, |at| &names[at]);
            alike.entry(without_case(shown)).or_default().push((&of.name, at));
        }
        for (at, person) in all.iter().enumerate() {
            if usernames[at].is_empty() && !there().any(|of| of.id == person.id) {
                { alike.entry(without_case(&names[at])).or_default() }.push(("", Some(at)));
            }
        }
        for all in alike.into_values() {
            let had: Vec<&str> = all.iter().map(|(had, _)| *had).collect();
            let then = match had.len() {
                1 => vec![had[0].to_owned()],
                _ => numbered_there(tool, &had),
            };
            for ((_, at), then) in all.iter().zip(then) {
                if let Some(at) = at.filter(|at| usernames[*at].is_empty()) {
                    usernames[at] = then;
                }
            }
        }
        usernames
    }

    /// Of a very large board, those who are on a card alone.
    fn few_people(&mut self, coming: &[&SourceBoard], mut people: Vec<PersonComes>) -> Vec<PersonComes> {
        if self.is_among {
            people.retain(|person| !person.is_new());
            return people;
        }
        let mut room = MOST_PEOPLE.saturating_sub(self.here.board.people.everyone().count());
        if people.iter().filter(|person| person.is_new()).count() <= room {
            return people;
        }
        let on_cards: BTreeSet<&str> = coming
            .iter()
            .flat_map(|board| work(board))
            .flat_map(|card| &card.people)
            .map(String::as_str)
            .collect();
        let before = people.len();
        people.retain(|person| {
            let is_kept = !person.is_new() || on_cards.contains(person.id.as_str()) && room > 0;
            room -= usize::from(is_kept && person.is_new());
            is_kept
        });
        let of = coming
            .first()
            .map(|board| self.board_name(board))
            .unwrap_or_default();
        self.leave(Why::TooManyPeople, &of, before - people.len());
        people
    }

    fn cards(
        &mut self,
        coming: &[&SourceBoard],
        plan: &Plan,
        people: &[PersonComes],
        range: Option<i64>,
    ) -> (Vec<CardComes>, BTreeMap<String, String>) {
        let numbers = self.numbers(coming, range);
        let next = 1 + numbers
            .values()
            .max()
            .copied()
            .unwrap_or_default()
            .max(self.here.board.next_number() - 1);
        let people: BTreeMap<&str, &PersonComes> =
            people.iter().map(|person| (person.id.as_str(), person)).collect();
        let to: BTreeMap<&str, &ListGoes> = plan.goes.iter().map(|list| (list.id.as_str(), list)).collect();
        let (mut cards, mut colours) = (Vec::new(), BTreeMap::new());
        // The cards of each list here, in their order there: those of one board after those of the other.
        let mut rows: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for board in coming {
            let name = self.board_name(board);
            self.left_cards(board, &name);
            let mut notes = self.notes(board, &name);
            let mut alone: BTreeMap<String, usize> = BTreeMap::new();
            for card in work(board) {
                let (Some(list), Some(number)) = (to.get(card.list.as_str()), numbers.get(card.id.as_str()))
                else {
                    continue;
                };
                let Some(key) = list.to.as_deref() else { continue };
                let its = notes.remove(card.id.as_str()).unwrap_or_default();
                let left = self.left.len();
                let read = apart(|| {
                    let mut one = self.card(card, (board, &name, list), *number, its, &people);
                    one.fields.tags = self.tags(
                        card,
                        &name,
                        (
                            &card.key,
                            *number,
                            one.fields.title.as_deref().unwrap_or_default(),
                        ),
                        &mut colours,
                    );
                    one
                });
                let mut one = read.unwrap_or_else(|| {
                    // What was named of it is not said, and the next card with that label names it.
                    for left in self.left.drain(left..) {
                        self.said.remove(&(left.board, left.name));
                    }
                    self.unread(card, (&name, list), *number)
                });
                one.elsewhere.board_id.clone_from(&board.id);
                one.elsewhere.tags = one.fields.tags.clone().unwrap_or_default();
                releases::put_in(&mut one, card, board, self.here);
                if one.fields.assignee.is_none()
                    && let Some(first) = one.elsewhere.people.first()
                {
                    *alone.entry(first.name.clone()).or_default() += 1;
                }
                let item = self.known.get(card.id.as_str());
                one.item = item.map(|item| item.id.clone());
                one.is_copy = item.is_some_and(|item| item.elsewhere.is_none());
                rows.entry(key).or_default().push(cards.len());
                cards.push(one);
            }
            for (why, count) in [
                (Why::Files, work(board).filter(|card| card.files > 0).count()),
                (
                    Why::DueDates,
                    work(board).filter(|card| card.due.is_some()).count(),
                ),
                (
                    Why::Checklists,
                    work(board)
                        .flat_map(|card| &card.checklists)
                        .filter(|list| !list.items.is_empty())
                        .count(),
                ),
                (
                    Why::EmptyChecklists,
                    work(board)
                        .flat_map(|card| &card.checklists)
                        .filter(|list| list.items.is_empty())
                        .count(),
                ),
            ] {
                if count > 0 {
                    self.leave(why, &name, count);
                }
            }
            for (who, count) in alone {
                self.leave(Why::Unassigned, &name, count).name = who;
            }
        }
        for (key, row) in rows {
            // One that is here stays where it stands, and those that are missing come beside it: an arrival that was broken off goes
            // on in the order that was shown.
            let stand: Vec<InRow<'_>> = row
                .iter()
                .map(|at| match &cards[*at] {
                    // A copy that comes to another list than it is in is new there.
                    CardComes {
                        item: Some(id),
                        is_copy,
                        ..
                    } if !is_copy || { self.here.board.item(id) }.is_some_and(|item| item.list == key) => {
                        InRow::Here(id)
                    }
                    card => InRow::New(card.number),
                })
                .collect();
            let places = self.here.board.places_among(key, &stand, next);
            for (at, place) in row.into_iter().zip(places) {
                cards[at].fields.place = place;
            }
        }
        cards.sort_by_key(|card| card.number);
        (cards, colours)
    }

    /// Whether the cards of what comes keep their numbers.
    fn keeps(&self, coming: &[&SourceBoard]) -> bool {
        self.here.numbers == Numbered::Kept && coming.len() == 1
    }

    /// The round number after which work that is made here is numbered from now on, where that is another than it is.
    fn range(&self, coming: &[&SourceBoard]) -> Option<i64> {
        let board = coming.first()?;
        // One that comes beside a board without cards begins it for both, so that none of its cards has a number that one there gets.
        // Where no card keeps its number, they and the work that is made here go on from one another.
        if !self.keeps(coming) {
            if self.here.numbers != Numbered::Beside {
                return None;
            }
            return numbers::begin_at(self.here.board)
                .map_or_else(|| numbers::range(self.here.board, 1), |_| None);
        }
        let is_its = |from: &&Elsewhere| from.tool == self.source.tool.key && from.board_id == board.id;
        let here = self.here.board.items().filter_map(|item| item.elsewhere.as_ref());
        let here = here.filter(is_its).map(|from| from.number);
        // The work of a card that is not handed over has a number there all the same.
        let there = board.cards.iter().map(|card| card.number).chain([board.highest]);
        let highest = here.chain(there).filter(|number| (1..FAR).contains(number)).max();
        numbers::range(self.here.board, highest?)
    }

    /// The number that each card gets: its own when one board comes and nobody has it here, else one after all others.
    fn numbers<'b>(&self, coming: &[&'b SourceBoard], range: Option<i64>) -> BTreeMap<&'b str, i64> {
        // A number that something had before is its card's all the same: the other is found by it as well.
        let mut taken: BTreeSet<i64> = self.here.board.items().map(|item| item.number).collect();
        let keeps = self.keeps(coming);
        let mut numbers = BTreeMap::new();
        let mut others = Vec::new();
        for board in coming {
            let mut cards: Vec<&SourceCard> = work(board).collect();
            cards.sort_by_key(|card| card.number);
            for card in cards {
                let known = self.known.get(card.id.as_str());
                if let Some(item) = known.filter(|item| !numbers::is_left(item)) {
                    numbers.insert(card.id.as_str(), item.number);
                    continue;
                }
                let is_free = keeps && (1..FAR).contains(&card.number) && taken.insert(card.number);
                if is_free {
                    numbers.insert(card.id.as_str(), card.number);
                } else {
                    others.push(card);
                }
            }
        }
        let had = taken.last().copied().max(range).unwrap_or_default();
        let next = self.here.board.next_number().max(had + 1);
        // Where a number is near the highest there can be, those that nobody has come after it.
        let free = (next..MAX_NUMBER).chain((1..next).filter(|number| !taken.contains(number)));
        numbers.extend(
            others
                .into_iter()
                .zip(free)
                .map(|(card, number)| (card.id.as_str(), number)),
        );
        numbers
    }

    /// Names the cards that are no open work.
    fn left_cards(&mut self, board: &SourceBoard, name: &str) {
        let open = open_lists(board);
        let here = &self.known;
        let count = |is: Is| board.cards.iter().filter(|card| card.is == is).count();
        let archived = board
            .cards
            .iter()
            .filter(|card| card.is == Is::Work && !is_open(card, &open))
            // One that came while it was open is here, whatever became of it there since.
            .filter(|card| !here.contains_key(card.id.as_str()))
            .count();
        for (why, count) in [
            (Why::ArchivedCards, archived),
            (Why::Lines, count(Is::Line)),
            (Why::Mirrors, count(Is::Mirror)),
            (Why::Links, count(Is::Link)),
            (Why::Templates, count(Is::Template)),
        ] {
            if count > 0 {
                self.leave(why, name, count);
            }
        }
    }

    /// The comments that come, by their card, and how many of each card's stay there. One that this server wrote there for a work item
    /// that is here is here already, and neither.
    fn notes<'b>(
        &mut self,
        board: &'b SourceBoard,
        name: &str,
    ) -> BTreeMap<&'b str, (Vec<&'b SourceNote>, usize)> {
        let members: BTreeSet<&str> = board.people.iter().map(|person| person.id.as_str()).collect();
        let is_told = self.source.tool.writers == Writers::AsTold;
        let comes: BTreeSet<&str> = work(board).map(|card| card.id.as_str()).collect();
        let mut notes: BTreeMap<&str, (Vec<&SourceNote>, usize)> = BTreeMap::new();
        let mut strangers: BTreeMap<&str, (String, usize)> = BTreeMap::new();
        let mut own = 0;
        for note in board
            .notes
            .iter()
            .filter(|note| comes.contains(note.card.as_str()))
        {
            let of = notes.entry(&note.card).or_default();
            if members.contains(note.by.id.as_str()) || is_told && !note.is_own {
                of.0.push(note);
                continue;
            }
            if note.is_own && self.known.contains_key(note.card.as_str()) {
                continue;
            }
            of.1 += 1;
            if note.is_own {
                own += 1;
                continue;
            }
            let new = || (person_name(&note.by, self.source.tool), 0);
            strangers.entry(&note.by.id).or_insert_with(new).1 += 1;
        }
        if own > 0 {
            self.leave(Why::OwnComments, name, own);
        }
        for (who, count) in strangers.into_values() {
            self.leave(Why::Strangers, name, count).name = who;
        }
        let (mut of_nobody, mut for_some) = (0, 0);
        let stay = board.stays.iter().filter(|one| one.is == Piece::Note);
        for one in stay.filter(|one| comes.contains(one.card.as_str())) {
            notes.entry(&one.card).or_default().1 += 1;
            // One that came while its writer's account was active is here, and is left here.
            let is_it = |theirs: &Theirs| {
                theirs.tool == self.source.tool.key && theirs.id == one.id && !theirs.deleted
            };
            let item = self.known.get(one.card.as_str());
            let is_here = item.is_some_and(|item| {
                let mut theirs = item.comments.iter().filter_map(|had| had.theirs.as_ref());
                theirs.any(is_it)
            });
            if is_here && one.why == NotHere::NoActivePerson {
                continue;
            }
            *match one.why {
                NotHere::NoActivePerson => &mut of_nobody,
                NotHere::ForSome => &mut for_some,
            } += 1;
        }
        for (why, count) in [
            (Why::CommentsNoPerson, of_nobody),
            (Why::CommentsForSome, for_some),
        ] {
            if count > 0 {
                self.leave(why, name, count);
            }
        }
        if board.key.is_empty() {
            return notes;
        }
        // What was copied with a card is on its work item already, as a comment like any other. So is one that somebody wrote there since.
        for (card, (its, _)) in &mut notes {
            let Some(item) = self.known.get(card) else {
                continue;
            };
            let old = its.iter().copied();
            let old = old.filter(|note| self.since.is_none_or(|since| note.at < since));
            let copied = copies::copied_notes(item, self.source.tool, &old.collect::<Vec<_>>());
            its.retain(|note| !copied.contains(&note.id));
            if !copied.is_empty() {
                self.copied.insert((*card).to_owned(), copied.len());
            }
        }
        notes
    }

    /// The copies whose cards had ended there by now.
    fn copies_that_end(&self, coming: &[&SourceBoard], tied: &Tied<'_>, plan: &Plan) -> Vec<CopyEnds> {
        let mut all = Vec::new();
        for board in coming {
            let name = self.board_name(board);
            let project = (self.here.board).project(&id_of(self.here.connection, PROJECT, &board.id));
            let has_project = board.releases.is_some() || project.is_some();
            for card in board.aside.iter().filter(|card| !card.stands.is_open()) {
                let Some(item) = tied.items.get(&card.id) else {
                    continue;
                };
                let list = plan.goes.iter().find(|list| list.id == card.list);
                let mut title = cut_at_a_word(&clean(&line(&card.title)).text, MAX_TITLE);
                if title.is_empty() {
                    title.clone_from(&item.title);
                }
                all.push(CopyEnds {
                    item: item.id.clone(),
                    title,
                    is_done: card.stands != Stands::Dropped,
                    project: has_project.then(|| id_of(self.here.connection, PROJECT, &board.id)),
                    elsewhere: Elsewhere {
                        tool: self.source.tool.key.to_owned(),
                        connection: self.here.connection.to_owned(),
                        id: card.id.clone(),
                        number: card.number,
                        key: card.key.clone(),
                        link: card.link.clone(),
                        board_id: board.id.clone(),
                        board: name.clone(),
                        list: match card.stands_as.is_empty() {
                            true => list.map(|list| list.name.clone()).unwrap_or_default(),
                            false => card.stands_as.clone(),
                        },
                        list_key: list.and_then(|list| list.to.clone()).unwrap_or_default(),
                        stands: self.source.tool.ended.to_owned(),
                        ..Elsewhere::default()
                    },
                });
            }
        }
        all
    }

    fn card(
        &mut self,
        card: &SourceCard,
        (from, board, list): (&SourceBoard, &str, &ListGoes),
        number: i64,
        (notes, strangers): (Vec<&SourceNote>, usize),
        people: &BTreeMap<&str, &PersonComes>,
    ) -> CardComes {
        let tool = self.source.tool;
        let mut changed = Vec::new();
        let whole = clean(&line(&card.title));
        let mut title = cut_at_a_word(&whole.text, MAX_TITLE);
        if title.is_empty() {
            title = called(card, tool);
        }
        let of = (card.key.as_str(), number, title.as_str());
        let is_cut = whole.text.chars().count() > MAX_TITLE;
        if is_cut {
            self.leave_of(Why::LongTitle, board, of, whole.text.chars().count());
        }
        if whole.is_held || is_cut {
            changed.push(Text::Title);
        }
        let mut held = usize::from(whole.is_held);

        let heading = line(&card.title);
        let text = clean_under(&heading, &block(&card.text));
        let description = cut_at_a_word(&text.text, MAX_DESCRIPTION);
        let is_long = description != text.text;
        if is_long {
            self.leave_of(Why::LongText, board, of, text.text.chars().count());
        }
        if text.is_held || is_long {
            changed.push(Text::Description);
        }
        held += usize::from(text.is_held);

        let (ticks, held_ticks, is_long) = ticks(card);
        if is_long {
            self.leave_of(
                Why::LongTicks,
                board,
                of,
                card.checklists.iter().map(|one| one.items.len()).sum(),
            );
        }
        if held_ticks || is_long {
            changed.push(Text::Ticks);
        }
        held += usize::from(held_ticks);

        let old = notes.len().saturating_sub(MOST_COMMENTS);
        if old > 0 {
            self.leave_of(Why::OldComments, board, of, old);
        }
        let ours = from
            .notes
            .iter()
            .filter(|note| note.is_own && note.card == card.id);
        let ours = if self.known.contains_key(card.id.as_str()) {
            ours.count()
        } else {
            0
        } + self.copied.get(card.id.as_str()).copied().unwrap_or_default();
        let given = notes.len() + strangers + ours;
        let missing = card.comments.saturating_sub(given);
        if missing > 0 {
            self.leave_of(Why::MissingComments, board, of, missing);
        }
        let mut comes = Vec::with_capacity(notes.len() - old);
        for note in notes.into_iter().skip(old) {
            let (text, is_held, is_cut) = note_text(&heading, &note.text);
            if is_held || is_cut {
                changed.push(Text::Comment(note.id.clone()));
            }
            held += usize::from(is_held);
            comes.push(NoteComes {
                id: note.id.clone(),
                by_id: note.by.id.clone(),
                by: self.signed(&note.by),
                at: self.then(note.at),
                text,
            });
        }
        if held > 0 {
            self.leave_of(Why::Password, board, of, held);
        }

        let (links, left) = links(card);
        for (why, count) in [
            (Why::LinkPassword, left.passwords),
            (Why::OddLinks, left.odd),
            (Why::TooManyLinks, left.too_many),
        ] {
            if count > 0 {
                self.leave_of(why, board, of, count);
            }
        }

        // Somebody who does not come along is named all the same, and is nobody here.
        let named = |id: &str| match people.get(id) {
            Some(person) => (person.name.clone(), person.person_id.clone()),
            None => {
                let known = { from.people.iter().chain(&from.former) }.find(|person| person.id == id);
                let name = person_name(known.unwrap_or(&SourcePerson::default()), tool);
                (name, String::new())
            }
        };
        let on_card = card.people.iter().map(|id| {
            let (name, person_id) = named(id);
            OnCard {
                id: id.clone(),
                name,
                person_id,
            }
        });
        let on_card: Vec<OnCard> = on_card.take(MOST_ON_CARD).collect();
        let (day, lines) = lines(card, |id| named(id).0);
        let more = card.people.len() - on_card.len();
        if more > 0 {
            self.leave_of(Why::TooManyOnCard, board, of, more);
        }
        let first = on_card.iter().find(|person| !person.person_id.is_empty());
        let fields = Fields {
            list: list.to.clone(),
            assignee: first.map(|person| person.name.clone()),
            assignee_id: first.map(|person| person.person_id.clone()),
            description: Some(description).filter(|text| !text.is_empty()),
            title: Some(title),
            ..Fields::default()
        };
        CardComes {
            item: None,
            is_copy: false,
            number,
            fields,
            at: self.then(card.made_at),
            by: card
                .made_by
                .as_ref()
                .map(|by| self.signed(by))
                .unwrap_or_default(),
            by_id: card.made_by.as_ref().map(|by| by.id.clone()).unwrap_or_default(),
            notes: comes,
            elsewhere: Elsewhere {
                tool: tool.key.to_owned(),
                connection: self.here.connection.to_owned(),
                id: card.id.clone(),
                number: card.number,
                key: card.key.clone(),
                link: card.link.clone(),
                board_id: String::new(),
                board: board.to_owned(),
                list: match card.stands_as.is_empty() {
                    true => list.name.clone(),
                    false => card.stands_as.clone(),
                },
                list_key: list.to.clone().unwrap_or_default(),
                tags: Vec::new(),
                stands: STANDS_OPEN.to_owned(),
                gone: String::new(),
                people: on_card,
                links,
                files: count_of(stay(card, self.known.get(card.id.as_str()).copied(), tool)),
                comments_left: count_of(strangers + old + missing),
                added: Some(Added {
                    title: if is_cut { whole.text } else { String::new() },
                    ticks,
                    due: card.due.or(day),
                    // A list that is for finished work says it already.
                    complete: card.says_done && list.means != Some(Means::Done),
                    lines,
                })
                .filter(|added| *added != Added::default()),
            },
            changed,
        }
    }

    /// A card over whose texts there was a fault: what is known of it without them.
    fn unread(&mut self, card: &SourceCard, (board, list): (&str, &ListGoes), number: i64) -> CardComes {
        let title = called(card, self.source.tool);
        self.leave_of(Why::Unread, board, (&card.key, number, &title), 1);
        CardComes {
            item: None,
            is_copy: false,
            number,
            fields: Fields {
                list: list.to.clone(),
                title: Some(title),
                ..Fields::default()
            },
            at: self.then(card.made_at),
            by: String::new(),
            by_id: String::new(),
            notes: Vec::new(),
            elsewhere: Elsewhere {
                tool: self.source.tool.key.to_owned(),
                connection: self.here.connection.to_owned(),
                id: card.id.clone(),
                number: card.number,
                key: card.key.clone(),
                link: card.link.clone(),
                board_id: String::new(),
                board: board.to_owned(),
                list: list.name.clone(),
                list_key: list.to.clone().unwrap_or_default(),
                tags: Vec::new(),
                stands: STANDS_OPEN.to_owned(),
                gone: String::new(),
                people: Vec::new(),
                links: Vec::new(),
                files: count_of(card.files),
                comments_left: count_of(card.comments),
                added: None,
            },
            changed: vec![Text::Title, Text::Description],
        }
    }

    /// The labels of a card as tags, and the colour that each has there.
    fn tags(
        &mut self,
        card: &SourceCard,
        board: &str,
        of: (&str, i64, &str),
        colours: &mut BTreeMap<String, String>,
    ) -> Option<Vec<String>> {
        let mut tags: Vec<String> = Vec::new();
        let mut over = Vec::new();
        let words = card.tags.iter().map(|word| (self.tags.called(word), ""));
        let labels = { card.labels.iter() }.map(|label| (words_of(label), label.colour.as_str()));
        let all: Vec<(String, &str)> = words.chain(labels).collect();
        for (called, colour) in all {
            let Some(is) = self.tags.all.get(&called) else {
                continue;
            };
            let (tag, whole) = (is.tag.clone(), is.whole.clone());
            let is_changed = is.is_held || tag != whole;
            if tags.iter().any(|had| same_without_case(had, &tag)) {
                continue;
            }
            if tags.len() == MAX_TAGS {
                over.push(tag);
                continue;
            }
            if is_changed && self.said.insert((board.to_owned(), tag.clone())) {
                let left = self.leave(Why::ChangedLabel, board, 1);
                left.name.clone_from(&tag);
                left.of = vec![whole];
            }
            if !colour.is_empty() {
                colours.entry(tag.clone()).or_insert_with(|| colour.to_owned());
            }
            tags.push(tag);
        }
        if card.unknown_labels > 0 {
            self.leave_of(Why::MissingLabels, board, of, card.unknown_labels);
        }
        if !over.is_empty() {
            let count = over.len();
            self.leave_of(Why::TooManyLabels, board, of, count).of = over;
        }
        (!tags.is_empty()).then_some(tags)
    }

    /// Somebody as a change of what they wrote there names them: with where they wrote it, whatever is cut of the name.
    fn signed(&self, who: &SourcePerson) -> String {
        signed(who, self.source.tool)
    }

    /// A time as the board takes it: one that is not known, or that has not come, is when the tool was read.
    fn then(&self, at: Instant) -> Instant {
        if at == Instant::default() {
            self.here.read_at
        } else {
            at.min(self.here.read_at)
        }
    }
}

/// A comment's text under its card's title, whether something was held back in it, and whether it is cut.
pub(crate) fn note_text(heading: &str, raw: &str) -> (String, bool, bool) {
    let text = clean_under(heading, &block(raw));
    let cut = cut_at_a_word(&text.text, MAX_COMMENT);
    let is_cut = cut != text.text;
    // Nothing is left of it that can be read, and a change without a text is no comment.
    let cut = if cut.is_empty() { "…".to_owned() } else { cut };
    (cut, text.is_held, is_cut)
}

fn count_of(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

#[must_use]
pub fn person_name(person: &SourcePerson, tool: Tool) -> String {
    let or = name_of(&person.username, MAX_LABEL, &format!("Somebody on {}", tool.name));
    clean_label(&name_of(&person.name, MAX_LABEL, &or))
}

pub(crate) fn signed(who: &SourcePerson, tool: Tool) -> String {
    let behind = format!(", on {}", tool.name);
    let room = MAX_LABEL.saturating_sub(behind.chars().count());
    clean_label(&format!(
        "{}{behind}",
        cut_at_a_word(&person_name(who, tool), room)
    ))
}

/// What a card is called that has no title, or none that could be read.
fn called(card: &SourceCard, tool: Tool) -> String {
    match card.key.is_empty() {
        true => format!("Card {} on {}", card.number, tool.name),
        false => format!("{} {}", card.key, in_tool(tool.key)),
    }
}

/// The day a card is due, and the lines that stand beside its text. `named` gives somebody's name by their id there.
fn lines(card: &SourceCard, named: impl Fn(&str) -> String) -> (Option<Instant>, Vec<AddedLine>) {
    let mut due = None;
    let mut lines = Vec::new();
    let mut say = |name: &str, text: &str, other: &Other| {
        lines.push(AddedLine {
            name: name.to_owned(),
            text: text.to_owned(),
            key: other.key.clone(),
            link: other.link.clone(),
        });
    };
    let none = Other::default();
    for line in &card.lines {
        match line {
            // A day has no time. At this one it is the same day from Honolulu to Auckland, where somebody reads it.
            Line::Due(day) => due = Instant::parse(&format!("{day}T10:00:00Z")),
            Line::Priority(name) => say("Priority", name, &none),
            Line::PartOf(other) => say("Part of", "", other),
            // The five other rows have room beside them.
            Line::Linked(all) => {
                { all.iter().take(MAX_LINES - 5) }.for_each(|(how, one)| say("Linked", how, one))
            }
            Line::ReportedBy(id) => say("Reported by", &named(id), &none),
        }
    }
    if !card.ended_as.is_empty() {
        // The readers know this word: it stands with how the card stands there, and in no table.
        say("Resolution", &card.ended_as, &none);
    }
    (due, lines)
}

/// A card's checklists, whether something was held back in them, and whether they are cut.
fn ticks(card: &SourceCard) -> (Vec<TickList>, bool, bool) {
    let (mut held, mut is_cut, mut room) = (false, false, MOST_TICKS);
    let mut characters = MOST_IN_TICKS;
    let mut short = |heading: &str, raw: &str, most: usize| {
        let whole = clean_under(heading, &line(raw));
        held |= whole.is_held;
        // Where there is no room left, each still says that something stands there.
        let text = cut_at_a_word(&whole.text, most.min(characters.max(1)));
        characters = characters.saturating_sub(text.chars().count());
        is_cut |= text != whole.text;
        text
    };
    let mut all = Vec::new();
    let mut count = 0;
    for list in card.checklists.iter().filter(|list| !list.items.is_empty()) {
        count += list.items.len();
        if room == 0 || all.len() == MOST_CHECKLISTS {
            continue;
        }
        let name = short("", &list.name, MOST_CHECKLIST_NAME);
        let heading = line(&list.name);
        let ticked = list
            .items
            .iter()
            .take(room.min(MOST_IN_CHECKLIST))
            .map(|tick| Ticked {
                text: short(&heading, &tick.text, MOST_TICK),
                done: tick.is_done,
            });
        let items: Vec<Ticked> = ticked.collect();
        room -= items.len();
        all.push(TickList { name, items });
    }
    let is_whole = count == MOST_TICKS - room;
    (all, held, is_cut || !is_whole)
}

fn word_of(uses: Uses) -> &'static str {
    match uses {
        Uses::StartDates => "start dates",
        Uses::Votes => "votes",
        Uses::Covers => "covers",
        Uses::Stickers => "stickers",
        Uses::Places => "places on a map",
        Uses::CustomFields => "custom fields",
        Uses::PowerUps => "Power-Ups",
        Uses::TickDates => "the dates of single ticks",
        Uses::TickPeople => "the people of single ticks",
        Uses::About => "what the board says about itself",
        Uses::Sprints => "sprints",
        Uses::Estimates => "estimates",
        Uses::LoggedTime => "logged time",
        Uses::Components => "components",
        Uses::FoundIn => "the versions in which a fault was found",
        Uses::WebLinks => "web links",
    }
}

/// Whether nothing says in which project a work item is: one that is under a roadmap item is where that is.
fn is_in_no_project(item: &Item) -> bool {
    item.project.is_empty() && item.roadmap.is_empty()
}

impl Arrival {
    /// The change files that bring all of it onto the board: the lists, the people, the releases with their project, then each card with
    /// its comments.
    /// Each card and each comment says where it is from.
    ///
    /// # Errors
    /// When the board refuses one, which leaves none of them written.
    pub fn files(&self, board: &Board) -> Result<Vec<File>, Refused> {
        self.files_by(board, (&format!("Brigade, from {}", self.tool.name), ""))
    }

    /// The same with who brings it, by label and by id: the lists are changed by their word.
    ///
    /// # Errors
    /// As [`Arrival::files`]'s.
    pub fn files_by(&self, board: &Board, (by, person): (&str, &str)) -> Result<Vec<File>, Refused> {
        let mut files = Vec::new();
        let by = (by, person);
        if self.is_changing_lists && !self.lists_then.is_empty() {
            files.push(self.write(by, self.read_at, ("lists", ""), |who| {
                who.set_lists(board, &self.lists_then)
            })?);
        }
        if let Some(list) = &self.renamed {
            // It is the second of the two, and a change of its own.
            let mut then = board.clone();
            then.put(
                files
                    .iter()
                    .map(|file| (file.path.as_str(), file.bytes.as_slice())),
            );
            files.push(self.write(by, self.read_at, ("list", &list.key), |who| {
                who.rename_list(&then, list)
            })?);
        }
        for person in self.people.iter().filter(|person| person.is_new()) {
            let is = Person {
                name: person.name.clone(),
                elsewhere: vec![PersonElsewhere {
                    tool: self.tool.key.to_owned(),
                    id: person.id.clone(),
                    name: person.username.clone(),
                    shown: person.name.clone(),
                }],
                not_here: true,
                ..Person::default()
            };
            files.push(self.write(by, self.read_at, ("person", &person.id), |who| {
                who.add_person(&person.person_id, is)
            })?);
        }
        for project in &self.projects {
            let is = ProjectFields {
                name: Some(project.name.clone()),
                ..ProjectFields::default()
            };
            files.push(self.write(by, self.read_at, (PROJECT, &project.board), |who| {
                who.add_project(board, is)
            })?);
        }
        for (nth, release) in self.releases.iter().enumerate() {
            // The board has those that are not out in the order in which they were made, so each is made a moment after the one before it.
            let at = Instant {
                nanos: u32::try_from(nth).unwrap_or(u32::MAX),
                ..self.read_at
            };
            files.push(self.write(("", ""), at, (release.is, &release.id), |who| {
                who.bring_release(board, release.set.clone(), self.theirs("", "", at))
            })?);
        }
        let mut is_lifted = self.range.is_none();
        for card in &self.cards {
            if let Some(item) = card.item.as_ref().and_then(|id| board.item(id)) {
                files.extend(match item.elsewhere {
                    Some(_) => self.go_on(item, card)?,
                    None => self.ties(item, card)?,
                });
            } else {
                files.extend(self.comes(board, card)?);
            }
            // With the first of them, so that what is made here while the rest is on its way has its number from there.
            if !is_lifted {
                let lifts = self.lifts(&board_then(board, &files))?;
                is_lifted = !lifts.is_empty();
                files.extend(lifts);
            }
        }
        for copy in &self.ended {
            if let Some(item) = board.item(&copy.item).filter(|item| item.elsewhere.is_none()) {
                files.extend(self.ends(item, copy)?);
            }
        }
        Ok(files)
    }

    /// A change that ties a copy to its card: what it says takes the place of what stood here, whoever wrote that.
    fn tied(&self, item: &Item, id: &str, set: Fields) -> Result<File, Refused> {
        let over = |is_set: bool, version: &String, beside: &[TextVersion]| {
            let all = [version].into_iter().chain(beside.iter().map(|one| &one.version));
            is_set.then(|| all.filter(|version| !version.is_empty()).cloned().collect())
        };
        let over = Over {
            title: over(set.title.is_some(), &item.title_version, &item.title_beside),
            description: over(
                set.description.is_some(),
                &item.description_version,
                &item.description_beside,
            ),
            next: Vec::new(),
        };
        let set = Fields {
            over: (over != Over::default()).then_some(over),
            ..set
        };
        self.write(("", ""), self.read_at, ("copy", id), |who| {
            who.change_there(item, 0, set, self.theirs("", "", Instant::default()))
        })
    }

    /// Has a copy be its card from now on. The title, the text, the list and the person are as they are there, and its tags are added. The
    /// number, the comments, the team's own tags and the place under a roadmap item stay.
    fn ties(&self, item: &Item, card: &CardComes) -> Result<Vec<File>, Refused> {
        let of = &card.fields;
        let text = of.description.clone().unwrap_or_default();
        let to = of.assignee_id.clone().unwrap_or_default();
        let is_given = to != item.assignee_id || to.is_empty() && !item.assignee.is_empty();
        let is_moved = of.list.as_ref().is_some_and(|list| *list != item.list);
        // What a script says of every copy is no tag of the team's. Any other one here stays, as on all that is from the tool.
        let of_script = [card.elsewhere.tool.clone()];
        let tags = tags_then(&item.tags, &of_script, of.tags.as_deref().unwrap_or_default());
        let set = Fields {
            // Said also where they are as they were, so that the board knows them for the tool's.
            title: of.title.clone(),
            description: (!text.is_empty() || !item.description.is_empty()).then_some(text),
            list: of.list.clone().filter(|_| is_moved),
            place: of.place.clone().filter(|_| is_moved),
            assignee: is_given.then(|| of.assignee.clone().unwrap_or_default()),
            assignee_id: is_given.then_some(to),
            tags: (tags != item.tags).then_some(tags),
            state: (!goes_on(&item.state)).then(|| OPEN.to_owned()),
            project: of.project.clone().filter(|_| is_in_no_project(item)),
            releases: of.releases.clone(),
            elsewhere: Some(card.elsewhere.clone()),
            ..Fields::default()
        };
        let mut files = match self.tied(item, &card.elsewhere.id, set) {
            // A work item that takes no more changes keeps what it has.
            Err(Refused::Full) => return Ok(Vec::new()),
            file => vec![file?],
        };
        for note in &card.notes {
            let file = self.write((&note.by, ""), note.at, ("note", &note.id), |who| {
                let theirs = self.theirs(&note.id, &note.by_id, note.at);
                who.comment_on(item, files.len(), &note.text, theirs)
            });
            match file {
                Err(Refused::Full) => break,
                file => files.push(file?),
            }
        }
        Ok(files)
    }

    /// Ties a copy to a card that had ended there, and ends it. Nothing else was asked of that card, so its text stays.
    fn ends(&self, item: &Item, copy: &CopyEnds) -> Result<Option<File>, Refused> {
        let state = if copy.is_done { DONE } else { DROPPED };
        // As in `ties`.
        let tags = tags_then(&item.tags, std::slice::from_ref(&copy.elsewhere.tool), &[]);
        let set = Fields {
            title: Some(copy.title.clone()),
            tags: (tags != item.tags).then_some(tags),
            state: goes_on(&item.state).then(|| state.to_owned()),
            project: copy.project.clone().filter(|_| is_in_no_project(item)),
            elsewhere: Some(copy.elsewhere.clone()),
            ..Fields::default()
        };
        match self.tied(item, &copy.elsewhere.id, set) {
            Err(Refused::Full) => Ok(None),
            file => file.map(Some),
        }
    }

    /// The changes that have the numbers of new work begin where they are to, on the first work item from this board that takes
    /// them.
    pub(crate) fn lifts(&self, then: &Board) -> Result<Vec<File>, Refused> {
        let Some(range) = self.range else {
            return Ok(Vec::new());
        };
        let is_its = |item: &&&Item| {
            let from = item.elsewhere.as_ref().filter(|from| from.tool == self.tool.key);
            from.is_some_and(|from| self.boards.iter().any(|board| board.id == from.board_id))
        };
        for item in then.by_number().iter().filter(is_its) {
            match numbers::lift(item, range, (self.tool, &self.connection, self.read_at)) {
                Err(Refused::Full) => {}
                files => return Ok(files?.into()),
            }
        }
        Ok(Vec::new())
    }

    /// The first number of work that is made here once it has come, where that is far above its cards.
    #[must_use]
    pub fn begin_at(&self, board: &Board) -> Option<i64> {
        let range = self.range.map(|range| range + 1);
        range.or_else(|| numbers::begin_at(board))
    }

    /// The first change of a card that is not here yet, and its comments.
    pub(crate) fn comes(&self, board: &Board, card: &CardComes) -> Result<Vec<File>, Refused> {
        self.comes_as(&card.elsewhere.id, board, card)
    }

    /// The same with what its work item is named after.
    pub(crate) fn comes_as(&self, name: &str, board: &Board, card: &CardComes) -> Result<Vec<File>, Refused> {
        let fields = Fields {
            elsewhere: Some(card.elsewhere.clone()),
            ..card.fields.clone()
        };
        let theirs = Some(self.theirs("", &card.by_id, card.at));
        let first = self.write((&card.by, ""), card.at, ("card", name), |who| {
            who.add_from(board, card.number, fields, theirs)
        })?;
        let item = item_in(&first).to_owned();
        let mut files = vec![first];
        for (nth, note) in card.notes.iter().enumerate() {
            files.push(self.write((&note.by, ""), note.at, ("note", &note.id), |who| {
                let theirs = self.theirs(&note.id, &note.by_id, note.at);
                who.comment_after(&item, nth + 1, &note.text, theirs)
            })?);
        }
        Ok(files)
    }

    /// Whether a work item has a comment of its card.
    fn has(&self, item: &Item, note: &NoteComes) -> bool {
        item.comments.iter().any(|had| {
            let theirs = had.theirs.as_ref();
            theirs.is_some_and(|theirs| theirs.tool == self.tool.key && theirs.id == note.id)
        })
    }

    /// What is missing of a card that is here already: its comments, and that it is followed. What the card says beside that stays as
    /// it came, like the title and the text: to bring a board again is no change of its cards.
    fn go_on(&self, item: &Item, card: &CardComes) -> Result<Vec<File>, Refused> {
        let mut files = Vec::new();
        let is_said = item.elsewhere.as_ref().is_some_and(|had| {
            had.stands == card.elsewhere.stands
                && had.board_id == card.elsewhere.board_id
                && had.connection == card.elsewhere.connection
        });
        let missing: Vec<&NoteComes> = card.notes.iter().filter(|note| !self.has(item, note)).collect();
        let of = ("again", card.elsewhere.id.as_str());
        let said = (!is_said).then(|| {
            self.write(("", ""), self.read_at, of, |who| {
                // What the card has there by now is told as what it was here, so that the look after this finds the difference.
                let had = item.elsewhere.clone().unwrap_or_default();
                let elsewhere = Elsewhere {
                    list: had.list,
                    list_key: had.list_key,
                    tags: had.tags,
                    people: had.people,
                    links: had.links,
                    files: had.files,
                    added: had.added,
                    ..card.elsewhere.clone()
                };
                who.say_elsewhere(item, elsewhere, self.theirs("", "", Instant::default()))
            })
        });
        let more = usize::from(said.is_some());
        // The server was stopped after the round number that it had for a moment.
        let number = numbers::is_left(item).then(|| {
            numbers::gives(
                item,
                more,
                card.number,
                (self.tool, &self.connection, self.read_at),
            )
        });
        let more = more + usize::from(number.is_some());
        let notes = missing.into_iter().enumerate().map(|(nth, note)| {
            self.write((&note.by, ""), note.at, ("note", &note.id), |who| {
                let theirs = self.theirs(&note.id, &note.by_id, note.at);
                who.comment_on(item, more + nth, &note.text, theirs)
            })
        });
        for file in said.into_iter().chain(number).chain(notes) {
            match file {
                // A work item that takes no more changes keeps what it has.
                Err(Refused::Full) => break,
                file => files.push(file?),
            }
        }
        Ok(files)
    }

    /// That somebody there did it, and with which comment.
    pub(crate) fn theirs(&self, id: &str, by: &str, at: Instant) -> Theirs {
        Theirs {
            tool: self.tool.key.to_owned(),
            id: id.to_owned(),
            by: by.to_owned(),
            deleted: false,
            old: self.since.is_none_or(|since| at < since),
            why: String::new(),
        }
    }

    /// Writes one change. Its names come from the thing it brings, so one that is there already is not written again.
    pub(crate) fn write<T>(
        &self,
        by: (&str, &str),
        at: Instant,
        of: (&str, &str),
        write: impl FnOnce(&mut Author<'_>) -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        write_as(&self.connection, by, at, of, write)
    }

    /// The board as it is with all of it.
    ///
    /// # Errors
    /// As [`Arrival::files`]'s.
    pub fn board(&self, board: &Board) -> Result<Board, Refused> {
        let files = self.files(board)?;
        let mut then = board.clone();
        then.put(
            files
                .iter()
                .map(|file| (file.path.as_str(), file.bytes.as_slice())),
        );
        Ok(then)
    }

    /// The id that a card has as a work item.
    #[must_use]
    pub fn item_of(&self, card: &CardComes) -> String {
        let id = || id_of(&self.connection, "card", &card.elsewhere.id);
        card.item.clone().unwrap_or_else(id)
    }
}

/// The work item that a change is of.
pub(crate) fn item_in(file: &File) -> &str {
    file.path.split('/').nth(1).unwrap_or_default()
}

pub(crate) fn write_as<T>(
    connection: &str,
    (by, person): (&str, &str),
    at: Instant,
    (kind, id): (&str, &str),
    write: impl FnOnce(&mut Author<'_>) -> Result<T, Refused>,
) -> Result<T, Refused> {
    let bytes = bytes_of(connection, kind, id);
    let mut from = bytes.iter().cycle();
    let mut random = |out: &mut [u8]| out.iter_mut().zip(&mut from).for_each(|(to, byte)| *to = *byte);
    write(&mut Author {
        member: by,
        person,
        session: "",
        at,
        random: &mut random,
    })
}

/// The changes that say of every work item from a board there that it is followed no more. Nothing else of one changes, and
/// one that takes no more changes is left as it is.
///
/// # Errors
/// When a change is too large, which one that says less than the one before is not.
pub fn let_go(
    board: &Board,
    (tool, connection, board_there): (Tool, &str, &str),
    at: Instant,
) -> Result<Vec<File>, Refused> {
    let mut files = Vec::new();
    for item in board.items() {
        let from = item.elsewhere.as_ref();
        let Some(from) = from
            .filter(|from| from.tool == tool.key && from.board_id == board_there && from.stands != LET_GO)
        else {
            continue;
        };
        let now = Elsewhere {
            stands: LET_GO.to_owned(),
            ..from.clone()
        };
        let theirs = Theirs {
            tool: tool.key.to_owned(),
            old: true,
            ..Theirs::default()
        };
        let file = write_as(connection, ("", ""), at, ("let go", &from.id), |who| {
            who.say_elsewhere(item, now, theirs)
        });
        match file {
            Err(Refused::Full) => {}
            file => files.push(file?),
        }
    }
    Ok(files)
}

impl Arrival {
    /// Where each list there goes, as whoever looks is shown it.
    #[must_use]
    pub fn shown(&self) -> Shown {
        let goes = |list: &ListGoes| Some((list.id.clone(), list.to.clone()?));
        let is_made = |then: &&List| {
            let mut lists = self.lists.iter();
            lists.any(|list| list.new && list.to.as_ref() == Some(&then.key))
        };
        let made = self.lists_then.iter().filter(is_made);
        Shown {
            goes: self.lists.iter().filter_map(goes).collect(),
            made: made.map(|list| (list.key.clone(), list.name.clone())).collect(),
            instead: self.is_instead,
            empty: self
                .lists
                .iter()
                .filter(|list| list.to.is_none())
                .map(|list| list.id.clone())
                .collect(),
        }
    }

    /// The same for one of several boards that come one after the other: where its own lists go, and one list of another board for
    /// each list here that only the others go to, so that it is still there when they come.
    #[must_use]
    pub fn shown_of(&self, board: &str) -> Shown {
        let whole = self.shown();
        let (its, others): (Vec<&ListGoes>, Vec<&ListGoes>) =
            self.lists.iter().partition(|list| list.board == board);
        let mut goes: BTreeMap<String, String> = BTreeMap::new();
        for list in its.iter().chain(&others) {
            let Some(to) = &list.to else { continue };
            if list.board == board || !goes.values().any(|had| had == to) {
                goes.insert(list.id.clone(), to.clone());
            }
        }
        let is_its = |id: &String| its.iter().any(|list| list.id == *id);
        Shown {
            goes,
            empty: whole.empty.into_iter().filter(is_its).collect(),
            ..whole
        }
    }
}

/// The id of a team's connection to one workspace of a tool. It is the same whenever that workspace is connected, so what is
/// brought anew has the ids that it had.
#[must_use]
pub fn connection_of(team: &str, tool: Tool, workspace: &str) -> String {
    id_of(team, tool.key, workspace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{SourceList, Stands, Tick};
    use crate::withheld::tests::A_FAULT;

    fn card(number: i64) -> SourceCard {
        SourceCard {
            id: format!("card{number}"),
            number,
            link: format!("https://trello.com/c/{number}"),
            is: Is::Work,
            title: format!("Quay {number}"),
            text: "What it is about.".to_owned(),
            list: "list".to_owned(),
            order: 0,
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
        }
    }

    #[test]
    fn a_fault_over_a_name_stops_no_card() {
        let named = |name: &str| (name.to_owned(), A_FAULT.to_owned());
        let (list, person) = (named("list"), named("kim"));
        let board = SourceBoard {
            id: "board".to_owned(),
            name: A_FAULT.to_owned(),
            lists: vec![SourceList {
                id: list.0,
                name: list.1,
                is_archived: false,
                ..SourceList::default()
            }],
            people: vec![SourcePerson {
                id: person.0,
                name: person.1,
                username: "kim".to_owned(),
                ..SourcePerson::default()
            }],
            cards: vec![SourceCard {
                people: vec!["kim".to_owned()],
                labels: vec![crate::source::Label {
                    name: A_FAULT.to_owned(),
                    colour: "red".to_owned(),
                }],
                ..card(1)
            }],
            ..SourceBoard::default()
        };
        let source = Source {
            tool: crate::trello::TRELLO,
            boards: vec![board],
        };
        let before = Board::default();
        let here = Here {
            board: &before,
            people: &[],
            known: None,
            connection: "00000000000000ab",
            read_at: Instant::default(),
            numbers: Numbered::Kept,
        };
        let arrival = arrive(&source, &here, &Answers::default());
        let fields = &arrival.cards[0].fields;
        assert_eq!(fields.title.as_deref(), Some("Quay 1"));
        assert_eq!(fields.assignee.as_deref(), Some("kim"));
        assert_eq!(fields.tags, Some(vec!["label".to_owned()]));
        assert_eq!(arrival.lists[0].name, "List");
        assert!(!format!("{arrival:?}").contains(A_FAULT));
    }

    /// In whichever of its texts it is, the card is named and all the others are drawn.
    #[test]
    fn a_fault_over_the_texts_of_a_card_stops_at_that_card() {
        let kim = SourcePerson {
            id: "kim".to_owned(),
            name: "Kim Ortiz".to_owned(),
            username: String::new(),
            ..SourcePerson::default()
        };
        for at in 0..4 {
            let mut board = SourceBoard {
                id: "board".to_owned(),
                name: "Ferry app".to_owned(),
                lists: vec![SourceList {
                    id: "list".to_owned(),
                    name: "Ideas".to_owned(),
                    is_archived: false,
                    ..SourceList::default()
                }],
                people: vec![kim.clone()],
                cards: (1..=3).map(card).collect(),
                ..SourceBoard::default()
            };
            match at {
                0 => board.cards[1].title = A_FAULT.to_owned(),
                1 => board.cards[1].text = A_FAULT.to_owned(),
                2 => {
                    board.cards[1].checklists = vec![crate::source::Checklist {
                        name: String::new(),
                        items: vec![Tick {
                            text: A_FAULT.to_owned(),
                            is_done: false,
                        }],
                    }];
                }
                _ => board.notes.push(SourceNote {
                    id: "note".to_owned(),
                    card: "card2".to_owned(),
                    by: kim.clone(),
                    is_own: false,
                    at: Instant::default(),
                    changed_at: None,
                    text: A_FAULT.to_owned(),
                }),
            }
            let source = Source {
                tool: crate::trello::TRELLO,
                boards: vec![board],
            };
            let before = Board::default();
            let here = Here {
                board: &before,
                people: &[],
                known: None,
                connection: "00000000000000ab",
                read_at: Instant::default(),
                numbers: Numbered::Kept,
            };
            let arrival = arrive(&source, &here, &Answers::default());
            let board = arrival.board(&before).unwrap();
            let titles: Vec<&str> = arrival
                .cards
                .iter()
                .map(|card| board.item(&arrival.item_of(card)).unwrap().title.as_str())
                .collect();
            assert_eq!(titles, ["Quay 1", "Card 2 on Trello", "Quay 3"], "{at}");
            let [left] = &arrival
                .left
                .iter()
                .filter(|left| left.card.is_some())
                .collect::<Vec<_>>()[..]
            else {
                panic!("{:?}", arrival.left);
            };
            assert_eq!((left.why, left.card), (Why::Unread, Some(2)), "{at}");
            assert!(!format!("{arrival:?}").contains(A_FAULT), "{at}");
        }
    }
}
