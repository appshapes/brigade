//! What Jira answers. Nothing outside this module knows a member of Jira's, or a word of its own.
//!
//! What was seen of a real Jira is in section 12 of `.context/plans/jira-sync.md`. A member that is missing or `null` is as good
//! as empty, and an error names no text of an answer.
//!
//! What may not be here is dropped where the answer is read, so that nothing behind this module can show it: an issue that only some may
//! read, but for its number; the text of a comment for some only; a mail address. An issue that is left out can still be named by another
//! one, which then has its key alone. The history is not read at all: Jira keeps in it what a comment said that somebody deleted.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::text::same_without_case;
use brigade_board::time::Instant;
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

use crate::source::{
    Commenters, Is, Label, SourceBoard, SourceCard, SourceList, SourceNote, SourcePerson, Stands, Takes, Tool,
};
use crate::trello::or_none;

/// A struct of members that may each be missing or `null`.
macro_rules! members {
    ($name:ident { $($member:ident $(= $theirs:literal)?: $type:ty),* $(,)? }) => {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct $name {
            $($(#[serde(rename = $theirs)])? #[serde(deserialize_with = "or_none")] $member: $type,)*
        }
    };
}

pub mod asks;
pub mod names;
pub mod shape;
pub mod text;
pub mod way;

use shape::{
    Behind, End, Hung, Line, Means, NotHere, Other, ReleasesAre, SourceRelease, SourceTag, StaysThere,
};

pub const JIRA: Tool = Tool {
    key: "jira",
    name: "Jira",
    takes: Takes {
        title: 255,
        text: 32_767,
        comment: Some(32_767),
        // A text there has more in it than comes here, so each says for itself whether it came whole.
        is_text_ours_to_write: false,
        shows: |_, _, _| None,
        with_names: |_, text| text.to_owned(),
    },
};

/// How long finished work stays on the lists.
const DAYS: i64 = 14;
/// The one list for finished work.
const FINISHED: &str = "done";

/// What Jira answered of one space.
#[derive(Clone, Copy, Debug, Default)]
pub struct Answered<'a> {
    /// Where people open it, such as `https://quay.example`.
    pub site: &'a str,
    /// The space, as one of those that a search for spaces finds, with how many issues it has.
    pub space: &'a str,
    /// Its statuses, type of issue by type of issue.
    pub statuses: &'a str,
    /// Its versions with how much work each has, in pages.
    pub versions: &'a [&'a str],
    /// All its issues, in pages, each with no more of it than [`ROW`].
    pub rows: &'a [&'a str],
    /// Those that [`wanted`] names, in pages.
    pub issues: &'a [&'a str],
    /// The comments of an issue, by its id, that did not come with it: the newest 20 do.
    pub comments: &'a [(&'a str, &'a str)],
}

/// What says of an issue how it stands, and whether it may come. No more is asked for of one that stays there, so its title is not.
pub const ROW: [&str; 7] = [
    "status",
    "statuscategorychangedate",
    "issuetype",
    "project",
    "fixVersions",
    "security",
    "parent",
];

/// What is asked for of an epic: what a release or a tag has of it.
pub const EPIC: [&str; 10] = [
    "summary",
    "description",
    "duedate",
    ROW[0],
    ROW[1],
    ROW[2],
    ROW[3],
    ROW[4],
    ROW[5],
    ROW[6],
];

/// The issues of which more is asked for than their row, by their ids.
pub struct Wanted {
    /// With all that they have.
    pub cards: Vec<String>,
    /// With [`EPIC`].
    pub epics: Vec<String>,
}

/// One of those answers; the number is the page's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Space,
    Statuses,
    Versions(usize),
    Rows(usize),
    Issues(usize),
    Comments(usize),
}

/// Which answer does not read as one of Jira's, and where in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub part: Part,
    pub line: usize,
    pub column: usize,
}

/// What the team's owner settled for the space.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    /// None: as the space has it now.
    pub out: Option<ReleasesAre>,
    /// The ids of the statuses that end work which is not going to be done.
    pub dropped: BTreeSet<String>,
}

/// A space, as it comes here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Space {
    pub board: SourceBoard,
    /// The rest of each card, by its id.
    pub beside: BTreeMap<String, Beside>,
    /// What each list means, by its id.
    pub means: BTreeMap<String, Means>,
    /// The comments of the cards that stay there.
    pub stays: Vec<StaysThere>,
    /// What else stays, counted.
    pub behind: Vec<Behind>,
    /// Each one that was read, also those that are out. An epic is one only where it is out or has work that goes on.
    pub releases: Vec<SourceRelease>,
    pub releases_are: Option<ReleasesAre>,
    /// Whether it has a version with work that goes on, though epics are the releases.
    pub could_be_versions: bool,
    /// The statuses that end work: those of one name are one.
    pub ends: Vec<End>,
    /// The highest number that an issue there has, also of those that do not come.
    pub highest: i64,
    /// The versions that were put away unreleased, or the epics that ended as dropped.
    pub releases_gone: Vec<String>,
    pub uses: BTreeSet<Uses>,
    /// How many fields that a company made say something of an issue. They have no place here either.
    pub more_fields: usize,
}

