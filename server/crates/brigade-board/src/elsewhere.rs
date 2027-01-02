//! What the board holds of another tool, such as Trello: where a work item comes from, what was written there and by whom,
//! and the people who are known from there and not here yet.
//!
//! The team's Brigade server alone writes it. Like all of the folder it is anyone's text, so it proves nothing: a change that
//! says it came from elsewhere counts for less than one of its writer's own, never for more. The Go side's `elsewhere.go`
//! has the same.

use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::change::{Change, Fields, MAX_LABEL, MAX_NUMBER, clean_label, clean_tags, valid_id, valid_key};
use crate::item::{Comment, Item};
use crate::json::{Malformed, Members};
use crate::people::People;
use crate::place::Place;
use crate::releases::MAX_RELEASES_READ;
use crate::text::{cut, cut_at_a_word, line};
use crate::time::Instant;

/// How the card of a work item stands in the tool it is from; the last is one that the board follows no more.
pub const STANDS_OPEN: &str = "open";
pub const ARCHIVED: &str = "archived";
pub const DELETED: &str = "deleted";
pub const MOVED: &str = "moved";
pub const LET_GO: &str = "let go";
/// It is finished there and has left the lists here, and can still be written to there. A reader from before work item 832 takes it
/// for open.
pub const STANDS_DONE: &str = "done";

/// Which of two ways a card went that stands as [`DELETED`] without having been deleted: the tool shows it to some people alone now,
/// or it cannot be read any more and the tool does not say why.
pub const FOR_SOME: &str = "for some";
pub const UNREADABLE: &str = "unreadable";
/// Why work that is finished in the other tool ended here, or is back: what it is part of there, a version or an epic, came out or is not
/// out now, or it has been finished for as many days as such work stays on the lists.
pub const WHY_VERSION: &str = "version";
pub const WHY_EPIC: &str = "epic";
pub const WHY_DAYS: &str = "days";

/// What a release can be in another tool.
pub const VERSION: &str = "version";
pub const EPIC: &str = "epic";

pub const MAX_ID: usize = 64;
pub const MAX_LINK: usize = 512;
pub const MAX_NAME: usize = 200;
pub const MAX_ON_CARD: usize = 50;
pub const MAX_WHOLE_TITLE: usize = 16_384;
pub const MAX_TICK_LISTS: usize = 50;
pub const MAX_TICKS: usize = 200;
pub const MAX_TICK: usize = 1000;
pub const MAX_TOOLS_OF_PERSON: usize = 8;
pub const MAX_LINKS_ON_CARD: usize = 50;
pub const MAX_WEB_LINK: usize = 2048;
pub const MAX_LINES: usize = 50;
pub const MAX_LINE: usize = 1000;

/// Where a work item comes from: a card, or whatever the tool calls it, and what is told of it there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Elsewhere {
    /// The tool's word, and the id of the team's connection to it.
    pub tool: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub connection: String,
    /// The card's there.
    pub id: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub number: i64,
    /// The whole of what people call it by there, such as FERRY-41, where that is more than a number.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// Its board there, and the list it is in there, which is not always the one it is in here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub board_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub board: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list: String,
    /// The key of the list here that its list there goes to. It is written also when the work item stays in another one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list_key: String,
    /// The tags that its labels there come to, whatever tags the work item has here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub stands: String,
    /// [`FOR_SOME`] or [`UNREADABLE`], and empty for a card that was deleted and for every other `stands`. It stands beside `stands`
    /// and is no word of it, because a reader that does not know a word there takes it for open: one from before work item 832
    /// says deleted of both.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gone: String,
    /// Those on the card, whoever it was assigned to when it came among them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<OnCard>,
    /// The links that are attached to the card.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<WebLink>,
    /// How many files stayed on the card there, and how many comments.
    #[serde(skip_serializing_if = "is_zero")]
    pub files: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub comments_left: i64,
    /// What the card says that has no place in a work item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<Added>,
}

/// A link on a card, with its name there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WebLink {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub link: String,
}

/// Somebody on a card, with the id of their person here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OnCard {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub person_id: String,
}

