//! A note: a comment that is for somebody. It stands on their Home in the app until they put it away or answer. The board
//! holds whom it is for and whether it was answered; who opened it and who put it away is a person's own, and no file of the
//! board has it.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::change::Change;
use crate::item::Comment;
use crate::people::{People, Who};
use crate::text::same_without_case;
use crate::time::Instant;
use crate::versions::valid_version;

/// Whether a label and an id of the board are that person's: by the ids where both have one, and by the labels otherwise.
fn is_member(label: &str, id: &str, who: (&str, &str)) -> bool {
    if !id.is_empty() && !who.1.is_empty() {
        return id == who.1;
    }
    !label.is_empty() && same_without_case(label, who.0)
}

impl Comment {
    /// The comment that a change of a work item carries.
    pub(crate) fn of(change: &Change, by: Who, people: &People) -> Self {
        let mut comment = Self {
            at: change.at,
            by_label: people.label_now(&by),
            by: by.name,
            by_id: by.id,
            session: change.session.clone(),
            text: change.comment.clone(),
            answers: change.answers.clone(),
            theirs: change.theirs.clone(),
            change: change.version().to_owned(),
            ..Self::default()
        };
        if !change.r#for.is_empty() || !change.for_id.is_empty() {
            let who = people.who(&change.r#for, &change.for_id, change.at);
            // Whoever is not here yet goes by no label: somebody who joins under their name is another.
            let is_here = people.now(&who.id).is_none_or(|person| !person.not_here);
            comment.for_label = if is_here {
                people.label_now(&who)
            } else {
                String::new()
            };
            (comment.r#for, comment.for_id) = (who.name, who.id);
            change.version().clone_into(&mut comment.version);
        }
        comment
    }

    /// Whether it is for somebody.
    #[must_use]
    pub fn is_note(&self) -> bool {
        !self.r#for.is_empty() || !self.for_id.is_empty()
    }
}

/// The most notes that one comment answers.
const MAX_ANSWERED: usize = 100;

/// Keeps of what a comment answers what can be a version, once.
pub(crate) fn answered(named: Vec<String>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for name in named {
        if valid_version(&name) && !all.contains(&name) && all.len() < MAX_ANSWERED {
            all.push(name);
        }
    }
    all
}

/// Says of each note whether the person it is for has answered it: whether a comment of theirs names it. A comment names the
/// notes that its writer had before them, so one that comes late, from a machine that was offline, is not answered by what was
/// written without it. A session names them only when its user has answered in words, because all of a member's sessions write
/// in their name.
pub(crate) fn read_notes(comments: &mut [Comment]) {
    for index in 0..comments.len() {
        let note = &comments[index];
        if !note.is_note() {
            continue;
        }
        let who = (note.for_label.as_str(), note.for_id.as_str());
        let answered = comments.iter().any(|one| {
            one.theirs.is_none()
                && one.answers.contains(&note.version)
                && is_member(&one.by_label, &one.by_id, who)
        });
        comments[index].answered = answered;
    }
}

/// The notes that a comment by the person's own hand answers, `who` being their label and their id: of those that their page `showed` them the ones for them that
/// wait, but for what they wrote to themselves. They are the one who comments there next, and those would be gone without a word.
pub(crate) fn answered_by_hand(comments: &[Comment], who: (&str, &str), showed: &[String]) -> Vec<String> {
    let theirs = comments.iter().filter(|one| {
        one.is_note()
            && !one.answered
            && showed.contains(&one.version)
            && is_member(&one.for_label, &one.for_id, who)
            && (one.theirs.is_some() || !is_member(&one.by_label, &one.by_id, who))
    });
    answered(theirs.map(|one| one.version.clone()).collect())
}

/// One note that waits, as the row of its work item has it: which, when it was written, and by whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Waiting<'a> {
    /// The change that wrote it.
    pub version: &'a str,
    /// When that was.
    pub at: Instant,
    /// Who wrote it, by the person's id; empty when nobody known did.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub by_id: &'a str,
}

/// The notes that wait, by the id of the person each is for, the oldest first.
pub(crate) fn waiting(comments: &[Comment]) -> BTreeMap<&str, Vec<Waiting<'_>>> {
    let mut all: BTreeMap<&str, Vec<Waiting<'_>>> = BTreeMap::new();
    let notes = comments
        .iter()
        .filter(|one| !one.answered && !one.for_id.is_empty());
    for note in notes {
        let (version, by_id) = (note.version.as_str(), note.by_id.as_str());
        all.entry(&note.for_id).or_default().push(Waiting {
            version,
            at: note.at,
            by_id,
        });
    }
    all
}