/// What a card has beside what every tool's card has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beside {
    /// The whole key, such as `QUAY-41`.
    pub key: String,
    pub rank: String,
    /// The type, and the epic where versions are the releases.
    pub tags: Vec<SourceTag>,
    /// The status it has there, where the list here has another name.
    pub stands_as: String,
    /// How it ended, where that is another word than the status.
    pub ended_as: String,
    pub lines: Vec<Line>,
    /// The ids of its versions or of its epic, whether or not that is a release here.
    pub releases: Vec<String>,
    /// Whether something of its text did not come, so that ours cannot go back.
    pub has_lost: bool,
    /// Since when its status is in the group that it is in.
    pub stands_since: Option<Instant>,
}

/// What a space uses that has no place here. Everybody who makes an issue watches it, so watchers are none of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uses {
    Sprints,
    Estimates,
    LoggedTime,
    Components,
    /// The versions that an issue was found in.
    FoundIn,
    Votes,
    /// Named of every space: nobody asks whether there are any.
    WebLinks,
}

members!(Project { id: String, key: String, name: String, style: String, private = "isPrivate": bool, insight: Insight });
members!(Insight { total = "totalIssueCount": usize });
members!(Type { id: String, name: String, level = "hierarchyLevel": i64, statuses: Vec<Status> });
members!(Status { id: String, name: String, group = "statusCategory": Group });
members!(Group { key: String });
members!(Versions { values: Vec<Version> });
members!(Version {
    id: String,
    name: String,
    description: String,
    archived: bool,
    released: bool,
    day = "releaseDate": String,
    work = "issuesStatusForFixVersion": Work,
});
members!(Work { unmapped: usize, to_do = "toDo": usize, doing = "inProgress": usize });
members!(IssuePage { issues: Vec<Issue> });
members!(Issue {
    id: String,
    key: String,
    fields: Fields
});
members!(Fields {
    title = "summary": String,
    text = "description": Option<Box<RawValue>>,
    status: Status,
    since = "statuscategorychangedate": String,
    resolution: Named,
    is = "issuetype": Type,
    project: Project,
    versions = "fixVersions": Vec<Version>,
    found_in = "versions": Vec<Named>,
    labels: Vec<String>,
    priority: Named,
    due = "duedate": String,
    creator: Account,
    reporter: Account,
    assignee: Account,
    parent: Option<Linked>,
    links = "issuelinks": Vec<Link>,
    notes = "comment": Notes,
    files = "attachment": Vec<serde::de::IgnoredAny>,
    level = "security": Option<serde::de::IgnoredAny>,
    components: Vec<Named>,
    votes: Votes,
    estimate = "timeoriginalestimate": Option<f64>,
    spent = "timespent": Option<f64>,
    created: String,
    updated: String,
});
members!(Named { name: String });
members!(Votes { votes: usize });
// A mail address can be with it, and has no member here.
members!(Account { id = "accountId": String, name = "displayName": String, active: bool, is = "accountType": String });
// Another issue, as one names it. Its title comes with it, whoever may read that one: see `Issues::other`.
members!(Linked {
    id: String,
    key: String,
    fields: Titled
});
members!(Titled { title = "summary": String });
members!(Link { is = "type": Words, inward = "inwardIssue": Option<Linked>, outward = "outwardIssue": Option<Linked> });
members!(Words {
    inward: String,
    outward: String
});
members!(Notes { comments: Vec<Note>, total: usize });
members!(Note {
    id: String,
    author: Account,
    body: Option<Box<RawValue>>,
    created: String,
    updated: String,
    some = "visibility": Option<serde::de::IgnoredAny>,
    is_public = "jsdPublic": Option<bool>,
});

/// The members of an issue under the names that a company's Jira has for them.
#[derive(Deserialize)]
struct OwnPage {
    #[serde(default, deserialize_with = "or_none")]
    issues: Vec<Own>,
}
// Each is read by itself, so that one which cannot be read stops no other.
members!(Own { id: String, fields: BTreeMap<String, Box<RawValue>> });

/// A time as Jira writes it, `2026-12-31T18:21:11.806-0500`: no colon is in its offset.
fn instant(text: &str) -> Option<Instant> {
    let has_none = |at: usize| {
        let (sign, digits) = (text.as_bytes().get(at), text.get(at + 1..));
        matches!(sign, Some(b'+' | b'-')) && digits.is_some_and(|all| all.bytes().all(|b| b.is_ascii_digit()))
    };
    match text.len().checked_sub(5).filter(|at| has_none(*at)) {
        Some(at) => Instant::parse(&format!("{}:{}", &text[..at + 3], &text[at + 3..])),
        None => Instant::parse(text),
    }
}

