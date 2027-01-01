//! How an item stands and what it waits on: `internal/harness/workitem/stands.go`, which says why.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::change::{Fields, clean_label, valid_id};
use crate::item::Item;
use crate::json::{Malformed, Members};
use crate::lists::by_key;
use crate::text::{cut, line};

pub const MAX_WAITS: usize = 12;
/// The longest text of what an item waits for from a member.
pub const MAX_WAIT: usize = 120;

pub const OPEN: &str = "open";
pub const LATER: &str = "later";
pub const DONE: &str = "done";
pub const DROPPED: &str = "dropped";
/// It was closed before a state could be said; no change sets it by that name.
pub const ENDED: &str = "ended";
/// It is work now. This is only how an item stands, and no state.
pub const ON_THE_LISTS: &str = "lists";

/// The parts of the roadmap, in the order they are shown.
pub const PART_SETTLE: &str = "settle";
pub const PART_NOW: &str = "now";
pub const PART_NEXT: &str = "next";
pub const PART_LATER: &str = "later";

/// One thing an item waits on: another item, a release until it is out, or a member and what for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wait {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub item: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub release: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub member: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub member_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub r#for: String,

    /// These are of no list that anybody wrote: the decision that left this waiting, and the open question that the member
    /// is asked, which with `apart` was answered twice, apart ([`crate::decisions`]).
    #[serde(skip_serializing_if = "String::is_empty", skip_deserializing)]
    pub decision: String,
    #[serde(skip_serializing_if = "String::is_empty", skip_deserializing)]
    pub question: String,
    #[serde(skip_serializing_if = "std::ops::Not::not", skip_deserializing)]
    pub apart: bool,
}

impl Wait {
    /// Whether it is on a person.
    pub(crate) fn is_on_somebody(&self) -> bool {
        !self.member.is_empty() || !self.member_id.is_empty()
    }

    /// Whether two say one thing: a person by whatever name, and anybody else by the label.
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.item == other.item
            && self.release == other.release
            && self.r#for == other.r#for
            && self.question == other.question
            && self.member_id == other.member_id
            && (!self.member_id.is_empty() || self.member == other.member)
    }
}

/// Whether a change can set that state.
pub(crate) fn settable(state: &str) -> bool {
    [OPEN, LATER, DONE, DROPPED].contains(&state)
}

/// What a member of a change says is waited on; `None` when it says nothing of it.
pub(crate) fn read_waits(members: &Members<'_>, name: &str) -> Result<Option<Vec<Wait>>, Malformed> {
    if !members.has(name) {
        return Ok(None);
    }
    let waits = members.objects(name)?;
    let read = waits.iter().map(|wait| {
        Ok(Wait {
            item: wait.text("item")?,
            release: wait.text("release")?,
            member: wait.text("member")?,
            member_id: wait.text("member_id")?,
            r#for: wait.text("for")?,
            ..Wait::default()
        })
    });
    read.collect::<Result<_, _>>().map(Some)
}

/// What a change read from the board says an item waits on, without what names nothing and the repeats.
pub(crate) fn clean_waits(waits: Vec<Wait>) -> Vec<Wait> {
    let mut out: Vec<Wait> = Vec::new();
    for wait in waits {
        let wait = if valid_id(&wait.item) {
            Wait {
                item: wait.item,
                ..Wait::default()
            }
        } else if valid_id(&wait.release) {
            Wait {
                release: wait.release,
                ..Wait::default()
            }
        } else {
            Wait {
                member: clean_label(&wait.member),
                member_id: Some(wait.member_id).filter(|id| valid_id(id)).unwrap_or_default(),
                r#for: cut(line(&wait.r#for), MAX_WAIT),
                ..Wait::default()
            }
        };
        let names = [&wait.item, &wait.release, &wait.member]
            .iter()
            .any(|name| !name.is_empty());
        if names && out.len() < MAX_WAITS && !out.contains(&wait) {
            out.push(wait);
        }
    }
    out
}

impl Fields {
    /// The state after this change of one that was `was`: what it says, or else what its `closed` comes to.
    pub(crate) fn state_of(&self, was: &str) -> String {
        match (&self.state, self.closed) {
            (Some(state), _) => state,
            (None, None) => was,
            (None, Some(false)) => OPEN,
            // Whoever has a Brigade that knows no state may close what was ended by one.
            (None, Some(true)) if was == DONE || was == DROPPED => was,
            (None, Some(true)) => ENDED,
        }
        .to_owned()
    }
}

/// Says the state `is` that came after `was`, in the history's words.
pub(crate) fn state_words(was: &str, is: &str) -> String {
    match is {
        LATER => "put off".to_owned(),
        DONE | DROPPED => format!("ended: {is}"),
        ENDED => "closed".to_owned(),
        _ if was == LATER => "taken up again".to_owned(),
        _ => "reopened".to_owned(),
    }
}

impl Item {
    /// Whether somebody said that it ended.
    #[must_use]
    pub fn ended(&self) -> bool {
        is_end(&self.state)
    }
}

/// Whether a state says that something ended, however it did.
pub(crate) fn is_end(state: &str) -> bool {
    [DONE, DROPPED, ENDED].contains(&state)
}

