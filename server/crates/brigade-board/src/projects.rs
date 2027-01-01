//! What a product is to do, kept on the board: projects, and the requirements of each.
//!
//! The Go side's `projects.go` says why. A project and a requirement are each a directory of changes and fold as a work
//! item does; a text of either keeps what two people wrote at once ([`crate::versions`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::board::{Board, Extent};
use crate::change::{Change, MAX_TITLE, valid_id};
use crate::decisions::{Decision, DecisionRef, read_alone};
use crate::item::{Comment, Event, Item};
use crate::json::{Malformed, Members};
use crate::marks::{Edit, Mark, Said, correct};
use crate::people::{People, Who};
use crate::place::{HEAD, Misplaced, Spot, between, moved, point_of, valid_point};
use crate::text::{block, cut, line, same_without_case};
use crate::time::Instant;
use crate::versions::{Standing, TextVersion, Versions, clean_versions};

pub const MAX_PROJECTS: usize = 200;
pub const MAX_PROJECT_NAME: usize = 48;
pub const MAX_PROJECT_TEXT: usize = 65_536;
pub const MAX_OUT_OF_SCOPE: usize = 16_384;
pub const MAX_REQUIREMENTS: usize = 5000;
pub const MAX_LABEL_OF_REQUIREMENT: usize = 32;
pub const MAX_REQUIREMENT_TEXT: usize = 16_384;
pub const MAX_HEADING: usize = 200;
/// The requirements an item serves, and those it breaks.
pub const MAX_LINKS: usize = 24;
/// The most an item is read to serve or to break: several people who each add some at once pass [`MAX_LINKS`], and
/// are kept.
pub(crate) const MAX_LINKS_READ: usize = 240;

/// The fields of a project a change sets; a member that is absent is left as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectFields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_of_scope: Option<String>,
    /// Added by mistake, or no more: in no list, and its name is free.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dropped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over: Option<ProjectOver>,
}

/// Which versions of a project's texts a change was written over.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectOver {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_of_scope: Option<Vec<String>>,
}

/// The fields of a requirement a change sets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RequirementFields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The demand, in one line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// Its point among the project's requirements ([`crate::place`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// The id of the requirement it takes the place of once it holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    /// That the change of the demand asks for nothing else.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wording: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over: Option<RequirementOver>,
}

/// Which versions of a requirement's texts a change was written over.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RequirementOver {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Vec<String>>,
}

/// A text as it is shown, and what was written at the same time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Text {
    pub text: String,
    /// The version shown; empty for a text nobody wrote.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<TextVersion>,
    #[serde(skip)]
    pub(crate) standing: Standing,
    /// The decision that the version shown follows from. A requirement that is edited follows from what it followed
    /// from before: what asks for something else is a requirement of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<DecisionRef>,
}

/// What a project and a requirement both have.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Record {
    pub id: String,
    pub created_at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created_by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created_by_id: String,
    pub updated_at: Instant,
    pub comments: Vec<Comment>,
    pub history: Vec<Event>,
    #[serde(skip)]
    pub(crate) extent: Extent,
    /// Who made it.
    #[serde(skip)]
    pub(crate) made: Said,
    /// The decision it follows from.
    #[serde(skip)]
    pub(crate) made_from: Option<DecisionRef>,
}

impl Record {
    /// How many changes it has.
    #[must_use]
    pub fn changes(&self) -> usize {
        self.extent.changes
    }
}

/// One product with a page of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Project {
    #[serde(flatten)]
    pub record: Record,
    pub name: String,
    pub text: Text,
    pub out_of_scope: Text,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dropped: bool,
    /// Each change of its texts and its name, and of whether it is there, after the one that made it.
    #[serde(skip)]
    pub(crate) rewritten: Vec<Rewritten>,
}

/// One thing that became of a project's own name and texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rewritten {
    pub is: &'static str,
    pub decided: Option<DecisionRef>,
    pub said: Said,
}

/// What a [`Rewritten`] is, by the history's words.
fn rewritten(word: &str) -> Option<&'static str> {
    Some(match word {
        "renamed" => "renamed",
        "text changed" => "text",
        "what is out of scope changed" => "out_of_scope",
        "dropped" => "dropped",
        "taken back" => "taken_back",
        _ => return None,
    })
}