/// The number in a key: `QUAY-41` has 41.
fn number_of(key: &str) -> i64 {
    let digits = key.rsplit_once('-').map_or("", |(_, digits)| digits);
    digits.parse().unwrap_or_default()
}

impl Status {
    fn is_done(&self) -> bool {
        self.group.key == "done"
    }

    /// Whether the team's owner said of it that it ends work which is not going to be done.
    fn is_dropped(&self, ends: &[End]) -> bool {
        let is_it = |end: &End| end.is_dropped && same_without_case(&end.name, &self.name);
        self.is_done() && ends.iter().any(is_it)
    }
}

impl Version {
    /// Whether work can still go out in it.
    fn is_ahead(&self) -> bool {
        !self.released && !self.archived
    }

    fn has_open_work(&self) -> bool {
        self.work.unmapped + self.work.to_do + self.work.doing > 0
    }
}

impl Account {
    /// Whether what it wrote comes here: customers, programs and accounts that are closed have none of it.
    fn is_active_person(&self) -> bool {
        self.active && self.is == "atlassian"
    }
}

/// How an issue stands, from what is so at Jira now: finished work is off the lists after 14 days, and once each of its versions was
/// released where versions are what comes out. One of which Jira does not say since when it is finished is rather shown than lost.
fn stands(
    fields: &Fields,
    out: ReleasesAre,
    versions: &BTreeMap<&str, &Version>,
    ends: &[End],
    at: Instant,
) -> Stands {
    if !fields.status.is_done() {
        return Stands::Open;
    }
    if fields.status.is_dropped(ends) {
        return Stands::Dropped;
    }
    let is_long_ago = instant(&fields.since).is_some_and(|since| since.seconds + DAYS * 86_400 <= at.seconds);
    // By the list of versions: an issue says later that one is out. One that is gone from it counts for nothing.
    let is_ahead = |version: &Version| {
        versions
            .get(version.id.as_str())
            .is_some_and(|now| now.is_ahead())
    };
    match is_long_ago && !(out == ReleasesAre::Versions && fields.versions.iter().any(is_ahead)) {
        true => Stands::Done,
        false => Stands::Open,
    }
}

/// The lists of a space.
struct Lists {
    all: Vec<SourceList>,
    /// By the list's id.
    means: BTreeMap<String, Means>,
    /// The id of the list that each status goes to.
    goes: BTreeMap<String, String>,
    ends: Vec<End>,
}

/// A status is a list, those of one name are one, and all that end work are the last one. Where an epic is a release, its own statuses end
/// work too, and are no list.
fn lists(types: &[Type], issues: &[Issue], settled: &Settled, out: ReleasesAre) -> Lists {
    let above: BTreeSet<&str> = { issues.iter() }
        .filter(|issue| issue.fields.is.level > 0)
        .map(|issue| issue.fields.is.id.as_str())
        .collect();
    let told = { types.iter() }
        .filter(|one| !above.contains(one.id.as_str()))
        .flat_map(|one| &one.statuses);
    // One that somebody made since the statuses were read.
    let used = issues.iter().filter(|issue| issue.fields.is.level <= 0);
    let all: Vec<&Status> = told.chain(used.map(|issue| &issue.fields.status)).collect();
    let mut lists = Lists {
        all: Vec::new(),
        means: BTreeMap::new(),
        goes: BTreeMap::new(),
        ends: Vec::new(),
    };
    for means in [Means::New, Means::InProgress] {
        let is_such = |status: &Status| match status.group.key.as_str() {
            "indeterminate" => means == Means::InProgress,
            "done" => false,
            _ => means == Means::New,
        };
        for status in all.iter().filter(|status| is_such(status)) {
            let had = { lists.all.iter() }.find(|list| same_without_case(&list.name, &status.name));
            let list = had.map_or(&status.id, |list| &list.id).clone();
            if had.is_none() {
                lists.add(&list, &status.name, means);
            }
            lists.goes.entry(status.id.clone()).or_insert(list);
        }
    }
    for status in all.iter().filter(|status| status.is_done()) {
        lists.goes.insert(status.id.clone(), FINISHED.to_owned());
    }
    let is_epics = |one: &&Type| {
        { issues.iter() }.any(|issue| issue.fields.is.level == 1 && issue.fields.is.id == one.id)
    };
    let of_epics = types.iter().filter(is_epics).flat_map(|one| &one.statuses);
    let used = issues.iter().filter(|issue| issue.fields.is.level == 1);
    let of_epics = of_epics.chain(used.map(|issue| &issue.fields.status));
    let of_epics = of_epics.filter(|_| out == ReleasesAre::Epics);
    for status in { all.iter().copied().chain(of_epics) }.filter(|status| status.is_done()) {
        let is_dropped = settled.dropped.contains(&status.id);
        match { lists.ends.iter_mut() }.find(|end| same_without_case(&end.name, &status.name)) {
            Some(end) => end.is_dropped |= is_dropped,
            None => lists.ends.push(End {
                id: status.id.clone(),
                name: status.name.clone(),
                is_dropped,
            }),
        }
    }
    let of_cards = |end: &&End| {
        { all.iter() }.any(|status| status.is_done() && same_without_case(&status.name, &end.name))
    };
    let mut named = lists.ends.iter().filter(of_cards);
    let first = named.clone().next();
    if let Some(name) = { named.find(|end| !end.is_dropped) }
        .or(first)
        .map(|end| end.name.clone())
    {
        lists.add(FINISHED, &name, Means::Done);
    }
    lists
}

