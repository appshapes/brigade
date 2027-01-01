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
    #[serde(deserialize_with = "or_none")]
    body: String,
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
    /// How many are there, but for those that are too new.
    pub count: usize,
    /// Nothing can be said of any of them now.
    pub is_silent: bool,
    pub is_to_be_read_again: bool,
}

/// The texts of an issue's comments that only some may read: empty where it has none, and none where one of them is not at hand. `known` are
/// their ids as the issue had them, and `read` is what was read after it.
pub(super) fn names(known: &BTreeSet<&str>, read: Option<&[Named]>) -> Option<String> {
    let read = read.unwrap_or_default();
    let is_at_hand = |id: &&str| read.iter().any(|one| one.id == **id);
    if !known.iter().all(is_at_hand) {
        return None;
    }
    let for_some = read
        .iter()
        .filter(|one| one.some.is_some() || one.is_public == Some(false) || known.contains(one.id.as_str()));
    Some(
        for_some
            .map(|one| plain(&one.body))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// A text without the signs by which that form keeps others from being read as signs.
fn plain(text: &str) -> String {
    text.replace('\\', "")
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
            let again = Hang {
                is_to_be_read_again: true,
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