/// A change of the requirements an item names, by id: it adds and drops and never writes the whole list, so that of two
/// people who each add one at the same moment both are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Links {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drop: Vec<String>,
}

/// One thing a project must do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Requirement {
    #[serde(flatten)]
    pub record: Record,
    pub project: String,
    pub label: String,
    /// The labels it had before, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_labels: Vec<String>,
    pub title: Text,
    pub text: Text,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub heading: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub place: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub replaces: String,
    /// What was said of it, oldest first ([`crate::marks`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    #[serde(skip)]
    pub(crate) edits: Vec<Edit>,
}

pub(crate) fn one_line(text: Option<String>, most: usize) -> Option<String> {
    text.map(|text| cut(line(&text), most))
}

pub(crate) fn named(text: Option<String>, most: usize) -> Option<String> {
    one_line(text, most).filter(|text| !text.is_empty())
}

pub(crate) fn whole(text: Option<String>, most: usize) -> Option<String> {
    text.map(|text| cut(block(&text), most))
}

impl ProjectFields {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let over = members.get::<Members<'_>>("over")?;
        Ok(Self {
            name: members.get("name")?,
            text: members.get("text")?,
            out_of_scope: members.get("out_of_scope")?,
            dropped: members.get("dropped")?,
            over: over
                .map(|over| -> Result<ProjectOver, Malformed> {
                    Ok(ProjectOver {
                        text: over.texts("text")?,
                        out_of_scope: over.texts("out_of_scope")?,
                    })
                })
                .transpose()?,
        })
    }

    pub(crate) fn sanitize(&mut self) {
        self.name = named(self.name.take(), MAX_PROJECT_NAME);
        self.text = whole(self.text.take(), MAX_PROJECT_TEXT);
        self.out_of_scope = whole(self.out_of_scope.take(), MAX_OUT_OF_SCOPE);
        if let Some(over) = &mut self.over {
            clean_versions(over.text.as_mut());
            clean_versions(over.out_of_scope.as_mut());
        }
    }

    pub(crate) fn over(&self, project: &Project) -> Option<ProjectOver> {
        let over = ProjectOver {
            text: project.text.over(self.text.as_ref()),
            out_of_scope: project.out_of_scope.over(self.out_of_scope.as_ref()),
        };
        (over != ProjectOver::default()).then_some(over)
    }
}

impl RequirementFields {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let over = members.get::<Members<'_>>("over")?;
        Ok(Self {
            project: members.get("project")?,
            label: members.get("label")?,
            title: members.get("title")?,
            text: members.get("text")?,
            heading: members.get("heading")?,
            place: members.get("place")?,
            replaces: members.get("replaces")?,
            wording: members.get("wording")?.unwrap_or_default(),
            over: over
                .map(|over| -> Result<RequirementOver, Malformed> {
                    Ok(RequirementOver {
                        title: over.texts("title")?,
                        text: over.texts("text")?,
                    })
                })
                .transpose()?,
        })
    }

    pub(crate) fn sanitize(&mut self) {
        self.project = self.project.take().filter(|id| valid_id(id));
        self.label = named(self.label.take(), MAX_LABEL_OF_REQUIREMENT);
        self.title = named(self.title.take(), MAX_TITLE);
        self.text = whole(self.text.take(), MAX_REQUIREMENT_TEXT);
        self.heading = one_line(self.heading.take(), MAX_HEADING);
        self.place = self.place.take().filter(|at| valid_point(at));
        self.replaces = self.replaces.take().filter(|id| id.is_empty() || valid_id(id));
        if let Some(over) = &mut self.over {
            clean_versions(over.title.as_mut());
            clean_versions(over.text.as_mut());
        }
    }

    pub(crate) fn over(&self, requirement: &Requirement) -> Option<RequirementOver> {
        let over = RequirementOver {
            title: requirement.title.over(self.title.as_ref()),
            text: requirement.text.over(self.text.as_ref()),
        };
        (over != RequirementOver::default()).then_some(over)
    }
}

