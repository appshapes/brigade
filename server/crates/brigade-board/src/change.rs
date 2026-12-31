//! A change: one file of the board, read, sanitised and written.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::decisions::{DecisionFields, DecisionRef};
use crate::elsewhere::{Elsewhere, Theirs};
use crate::files::FileFields;
use crate::goesto::GoesTo;
use crate::json::{Malformed, Members};
use crate::marks::MAX_RELEASES_NAMED;
use crate::marks::MarkFields;
use crate::notes::answered;
use crate::people::Person;
use crate::place::{Place, valid_point};
use crate::projects::{Links, MAX_LINKS, ProjectFields, RequirementFields};
use crate::releases::ReleaseFields;
use crate::stands::{Wait, clean_waits, read_waits, settable};
use crate::text::{block, cut, line, same_without_case};
use crate::time::Instant;
use crate::versions::Over;

pub const VERSION: i64 = 1;
pub const MAX_CHANGE_BYTES: usize = 1 << 20;
pub const MAX_TITLE: usize = 200;
pub const MAX_DESCRIPTION: usize = 65_536;
pub const MAX_COMMENT: usize = 16_384;
pub const MAX_LISTS: usize = 24;
pub const MAX_LIST_NAME: usize = 64;
pub const MAX_LIST_KEY: usize = 32;
pub const MAX_TAGS: usize = 12;
pub const MAX_TAG: usize = 48;
pub const MAX_ITEMS: usize = 20_000;
pub const MAX_CHANGES: usize = 2000;
pub const MAX_SEQ: i64 = 999_999_999;
pub const MAX_NUMBER: i64 = 999_999_999;
pub const MAX_ROADMAP: usize = 500;
pub const MAX_LABEL: usize = 128;
const MAX_SESSION_NAME: usize = 64;

/// The kind of a roadmap item.
pub const ROADMAP: &str = "roadmap";

/// A list as a change names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListName {
    pub key: String,
    pub name: String,
}

/// Whether a list is left out of the default listing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hide {
    pub key: String,
    pub hidden: bool,
}

/// The fields of a work item a change sets; a member that is absent is left as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// The id of the assignee's person, beside its label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waits_on: Option<Vec<Wait>>,
    /// What a change from before `state` says in its place; the app writes it until it says how a work item ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roadmap: Option<String>,
    /// Where in its list the work item was put by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Which versions of the title and of the description this change was written over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over: Option<Over>,
    /// The id of the project the item is in, empty for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// What it changes of the requirements it serves, and of those it breaks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serves: Option<Links>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breaks: Option<Links>,
    /// What it changes of the releases it is to go out in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub releases: Option<Links>,
    /// Marks the work item as urgent, or takes the mark off. A reader from before work item 677 shows none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub urgent: Option<bool>,
    /// All of where the item comes from in another tool ([`crate::elsewhere`]). A reader from before work item 757 shows none
    /// of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<Elsewhere>,
    /// The board in another tool that the item is to go on too, or that it stays here alone ([`crate::goesto`]). A reader from before
    /// work item 762 shows none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goes_to: Option<GoesTo>,
}

/// One change. A board keeps all of them, so what few of them say is apart and takes no room in the others.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Change {
    pub v: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub item: String,
    pub seq: i64,
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// The id of the writer's person.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    /// What stands in its place while the writer waits for the owner's word on who they are: it leads to nobody until
    /// then, and to their person after.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub waiting_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<Box<Fields>>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Whom the comment is for, and the versions of the notes for its member that it answers.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub r#for: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub for_id: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lists: Option<Vec<ListName>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename: Option<ListName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide: Option<Hide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// All of a person, in a change of that person.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<Box<Person>>,
    /// What it sets of a project, or of a requirement, whose id is `item` ([`crate::projects`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<Box<ProjectFields>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<Box<RequirementFields>>,
    /// What it sets of a release, whose id is `item` ([`crate::releases`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<Box<ReleaseFields>>,
    /// What its writer says of the requirement ([`crate::marks`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<Box<MarkFields>>,
    /// A decision on the work item, the requirement or the project ([`crate::decisions`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<Box<DecisionFields>>,
    /// The decision that this change follows from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<DecisionRef>,
    /// That it was made in another tool ([`crate::elsewhere`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
    /// The files that it adds to the work item, takes away or puts back ([`crate::files`]). A reader from before work item 781
    /// shows none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileFields>,
    /// The file's name, the last key of the fold's order.
    #[serde(skip)]
    pub name: String,
}

/// Whether a text can be a work item's id.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether a text can be a list's key.
#[must_use]
pub fn valid_key(key: &str) -> bool {
    (1..=MAX_LIST_KEY).contains(&key.len())
        && !key.starts_with('-')
        && key.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// Whether a file's name is a change's: nine digits, thirteen, and eight hexadecimal ones.
#[must_use]
pub fn change_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 37
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            9 | 23 => *byte == b'-',
            0..=22 => byte.is_ascii_digit(),
            24..=31 => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
            _ => *byte == b".json"[at - 32],
        })
}

