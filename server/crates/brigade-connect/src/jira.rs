//! What Jira answers. Nothing outside this module knows a member of Jira's, or a word of its own.
//!
//! What was seen of a real Jira is in section 12 of `.context/plans/jira-sync.md`. A member that is missing or `null` is as good
//! as empty, and an error names no text of an answer.
//!
//! What may not be here is dropped where the answer is read, so that nothing behind this module can show it: an issue that only some may
//! read, but for its number; the text of a comment for some only; a mail address. An issue that is left out can still be named by another
//! one, which then has its key alone. The history is asked for by field alone ([`history::OF`]): Jira keeps in it what a comment said that somebody
//! deleted.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::elsewhere::{STANDS_DONE, WHY_DAYS, WHY_EPIC, WHY_VERSION};
use brigade_board::text::{line, same_without_case};
use brigade_board::time::Instant;
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

use crate::back::Field as Of;
use crate::releases::{OfOneKind, ReleasesHere};
use crate::source::{
    Aside, Behind, Commenters, End, Given, Gone, GoneFiles, How, Is, Label, Line, Means, NotHere, Other,
    Piece, ReleasesAre, Row, SourceBoard, SourceCard, SourceList, SourceNote, SourcePerson, SourceRelease,
    SourceTag, Stands, StaysThere, Takes, To, Tool, Uses, Wants, Was, Way, Ways, When, Writers,
};
use crate::trello::or_none;
use crate::withheld::clean;

/// A struct of members that may each be missing or `null`.
macro_rules! members {
    ($name:ident { $($member:ident $(= $theirs:literal)?: $type:ty),* $(,)? }) => {
        #[derive(Clone, Default, Deserialize)]
        #[serde(default)]
        struct $name {
            $($(#[serde(rename = $theirs)])? #[serde(deserialize_with = "or_none")] $member: $type,)*
        }
    };
}

pub mod asks;
mod copied;
pub mod differs;
mod files;
pub mod history;
pub mod names;
pub mod places;
pub mod text;
mod tree;
pub mod way;
pub mod writes;

use names::has_address;

pub const JIRA: Tool = Tool {
    key: "jira",
    name: "Jira",
    takes: Takes {
        fields: &[
            Of::Title,
            Of::Text,
            Of::Person,
            Of::Tags,
            Of::List,
            Of::Place,
            Of::State,
        ],
        // One starts where its workflow does, and whom Jira does not let have it would keep it from being made.
        made_with: &[Of::Title, Of::Text],
        title: 255,
        text: 32_767,
        comment: Some(32_767),
        people: Given::One,
        shows: |_, _, _| None,
        with_names: |_, text| text.to_owned(),
        comes_back: writes::comes_back,
    },
    writers: Writers::AsTold,
    // Its history has the whole text, in Jira's older form of one.
    was: Was::AnotherForm,
    ended: STANDS_DONE,
    gone_files: GoneFiles::ForGood,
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
    /// What [`asks::form`] says of an issue, each by itself.
    pub forms: &'a [&'a str],
    /// The comments of an issue with a file and a comment that only some may read, by its id, as [`asks::named_in`] has them.
    pub named: &'a [(&'a str, &'a str)],
    /// Who changed what an issue says that something goes to, in pages.
    pub history: &'a [&'a str],
    /// When the space was read before, by our clock.
    pub seen: Instant,
    /// What time it is there, where Jira said it.
    pub now: Option<Instant>,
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
    /// With its title alone: what is finished there and has a copy here.
    pub aside: Vec<String>,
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
    Forms(usize),
    Named(usize),
    History(usize),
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
    /// The ids of the statuses that end work which is not going to be done. None: as their names say.
    pub dropped: Option<BTreeSet<String>>,
    /// The id of the one status that work goes to there when it ends here as done, and of the one when it ends as dropped. None: to none.
    pub to_done: Option<String>,
    pub to_dropped: Option<String>,
    /// The id of the type that work from here gets there.
    pub makes: Option<String>,
    /// Instead of what comes with the space, what was finished by then: all of it in part, and these whole, by their ids.
    pub past: Option<BTreeSet<String>>,
    /// The keys at the front of what is here ([`crate::copies::keys_here`]).
    pub copied: BTreeSet<String>,
    /// What came of its releases here by now; nothing where the space is not here yet.
    pub here: ReleasesHere,
}

/// How a status begins that ends work which is not going to be done. It is a proposal: the owner sees it before the space comes.
const DROPS: [&str; 16] = [
    "reject",
    "won't",
    "won’t",
    "wont",
    "cancel",
    "declin",
    "dropped",
    "abandon",
    "discard",
    "duplicate",
    "obsolete",
    "invalid",
    "not doing",
    "not going",
    "not needed",
    "not planned",
];

fn looks_dropped(name: &str) -> bool {
    let name = name.to_lowercase();
    DROPS.iter().any(|word| name.starts_with(word))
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
    fields: Fields,
    steps = "transitions": Option<Vec<Step>>,
});
// A step that is open from where an issue stands.
members!(Step { id: String, to: Status, has_form = "hasScreen": Option<bool>, form = "fields": Option<BTreeMap<String, Field>> });
members!(Field { name: String, required: Option<bool> });
// The same issue by itself: its steps with their forms, and its members under Jira's own names.
members!(Form {
    id: String,
    has = "fields": BTreeMap<String, Box<RawValue>>,
    steps = "transitions": Option<Vec<Step>>,
    takes = "editmeta": Editable,
});
members!(Editable { fields: BTreeMap<String, serde::de::IgnoredAny> });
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
    files = "attachment": Option<Vec<files::File>>,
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
members!(Notes { comments: Vec<Note>, total: Option<usize> });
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

    /// Whether it ends work which is not going to be done, as the team's owner said or its name does.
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

impl Note {
    fn is_for_some(&self) -> bool {
        self.some.is_some() || self.is_public == Some(false)
    }
}

impl Account {
    /// Whether what it wrote comes here, and whether it comes along: customers, programs and accounts that are closed have none of it. Who
    /// comes along has a name there as well.
    fn is_active_person(&self) -> bool {
        self.active && self.is == "atlassian"
    }
}

