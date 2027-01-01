//! The files of an issue: which come, which stay there and why.
//!
//! A file comes when a person with an active account attached it and no comment that only some may read names it. Jira hides the file of a
//! comment that the server's account may not read. Where the account may read such a comment, the list of files has no mark on it: the
//! comment's text alone says which file it is.

use std::collections::BTreeSet;

use serde::Deserialize;

use super::{Account, Issue, instant};
use crate::source::{Attached, Kept, NotHere, Piece, StaysThere};
use crate::trello::or_none;
use brigade_board::time::Instant;

/// How old a file is before it is judged, in seconds by Jira's time: it is made a moment before the comment is saved that names it.
const SETTLED: i64 = 60;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct File {
    #[serde(deserialize_with = "or_none")]
    pub id: String,
    #[serde(rename = "filename", deserialize_with = "or_none")]
    name: String,
    #[serde(deserialize_with = "or_none")]
    pub author: Account,
    #[serde(deserialize_with = "or_none")]
    created: String,
    size: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Names {
    #[serde(deserialize_with = "or_none")]
    pub comments: Vec<Named>,
}

/// A comment in Jira's older form, whose text has the names of its files.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Named {
    #[serde(deserialize_with = "or_none")]
    id: String,
    body: Option<String>,
    #[serde(rename = "visibility")]
    some: Option<serde::de::IgnoredAny>,
    #[serde(rename = "jsdPublic")]
    is_public: Option<bool>,
}

/// What hangs on an issue.
#[derive(Clone, Default)]
pub(super) struct Hang {
    /// Those that come.
    pub attached: Vec<Attached>,
    /// How many are there, but for those that are too new: also where nothing else can be said of them.
    pub count: usize,
    /// Nothing can be said of any of them now.
    pub is_silent: bool,
    pub is_to_be_read_again: bool,
}

/// The texts of an issue's comments that only some may read: empty where it has none, and none where one of them is not at hand. `known` are
/// their ids as the issue had them, and `read` is what was read after it. One without a text is not at hand either.
pub(super) fn names(known: &BTreeSet<&str>, read: Option<&[Named]>) -> Option<String> {
    let read = read.unwrap_or_default();
    let is_at_hand = |id: &&str| read.iter().any(|one| one.id == **id);
    if !known.iter().all(is_at_hand) {
        return None;
    }
    let for_some = read
        .iter()
        .filter(|one| one.some.is_some() || one.is_public == Some(false) || known.contains(one.id.as_str()));
    let texts: Option<Vec<String>> = for_some.map(|one| one.body.as_deref().map(plain)).collect();
    Some(texts?.join("\n"))
}

/// A text without the signs by which that form keeps others from being read as signs, and without its spaces: a name can have some of an
/// unusual kind, which a text need not keep.
fn plain(text: &str) -> String {
    let is_kept = |letter: &char| *letter != '\\' && !letter.is_whitespace();
    text.chars().filter(is_kept).collect()
}

