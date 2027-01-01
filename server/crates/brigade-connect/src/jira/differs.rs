//! What is different here of a space that comes, in numbers. The app makes the sentences of them (`server/app/src/core/differs.ts`), beside
//! what the arrival says was left.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::source::{Behind, Line, ReleasesAre, SourceBoard};
use crate::withheld::clean;

/// One number for each line of the page, and the tool's own words where a line has some.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Differs {
    /// The key of the first of its issues that comes, or of any where none does.
    pub key: String,
    /// `epics` or `versions`.
    pub releases_are: &'static str,
    /// Those that are still to come out.
    pub releases: usize,
    pub epics: usize,
    pub above: usize,
    pub above_types: Vec<String>,
    pub subtasks: usize,
    /// The most frequent first.
    pub types: Vec<String>,
    pub finished: usize,
    pub lost: usize,
    /// Whether a picture stands in a text of what comes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_pictures: bool,
    pub for_some: usize,
    pub hidden: usize,
    /// What stands small under the texts, each kind once.
    pub rows: BTreeSet<Row>,
    pub more_fields: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Row {
    Due,
    Priority,
    Linked,
    ReportedBy,
}

/// Counts them on a space that was read whole. `stay` has the ids of those issues that do not come, because their copies here are not clear.
#[must_use]
pub fn differs(space: &SourceBoard, stay: &BTreeSet<String>) -> Differs {
    let comes = || space.cards.iter().filter(|card| !stay.contains(&card.id));
    let mut is = Differs {
        key: comes()
            .chain(&space.cards)
            .next()
            .map(|card| card.key.clone())
            .unwrap_or_default(),
        releases_are: match space.releases_are {
            Some(ReleasesAre::Versions) => "versions",
            _ => "epics",
        },
        releases: { space.releases.iter().flatten() }
            .filter(|one| !one.is_out)
            .count(),
        lost: comes().filter(|card| card.has_lost).count(),
        has_pictures: comes().any(|card| card.has_pictures),
        more_fields: space.more_fields,
        ..Differs::default()
    };
    for behind in &space.behind {
        match behind {
            Behind::ForSome(count) => is.for_some = *count,
            Behind::Hidden(count) => is.hidden = *count,
            Behind::Finished(count) => is.finished = *count,
            Behind::Epics(count) => is.epics = *count,
            Behind::AboveEpics { count, types } => {
                let types = types.iter().map(|name| clean(name).text);
                (is.above, is.above_types) = (*count, types.collect());
            }
        }
    }
    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    for card in comes() {
        // A tag with a key is an epic's name.
        for tag in card.tags.iter().filter(|tag| tag.key.is_empty()) {
            *types.entry(clean(&tag.name).text).or_default() += 1;
        }
        for line in &card.lines {
            is.rows.insert(match line {
                Line::Due(_) => Row::Due,
                Line::Priority(_) => Row::Priority,
                Line::Linked(_) => Row::Linked,
                Line::ReportedBy(_) => Row::ReportedBy,
                Line::PartOf(_) => {
                    is.subtasks += 1;
                    continue;
                }
            });
        }
    }
    let mut types: Vec<(String, usize)> = types.into_iter().collect();
    types.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    is.types = types.into_iter().map(|(name, _)| name).collect();
    is
}