impl Links {
    pub(crate) fn read(members: &Members<'_>, name: &str) -> Result<Option<Self>, Malformed> {
        let Some(links) = members.get::<Members<'_>>(name)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            add: links.texts("add")?.unwrap_or_default(),
            drop: links.texts("drop")?.unwrap_or_default(),
        }))
    }

    pub(crate) fn sanitize(&mut self, most: usize) {
        for ids in [&mut self.add, &mut self.drop] {
            let mut clean: Vec<String> = Vec::new();
            for id in ids.drain(..) {
                if valid_id(&id) && !clean.contains(&id) && clean.len() < most {
                    clean.push(id);
                }
            }
            *ids = clean;
        }
    }

    /// Changes the list, which holds `most`, and gives the words of that: `said`, or `none` when nothing is left.
    pub(crate) fn apply(&self, had: &mut Vec<String>, most: usize, said: &str, none: &str) -> Option<String> {
        let mut now = had.clone();
        now.retain(|id| !self.drop.contains(id));
        for id in &self.add {
            if now.len() < most && !now.contains(id) {
                now.push(id.clone());
            }
        }
        if now == *had {
            return None;
        }
        *had = now;
        Some(if had.is_empty() { none } else { said }.to_owned())
    }
}

impl Text {
    /// Whether nobody ever wrote it.
    pub(crate) fn is_unwritten(&self) -> bool {
        self.version.is_empty()
    }

    /// What a change that sets the text to `text` is written over: the version shown.
    pub(crate) fn over(&self, text: Option<&String>) -> Option<Vec<String>> {
        text.map(|_| {
            let version = (!self.version.is_empty()).then(|| self.version.clone());
            version.into_iter().collect()
        })
    }
}

/// A version of a text, and the decision it follows from.
struct Following {
    version: String,
    text: String,
    from: Option<DecisionRef>,
}

/// A text while its changes are read.
#[derive(Default)]
pub(crate) struct Written {
    text: String,
    decided: Option<DecisionRef>,
    versions: Versions,
    /// Each version there has been, oldest first.
    follows: Vec<Following>,
}

impl Written {
    /// One change of the text, and what the history says of it, in words that begin with the text's own.
    pub(crate) fn write(
        &mut self,
        text: Option<&String>,
        over: Option<&Vec<String>>,
        change: &Change,
        by: &Who,
        word: &str,
        what: &mut Vec<String>,
    ) {
        let Some(is) = text else { return };
        self.decided = if change.decided.is_none() && change.requirement.is_some() {
            self.followed(is, over)
        } else {
            change.decided.clone()
        };
        self.follows.push(Following {
            version: change.version().to_owned(),
            text: is.clone(),
            from: self.decided.clone(),
        });
        if *is != self.text {
            what.push(format!("{word} changed"));
            self.text.clone_from(is);
        }
        if self.versions.write(text, over, change, by) {
            what.push(format!("{word} settled"));
        }
    }

    /// The decision that other words, written over the named versions or over all of them, follow from: that of the
    /// version with the very same words, which who settles two texts may keep, or of the latest.
    fn followed(&self, text: &str, named: Option<&Vec<String>>) -> Option<DecisionRef> {
        let is_meant = |one: &&Following| named.is_none_or(|named| named.contains(&one.version));
        let mut meant = self.follows.iter().rev().filter(is_meant).peekable();
        let latest = meant.peek().copied();
        meant
            .find(|one| one.text == text)
            .or(latest)
            .and_then(|one| one.from.clone())
    }

    pub(crate) fn told(self) -> Text {
        let (version, beside, standing) = self.versions.told();
        Text {
            text: self.text,
            version,
            beside,
            standing,
            decided: self.decided,
        }
    }
}