/// What becomes of the files of an issue, and beside it those that stay. `names` is [`names`]; `account` is the one that asked, and `now` is
/// when it did.
pub(super) fn of(
    issue: &Issue,
    names: Option<&str>,
    (account, now): (&str, Instant),
) -> (Hang, Vec<StaysThere>) {
    let silent = Hang {
        is_silent: true,
        ..Hang::default()
    };
    let (mut hang, mut stays) = (Hang::default(), Vec::new());
    let Some(files) = &issue.fields.files else {
        return (silent, stays);
    };
    for file in files {
        let at = instant(&file.created);
        if at.is_some_and(|at| now.seconds - at.seconds < SETTLED) {
            hang.is_to_be_read_again = true;
            continue;
        }
        let Some(names) = names else {
            let is_old =
                |file: &&File| instant(&file.created).is_none_or(|at| now.seconds - at.seconds >= SETTLED);
            let again = Hang {
                is_to_be_read_again: true,
                count: files.iter().filter(is_old).count(),
                ..silent
            };
            return (again, Vec::new());
        };
        hang.count += 1;
        let is_own = file.author.id == account;
        // The name alone is looked for, in whatever form it stands. Where two files have it, nobody can tell which one is meant.
        let why = if names.contains(&plain(&file.name)) && !names.is_empty() {
            NotHere::ForSome
        } else if !is_own && !file.author.is_active_person() {
            NotHere::NoActivePerson
        } else {
            hang.attached.push(Attached {
                id: file.id.clone(),
                name: file.name.clone(),
                is: Kept::There {
                    size: file.size,
                    // Jira says it of none.
                    is_harmful: false,
                },
                by: file.author.id.clone(),
                at: at.unwrap_or_default(),
                is_own,
            });
            continue;
        };
        stays.push(StaysThere {
            id: file.id.clone(),
            card: issue.id.clone(),
            is: Piece::File,
            why,
        });
    }
    (hang, stays)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ACCOUNT: &str = "account-brigade";

    fn file(id: &str, name: &str, by: &str) -> Value {
        json!({"id": id, "filename": name, "size": 3, "created": "2026-12-20T09:00:00.000+0000",
            "author": {"accountId": by, "displayName": by, "accountType": "atlassian", "active": by != "closed"}})
    }

    /// Those that come, and those that stay with the reason; nothing where nothing can be said now. Each of `comments` is an id and its text.
    fn judged(
        files: &[Value],
        known: &[&str],
        comments: Option<Value>,
    ) -> Option<(Vec<String>, Vec<String>)> {
        let issue: Issue =
            serde_json::from_value(json!({"id": "1", "fields": {"attachment": files}})).unwrap();
        let read: Option<Vec<Named>> = comments.map(|comments| serde_json::from_value(comments).unwrap());
        let names = names(&known.iter().copied().collect(), read.as_deref());
        let now = Instant::parse("2026-12-20T09:01:00Z").unwrap();
        let (hang, stays) = of(&issue, names.as_deref(), (ACCOUNT, now));
        let come: Vec<String> = hang.attached.iter().map(|one| one.id.clone()).collect();
        let stay: Vec<String> = { stays.iter() }
            .map(|one| match one.why {
                NotHere::ForSome => format!("{} for some", one.id),
                NotHere::NoActivePerson => format!("{} nobody", one.id),
            })
            .collect();
        assert!(hang.is_silent || hang.count == come.len() + stay.len());
        (!hang.is_silent).then_some((come, stay))
    }

    fn note(id: &str, body: &str, more: &Value) -> Value {
        let mut note = json!({"id": id, "body": body});
        { note.as_object_mut().unwrap() }.extend(more.as_object().unwrap().clone());
        note
    }

    #[test]
    fn a_file_stays_that_a_comment_for_some_names_in_whatever_form() {
        let role = json!({"visibility": {"type": "role", "value": "Administrators"}});
        for (name, body) in [
            ("tunnel.png", "See !tunnel.png|width=40!"),
            ("timetable.pdf", "[^timetable.pdf] has it"),
            ("timetable.pdf", "[the times|^timetable.pdf]"),
            ("plan_(old).txt", "[^plan\\_(old).txt]"),
            ("a [b] {c}.txt", "[^a \\[b\\] \\{c\\}.txt]"),
            ("Screen 9.41\u{202f}AM.png", "!Screen 9.41 AM.png!"),
            ("notes.txt", "it is in notes.txt, somewhere"),
        ] {
            let all = [file("1", name, "kim"), file("2", "other.txt", "kim")];
            let (come, stay) = judged(&all, &["7"], Some(json!([note("7", body, &role)]))).unwrap();
            assert_eq!(
                (come, stay),
                (vec!["2".to_owned()], vec!["1 for some".to_owned()]),
                "{name}: {body}"
            );
        }
    }

    #[test]
    fn nothing_is_said_of_any_file_while_a_comment_for_some_has_no_text() {
        let all = [file("1", "a.txt", "kim")];
        let of = |body: Value| {
            let note = json!({"id": "7", "body": body, "jsdPublic": false});
            judged(&all, &["7"], Some(json!([note])))
        };
        assert_eq!(of(Value::Null), None);
        assert_eq!(of(json!("")).unwrap().0, ["1"]);
    }

    #[test]
    fn a_comment_that_everybody_may_read_holds_no_file_and_one_of_a_service_desk_does() {
        let all = [file("1", "a.txt", "kim")];
        let of = |more: Value| judged(&all, &[], Some(json!([note("7", "[^a.txt]", &more)]))).unwrap();
        assert_eq!(of(json!({})).0, ["1"]);
        assert_eq!(of(json!({"jsdPublic": true})).0, ["1"]);
        assert_eq!(of(json!({"jsdPublic": false})).1, ["1 for some"]);
        // It is for some by what was read before, and was let go of that since: the next look says so.
        assert_eq!(
            judged(&all, &["7"], Some(json!([note("7", "[^a.txt]", &json!({}))])))
                .unwrap()
                .1,
            ["1 for some"]
        );
    }

    #[test]
    fn of_two_files_of_one_name_nobody_can_tell_which_is_meant() {
        let role = json!({"visibility": {"type": "role", "value": "Administrators"}});
        let all = [
            file("1", "a.txt", "kim"),
            file("2", "a.txt", "dana"),
            file("3", "b.txt", "closed"),
        ];
        let (come, stay) = judged(&all, &["7"], Some(json!([note("7", "[^a.txt]", &role)]))).unwrap();
        assert_eq!(
            (come.len(), stay),
            (
                0,
                ["1 for some", "2 for some", "3 nobody"]
                    .map(str::to_owned)
                    .to_vec()
            )
        );
    }

    #[test]
    fn nothing_is_said_of_any_file_while_a_comment_for_some_is_not_at_hand() {
        let all = [file("1", "a.txt", "kim")];
        assert_eq!(judged(&all, &["7"], None), None);
        assert_eq!(
            judged(&all, &["7"], Some(json!([note("8", "", &json!({}))]))),
            None
        );
        // Of an issue with no such comment none has to be read.
        assert_eq!(judged(&all, &[], None).unwrap().0, ["1"]);
    }

    #[test]
    fn a_file_waits_until_it_is_a_minute_old_and_the_others_do_not() {
        let mut young = file("1", "a.txt", "kim");
        for (created, comes) in [
            ("2026-12-20T09:00:01.000+0000", 1),
            ("2026-12-20T10:00:00.000+0100", 2),
            ("2026-12-20T09:02:00.000+0000", 1),
        ] {
            young["created"] = json!(created);
            let (come, stay) = judged(&[young.clone(), file("2", "b.txt", "kim")], &[], None).unwrap();
            assert_eq!((come.len(), stay.len()), (comes, 0), "{created}");
        }
    }

    #[test]
    fn what_brigade_attached_itself_is_known_as_its_own() {
        let issue = json!({"id": "1", "fields": {"attachment": [file("1", "a.txt", ACCOUNT)]}});
        let issue: Issue = serde_json::from_value(issue).unwrap();
        let (hang, _) = of(
            &issue,
            Some(""),
            (ACCOUNT, Instant::parse("2026-12-21T09:00:00Z").unwrap()),
        );
        assert!(hang.attached[0].is_own);
    }
}
