//! What Jira answers. Nothing outside this module knows a member of Jira's, or a word of its own.
//!
//! What was seen of a real Jira is in section 12 of `.context/plans/jira-sync.md`. A member that is missing or `null` is as good
//! as empty, and an error names no text of an answer.
//!
//! What may not be here is dropped where the answer is read, so that nothing behind this module can show it: an issue that only some may
//! read, but for its number; the text of a comment for some only; a mail address. An issue that is left out can still be named by another
//! one, which then has its key alone. The history is not read at all: Jira keeps in it what a comment said that somebody deleted.

use std::collections::{BTreeMap, BTreeSet};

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

pub mod names;
pub mod text;
pub mod way;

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
/// A work item names at most so many releases.
const MOST_RELEASES: usize = 8;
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
    /// All its issues, in pages.
    pub issues: &'a [&'a str],
    /// The comments of an issue, by its id, that did not come with it: the newest 20 do.
    pub comments: &'a [(&'a str, &'a str)],
}

/// One of those answers; the number is the page's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Space,
    Statuses,
    Versions(usize),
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

/// What the releases of a space are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Versions,
    Epics,
}

/// What the team's owner settled for the space.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    /// None: as the space has it now.
    pub out: Option<Out>,
    /// The ids of the statuses that end work which is not going to be done.
    pub dropped: BTreeSet<String>,
}

/// A space, as it comes here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Space {
    pub board: SourceBoard,
    /// What stands with each card beside its text, by its id.
    pub beside: BTreeMap<String, Beside>,
    pub releases: Vec<Release>,
    pub out: Option<Out>,
    /// The highest number that an issue there has, also of those that do not come.
    pub highest: i64,
    pub stays: Stays,
    pub uses: BTreeSet<Uses>,
    /// How many fields that a company made say something of an issue that comes. They have no place here either.
    pub own_fields: usize,
}

/// What Jira says of an issue beside its text. It is changed at Jira alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beside {
    /// The whole key, such as `QUAY-41`.
    pub key: String,
    /// The status it has there, where the list here is one for several.
    pub status: String,
    /// How it ended, where that is another word than the status.
    pub resolution: String,
    /// A day, such as `2027-01-09`.
    pub due: String,
    pub priority: String,
    /// What it is a part of.
    pub part_of: Option<Other>,
    /// Jira's own words for each link, such as "is blocked by".
    pub linked: Vec<(String, Other)>,
    /// Whoever reported it, where somebody else made it.
    pub reported_by: String,
    /// The names of its versions past the most that a work item can name.
    pub more_versions: Vec<String>,
    /// Whether all of its text came, so that ours can go back.
    pub is_text_whole: bool,
}

/// Another issue. It has a title only where it may come itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Other {
    pub id: String,
    pub key: String,
    pub title: Option<String>,
    pub link: String,
}

/// An epic or a version that is not out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub is: Out,
    pub id: String,
    /// The name that it has here, and the whole one.
    pub name: String,
    pub whole: String,
    /// An epic's key.
    pub key: String,
    pub text: String,
    /// None for a version where the space has no page for it.
    pub link: Option<String>,
    /// The day on which it is to come out, where Jira has one.
    pub day: String,
    /// The ids of the cards that go out in it.
    pub cards: Vec<String>,
}

/// How much stays there, by its reason. What is finished is among the cards, and says so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stays {
    /// Issues that only some may read, of those that this account can.
    pub for_some: usize,
    /// How many issues Jira does not show to this account, at most.
    pub hidden: usize,
    /// Of what goes on: epics that are no release and no tag, and issues of a level above them.
    pub epics: usize,
    pub above: usize,
    /// The types of those above, by their names there.
    pub above_are: BTreeSet<String>,
    /// Of the issues that come: comments that only some may read, then those that no active account of a person wrote.
    pub notes_for_some: usize,
    pub notes_of_others: usize,
    /// Texts of issues that lost something on the way here.
    pub not_whole: usize,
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
// Another issue, as one names it. Its title comes with it, whoever may read that one, and has no member here.
members!(Linked {
    id: String,
    key: String
});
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
    out: Out,
    versions: &BTreeMap<&str, &Version>,
    settled: &Settled,
    at: Instant,
) -> Stands {
    if !fields.status.is_done() {
        return Stands::Open;
    }
    if settled.dropped.contains(&fields.status.id) {
        return Stands::Dropped;
    }
    let is_long_ago = instant(&fields.since).is_some_and(|since| since.seconds + DAYS * 86_400 <= at.seconds);
    // By the list of versions: an issue says later that one is out. One that is gone from it counts for nothing.
    let is_ahead = |version: &Version| {
        versions
            .get(version.id.as_str())
            .is_some_and(|now| now.is_ahead())
    };
    match is_long_ago && !(out == Out::Versions && fields.versions.iter().any(is_ahead)) {
        true => Stands::Done,
        false => Stands::Open,
    }
}