/// Folds what every change says beside its fields; `apply` sets the fields of one and says what changed.
pub(crate) fn record(
    dir: &str,
    id: &str,
    changes: &[&Change],
    people: &People,
    mut apply: impl FnMut(&Change, &Who) -> Vec<String>,
) -> Option<Record> {
    let first = changes.first()?;
    let creator = people.by(first);
    let mut record = Record {
        id: id.to_owned(),
        created_at: first.at,
        created_by: creator.name,
        created_by_id: creator.id,
        updated_at: Instant::NONE,
        extent: Extent::of(changes),
        made: Said::of(first, people),
        made_from: first.decided.clone(),
        ..Record::default()
    };
    for (index, change) in changes.iter().enumerate() {
        record.updated_at = record.updated_at.max(change.at);
        let by = people.by(change);
        let mut what = apply(change, &by);
        if index == 0 {
            what = vec!["created".to_owned()];
        }
        if !change.comment.is_empty() {
            record.comments.push(Comment {
                at: change.at,
                by: by.name.clone(),
                by_id: by.id.clone(),
                session: change.session.clone(),
                text: change.comment.clone(),
                theirs: change.theirs.clone(),
                ..Comment::default()
            });
            what.push("commented".to_owned());
        }
        let decision = (dir != "releases").then(|| Decision::of(change, &format!("{dir}/{id}"), people));
        if let Some((comment, said)) = decision.flatten() {
            record.comments.push(comment);
            what.push(said.to_owned());
        }
        if !what.is_empty() {
            record.history.push(Event {
                at: change.at,
                by: by.name,
                by_id: by.id,
                session: change.session.clone(),
                what: what.join("; "),
                decided: change.decided.clone(),
                theirs: change.theirs.clone(),
                files: Vec::new(),
                is_quiet: false,
            });
        }
    }
    read_alone(&mut record.comments);
    Some(record)
}

impl Project {
    /// The project its changes make; `None` while none names it.
    pub(crate) fn fold(id: &str, changes: &[&Change], people: &People) -> Option<Self> {
        let (mut name, mut dropped) = (String::new(), false);
        let (mut text, mut out_of_scope) = (Written::default(), Written::default());
        let mut all = Vec::new();
        let made = changes.first()?;
        let record = record("projects", id, changes, people, |change, by| {
            let mut what = Vec::new();
            let Some(set) = &change.project else { return what };
            if let Some(is) = set.name.as_ref().filter(|is| **is != name) {
                what.push("renamed".to_owned());
                name.clone_from(is);
            }
            let over = set.over.clone().unwrap_or_default();
            text.write(
                set.text.as_ref(),
                over.text.as_ref(),
                change,
                by,
                "text",
                &mut what,
            );
            let word = "what is out of scope";
            out_of_scope.write(
                set.out_of_scope.as_ref(),
                over.out_of_scope.as_ref(),
                change,
                by,
                word,
                &mut what,
            );
            if let Some(is) = set.dropped.filter(|is| *is != dropped) {
                dropped = is;
                what.push(if is { "dropped" } else { "taken back" }.to_owned());
            }
            if !std::ptr::eq(change, *made) {
                all.extend(
                    what.iter()
                        .filter_map(|word| rewritten(word))
                        .map(|is| Rewritten {
                            is,
                            decided: change.decided.clone(),
                            said: Said::of(change, people),
                        }),
                );
            }
            what
        })?;
        (!name.is_empty()).then(|| Self {
            record,
            name,
            text: text.told(),
            out_of_scope: out_of_scope.told(),
            dropped,
            rewritten: all,
        })
    }
}