/// By what an issue stands as it does.
struct Judge<'a> {
    out: ReleasesAre,
    versions: BTreeMap<&'a str, &'a Version>,
    ends: &'a [End],
    here: &'a OfOneKind,
    at: Instant,
}

impl Judge<'_> {
    /// How an issue stands. Finished work is on the lists while a version of it is still to come out, where versions are what comes out, and
    /// it ends when all of them are out. Else it ends 14 days after it was finished, or earlier when its epic is out.
    /// One that was out before the space came is not waited for, nor is one that was taken back. One of which Jira does not say since when it
    /// is finished is rather shown than lost.
    fn stands(&self, issue: &Issue, epic: Option<&Issue>) -> Stands {
        self.weighs(issue, epic).0
    }

    /// The same, and why: of an issue that is finished there, what keeps it on the lists or took it off them. Empty where that is nothing
    /// but the issue itself.
    fn weighs(&self, issue: &Issue, epic: Option<&Issue>) -> (Stands, &'static str) {
        let fields = &issue.fields;
        if !fields.status.is_done() {
            return (Stands::Open, "");
        }
        if fields.status.is_dropped(self.ends) {
            return (Stands::Dropped, "");
        }
        let its = self.here.of.get(&issue.id);
        let is_in = |id: &String| its.is_some_and(|its| its.contains(id));
        // By the list of versions: an issue says later that one is out. One that is gone from it counts for nothing.
        let named = { fields.versions.iter() }.filter_map(|one| self.versions.get(one.id.as_str()));
        let (waits, is_out, is_ahead, why) = match self.out {
            ReleasesAre::Versions => (
                named
                    .clone()
                    .any(|one| one.is_ahead() && !self.here.out_once.contains(&one.id)),
                named.clone().any(|one| one.released && is_in(&one.id)),
                named.clone().any(|one| !one.released),
                WHY_VERSION,
            ),
            ReleasesAre::Epics => {
                let is_out =
                    |epic: &Issue| epic.fields.status.is_done() && !epic.fields.status.is_dropped(self.ends);
                (
                    false,
                    epic.is_some_and(|epic| is_out(epic) && is_in(&epic.id)),
                    epic.is_some_and(|epic| !is_out(epic)),
                    WHY_EPIC,
                )
            }
        };
        let is_long_ago =
            || instant(&fields.since).is_some_and(|since| since.seconds + DAYS * 86_400 <= self.at.seconds);
        match () {
            () if !waits && is_out => (Stands::Done, why),
            () if !waits && is_long_ago() => (Stands::Done, WHY_DAYS),
            () if is_ahead => (Stands::Open, why),
            () => (Stands::Open, ""),
        }
    }

    /// Whether more than its row is read of an issue: of an open one, or of a finished one among `past`.
    fn is_read(&self, issue: &Issue, epic: Option<&Issue>, past: Option<&BTreeSet<String>>) -> bool {
        let is_open = || self.stands(issue, epic).is_open();
        let level = issue.fields.is.level;
        let comes = || match past {
            _ if level == 1 => true,
            None => level < 1 && is_open(),
            Some(whole) => level < 1 && whole.contains(&issue.id) && !is_open(),
        };
        issue.fields.level.is_none() && comes()
    }
}

/// The lists of a space.
struct Lists {
    all: Vec<SourceList>,
    /// The id of the list that each status goes to.
    goes: BTreeMap<String, String>,
    ends: Vec<End>,
}

