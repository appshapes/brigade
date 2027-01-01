//! The releases of a project: a name on one of its lines, the day it came out, what it carried, and its notes.
//!
//! An item names the releases it is to go out in. A release that comes out says of each item whether it carried it, with
//! the change after which that stood as done: work that is opened again and done a second time is not what it carried
//! (`internal/harness/workitem/releases.go`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::change::{Change, valid_id};
use crate::elsewhere::ReleaseElsewhere;
use crate::item::Item;
use crate::json::{Malformed, Members};
use crate::lists::{List, by_key};
use crate::marks::{MAX_RELEASES_NAMED, Said, end_of, valid_day};
use crate::people::{People, Who};
use crate::projects::{Record, Text, Written, first, named, one_line, record, whole};
use crate::stands::DONE;
use crate::text::same_without_case;
use crate::time::Instant;
use crate::versions::{clean_versions, valid_version};

pub const MAX_RELEASES: usize = 5000;
/// The longest name of a release, and of a line.
pub const MAX_RELEASE: usize = 48;
/// The most items one change says something of.
pub const MAX_SAID: usize = 1000;
/// The longest notes: as much as the opening text of a project.
pub const MAX_NOTES: usize = 65_536;
/// The most items a release is read to say something of.
const MAX_SAID_READ: usize = 20_000;
/// The most releases an item is read to name.
pub(crate) const MAX_RELEASES_READ: usize = 80;

/// A list that naming the lists anew would leave out though it holds `open` work items that nobody has ended, or `roadmap`
/// roadmap items: a Brigade up to 0.65.0 put those in a list too, where no listing shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dropped<'a> {
    pub list: &'a List,
    pub open: usize,
    pub roadmap: usize,
}

/// How an item is in a release that is not out.
pub const PLANNED: &str = "planned";
/// In one that is out with it, and in one that came out without it.
pub const CARRIED: &str = "carried";
pub const WITHOUT: &str = "without";
/// In one that is out while nobody has said which.
pub const NOT_SAID: &str = "unsaid";
/// In one that carried it before it was opened again.
pub const EARLIER: &str = "earlier";

/// The fields of a release a change sets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReleaseFields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Which of the project's lines it is on, empty for the only one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The day it came out, or the second, in UTC; empty for one that is not out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    /// The items it came out with, each with the version of the change after which it stood as done, and those it came
    /// out without. What a change says of an item takes the place of what was said of it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub carried: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dropped: Option<bool>,
    /// What somebody reads of the release, in Markdown: who must act, and what changed. A reader from before work item
    /// 745 does not know it and shows none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// All of what it is in another tool. The team's Brigade server alone writes it, and a reader from before work item 832 shows
    /// none of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<ReleaseElsewhere>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over: Option<ReleaseOver>,
}

/// Which versions of a release's notes a change was written over.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReleaseOver {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}

/// One release of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Release {
    #[serde(flatten)]
    pub record: Record,
    pub project: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub line: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub published: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dropped: bool,
    /// Nothing at all for a release that never had any.
    #[serde(skip_serializing_if = "Text::is_unwritten")]
    pub notes: Text,
    /// What it is in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<ReleaseElsewhere>,
    /// The moment it came out.
    #[serde(skip)]
    at: Instant,
    /// Who said last when it came out.
    #[serde(skip)]
    pub(crate) out: Said,
    /// When it was dropped and by whom.
    #[serde(skip)]
    pub(crate) dropped_by: Said,
    /// What was said of each item: the version it carried, empty for one it came out without.
    #[serde(skip)]
    says: BTreeMap<String, (String, Said)>,
}

/// Whether a text is a day, or a second in UTC.
#[must_use]
pub fn valid_published(text: &str) -> bool {
    valid_day(text) || text.len() == 20 && text.ends_with('Z') && Instant::read(text).is_some()
}

/// When something was so that was said at a time to be so from a day, or a second: the end of that day, and never after
/// it was said; or that second, whatever the clock of whoever said it (`Board::next_out`).
pub(crate) fn moment(from: &str, said: Instant) -> Instant {
    end_of(from).map_or_else(|| Instant::read(from).unwrap_or(said), |end| end.min(said))
}

