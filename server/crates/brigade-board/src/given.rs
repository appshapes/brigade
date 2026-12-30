//! What somebody was given: a work item that was assigned to them, or that was made to wait on them (work item 640). The
//! board's app marks it as new on their Home until they open it, so its row says which change did it, when and by whom.
//! Who has opened what is a person's own, and no file of the board has it.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::board::Board;
use crate::change::Change;
use crate::decisions::{Decision, TAKEN_BACK};
use crate::elsewhere::Theirs;
use crate::item::Item;
use crate::people::Who;
use crate::stands::{ON_THE_LISTS, Wait};
use crate::time::Instant;

/// The change that gave somebody something.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Giving {
    version: String,
    at: Instant,
    by_id: String,
    /// Who made the decision that did it, which somebody else may have written down.
    given_by_id: String,
    /// Who did it in another tool.
    theirs: Option<Theirs>,
}

impl Giving {
    pub(crate) fn of(change: &Change, by: &Who) -> Self {
        Self {
            version: change.version().to_owned(),
            at: change.at,
            by_id: by.id.clone(),
            given_by_id: String::new(),
            theirs: change.theirs.clone(),
        }
    }

    /// Whether it was that person's own doing: it is no news to them.
    fn is_by(&self, id: &str) -> bool {
        id == self.by_id || id == self.given_by_id
    }
}

/// One thing that a person was given, as the row of the work item has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Given {
    /// The change that did it.
    pub version: String,
    /// When that was.
    pub at: Instant,
    /// Who did it, by the person's id; empty when nobody known did.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    /// Whether it waits on them, and what for; else it is assigned to them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub r#for: String,
}

/// One wait on a person while the changes are read: for as long as anything says it, whoever is waited for was asked once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asking {
    wait: Wait,
    by: Giving,
    /// Whether the item's own list has it, and which decisions left it waiting.
    listed: bool,
    left_by: Vec<String>,
}

impl Item {
    fn asking(&mut self, wait: &Wait, by: &Giving) -> &mut Asking {
        let had = self.asked.iter().position(|one| one.wait.same(wait));
        let at = had.unwrap_or_else(|| {
            self.asked.push(Asking {
                wait: wait.clone(),
                by: by.clone(),
                listed: false,
                left_by: Vec::new(),
            });
            self.asked.len() - 1
        });
        &mut self.asked[at]
    }

    fn forget_asked(&mut self) {
        self.asked.retain(|one| one.listed || !one.left_by.is_empty());
    }

    /// Takes in what a change says the item waits on, in the place of its list and of what the `settled` decisions left
    /// waiting.
    pub(crate) fn ask(&mut self, waits: &[Wait], settled: &[String], by: &Giving) {
        for one in &mut self.asked {
            one.listed = false;
            one.left_by.retain(|version| !settled.contains(version));
        }
        for wait in waits.iter().filter(|wait| wait.is_on_somebody()) {
            self.asking(wait, by).listed = true;
        }
        self.forget_asked();
    }

    /// Takes in what a decision on the item leaves waiting, and which others it takes the place of or takes back.
    pub(crate) fn ask_next(&mut self, decision: &Decision, by: &Giving) {
        let by = Giving {
            given_by_id: decision.given_by_id.clone(),
            ..by.clone()
        };
        let next = decision.next.iter().flatten();
        for wait in next.filter(|wait| wait.is_on_somebody()) {
            self.asking(wait, &by).left_by.push(decision.version.clone());
        }
        let here = decision.replaces.iter().filter(|of| of.r#in == decision.r#in);
        let mut gone: Vec<&str> = here.map(|of| of.version.as_str()).collect();
        gone.extend(decision.knew.iter().map(String::as_str));
        if decision.kind == TAKEN_BACK {
            gone.push(&decision.to);
        }
        for one in &mut self.asked {
            one.left_by.retain(|version| !gone.contains(&version.as_str()));
        }
        self.forget_asked();
    }

    /// Which change made the item wait on somebody. A decision that stands again, because what took its place was taken
    /// back, asks nobody anew.
    fn asked_by(&self, wait: &Wait) -> Option<Giving> {
        if let Some(one) = self.asked.iter().find(|one| one.wait.same(wait)) {
            return Some(one.by.clone());
        }
        self.comments.iter().find_map(|comment| {
            let decision = comment.decision.as_ref()?;
            (decision.version == wait.decision).then(|| Giving {
                version: decision.version.clone(),
                at: comment.at,
                by_id: comment.by_id.clone(),
                given_by_id: decision.given_by_id.clone(),
                theirs: None,
            })
        })
    }
}

impl Board {
    /// What people were given with a work item that is on the lists, by the id of the person, and nothing that they gave
    /// themselves.
    pub(crate) fn given(&self, item: &Item) -> BTreeMap<String, Vec<Given>> {
        let mut all: BTreeMap<String, Vec<Given>> = BTreeMap::new();
        if self.stands(item) != ON_THE_LISTS {
            return all;
        }
        // What somebody took in another tool is no news to them here.
        let is_theirs = |to: &str, by: &Giving| {
            let theirs = by.theirs.as_ref();
            theirs.is_some_and(|theirs| self.people.is_there(theirs) == Some(to))
        };
        // Nor is what was so there before the team followed it.
        let is_old = |by: &Giving| by.theirs.as_ref().is_some_and(|theirs| theirs.old);
        let mut give = |to: &str, by: Giving, waits: bool, words: &str| {
            if !to.is_empty() && !is_old(&by) && !by.is_by(to) && !is_theirs(to, &by) {
                all.entry(to.to_owned()).or_default().push(Given {
                    version: by.version,
                    at: by.at,
                    by_id: by.by_id,
                    waits,
                    r#for: words.to_owned(),
                });
            }
        };
        if let Some(by) = &item.given {
            // A label alone may be any of several people's: it stands on the Home of each.
            for to in item.assignee_may_be.iter().chain([&item.assignee_id]) {
                give(to, by.clone(), false, "");
            }
        }
        for wait in item.waits_said() {
            if let Some(by) = item.asked_by(&wait) {
                give(&wait.member_id, by, true, &wait.r#for);
            }
        }
        all
    }
}
