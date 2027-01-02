//! A work item: what its changes add up to.

use serde::Serialize;

use crate::board::Extent;
use crate::change::{Change, Fields, MAX_CHANGES, ROADMAP};
use crate::decisions::{Decision, DecisionRef, read_alone};
use crate::elsewhere::{Elsewhere, Ours, Said as SaidThere, Theirs, tool_name};
use crate::files::{File, gone_for_good};
use crate::given::{Asking, Giving};
use crate::goesto::GoesTo;
use crate::lists::{List, by_key};
use crate::marks::{Footing, Said, Written};
use crate::notes::read_notes;
use crate::people::{People, Who};
use crate::place::Place;
use crate::projects::MAX_LINKS_READ;
use crate::releases::MAX_RELEASES_READ;
use crate::stands::{OPEN, Wait, state_words};
use crate::time::Instant;
use crate::versions::{Over, Standing, TextVersion, Versions};

/// One comment, or a decision, which has no text of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Comment {
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<Box<Decision>>,
    /// The name of a comment that is for somebody, whom it is for, and whether they have answered it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub r#for: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub for_id: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
    /// The versions of the notes that it answers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    /// That it was written in another tool, and whether it was deleted there; and when it was changed or deleted last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<Instant>,
    /// What tells it from every other for good, whoever its writer turns out to be: the version of the change that has it.
    #[serde(skip)]
    pub change: String,
    /// The labels of `by` and `for`, which are the names to show: who somebody is goes by the label where no id says it.
    #[serde(skip)]
    pub(crate) by_label: String,
    #[serde(skip)]
    pub(crate) for_label: String,
}

/// One change, said in a few fixed words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    pub what: String,
    /// The decision that the change says it follows from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<DecisionRef>,
    /// That it was made in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
    /// The ids of the files that it added, took away or put back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Whether it is no news to anybody, though the history has it: a match with somebody of another tool was put right.
    #[serde(skip)]
    pub is_quiet: bool,
}

/// Where the numbers of work that is made here can begin on a board that a board of another tool is on: the server gives one of
/// its cards such a number for a moment, and its own again. `roundNumbers` in `internal/harness/workitem/workitem.go` says why.
pub const ROUND_NUMBERS: i64 = 10_000;