impl ReleaseFields {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let over = members.get::<Members<'_>>("over")?;
        Ok(Self {
            project: members.get("project")?,
            line: members.get("line")?,
            name: members.get("name")?,
            published: members.get("published")?,
            carried: members.words("carried")?,
            without: members.texts("without")?.unwrap_or_default(),
            dropped: members.get("dropped")?,
            notes: members.get("notes")?,
            elsewhere: members
                .get::<Members<'_>>("elsewhere")?
                .map(|one| ReleaseElsewhere::read(&one))
                .transpose()?,
            over: over
                .map(|over| -> Result<ReleaseOver, Malformed> {
                    Ok(ReleaseOver {
                        notes: over.texts("notes")?,
                    })
                })
                .transpose()?,
        })
    }

    pub(crate) fn sanitize(&mut self) {
        self.project = self.project.take().filter(|id| valid_id(id));
        self.line = one_line(self.line.take(), MAX_RELEASE);
        self.name = named(self.name.take(), MAX_RELEASE);
        self.published = self
            .published
            .take()
            .filter(|published| published.is_empty() || valid_published(published));
        let mut kept = 0;
        self.carried.retain(|id, version| {
            let keep = valid_id(id) && valid_version(version) && kept < MAX_SAID;
            kept += usize::from(keep);
            keep
        });
        let mut seen = BTreeSet::new();
        let carried = &self.carried;
        self.without.retain(|id| {
            valid_id(id) && !carried.contains_key(id) && seen.len() < MAX_SAID && seen.insert(id.clone())
        });
        self.notes = whole(self.notes.take(), MAX_NOTES);
        self.elsewhere = self.elsewhere.take().and_then(ReleaseElsewhere::clean);
        if let Some(over) = &mut self.over {
            clean_versions(over.notes.as_mut());
        }
    }
}

impl Release {
    /// Also where one member removed them while another wrote them anew.
    pub(crate) fn has_notes(&self) -> bool {
        !self.notes.text.is_empty() || !self.notes.beside.is_empty()
    }

    /// The release its changes make; `None` while they give it no project or no name.
    pub(crate) fn fold(id: &str, changes: &[&Change], people: &People) -> Option<Self> {
        let (mut made, mut notes) = (Self::default(), Written::default());
        let record = record("releases", id, changes, people, |change, by| {
            made.apply(change, by, &mut notes)
        })?;
        (made.record, made.notes) = (record, notes.told());
        (!made.project.is_empty() && !made.name.is_empty()).then_some(made)
    }

    fn apply(&mut self, change: &Change, by: &Who, notes: &mut Written) -> Vec<String> {
        let mut what = Vec::new();
        let Some(set) = &change.release else { return what };
        let said = Said::new(change, by);
        for (had, is, words) in [
            (&mut self.project, &set.project, "put in another project"),
            (&mut self.line, &set.line, "put on another line"),
            (&mut self.name, &set.name, "renamed"),
        ] {
            if let Some(is) = is.as_ref().filter(|is| *is != had) {
                what.push(words.to_owned());
                had.clone_from(is);
            }
        }
        // Two who publish it at once: a day that somebody named stands over the moment the other's machine wrote.
        let stands = |is: &str| valid_day(&self.published) && !is.is_empty() && !valid_day(is);
        let published = set.published.as_ref();
        if let Some(is) = published.filter(|is| **is != self.published && !stands(is)) {
            let words = match (is.is_empty(), self.published.is_empty()) {
                (true, _) => "said that it is not out",
                (false, true) => "published",
                (false, false) => "said that it came out on another day",
            };
            what.push(words.to_owned());
            self.published.clone_from(is);
            self.out = said.clone();
            self.at = if self.is_out() {
                moment(is, change.at)
            } else {
                Instant::default()
            };
        }
        if self.say(set, &said) {
            what.push("said what it carried".to_owned());
        }
        let over = set.over.as_ref().and_then(|over| over.notes.as_ref());
        notes.write(set.notes.as_ref(), over, change, by, "notes", &mut what);
        if let Some(is) = set.dropped.filter(|is| *is != self.dropped) {
            what.push(if is { "dropped" } else { "taken back" }.to_owned());
            (self.dropped, self.dropped_by) = (is, said);
        }
        if let Some(now) = &set.elsewhere {
            what.extend(now.turned(self.elsewhere.as_ref()));
            self.elsewhere = Some(now.clone());
        }
        what
    }

    /// Takes in what a change says of items, and says whether that is anything new.
    fn say(&mut self, set: &ReleaseFields, said: &Said) -> bool {
        let mut changed = false;
        let carried = set
            .carried
            .iter()
            .map(|(id, version)| (id.as_str(), version.as_str()));
        for (id, version) in carried.chain(set.without.iter().map(|id| (id.as_str(), ""))) {
            let had = self.says.get(id);
            if had.is_some_and(|had| had.0 == version) || had.is_none() && self.says.len() >= MAX_SAID_READ {
                continue;
            }
            self.says
                .insert(id.to_owned(), (version.to_owned(), said.clone()));
            changed = true;
        }
        changed
    }

