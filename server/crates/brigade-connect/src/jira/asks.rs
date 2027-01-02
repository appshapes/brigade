//! What Jira is asked of a space, and what of an answer says how the asking goes on.
//!
//! Each question names the space or the issues that it is about, and never all that the account can open. All of them only read, also
//! those that have a body. The history is asked for by field, and never for the comments or the files: Jira keeps in it what a comment said
//! that somebody deleted.

use std::collections::BTreeMap;

use brigade_board::text::line;
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::way::{Named, name};
use super::{EPIC, ROW};
use crate::trello::or_none;
use crate::withheld::clean;

/// The id of a space or of an issue: a number, so that nothing else gets into a question.
pub type Id = u64;

/// The property of an issue that was made for work here: by what it says the issue is found when the answer was lost.
pub const MARK: &str = "brigade";

/// The most issues that are given whole at once.
pub const MOST_ISSUES: usize = 100;

/// The most spaces that one question names: Jira gives no more on a page.
pub const MOST_SPACES: usize = 50;

/// A question: a path at the site, and the body of one that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub path: String,
    pub body: Option<String>,
}

fn get(path: String) -> Ask {
    Ask { path, body: None }
}

fn post(path: &str, body: &Value) -> Ask {
    Ask {
        path: path.to_owned(),
        body: Some(body.to_string()),
    }
}

/// The kinds of space that come, as each question for one names them. In a service space a company's customers write, so it does not come, and looks
/// like a space that is not there.
const KINDS: &str = "typeKey=software,business";

/// The space that was named with its name and its description, where the account can open it. Jira finds none for a key in small letters.
#[must_use]
pub fn named(named: &Named) -> Ask {
    let one = match named {
        Named::Key(key) => format!("keys={key}"),
        Named::Space(id) => format!("id={id}"),
    };
    get(format!(
        "/rest/api/3/project/search?{one}&{KINDS}&expand=description"
    ))
}

/// Whether the account has the rights of an admin in that space, those that it takes to change work in it, and those to put it in an order, to give it and to make some.
#[must_use]
pub fn rights(space: Id) -> Ask {
    get(format!(
        "/rest/api/3/mypermissions?permissions=ADMINISTER_PROJECTS,EDIT_ISSUES,ADD_COMMENTS,TRANSITION_ISSUES,SCHEDULE_ISSUES,ASSIGN_ISSUES,CREATE_ISSUES&projectId={space}"
    ))
}

/// The space with the number of its issues, where the account can open it.
#[must_use]
pub fn space(id: Id) -> Ask {
    get(format!(
        "/rest/api/3/project/search?id={id}&{KINDS}&expand=insight"
    ))
}

/// These spaces, [`MOST_SPACES`] of them at the most, as [`space`] asks for one: those of them that the account can open.
#[must_use]
pub fn spaces(ids: &[Id]) -> Ask {
    let ids: String = ids.iter().map(|id| format!("id={id}&")).collect();
    get(format!("/rest/api/3/project/search?{ids}{KINDS}&expand=insight"))
}

/// The statuses that each of its types can have.
#[must_use]
pub fn statuses(space: Id) -> Ask {
    get(format!("/rest/api/3/project/{space}/statuses"))
}

/// Its versions from the nth on, each with how much work it has.
#[must_use]
pub fn versions(space: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/3/project/{space}/version?expand=issuesstatus&maxResults=50&startAt={from}"
    ))
}

/// The same with no count of their work, which moves with every issue: what it answers is another only when a version is.
#[must_use]
pub fn versions_alone(space: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/3/project/{space}/version?maxResults=50&startAt={from}"
    ))
}

/// The rows of all its issues, the newest first, as many as Jira gives at once. `next` is what the page before ended with.
#[must_use]
pub fn rows(space: Id, next: Option<&str>) -> Ask {
    search(&format!("project = {space}"), next)
}

/// The same of those that were changed in the last so many minutes. A time of day would be read in the time zone of the account. The search
/// learns some seconds late of what was made, but for `made`, [`MOST_MADE`] of them at the most.
#[must_use]
pub fn changed(space: Id, minutes: u64, made: &[Id], next: Option<&str>) -> Ask {
    let of = format!("project = {space} AND updated >= -{minutes}m");
    let mut body = json!({"fields": ROW, "maxResults": 5000});
    if !made.is_empty() {
        body["reconcileIssues"] = json!(made.iter().take(MOST_MADE).collect::<Vec<_>>());
    }
    searched(&of, body, next)
}