/// One work item or roadmap item, in JSON as `brigade work-item show --json` has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: String,
    pub number: i64,
    /// The numbers it carried before, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_numbers: Vec<i64>,
    /// The keys that another tool called it by before the one it has there, oldest first: that tool gives no other work one of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_keys: Vec<String>,
    /// The round numbers it had for a moment, by a change of the server for another tool ([`ROUND_NUMBERS`]).
    #[serde(skip)]
    pub ranges: Vec<i64>,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The versions of both that are shown, and those written at the same time which nobody has settled
    /// ([`crate::versions`]).
    pub title_version: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description_version: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title_beside: Vec<TextVersion>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub description_beside: Vec<TextVersion>,
    #[serde(skip)]
    pub(crate) titles: Standing,
    #[serde(skip)]
    pub(crate) descriptions: Standing,
    /// The key of its list, and that list's name; no name for a list the board no longer has. A roadmap item is in none,
    /// but for one from before that nobody has said how it stands since.
    pub list: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list_name: String,
    /// The name of the person it is assigned to, or the label where that is no one person's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assignee: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assignee_id: String,
    /// The people a label alone may stand for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assignee_may_be: Vec<String>,
    pub tags: Vec<String>,
    /// The mark as it was put on last: it counts while the item stands on the lists or as put off (`Board.Urgent` in Go).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub urgent: bool,
    /// What was said of it last ([`crate::stands`]); [`Board::stands`](crate::Board::stands) says how it stands.
    pub state: String,
    /// What it waits on, as its last change wrote it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waits_on: Vec<Wait>,
    /// The decision that the state follows from, when whoever said it last named one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<DecisionRef>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The id of the roadmap item it is under, as its last change wrote it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub roadmap: String,
    /// The project it says it is in: [`Board::project_of`](crate::Board::project_of) says which it is in.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project: String,
    /// The ids of the requirements it serves, and of those it breaks: of any project, and one may not be on this
    /// machine yet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub serves: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<String>,
    /// The ids of the releases it is to go out in, or did ([`crate::releases`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<String>,
    /// Where it was last put by hand, which counts in the list it names alone ([`Item::standing`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Where it comes from in another tool; nothing for one that was made here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<Elsewhere>,
    /// What was said last of whether it goes on a board there; nothing when nobody said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goes_to: Option<GoesTo>,
    /// The files that it has, in the order they were added, and those that were taken away, the last one first
    /// ([`crate::files`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<File>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files_gone: Vec<File>,
    /// All that it has or had, while its changes are read.
    #[serde(skip)]
    pub(crate) all_files: Vec<File>,
    /// What the other tool said last of it.
    #[serde(skip)]
    pub said: SaidThere,
    /// When somebody here said it last.
    #[serde(skip)]
    pub ours: Ours,
    pub created_at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created_by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created_by_id: String,
    /// That somebody made it in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_theirs: Option<Theirs>,
    pub updated_at: Instant,
    pub comments: Vec<Comment>,
    pub history: Vec<Event>,
    #[serde(skip)]
    pub(crate) extent: Extent,
    /// How it stood after each of its changes ([`crate::marks`]).
    #[serde(skip)]
    pub(crate) trail: Vec<Footing>,
    /// Its changes, in their order.
    #[serde(skip)]
    pub(crate) written: Vec<Written>,
    /// The decisions whose next a later list of what it waits on took the place of.
    #[serde(skip)]
    pub(crate) settled_next: Vec<String>,
    /// Which change gave it to whom it is assigned to, and which made it wait on each person of its own list
    /// ([`crate::given`]).
    #[serde(skip)]
    pub(crate) given: Option<Giving>,
    #[serde(skip)]
    pub(crate) asked: Vec<Asking>,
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
    /// Whether a reader would take so many more changes of it.
    #[must_use]
    pub fn takes_more(&self, changes: usize) -> bool {
        self.extent.changes + changes <= MAX_CHANGES
    }

    /// The ids of the roadmap items that it is or once was under.
    pub fn ever_under(&self) -> impl Iterator<Item = &str> {
        let under = self.trail.iter().map(|had| had.roadmap.as_str());
        under.filter(|id| !id.is_empty())
    }

    /// Whether it came with a board of another tool, and all that is said of it was so before.
    #[must_use]
    pub fn as_it_came(&self) -> bool {
        let is_old = |event: &Event| event.theirs.as_ref().is_some_and(|theirs| theirs.old);
        self.elsewhere.is_some() && self.history.iter().all(is_old)
    }

    #[must_use]
    pub fn is_roadmap(&self) -> bool {
        self.kind == ROADMAP
    }

    /// The item its changes make, in the fold's order; `None` while they make none, because the first has
    /// not arrived.
    #[must_use]
    pub(crate) fn fold(id: &str, changes: &[&Change], lists: &[List], people: &People) -> Option<Self> {
        let first = changes.first()?;
        let creator = people.by(first);
        let mut item = Self {
            id: id.to_owned(),
            created_at: first.at,
            created_by: creator.name,
            created_by_id: creator.id,
            created_theirs: first.theirs.clone(),
            updated_at: Instant::NONE,
            state: OPEN.to_owned(),
            extent: Extent::of(changes),
            ..Self::default()
        };
        let (mut titles, mut descriptions) = (Versions::default(), Versions::default());
        let lost = gone_for_good(changes);
        for (index, change) in changes.iter().enumerate() {
            let by = people.by(change);
            let giving = Giving::of(change, &by);
            let from = change.set.as_ref().and_then(|set| set.elsewhere.as_ref());
            let from = from.filter(|_| change.theirs.is_some());
            let right = from.map_or_else(Vec::new, |from| item.put_right(from, people));
            let mut what = change.set.as_ref().map_or_else(Vec::new, |set| {
                let id = set.assignee_id.as_deref().unwrap_or_default();
                let to = set
                    .assignee
                    .as_ref()
                    .map(|label| people.who(label, id, change.at));
                let waits = set.waits_on.as_ref();
                let waits = waits.map(|waits| people.name_each(waits, change.at));
                if let Some(waits) = &waits {
                    let settled = set.over.as_ref().map_or(&[][..], |over| &over.next);
                    item.ask(waits, settled, &giving);
                }
                item.apply(set, lists, to, waits, &giving, change.theirs.as_ref())
            });
            let (put_right, mut is_given) = (right.len(), false);
            if put_right > 0 {
                let to = people.now(&item.assignee_id).filter(|to| to.not_here);
                let given = format!("assigned to {}", item.assignee);
                let given = what.iter_mut().find(|one| **one == given);
                is_given = given.is_some();
                let given = given.map(|given| {
                    *given = given.replace(';', ",");
                    given
                });
                if let (Some(_), Some(from), Some(given)) = (to, from, given) {
                    // Whoever has the name of somebody here has the tool's behind it, and it is not said twice.
                    let on = tool_name(&from.tool);
                    let name = given.strip_suffix(&format!(" ({on})")).unwrap_or(given);
                    *given = format!("{name} on {on}");
                }
                what.splice(0..0, right);
            }
            if let Some(set) = &change.set {
                item.remember(change, set, people);
                let Over {
                    title,
                    description,
                    next,
                } = set.over.clone().unwrap_or_default();
                if set.waits_on.is_some() {
                    item.settled_next.extend(next);
                }
                if set.state.is_some() {
                    item.decided.clone_from(&change.decided);
                }
                if titles.write(set.title.as_ref(), title.as_ref(), change, &by) {
                    what.push("title settled".to_owned());
                }
                if descriptions.write(set.description.as_ref(), description.as_ref(), change, &by) {
                    what.push("description settled".to_owned());
                }
            }
            if change.theirs.is_some() {
                item.said.takes(change);
            }
            item.written.push(Written::new(change));
            item.follow(change, Said::new(change, &by));
            if index == 0 {
                what = item.creation(lists);
            }
            let (filed, files) = item.keep_files(change, &by, &lost);
            what.extend(filed);
            if let Some(said) = item.changed_elsewhere(change) {
                what.extend(Some(said).filter(|said| !said.is_empty()));
            } else if !change.comment.is_empty() {
                item.comments.push(Comment::of(change, by.clone(), people));
                what.push("commented".to_owned());
            }
            if let Some((comment, said)) = Decision::of(change, &format!("items/{id}"), people) {
                if let Some(decision) = &comment.decision {
                    item.ask_next(decision, &giving);
                }
                item.comments.push(comment);
                what.push(said.to_owned());
            }
            // Which card there it is and how that stands is no change of the item where there is nothing to say of it. Nor is that
            // somebody there is somebody else than they were taken for, where the change says nothing else.
            let is_quiet = put_right > 0
                && what.len() == put_right + usize::from(is_given)
                && change.theirs.as_ref().is_some_and(|theirs| theirs.old);
            if change.theirs.is_none() || !what.is_empty() && !is_quiet {
                item.updated_at = item.updated_at.max(change.at);
            }
            if !what.is_empty() {
                item.history.push(Event {
                    at: change.at,
                    by: by.name,
                    by_id: by.id,
                    session: change.session.clone(),
                    what: what.join("; "),
                    decided: change.decided.clone(),
                    theirs: change.theirs.clone(),
                    files,
                    is_quiet,
                });
            }
        }
        if item.number == 0 || item.title.is_empty() || item.list.is_empty() && !item.is_roadmap() {
            return None;
        }
        (item.title_version, item.title_beside, item.titles) = titles.told();
        (
            item.description_version,
            item.description_beside,
            item.descriptions,
        ) = descriptions.told();
        item.list_name = by_key(lists, &item.list).map_or_else(String::new, |list| list.name.clone());
        // A number the item carries now, or carried twice, is told once.
        let mut former = Vec::new();
        for number in item.former_numbers.drain(..) {
            if number != item.number && !former.contains(&number) {
                former.push(number);
            }
        }
        item.former_numbers = former;
        read_alone(&mut item.comments);
        read_notes(&mut item.comments);
        item.tell_files();
        // A list that grew has room for as much again, and most work items stay as they are.
        item.trail.shrink_to_fit();
        item.history.shrink_to_fit();
        item.comments.shrink_to_fit();
        item.written.shrink_to_fit();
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
        if !self.unassigned() {
            what.push(format!("assigned to {}", self.assignee));
        }
        what
    }

    /// How many changes it has.
    #[must_use]
    pub fn changes(&self) -> usize {
        self.extent.changes
    }

    /// Whether the item is nobody's.
    #[must_use]
    pub fn unassigned(&self) -> bool {
        self.assignee.is_empty() && self.assignee_id.is_empty()
    }

    /// Sets what a change sets, whom it assigns the item to among it, and says what is another than it was.
    fn apply(
        &mut self,
        set: &Fields,
        lists: &[List],
        to: Option<Who>,
        waits: Option<Vec<Wait>>,
        giving: &Giving,
        theirs: Option<&Theirs>,
    ) -> Vec<String> {
        let is_theirs = theirs.is_some();
        let why = theirs.map_or("", |theirs| &theirs.why);
        let mut what = Vec::new();
        let was = self.number;
        if replace(&mut self.number, set.number.as_ref()) && was != 0 {
            if is_theirs && was % ROUND_NUMBERS == 0 {
                self.ranges.push(was);
            } else {
                self.former_numbers.push(was);
                if !is_theirs || self.number % ROUND_NUMBERS != 0 {
                    what.push(format!("renumbered from {was} to {}", self.number));
                }
            }
        }
        let untitled = self.title.is_empty();
        if replace(&mut self.title, set.title.as_ref()) && !untitled {
            what.push("retitled".to_owned());
        }
        if replace(&mut self.description, set.description.as_ref()) {
            what.push("description changed".to_owned());
        }
        let moved = replace(&mut self.list, set.list.as_ref());
        if moved {
            what.push(format!("moved to {}", shown(lists, &self.list)));
        }
        if let Some(place) = &set.place {
            let next = Some(place).filter(|place| !place.at.is_empty()).cloned();
            if next != self.place && !moved {
                let done = if next.is_some() {
                    "placed in"
                } else {
                    "put back by its number in"
                };
                what.push(format!("{done} {}", shown(lists, &place.list)));
            }
            self.place = next;
        }
        if let Some(to) = to {
            // Two ids tell two people of one name apart; a label alone is told by what it shows.
            let another = if to.id.is_empty() || self.assignee_id.is_empty() {
                to.name != self.assignee
            } else {
                to.id != self.assignee_id
            };
            (self.assignee, self.assignee_id, self.assignee_may_be) = (to.name, to.id, to.may_be);
            if another {
                self.given = Some(giving.clone());
            }
            if another && self.unassigned() {
                what.push("unassigned".to_owned());
            } else if another {
                what.push(format!("assigned to {}", self.assignee));
            }
        }
        if replace(&mut self.tags, set.tags.as_ref()) {
            what.push(match self.tags.as_slice() {
                [] => "tags removed".to_owned(),
                tags => format!("tagged {}", tags.join(", ")),
            });
        }
        if replace(&mut self.urgent, set.urgent.as_ref()) {
            let text = if self.urgent {
                "marked this urgent"
            } else {
                "took the mark Urgent off"
            };
            what.push(text.to_owned());
        }
        // A board is said again each time: the word counts from the owner's yes on, so one from before it has to be repeated.
        if let Some(goes_to) = &set.goes_to
            && !(goes_to.is_only_here() && self.goes_to.as_ref().is_some_and(GoesTo::is_only_here))
        {
            what.push(goes_to.said());
            self.goes_to = Some(goes_to.clone());
        }
        let state = set.state_of(&self.state);
        if state != self.state {
            what.push(state_words(&self.state, &state));
            self.state = state;
        }
        if replace(&mut self.waits_on, waits.as_ref()) {
            what.push(
                if self.waits_on.is_empty() {
                    "said that it waits on nothing now"
                } else {
                    "said what it waits on"
                }
                .to_owned(),
            );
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
        if replace(&mut self.project, set.project.as_ref()) {
            let text = if self.project.is_empty() {
                "taken out of its project"
            } else {
                "put in a project"
            };
            what.push(text.to_owned());
        }
        if set.state.is_some() && set.list.is_none() && self.is_roadmap() && !self.list.is_empty() {
            // The list of a roadmap item from before counts until somebody says how the item stands (`Board::parts`).
            if what.is_empty() {
                what.push("taken off the lists".to_owned());
            }
            (self.list, self.place) = (String::new(), None);
        }
        for (had, now, most, said, none) in [
            (
                &mut self.serves,
                &set.serves,
                MAX_LINKS_READ,
                "said what it serves",
                "said that it serves nothing now",
            ),
            (
                &mut self.breaks,
                &set.breaks,
                MAX_LINKS_READ,
                "said what it breaks",
                "said that it breaks nothing now",
            ),
            (
                &mut self.releases,
                &set.releases,
                MAX_RELEASES_READ,
                "said which release it is for",
                "said that it is for no release now",
            ),
        ] {
            if let Some(links) = now {
                what.extend(links.apply(had, most, said, none));
            }
        }
        if let Some(elsewhere) = &set.elsewhere {
            what.extend(self.set_elsewhere(elsewhere, set.state.is_some(), why));
        }
        what
    }
}