impl Lists {
    fn add(&mut self, id: &str, name: &str, means: Means) {
        self.means.insert(id.to_owned(), means);
        self.all.push(SourceList {
            id: id.to_owned(),
            name: name.to_owned(),
            is_archived: false,
        });
    }
}

/// The rank of an issue, which is in one of the fields that a Jira numbers by itself. Beside it, whether it has a sprint, and the others of
/// them that say something.
fn own_fields(issue: &Own) -> (Option<String>, bool, Vec<&str>) {
    let is_rank = |text: &str| {
        let parts = text.split_once('|').filter(|(bucket, _)| bucket.len() == 1);
        let rank = parts.and_then(|(_, rank)| rank.split_once(':'));
        rank.is_some_and(|(rank, _)| !rank.is_empty() && rank.bytes().all(|b| b.is_ascii_alphanumeric()))
    };
    let is_sprint = |value: &Value| {
        let first = value.as_array().and_then(|all| all.first());
        first.is_some_and(|one| one.get("boardId").is_some() && one.get("state").is_some())
    };
    let value = |raw: &RawValue| serde_json::from_str::<Value>(raw.get()).unwrap_or(Value::Bool(true));
    let parent = issue.fields.get("parent").map(|parent| value(parent));
    let epic = parent.as_ref().and_then(|parent| parent.get("key"));
    let (mut rank, mut has_sprint, mut others) = (None, false, Vec::new());
    let own = issue
        .fields
        .iter()
        .filter(|(name, _)| name.starts_with("customfield_"));
    for (name, raw) in own {
        match &value(raw) {
            Value::String(is) if is_rank(is) => rank = Some(is.clone()),
            // Nothing, and what Jira itself keeps in such fields: the epic a second time, and what its own pages need.
            Value::Null | Value::Bool(false) => {}
            Value::String(text) if text.is_empty() || text == "{}" => {}
            Value::Array(all) if all.is_empty() => {}
            Value::Object(all) if all.is_empty() || all.contains_key("showField") => {}
            value if Some(value) == epic => {}
            value if is_sprint(value) => has_sprint = true,
            _ => others.push(name.as_str()),
        }
    }
    (rank, has_sprint, others)
}

impl Fields {
    /// What it uses of what Jira has in every space.
    fn uses(&self) -> impl Iterator<Item = Uses> {
        let is_some = |amount: Option<f64>| amount.is_some_and(|amount| amount > 0.0);
        let all = [
            (is_some(self.estimate), Uses::Estimates),
            (is_some(self.spent), Uses::LoggedTime),
            (!self.components.is_empty(), Uses::Components),
            (!self.found_in.is_empty(), Uses::FoundIn),
            (self.votes.votes > 0, Uses::Votes),
        ];
        all.into_iter().filter(|(is, _)| *is).map(|(_, uses)| uses)
    }
}

/// The issues that may come, by their ids.
struct Issues<'a> {
    site: &'a str,
    all: BTreeMap<&'a str, &'a Issue>,
}

impl<'a> Issues<'a> {
    fn link(&self, key: &str) -> String {
        format!("{}/browse/{key}", self.site)
    }

    /// Another issue, as an issue names it. It has a title only where it is one of ours: one that may not come is named with its title too.
    fn other(&self, one: &Linked) -> Other {
        let title = self.all.get(one.id.as_str()).map(|issue| &issue.fields.title);
        Other {
            id: one.id.clone(),
            key: one.key.clone(),
            // Of one that stays there no title was asked for, and this is it.
            title: title.map(|own| if own.is_empty() { &one.fields.title } else { own }.clone()),
            link: self.link(&one.key),
        }
    }

    /// The epic that an issue belongs to, or that the issue belongs to which it is a part of.
    fn epic(&self, issue: &Issue) -> Option<&'a Issue> {
        let above = |issue: &Issue| self.all.get(issue.fields.parent.as_ref()?.id.as_str()).copied();
        let first = above(issue)?;
        let epic = if first.fields.is.level < 1 {
            above(first)?
        } else {
            first
        };
        (epic.fields.is.level == 1).then_some(epic)
    }
}