/// More of them Jira refuses.
const MOST_MADE: usize = 50;

/// What the server's own account made there in the last so many minutes, each with its [`MARK`].
#[must_use]
pub fn made(space: Id, minutes: u64, next: Option<&str>) -> Ask {
    let of = format!("project = {space} AND creator = currentUser() AND created >= -{minutes}m");
    searched(
        &of,
        json!({"fields": ["created"], "properties": [MARK], "maxResults": 100}),
        next,
    )
}

/// The types that an issue of the space can have, from the nth on.
#[must_use]
pub fn types(space: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/3/issue/createmeta/{space}/issuetypes?maxResults=50&startAt={from}"
    ))
}

/// The fields of a new issue of a type, from the nth on.
#[must_use]
pub fn fields(space: Id, of: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/3/issue/createmeta/{space}/issuetypes/{of}?maxResults=50&startAt={from}"
    ))
}

fn search(of: &str, next: Option<&str>) -> Ask {
    searched(of, json!({"fields": ROW, "maxResults": 5000}), next)
}

fn searched(of: &str, mut body: Value, next: Option<&str>) -> Ask {
    body["jql"] = format!("{of} ORDER BY created DESC").into();
    if let Some(next) = next {
        body["nextPageToken"] = next.into();
    }
    post("/rest/api/3/search/jql", &body)
}

fn of(ids: &[Id], fields: &[&str]) -> Ask {
    post("/rest/api/3/issue/bulkfetch", &these(ids, fields))
}

fn these(ids: &[Id], fields: &[&str]) -> Value {
    let ids: Vec<String> = ids.iter().map(Id::to_string).collect();
    json!({"issueIdsOrKeys": ids, "fields": fields})
}

/// So many issues with all that they have, [`MOST_ISSUES`] of them at the most, each with its newest 20 comments. The rank and the sprint are
/// under names of that Jira's own, and the page says how many other fields stay there.
#[must_use]
pub fn cards(ids: &[Id]) -> Ask {
    of(ids, &WHOLE)
}

const WHOLE: [&str; 2] = ["*all", "-worklog"];

/// The same with the steps that are open from where each stands. Of a step that has a form it is said that it has one, and never what the form
/// asks for, whatever is asked.
#[must_use]
pub fn going(ids: &[Id]) -> Ask {
    let mut body = these(ids, &WHOLE);
    body["expand"] = json!(["transitions"]);
    post("/rest/api/3/issue/bulkfetch", &body)
}

/// Who changed what those issues say, and what they said before.
#[must_use]
pub fn history(ids: &[Id], next: Option<&str>) -> Ask {
    let ids: Vec<String> = ids.iter().map(Id::to_string).collect();
    let mut body = json!({"issueIdsOrKeys": ids, "fieldIds": super::history::OF, "maxResults": 1000});
    if let Some(next) = next {
        body["nextPageToken"] = next.into();
    }
    post("/rest/api/3/changelog/bulkfetch", &body)
}

/// The steps of one issue with what the form of each asks for, what the issue has of that by now, and what can be filled in on it as it is. Jira
/// says the last of the fields alone that are asked for.
#[must_use]
pub fn form(issue: Id) -> Ask {
    get(format!(
        "/rest/api/3/issue/{issue}?fields=*all,-comment,-worklog&expand=transitions.fields,editmeta"
    ))
}

/// The same for epics, with what is used of one.
#[must_use]
pub fn epics(ids: &[Id]) -> Ask {
    of(ids, &EPIC)
}

/// The rows of issues with their titles, and nothing else of them.
#[must_use]
pub fn titles(ids: &[Id]) -> Ask {
    let mut fields = vec!["summary"];
    fields.extend(ROW);
    of(ids, &fields)
}

/// The rows of issues that can be in any space by now: nothing else is asked of one that is in no space of ours.
#[must_use]
pub fn rows_of(ids: &[Id]) -> Ask {
    of(ids, &ROW)
}

/// The comments of an issue from the nth on, the oldest first.
#[must_use]
pub fn comments(issue: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/3/issue/{issue}/comment?orderBy=created&maxResults=100&startAt={from}"
    ))
}

