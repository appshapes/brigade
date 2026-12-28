//! What sessions say of the work: a session's sentence is of each open work item that it names by its number.
//!
//! No session declares what it works on, and the board writes none of this down: it is worked out from the sentences on the
//! roster whenever somebody looks, and is gone with them. A number that is named in passing counts as well, so the words are shown
//! as they were said.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::board::Board;
use crate::item::Item;
use crate::stands::{DONE, DROPPED, ENDED, ON_THE_LISTS, OPEN};
use crate::text::line;
use crate::time::Instant;

/// A sentence that names more open work items than this is about all of them, and says little of one. The small numbers of a
/// sentence, "3 of 5 checks", are those of work that was done long ago.
const MANY: usize = 3;

/// A session's sentence, with the open work that it names; an empty one for a session that says nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Saying {
    /// Whose session it is: the label, and the person where that is somebody of the board.
    pub by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_id: Option<String>,
    pub text: String,
    /// Since when it says so, when that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Instant>,
    /// The ids of the open work items that it names, in its order.
    pub on: Vec<String>,
    /// Whether it begins with the first of them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
    /// Whether it names many that are open.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub many: bool,
}

/// The numbers that a sentence names, each with where it begins, in its order: digits that stand by themselves. Those of a
/// version, a date, a time, an amount or a commit do not.
fn named(text: &str) -> Vec<(usize, i64)> {
    let of_a_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut rest = 0;
    while let Some(start) = text[rest..]
        .find(|c: char| c.is_ascii_digit())
        .map(|at| rest + at)
    {
        let end = text[start..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(text.len(), |at| start + at);
        rest = end;
        let mut before = text[..start].chars().rev();
        let mut after = text[end..].chars();
        let is_part = |near: Option<char>, next: Option<char>| match near {
            Some(c) if of_a_word(c) => true,
            Some('.' | '/' | '-') => next.is_some_and(of_a_word),
            Some(',' | ':') => next.is_some_and(|c| c.is_ascii_digit()),
            _ => false,
        };
        let (near, next) = (before.next(), before.next());
        let is_money = near.is_some_and(|c| "$€£".contains(c));
        let (follows, then) = (after.next(), after.next());
        let is_share = follows == Some('%');
        if is_money || is_share || is_part(near, next) || is_part(follows, then) {
            continue;
        }
        if let Ok(number) = text[start..end].parse::<i64>() {
            found.push((start, number));
        }
    }
    found
}

/// Whether nothing but the words for a work item stands before the number.
fn begins(before: &str) -> bool {
    let words = before.trim_end_matches('#').trim().to_lowercase();
    ["", "work item", "work items"].contains(&words.as_str())
}

impl Board {
    /// Since when a work item is in the list it is in, for one that is in progress; none for every other.
    #[must_use]
    pub fn in_progress_since(&self, item: &Item) -> Option<Instant> {
        let is_so = !item.is_roadmap() && self.stands(item) == ON_THE_LISTS && self.in_progress(&item.list);
        let came = || item.crossed(true, |had| had.state == OPEN && had.list == item.list);
        is_so.then(came)?.map(|had| had.said.at)
    }

    /// What each session says, in the order they are given: whose, the text and since when, with the open work that it names.
    /// The page People has all of a person's. One that is nobody's is there for the work in progress that it names, or not at all.
    #[must_use]
    pub fn sayings(
        &self,
        said: impl Iterator<Item = (Option<String>, String, String, Option<Instant>)>,
    ) -> Vec<Saying> {
        // Of two that have one number the older one keeps it.
        let by_number = self.by_number().into_iter().rev();
        let numbered: BTreeMap<i64, &Item> = by_number.map(|item| (item.number, item)).collect();
        let is_open =
            |item: &Item| !item.is_roadmap() && ![DONE, DROPPED, ENDED].contains(&self.stands(item));
        let is_shown = |on: &[(usize, &Item)]| {
            on.iter()
                .any(|(_, item)| self.stands(item) == ON_THE_LISTS && self.in_progress(&item.list))
        };
        let one = |(by_id, by, text, at): (Option<String>, String, String, Option<Instant>)| {
            let text = line(&text);
            let mut named_here: Vec<(usize, &Item)> = Vec::new();
            for (at, number) in named(&text) {
                if let Some(item) = numbered.get(&number)
                    && !named_here.iter().any(|(_, had)| had.id == item.id)
                {
                    named_here.push((at, item));
                }
            }
            named_here.retain(|(_, item)| is_open(item));
            if by_id.is_none() && !is_shown(&named_here) {
                return None;
            }
            Some(Saying {
                first: named_here.first().is_some_and(|(at, _)| begins(&text[..*at])),
                many: named_here.len() > MANY,
                on: named_here.into_iter().map(|(_, item)| item.id.clone()).collect(),
                by: line(&by),
                by_id,
                at: at.filter(|_| !text.is_empty()),
                text,
            })
        };
        said.filter_map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_stands_by_itself_is_named() {
        let of = |text: &str| -> Vec<i64> { named(text).into_iter().map(|(_, number)| number).collect() };
        for (text, wanted) in [
            ("667: the page Projects", vec![667]),
            ("Work item 667: merging 674 and 693 into it.", vec![667, 674, 693]),
            ("668/669, #678 and (682), then 640's.", vec![678, 682, 640]),
            ("QA:673 is done,674 is not", vec![673, 674]),
            ("ADR-55, a 3-way merge", vec![]),
            ("696 (keep it ahead) is built; 41.", vec![696, 41]),
            ("QA of 673, on 0d09992f and 5199cedc", vec![673]),
            ("server 0.15.0 and plugin 0.69.0", vec![]),
            ("Since 2026-12-27 at 17:30, 1,024 files, P106-244", vec![]),
            ("Is 80% there, for $12 of 40", vec![40]),
            ("Release (646), in its portal", vec![646]),
            ("sixty-seven, ٦٦٧ and 99999999999999999999", vec![]),
        ] {
            assert_eq!(of(text), wanted, "{text}");
        }
    }

    #[test]
    fn a_sentence_begins_with_a_number_that_only_the_words_for_it_precede() {
        for before in ["", "#", "Work item ", "work items #", " "] {
            assert!(begins(before), "{before:?}");
        }
        for before in ["QA of ", "The work item ", "699: "] {
            assert!(!begins(before), "{before:?}");
        }
    }
}
