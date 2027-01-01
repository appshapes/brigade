//! The work items here that somebody copied from a space by a script, before the space itself came (work item 836, ADR 0156).
//!
//! Such a copy has the key of its issue at the front of its title, and nothing else that says where it is from. When the owner brings the
//! space, a copy is tied to its issue: it is the issue's work item from then on, and no second one is made. Only what is clear is tied. An
//! issue with more than one copy stays there, and so does one whose copy has another title, unless the owner says that the two are the
//! same. Its copy is left as it is.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::board::TextOf;
use brigade_board::change::MAX_TITLE;
use brigade_board::elsewhere::{Elsewhere, LET_GO};
use brigade_board::item::{Comment, Item};
use brigade_board::text::{cut_at_a_word, line, same_without_case};
use serde::Serialize;

use crate::arrive::known_cards;
use crate::follow::goes_on;
use crate::source::{Aside, Source, SourceBoard, SourceCard, SourceNote, Stands, Tool};
use crate::withheld::clean;

/// How much may stand in front of a comment in its copy: who wrote it there, and when.
const MOST_IN_FRONT: usize = 120;

/// The key at the front of a title and what stands behind it, where the key is one of that space: `KEY-41 Title`, `KEY-41: Title` or
/// `[KEY-41] Title`.
#[must_use]
pub fn key_in_front<'t>(title: &'t str, space: &str) -> Option<(&'t str, &'t str)> {
    let title = title.trim_start();
    let (is_in_brackets, inner) = match title.strip_prefix('[') {
        Some(inner) => (true, inner),
        None => (false, title),
    };
    let number = inner.strip_prefix(space).filter(|_| !space.is_empty())?;
    let number = number.strip_prefix('-')?;
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || number.starts_with('0') {
        return None;
    }
    let (key, rest) = inner.split_at(inner.len() - number.len() + digits);
    let rest = match is_in_brackets {
        true => rest.strip_prefix(']')?,
        false => rest.strip_prefix(':').unwrap_or(rest),
    };
    // `KEY-41b` and `KEY-41.2` are no keys.
    (rest.is_empty() || is_in_brackets || rest.starts_with(char::is_whitespace)).then(|| (key, rest.trim()))
}

/// The words of a text, without what a form of it can change: capital letters, signs and spaces.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether a copy's title, without its key, is the one that the issue has. Spaces and capital letters count for nothing. One that had no
/// room here was cut, and is the issue's as far as it goes.
fn is_title(copy: &Item, rest: &str, there: &str) -> bool {
    let plain = |text: &str| {
        line(text)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let (rest, there) = (plain(rest), plain(there));
    let is_cut = copy.title.chars().count() + 20 >= MAX_TITLE;
    let begins = || {
        rest.strip_suffix('…')
            .is_some_and(|rest| there.starts_with(rest.trim_end()))
    };
    rest == there || is_cut && begins()
}

/// What a copy of an issue is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copy<'a> {
    /// It is the issue's, title and all.
    Is(&'a Item),
    /// It has the issue's key and another title.
    Differs(&'a Item),
    /// Which one of these is the issue's nobody can tell.
    Several(Vec<&'a Item>),
}

/// The work items that can be copies from one space, by the keys at their front.
pub struct Found<'a> {
    by_key: BTreeMap<&'a str, Vec<(&'a Item, &'a str)>>,
    roadmap: BTreeSet<&'a str>,
}

impl Copies {
    /// Whether there is anything to say of them.
    #[must_use]
    pub fn is_any(&self) -> bool {
        *self != Self::default()
    }
}

impl<'a> Found<'a> {
    /// Those on a board. Whatever is from another tool already is no copy.
    #[must_use]
    pub fn on(board: &'a Board, space: &str) -> Self {
        let mut found = Self {
            by_key: BTreeMap::new(),
            roadmap: BTreeSet::new(),
        };
        for item in board.by_number() {
            let Some((key, rest)) = key_in_front(&item.title, space).filter(|_| item.elsewhere.is_none())
            else {
                continue;
            };
            if item.is_roadmap() {
                found.roadmap.insert(key);
            } else {
                found.by_key.entry(key).or_default().push((item, rest));
            }
        }
        found
    }

    /// Whether a work item here has that key at its front.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.by_key.contains_key(key)
    }

    /// What the copy of an issue with that key and that title is; none where there is none. The one that goes on is it before those that
    /// have ended.
    #[must_use]
    pub fn of(&self, key: &str, title: &str) -> Option<Copy<'a>> {
        let all = self.by_key.get(key)?;
        let go_on: Vec<&(&Item, &str)> = all.iter().filter(|(item, _)| goes_on(&item.state)).collect();
        let those = if go_on.is_empty() {
            all.iter().collect()
        } else {
            go_on
        };
        Some(match &those[..] {
            [(item, rest)] if is_title(item, rest, title) => Copy::Is(item),
            [(item, _)] => Copy::Differs(item),
            several => Copy::Several(several.iter().map(|(item, _)| *item).collect()),
        })
    }
}