/// A status is a list, those of one name are one, and all that end work are the last one. Where an epic is a release, its own statuses end
/// work too, and are no list.
fn lists(types: &[Type], issues: &[&Issue], settled: &Settled, out: ReleasesAre) -> Lists {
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
        let is_dropped = match &settled.dropped {
            Some(ids) => ids.contains(&status.id),
            None => looks_dropped(&status.name),
        };
        match { lists.ends.iter_mut() }.find(|end| same_without_case(&end.name, &status.name)) {
            Some(end) => end.is_dropped |= is_dropped,
            None => lists.ends.push(End {
                id: status.id.clone(),
                also: Vec::new(),
                name: status.name.clone(),
                is_dropped,
                lacks: None,
            }),
        }
    }
    let ends_as = |status: &Status, name: &str| status.is_done() && same_without_case(&status.name, name);
    let of_cards: Vec<&Type> = types
        .iter()
        .filter(|one| !above.contains(one.id.as_str()))
        .collect();
    for end in &mut lists.ends {
        // Of every type, as whoever chose one may have had it from any.
        let same = types
            .iter()
            .flat_map(|one| &one.statuses)
            .filter(|status| ends_as(status, &end.name));
        let also: BTreeSet<&String> = same
            .map(|status| &status.id)
            .filter(|id| **id != end.id)
            .collect();
        end.also = also.into_iter().cloned().collect();
        let has = |one: &&&Type| one.statuses.iter().any(|status| ends_as(status, &end.name));
        let lacks = of_cards
            .iter()
            .filter(|one| !has(one))
            .map(|one| one.name.clone());
        // What was finished long ago can still be kept with a status that is gone there: no work can go to that one.
        end.lacks = of_cards.iter().any(|one| has(&one)).then(|| lacks.collect());
    }
    let is_cards = |end: &&End| all.iter().any(|status| ends_as(status, &end.name));
    let mut named = lists.ends.iter().filter(is_cards);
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
        self.all.push(SourceList {
            id: id.to_owned(),
            name: name.to_owned(),
            means: Some(means),
            ..SourceList::default()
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

/// What Jira answered of one space, kept from one look at it to the next, so that what is as it was is not asked for again.
///
/// Of an issue it has the row alone, and of an epic what [`EPIC`] asks for, because a release and a tag have that of it. An issue that stays
/// there because its copy here is not clear has its title too, which the page names.
pub struct Kept {
    space: Project,
    types: Vec<Type>,
    versions: Vec<Version>,
    /// Each issue by its id.
    issues: BTreeMap<String, Issue>,
    /// The rank of each that was read as it is now. Any other one is read before something is said of it.
    read: BTreeMap<String, String>,
    /// The title of each that is not here and has a copy here, as it is now.
    called: BTreeMap<String, String>,
    /// How many more issues Jira counted than it gave, when it gave all: less than none where its count stays behind.
    hidden: i64,
    /// How often the rows of all were read for one that is missing, and had it still.
    looked_for: u8,
    /// The epics that are a release here, that are in no row, and that Jira does not have for us in this space.
    epics_gone: BTreeSet<String>,
}

/// How often at most that is done.
const LOOKED_FOR: u8 = 5;

impl Kept {
    /// What is read of a space before the whole of any issue. Where an issue is in two of the rows, the first holds.
    ///
    /// # Errors
    /// For an answer that is none of Jira's.
    pub fn of(answered: &Answered<'_>) -> Result<Self, Unreadable> {
        let space: Project = page(answered.space, Part::Space)?;
        let types = page(answered.statuses, Part::Statuses)?;
        let mut versions = Vec::new();
        for (nth, text) in answered.versions.iter().enumerate() {
            versions.extend(page::<Versions>(text, Part::Versions(nth))?.values);
        }
        // One can be on two pages when somebody orders them between the two answers.
        let mut seen = BTreeSet::new();
        versions.retain(|version: &Version| seen.insert(version.id.clone()));
        let mut issues = BTreeMap::new();
        for (nth, text) in answered.rows.iter().enumerate() {
            for issue in page::<IssuePage>(text, Part::Rows(nth))?.issues {
                if space.has(&issue) {
                    issues.entry(issue.id.clone()).or_insert_with(|| issue.row());
                }
            }
        }
        let mut kept = Self {
            space,
            types,
            versions,
            issues,
            read: BTreeMap::new(),
            called: BTreeMap::new(),
            hidden: 0,
            looked_for: 0,
            epics_gone: BTreeSet::new(),
        };
        // The rows can have more than was counted a moment ago, and none of those is hidden.
        kept.hidden = kept.unseen().max(0);
        Ok(kept)
    }

    /// Takes in what Jira answers now. `are_all`: the rows are those of all its issues, and one that is in none of them is not there any
    /// more. Else they are those of the issues that were changed.
    ///
    /// # Errors
    /// For an answer that is none of Jira's: then it is as it was.
    pub fn takes(&mut self, answered: &Answered<'_>, are_all: bool) -> Result<(), Unreadable> {
        let now = Self::of(answered)?;
        let unseen = now.unseen();
        (self.space, self.types, self.versions) = (now.space, now.types, now.versions);
        if are_all {
            self.issues.retain(|id, _| now.issues.contains_key(id));
            self.read.retain(|id, _| now.issues.contains_key(id));
            self.called.retain(|id, _| now.issues.contains_key(id));
            // The search can be later than the count, so one that is missing is looked for some times before it counts as one that we never saw.
            let is_looked_for = unseen < self.hidden && self.looked_for < LOOKED_FOR;
            self.looked_for = if is_looked_for { self.looked_for + 1 } else { 0 };
            if !is_looked_for {
                self.hidden = unseen;
            }
        }
        for (id, row) in now.issues {
            if !are_all || self.issues.get(&id).is_none_or(|had| !had.stands_as(&row)) {
                self.read.remove(&id);
                self.called.remove(&id);
                self.issues.insert(id, row);
            }
        }
        // A status has another name, and no issue was changed by that.
        let named = self.types.iter().flat_map(|one| &one.statuses);
        let named: BTreeMap<&str, &Status> = named.map(|status| (status.id.as_str(), status)).collect();
        for issue in self.issues.values_mut() {
            if let Some(now) = named.get(issue.fields.status.id.as_str()) {
                issue.fields.status = Status::clone(now);
            }
        }
        Ok(())
    }

    /// How many issues Jira counted in it.
    #[must_use]
    pub fn total(&self) -> usize {
        self.space.insight.total
    }

    /// Whether one of the issues that are known is not there any more, by how many Jira counts.
    #[must_use]
    pub fn misses(&self) -> bool {
        self.unseen() < self.hidden
    }

    fn unseen(&self) -> i64 {
        let count = |of: usize| i64::try_from(of).unwrap_or(i64::MAX);
        count(self.total()) - count(self.issues.len())
    }

    /// The ids of the work that is finished there, also of what was read.
    #[must_use]
    pub fn finished(&self, settled: &Settled, at: Instant) -> Vec<String> {
        let whole = self.issues.keys().cloned().collect();
        let those = self.those(settled, Some(&whole), at);
        let work = those.into_iter().filter(|row| row.fields.is.level < 1);
        work.map(|row| row.id.clone()).collect()
    }

    /// Whether an issue is work in this space that we may read, as far as is known.
    #[must_use]
    pub fn has(&self, issue: &str) -> bool {
        let is_work = |row: &Issue| row.fields.level.is_none() && row.fields.is.level < 1;
        self.issues.get(issue).is_some_and(is_work)
    }

    /// Where those of `asked` went that the space does not have, by what [`asks::rows_of`] answered of them. One that it has all the same is
    /// taken in, and is there for the next look. `others` has the names of the team's other spaces by their ids: of no other one is it said that
    /// an issue is there now.
    ///
    /// # Errors
    /// For an answer that is none of Jira's.
    pub fn went(
        &mut self,
        asked: &[String],
        answered: &str,
        others: &BTreeMap<String, String>,
    ) -> Result<Vec<Gone>, Unreadable> {
        let rows = page::<IssuePage>(answered, Part::Issues(0))?.issues;
        let rows: BTreeMap<String, Issue> = rows.into_iter().map(|one| (one.id.clone(), one.row())).collect();
        let mut gone = Vec::new();
        for id in asked {
            let mut to = None;
            let how = match rows.get(id) {
                // Jira does not say whether it was deleted.
                None => How::Unreadable,
                // It is in a space of the team and goes on, and only some may read it there.
                Some(row) if row.fields.level.is_some() && others.contains_key(&row.fields.project.id) => {
                    How::ForSome
                }
                Some(row) if !self.space.has(row) => {
                    // It goes on there as work that everybody may read. The name of a space that gave no code is not ours to tell.
                    let space = others.get_key_value(&row.fields.project.id);
                    let space = space.filter(|_| row.fields.is.level < 1);
                    to = space.map(|(space, name)| (space.clone(), name.clone()));
                    How::Moved
                }
                Some(row) if row.fields.level.is_some() => How::ForSome,
                // It is no work any more, but something that work belongs to.
                Some(row) if row.fields.is.level > 0 => How::Moved,
                Some(row) => {
                    self.issues.insert(id.clone(), row.clone());
                    self.read.remove(id);
                    continue;
                }
            };
            gone.push(Gone {
                card: id.clone(),
                to,
                how,
            });
        }
        Ok(gone)
    }

    /// The epics that are a release here and that are in no row: they are asked for by themselves, because a search can leave one out.
    #[must_use]
    pub fn epics_missing(&self, settled: &Settled) -> Vec<String> {
        let ahead = settled.here.that_are(ReleasesAre::Epics).ahead.iter();
        let ahead = ahead.filter(|_| self.out(settled) == ReleasesAre::Epics);
        ahead
            .filter(|id| !self.issues.contains_key(*id))
            .cloned()
            .collect()
    }

    /// Takes in what [`asks::rows_of`] answered of those. Whether one of them is gone.
    ///
    /// # Errors
    /// For an answer that is none of Jira's.
    pub fn epics_are(&mut self, asked: &[String], answered: &str) -> Result<bool, Unreadable> {
        let rows = page::<IssuePage>(answered, Part::Issues(0))?.issues;
        for row in rows.iter().filter(|row| self.space.has(row)) {
            self.issues.insert(row.id.clone(), row.row());
        }
        let gone = asked.iter().filter(|id| !self.issues.contains_key(*id));
        self.epics_gone = gone.cloned().collect();
        Ok(!self.epics_gone.is_empty())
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

    /// What `says` finds by the rows of all: how each stands, and which epic it belongs to.
    fn judged<'a, T>(
        &'a self,
        settled: &Settled,
        at: Instant,
        says: impl FnOnce(&Judge<'_>, &Issues<'a>, Vec<&'a Issue>) -> T,
    ) -> T {
        let out = self.out(settled);
        let rows: Vec<&Issue> = self.issues.values().collect();
        let ends = lists(&self.types, &rows, settled, out).ends;
        let judge = Judge {
            out,
            versions: self.versions.iter().map(|one| (one.id.as_str(), one)).collect(),
            ends: &ends,
            here: settled.here.that_are(out),
            at,
        };
        let all = Issues {
            site: "",
            all: { rows.iter() }
                .filter(|row| row.fields.level.is_none())
                .map(|row| (row.id.as_str(), *row))
                .collect(),
        };
        says(&judge, &all, rows)
    }

    /// Those of which more than the row is read: the open ones, or the finished ones among `past`.
    fn those(&self, settled: &Settled, past: Option<&BTreeSet<String>>, at: Instant) -> Vec<&Issue> {
        self.judged(settled, at, |judge, all, rows| {
            let those = rows.into_iter();
            those
                .filter(|row| judge.is_read(row, all.epic(row), past))
                .collect()
        })
    }

    /// Has these be read again, whether somebody changed them or not.
    pub fn reads_again(&mut self, issues: &BTreeSet<String>) {
        self.read.retain(|id, _| !issues.contains(id));
    }

    /// Which issues are to be read, by the rows of all.
    #[must_use]
    pub fn wanted(&self, settled: &Settled, at: Instant) -> Wanted {
        let those = self.those(settled, settled.past.as_ref(), at);
        let those = those.into_iter().filter(|row| !self.read.contains_key(&row.id));
        let (epics, cards): (Vec<&Issue>, Vec<&Issue>) = those.partition(|row| row.fields.is.level == 1);
        let ids = |of: Vec<&Issue>| of.into_iter().map(|row| row.id.clone()).collect();
        let ended = self
            .copied(settled, at)
            .into_iter()
            .filter(|(_, stands)| !stands.is_open());
        Wanted {
            cards: ids(cards),
            epics: ids(epics),
            aside: ended.map(|(row, _)| row.id.clone()).collect(),
        }
    }
}

impl Issue {
    /// Of an issue no more than its row: what stands in it beside that is not kept, the title of the one above it neither.
    fn row(&self) -> Self {
        let has = &self.fields;
        let above = has.parent.as_ref().map(|above| Linked {
            id: above.id.clone(),
            key: above.key.clone(),
            fields: Titled::default(),
        });
        Self {
            id: self.id.clone(),
            key: self.key.clone(),
            steps: None,
            fields: Fields {
                status: has.status.clone(),
                since: has.since.clone(),
                is: has.is.clone(),
                project: has.project.clone(),
                versions: has.versions.clone(),
                level: has.level,
                parent: above,
                ..Fields::default()
            },
        }
    }

    /// What is kept of it from one look to the next: its row, and of an epic what it says itself. What is above an epic can be for some only.
    fn kept(&self) -> Self {
        let row = self.row();
        if row.fields.is.level != 1 || row.fields.level.is_some() {
            return row;
        }
        let fields = Fields {
            parent: row.fields.parent,
            ..self.fields.clone()
        };
        Self { fields, ..row }
    }

    /// Whether a row says of it what this one does.
    fn stands_as(&self, row: &Self) -> bool {
        fn of(issue: &Issue) -> (&str, &str, &str, bool, Option<&str>, BTreeSet<&str>) {
            let has = &issue.fields;
            (
                &has.status.id,
                &has.since,
                &has.is.id,
                has.level.is_some(),
                has.parent.as_ref().map(|above| above.id.as_str()),
                has.versions.iter().map(|one| one.id.as_str()).collect(),
            )
        }
        of(self) == of(row)
    }
}

impl Project {
    /// Whether an issue is in it. One that was moved away since it was searched for is in a space that nobody may have opened for this team.
    fn has(&self, issue: &Issue) -> bool {
        !self.id.is_empty() && issue.fields.project.id == self.id
    }
}

/// Which issues of a space are to be read that was not here before, by the rows of all.
///
/// # Errors
/// For an answer that is none of Jira's.
pub fn wanted(answered: &Answered<'_>, settled: &Settled, at: Instant) -> Result<Wanted, Unreadable> {
    Ok(Kept::of(answered)?.wanted(settled, at))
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
) -> Result<SourceBoard, Unreadable> {
    Kept::of(answered)?.read(answered, account, settled, at)
}

impl Kept {
    /// The space with the issues that were read now, and of the others where they stand. Of `answered` it is the site, the issues and the
    /// comments: the rest was taken in before.
    ///
    /// # Errors
    /// For an answer that is none of Jira's.
    pub fn read(
        &mut self,
        answered: &Answered<'_>,
        account: &str,
        settled: &Settled,
        at: Instant,
    ) -> Result<SourceBoard, Unreadable> {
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
        let mut forms = BTreeMap::new();
        for (nth, text) in answered.forms.iter().enumerate() {
            let form: Form = page(text, Part::Forms(nth))?;
            forms.insert(form.id.clone(), form);
        }
        let mut named: BTreeMap<&str, Vec<files::Named>> = BTreeMap::new();
        for (nth, (issue, text)) in answered.named.iter().enumerate() {
            let notes = page::<files::Names>(text, Part::Named(nth))?.comments;
            named.entry(issue).or_default().extend(notes);
        }
        let said = Said {
            answered,
            account,
            settled,
            at,
            whole,
            own,
            more,
            forms,
            named,
        };
        let hidden = self.space.insight.total.saturating_sub(self.issues.len());
        let highest = self.issues.values().map(|row| number_of(&row.key)).max();
        // The whole one is the newer.
        for issue in said.whole.values() {
            self.issues.insert(issue.id.clone(), issue.kept());
        }
        let space = &self.space;
        self.issues.retain(|_, issue| space.has(issue));
        let (mut board, missing, again) = self.board(&said, (highest.unwrap_or_default(), hidden));
        board.deeds = history::deeds(answered.history, account, answered.seen)?;
        for issue in missing {
            self.issues.remove(&issue);
        }
        if settled.past.is_none() {
            let ranks = said.own.iter();
            let ranks = ranks.map(|(id, one)| (id.clone(), own_fields(one).0.unwrap_or_default()));
            self.read.extend(ranks);
            // One that leaves the lists is read again if it ever comes back to them.
            let open = board.cards.iter().map(|card| &card.id);
            let open: BTreeSet<&String> = open.chain(board.others.iter().map(|row| &row.id)).collect();
            let issues = &self.issues;
            let is_epic = |id: &String| issues.get(id).is_some_and(|issue| issue.fields.is.level == 1);
            self.read.retain(|id, _| open.contains(id) || is_epic(id));
            for issue in &again {
                self.read.remove(issue);
            }
        }
        Ok(board)
    }
}

/// What was asked of some issues, and how it is to be read.
struct Said<'a> {
    answered: &'a Answered<'a>,
    account: &'a str,
    settled: &'a Settled,
    at: Instant,
    whole: BTreeMap<String, Issue>,
    own: BTreeMap<String, Own>,
    more: BTreeMap<&'a str, Vec<Note>>,
    forms: BTreeMap<String, Form>,
    named: BTreeMap<&'a str, Vec<files::Named>>,
}

impl Kept {
    /// The space as it comes here, and beside it the issues that were not there any more when they were to be read whole, and those of which
    /// not all files could be judged: the next look reads them again.
    fn board(
        &self,
        said: &Said<'_>,
        (highest, hidden): (i64, usize),
    ) -> (SourceBoard, Vec<String>, Vec<String>) {
        let Said {
            answered,
            account,
            settled,
            at,
            whole,
            own,
            more,
            forms,
            named,
        } = said;
        let (account, settled, at) = (*account, *settled, *at);
        let Self {
            space,
            types,
            versions,
            read,
            ..
        } = self;
        let (out, has_versions) = (self.out(settled), self.has_versions());
        let issues = self.issues.values().map(|row| whole.get(&row.id).unwrap_or(row));
        let (mut issues, for_some): (Vec<&Issue>, Vec<&Issue>) =
            issues.partition(|issue| issue.fields.level.is_none());
        issues.sort_by_key(|issue| number_of(&issue.key));
        let by_id: BTreeMap<&str, &Version> = versions.iter().map(|one| (one.id.as_str(), one)).collect();
        let lists = lists(types, &issues, settled, out);
        let judge = Judge {
            out,
            versions: by_id,
            ends: &lists.ends,
            here: settled.here.that_are(out),
            at,
        };
        let readable = Issues {
            site: answered.site,
            all: issues.iter().map(|issue| (issue.id.as_str(), *issue)).collect(),
        };
        let is_read = |issue: &Issue| judge.is_read(issue, readable.epic(issue), settled.past.as_ref());
        let is_known = |issue: &Issue| own.contains_key(&issue.id) || read.contains_key(&issue.id);
        let (issues, missing): (Vec<&Issue>, Vec<&Issue>) =
            { issues.into_iter() }.partition(|issue| is_known(issue) || !is_read(issue));
        let missing = missing.into_iter().map(|issue| issue.id.clone()).collect();

        let own: BTreeMap<&str, _> = { issues.iter() }
            .filter_map(|issue| Some((issue.id.as_str(), own_fields(own.get(&issue.id)?))))
            .collect();
        let all = Issues {
            site: answered.site,
            all: issues.iter().map(|issue| (issue.id.as_str(), *issue)).collect(),
        };

        let cards = issues.iter().copied().filter(|issue| issue.fields.is.level < 1);
        let (mut comes, finished): (Vec<&Issue>, Vec<&Issue>) =
            cards.partition(|issue| judge.stands(issue, all.epic(issue)).is_open());
        // What is finished there stays, but for what ties a copy of it that is here.
        let has_copy = |issue: &&&Issue| settled.copied.contains(&issue.key) && whole.contains_key(&issue.id);
        let aside = { finished.iter() }.filter(|issue| settled.past.is_none() && has_copy(issue));
        let aside = aside.map(|issue| {
            let list = lists.goes.get(&issue.fields.status.id).cloned();
            let status = &issue.fields.status.name;
            let its = { lists.all.iter() }.find(|one| Some(&one.id) == list.as_ref());
            Aside {
                id: issue.id.clone(),
                number: number_of(&issue.key),
                key: issue.key.clone(),
                link: all.link(&issue.key),
                title: issue.fields.title.clone(),
                stands_as: { its.filter(|list| !same_without_case(&list.name, status)) }
                    .map(|_| status.clone())
                    .unwrap_or_default(),
                list: list.unwrap_or_default(),
                stands: judge.stands(issue, all.epic(issue)),
            }
        });
        let aside: Vec<Aside> = aside.collect();
        let epic_keys = { issues.iter() }.filter(|issue| issue.fields.is.level == 1);
        let epic_keys = epic_keys.map(|issue| issue.key.clone()).collect();
        let stays_finished = finished.len() - aside.len();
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

        let done_as = chosen(types, settled.to_done.as_ref());
        let dropped_as = chosen(types, settled.to_dropped.as_ref());
        // Nobody names a status for dropped work alone, so without one for done work both are lost.
        let is_meant = settled.to_dropped.is_none() && settled.to_done.is_some();
        let to_name = [
            (To::Done, done_as.is_none()),
            (To::Dropped, dropped_as.is_none() && !is_meant),
        ];
        let to_name = { to_name.into_iter() }
            .filter_map(|(to, is_lost)| is_lost.then_some(to))
            .collect();
        // A type of work item that Jira did not tell of lacks nothing that is known.
        let lacks = |issue: &Issue| {
            let is = &issue.fields.is;
            let Some(its) = types.iter().find(|one| one.id == is.id) else {
                return Vec::new();
            };
            let has = |name: &str| {
                let mut ends = its.statuses.iter().filter(|status| status.is_done());
                ends.any(|status| same_without_case(&status.name, name))
            };
            let named = [(To::Done, done_as), (To::Dropped, dropped_as)].into_iter();
            let lacks = named.filter(|(_, name)| name.is_some_and(|name| !has(name)));
            lacks.map(|(to, _)| to).collect()
        };
        let here = settled.here.that_are(out);
        let (releases, mut releases_gone) = releases(
            space,
            versions,
            &comes,
            (&all, &readable),
            (&lists.ends, out, here),
        );
        // One that only some may read by now, or that is no epic any more, is none for us either.
        let is_gone = |id: &&String| {
            let is_none = |row: &Issue| row.fields.level.is_some() || row.fields.is.level != 1;
            self.epics_gone.contains(*id) || self.issues.get(*id).is_some_and(is_none)
        };
        if out == ReleasesAre::Epics {
            releases_gone.extend(here.ahead.iter().filter(is_gone).cloned());
        }
        let go_on = || {
            issues
                .iter()
                .copied()
                .filter(|issue| !issue.fields.status.is_done())
        };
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
            (for_some.len(), Behind::ForSome(for_some.len())),
            (hidden, Behind::Hidden(hidden)),
            (stays_finished, Behind::Finished(stays_finished)),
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

        let (comes, others): (Vec<&Issue>, Vec<&Issue>) = match settled.past {
            None => { comes.into_iter() }.partition(|issue| own.contains_key(issue.id.as_str())),
            Some(_) => (finished, Vec::new()),
        };
        let others = { others.iter() }.map(|issue| Row {
            id: issue.id.clone(),
            list: lists
                .goes
                .get(&issue.fields.status.id)
                .cloned()
                .unwrap_or_default(),
            rank: read.get(&issue.id).cloned().unwrap_or_default(),
            stands_since: instant(&issue.fields.since),
            ..Row::default()
        });
        let others = others.collect();
        let gone = { for_some.iter() }.map(|issue| Gone {
            card: issue.id.clone(),
            to: None,
            how: How::ForSome,
        });

        // Whose texts come, and which.
        let mut said: BTreeMap<&str, Vec<&Note>> = BTreeMap::new();
        let mut stays = Vec::new();
        let mut hangs: BTreeMap<&str, files::Hang> = BTreeMap::new();
        for issue in &comes {
            let mut had = BTreeSet::new();
            let mut for_some: BTreeSet<&str> = BTreeSet::new();
            // Those that were asked for by themselves are the newer: one can be for some only since.
            let later = more.get(issue.id.as_str()).into_iter().flatten();
            for note in later.chain(&issue.fields.notes.comments) {
                if !had.insert(&note.id) {
                    continue;
                }
                let why = if note.is_for_some() {
                    for_some.insert(&note.id);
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
                    is: Piece::Note,
                    why,
                });
            }
            let names = files::names(&for_some, named.get(issue.id.as_str()).map(Vec::as_slice));
            // Where Jira says nothing of its comments, one of them can name a file.
            let names = names.filter(|_| issue.fields.notes.total.is_some());
            let (hang, its) = files::of(issue, names.as_deref(), (account, answered.now.unwrap_or(at)));
            stays.extend(its);
            hangs.insert(&issue.id, hang);
        }
        let mut people: Vec<&Account> = Vec::new();
        let mut seen = BTreeSet::from(["", account]);
        let mut by_number = comes.clone();
        by_number.sort_by_key(|issue| number_of(&issue.key));
        for issue in by_number {
            let fields = &issue.fields;
            let writers = { said.get(issue.id.as_str()).into_iter().flatten() }.map(|note| &note.author);
            let files = fields.files.iter().flatten();
            let files = files.filter(|file| {
                let hang = hangs.get(issue.id.as_str());
                hang.is_some_and(|hang| hang.attached.iter().any(|one| one.id == file.id))
            });
            let of_it = [&fields.creator, &fields.reporter, &fields.assignee]
                .into_iter()
                .chain(writers)
                .chain(files.map(|file| &file.author));
            people.extend(of_it.filter(|one| seen.insert(&one.id)));
        }
        // Jira calls somebody by their mail address who was invited and has not said a name yet. It comes nowhere.
        let named = |one: &Account| Some(line(&one.name)).filter(|name| !has_address(name));
        let person = |one: &Account| SourcePerson {
            link: format!("{}/jira/people/{}", answered.site, one.id),
            id: one.id.clone(),
            name: named(one).unwrap_or_default(),
            // Jira has none.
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
                let labels = { fields.labels.iter() }.map(|name| Label {
                    name: name.clone(),
                    colour: String::new(),
                });
                let is_another = |word: &String| !same_without_case(word, &fields.status.name);
                let (stands, because) = judge.weighs(issue, epic);
                let hang = hangs.get(issue.id.as_str());
                SourceCard {
                    id: issue.id.clone(),
                    number: number_of(&issue.key),
                    key: issue.key.clone(),
                    link: all.link(&issue.key),
                    is: Is::Work,
                    title: fields.title.clone(),
                    text: text.text,
                    stands_as: { its.map(|list| &list.name).filter(|name| is_another(name)) }
                        .map(|_| fields.status.name.clone())
                        .unwrap_or_default(),
                    // Jira can leave the word on an issue that was opened again.
                    ended_as: Some(&fields.resolution.name)
                        .filter(|word| fields.status.is_done() && is_another(word))
                        .cloned()
                        .unwrap_or_default(),
                    stands_since: instant(&fields.since),
                    because,
                    list,
                    // The rank alone says it.
                    order: 0,
                    rank: rank(issue).unwrap_or_default().to_owned(),
                    stands,
                    is_in_part: !own.contains_key(issue.id.as_str()),
                    active: match (&settled.past, instant(&fields.since)) {
                        // It ended then, whatever was written on it since.
                        (Some(_), Some(since)) => since.rfc3339(),
                        _ => fields.updated.clone(),
                    },
                    people: Some(&fields.assignee)
                        .filter(is_person)
                        .map(|one| one.id.clone())
                        .into_iter()
                        .collect(),
                    labels: labels.collect(),
                    unknown_labels: 0,
                    checklists: Vec::new(),
                    due: None,
                    says_done: fields.status.is_done(),
                    attached: hang.map_or_else(Vec::new, |hang| hang.attached.clone()),
                    files: hang.map_or(0, |hang| hang.count),
                    says_no_files: hang.is_none_or(|hang| hang.is_silent),
                    comments: fields.notes.total.unwrap_or_default(),
                    made_at: instant(&fields.created).unwrap_or_default(),
                    made_by: Some(&fields.creator).filter(is_person).map(person),
                    is_own: fields.creator.id == account,
                    tags,
                    lines: lines(issue, &all, account),
                    releases: match out {
                        // What is not going to be done goes out in none.
                        _ if stands == Stands::Dropped => Vec::new(),
                        ReleasesAre::Epics => epic.iter().map(|epic| epic.id.clone()).collect(),
                        ReleasesAre::Versions => fields.versions.iter().map(|one| one.id.clone()).collect(),
                    },
                    has_lost: !text.is_whole,
                    has_pictures: text.has_pictures || { said.get(issue.id.as_str()).into_iter().flatten() }
                        .any(|note| markdown(note.body.as_deref()).has_pictures),
                    ways: ways(issue, forms.get(&issue.id), |to| {
                        leads_to(to, &self.types, &lists, settled)
                    }),
                    kind: issue.fields.is.name.clone(),
                    kind_lacks: lacks(issue),
                }
            })
            .collect();

        let is_shown = |one: &&&Account| {
            let is_writer = notes.iter().any(|note| note.by.id == one.id);
            let is_on = |card: &SourceCard| {
                let has_attached = || card.attached.iter().any(|file| file.by == one.id);
                let is_reporter = |line: &Line| matches!(line, Line::ReportedBy(id) if *id == one.id);
                card.people.contains(&one.id)
                    || card.made_by.as_ref().is_some_and(|by| by.id == one.id)
                    || card.lines.iter().any(is_reporter)
                    || has_attached()
            };
            is_writer || cards.iter().any(is_on)
        };
        // Nobody can say which of the team a program is, or somebody without a name: they stand where the accounts that are closed do.
        let comes_along =
            |one: &&Account| one.is_active_person() && named(one).is_some_and(|name| !name.is_empty());
        let (people, former): (Vec<&Account>, Vec<&Account>) =
            { people.iter() }.filter(is_shown).copied().partition(comes_along);
        let board = SourceBoard {
            link: all.link(&space.key),
            commenters: match space.private {
                true => Commenters::Members,
                false => Commenters::Workspace,
            },
            lists: lists.all,
            people: people.into_iter().map(person).collect(),
            former: former.into_iter().map(person).collect(),
            cards,
            others,
            gone: gone.collect(),
            notes,
            uses: uses.into_iter().collect(),
            more_fields,
            stays,
            behind: behind.map(|(_, one)| one).collect(),
            releases: Some(releases),
            releases_are: Some(out),
            could_be_versions: out == ReleasesAre::Epics && has_versions,
            makes: settled
                .makes
                .as_ref()
                .map(|id| (id.clone(), called(&self.types, id))),
            releases_gone,
            ends: lists.ends,
            done_as: done_as.map(str::to_owned),
            dropped_as: dropped_as.map(str::to_owned),
            to_name,
            highest,
            key: space.key.clone(),
            epics: epic_keys,
            aside,
            id: space.id.clone(),
            name: way::name(&space.name, &space.key),
            ..SourceBoard::default()
        };
        let again = hangs.iter().filter(|(_, hang)| hang.is_to_be_read_again);
        let again = again.map(|(issue, _)| (*issue).to_owned()).collect();
        (board, missing, again)
    }
}

