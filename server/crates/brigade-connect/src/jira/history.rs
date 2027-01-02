//! Who changed the title and the text of an issue and who has it, and what stood there before. By it the server knows its own changes again, and what
//! somebody wrote in the moment before one of ours took its place.

use std::collections::BTreeMap;

use brigade_board::time::Instant;
use serde::Deserialize;

use super::{Account, Part, Unreadable, page};
use crate::source::{Deed, Does, SourcePerson};
use crate::trello::or_none;

members!(Page { issues = "issueChangeLogs": Vec<Of> });
members!(Of { id = "issueId": String, changes = "changeHistories": Vec<Change> });
members!(Change { author: Account, created: i64, items: Vec<Item> });
members!(Item { field = "fieldId": String, was = "fromString": Option<String> });

/// The fields of which it is asked for. Never the comments or the files: Jira keeps in it what a comment said that somebody deleted.
pub const OF: [&str; 3] = ["summary", "description", "assignee"];

/// What was changed of these issues, each one's last change last. `seen`: what stood there then was read here.
///
/// Nobody is named by it: a change is ours or somebody's.
pub(super) fn deeds(pages: &[&str], account: &str, seen: Instant) -> Result<Vec<Deed>, Unreadable> {
    let mut issues: BTreeMap<String, Vec<Change>> = BTreeMap::new();
    for (nth, text) in pages.iter().enumerate() {
        for of in page::<Page>(text, Part::History(nth))?.issues {
            issues.entry(of.id).or_default().extend(of.changes);
        }
    }
    let mut all = Vec::new();
    for (issue, mut changes) in issues {
        changes.sort_by_key(|change| change.created);
        let mut is_unread = false;
        for change in changes {
            let at = Instant {
                seconds: change.created.div_euclid(1000),
                nanos: u32::try_from(change.created.rem_euclid(1000)).unwrap_or_default() * 1_000_000,
            };
            let is_own = change.author.id == account;
            for item in change.items {
                let was = item.was.unwrap_or_default();
                let (does, was) = match item.field.as_str() {
                    "summary" => (Does::Titles, Some(was)),
                    "assignee" => (Does::Gives, None),
                    "description" => {
                        // It is in Jira's older form, so no text from here is found in it: only the time says whether it was read.
                        // shortcut: it is kept in that form, such as `*this*` for bold; read it once somebody is troubled by it.
                        let was = (is_own && is_unread).then_some(was);
                        is_unread = !is_own && at > seen;
                        (Does::Describes, was)
                    }
                    _ => continue,
                };
                all.push(Deed {
                    card: issue.clone(),
                    does,
                    list: String::new(),
                    by: SourcePerson::default(),
                    is_own,
                    at,
                    was,
                    off: None,
                });
            }
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn change(by: &str, second: i64, field: &str, was: &Value) -> Value {
        json!({"id": "1", "author": {"accountId": by, "displayName": "Kim", "emailAddress": "kim@quay.example"},
            "created": second * 1000 + 7, "items": [{"field": field, "fieldId": field, "fromString": was}]})
    }

    /// Jira gives the newest first, and an issue can go on over a page.
    #[test]
    fn a_change_is_ours_or_somebodys() {
        let of = |changes: &[Value]| {
            json!({"issueChangeLogs": [{"issueId": "7", "changeHistories": changes}]}).to_string()
        };
        let pages = [
            of(&[
                change("us", 60, "description", &json!("h2. Theirs")),
                change("kim", 50, "description", &json!("Read.")),
                change("us", 40, "summary", &json!("The door")),
                change("kim", 35, "assignee", &json!("Kim")),
            ]),
            of(&[
                change("us", 30, "description", &json!("Read too.")),
                change("kim", 20, "description", &Value::Null),
                change("kim", 10, "labels", &json!("quay")),
            ]),
        ];
        let pages = pages.each_ref().map(String::as_str);
        let seen = Instant {
            seconds: 45,
            nanos: 0,
        };
        let all = deeds(&pages, "us", seen).unwrap();
        let is: Vec<_> = { all.iter() }
            .map(|deed| (deed.at.seconds, deed.does, deed.is_own, deed.was.as_deref()))
            .collect();
        assert_eq!(
            is,
            [
                (20, Does::Describes, false, None),
                (30, Does::Describes, true, None),
                (35, Does::Gives, false, None),
                (40, Does::Titles, true, Some("The door")),
                (50, Does::Describes, false, None),
                (60, Does::Describes, true, Some("h2. Theirs")),
            ]
        );
        assert!(all.iter().all(|deed| deed.by == SourcePerson::default()));
        assert!(deeds(&["no answer"], "us", seen).is_err());
    }
}
