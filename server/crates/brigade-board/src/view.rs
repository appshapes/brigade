//! What the board's app reads of a board: every work item without its texts, what is no work item's, and a search
//! of the texts. The Go side has nothing of this: its commands print a folder.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};

use crate::board::Board;
use crate::change::{
    MAX_COMMENT, MAX_DESCRIPTION, MAX_LIST_NAME, MAX_LISTS, MAX_ROADMAP, MAX_TAG, MAX_TAGS, MAX_TITLE,
};
use crate::item::Item;
use crate::lists::List;
use crate::stands::{MAX_WAIT, MAX_WAITS, Wait};
use crate::text::without_case;
use crate::time::Instant;

/// The most characters a text may have, and the most of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub title: usize,
    pub description: usize,
    pub comment: usize,
    pub lists: usize,
    pub list_name: usize,
    pub tags: usize,
    pub tag: usize,
    pub roadmap: usize,
    pub waits: usize,
    pub wait: usize,
}

pub const LIMITS: Limits = Limits {
    title: MAX_TITLE,
    description: MAX_DESCRIPTION,
    comment: MAX_COMMENT,
    lists: MAX_LISTS,
    list_name: MAX_LIST_NAME,
    tags: MAX_TAGS,
    tag: MAX_TAG,
    roadmap: MAX_ROADMAP,
    waits: MAX_WAITS,
    wait: MAX_WAIT,
};

/// A work item without its texts, its comments counted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row<'a> {
    pub id: &'a str,
    pub number: i64,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub former_numbers: &'a [i64],
    pub title: &'a str,
    pub list: &'a str,
    /// Where it stands in its list: a text to compare as it is with the others' there.
    pub place: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub assignee: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub assignee_id: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub assignee_may_be: &'a [String],
    pub tags: &'a [String],
    /// What was said of it last, and how it stands.
    pub state: &'a str,
    pub stands: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub waits_on: &'a [Wait],
    /// Whether it ended: for the app, until it reads the two above.
    pub closed: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub kind: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub roadmap: &'a str,
    pub created_at: Instant,
    pub updated_at: Instant,
    pub comments: usize,
    /// How many of them each person wrote, their sessions' too: whoever reads this knows without the texts whether
    /// somebody else said something.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub commented: BTreeMap<&'a str, usize>,
}

/// Somebody a work item can be assigned to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Somebody<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// The ids of those who turned out to be this person.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_ids: Vec<&'a str>,
}

/// What of a board is no work item's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Frame<'a> {
    pub lists: &'a [List],
    pub past_lists: &'a [List],
    pub finished_list: Option<&'a str>,
    /// The ids of the open roadmap items, in order.
    pub roadmap: Vec<&'a str>,
    pub people: Vec<Somebody<'a>>,
}

/// Where a search found a work item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Title,
    Description,
    Comment,
}

/// One work item that a search found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found<'a> {
    pub id: &'a str,
    pub r#in: Place,
    /// What is before the first word found, the word as it is written, and what is after.
    pub excerpt: [String; 3],
}

/// How many characters of a text an excerpt has before the word and after it.
const BEFORE: usize = 40;
const AFTER: usize = 100;

/// The longest question a search takes, in characters: what comes after is not looked for.
const MAX_QUERY: usize = 200;

/// One line of `text` around the character at `start`, where a word of `length` characters begins.
fn excerpt(text: &str, start: usize, length: usize) -> [String; 3] {
    let flat = |part: String| {
        let mut line = String::with_capacity(part.len());
        for c in part.chars() {
            let c = if c.is_whitespace() { ' ' } else { c };
            if c != ' ' || !line.ends_with(' ') {
                line.push(c);
            }
        }
        line
    };
    let from = start.saturating_sub(BEFORE);
    let mut characters = text.chars().skip(from);
    let before: String = characters.by_ref().take(start - from).collect();
    let word: String = characters.by_ref().take(length).collect();
    let after: String = characters.take(AFTER).collect();
    let cut = if from > 0 { "…" } else { "" };
    [format!("{cut}{}", flat(before)), word, flat(after)]
}

