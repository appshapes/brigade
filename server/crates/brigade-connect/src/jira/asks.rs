//! What Jira is asked of a space, and what of an answer says how the asking goes on.
//!
//! Each question names the space or the issues that it is about, and never all that the account can open. All of them only read, also
//! those that have a body. None asks for the history: Jira keeps in it what a comment said that somebody deleted.

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::{EPIC, ROW};
use crate::trello::or_none;

/// The id of a space or of an issue: a number, so that nothing else gets into a question.
pub type Id = u64;

/// The most issues that are given whole at once.
pub const MOST_ISSUES: usize = 100;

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

/// The space of that key ([`super::way::key`]) with its description, where the account can open it. Jira finds none for small letters.
#[must_use]
pub fn named(key: &str) -> Ask {
    get(format!(
        "/rest/api/3/project/search?keys={key}&expand=description"
    ))
}

/// Which plan the site is on.
#[must_use]
pub fn plan() -> Ask {
    get("/rest/api/3/instance/license".to_owned())
}

/// Whether the account looks after that space, and whether it may change work in it.
#[must_use]
pub fn rights(space: Id) -> Ask {
    get(format!(
        "/rest/api/3/mypermissions?permissions=ADMINISTER_PROJECTS,EDIT_ISSUES&projectId={space}"
    ))
}

/// The space with the number of its issues, where the account can open it.
#[must_use]
pub fn space(id: Id) -> Ask {
    get(format!("/rest/api/3/project/search?id={id}&expand=insight"))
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

/// The rows of all its issues, the newest first, as many as Jira gives at once. `next` is what the page before ended with.
#[must_use]
pub fn rows(space: Id, next: Option<&str>) -> Ask {
    let mut body = json!({
        "jql": format!("project = {space} ORDER BY created DESC"),
        "fields": ROW,
        "maxResults": 5000,
    });
    if let Some(next) = next {
        body["nextPageToken"] = next.into();
    }
    post("/rest/api/3/search/jql", &body)
}

fn of(ids: &[Id], fields: &[&str]) -> Ask {
    let ids: Vec<String> = ids.iter().map(Id::to_string).collect();
    post(
        "/rest/api/3/issue/bulkfetch",
        &json!({"issueIdsOrKeys": ids, "fields": fields}),
    )
}

/// So many issues with all that they have, [`MOST_ISSUES`] of them at the most, each with its newest 20 comments. The rank and the sprint are
/// under names of that Jira's own, and the page says how many other fields stay there.
#[must_use]
pub fn cards(ids: &[Id]) -> Ask {
    of(ids, &["*all", "-worklog"])
}

/// The same for epics, with what is used of one.
#[must_use]
pub fn epics(ids: &[Id]) -> Ask {
    of(ids, &EPIC)
}

/// The comments of an issue from the nth on, the oldest first.
#[must_use]
pub fn comments(issue: Id, from: usize) -> Ask {
    get(format!(
        "/rest/api/3/issue/{issue}/comment?orderBy=created&maxResults=100&startAt={from}"
    ))
}

members!(Spaces { values: Vec<Box<RawValue>> });
members!(Counted {
    insight: super::Insight
});
members!(Versions { values: Vec<IgnoredAny>, is_last = "isLast": bool });
members!(Rows { issues: Vec<IgnoredAny>, next = "nextPageToken": Option<String>, is_last = "isLast": bool });
members!(Whole { issues: Vec<Of>, errors = "issueErrors": Vec<IgnoredAny> });
members!(Of {
    id: String,
    fields: OfFields
});
members!(OfFields { notes = "comment": Notes });
members!(Notes { comments: Vec<IgnoredAny>, total: usize });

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

/// The issues that came, each with how many of its comments did not come with it, and how many Jira says it cannot give now. Of one that is
/// not there it says nothing.
#[must_use]
pub fn of_issues(text: &str) -> Option<(Vec<(Id, usize)>, usize)> {
    let of: Whole = serde_json::from_str(text).ok()?;
    let one = |one: &Of| {
        let notes = &one.fields.notes;
        Some((
            one.id.parse().ok()?,
            notes.total.saturating_sub(notes.comments.len()),
        ))
    };
    Some((of.issues.iter().map(one).collect::<Option<_>>()?, of.errors.len()))
}

/// How many comments are on a page.
#[must_use]
pub fn of_comments(text: &str) -> Option<usize> {
    Some(serde_json::from_str::<Notes>(text).ok()?.comments.len())
}