/// What a key has in front of its number, where a title begins with one: of whatever space.
fn space_in_front(title: &str) -> Option<&str> {
    let title = title.trim_start();
    let (space, _) = title.strip_prefix('[').unwrap_or(title).split_once('-')?;
    let is_one = space.starts_with(|c: char| c.is_ascii_uppercase())
        && space
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
    is_one.then_some(space)
}

/// The keys at the front of the work items here that can be copies, of whatever space, but for those of the cards that are here: of an issue
/// that does not come by itself, its title is asked for where it is one of these.
#[must_use]
pub fn keys_here(board: &Board, tool: Tool) -> BTreeSet<String> {
    let can_be = |item: &&Item| item.elsewhere.is_none() && !item.is_roadmap();
    let mut keys: BTreeSet<String> = { board.items().filter(can_be) }
        .filter_map(|item| {
            Some(
                key_in_front(&item.title, space_in_front(&item.title)?)?
                    .0
                    .to_owned(),
            )
        })
        .collect();
    if !keys.is_empty() {
        for item in known_cards(tool, board).values() {
            keys.remove(item.elsewhere.as_ref().map_or("", |from| &from.key));
        }
    }
    keys
}

/// The issues of which the owner says that the copy is theirs though its title is another, by their ids, each with what the copy was called
/// when they said so: nothing where that was held against the board already.
pub type Same = BTreeMap<String, Option<String>>;

/// A work item here, as a row names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CopyHere {
    pub id: String,
    pub number: i64,
    pub title: String,
}

/// An issue that stays there because its copy is not clear.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unclear {
    /// Its id there, its key and its title.
    pub id: String,
    pub key: String,
    pub title: String,
    /// Whether the owner says that the copy is it all the same.
    pub same: bool,
    pub here: Vec<CopyHere>,
}

/// What a copy is called behind its key, or as a whole where nothing stands there.
fn title_of_copy<'a>(item: &'a Item, key: &str) -> &'a str {
    let space = key.rsplit_once('-').map_or("", |(space, _)| space);
    let rest = key_in_front(&item.title, space).map(|(_, rest)| rest);
    rest.filter(|rest| !rest.is_empty()).unwrap_or(&item.title)
}

impl Unclear {
    fn of(issue: &Issue, same: bool, here: &[&Item]) -> Self {
        let here = here.iter().map(|item| CopyHere {
            id: item.id.clone(),
            number: item.number,
            title: title_of_copy(item, &issue.key).to_owned(),
        });
        Self {
            id: issue.id.clone(),
            key: issue.key.clone(),
            title: title_here(&issue.title),
            same,
            here: here.collect(),
        }
    }
}

/// An issue, as the list of those that stay there has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub id: String,
    pub key: String,
    pub title: String,
    pub stands: Stands,
}

impl Issue {
    /// Whether it ended there and each of its copies did here: then there is nothing to settle.
    fn is_over(&self, here: &[&Item]) -> bool {
        !self.stands.is_open() && !here.iter().any(|item| goes_on(&item.state))
    }
}

/// Which issues did not come because of a copy here, as the board says it.
#[derive(Clone, Debug, Default)]
pub struct Those {
    /// The keys at the front of what is here ([`keys_here`]).
    pub keys: BTreeSet<String>,
    /// The ids of those that had a copy when it was looked last, and are not here since.
    pub had: BTreeSet<String>,
}