impl Board {
    /// Whether a list is for work in progress: the one keyed `doing` and each one between it and the list for finished
    /// work, or, without that key, each one between the first and that; of the lists the board shows.
    #[must_use]
    pub fn in_progress(&self, key: &str) -> bool {
        let shown: Vec<&str> = self
            .lists
            .current
            .iter()
            .filter(|list| !list.hidden)
            .map(|list| list.key.as_str())
            .collect();
        let at = |key: &str| shown.iter().position(|had| *had == key);
        let (Some(here), doing) = (at(key), at("doing")) else {
            return false;
        };
        let finished = self.finished_list().and_then(|list| at(&list.key));
        doing == Some(here) || doing.unwrap_or(0) < here && here < finished.unwrap_or(shown.len())
    }

    /// How an item stands: [`ON_THE_LISTS`], [`LATER`], [`DONE`], [`DROPPED`] or [`ENDED`].
    #[must_use]
    pub fn stands(&self, item: &Item) -> &'static str {
        let by_itself = self.stands_by_itself(&item.state, &item.list);
        let above_is_later = || {
            self.roadmap_of(item)
                .is_some_and(|above| self.stands(above) == LATER)
        };
        if by_itself == ON_THE_LISTS && !self.in_progress(&item.list) && above_is_later() {
            return LATER;
        }
        by_itself
    }

    /// The part of the roadmap each roadmap item is in that has not ended, by its id. Nobody says it: put off is
    /// [`PART_LATER`]; one that has work under it of which nothing is left on the lists is to be settled
    /// ([`PART_SETTLE`]), because somebody has to say whether it ended; one with a work item in progress is
    /// [`PART_NOW`]; and every other is [`PART_NEXT`], in the roadmap's order.
    #[must_use]
    pub fn parts(&self) -> BTreeMap<&str, &'static str> {
        let mut parts = BTreeMap::new();
        for item in self.items().filter(|item| item.is_roadmap()) {
            match self.stands(item) {
                ON_THE_LISTS => parts.insert(item.id.as_str(), ""),
                LATER => parts.insert(item.id.as_str(), PART_LATER),
                _ => None,
            };
        }
        for item in self.items().filter(|item| !item.is_roadmap()) {
            let Some(part) = parts.get_mut(item.roadmap.as_str()) else {
                continue;
            };
            if [PART_LATER, PART_NOW].contains(part) {
                continue;
            }
            if self.stands(item) != ON_THE_LISTS {
                *part = if part.is_empty() { PART_SETTLE } else { part };
            } else if self.in_progress(&item.list) {
                *part = PART_NOW;
            } else {
                *part = PART_NEXT;
            }
        }
        for part in parts.values_mut().filter(|part| part.is_empty()) {
            *part = PART_NEXT;
        }
        parts
    }

    /// How an item in that state and that list stands, whatever its roadmap item does.
    pub(crate) fn stands_by_itself(&self, state: &str, list: &str) -> &'static str {
        let finished = self.finished_list().is_some_and(|had| had.key == list);
        match state {
            DONE => return DONE,
            DROPPED => return DROPPED,
            LATER => return LATER,
            _ if finished => return DONE,
            ENDED => return ENDED,
            _ => {}
        }
        if by_key(&self.lists.current, list).is_some_and(|had| had.hidden) {
            LATER
        } else {
            ON_THE_LISTS
        }
    }

    /// What an item waits on now: nothing once it ended, nothing that stands as done, and no release that is out.
    #[must_use]
    pub fn waits(&self, item: &Item) -> Vec<Wait> {
        let is_out = |id: &str| self.release(id).is_some_and(|on| on.is_out() && !on.dropped);
        let is_done = |id: &str| self.item(id).is_some_and(|on| self.stands(on) == DONE);
        let over = |wait: &Wait| is_out(&wait.release) || is_done(&wait.item);
        let stands = self.stands(item);
        if item.ended() || stands == DONE {
            return Vec::new();
        }
        // What is put off asks nobody for an answer.
        let asked = item.question_waits().filter(|_| stands == ON_THE_LISTS);
        let waits = item.waits_said().into_iter().filter(|wait| !over(wait));
        asked.chain(waits).collect()
    }

    /// All that the item is said to wait on, over or not, as the page has it: whom the open questions on it ask, its own
    /// list, and what the decisions on it left waiting.
    #[must_use]
    pub fn waits_shown(&self, item: &Item) -> Vec<Wait> {
        let asked = item
            .question_waits()
            .filter(|_| self.stands(item) == ON_THE_LISTS);
        asked.chain(item.waits_said()).collect()
    }

    /// Whether a wait asks a person if it is still needed: the item it is on was dropped, or ended and nobody said how; or
    /// the release was dropped.
    #[must_use]
    pub fn asks(&self, wait: &Wait) -> bool {
        if let Some(release) = self.release(&wait.release) {
            return release.dropped;
        }
        self.item(&wait.item)
            .is_some_and(|on| [DROPPED, ENDED].contains(&self.stands(on)))
    }

    /// Whether an item would wait on itself if it waited on `on`, directly or through others. A wait that is over for
    /// now counts, because it is back as soon as what ended is opened again.
    #[must_use]
    pub fn waits_on_itself(&self, item: &Item, on: &Item) -> bool {
        let (mut next, mut seen) = (vec![on], BTreeSet::new());
        while let Some(at) = next.pop() {
            if at.id == item.id {
                return true;
            }
            if seen.insert(at.id.as_str()) {
                next.extend(at.waits_said().iter().filter_map(|wait| self.item(&wait.item)));
            }
        }
        false
    }
}