impl Board {
    #[must_use]
    pub fn row<'a>(&self, item: &'a Item) -> Row<'a> {
        let mut commented = BTreeMap::new();
        for comment in item.comments.iter().filter(|one| !one.by_id.is_empty()) {
            *commented.entry(comment.by_id.as_str()).or_insert(0) += 1;
        }
        Row {
            id: &item.id,
            number: item.number,
            former_numbers: &item.former_numbers,
            title: &item.title,
            list: &item.list,
            place: item.standing(),
            assignee: &item.assignee,
            assignee_id: &item.assignee_id,
            assignee_may_be: &item.assignee_may_be,
            tags: &item.tags,
            state: &item.state,
            stands: self.stands(item),
            waits_on: &item.waits_on,
            closed: item.ended(),
            kind: &item.kind,
            roadmap: &item.roadmap,
            created_at: item.created_at,
            updated_at: item.updated_at,
            comments: item.comments.len(),
            commented,
        }
    }

    /// The work item with its texts, and its place, how it stands and whether it ended as its [`Row`] has them.
    #[must_use]
    pub fn whole(&self, item: &Item) -> Value {
        let mut whole = json!(item);
        whole["place"] = item.standing().into();
        whole["stands"] = self.stands(item).into();
        whole["closed"] = item.ended().into();
        whole
    }

    /// Everything but the work items.
    #[must_use]
    pub fn frame(&self) -> Frame<'_> {
        let mut former: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, now) in self.people.former() {
            former.entry(now).or_default().push(id);
        }
        Frame {
            lists: &self.lists.current,
            past_lists: &self.lists.past,
            finished_list: self.finished_list().map(|list| list.key.as_str()),
            roadmap: self.roadmap().iter().map(|item| item.id.as_str()).collect(),
            people: self
                .people
                .everyone()
                .map(|who| Somebody {
                    id: &who.id,
                    // A file can have a person with no name; a label of theirs says more than an id.
                    name: [who.name.as_str()]
                        .into_iter()
                        .chain(who.labels.iter().map(|had| had.label.as_str()))
                        .find(|name| !name.is_empty())
                        .unwrap_or(&who.id),
                    former_ids: former.remove(who.id.as_str()).unwrap_or_default(),
                })
                .collect(),
        }
    }

    /// The work items that have every word of `query`, letter case aside, in the title, the description or the
    /// comments: `most` of them, those found in a title first, then in a description, then in a comment, and the last
    /// changed first among each. It says too whether there are more.
    #[must_use]
    pub fn search(&self, query: &str, most: usize) -> (Vec<Found<'_>>, bool) {
        // The last word may be half a one then, which every text with the whole one has too.
        let query = without_case(&query.chars().take(MAX_QUERY).collect::<String>());
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return (Vec::new(), false);
        }
        let mut hits = Vec::new();
        for item in self.items() {
            let texts: Vec<(Place, &str)> = [
                (Place::Title, item.title.as_str()),
                (Place::Description, item.description.as_str()),
            ]
            .into_iter()
            .chain(
                item.comments
                    .iter()
                    .map(|said| (Place::Comment, said.text.as_str())),
            )
            .collect();
            // A character is one character without case too, so a place in the one text is that place in the other.
            let plain: Vec<String> = texts.iter().map(|(_, text)| without_case(text)).collect();
            if !words
                .iter()
                .all(|word| plain.iter().any(|text| text.contains(word)))
            {
                continue;
            }
            let first = texts.iter().zip(&plain).find_map(|((place, text), plain)| {
                let (at, word) = words
                    .iter()
                    .filter_map(|word| Some((plain.find(word)?, word)))
                    .min_by_key(|(at, word)| (*at, std::cmp::Reverse(word.len())))?;
                Some((*place, *text, plain[..at].chars().count(), word.chars().count()))
            });
            if let Some((place, text, at, length)) = first {
                hits.push((place, item, text, at, length));
            }
        }
        hits.sort_by(|a, b| {
            let of = |hit: &(Place, &Item, &str, usize, usize)| (hit.0, std::cmp::Reverse(hit.1.updated_at));
            of(a).cmp(&of(b)).then_with(|| a.1.id.cmp(&b.1.id))
        });
        let more = hits.len() > most;
        let found = hits
            .into_iter()
            .take(most)
            .map(|(place, item, text, at, length)| Found {
                id: &item.id,
                r#in: place,
                excerpt: excerpt(text, at, length),
            })
            .collect();
        (found, more)
    }
}