    /// Its name with its line's before it.
    #[must_use]
    pub fn full(&self) -> String {
        if self.line.is_empty() {
            self.name.clone()
        } else {
            format!("{} {}", self.line, self.name)
        }
    }

    /// Whether it has come out.
    #[must_use]
    pub fn is_out(&self) -> bool {
        !self.published.is_empty()
    }

    /// Whether somebody said of it that it is not out after all.
    pub(crate) fn was_out(&self) -> bool {
        !self.is_out() && self.out.at != Instant::default()
    }

    /// When it came out, once it has.
    pub(crate) fn out_at(&self) -> Option<Instant> {
        self.is_out().then_some(self.at)
    }

    /// Who said last that it does not carry the item; none when it says otherwise or nothing.
    pub(crate) fn without(&self, item: &str) -> Option<&Said> {
        let says = self.says.get(item).filter(|(version, _)| version.is_empty());
        says.map(|(_, said)| said)
    }

    /// When it was said, and by whom, that it came out without the item; none while it is not out, or says otherwise.
    pub(crate) fn came_without(&self, item: &str) -> Option<&Said> {
        self.without(item).filter(|_| self.is_out())
    }

    /// The work items it says something of.
    pub(crate) fn said_items(&self) -> impl Iterator<Item = &str> {
        self.says.keys().map(String::as_str)
    }

    /// When it was said, and by whom, whether it carried the item.
    pub(crate) fn said_of(&self, item: &str) -> Option<&Said> {
        self.says.get(item).map(|(_, said)| said)
    }

    /// The order they read in: by project and line, those that came out by when, and after them the others as they were
    /// made.
    fn order(&self, other: &Self) -> std::cmp::Ordering {
        let key = |one: &Self| (!one.is_out(), one.at);
        (&self.project, &self.line, key(self))
            .cmp(&(&other.project, &other.line, key(other)))
            .then_with(|| first(&self.record, &other.record))
    }
}

impl Board {
    /// Every release, by project, line and when it came out, the dropped ones too.
    #[must_use]
    pub fn releases(&self) -> Vec<&Release> {
        let mut all: Vec<&Release> = self.release_files.held().collect();
        all.sort_by(|a, b| a.order(b));
        all
    }

    /// The release with that id.
    #[must_use]
    pub fn release(&self, id: &str) -> Option<&Release> {
        self.release_files.get(id)
    }

    /// The project's releases that carry that name, alone or with their line's before it, letter case aside, and were not
    /// dropped, the one made first before the others.
    #[must_use]
    pub fn releases_named(&self, project: &str, name: &str) -> Vec<&Release> {
        let all = self.release_files.held();
        let mut named: Vec<&Release> = all
            .filter(|one| one.project == project && !one.dropped)
            .filter(|one| same_without_case(&one.name, name) || same_without_case(&one.full(), name))
            .collect();
        named.sort_by(|a, b| first(&a.record, &b.record));
        named
    }

    /// Every item the release says it carried, by number, also one that was opened again since, and those it says it came
    /// out without.
    #[must_use]
    pub fn carried(&self, release: &Release) -> (Vec<&Item>, Vec<&Item>) {
        let mut said: Vec<(&Item, bool)> = release
            .says
            .iter()
            .filter_map(|(id, (version, _))| Some((self.item(id)?, version.is_empty())))
            .collect();
        said.sort_by_key(|(item, _)| (item.number, item.created_at, &item.id));
        let (mut carried, mut left) = (Vec::new(), Vec::new());
        for (item, without) in said {
            if without { &mut left } else { &mut carried }.push(item);
        }
        (carried, left)
    }