/// What stands beside the description and is no part of it, so whoever writes the description anew leaves it as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Added {
    /// The whole title, where it is longer than one here can be.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ticks: Vec<TickList>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<Instant>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub complete: bool,
    /// What the tool has a field of its own for and the board has none, such as a priority.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<AddedLine>,
}

/// The name of such a field and what stands in it: a text, or another work item there by its key and its link, with the words
/// before it in `text`. Two lines of one name are two of one kind.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AddedLine {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
}

/// What a release is in another tool.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReleaseElsewhere {
    pub tool: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub connection: String,
    pub id: String,
    /// The tool's word for it: [`VERSION`] or [`EPIC`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub is: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Its whole name there, where the one here is another.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
}

impl ReleaseElsewhere {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        Ok(Self {
            tool: members.text("tool")?,
            connection: members.text("connection")?,
            id: members.text("id")?,
            is: members.text("is")?,
            key: members.text("key")?,
            name: members.text("name")?,
            link: members.text("link")?,
        })
    }

    /// What can be used of it: nothing without a tool or without an id.
    pub(crate) fn clean(mut self) -> Option<Self> {
        if !valid_key(&self.tool) || !valid_elsewhere_id(&self.id) {
            return None;
        }
        id_or_none(&mut self.connection, valid_id);
        id_or_none(&mut self.key, valid_elsewhere_id);
        id_or_none(&mut self.link, valid_link);
        id_or_none(&mut self.is, |is| [VERSION, EPIC].contains(&is));
        self.name = cut(line(&self.name), MAX_LINE);
        Some(self)
    }

    /// What its being `self` now changed for a release that was `was` there; none for nothing that anybody reads.
    pub(crate) fn turned(&self, was: Option<&Self>) -> Option<String> {
        let on = in_tool(&self.tool);
        let word = if self.is.is_empty() { "release" } else { &self.is };
        match was.filter(|was| was.tool == self.tool && was.id == self.id) {
            None => Some(format!("joined to its {word} {on}")),
            Some(was) if (&was.key, &was.name, &was.is) != (&self.key, &self.name, &self.is) => {
                Some(format!("changed {on}"))
            }
            Some(_) => None,
        }
    }
}

/// A list of things to tick off.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TickList {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Tick>,
}

/// One of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tick {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
}

/// That a change was made in another tool: by whom, by their id there, and which comment there it writes, changes or takes
/// away. Two comments of one work item with one tool and id are one, the later text of which is shown. An old one was there
/// before the board there was followed, and is no news to anybody. `why` is there where nobody there did it, and a reader that does not
/// know a word there says what was done without it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Theirs {
    pub tool: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub old: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
}

/// What the other tool said last of a work item, field by field: what its changes set, whatever was changed here since. Where
/// it says something else now, it was changed there; where the work item is something else, it was changed here.
///
/// It is in no answer, because it is made of the changes again wherever a board is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub title: SaidText,
    pub description: SaidText,
    /// The key of the list here that its list there goes to.
    pub list: String,
    /// The id of the person it is given to there.
    pub assignee_id: String,
    /// When it last gave the work item to somebody here.
    pub assignee_at: Option<Instant>,
    /// What it made of how the work item stands; empty while it said nothing of that.
    pub state: String,
    /// When it was that it said so.
    pub state_at: Option<Instant>,
    pub place: Option<Place>,
    /// The releases that it put the work item into, by their ids here.
    pub releases: Vec<String>,
    /// The connection and the board there that its card is on, by their ids, and since when: what was written here before that was
    /// written for another board, or for none.
    pub on: (String, String),
    pub on_since: Option<Instant>,
    /// The boards there that its card was moved away from, by their ids, each with when it was seen last that it had gone.
    pub left: Vec<(String, Instant)>,
    /// What tells the changes that the tool made of the work item so far from any others: whoever remembers something beside them can
    /// see whether they are still the same.
    pub so_far: u64,
}

impl Said {
    /// Takes in that the tool made this change. It is the same in whatever order they are read.
    pub(crate) fn takes(&mut self, change: &Change) {
        let version = change
            .version()
            .bytes()
            .fold(0, |all, byte| all << 8 | u64::from(byte));
        self.so_far = self.so_far.wrapping_add(version);
    }
}