impl Those {
    /// `had` are those of the last look.
    #[must_use]
    pub fn on(board: &Board, tool: Tool, had: &[Issue]) -> Self {
        let known = known_cards(tool, board);
        let had = had.iter().filter(|issue| !known.contains_key(issue.id.as_str()));
        Self {
            keys: keys_here(board, tool),
            had: had.map(|issue| issue.id.clone()).collect(),
        }
    }
}

/// How those issues stand by now that did not come because their copies were not clear.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Waiting {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub differ: Vec<Unclear>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub several: Vec<Unclear>,
    /// How many are clear since, and come or are tied once their space is looked at again.
    #[serde(skip_serializing_if = "is_none")]
    pub clear: usize,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde passes it so")]
fn is_none(count: &usize) -> bool {
    *count == 0
}

/// The same issues on the board as it stands now. One that had ended there and has no copy any more is like all that ended there.
#[must_use]
pub fn waiting(board: &Board, tool: Tool, issues: &[Issue]) -> Waiting {
    let mut waiting = Waiting::default();
    let Some((space, _)) = issues.first().and_then(|issue| issue.key.rsplit_once('-')) else {
        return waiting;
    };
    let (found, known) = (Found::on(board, space), known_cards(tool, board));
    for issue in issues
        .iter()
        .filter(|issue| !known.contains_key(issue.id.as_str()))
    {
        let title = &issue.title;
        match found.of(&issue.key, title) {
            Some(Copy::Differs(item)) if !issue.is_over(&[item]) => {
                waiting.differ.push(Unclear::of(issue, false, &[item]));
            }
            Some(Copy::Several(items)) if !issue.is_over(&items) => {
                waiting.several.push(Unclear::of(issue, false, &items));
            }
            Some(Copy::Is(_)) => waiting.clear += 1,
            None if issue.stands.is_open() => waiting.clear += 1,
            _ => {}
        }
    }
    waiting
}

/// How many work items from that space were copies before: each had the key of its issue at the front of its first title.
#[must_use]
pub fn were(board: &Board, space: &str) -> usize {
    let has = |item: &Item, from: &Elsewhere| {
        let (space, _) = from.key.rsplit_once('-')?;
        let first = board.texts(TextOf::Title(&item.id))?.into_iter().next()?;
        let (key, _) = key_in_front(&first.text.text, space)?;
        Some(key == from.key)
    };
    let was = |item: &&Item| {
        let from = item.elsewhere.as_ref();
        let from = from.filter(|from| from.board_id == space && from.stands != LET_GO);
        from.is_some_and(|from| item.created_theirs.is_none() && has(item, from) == Some(true))
    };
    board.items().filter(was).count()
}

/// What becomes of the copies of one space.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Copies {
    /// How many are tied, how many of them go on there, and the title of the first of them as it is here.
    pub tied: usize,
    pub open: usize,
    pub first: String,
    /// Whether one of them has a tag that says what tool it was copied from, which goes.
    pub tagged: bool,
    /// How many comments from there are on them already.
    pub notes: usize,
    /// How many of them go on here, and were finished there long ago: as done, and as dropped.
    pub done: usize,
    pub dropped: usize,
    /// How many of them had ended here and go on there.
    pub opened: usize,
    /// How many roadmap items have the key of an epic.
    pub roadmap: usize,
    /// How many have a key that no issue has which can come.
    pub others: usize,
    /// Those with another title, and those with more than one copy, by the numbers of their keys.
    pub differ: Vec<Unclear>,
    pub several: Vec<Unclear>,
}

/// What is tied of a space that comes, and what stays there.
#[derive(Default)]
pub struct Tied<'a> {
    /// The work item that each issue is, by the issue's id.
    pub items: BTreeMap<String, &'a Item>,
    /// The issues that stay there, by their ids.
    pub stay: BTreeSet<String>,
    pub says: Copies,
}

/// The title as it would stand here.
fn title_here(title: &str) -> String {
    cut_at_a_word(&clean(&line(title)).text, MAX_TITLE)
}