impl Requirement {
    /// The requirement its changes make; `None` while they give it no project, no label or no demand.
    pub(crate) fn fold(id: &str, changes: &[&Change], people: &People) -> Option<Self> {
        let mut made = Self::default();
        let (mut title, mut text) = (Written::default(), Written::default());
        let record = record("requirements", id, changes, people, |change, by| {
            let mut what = Vec::new();
            if let Some((mark, words)) = Mark::of(change, by, &made.marks) {
                made.marks.push(mark);
                what.extend(words);
            }
            let Some(set) = &change.requirement else {
                return what;
            };
            let had = (title.text.clone(), text.text.clone());
            if let Some(is) = set.project.as_ref().filter(|is| **is != made.project) {
                what.push("put in another project".to_owned());
                made.project.clone_from(is);
            }
            if let Some(is) = set.label.as_ref().filter(|is| **is != made.label) {
                let was = std::mem::replace(&mut made.label, is.clone());
                if !was.is_empty() {
                    what.push(format!("relabelled from {was} to {is}"));
                    made.former_labels.push(was);
                }
            }
            let over = set.over.clone().unwrap_or_default();
            title.write(
                set.title.as_ref(),
                over.title.as_ref(),
                change,
                by,
                "demand",
                &mut what,
            );
            text.write(
                set.text.as_ref(),
                over.text.as_ref(),
                change,
                by,
                "text",
                &mut what,
            );
            let asks_otherwise = !set.wording && (&had.0, &had.1) != (&title.text, &text.text);
            if !had.0.is_empty() && asks_otherwise {
                made.edits.push(Edit {
                    version: change.version().to_owned(),
                    decided: change.decided.clone(),
                    said: Said::new(change, by),
                });
            }
            if let Some(is) = set.heading.as_ref().filter(|is| **is != made.heading) {
                what.push("put under another heading".to_owned());
                made.heading.clone_from(is);
            }
            if let Some(is) = set.place.as_ref().filter(|is| **is != made.place) {
                what.push("placed".to_owned());
                made.place.clone_from(is);
            }
            if let Some(is) = set.replaces.as_ref().filter(|is| **is != made.replaces) {
                let words = if is.is_empty() {
                    "replaces none now"
                } else {
                    "replaces another now"
                };
                what.push(words.to_owned());
                made.replaces.clone_from(is);
            }
            what
        })?;
        (made.record, made.title, made.text) = (record, title.told(), text.told());
        if made.project.is_empty() || made.label.is_empty() || made.title.text.is_empty() {
            return None;
        }
        correct(&mut made.marks);
        let mut former = Vec::new();
        for label in std::mem::take(&mut made.former_labels) {
            if label != made.label && !former.contains(&label) {
                former.push(label);
            }
        }
        made.former_labels = former;
        Some(made)
    }

    /// Where it stands among its project's: its point and then its id, as a work item. One with no point, which this
    /// writer never makes, stands behind the others.
    pub(crate) fn standing(&self) -> String {
        let at = if self.place.is_empty() { "z" } else { &self.place };
        format!("{at}{}", self.record.id)
    }
}

/// Gives the numbers of labels: one more than any that was given, and past the greatest a label has room for, which
/// nobody comes to but by typing one, the lowest that was not.
pub(crate) struct Labels {
    given: BTreeSet<i64>,
    lowest: i64,
}

const MAX_LABEL_NUMBER: i64 = 999_999_999;

impl Labels {
    pub(crate) fn next(&mut self) -> String {
        let mut next = self.given.last().copied().unwrap_or_default() + 1;
        if next > MAX_LABEL_NUMBER {
            self.lowest += 1;
            while self.given.contains(&self.lowest) {
                self.lowest += 1;
            }
            next = self.lowest;
        }
        self.given.insert(next);
        format!("R{next}")
    }
}

/// The number of a label the board gave, 0 for any other.
fn label_number(label: &str) -> i64 {
    let digits = label.strip_prefix(['R', 'r']).unwrap_or_default();
    if (1..=9).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        digits.parse().unwrap_or_default()
    } else {
        0
    }
}

pub(crate) fn first(a: &Record, b: &Record) -> std::cmp::Ordering {
    (a.created_at, &a.id).cmp(&(b.created_at, &b.id))
}