/// When a change that was made here, and in no other tool, last set each of what the tool says too. Where two sides changed one of
/// them, the later one holds.
///
/// It is in no answer, as [`Said`] is in none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ours {
    pub title: Option<Instant>,
    pub description: Option<Instant>,
    pub tags: Option<Instant>,
    pub list: Option<Instant>,
    pub place: Option<Instant>,
    pub assignee: Option<Instant>,
    pub state: Option<Instant>,
    pub goes_to: Option<Instant>,
}

/// A text as the other tool gave it last: the version that has it here, and what tells another text from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaidText {
    pub version: String,
    mark: Option<u64>,
}

fn mark_of(text: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    hash.finish()
}

impl SaidText {
    /// Whether it was this text. One that was never given is empty.
    #[must_use]
    pub fn is(&self, text: &str) -> bool {
        self.mark.map_or(text.is_empty(), |mark| mark == mark_of(text))
    }

    fn set(&mut self, text: Option<&String>, version: &str) {
        if let Some(text) = text {
            version.clone_into(&mut self.version);
            self.mark = Some(mark_of(text));
        }
    }
}

/// What a person is in another tool: their id there, the name they sign in with and the one they are shown by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonElsewhere {
    pub tool: String,
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shown: String,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(number: &i64) -> bool {
    *number == 0
}

/// The name of somebody who is known from another tool with what tells them from everybody else of that name behind it: the name
/// they sign in with there, or the tool. It is the name that is cut where there is no room for both.
#[must_use]
pub fn with_behind(name: &str, behind: &str) -> String {
    let behind = format!(" ({behind})");
    let room = MAX_LABEL.saturating_sub(behind.chars().count());
    clean_label(&format!("{}{behind}", cut_at_a_word(name, room)))
}

/// The number that somebody has at a tool that has no names to sign in with: of "Jira 2" it is 2. None for a name to sign in with.
#[must_use]
pub fn nth_there(tool: &str, name: &str) -> Option<usize> {
    let nth = name.strip_prefix(tool_name(tool))?.strip_prefix(' ')?;
    nth.parse().ok().filter(|nth| *nth > 0)
}

/// What tells those apart whom a tool shows by one name, where it has no name that they sign in with: each has a number behind the tool's
/// name. `had` is what each has of it, in the order in which they get one; a number that somebody has stays theirs,
/// as long as the tool shows them by the same name.
#[must_use]
pub fn numbered_there(tool: &str, had: &[&str]) -> Vec<String> {
    let mut taken = BTreeSet::new();
    let kept: Vec<Option<usize>> = { had.iter() }
        .map(|name| nth_there(tool, name).filter(|nth| taken.insert(*nth)))
        .collect();
    let mut free = (1..).filter(|nth| !taken.contains(nth));
    let all = kept.into_iter().filter_map(|nth| nth.or_else(|| free.next()));
    all.map(|nth| format!("{} {nth}", tool_name(tool))).collect()
}

/// A tool's name for people.
#[must_use]
pub fn tool_name(tool: &str) -> &str {
    match tool {
        "trello" => "Trello",
        "jira" => "Jira",
        other => other,
    }
}

/// A tool's name after the word that says that something is there: people say "on Trello" and "in Jira".
#[must_use]
pub fn in_tool(tool: &str) -> String {
    let word = if tool == "jira" { "in" } else { "on" };
    format!("{word} {}", tool_name(tool))
}

/// How many keys that it had there a work item keeps.
const MAX_FORMER_KEYS: usize = 20;

/// What a tool calls that which its work is on.
fn board_in(tool: &str) -> &'static str {
    if tool == "jira" { "space" } else { "board" }
}

/// Whether a text can be another tool's id of something.
#[must_use]
pub fn valid_elsewhere_id(id: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':');
    (1..=MAX_ID).contains(&id.len()) && id.bytes().all(plain)
}

fn id_or_none(id: &mut String, valid: fn(&str) -> bool) {
    if !valid(id) {
        id.clear();
    }
}

/// Whether it is a link to another tool, and nothing that a page or a terminal could take for more than one.
fn valid_link(link: &str) -> bool {
    link.starts_with("https://") && link.len() <= MAX_LINK && valid_web_link(link)
}