fn page<'a, T: Deserialize<'a>>(text: &'a str, part: Part) -> Result<T, Unreadable> {
    serde_json::from_str(text).map_err(|error| Unreadable {
        part,
        line: error.line(),
        column: error.column(),
    })
}

/// What is read of a space before the whole of any issue.
struct Begun {
    space: Project,
    types: Vec<Type>,
    versions: Vec<Version>,
    /// Each issue once, as its row has it.
    rows: Vec<Issue>,
}

impl Begun {
    fn of(answered: &Answered<'_>) -> Result<Self, Unreadable> {
        let space: Project = page(answered.space, Part::Space)?;
        let types = page(answered.statuses, Part::Statuses)?;
        let mut versions = Vec::new();
        for (nth, text) in answered.versions.iter().enumerate() {
            versions.extend(page::<Versions>(text, Part::Versions(nth))?.values);
        }
        let mut rows = Vec::new();
        for (nth, text) in answered.rows.iter().enumerate() {
            rows.extend(page::<IssuePage>(text, Part::Rows(nth))?.issues);
        }
        let mut seen = BTreeSet::new();
        rows.retain(|issue: &Issue| space.has(issue) && seen.insert(issue.id.clone()));
        Ok(Self {
            space,
            types,
            versions,
            rows,
        })
    }

    fn has_versions(&self) -> bool {
        { self.versions.iter() }.any(|one| one.is_ahead() && one.has_open_work())
    }

    fn out(&self, settled: &Settled) -> ReleasesAre {
        settled.out.unwrap_or(match self.has_versions() {
            true => ReleasesAre::Versions,
            false => ReleasesAre::Epics,
        })
    }
}

impl Project {
    /// Whether an issue is in it. One that was moved away since it was searched for is in a space that nobody may have opened for this team.
    fn has(&self, issue: &Issue) -> bool {
        !self.id.is_empty() && issue.fields.project.id == self.id
    }
}

/// Whether more of an issue is read than its row: of one that comes, and of an epic, which can be a release.
fn is_read(
    fields: &Fields,
    out: ReleasesAre,
    versions: &BTreeMap<&str, &Version>,
    ends: &[End],
    at: Instant,
) -> bool {
    let comes = || match fields.is.level {
        1 => true,
        level => level < 1 && stands(fields, out, versions, ends, at).is_open(),
    };
    fields.level.is_none() && comes()
}

/// Which issues are to be read, by the rows of all.
///
/// # Errors
/// For an answer that is none of Jira's.
pub fn wanted(answered: &Answered<'_>, settled: &Settled, at: Instant) -> Result<Wanted, Unreadable> {
    let begun = Begun::of(answered)?;
    let versions: BTreeMap<&str, &Version> = { begun.versions.iter() }
        .map(|one| (one.id.as_str(), one))
        .collect();
    let out = begun.out(settled);
    let ends = lists(&begun.types, &begun.rows, settled, out).ends;
    let those = { begun.rows.iter() }.filter(|row| is_read(&row.fields, out, &versions, &ends, at));
    let (epics, cards): (Vec<&Issue>, Vec<&Issue>) = those.partition(|row| row.fields.is.level == 1);
    let ids = |of: Vec<&Issue>| of.into_iter().map(|row| row.id.clone()).collect();
    Ok(Wanted {
        cards: ids(cards),
        epics: ids(epics),
    })
}