impl Board {
    /// Every project, by name, the dropped ones too.
    #[must_use]
    pub fn projects(&self) -> Vec<&Project> {
        let mut all: Vec<&Project> = self.project_files.held().collect();
        all.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| first(&a.record, &b.record)));
        all
    }

    /// Whether anybody ever made a project, or anything of one.
    #[must_use]
    pub fn has_projects(&self) -> bool {
        self.project_files.held().next().is_some() || self.requirement_files.held().next().is_some()
    }

    /// The project with that id.
    #[must_use]
    pub fn project(&self, id: &str) -> Option<&Project> {
        self.project_files.get(id)
    }

    /// The project an item is in: its own, or for a work item that says none its roadmap item's.
    #[must_use]
    pub fn project_of(&self, item: &Item) -> Option<&Project> {
        if item.project.is_empty()
            && let Some(above) = self.roadmap_of(item)
        {
            return self.project(&above.project);
        }
        self.project(&item.project)
    }

    /// Every requirement, by project and then in the page's order.
    #[must_use]
    pub fn requirements(&self) -> Vec<&Requirement> {
        let mut all: Vec<&Requirement> = self.requirement_files.held().collect();
        all.sort_by_cached_key(|one| (one.project.clone(), one.standing()));
        all
    }

    /// The point that puts a requirement at a spot among the project's others, or `None` when it stands there already.
    /// `requirement` is `None` for one that is not made yet.
    ///
    /// # Errors
    /// When the one to put it beside is not in the project, or there is no room.
    pub fn place_of(
        &self,
        requirement: Option<&Requirement>,
        project: &str,
        spot: Spot<'_>,
    ) -> Result<Option<String>, Misplaced> {
        let own = requirement.map(|one| one.record.id.as_str());
        let all = self.requirements();
        let others: Vec<&&Requirement> = all
            .iter()
            .filter(|one| one.project == project && Some(one.record.id.as_str()) != own)
            .collect();
        let of = |id: &str| others.iter().position(|one| one.record.id == id);
        let at = match spot {
            Spot::Top => 0,
            Spot::Bottom => others.len(),
            Spot::Beside(after, before) => of(after)
                .map(|at| at + 1)
                .or_else(|| of(before))
                .ok_or(Misplaced::NeighboursGone)?,
            Spot::None | Spot::Back(_) => return Err(Misplaced::NeighboursGone),
        };
        let standing = |at: Option<usize>| {
            let one = at.and_then(|at| others.get(at));
            one.map(|one| one.standing()).unwrap_or_default()
        };
        let (lo, hi) = (standing(at.checked_sub(1)), standing(Some(at)));
        if let Some(one) = requirement.filter(|one| one.project == project && !one.place.is_empty()) {
            let now = one.standing();
            if now > lo && (hi.is_empty() || now < hi) {
                return Ok(None);
            }
        }
        let end = match (lo.is_empty(), hi.is_empty()) {
            (true, true) => Some(point_of(1)),
            (true, false) => moved(&hi, HEAD, -1),
            (false, true) => moved(&lo, HEAD, 1),
            (false, false) => None,
        };
        end.or_else(|| between(&lo, &hi))
            .map(Some)
            .ok_or(Misplaced::NoRoom)
    }

    /// The requirement with that id.
    #[must_use]
    pub fn requirement(&self, id: &str) -> Option<&Requirement> {
        self.requirement_files.get(id)
    }

    /// The projects that carry that name, letter case aside, and were not dropped, the one made first in front.
    #[must_use]
    pub fn projects_named(&self, name: &str) -> Vec<&Project> {
        let all = self.project_files.held();
        let mut named: Vec<&Project> = all
            .filter(|one| !one.dropped && same_without_case(&one.name, name))
            .collect();
        named.sort_by(|a, b| first(&a.record, &b.record));
        named
    }

    /// Whether a requirement of the project carries that label, letter case aside, or carried it: a label is given
    /// once, because people cite it.
    #[must_use]
    pub fn has_label(&self, project: &str, label: &str) -> bool {
        let mut of = self.requirement_files.held().filter(|one| one.project == project);
        of.any(|one| {
            let mut labels = one.former_labels.iter().chain([&one.label]);
            labels.any(|had| same_without_case(had, label))
        })
    }

    /// The label a new requirement of the project gets.
    #[must_use]
    pub fn next_label(&self, project: &str) -> String {
        self.labels(project).next()
    }

    /// What gives the requirements of a project their labels.
    pub(crate) fn labels(&self, project: &str) -> Labels {
        let of = self.requirement_files.held().filter(|one| one.project == project);
        let numbers = of.flat_map(|one| one.former_labels.iter().chain([&one.label]));
        let given: BTreeSet<i64> = numbers.map(|label| label_number(label)).collect();
        Labels { given, lowest: 0 }
    }

    /// The requirements whose label an older one of their project carries too, in the page's order.
    #[must_use]
    pub fn label_clashes(&self) -> Vec<&Requirement> {
        let all = self.requirements();
        let older = |one: &&Requirement| {
            all.iter().any(|had| {
                had.project == one.project
                    && first(&had.record, &one.record).is_lt()
                    && same_without_case(&had.label, &one.label)
            })
        };
        all.iter().copied().filter(older).collect()
    }
}