/// Whether it leads to a page, and to one alone wherever it is shown.
#[must_use]
pub fn valid_web_link(link: &str) -> bool {
    let plain = |b: u8| b.is_ascii_graphic() && !b"<>\"'`\\".contains(&b);
    let page = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"));
    page.is_some_and(|page| !page.is_empty()) && link.len() <= MAX_WEB_LINK && link.bytes().all(plain)
}

/// What of a link says which page it leads to, so that two that lead to one card are the same: Trello writes the card's title
/// behind its code. None when it says none.
fn leads_to(link: &str) -> Option<&str> {
    const CARD: &str = "trello.com/c/";
    let page = link.split_once("://")?.1;
    let page = match page.strip_prefix(CARD) {
        Some(code) => match code.find(['/', '?', '#']).unwrap_or(code.len()) {
            0 => "",
            end => &page[..CARD.len() + end],
        },
        None => page.trim_end_matches('/'),
    };
    (!page.is_empty()).then_some(page)
}

/// A board's work items by the page of their card in another tool.
pub struct Cards<'a>(HashMap<&'a str, &'a Item>);

impl<'a> Cards<'a> {
    /// The work item whose card the link leads to; none for any other page.
    #[must_use]
    pub fn linked_to(&self, link: &str) -> Option<&'a Item> {
        self.0.get(leads_to(link)?).copied()
    }
}

impl Board {
    /// Made once for all links that are looked up: a board can have many of both.
    #[must_use]
    pub fn cards(&self) -> Cards<'_> {
        let mut all = HashMap::new();
        for item in self.by_number() {
            let page = item.elsewhere.as_ref().and_then(|from| leads_to(&from.link));
            if let Some(page) = page {
                all.entry(page).or_insert(item);
            }
        }
        Cards(all)
    }
}

impl Item {
    /// What people call it by in another tool, where that is more than a number.
    #[must_use]
    pub fn key_there(&self) -> &str {
        self.elsewhere.as_ref().map_or("", |from| &from.key)
    }
}

impl Elsewhere {
    /// Whether somebody marked it as complete there.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.added.as_ref().is_some_and(|added| added.complete)
    }

    /// The id of whoever it is given to there: the first on the card who is somebody here, by who that is now.
    #[must_use]
    pub fn given(&self, people: &People) -> String {
        let first = self.people.iter().find(|one| !one.person_id.is_empty());
        first.map_or_else(String::new, |one| {
            let now = people.now(&one.person_id);
            now.map_or(&one.person_id, |now| &now.id).clone()
        })
    }

    pub(crate) fn read(members: &Members<'_>, name: &str) -> Result<Option<Self>, Malformed> {
        let Some(members) = members.get::<Members<'_>>(name)? else {
            return Ok(None);
        };
        let on_card = |one: &Members<'_>| {
            Ok(OnCard {
                id: one.text("id")?,
                name: one.text("name")?,
                person_id: one.text("person_id")?,
            })
        };
        Ok(Some(Self {
            tool: members.text("tool")?,
            connection: members.text("connection")?,
            id: members.text("id")?,
            number: members.integer("number")?.unwrap_or_default(),
            key: members.text("key")?,
            link: members.text("link")?,
            board_id: members.text("board_id")?,
            board: members.text("board")?,
            list: members.text("list")?,
            list_key: members.text("list_key")?,
            tags: members.texts("tags")?.unwrap_or_default(),
            stands: members.text("stands")?,
            gone: members.text("gone")?,
            people: members
                .objects("people")?
                .iter()
                .map(on_card)
                .collect::<Result<_, _>>()?,
            links: members
                .objects("links")?
                .iter()
                .map(|one| {
                    Ok(WebLink {
                        name: one.text("name")?,
                        link: one.text("link")?,
                    })
                })
                .collect::<Result<_, _>>()?,
            files: members.integer("files")?.unwrap_or_default(),
            comments_left: members.integer("comments_left")?.unwrap_or_default(),
            added: members
                .get::<Members<'_>>("added")?
                .map(|added| Added::read(&added))
                .transpose()?,
        }))
    }

    /// What can be used of it: nothing without a tool or without an id.
    pub(crate) fn clean(mut self) -> Option<Self> {
        if !valid_key(&self.tool) || !valid_elsewhere_id(&self.id) {
            return None;
        }
        id_or_none(&mut self.connection, valid_id);
        id_or_none(&mut self.board_id, valid_elsewhere_id);
        id_or_none(&mut self.key, valid_elsewhere_id);
        id_or_none(&mut self.link, valid_link);
        id_or_none(&mut self.list_key, valid_key);
        for name in [&mut self.board, &mut self.list] {
            *name = cut(line(name), MAX_NAME);
        }
        self.tags = clean_tags(&self.tags);
        for number in [&mut self.number, &mut self.files, &mut self.comments_left] {
            *number = (*number).clamp(0, MAX_NUMBER);
        }
        if ![ARCHIVED, DELETED, MOVED, LET_GO, STANDS_DONE].contains(&self.stands.as_str()) {
            STANDS_OPEN.clone_into(&mut self.stands);
        }
        if self.stands != DELETED || ![FOR_SOME, UNREADABLE].contains(&self.gone.as_str()) {
            self.gone.clear();
        }
        for one in &mut self.people {
            id_or_none(&mut one.id, valid_elsewhere_id);
            id_or_none(&mut one.person_id, valid_id);
            one.name = clean_label(&one.name);
        }
        self.people.retain(|one| !one.name.is_empty());
        self.people.truncate(MAX_ON_CARD);
        self.links.retain(|one| valid_web_link(&one.link));
        self.links.truncate(MAX_LINKS_ON_CARD);
        for one in &mut self.links {
            one.name = cut(line(&one.name), MAX_NAME);
        }
        self.added = self.added.and_then(Added::clean);
        Some(self)
    }
}