    /// How the item is in a release that it names; empty for one that was dropped.
    #[must_use]
    pub fn in_release(&self, item: &Item, id: &str) -> &'static str {
        let Some(release) = self.release(id) else {
            // Not on this machine yet.
            return PLANNED;
        };
        if release.dropped {
            return "";
        }
        if !release.is_out() {
            return PLANNED;
        }
        match release.says.get(&item.id) {
            None => NOT_SAID,
            Some((version, _)) if version.is_empty() => WITHOUT,
            Some((version, _)) if self.done_since(item, version) => CARRIED,
            Some(_) => EARLIER,
        }
    }

    /// Whether the item has stood as done without a break since the change of that version.
    fn done_since(&self, item: &Item, version: &str) -> bool {
        let done = item.trail.iter().rev().take_while(|had| self.stood(had) == DONE);
        done.into_iter()
            .any(|had| had.version == version || had.also.iter().any(|also| also == version))
    }

    /// The version of the change after which the item stands as done; empty for one that does not.
    #[must_use]
    pub fn done_by<'a>(&self, item: &'a Item) -> &'a str {
        if self.stands(item) != DONE {
            return "";
        }
        let done = item.trail.iter().rev().take_while(|had| self.stood(had) == DONE);
        done.last().map_or("", |had| &had.version)
    }

    /// The releases that came out with the item as it is done now and that it does not name: two people published one
    /// release at once, and each took the other's work out of it as unfinished.
    #[must_use]
    pub fn carried_by(&self, item: &Item) -> Vec<&str> {
        let said_in = self.said_in.get(&item.id).into_iter().flatten();
        let mut by: Vec<&Release> = said_in
            .filter(|id| !item.releases.contains(id) && self.in_release(item, id) == CARRIED)
            .filter_map(|id| self.release(id))
            .collect();
        by.sort_by(|a, b| a.order(b));
        by.into_iter().map(|one| one.record.id.as_str()).collect()
    }

    /// The second that a release of the project comes out when nobody names a day: now, and after every release of it
    /// that the board has as out. A machine whose clock runs ahead would put its release after those that come out
    /// later, and every mark said since them behind one said since it.
    #[must_use]
    pub fn next_out(&self, project: &str, now: Instant) -> String {
        let mut next = Instant { nanos: 0, ..now };
        for one in self
            .release_files
            .held()
            .filter(|one| one.project == project && one.is_out())
        {
            let after = Instant {
                seconds: one.at.seconds + 1,
                nanos: 0,
            };
            if after > next && after.is_sayable() {
                next = after;
            }
        }
        next.rfc3339()
    }

    /// Whether the item is done and out: a release carried it, one that it names or that took it out as unfinished, and
    /// it is to go out in no other.
    #[must_use]
    pub fn shipped(&self, item: &Item) -> bool {
        if self.stands(item) != DONE {
            return false;
        }
        let mut words = item.releases.iter().map(|id| self.in_release(item, id));
        let carried = words.clone().any(|word| word == CARRIED) || !self.carried_by(item).is_empty();
        carried && words.all(|word| [CARRIED, EARLIER, ""].contains(&word))
    }

    /// Whether the listings leave the item out: somebody said that it ended, or it is done and what it was to go out in is
    /// out with it.
    #[must_use]
    pub fn off_board(&self, item: &Item) -> bool {
        item.ended() || self.shipped(item)
    }

    /// Every list of the board that `next` leaves out and that holds an open work item or an open roadmap item, but for
    /// those whose key is in `may` (ADR 0076). Open is what nobody ended and no release carried: what is put off and
    /// what is in a hidden list are too.
    #[must_use]
    pub fn dropping<'a>(&'a self, next: &[List], may: &[String]) -> Vec<Dropped<'a>> {
        let goes = |list: &&List| by_key(next, &list.key).is_none() && !may.contains(&list.key);
        let held = |list: &'a List| {
            let mut held = Dropped {
                list,
                open: 0,
                roadmap: 0,
            };
            for item in self
                .items()
                .filter(|item| item.list == list.key && !self.off_board(item))
            {
                *(if item.is_roadmap() {
                    &mut held.roadmap
                } else {
                    &mut held.open
                }) += 1;
            }
            held
        };
        let current = self.lists.current.iter().filter(goes).map(held);
        current.filter(|held| held.open + held.roadmap > 0).collect()
    }

    /// The releases the item names that are not out.
    #[must_use]
    pub fn unreleased<'a>(&self, item: &'a Item) -> Vec<&'a str> {
        let named = item.releases.iter().map(String::as_str);
        named.filter(|id| self.in_release(item, id) == PLANNED).collect()
    }

    /// How the item is in each release that counts for it: those it names, and the latest of those that came out with it
    /// before it lost their names.
    pub(crate) fn in_releases<'a>(&'a self, item: &'a Item) -> BTreeMap<&'a str, &'static str> {
        let named = item.releases.iter().take(MAX_RELEASES_NAMED);
        let named = named.map(|id| (id.as_str(), self.in_release(item, id)));
        let mut all: BTreeMap<&str, &str> = named.filter(|(_, word)| !word.is_empty()).collect();
        let said_in = self.said_in.get(&item.id).into_iter().flatten();
        let mut lost: Vec<(&Release, &str)> = said_in
            .filter(|id| !item.releases.contains(id))
            .filter_map(|id| Some((self.release(id)?, self.in_release(item, id))))
            .filter(|(_, word)| [CARRIED, EARLIER].contains(word))
            .collect();
        lost.sort_by(|(a, _), (b, _)| b.order(a));
        let room = MAX_RELEASES_NAMED - all.len();
        all.extend(
            lost.iter()
                .take(room)
                .map(|(one, word)| (one.record.id.as_str(), *word)),
        );
        all
    }
}
