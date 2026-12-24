//! A work item: what its changes add up to.

use serde::Serialize;

use crate::board::Extent;
use crate::change::{Change, Fields, ROADMAP};
use crate::lists::{List, by_key};
use crate::time::Instant;

/// One comment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Comment {
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    pub text: String,
}

/// One change, said in a few fixed words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    pub what: String,
}

/// One work item or roadmap item, in JSON as `brigade work-item show --json` has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: String,
    pub number: i64,
    /// The numbers it carried before, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_numbers: Vec<i64>,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The key of its list, and that list's name; no name for a list the board no longer has.
    pub list: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assignee: String,
    pub tags: Vec<String>,
    pub closed: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The id of the roadmap item it is under, as its last change wrote it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub roadmap: String,
    pub created_at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created_by: String,
    pub updated_at: Instant,
    pub comments: Vec<Comment>,
    pub history: Vec<Event>,
    #[serde(skip)]
    pub(crate) extent: Extent,
}

fn shown(lists: &[List], key: &str) -> String {
    by_key(lists, key).map_or(key, |list| &list.name).to_owned()
}

/// Puts `value` in `field` when it is another one, and says whether it was.
fn replace<T: Clone + PartialEq>(field: &mut T, value: Option<&T>) -> bool {
    match value {
        Some(value) if value != field => {
            field.clone_from(value);
            true
        }
        _ => false,
    }
}

impl Item {
    #[must_use]
    pub fn is_roadmap(&self) -> bool {
        self.kind == ROADMAP
    }

    /// The item its changes make, in the fold's order; `None` while they make none, because the first has
    /// not arrived.
    #[must_use]
    pub(crate) fn fold(id: &str, changes: &[&Change], lists: &[List]) -> Option<Self> {
        let first = changes.first()?;
        let mut item = Self {
            id: id.to_owned(),
            created_at: first.at,
            created_by: first.by.clone(),
            updated_at: Instant::NONE,
            extent: Extent::of(changes),
            ..Self::default()
        };
        for (index, change) in changes.iter().enumerate() {
            item.updated_at = item.updated_at.max(change.at);
            let mut what = change
                .set
                .as_ref()
                .map_or_else(Vec::new, |set| item.apply(set, lists));
            if index == 0 {
                what = item.creation(lists);
            }
            if !change.comment.is_empty() {
                item.comments.push(Comment {
                    at: change.at,
                    by: change.by.clone(),
                    session: change.session.clone(),
                    text: change.comment.clone(),
                });
                what.push("commented".to_owned());
            }
            if !what.is_empty() {
                item.history.push(Event {
                    at: change.at,
                    by: change.by.clone(),
                    session: change.session.clone(),
                    what: what.join("; "),
                });
            }
        }
        if item.number == 0 || item.title.is_empty() || item.list.is_empty() {
            return None;
        }
        item.list_name = by_key(lists, &item.list).map_or_else(String::new, |list| list.name.clone());
        // A number the item carries now, or carried twice, is told once.
        let mut former = Vec::new();
        for number in item.former_numbers.drain(..) {
            if number != item.number && !former.contains(&number) {
                former.push(number);
            }
        }
        item.former_numbers = former;
        Some(item)
    }

    /// What the first change is said to be, whatever it set.
    fn creation(&self, lists: &[List]) -> Vec<String> {
        let mut created = "created".to_owned();
        if !self.list.is_empty() {
            created = format!("created in {}", shown(lists, &self.list));
        }
        if self.is_roadmap() {
            created.push_str(" as a roadmap item");
        }
        let mut what = vec![created];
        if !self.assignee.is_empty() {
            what.push(format!("assigned to {}", self.assignee));
        }
        what
    }

    /// Sets what a change sets, and says what is another than it was.
    fn apply(&mut self, set: &Fields, lists: &[List]) -> Vec<String> {
        let mut what = Vec::new();
        let was = self.number;
        if replace(&mut self.number, set.number.as_ref()) && was != 0 {
            what.push(format!("renumbered from {was} to {}", self.number));
            self.former_numbers.push(was);
        }
        let untitled = self.title.is_empty();
        if replace(&mut self.title, set.title.as_ref()) && !untitled {
            what.push("retitled".to_owned());
        }
        if replace(&mut self.description, set.description.as_ref()) {
            what.push("description changed".to_owned());
        }
        if replace(&mut self.list, set.list.as_ref()) {
            what.push(format!("moved to {}", shown(lists, &self.list)));
        }
        if replace(&mut self.assignee, set.assignee.as_ref()) {
            what.push(match self.assignee.as_str() {
                "" => "unassigned".to_owned(),
                label => format!("assigned to {label}"),
            });
        }
        if replace(&mut self.tags, set.tags.as_ref()) {
            what.push(match self.tags.as_slice() {
                [] => "tags removed".to_owned(),
                tags => format!("tagged {}", tags.join(", ")),
            });
        }
        if replace(&mut self.closed, set.closed.as_ref()) {
            what.push(if self.closed { "closed" } else { "reopened" }.to_owned());
        }
        if replace(&mut self.kind, set.kind.as_ref()) {
            what.push(
                if self.is_roadmap() {
                    "made a roadmap item"
                } else {
                    "made a work item"
                }
                .to_owned(),
            );
        }
        if replace(&mut self.roadmap, set.roadmap.as_ref()) {
            let text = if self.roadmap.is_empty() {
                "taken off its roadmap item"
            } else {
                "put under a roadmap item"
            };
            what.push(text.to_owned());
        }
        what
    }
}