impl Added {
    fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let tick = |one: &Members<'_>| {
            Ok(Tick {
                text: one.text("text")?,
                done: one.get("done")?.unwrap_or_default(),
            })
        };
        let list = |one: &Members<'_>| {
            Ok(TickList {
                name: one.text("name")?,
                items: one.objects("items")?.iter().map(tick).collect::<Result<_, _>>()?,
            })
        };
        Ok(Self {
            title: members.text("title")?,
            ticks: members
                .objects("ticks")?
                .iter()
                .map(list)
                .collect::<Result<_, _>>()?,
            due: members.time("due")?,
            complete: members.get("complete")?.unwrap_or_default(),
            lines: members
                .objects("lines")?
                .iter()
                .map(|one| {
                    Ok(AddedLine {
                        name: one.text("name")?,
                        text: one.text("text")?,
                        key: one.text("key")?,
                        link: one.text("link")?,
                    })
                })
                .collect::<Result<_, _>>()?,
        })
    }

    /// Every text of it, for a search.
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        let ticks = self.ticks.iter().flat_map(|list| {
            let items = list.items.iter().map(|tick| tick.text.as_str());
            std::iter::once(list.name.as_str()).chain(items)
        });
        let lines = self
            .lines
            .iter()
            .flat_map(|one| [one.text.as_str(), one.key.as_str()]);
        std::iter::once(self.title.as_str())
            .chain(ticks)
            .chain(lines)
            .filter(|text| !text.is_empty())
    }

    fn clean(mut self) -> Option<Self> {
        self.title = cut(line(&self.title), MAX_WHOLE_TITLE);
        for list in &mut self.ticks {
            list.name = cut(line(&list.name), MAX_NAME);
            for tick in &mut list.items {
                tick.text = cut(line(&tick.text), MAX_TICK);
            }
            list.items.retain(|tick| !tick.text.is_empty());
            list.items.truncate(MAX_TICKS);
        }
        self.ticks.retain(|list| !list.items.is_empty());
        self.ticks.truncate(MAX_TICK_LISTS);
        for one in &mut self.lines {
            (one.name, one.text) = (cut(line(&one.name), MAX_NAME), cut(line(&one.text), MAX_LINE));
            id_or_none(&mut one.key, valid_elsewhere_id);
            if one.key.is_empty() {
                one.link.clear();
            }
            id_or_none(&mut one.link, valid_link);
        }
        self.lines
            .retain(|one| !one.name.is_empty() && !(one.text.is_empty() && one.key.is_empty()));
        self.lines.truncate(MAX_LINES);
        (self != Self::default()).then_some(self)
    }
}