/// The name of a status that was chosen for work that ends here, while it is there and ends work.
fn chosen<'a>(types: &'a [Type], id: Option<&String>) -> Option<&'a str> {
    let mut all = types.iter().flat_map(|one| &one.statuses);
    let status = all.find(|status| Some(&status.id) == id && status.is_done());
    status.map(|status| status.name.as_str())
}

/// What a type is called there; nothing for one that the space does not have any more.
fn called(types: &[Type], id: &str) -> String {
    let its = types.iter().find(|one| one.id == id);
    its.map(|one| clean(&one.name).text).unwrap_or_default()
}

/// Where a step to a status leads here. One that ends work counts only where it was chosen for that, and by its name, because each type can
/// have a status of its own under one name.
fn leads_to(to: &Status, types: &[Type], lists: &Lists, settled: &Settled) -> Option<To> {
    if !to.is_done() {
        return lists.goes.get(&to.id).cloned().map(To::List);
    }
    let is_it = |id: &Option<String>| {
        chosen(types, id.as_ref()).is_some_and(|name| same_without_case(name, &to.name))
    };
    if is_it(&settled.to_done) {
        return Some(To::Done);
    }
    is_it(&settled.to_dropped).then_some(To::Dropped)
}

/// Where an issue can go from where it stands. Nothing is known of that while Jira did not say what each step asks for, or when the issue went
/// on since, or only some may read it since.
fn ways(issue: &Issue, form: Option<&Form>, leads_to: impl Fn(&Status) -> Option<To>) -> Ways {
    let steps = match form {
        None => issue.steps.as_ref(),
        Some(form) => form.steps.as_ref().filter(|_| {
            let says = |field: &str| form.has.get(field).map(|has| has.get());
            let stands = says("status").and_then(|status| serde_json::from_str::<Status>(status).ok());
            matches!(says("security"), None | Some("null"))
                && stands.is_some_and(|status| status.id == issue.fields.status.id)
        }),
    };
    let is_told = |step: &Step| match &step.form {
        Some(form) => form.values().all(|field| field.required.is_some()),
        None => step.has_form == Some(false),
    };
    let Some(steps) = steps.filter(|steps| steps.iter().all(is_told)) else {
        return Ways::Unknown;
    };
    let wants = |step: &Step| {
        let Some(form) = form else { return Vec::new() };
        // Jira takes a step without what its form needs when a program asks for it, and a person could not have taken it so.
        let is_missing = |field: &str| {
            let has = form.has.get(field).map(|has| has.get());
            matches!(has, None | Some("null" | "[]" | "{}" | "\"\""))
        };
        { step.form.iter().flatten() }
            .filter(|(field, of)| of.required == Some(true) && is_missing(field))
            .map(|(field, of)| Wants {
                field: of.name.clone(),
                when: match form.takes.fields.contains_key(field) {
                    true => When::Before,
                    false => When::OnlyDuring,
                },
            })
            .collect()
    };
    let way = |step: &Step| {
        Some(Way {
            id: step.id.clone(),
            to: leads_to(&step.to)?,
            wants: wants(step),
        })
    };
    Ways::These(steps.iter().filter_map(way).collect())
}