/// Reads what Jira answered of one space. `account` is the id of the account that asked. `at` is when it was asked.
///
/// # Errors
/// For an answer that is none of Jira's.
pub fn read(
    answered: &Answered<'_>,
    account: &str,
    settled: &Settled,
    at: Instant,
) -> Result<Space, Unreadable> {
    let begun = Begun::of(answered)?;
    let (out, has_versions) = (begun.out(settled), begun.has_versions());
    let Begun {
        space,
        types,
        versions,
        rows,
    } = begun;
    let (mut whole, mut own) = (BTreeMap::new(), BTreeMap::new());
    for (nth, text) in answered.issues.iter().enumerate() {
        let issues = page::<IssuePage>(text, Part::Issues(nth))?.issues;
        whole.extend(issues.into_iter().map(|one| (one.id.clone(), one)));
        let of = page::<OwnPage>(text, Part::Issues(nth))?.issues;
        own.extend(of.into_iter().map(|one| (one.id.clone(), one)));
    }
    let mut more: BTreeMap<&str, Vec<Note>> = BTreeMap::new();
    for (nth, (issue, text)) in answered.comments.iter().enumerate() {
        let notes = page::<Notes>(text, Part::Comments(nth))?.comments;
        more.entry(issue).or_default().extend(notes);
    }
    let highest = rows.iter().map(|row| number_of(&row.key)).max();
    let highest = highest.unwrap_or_default();
    let hidden = space.insight.total.saturating_sub(rows.len());
    // The whole one is the newer.
    let issues = rows.into_iter().map(|row| whole.remove(&row.id).unwrap_or(row));
    let (mut issues, for_some): (Vec<Issue>, Vec<Issue>) =
        { issues.filter(|issue| space.has(issue)) }.partition(|issue| issue.fields.level.is_none());
    let for_some = for_some.len();
    issues.sort_by_key(|issue| number_of(&issue.key));
    let by_id: BTreeMap<&str, &Version> = versions.iter().map(|one| (one.id.as_str(), one)).collect();
    let lists = lists(&types, &issues, settled, out);
    // One that is not there any more when it was to be read whole.
    issues
        .retain(|issue| own.contains_key(&issue.id) || !is_read(&issue.fields, out, &by_id, &lists.ends, at));

    let own: BTreeMap<&str, _> = { issues.iter() }
        .filter_map(|issue| Some((issue.id.as_str(), own_fields(own.get(&issue.id)?))))
        .collect();
    let all = Issues {
        site: answered.site,
        all: issues.iter().map(|issue| (issue.id.as_str(), issue)).collect(),
    };

    let cards = issues.iter().filter(|issue| issue.fields.is.level < 1);
    let (mut comes, finished): (Vec<&Issue>, Vec<&Issue>) =
        cards.partition(|issue| stands(&issue.fields, out, &by_id, &lists.ends, at).is_open());
    let nth = |issue: &Issue| {
        let list = lists.goes.get(&issue.fields.status.id);
        lists.all.iter().position(|one| Some(&one.id) == list)
    };
    let rank = |issue: &Issue| own.get(issue.id.as_str()).and_then(|(rank, ..)| rank.as_deref());
    comes.sort_by_key(|issue| (nth(issue), rank(issue), number_of(&issue.key)));
    let mut uses: BTreeSet<Uses> = comes.iter().flat_map(|issue| issue.fields.uses()).collect();
    let of_those = || comes.iter().filter_map(|issue| own.get(issue.id.as_str()));
    if of_those().any(|(_, has_sprint, _)| *has_sprint) {
        uses.insert(Uses::Sprints);
    }
    uses.insert(Uses::WebLinks);
    let more_fields: BTreeSet<&str> = of_those()
        .flat_map(|(_, _, others)| others.iter().copied())
        .collect();
    let more_fields = more_fields.len();

    let (releases, releases_gone) = releases(&space, &versions, &comes, &all, &lists.ends, out);
    let go_on = || issues.iter().filter(|issue| !issue.fields.status.is_done());
    let above: Vec<&Issue> = go_on().filter(|issue| issue.fields.is.level > 1).collect();
    let used: BTreeSet<&str> = match out {
        ReleasesAre::Epics => releases.iter().map(|one| one.id.as_str()).collect(),
        ReleasesAre::Versions => { comes.iter() }
            .filter_map(|issue| Some(all.epic(issue)?.id.as_str()))
            .collect(),
    };
    let epics = go_on().filter(|issue| issue.fields.is.level == 1);
    let epics = epics.filter(|issue| !used.contains(issue.id.as_str())).count();
    let types: BTreeSet<&str> = above.iter().map(|issue| issue.fields.is.name.as_str()).collect();
    let behind = [
        (for_some, Behind::ForSome(for_some)),
        (hidden, Behind::Hidden(hidden)),
        (finished.len(), Behind::Finished(finished.len())),
        (epics, Behind::Epics(epics)),
        (
            above.len(),
            Behind::AboveEpics {
                count: above.len(),
                types: types.into_iter().map(str::to_owned).collect(),
            },
        ),
    ];
    let behind = behind.into_iter().filter(|(count, _)| *count > 0);

    // Whose texts come, and which.
    let mut said: BTreeMap<&str, Vec<&Note>> = BTreeMap::new();
    let mut stays = Vec::new();
    for issue in &comes {
        let mut had = BTreeSet::new();
        // Those that were asked for by themselves are the newer: one can be for some only since.
        let later = more.get(issue.id.as_str()).into_iter().flatten();
        for note in later.chain(&issue.fields.notes.comments) {
            if !had.insert(&note.id) {
                continue;
            }
            let why = if note.some.is_some() || note.is_public == Some(false) {
                NotHere::ForSome
            } else if note.author.id != account && !note.author.is_active_person() {
                NotHere::NoActivePerson
            } else {
                said.entry(&issue.id).or_default().push(note);
                continue;
            };
            stays.push(StaysThere {
                id: note.id.clone(),
                card: issue.id.clone(),
                is: Hung::Note,
                why,
            });
        }
    }
    let mut people: Vec<&Account> = Vec::new();
    let mut seen = BTreeSet::from(["", account]);
    let mut by_number = comes.clone();
    by_number.sort_by_key(|issue| number_of(&issue.key));
    for issue in by_number {
        let fields = &issue.fields;
        let writers = { said.get(issue.id.as_str()).into_iter().flatten() }.map(|note| &note.author);
        let of_it = [&fields.creator, &fields.reporter, &fields.assignee]
            .into_iter()
            .chain(writers);
        people.extend(of_it.filter(|one| seen.insert(&one.id)));
    }
    let named: Vec<(&str, &str)> = { people.iter() }
        .map(|one| (one.id.as_str(), one.name.as_str()))
        .collect();
    let names = names::of_people(&named);
    let person = |one: &Account| SourcePerson {
        id: one.id.clone(),
        name: names.get(&one.id).cloned().unwrap_or_default(),
        // Jira has none, and what stands here is shown.
        username: String::new(),
    };

    let mut notes = Vec::new();
    for (issue, all) in &said {
        notes.extend(all.iter().map(|note| {
            let (made, changed) = (instant(&note.created), instant(&note.updated));
            SourceNote {
                id: note.id.clone(),
                card: (*issue).to_owned(),
                by: person(&note.author),
                is_own: note.author.id == account,
                at: made.unwrap_or_default(),
                changed_at: changed.filter(|_| changed != made),
                text: markdown(note.body.as_deref()).text,
            }
        }));
    }
    notes.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));

    let mut beside = BTreeMap::new();
    let mut order = 0;
    let is_person = |one: &&Account| !one.id.is_empty() && one.id != account;
    let cards: Vec<SourceCard> = { comes.iter() }
        .map(|issue| {
            let fields = &issue.fields;
            let text = markdown(fields.text.as_deref());
            let list = lists.goes.get(&fields.status.id).cloned().unwrap_or_default();
            let its = { lists.all.iter() }.find(|one| one.id == list);
            let epic = all.epic(issue);
            let tag = |name: &str, key: &str| SourceTag {
                name: name.to_owned(),
                key: key.to_owned(),
            };
            let of_epic = epic.filter(|_| out == ReleasesAre::Versions);
            let tags: Vec<SourceTag> = Some(tag(&fields.is.name, ""))
                .into_iter()
                .chain(of_epic.map(|epic| tag(&epic.fields.title, &epic.key)))
                .collect();
            let labels = tags.iter().map(|tag| &tag.name).chain(&fields.labels);
            let labels = labels.map(|name| Label {
                name: name.clone(),
                colour: String::new(),
            });
            let labels = labels.collect();
            let is_another = |word: &String| !same_without_case(word, &fields.status.name);
            let of_it = Beside {
                key: issue.key.clone(),
                rank: rank(issue).unwrap_or_default().to_owned(),
                tags,
                stands_as: { its.map(|list| &list.name).filter(|name| is_another(name)) }
                    .map(|_| fields.status.name.clone())
                    .unwrap_or_default(),
                // Jira can leave the word on an issue that was opened again.
                ended_as: Some(&fields.resolution.name)
                    .filter(|word| fields.status.is_done() && is_another(word))
                    .cloned()
                    .unwrap_or_default(),
                lines: lines(issue, &all, account),
                releases: match out {
                    ReleasesAre::Epics => epic.iter().map(|epic| epic.id.clone()).collect(),
                    ReleasesAre::Versions => fields.versions.iter().map(|one| one.id.clone()).collect(),
                },
                has_lost: !text.is_whole,
                stands_since: instant(&fields.since),
            };
            beside.insert(issue.id.clone(), of_it);
            order += 1;
            SourceCard {
                id: issue.id.clone(),
                number: number_of(&issue.key),
                link: all.link(&issue.key),
                is: Is::Work,
                title: fields.title.clone(),
                text: text.text,
                list,
                order,
                stands: Stands::Open,
                is_in_part: false,
                active: fields.updated.clone(),
                people: Some(&fields.assignee)
                    .filter(is_person)
                    .map(|one| one.id.clone())
                    .into_iter()
                    .collect(),
                labels,
                unknown_labels: 0,
                checklists: Vec::new(),
                due: None,
                says_done: fields.status.is_done(),
                attached: Vec::new(),
                files: fields.files.len(),
                comments: fields.notes.total,
                made_at: instant(&fields.created).unwrap_or_default(),
                made_by: Some(&fields.creator).filter(is_person).map(person),
                is_own: fields.creator.id == account,
            }
        })
        .collect();

    let is_shown = |one: &&&Account| {
        let is_writer = notes.iter().any(|note| note.by.id == one.id);
        let is_on = |card: &SourceCard| {
            card.people.contains(&one.id) || card.made_by.as_ref().is_some_and(|by| by.id == one.id) || {
                beside[&card.id].lines.iter()
            }
            .any(|line| matches!(line, Line::ReportedBy(id) if *id == one.id))
        };
        is_writer || cards.iter().any(is_on)
    };
    let (people, former): (Vec<&Account>, Vec<&Account>) = people
        .iter()
        .filter(is_shown)
        .copied()
        .partition(|one| one.active);
    Ok(Space {
        board: SourceBoard {
            link: all.link(&space.key),
            commenters: match space.private {
                true => Commenters::Members,
                false => Commenters::Workspace,
            },
            lists: lists.all,
            people: people.into_iter().map(person).collect(),
            former: former.into_iter().map(person).collect(),
            cards,
            notes,
            id: space.id,
            name: space.name,
            ..SourceBoard::default()
        },
        means: lists.means,
        ends: lists.ends,
        beside,
        stays,
        behind: behind.map(|(_, one)| one).collect(),
        releases,
        releases_are: Some(out),
        could_be_versions: out == ReleasesAre::Epics && has_versions,
        releases_gone,
        highest,
        uses,
        more_fields,
    })
}