/// Says what becomes of the copies of all that comes. `known` has the work items that are cards of the tool already, by the ids of those.
#[must_use]
pub fn tie<'a>(source: &Source, board: &'a Board, same: &Same, known: &BTreeMap<&str, &Item>) -> Tied<'a> {
    let mut all = Tied::default();
    for space in source.boards.iter().filter(|space| !space.key.is_empty()) {
        let mut one = tie_space(space, board, same, |id| known.contains_key(id));
        one.says.tagged = { one.items.values() }.any(|item| {
            item.tags
                .iter()
                .any(|tag| same_without_case(tag, source.tool.key))
        });
        all.items.extend(one.items);
        all.stay.extend(one.stay);
        let (had, more) = (&mut all.says, one.says);
        if had.first.is_empty() {
            had.first = more.first;
        }
        had.tagged |= more.tagged;
        for (had, more) in [
            (&mut had.tied, more.tied),
            (&mut had.open, more.open),
            (&mut had.done, more.done),
            (&mut had.dropped, more.dropped),
            (&mut had.opened, more.opened),
            (&mut had.roadmap, more.roadmap),
            (&mut had.others, more.others),
        ] {
            *had += more;
        }
        had.differ.extend(more.differ);
        had.several.extend(more.several);
    }
    all
}

/// The same without the cards that stay there, where there are any.
pub(crate) fn without(source: &Source, stay: &BTreeSet<String>) -> Option<Source> {
    if stay.is_empty() {
        return None;
    }
    let mut source = source.clone();
    for board in &mut source.boards {
        board.cards.retain(|card| !stay.contains(&card.id));
        board.notes.retain(|note| !stay.contains(&note.card));
        board.aside.retain(|card| !stay.contains(&card.id));
    }
    Some(source)
}

/// The same without the cards that are not here and have a copy here, where there are any. Once the space is here, a copy is tied by its
/// owner's press alone: nothing else brings its card, which would be here twice.
pub(crate) fn without_copied(source: &Source, board: &Board) -> Option<Source> {
    let mut stay = BTreeSet::new();
    for space in source.boards.iter().filter(|space| !space.key.is_empty()) {
        let found = Found::on(board, &space.key);
        if found.by_key.is_empty() {
            continue;
        }
        let known = known_cards(source.tool, board);
        let copied = |card: &&SourceCard| {
            found.by_key.contains_key(card.key.as_str()) && !known.contains_key(card.id.as_str())
        };
        stay.extend(space.cards.iter().filter(copied).map(|card| card.id.clone()));
    }
    without(source, &stay)
}

/// Says what becomes of the copies of one space. `is_known` says of an issue whether it has a work item already: a copy beside that one is a
/// work item like any other.
fn tie_space<'a>(
    space: &SourceBoard,
    board: &'a Board,
    same: &Same,
    is_known: impl Fn(&str) -> bool,
) -> Tied<'a> {
    let found = Found::on(board, &space.key);
    let mut tied = Tied::default();
    let whole = space
        .cards
        .iter()
        .map(|card| (&card.id, &card.key, &card.title, Stands::Open));
    let aside = space.aside.iter();
    let aside = aside.map(|one: &Aside| (&one.id, &one.key, &one.title, one.stands));
    let mut issues: Vec<_> = whole.chain(aside).collect();
    issues.sort_by_key(|(_, key, ..)| (key.len(), *key));
    let mut first: Option<&Item> = None;
    let mut keys = BTreeSet::new();
    for (id, key, title, stands) in issues {
        let is_first = keys.insert(key.as_str());
        if is_known(id) || !is_first {
            continue;
        }
        let Some(copy) = found.of(key, title) else {
            continue;
        };
        // One that is called something else since was not what the owner had in front of them.
        let is_same = match (&copy, same.get(id)) {
            (Copy::Differs(item), Some(Some(title))) => title_of_copy(item, key) == title,
            (_, said) => said.is_some(),
        };
        let here = match &copy {
            Copy::Is(item) | Copy::Differs(item) => vec![*item],
            Copy::Several(items) => items.clone(),
        };
        let issue = Issue {
            id: id.clone(),
            key: key.clone(),
            title: title.clone(),
            stands,
        };
        let is_over = issue.is_over(&here);
        let row = || Unclear::of(&issue, is_same, &here);
        match copy {
            Copy::Several(_) if !is_over => tied.says.several.push(row()),
            Copy::Differs(_) if !is_over => tied.says.differ.push(row()),
            _ => {}
        }
        let item = match copy {
            Copy::Is(item) => item,
            Copy::Differs(item) if is_same => item,
            Copy::Differs(_) | Copy::Several(_) => {
                tied.stay.insert(id.clone());
                continue;
            }
        };
        let says = &mut tied.says;
        says.tied += 1;
        says.open += usize::from(stands.is_open());
        match (goes_on(&item.state), stands) {
            (true, Stands::Done) => says.done += 1,
            (true, Stands::Dropped) => says.dropped += 1,
            (false, Stands::Open) => says.opened += 1,
            _ => {}
        }
        if first.is_none_or(|had| item.number < had.number) {
            first = Some(item);
        }
        tied.items.insert(id.clone(), item);
    }
    tied.says.first = first.map(|item| item.title.clone()).unwrap_or_default();
    tied.says.roadmap = { found.roadmap.iter() }
        .filter(|key| space.epics.contains(**key))
        .count();
    let others = found.by_key.iter().filter(|(key, _)| !keys.contains(**key));
    tied.says.others = others.map(|(_, all)| all.len()).sum();
    tied
}