/// The words for a `why`, by how the work stands there now; empty where the two do not go together.
fn why_it_stands(stands: &str, why: &str) -> &'static str {
    match (stands, why) {
        (STANDS_OPEN, WHY_VERSION) => "its version is not out now",
        (STANDS_OPEN, WHY_EPIC) => "its epic is not done now",
        (STANDS_DONE, WHY_VERSION) => "its version is out",
        (STANDS_DONE, WHY_EPIC) => "its epic is done",
        (STANDS_DONE, WHY_DAYS) => "finished for 14 days",
        _ => "",
    }
}

/// Whether words of the history are a `why` that is the work of a release there.
pub(crate) fn is_by_its_release(words: &str) -> bool {
    let of = |stands, why| {
        words
            .strip_prefix(why_it_stands(stands, why))
            .is_some_and(|on| on.starts_with(" in ") || on.starts_with(" on "))
    };
    { [STANDS_OPEN, STANDS_DONE].iter() }.any(|stands| of(stands, WHY_VERSION) || of(stands, WHY_EPIC))
}

impl Theirs {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        Ok(Self {
            tool: members.text("tool")?,
            id: members.text("id")?,
            by: members.text("by")?,
            deleted: members.get("deleted")?.unwrap_or_default(),
            old: members.get("old")?.unwrap_or_default(),
            why: members.text("why")?,
        })
    }
}

impl PersonElsewhere {
    /// Whether it is that id of that tool.
    #[must_use]
    pub fn is(&self, tool: &str, id: &str) -> bool {
        self.tool == tool && self.id == id
    }

    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        Ok(Self {
            tool: members.text("tool")?,
            id: members.text("id")?,
            name: members.text("name")?,
            shown: members.text("shown")?,
        })
    }

    /// Those of them that can be used, each once.
    #[must_use]
    pub fn clean(all: Vec<Self>) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for mut one in all {
            (one.name, one.shown) = (clean_label(&one.name), clean_label(&one.shown));
            let is_known = out.iter().any(|had| had.is(&one.tool, &one.id));
            if valid_key(&one.tool)
                && valid_elsewhere_id(&one.id)
                && !is_known
                && out.len() < MAX_TOOLS_OF_PERSON
            {
                out.push(one);
            }
        }
        out
    }
}

impl Change {
    /// Brings what a change says of another tool into the forms the board holds. The name on such a change proves nothing,
    /// so it is nobody's here: it is for nobody, answers nothing, decides nothing, marks nothing and changes nothing that a
    /// work item waits on, whoever wrote it.
    pub(crate) fn sanitize_theirs(&mut self) {
        self.theirs = self.theirs.take().filter(|theirs| valid_key(&theirs.tool));
        let Some(theirs) = &mut self.theirs else { return };
        id_or_none(&mut theirs.id, valid_elsewhere_id);
        id_or_none(&mut theirs.by, valid_elsewhere_id);
        id_or_none(&mut theirs.why, |why| {
            [WHY_VERSION, WHY_EPIC, WHY_DAYS].contains(&why)
        });
        // Every reader leaves out "(name not confirmed)" for that ending, so no file is without it.
        let on = format!(", on {}", tool_name(&theirs.tool));
        if !self.by.is_empty() && !self.by.ends_with(&on) {
            let room = MAX_LABEL.saturating_sub(on.chars().count());
            self.by = cut(std::mem::take(&mut self.by), room) + &on;
        }
        theirs.deleted &= !theirs.id.is_empty();
        if theirs.deleted {
            self.comment.clear();
        }
        for text in [
            &mut self.by_id,
            &mut self.waiting_id,
            &mut self.session,
            &mut self.r#for,
            &mut self.for_id,
        ] {
            text.clear();
        }
        self.answers.clear();
        (self.decision, self.decided, self.mark) = (None, None, None);
        if let Some(set) = &mut self.set {
            (set.waits_on, set.goes_to) = (None, None);
            if let Some(over) = &mut set.over {
                over.next.clear();
            }
        }
    }
}