/// The same in Jira's older form, in which a text has the names of the files that it shows.
#[must_use]
pub fn named_in(issue: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/2/issue/{issue}/comment?orderBy=created&maxResults=100&startAt={from}"
    ))
}

/// The bytes of a file, by its id. Jira gives them itself then, and not the address of another host.
#[must_use]
pub fn file(id: Id) -> String {
    format!("/rest/api/3/attachment/content/{id}?redirect=false")
}

/// How wide and how high a smaller version of a picture is at most.
const SMALL: u32 = 640;

/// The bytes of the smaller version that Jira makes of a picture, and nothing where it made none.
#[must_use]
pub fn small_file(id: Id) -> String {
    format!(
        "/rest/api/3/attachment/thumbnail/{id}?redirect=false&fallbackToDefault=false&width={SMALL}&height={SMALL}"
    )
}

members!(Spaces { values: Vec<Box<RawValue>> });
members!(Counted {
    insight: super::Insight
});
members!(Beats {
    id: String,
    key: String,
    name: String,
    insight: Insight
});
members!(Insight { total = "totalIssueCount": usize, changed = "lastIssueUpdateTime": String });
members!(Versions { values: Vec<IgnoredAny>, is_last = "isLast": bool });
members!(Rows { issues: Vec<IgnoredAny>, next = "nextPageToken": Option<String>, is_last = "isLast": bool });
members!(History { issues = "issueChangeLogs": Option<Vec<IgnoredAny>>, next = "nextPageToken": Option<String> });
members!(Whole { issues: Vec<Of>, errors = "issueErrors": Vec<IgnoredAny> });
members!(Of {
    id: String,
    fields: OfFields
});
members!(OfFields { notes = "comment": Notes, files = "attachment": Vec<IgnoredAny> });
members!(Notes { comments: Vec<Note>, total: usize });
members!(Note { some = "visibility": Option<IgnoredAny>, is_public = "jsdPublic": Option<bool> });

impl Notes {
    fn has_one_for_some(&self) -> bool {
        let is_for_some = |one: &Note| one.some.is_some() || one.is_public == Some(false);
        self.comments.iter().any(is_for_some)
    }
}

/// An issue that came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Came {
    pub id: Id,
    /// How many of its comments did not come with it.
    pub older: usize,
    /// How many it has.
    pub total: usize,
    pub has_files: bool,
    /// Whether one of the comments that came is for some only.
    pub has_one_for_some: bool,
}

/// The text of the one space that was asked for, and how many issues it has; none where there is none for the account. The outer one is
/// none for what is no answer of Jira's, here and below.
#[must_use]
pub fn of_space(text: &str) -> Option<Option<(String, usize)>> {
    let Some(one) = serde_json::from_str::<Spaces>(text).ok()?.values.pop() else {
        return Some(None);
    };
    let of: Counted = serde_json::from_str(one.get()).ok()?;
    Some(Some((one.get().to_owned(), of.insight.total)))
}

/// A space, as the one question for all that are followed has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beat {
    pub id: Id,
    /// Without a code of ours.
    pub name: String,
    /// How many issues Jira counts in it.
    pub total: usize,
    /// When an issue of it was changed last, as Jira writes it. It goes back when the one that was changed last is deleted.
    pub changed: String,
}

/// The spaces that came of those that were asked for.
#[must_use]
pub fn of_spaces(text: &str) -> Option<Vec<Beat>> {
    let one = |one: Box<RawValue>| {
        let of: Beats = serde_json::from_str(one.get()).ok()?;
        Some(Beat {
            id: of.id.parse().ok()?,
            name: name(&of.name, &of.key),
            total: of.insight.total,
            changed: of.insight.changed,
        })
    };
    let of: Spaces = serde_json::from_str(text).ok()?;
    of.values.into_iter().map(one).collect()
}

/// How many versions are on a page, and whether it is the last.
#[must_use]
pub fn of_versions(text: &str) -> Option<(usize, bool)> {
    let of: Versions = serde_json::from_str(text).ok()?;
    Some((of.values.len(), of.is_last || of.values.is_empty()))
}