/// A list of names: each on one line, the empty ones and the repeats dropped, at most `most` of them.
pub fn clean_names<'a>(names: impl IntoIterator<Item = &'a str>, most: usize, longest: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = cut(line(name), longest);
        if !name.is_empty() && out.len() < most && !out.iter().any(|had| same_without_case(had, &name)) {
            out.push(name);
        }
    }
    out
}

/// The tags of a change read from the board: as they were held, then split at their commas.
pub(crate) fn clean_tags(tags: &[String]) -> Vec<String> {
    let held = clean_names(tags.iter().map(String::as_str), MAX_TAGS, MAX_TAG);
    clean_names(held.iter().flat_map(|tag| tag.split(',')), usize::MAX, MAX_TAG)
}

/// A list a reader makes something of: an empty one names nothing.
fn some<T>(list: Vec<T>) -> Option<Vec<T>> {
    (!list.is_empty()).then_some(list)
}

fn list_name(members: &Members<'_>) -> Result<ListName, Malformed> {
    Ok(ListName {
        key: members.text("key")?,
        name: members.text("name")?,
    })
}

impl Fields {
    fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        Ok(Self {
            number: members.integer("number")?,
            title: members.get("title")?,
            description: members.get("description")?,
            list: members.get("list")?,
            assignee: members.get("assignee")?,
            assignee_id: members.get("assignee_id")?,
            tags: members.texts("tags")?,
            state: members.get("state")?,
            waits_on: read_waits(members, "waits_on")?,
            closed: members.get("closed")?,
            kind: members.get("kind")?,
            roadmap: members.get("roadmap")?,
            place: members
                .get::<Members<'_>>("place")?
                .map(|place| -> Result<Place, Malformed> {
                    Ok(Place {
                        list: place.text("list")?,
                        at: place.text("at")?,
                    })
                })
                .transpose()?,
            over: members
                .get::<Members<'_>>("over")?
                .map(|over| -> Result<Over, Malformed> {
                    Ok(Over {
                        title: over.texts("title")?,
                        description: over.texts("description")?,
                        next: over.texts("next")?.unwrap_or_default(),
                    })
                })
                .transpose()?,
            project: members.get("project")?,
            serves: Links::read(members, "serves")?,
            breaks: Links::read(members, "breaks")?,
            releases: Links::read(members, "releases")?,
            urgent: members.get("urgent")?,
            elsewhere: Elsewhere::read(members, "elsewhere")?,
            goes_to: GoesTo::read(members, "goes_to")?,
        })
    }

    fn sanitize(&mut self) {
        self.number = self.number.filter(|number| (1..=MAX_NUMBER).contains(number));
        self.title = self
            .title
            .take()
            .map(|title| cut(line(&title), MAX_TITLE))
            .filter(|title| !title.is_empty());
        self.description = self
            .description
            .take()
            .map(|text| cut(block(&text), MAX_DESCRIPTION));
        if let Some(over) = &mut self.over {
            over.sanitize();
        }
        self.list = self.list.take().filter(|key| valid_key(key));
        self.assignee = self.assignee.take().map(|label| clean_label(&label));
        self.assignee_id = self.assignee_id.take().filter(|id| valid_id(id));
        self.tags = self.tags.take().map(|tags| clean_tags(&tags));
        self.state = self.state.take().filter(|state| settable(state));
        self.waits_on = self.waits_on.take().map(clean_waits);
        self.kind = self.kind.take().filter(|kind| kind.is_empty() || kind == ROADMAP);
        self.roadmap = self.roadmap.take().filter(|id| id.is_empty() || valid_id(id));
        self.project = self.project.take().filter(|id| id.is_empty() || valid_id(id));
        for links in [&mut self.serves, &mut self.breaks].into_iter().flatten() {
            links.sanitize(MAX_LINKS);
        }
        if let Some(links) = &mut self.releases {
            links.sanitize(MAX_RELEASES_NAMED);
        }
        self.elsewhere = self.elsewhere.take().and_then(Elsewhere::clean);
        self.goes_to = self.goes_to.take().and_then(GoesTo::clean);
        self.place = self
            .place
            .take()
            .filter(|place| valid_key(&place.list) && (place.at.is_empty() || valid_point(&place.at)));
    }
}

/// A member's label as a change carries it.
#[must_use]
pub fn clean_label(label: &str) -> String {
    cut(crate::text::sanitize(&line(label)), MAX_LABEL)
}