/// Whether what stands in front of a comment's words is what a script puts there: who wrote it, when, or from which tool it is.
fn is_heading(front: &str, note: &SourceNote, tool: Tool) -> bool {
    let (front, by) = (words(front), words(&note.by.name));
    let is_year =
        |word: &String| word.len() == 4 && word.starts_with("20") && word.bytes().all(|b| b.is_ascii_digit());
    !by.is_empty() && by.iter().all(|word| front.contains(word))
        || front.iter().any(|word| is_year(word) || word == tool.key)
}

/// Whether a comment here is the copy of one there: the same words, and in front of them at most who wrote it and when, on a line of its
/// own or with a colon behind it.
fn is_copy(here: &str, note: &SourceNote, tool: Tool) -> bool {
    let (had, its) = (words(here), words(&note.text));
    if its.is_empty() || !had.ends_with(&its) {
        return false;
    }
    if had.len() == its.len() {
        return true;
    }
    here.char_indices()
        .take_while(|(at, _)| *at <= MOST_IN_FRONT)
        .any(|(at, c)| {
            matches!(c, ':' | '\n') && words(&here[at + 1..]) == its && is_heading(&here[..at], note, tool)
        })
}

/// Whether a comment here can be the copy of one that somebody wrote anew there: it has at least half of its words.
fn was_copy(here: &str, there: &str) -> bool {
    let of = |text: &str| -> BTreeSet<String> { words(text).into_iter().collect() };
    let (had, its) = (of(here), of(there));
    !its.is_empty() && its.intersection(&had).count() * 2 >= its.len()
}

/// The comments of an issue that its work item has already because they were copied with it, by their ids there. Each comment here is the
/// copy of one. One that was there before the two were tied, and was changed there since, is known by what is left of its words: the copy
/// stays as it is.
pub(crate) fn copied_notes(item: &Item, tool: Tool, notes: &[&SourceNote]) -> BTreeSet<String> {
    let is_ours = |had: &&Comment| had.theirs.is_none() && had.decision.is_none();
    let mut here: Vec<&Comment> = item.comments.iter().filter(is_ours).collect();
    let mut copied = BTreeSet::new();
    let is_its = |had: &Comment, id: &str| {
        let theirs = had.theirs.as_ref();
        theirs.is_some_and(|theirs| theirs.tool == tool.key && theirs.id == id)
    };
    let is_new = |note: &&&SourceNote| !item.comments.iter().any(|had| is_its(had, &note.id));
    for note in notes.iter().filter(is_new) {
        if let Some(at) = here.iter().position(|had| is_copy(&had.text, note, tool)) {
            here.remove(at);
            copied.insert(note.id.clone());
        }
    }
    let Some(tied) = item.elsewhere.as_ref().and(item.said.on_since) else {
        return copied;
    };
    here.retain(|had| had.at < tied);
    let changed = |note: &&&SourceNote| {
        note.changed_at.is_some() && note.at < tied && !copied.contains(&note.id) && is_new(note)
    };
    for note in notes.iter().filter(changed).collect::<Vec<_>>() {
        if let Some(at) = here.iter().position(|had| was_copy(&had.text, &note.text)) {
            here.remove(at);
            copied.insert(note.id.clone());
        }
    }
    copied
}