/// How many rows are on a page, and what the next one is asked for with.
#[must_use]
pub fn of_rows(text: &str) -> Option<(usize, Option<String>)> {
    let of: Rows = serde_json::from_str(text).ok()?;
    Some((of.issues.len(), of.next.filter(|_| !of.is_last)))
}

/// What the next page of a history is asked for with.
#[must_use]
pub fn of_history(text: &str) -> Option<Option<String>> {
    let of: History = serde_json::from_str(text).ok()?;
    of.issues.map(|_| of.next)
}

/// The issues that came, and how many Jira says it cannot give now. Of one that is not there it says nothing.
#[must_use]
pub fn of_issues(text: &str) -> Option<(Vec<Came>, usize)> {
    let of: Whole = serde_json::from_str(text).ok()?;
    let one = |one: &Of| {
        let notes = &one.fields.notes;
        Some(Came {
            id: one.id.parse().ok()?,
            older: notes.total.saturating_sub(notes.comments.len()),
            total: notes.total,
            has_files: !one.fields.files.is_empty(),
            has_one_for_some: notes.has_one_for_some(),
        })
    };
    Some((of.issues.iter().map(one).collect::<Option<_>>()?, of.errors.len()))
}

members!(Going { issues: Vec<Goes> });
members!(Goes { id: String, fields: Stands, steps = "transitions": Vec<Step> });
members!(In { id: String });
members!(Stands { space = "project": In, level = "security": Option<serde::de::IgnoredAny> });
members!(Step { has_form = "hasScreen": Option<bool> });

/// The issues of which more may be asked, each with whether a step of it has a form, or can have one. With the form and with the history comes
/// the whole text, so one that only some may read by now, or that is in another space, is not among them.
#[must_use]
pub fn of_going(text: &str, space: Id) -> Option<Vec<(Id, bool)>> {
    let of: Going = serde_json::from_str(text).ok()?;
    let is_ours = |one: &&Goes| one.fields.level.is_none() && one.fields.space.id.parse() == Ok(space);
    let has_form = |one: &Goes| one.steps.iter().any(|step| step.has_form != Some(false));
    { of.issues.iter().filter(is_ours) }
        .map(|one| Some((one.id.parse().ok()?, has_form(one))))
        .collect()
}

members!(Marked { issues: Vec<HasMark>, next = "nextPageToken": Option<String> });
members!(HasMark { id: String, key: String, properties: BTreeMap<String, Value> });

/// The id and the key of an issue.
pub type Issue = (String, String);

/// The issue with that mark among those of [`made`], and what the next page is asked for with.
#[must_use]
pub fn of_made(text: &str, mark: &str) -> Option<(Option<Issue>, Option<String>)> {
    let of: Marked = serde_json::from_str(text).ok()?;
    let has = |one: &HasMark| one.properties.get(MARK).is_some_and(|its| its["mark"] == mark);
    let found = of.issues.into_iter().find(has);
    Some((found.map(|one| (one.id, one.key)), of.next))
}

members!(Types { types = "issueTypes": Vec<Kind>, total: usize });
members!(Kind { id: String, name: String, level = "hierarchyLevel": i64, is_sub = "subtask": bool });

/// How many are on a page and how many there are, and those of them that count.
pub type OnPage<T> = (usize, usize, Vec<T>);

/// The types that work from here can get, each with its id: no epic and no sub-task.
#[must_use]
pub fn of_types(text: &str) -> Option<OnPage<(Id, String)>> {
    let of: Types = serde_json::from_str(text).ok()?;
    let count = of.types.len();
    let fits = of.types.into_iter().filter(|one| one.level == 0 && !one.is_sub);
    let fits = fits.map(|one| Some((one.id.parse().ok()?, clean(&line(&one.name)).text)));
    Some((count, of.total, fits.collect::<Option<_>>()?))
}

members!(Fields { fields: Vec<Wanted>, total: usize });
members!(Wanted { id = "fieldId": String, name: String, is_required = "required": bool, has_default = "hasDefaultValue": bool });

/// What a new issue always says, whatever it is.
const SAID: [&str; 4] = ["project", "issuetype", "summary", "description"];