fn markdown(text: Option<&RawValue>) -> text::Text {
    text.map_or_else(
        || text::Text {
            text: String::new(),
            is_whole: true,
        },
        |text| text::markdown(text.get()),
    )
}

/// What stands small under the text of an issue: each row only where it says something.
fn lines(issue: &Issue, all: &Issues<'_>, account: &str) -> Vec<Line> {
    let fields = &issue.fields;
    let some = |text: &String| Some(text.clone()).filter(|text| !text.is_empty());
    let parent = fields.parent.as_ref().filter(|_| fields.is.level < 0);
    let linked = fields.links.iter().flat_map(|link| {
        let inward = link.inward.iter().map(|other| (&link.is.inward, other));
        let both = inward.chain(link.outward.iter().map(|other| (&link.is.outward, other)));
        both.map(|(words, other)| (words.clone(), all.other(other)))
    });
    let linked: Vec<(String, Other)> = linked.collect();
    let reporter = Some(&fields.reporter.id).filter(|id| **id != fields.creator.id && *id != account);
    let rows = [
        some(&fields.due).map(Line::Due),
        some(&fields.priority.name).map(Line::Priority),
        parent.map(|parent| Line::PartOf(all.other(parent))),
        (!linked.is_empty()).then_some(Line::Linked(linked)),
        reporter.and_then(some).map(Line::ReportedBy),
    ];
    rows.into_iter().flatten().collect()
}