/// A session's name as a change carries it.
#[must_use]
pub fn clean_session(name: &str) -> String {
    let cut = cut(crate::text::sanitize(name), MAX_SESSION_NAME);
    cut.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Change {
    /// Reads a change of the work item `id` (of none when `id` is empty) from its file, sanitised. `None`
    /// for a file that is no change this build knows.
    #[must_use]
    pub fn read(id: &str, name: &str, bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_CHANGE_BYTES {
            return None;
        }
        let mut change = Self::decode(bytes).ok()?;
        if change.v != VERSION || !(1..=MAX_SEQ).contains(&change.seq) || change.item != id {
            return None;
        }
        name.clone_into(&mut change.name);
        change.sanitize();
        Some(change)
    }

    /// The name a text that the change wrote goes by.
    pub(crate) fn version(&self) -> &str {
        let name = self.name.strip_suffix(".json").unwrap_or(&self.name);
        name.get(name.len().saturating_sub(8)..).unwrap_or_default()
    }

    fn decode(bytes: &[u8]) -> Result<Self, Malformed> {
        let members = Members::parse(bytes)?;
        let one = |name: &str| members.get::<Members<'_>>(name);
        Ok(Self {
            v: members.integer("v")?.unwrap_or_default(),
            item: members.text("item")?,
            seq: members.integer("seq")?.unwrap_or_default(),
            at: Instant::parse(&members.text("at")?).ok_or(Malformed)?,
            by: members.text("by")?,
            session: members.text("session")?,
            by_id: members.text("by_id")?,
            waiting_id: members.text("waiting_id")?,
            set: one("set")?
                .map(|set| Fields::read(&set).map(Box::new))
                .transpose()?,
            comment: members.text("comment")?,
            r#for: members.text("for")?,
            for_id: members.text("for_id")?,
            answers: members.texts("answers")?.unwrap_or_default(),
            lists: members
                .objects("lists")?
                .iter()
                .map(list_name)
                .collect::<Result<Vec<_>, _>>()
                .map(some)?,
            rename: one("rename")?.map(|renamed| list_name(&renamed)).transpose()?,
            hide: one("hide")?
                .map(|hide| -> Result<Hide, Malformed> {
                    Ok(Hide {
                        key: hide.text("key")?,
                        hidden: hide.get("hidden")?.unwrap_or_default(),
                    })
                })
                .transpose()?,
            order: members.texts("order")?.and_then(some),
            person: one("person")?
                .map(|person| Person::read(&person).map(Box::new))
                .transpose()?,
            project: one("project")?
                .map(|set| ProjectFields::read(&set).map(Box::new))
                .transpose()?,
            requirement: one("requirement")?
                .map(|set| RequirementFields::read(&set).map(Box::new))
                .transpose()?,
            release: one("release")?
                .map(|set| ReleaseFields::read(&set).map(Box::new))
                .transpose()?,
            mark: one("mark")?
                .map(|mark| MarkFields::read(&mark).map(Box::new))
                .transpose()?,
            decision: one("decision")?
                .map(|decision| DecisionFields::read(&decision).map(Box::new))
                .transpose()?,
            decided: DecisionRef::of(&members, "decided")?,
            theirs: one("theirs")?.map(|theirs| Theirs::read(&theirs)).transpose()?,
            files: members
                .objects("files")?
                .iter()
                .map(FileFields::read)
                .collect::<Result<_, _>>()?,
            name: String::new(),
        })
    }

    /// Caps and sanitises every text, and drops what cannot be used.
    fn sanitize(&mut self) {
        self.by = clean_label(&self.by);
        self.session = clean_session(&self.session);
        if !valid_id(&self.by_id) {
            self.by_id.clear();
        }
        if !valid_id(&self.waiting_id) {
            self.waiting_id.clear();
        }
        if let Some(person) = &mut self.person {
            person.sanitize();
        }
        if let Some(project) = &mut self.project {
            project.sanitize();
        }
        if let Some(requirement) = &mut self.requirement {
            requirement.sanitize();
        }
        if let Some(release) = &mut self.release {
            release.sanitize();
        }
        self.mark = self.mark.take().and_then(|mark| mark.sanitize()).map(Box::new);
        self.decision = self
            .decision
            .take()
            .and_then(|decision| decision.clean())
            .map(Box::new);
        self.files = FileFields::clean(std::mem::take(&mut self.files));
        self.comment = cut(block(&self.comment), MAX_COMMENT);
        self.r#for = clean_label(&self.r#for);
        if !valid_id(&self.for_id) {
            self.for_id.clear();
        }
        self.answers = answered(std::mem::take(&mut self.answers));
        // Without a comment there is nothing to be for anybody.
        if self.comment.is_empty() {
            (self.r#for, self.for_id, self.answers) = (String::new(), String::new(), Vec::new());
        }
        self.sanitize_theirs();
        let mut lists: Vec<ListName> = Vec::new();
        for list in self.lists.take().unwrap_or_default() {
            let name = cut(line(&list.name), MAX_LIST_NAME);
            let taken = lists.iter().any(|had| had.key == list.key);
            if valid_key(&list.key) && !name.is_empty() && !taken && lists.len() < MAX_LISTS {
                lists.push(ListName { key: list.key, name });
            }
        }
        self.lists = some(lists);
        let mut seen = BTreeSet::new();
        let mut order = self.order.take().unwrap_or_default();
        order.retain(|id| valid_id(id) && seen.len() < MAX_ROADMAP && seen.insert(id.clone()));
        self.order = some(order);
        if let Some(renamed) = &mut self.rename {
            renamed.name = cut(line(&renamed.name), MAX_LIST_NAME);
        }
        self.rename = self
            .rename
            .take()
            .filter(|renamed| valid_key(&renamed.key) && !renamed.name.is_empty());
        self.hide = self.hide.take().filter(|hide| valid_key(&hide.key));
        if let Some(set) = &mut self.set {
            set.sanitize();
        }
    }
}