/// The names of the fields that somebody has to fill in and that we have nothing for.
#[must_use]
pub fn of_fields(text: &str) -> Option<OnPage<String>> {
    let of: Fields = serde_json::from_str(text).ok()?;
    let count = of.fields.len();
    let wants = |one: &Wanted| one.is_required && !one.has_default && !SAID.contains(&one.id.as_str());
    let names = of
        .fields
        .into_iter()
        .filter(wants)
        .map(|one| clean(&line(&one.name)).text);
    Some((count, of.total, names.collect()))
}

/// A page of comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comments {
    pub count: usize,
    /// How many the issue has.
    pub total: usize,
    /// Whether one of these is for some only.
    pub has_one_for_some: bool,
}

#[must_use]
pub fn of_comments(text: &str) -> Option<Comments> {
    let of: Notes = serde_json::from_str(text).ok()?;
    Some(Comments {
        count: of.comments.len(),
        total: of.total,
        has_one_for_some: of.has_one_for_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_question_names_the_spaces_that_are_followed_and_no_other() {
        let ask = spaces(&[10_001, 10_002]);
        assert_eq!(
            (ask.path.as_str(), ask.body),
            (
                "/rest/api/3/project/search?id=10001&id=10002&typeKey=software,business&expand=insight",
                None
            )
        );
    }

    #[test]
    fn a_space_says_when_it_was_changed_last_and_one_with_no_issue_says_nothing() {
        let text = r#"{"isLast": true, "values": [
            {"id": "10001", "key": "QUAY", "name": "Quay app",
             "insight": {"totalIssueCount": 12, "lastIssueUpdateTime": "2027-01-01T09:30:00.000+0000"}},
            {"id": "10002", "key": "TIDE", "name": "Tide tables", "insight": {"totalIssueCount": 0}}]}"#;
        let beat = |id, name: &str, total, changed: &str| Beat {
            id,
            name: name.to_owned(),
            total,
            changed: changed.to_owned(),
        };
        let all = [
            beat(10_001, "Quay app", 12, "2027-01-01T09:30:00.000+0000"),
            beat(10_002, "Tide tables", 0, ""),
        ];
        assert_eq!(of_spaces(text).as_deref(), Some(&all[..]));
        assert_eq!(of_spaces(r#"{"values": [{"id": "none"}]}"#), None);
        assert_eq!(of_spaces("no answer of Jira's"), None);
    }

    /// With a form and with the history comes the whole text. Jira can also leave out whether a step has a form.
    #[test]
    fn more_is_asked_for_only_of_an_issue_that_everybody_may_read_here() {
        let one = |id: &str, space: &str, level: Value, step: Value| json!({"id": id, "fields": {"project": {"id": space}, "security": level}, "transitions": [step]});
        let (form, none) = (json!({"hasScreen": true}), Value::Null);
        let all = json!({"issues": [
            one("1", "10001", none.clone(), form.clone()),
            one("2", "10001", none.clone(), json!({"hasScreen": false})),
            one("3", "10001", none.clone(), json!({})),
            one("4", "10001", none.clone(), json!({"hasScreen": null})),
            one("5", "10001", json!({"id": "7"}), form.clone()),
            one("6", "10002", none, form.clone()),
            {"id": "7", "transitions": [form]},
            {"id": "8", "fields": {"project": {"id": "10001"}}},
        ]});
        let is = [(1, true), (2, false), (3, true), (4, true), (8, false)];
        assert_eq!(of_going(&all.to_string(), 10_001).as_deref(), Some(&is[..]));
    }

    #[test]
    fn what_changed_is_asked_for_by_minutes_in_one_space() {
        let body = |ask: Ask| serde_json::from_str::<Value>(&ask.body.unwrap()).unwrap();
        let first = body(changed(10_001, 12, &[], None));
        assert_eq!(
            first["jql"],
            "project = 10001 AND updated >= -12m ORDER BY created DESC"
        );
        assert_eq!(first["fields"], json!(ROW));
        assert_eq!(first.get("nextPageToken"), None);
        assert_eq!(first.get("reconcileIssues"), None);
        // What was just made is asked for on every page, and Jira refuses more than 50 of them.
        let made: Vec<Id> = (1..=51).collect();
        let next = body(changed(10_001, 12, &made, Some("more")));
        assert_eq!(next["nextPageToken"], "more");
        assert_eq!(next["reconcileIssues"], json!(made[..50]));
        assert_eq!(
            body(rows(10_001, None))["jql"],
            "project = 10001 ORDER BY created DESC"
        );
    }
}