/// What comes out there: each version, or each epic that is out or has work that goes on. Beside it the ids of those that never will.
fn releases(
    space: &Project,
    versions: &[Version],
    comes: &[&Issue],
    all: &Issues<'_>,
    ends: &[End],
    out: ReleasesAre,
) -> (Vec<SourceRelease>, Vec<String>) {
    let day = |day: &String| Some(day.clone()).filter(|day| !day.is_empty());
    if out == ReleasesAre::Versions {
        let (gone, versions): (Vec<&Version>, Vec<&Version>) =
            versions.iter().partition(|one| one.archived && !one.released);
        let release = |version: &Version| SourceRelease {
            id: version.id.clone(),
            name: version.name.clone(),
            key: String::new(),
            text: version.description.clone(),
            // A space that a team manages itself begins without that page.
            link: (space.style == "classic")
                .then(|| format!("{}/projects/{}/versions/{}", all.site, space.key, version.id)),
            day: day(&version.day),
            is_out: version.released,
        };
        let gone = gone.into_iter().map(|one| one.id.clone()).collect();
        return (versions.into_iter().map(release).collect(), gone);
    }
    let goes_on: BTreeSet<&str> = { comes.iter() }
        .filter(|issue| !issue.fields.status.is_done())
        .filter_map(|issue| Some(all.epic(issue)?.id.as_str()))
        .collect();
    let mut epics: Vec<&Issue> = all.all.values().copied().collect();
    epics.retain(|one| one.fields.is.level == 1);
    epics.sort_by_key(|one| number_of(&one.key));
    let (gone, mut epics): (Vec<&Issue>, Vec<&Issue>) = epics
        .into_iter()
        .partition(|one| one.fields.status.is_dropped(ends));
    epics.retain(|one| one.fields.status.is_done() || goes_on.contains(one.id.as_str()));
    let release = |epic: &Issue| SourceRelease {
        id: epic.id.clone(),
        name: epic.fields.title.clone(),
        key: epic.key.clone(),
        text: markdown(epic.fields.text.as_deref()).text,
        link: Some(all.link(&epic.key)),
        day: day(&epic.fields.due),
        is_out: epic.fields.status.is_done(),
    };
    let gone = gone.into_iter().map(|one| one.id.clone()).collect();
    (epics.into_iter().map(release).collect(), gone)
}