impl Item {
    /// Remembers what a change of another tool set, once the item has it, and when one of ours set the same.
    ///
    /// Which list the card is in there and who is on it also says it where the work item stays as it is, because it was changed here
    /// later.
    pub(crate) fn remember(&mut self, change: &Change, set: &Fields, people: &People) {
        if change.theirs.is_none() {
            let ours = &mut self.ours;
            for (at, is_set) in [
                (&mut ours.title, set.title.is_some()),
                (&mut ours.description, set.description.is_some()),
                (&mut ours.tags, set.tags.is_some()),
                (&mut ours.list, set.list.is_some()),
                (&mut ours.place, set.place.is_some()),
                (&mut ours.assignee, set.assignee.is_some()),
                (&mut ours.state, set.state.is_some() || set.closed.is_some()),
                (&mut ours.goes_to, set.goes_to.is_some()),
            ] {
                if is_set {
                    *at = Some(change.at);
                }
            }
            return;
        }
        let said = &mut self.said;
        said.title.set(set.title.as_ref(), change.version());
        said.description.set(set.description.as_ref(), change.version());
        if set.list.is_some() {
            said.list.clone_from(&self.list);
        }
        if set.assignee.is_some() {
            said.assignee_id.clone_from(&self.assignee_id);
            said.assignee_at = Some(change.at);
        }
        if set.state.is_some() || set.closed.is_some() {
            said.state.clone_from(&self.state);
            said.state_at = Some(change.at);
        }
        if set.place.is_some() {
            said.place.clone_from(&self.place);
        }
        if let Some(links) = &set.releases {
            links.apply(&mut said.releases, MAX_RELEASES_READ, "", "");
        }
        if let Some(from) = &set.elsewhere {
            if !from.list_key.is_empty() {
                said.list.clone_from(&from.list_key);
            }
            said.assignee_id = from.given(people);
            // A card that left the boards that are followed is on none, also when it comes back to the one it was on.
            let on = match from.stands.as_str() {
                STANDS_OPEN | ARCHIVED | STANDS_DONE => (from.connection.clone(), from.board_id.clone()),
                _ => Default::default(),
            };
            if said.on != on {
                // One that was deleted, or that the team let go of, was not moved away.
                let had = std::mem::take(&mut said.on.1);
                if !had.is_empty() && had != on.1 && (from.stands == MOVED || !on.1.is_empty()) {
                    said.left.retain(|(board, _)| *board != had);
                    said.left.push((had, change.at));
                }
                (said.on, said.on_since) = (on, Some(change.at));
            }
        }
    }

    /// Of whom on the card an owner of the team said that they are somebody else than they were taken for (work item 769). Nobody
    /// signs that: nothing in the file proves who said it.
    pub(crate) fn put_right(&self, now: &Elsewhere, people: &People) -> Vec<String> {
        let was = self.elsewhere.as_ref().filter(|was| was.tool == now.tool);
        let Some(was) = was else { return Vec::new() };
        let on = tool_name(&now.tool);
        let of = |one: &OnCard| {
            let had = was
                .people
                .iter()
                .find(|had| !one.id.is_empty() && had.id == one.id)?;
            let (had, is) = (people.now(&had.person_id)?, people.now(&one.person_id)?);
            if had.id == is.id {
                return None;
            }
            let there = people.known_there(&now.tool, &one.id);
            let name = there.map_or("", |there| {
                if there.shown.is_empty() {
                    &there.name
                } else {
                    &there.shown
                }
            });
            let name = if name.is_empty() { &one.name } else { name };
            let is = if is.not_here { "not in the team" } else { &is.name };
            // What follows after "; " in a line of the history is another thing that was done.
            Some(format!("an owner of the team said that {name} on {on} is {is}").replace(';', ","))
        };
        now.people.iter().filter_map(of).collect()
    }