/// The lists: a status is one, those of one name are one, and all that end work are the last one. Beside them, where each status goes.
fn lists(types: &[Type], issues: &[Issue], settled: &Settled) -> (Vec<SourceList>, BTreeMap<String, String>) {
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
    let (mut lists, mut goes) = (Vec::<SourceList>::new(), BTreeMap::new());
    for group in ["new", "indeterminate"] {
        let is_other = |status: &Status| {
            group == "new" && !["new", "indeterminate", "done"].contains(&status.group.key.as_str())
        };
        for status in all
            .iter()
            .filter(|status| status.group.key == group || is_other(status))
        {
            let had = lists
                .iter()
                .find(|list| brigade_board::text::same_without_case(&list.name, &status.name));
            let list = had.map_or(&status.id, |list| &list.id).clone();
            if had.is_none() {
                lists.push(SourceList {
                    id: list.clone(),
                    name: status.name.clone(),
                    is_archived: false,
                });
            }
            goes.entry(status.id.clone()).or_insert(list);
        }
    }
    let done: Vec<&Status> = all.into_iter().filter(|status| status.is_done()).collect();
    let named = done.iter().find(|status| !settled.dropped.contains(&status.id));
    if let Some(named) = named.or(done.first()) {
        lists.push(SourceList {
            id: FINISHED.to_owned(),
            name: named.name.clone(),
            is_archived: false,
        });
        goes.extend(done.iter().map(|status| (status.id.clone(), FINISHED.to_owned())));
    }
    (lists, goes)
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

    /// Another issue, as an issue names it. Its title is read from itself and never from there: an issue that may not come is named so too.
    fn other(&self, id: &str, key: &str) -> Other {
        Other {
            id: id.to_owned(),
            key: key.to_owned(),
            title: self.all.get(id).map(|issue| issue.fields.title.clone()),
            link: self.link(key),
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
    fn page<'a, T: Deserialize<'a>>(text: &'a str, part: Part) -> Result<T, Unreadable> {
        serde_json::from_str(text).map_err(|error| Unreadable {
            part,
            line: error.line(),
            column: error.column(),
        })
    }
    let space: Project = page(answered.space, Part::Space)?;
    let types: Vec<Type> = page(answered.statuses, Part::Statuses)?;
    let mut versions = Vec::new();
    for (nth, text) in answered.versions.iter().enumerate() {
        versions.extend(page::<Versions>(text, Part::Versions(nth))?.values);
    }
    let (mut issues, mut own) = (Vec::new(), BTreeMap::new());
    for (nth, text) in answered.issues.iter().enumerate() {
        issues.extend(page::<IssuePage>(text, Part::Issues(nth))?.issues);
        let of = page::<OwnPage>(text, Part::Issues(nth))?.issues;
        own.extend(of.into_iter().map(|one| (one.id.clone(), one)));
    }
    let mut more: BTreeMap<&str, Vec<Note>> = BTreeMap::new();
    for (nth, (issue, text)) in answered.comments.iter().enumerate() {
        let notes = page::<Notes>(text, Part::Comments(nth))?.comments;
        more.entry(issue).or_default().extend(notes);
    }
    // One that was moved to another space since it was searched for is of a space that nobody may have opened for this team.
    let mut seen = BTreeSet::new();
    issues.retain(|issue: &Issue| {
        !space.id.is_empty() && issue.fields.project.id == space.id && seen.insert(issue.id.clone())
    });
    let highest = issues
        .iter()
        .map(|issue| number_of(&issue.key))
        .max()
        .unwrap_or_default();
    let mut stays = Stays {
        hidden: space.insight.total.saturating_sub(issues.len()),
        ..Stays::default()
    };
    let all_there = issues.len();
    issues.retain(|issue| issue.fields.level.is_none());
    stays.for_some = all_there - issues.len();
    issues.sort_by_key(|issue| number_of(&issue.key));

    let own: BTreeMap<&str, _> = { issues.iter() }
        .filter_map(|issue| Some((issue.id.as_str(), own_fields(own.get(&issue.id)?))))
        .collect();
    let mut uses: BTreeSet<Uses> = issues.iter().flat_map(|issue| issue.fields.uses()).collect();
    if own.values().any(|(_, has_sprint, _)| *has_sprint) {
        uses.insert(Uses::Sprints);
    }
    let own_fields: BTreeSet<&str> = { own.values() }
        .flat_map(|(_, _, others)| others.iter().copied())
        .collect();
    let own_fields = own_fields.len();

    let has_versions = || versions.iter().any(|one| one.is_ahead() && one.has_open_work());
    let out = settled
        .out
        .unwrap_or_else(|| if has_versions() { Out::Versions } else { Out::Epics });
    let by_id: BTreeMap<&str, &Version> = versions.iter().map(|one| (one.id.as_str(), one)).collect();
    let (lists, goes) = lists(&types, &issues, settled);
    let all = Issues {
        site: answered.site,
        all: issues.iter().map(|issue| (issue.id.as_str(), issue)).collect(),
    };

    let mut cards: Vec<(&Issue, Stands)> = { issues.iter() }
        .filter(|issue| issue.fields.is.level < 1)
        .map(|issue| (issue, stands(&issue.fields, out, &by_id, settled, at)))
        .collect();
    let nth = |issue: &Issue| {
        let list = goes.get(&issue.fields.status.id);
        lists.iter().position(|one| Some(&one.id) == list)
    };
    let rank = |issue: &Issue| own.get(issue.id.as_str()).and_then(|(rank, ..)| rank.as_deref());
    cards.sort_by_key(|(issue, _)| (nth(issue), rank(issue), number_of(&issue.key)));
    let comes: Vec<&Issue> = { cards.iter() }
        .filter(|(_, stands)| stands.is_open())
        .map(|(issue, _)| *issue)
        .collect();

    let releases = releases(&space, &versions, &comes, &all, out);
    let go_on = || issues.iter().filter(|issue| !issue.fields.status.is_done());
    let above = || go_on().filter(|issue| issue.fields.is.level > 1);
    stays.above = above().count();
    stays.above_are = above().map(|issue| issue.fields.is.name.clone()).collect();
    let used: BTreeSet<&str> = match out {
        Out::Epics => releases.iter().map(|one| one.id.as_str()).collect(),
        Out::Versions => comes
            .iter()
            .filter_map(|issue| Some(all.epic(issue)?.id.as_str()))
            .collect(),
    };
    let epics = go_on().filter(|issue| issue.fields.is.level == 1);
    stays.epics = epics.filter(|issue| !used.contains(issue.id.as_str())).count();

    // Whose texts come, and which.
    let mut said: BTreeMap<&str, Vec<&Note>> = BTreeMap::new();
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for issue in &comes {
        let mut had = BTreeSet::new();
        let later = more.get(issue.id.as_str()).into_iter().flatten();
        for note in issue.fields.notes.comments.iter().chain(later) {
            if !had.insert(&note.id) {
                continue;
            }
            if note.some.is_some() || note.is_public == Some(false) {
                stays.notes_for_some += 1;
            } else if note.author.id != account && !note.author.is_active_person() {
                stays.notes_of_others += 1;
            } else {
                said.entry(&issue.id).or_default().push(note);
                continue;
            }
            *left.entry(&issue.id).or_default() += 1;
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
    let cards: Vec<SourceCard> = { cards.iter() }
        .map(|(issue, stands)| {
            let fields = &issue.fields;
            let text = markdown(fields.text.as_deref());
            stays.not_whole += usize::from(stands.is_open() && !text.is_whole);
            let list = goes.get(&fields.status.id).cloned().unwrap_or_default();
            let mut around = around(issue, &all, &by_id, out);
            around.is_text_whole = text.is_whole;
            if list == FINISHED && lists.last().is_some_and(|list| list.name != fields.status.name) {
                around.status.clone_from(&fields.status.name);
            }
            if !fields.reporter.id.is_empty() && fields.reporter.id != fields.creator.id {
                around.reported_by = person(&fields.reporter).name;
            }
            beside.insert(issue.id.clone(), around);
            order += 1;
            let epic = all.epic(issue).filter(|_| out == Out::Versions);
            let tags = [&fields.is.name]
                .into_iter()
                .chain(epic.map(|epic| &epic.fields.title));
            let is_person = |one: &&Account| !one.id.is_empty() && one.id != account;
            SourceCard {
                id: issue.id.clone(),
                number: number_of(&issue.key),
                link: all.link(&issue.key),
                is: Is::Work,
                title: fields.title.clone(),
                text: text.text,
                list,
                order,
                stands: *stands,
                is_in_part: false,
                active: fields.updated.clone(),
                people: Some(&fields.assignee)
                    .filter(is_person)
                    .map(|one| one.id.clone())
                    .into_iter()
                    .collect(),
                labels: { tags.chain(&fields.labels) }
                    .map(|name| Label {
                        name: name.clone(),
                        colour: String::new(),
                    })
                    .collect(),
                unknown_labels: 0,
                checklists: Vec::new(),
                due: None,
                says_done: fields.status.is_done(),
                attached: Vec::new(),
                files: fields.files.len(),
                comments: { fields.notes.total }
                    .saturating_sub(left.get(issue.id.as_str()).copied().unwrap_or(0)),
                made_at: instant(&fields.created).unwrap_or_default(),
                made_by: Some(&fields.creator).filter(is_person).map(person),
                is_own: fields.creator.id == account,
            }
        })
        .collect();

    let is_shown = |one: &&&Account| {
        let is_writer = notes.iter().any(|note| note.by.id == one.id);
        let is_on = |card: &SourceCard| {
            card.stands.is_open()
                && (card.people.contains(&one.id) || card.made_by.as_ref().is_some_and(|by| by.id == one.id))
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
            lists,
            people: people.into_iter().map(person).collect(),
            former: former.into_iter().map(person).collect(),
            cards,
            notes,
            id: space.id,
            name: space.name,
            ..SourceBoard::default()
        },
        beside,
        releases,
        out: Some(out),
        highest,
        stays,
        uses,
        own_fields,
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

/// What Jira says of an issue beside its text, but for what needs the names of people and of lists.
fn around(issue: &Issue, all: &Issues<'_>, versions: &BTreeMap<&str, &Version>, out: Out) -> Beside {
    let fields = &issue.fields;
    let is_same = |a: &str, b: &str| brigade_board::text::same_without_case(a, b);
    let parent = fields.parent.as_ref().filter(|_| fields.is.level < 0);
    let link = |link: &Link| {
        let inward = link.inward.iter().map(|other| (&link.is.inward, other));
        let both = inward.chain(link.outward.iter().map(|other| (&link.is.outward, other)));
        both.map(|(words, other)| (words.clone(), all.other(&other.id, &other.key)))
            .collect::<Vec<_>>()
    };
    let ahead = fields
        .versions
        .iter()
        .filter_map(|one| versions.get(one.id.as_str()));
    let ahead = ahead.filter(|one| out == Out::Versions && one.is_ahead());
    Beside {
        key: issue.key.clone(),
        resolution: match fields.status.is_done() && !is_same(&fields.resolution.name, &fields.status.name) {
            true => fields.resolution.name.clone(),
            false => String::new(),
        },
        due: fields.due.clone(),
        priority: fields.priority.name.clone(),
        part_of: parent.map(|parent| all.other(&parent.id, &parent.key)),
        linked: fields.links.iter().flat_map(link).collect(),
        more_versions: ahead.skip(MOST_RELEASES).map(|one| one.name.clone()).collect(),
        ..Beside::default()
    }
}

/// What is still to come out, and the cards of each.
fn releases(
    space: &Project,
    versions: &[Version],
    comes: &[&Issue],
    all: &Issues<'_>,
    out: Out,
) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    let mut add = |mut release: Release, front: &str| {
        let taken: Vec<String> = releases.iter().map(|one| one.name.clone()).collect();
        release.name = names::of_release(&release.whole, front, &taken);
        releases.push(release);
    };
    match out {
        Out::Versions => {
            let ahead: BTreeSet<&str> = { versions.iter() }
                .filter(|one| one.is_ahead())
                .map(|one| one.id.as_str())
                .collect();
            for version in versions.iter().filter(|one| one.is_ahead()) {
                let is_in = |issue: &&&Issue| {
                    let its = issue
                        .fields
                        .versions
                        .iter()
                        .filter(|one| ahead.contains(one.id.as_str()));
                    its.take(MOST_RELEASES).any(|one| one.id == version.id)
                };
                let release = Release {
                    is: out,
                    id: version.id.clone(),
                    name: String::new(),
                    whole: version.name.clone(),
                    key: String::new(),
                    text: version.description.clone(),
                    // A space that a team manages itself begins without that page.
                    link: (space.style == "classic")
                        .then(|| format!("{}/projects/{}/versions/{}", all.site, space.key, version.id)),
                    day: version.day.clone(),
                    cards: comes.iter().filter(is_in).map(|issue| issue.id.clone()).collect(),
                };
                add(release, &version.id);
            }
        }
        Out::Epics => {
            let mut epics: Vec<&Issue> = all.all.values().copied().collect();
            epics.retain(|one| one.fields.is.level == 1 && !one.fields.status.is_done());
            epics.sort_by_key(|one| number_of(&one.key));
            for epic in epics {
                let its = comes
                    .iter()
                    .filter(|issue| all.epic(issue).is_some_and(|one| one.id == epic.id));
                let its: Vec<&&Issue> = its.collect();
                if its.iter().all(|issue| issue.fields.status.is_done()) {
                    continue;
                }
                let release = Release {
                    is: out,
                    id: epic.id.clone(),
                    name: String::new(),
                    whole: epic.fields.title.clone(),
                    key: epic.key.clone(),
                    text: markdown(epic.fields.text.as_deref()).text,
                    link: Some(all.link(&epic.key)),
                    day: epic.fields.due.clone(),
                    cards: its.iter().map(|issue| issue.id.clone()).collect(),
                };
                add(release, &epic.key);
            }
        }
    }
    releases
}