fn markdown(text: Option<&RawValue>) -> text::Text {
    text.map_or_else(
        || text::Text {
            text: String::new(),
            is_whole: true,
            has_pictures: false,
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
/// `readable` are all issues that are not for some alone, also those that were not read yet.
fn releases(
    space: &Project,
    versions: &[Version],
    comes: &[&Issue],
    (all, readable): (&Issues<'_>, &Issues<'_>),
    (ends, out, here): (&[End], ReleasesAre, &OfOneKind),
) -> (Vec<SourceRelease>, Vec<String>) {
    let day = |day: &String| Some(day.clone()).filter(|day| !day.is_empty());
    // All that is in each, also what ended there long ago.
    let mut within: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for issue in readable.all.values().filter(|issue| issue.fields.is.level < 1) {
        let epic = readable.epic(issue).map(|epic| epic.id.as_str());
        let its: Vec<&str> = match out {
            ReleasesAre::Versions => issue.fields.versions.iter().map(|one| one.id.as_str()).collect(),
            ReleasesAre::Epics => epic.into_iter().collect(),
        };
        for one in its {
            within.entry(one).or_default().push(issue.id.clone());
        }
    }
    let cards = |id: &String| within.get(id.as_str()).cloned().unwrap_or_default();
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
            cards: cards(&version.id),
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
    let is_here = |id: &String| here.ahead.contains(id) || here.out_once.contains(id);
    epics.retain(|one| one.fields.status.is_done() || goes_on.contains(one.id.as_str()) || is_here(&one.id));
    let release = |epic: &Issue| SourceRelease {
        id: epic.id.clone(),
        name: epic.fields.title.clone(),
        key: epic.key.clone(),
        text: markdown(epic.fields.text.as_deref()).text,
        link: Some(all.link(&epic.key)),
        day: day(&epic.fields.due),
        is_out: epic.fields.status.is_done(),
        cards: cards(&epic.id),
    };
    let gone = gone.into_iter().map(|one| one.id.clone()).collect();
    (epics.into_iter().map(release).collect(), gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title of what stands above an epic is not kept: nobody asked whether all may read that one.
    #[test]
    fn an_epic_is_kept_without_the_title_above_it() {
        let issue = |level: i64| {
            let text = serde_json::json!({"id": "1", "key": "QUAY-1", "fields": {
                "summary": "Boarding",
                "issuetype": {"id": "3", "name": "Epic", "hierarchyLevel": level},
                "parent": {"id": "2", "key": "QUAY-2", "fields": {"summary": "MUST-NOT-STAY"}},
            }});
            serde_json::from_value::<Issue>(text).unwrap()
        };
        assert_eq!(issue(1).fields.parent.unwrap().fields.title, "MUST-NOT-STAY");
        for (level, title) in [(1, "Boarding"), (0, "")] {
            let Fields {
                title: own, parent, ..
            } = issue(level).kept().fields;
            let above = parent.unwrap();
            assert_eq!(
                (own.as_str(), above.key.as_str(), above.fields.title.as_str()),
                (title, "QUAY-2", "")
            );
        }
    }
}