    /// Sets what the item is in another tool, and says what that changed. `is_said`: whether the change says by itself how the work stands now,
    /// and `why`: what the tool says of that.
    pub(crate) fn set_elsewhere(&mut self, now: &Elsewhere, is_said: bool, why: &str) -> Vec<String> {
        let on = in_tool(&now.tool);
        let Some(was) = self.elsewhere.replace(now.clone()) else {
            return vec![format!("joined to its card {on}")];
        };
        let mut what = Vec::new();
        // That the team let go of the board, or follows it again, is said of the board once, and is nothing that the card did.
        let is_the_boards = now.stands == LET_GO || was.stands == LET_GO && now.stands == STANDS_OPEN;
        if (&was.stands, &was.gone) != (&now.stands, &now.gone) && !is_the_boards {
            // It was never closed there, and can come back as something else than open.
            let is_back = !was.gone.is_empty() && now.stands != DELETED;
            if is_back {
                what.push(format!("comes from {} again", tool_name(&now.tool)));
            }
            let reason = why_it_stands(&now.stands, why);
            match (now.stands.as_str(), now.gone.as_str()) {
                _ if !reason.is_empty() => what.push(format!("{reason} {on}")),
                (STANDS_OPEN, _) if is_back => {}
                // What had ended by what it is part of there can come back by that too, and is then finished there as before.
                (STANDS_OPEN, _) if is_said && was.stands == STANDS_DONE => {}
                (STANDS_OPEN, _) => what.push(format!("is open again {on}")),
                (MOVED, _) => what.push(format!(
                    "moved to a {} that is not followed {on}",
                    board_in(&now.tool)
                )),
                (_, FOR_SOME) => what.push(format!("is shown only to some people {on}")),
                (STANDS_DONE, _) if is_said => {}
                (STANDS_DONE, _) => what.push(format!("finished {on}")),
                (_, UNREADABLE) => what.push(format!("cannot be read {on} any more")),
                (stands, _) => what.push(format!("{stands} {on}")),
            }
        }
        if was.board_id != now.board_id && !now.board.is_empty() && now.stands == STANDS_OPEN {
            what.push(format!("moved to the {} {} {on}", board_in(&now.tool), now.board));
        }
        if was.key != now.key && ![&was.key, &now.key].iter().any(|key| key.is_empty()) {
            what.push(format!("is {} {on} now", now.key));
            self.former_keys
                .retain(|had| ![&now.key, &was.key].contains(&had));
            self.former_keys.push(was.key.clone());
            let over = self.former_keys.len().saturating_sub(MAX_FORMER_KEYS);
            self.former_keys.drain(..over);
        }
        if was.is_complete() != now.is_complete() {
            let no_longer = if now.is_complete() { "" } else { "no longer " };
            what.push(format!("{no_longer}marked complete {on}"));
        }
        let others = |of: &Elsewhere| {
            let mut added = of.added.clone().unwrap_or_default();
            added.complete = false;
            added
        };
        if others(&was) != others(now) || was.links != now.links {
            what.push(format!("changed {on}"));
        }
        what
    }

    /// Puts a comment that was changed or deleted in another tool in the place of the one it was, which keeps its time and
    /// its writer, and says what was done; `None` for any other change. One the item does not have yet is no comment of the
    /// past: a text is a new comment, and a deletion leaves nothing.
    pub(crate) fn changed_elsewhere(&mut self, change: &Change) -> Option<String> {
        let theirs = change.theirs.as_ref().filter(|theirs| !theirs.id.is_empty())?;
        if change.comment.is_empty() && !theirs.deleted {
            return None;
        }
        let is_it = |one: &&mut Comment| {
            let had = one.theirs.as_ref();
            had.is_some_and(|had| had.tool == theirs.tool && had.id == theirs.id)
        };
        let Some(had) = self.comments.iter_mut().find(is_it) else {
            return theirs.deleted.then(String::new);
        };
        let was_deleted = had.theirs.as_ref().is_some_and(|had| had.deleted);
        if had.text == change.comment && was_deleted == theirs.deleted {
            return Some(String::new());
        }
        if let Some(had) = &mut had.theirs {
            had.deleted = theirs.deleted;
        }
        had.text.clone_from(&change.comment);
        had.changed_at = Some(change.at);
        // Jira answers for both as if there were none.
        if theirs.deleted && theirs.tool == "jira" {
            return Some("deleted a comment, or let only some read it".to_owned());
        }
        let done = if theirs.deleted { "deleted" } else { "changed" };
        Some(format!("comment {done} {}", in_tool(&theirs.tool)))
    }
}
