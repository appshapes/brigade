//! What somebody said of a requirement: whether it holds, what of it does and what does not, and since when. Each mark
//! is a change of its own, so all of them are kept, with who said each. How the page reads a requirement, and whether
//! what was said of it is in doubt, is read here and written nowhere (`internal/harness/workitem/marks.go`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::change::{Change, MAX_CHANGES, MAX_ROADMAP, valid_id};
use crate::decisions::DecisionRef;
use crate::elsewhere::Theirs;
use crate::item::Item;
use crate::json::{Malformed, Members};
use crate::people::{People, Who};
use crate::projects::Requirement;
use crate::releases::{CARRIED, EARLIER, NOT_SAID, PLANNED, Release, WITHOUT, moment};
use crate::stands::{DONE, DROPPED, ENDED, LATER, ON_THE_LISTS, OPEN};
use crate::text::{block, cut};
use crate::time::Instant;
use crate::versions::valid_version;

pub const HOLDS: &str = "holds";
/// How a requirement reads that nobody marked.
const UNSAID: &str = "unsaid";
pub const IN_PART: &str = "in_part";
pub const DOES_NOT_HOLD: &str = "does_not_hold";
/// What was given up, of a requirement and of a work item.
const IS_DROPPED: &str = DROPPED;
/// Answers a doubt: what was said last is still so.
pub const SAME: &str = "same";
/// Takes an answer back: the one it names counts for nothing, as if nobody had given it.
pub const TAKEN_BACK: &str = "taken_back";

/// How an item that no longer counts for a requirement stands in what a mark considered.
const GONE: &str = "gone";

/// The cause of an edit of the demand.
const DEMAND: &str = "demand";
/// The cause of a release that came out with work for the requirement, and of one that a mark names and that was dropped.
const RELEASED: &str = "released";
const RELEASE_DROPPED: &str = "release_dropped";

/// The most characters of what holds, and of what does not.
pub const MAX_MARK_TEXT: usize = 2000;
/// The most releases a mark names.
pub const MAX_RELEASES_NAMED: usize = 8;
/// The most items that count for one requirement by serving it, and by breaking it.
const MAX_CONSIDERED: usize = 2000;
/// The most edits of a demand that a mark names.
const MAX_EDITS: usize = 200;
/// The most answers that one names that did not know each other. The latest are named; one that is left out counts on, and
/// the next answer names it.
const MAX_ANSWERS: usize = 200;
/// The most questions that an answer that a mark is still so says its writer was asked: the oldest. One it leaves out it was
/// not asked, which matters only once an answer before it is taken back.
pub(crate) const MAX_ASKED: usize = 200;

/// A mark as a change carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkFields {
    pub is: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub does: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub does_not: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<Since>,
    /// That it was so when it was written.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    /// What its writer had before them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub considered: Option<Considered>,
    /// The version of the mark that was wrong.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub corrects: String,
    /// The version of the mark that a "nothing changed" is said of, or of the answer that is taken back.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
}

/// From when a mark is true: when the last of its releases came out, a day, or since before this was kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct Since {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub before: bool,
}

/// How each item that counted for a requirement stood, by its id, and the edits of its demand, when somebody marked it
/// or said that nothing changed. What stands otherwise now is a doubt, so no clock is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Considered {
    /// The answers that its writer had before them: the versions of the marks and of the sames that no other of them
    /// named. An answer takes the place of those, and of what those knew, for all work of which its writer had read every
    /// change there was; of two that did not know each other both count ([`Board::views`]). One that names none knew none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    /// How far they had read each item and the roadmap item over it ([`ReadTo`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub read: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub serves: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub breaks: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<String>,
    /// How each of the items was in the releases it named, and which of the mark's own releases were dropped.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub releases: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<String>,
    /// Of an answer that a mark is still so, the questions that its writer was asked, each as [`Cause::asked`] writes it.
    /// When an answer that they took for good turns out to be none, theirs answers these and no other
    /// ([`Requirement::partly`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<String>,
}

/// When something was said or done, and by whom.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Said {
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// That it was done in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
}

/// One mark as it is read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Mark {
    /// Its name, by the change that wrote it.
    pub version: String,
    pub is: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub does: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub does_not: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<Since>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub corrects: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
    /// The decision that it follows from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<DecisionRef>,
    /// That a later mark took its place, because it was wrong.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub corrected: bool,
    /// That somebody took it back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub taken_back: bool,
    #[serde(flatten)]
    pub said: Said,
    /// That it counts for nothing: it was taken back, or the mark that it was said over was. Whatever reads an answer asks
    /// this (or [`Mark::gone`]), and never `taken_back`, which is only how that came.
    #[serde(skip)]
    lapsed: bool,
    #[serde(skip)]
    considered: Option<Considered>,
    /// The places of the answers that its writer had before them.
    #[serde(skip)]
    knew: Vec<usize>,
    /// The moment it is true from ([`Board::date`]).
    #[serde(skip)]
    from: Instant,
}

/// One change of a demand that nobody said was wording.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    pub version: String,
    pub decided: Option<DecisionRef>,
    pub said: Said,
}

/// How an item stood after one of its changes, in what a requirement asks of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Footing {
    pub said: Said,
    pub version: String,
    /// The changes after it that said how it stands though it stood so already: two people who finish one work item at
    /// once both did.
    pub also: Vec<String>,
    pub state: String,
    pub list: String,
    pub roadmap: String,
    pub serves: Vec<String>,
    pub breaks: Vec<String>,
    pub releases: Vec<String>,
}

/// What the page says of a requirement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reading<'a> {
    pub reads: &'static str,
    /// The mark that counts today, and those said for what is not so yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<&'a Mark>,
    /// The last that somebody said that `mark` is still so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same: Option<Still<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coming: Vec<&'a Mark>,
    /// The requirements that take its place, or will once they hold.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doubt: Option<Doubt<'a>>,
}

/// One answer that a mark is still so, and the version that takes it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Still<'a> {
    pub version: &'a str,
    #[serde(flatten)]
    pub said: &'a Said,
}

impl<'a> Still<'a> {
    #[must_use]
    pub fn of(mark: &'a Mark) -> Self {
        Self {
            version: &mark.version,
            said: &mark.said,
        }
    }
}

/// Why what was said last may not be so any more, the oldest cause first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Doubt<'a> {
    pub since: Instant,
    pub after: Vec<Cause<'a>>,
}

/// One thing that happened, and the item or the release it happened to; neither for an edit of the demand. Of an item
/// that slipped, the release is the one it was to go out in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Cause<'a> {
    pub cause: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub item: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub release: &'a str,
    #[serde(flatten)]
    pub said: Said,
    /// The version of the edit of the demand.
    #[serde(skip)]
    edit: &'a str,
}

impl Cause<'_> {
    /// The question in one line, its words with a space between them: an edit of the demand by its version, and else what
    /// happened to which item or release, and when.
    #[must_use]
    pub fn asked(&self) -> String {
        if self.cause == DEMAND {
            return format!("{DEMAND} {}", self.edit);
        }
        let at = self.said.at.rfc3339();
        let words = [self.cause, self.item, self.release, &at];
        words
            .into_iter()
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether an answer to that question, as [`Self::asked`] wrote it, answers this cause. A release that came out with work
    /// for the requirement is one question, whichever of its items somebody had not seen.
    #[must_use]
    pub fn answered_by(&self, asked: &str) -> bool {
        let words: Vec<&str> = asked.split(' ').collect();
        self.asked() == asked
            || self.cause == RELEASED
                && matches!(words[..], [RELEASED, release, when]
                    if release == self.release && Instant::read(when).is_some_and(|when| self.said.at <= when))
    }
}

/// Whether a line reads as [`Cause::asked`] writes one.
fn valid_asked(line: &str) -> bool {
    let words: Vec<&str> = line.split(' ').collect();
    match words[..] {
        [DEMAND, version] => valid_version(version),
        [DEMAND, ..] => false,
        [_, ref ids @ .., when] => {
            (1..=2).contains(&ids.len())
                && ids.iter().all(|id| valid_id(id))
                && Instant::read(when).is_some_and(|at| at.rfc3339() == when)
        }
        _ => false,
    }
}

/// What stands behind the requirements: every item that ever served one, that ever broke one and that was ever under a
/// roadmap item, by the other's id.
#[derive(Default)]
pub struct Behind<'a> {
    serving: BTreeMap<&'a str, Vec<&'a Item>>,
    breaking: BTreeMap<&'a str, Vec<&'a Item>>,
    under: BTreeMap<&'a str, Vec<&'a Item>>,
    /// The requirements that name another as the one they replace, by that one's id.
    replacing: BTreeMap<&'a str, Vec<&'a Requirement>>,
}

/// The first moment of a day, in UTC.
#[must_use]
pub fn start_of(day: &str) -> Option<Instant> {
    (day.len() == 10)
        .then(|| Instant::read(&format!("{day}T00:00:00Z")))
        .flatten()
}

/// The last second of a day, in UTC.
pub(crate) fn end_of(day: &str) -> Option<Instant> {
    start_of(day).map(|day| Instant {
        seconds: day.seconds + 24 * 3600 - 1,
        ..day
    })
}

/// Whether a text is a day, as 2026-12-24.
#[must_use]
pub fn valid_day(day: &str) -> bool {
    start_of(day).is_some()
}

/// Whether the day has begun at that moment, wherever it begins first: a mark says a day in its writer's time zone,
/// which no file carries.
#[must_use]
pub fn has_come(day: &str, at: Instant) -> bool {
    let latest = Instant {
        seconds: at.seconds + 14 * 3600,
        ..at
    };
    start_of(day).is_some_and(|from| from <= latest)
}

fn stand(word: &str) -> bool {
    [ON_THE_LISTS, LATER, DONE, DROPPED, ENDED, GONE].contains(&word)
}

fn is_ended(stands: &str) -> bool {
    [DONE, DROPPED, ENDED].contains(&stands)
}

impl MarkFields {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let since = members.get::<Members<'_>>("since")?;
        let considered = members.get::<Members<'_>>("considered")?;
        Ok(Self {
            is: members.text("is")?,
            does: members.text("does")?,
            does_not: members.text("does_not")?,
            since: since
                .map(|since| -> Result<Since, Malformed> {
                    Ok(Since {
                        releases: since.texts("releases")?.unwrap_or_default(),
                        date: since.text("date")?,
                        before: since.get("before")?.unwrap_or_default(),
                    })
                })
                .transpose()?,
            confirmed: members.get("confirmed")?.unwrap_or_default(),
            considered: considered
                .map(|had| -> Result<Considered, Malformed> {
                    let releases = had.get::<BTreeMap<String, Option<Members<'_>>>>("releases")?;
                    let releases = releases.unwrap_or_default().into_iter();
                    let releases = releases.filter_map(|(id, words)| Some((id, words?)));
                    let releases = releases.map(|(id, words)| Ok((id, words.all_words()?)));
                    Ok(Considered {
                        answers: had.texts("answers")?.unwrap_or_default(),
                        read: had.words("read")?,
                        serves: had.words("serves")?,
                        breaks: had.words("breaks")?,
                        edits: had.texts("edits")?.unwrap_or_default(),
                        releases: releases.collect::<Result<_, Malformed>>()?,
                        dropped: had.texts("dropped")?.unwrap_or_default(),
                        asked: had.texts("asked")?.unwrap_or_default(),
                    })
                })
                .transpose()?,
            corrects: members.text("corrects")?,
            of: members.text("of")?,
        })
    }

    /// What a reader makes of it; `None` when it says nothing this build knows.
    pub(crate) fn sanitize(mut self) -> Option<Self> {
        let taken = self.is == TAKEN_BACK;
        if !taken && ![HOLDS, IN_PART, DOES_NOT_HOLD, IS_DROPPED, SAME].contains(&self.is.as_str()) {
            return None;
        }
        self.does = cut(block(&self.does), MAX_MARK_TEXT);
        self.does_not = cut(block(&self.does_not), MAX_MARK_TEXT);
        if self.is != SAME && !taken || !valid_version(&self.of) {
            self.of.clear();
        }
        if taken && self.of.is_empty() {
            return None;
        }
        if taken || !valid_version(&self.corrects) {
            self.corrects.clear();
        }
        self.since = self.since.and_then(|since| {
            let mut releases: Vec<String> = Vec::new();
            for id in since.releases {
                if valid_id(&id) && !releases.contains(&id) && releases.len() < MAX_RELEASES_NAMED {
                    releases.push(id);
                }
            }
            let mut clean = Since::default();
            if !releases.is_empty() {
                clean.releases = releases;
            } else if valid_day(&since.date) {
                clean.date = since.date;
            } else if since.before {
                clean.before = true;
            } else {
                return None;
            }
            Some(clean)
        });
        if self.is == SAME || taken {
            self.does.clear();
            self.does_not.clear();
            (self.since, self.confirmed) = (None, false);
        }
        if let Some(had) = &mut self.considered {
            let mut kept = 0;
            had.read.retain(|id, to| {
                let keep = valid_id(id) && ReadTo::parse(to).is_some() && kept < MAX_CONSIDERED + MAX_ROADMAP;
                kept += usize::from(keep);
                keep
            });
            for words in [&mut had.serves, &mut had.breaks] {
                let mut kept = 0;
                words.retain(|id, word| {
                    let keep = valid_id(id) && stand(word) && kept < MAX_CONSIDERED;
                    kept += usize::from(keep);
                    keep
                });
            }
            for (versions, most) in [(&mut had.answers, MAX_ANSWERS), (&mut had.edits, MAX_EDITS)] {
                let mut seen = BTreeSet::new();
                versions.retain(|version| {
                    valid_version(version) && seen.len() < most && seen.insert(version.clone())
                });
            }
            let mut seen = BTreeSet::new();
            had.asked
                .retain(|line| valid_asked(line) && seen.len() < MAX_ASKED && seen.insert(line.clone()));
            for words in had.releases.values_mut() {
                let mut kept = 0;
                words.retain(|release, word| {
                    let known = [PLANNED, CARRIED, WITHOUT, NOT_SAID, EARLIER].contains(&word.as_str());
                    let keep = valid_id(release) && known && kept < MAX_RELEASES_NAMED;
                    kept += usize::from(keep);
                    keep
                });
            }
            let mut kept = 0;
            had.releases.retain(|id, words| {
                let keep = valid_id(id) && !words.is_empty() && kept < MAX_CONSIDERED;
                kept += usize::from(keep);
                keep
            });
            let mut seen = BTreeSet::new();
            had.dropped
                .retain(|id| valid_id(id) && seen.len() < MAX_RELEASES_NAMED && seen.insert(id.clone()));
        }
        Some(self)
    }

    /// The mark in the history's words, with those before it.
    fn words(&self, before: &[Mark]) -> Vec<String> {
        if self.is == TAKEN_BACK {
            return taken_back_words(&self.of, before);
        }
        let said = match self.is.as_str() {
            HOLDS => "said that it holds",
            IN_PART => "said that it holds in part",
            DOES_NOT_HOLD => "said that it does not hold",
            IS_DROPPED => "said that it was dropped",
            _ => "said that nothing changed",
        };
        let wrong = if self.corrects.is_empty() {
            ""
        } else {
            ", in the place of a mark that was wrong"
        };
        let took = |had: &Mark| had.is == TAKEN_BACK && had.of == self.of;
        let over = if self.is == SAME && before.iter().any(took) {
            ", over a mark that was taken back"
        } else {
            ""
        };
        vec![format!("{said}{wrong}{over}")]
    }
}

/// What was taken back and whose it was, and each answer that goes with it: nobody's answer is gone without a line that
/// says so.
fn taken_back_words(version: &str, before: &[Mark]) -> Vec<String> {
    let whose = |mark: &Mark| {
        let words = match mark.is.as_str() {
            HOLDS => "that it holds",
            IN_PART => "that it holds in part",
            DOES_NOT_HOLD => "that it does not hold",
            IS_DROPPED => "that it was dropped",
            _ => "that nothing changed",
        };
        if mark.said.by.is_empty() {
            words.to_owned()
        } else {
            format!("{words}, which {} had said", mark.said.by)
        }
    };
    let Some(at) = place_of(before, version) else {
        return vec!["took back an answer that is not here".to_owned()];
    };
    let with = goes_with(before, version).into_iter();
    std::iter::once(format!("took back {}", whose(&before[at])))
        .chain(with.map(|with| format!("with it goes {} over it", whose(with))))
        .collect()
}

/// The place of the answer with that version: a take-back is no answer.
fn place_of(marks: &[Mark], version: &str) -> Option<usize> {
    marks
        .iter()
        .rposition(|mark| mark.version == version && mark.is != TAKEN_BACK)
}

/// Every answer that the mark with that version is still so, which nobody has taken back: when that mark is taken back
/// they count for nothing.
fn goes_with<'a>(marks: &'a [Mark], version: &str) -> Vec<&'a Mark> {
    let took = |of: &Mark| marks.iter().any(|by| by.is == TAKEN_BACK && by.of == of.version);
    let with = marks.iter().filter(|mark| mark.is == SAME && mark.of == version);
    with.filter(|mark| !took(mark)).collect()
}

impl Said {
    pub(crate) fn new(change: &Change, by: &Who) -> Self {
        Self {
            at: change.at,
            by: by.name.clone(),
            by_id: by.id.clone(),
            session: change.session.clone(),
            theirs: change.theirs.clone(),
        }
    }

    pub(crate) fn of(change: &Change, people: &People) -> Self {
        Self::new(change, &people.by(change))
    }
}

/// What a mark is said of: its releases, its day, "before" or, with none of them, an empty text for when it was written.
fn moments(since: Option<&Since>) -> Vec<&str> {
    match since {
        None => vec![""],
        Some(since) if since.before => vec!["before"],
        Some(since) if !since.date.is_empty() => vec![&since.date],
        Some(since) => since.releases.iter().map(String::as_str).collect(),
    }
}

impl Mark {
    /// The mark a change carries, and what it is in the history's words.
    pub(crate) fn of(change: &Change, by: &Who, before: &[Self]) -> Option<(Self, Vec<String>)> {
        let mark = change.mark.as_ref()?;
        let read = Self {
            version: change.version().to_owned(),
            is: mark.is.clone(),
            does: mark.does.clone(),
            does_not: mark.does_not.clone(),
            since: mark.since.clone(),
            confirmed: mark.confirmed,
            corrects: mark.corrects.clone(),
            of: mark.of.clone(),
            decided: change.decided.clone(),
            corrected: false,
            taken_back: false,
            said: Said::new(change, by),
            lapsed: false,
            considered: mark.considered.clone(),
            knew: Vec::new(),
            from: Instant::default(),
        };
        Some((read, mark.words(before)))
    }

    /// Whether it counts: nobody corrected it or took it back, and it is a mark and no answer about another.
    pub(crate) fn says(&self) -> bool {
        !self.gone() && self.is != SAME && self.is != TAKEN_BACK
    }

    /// Whether the answer counts for nothing: corrected, taken back, or said over a mark that was taken back.
    #[must_use]
    pub fn gone(&self) -> bool {
        self.corrected || self.lapsed
    }

    /// Whether it says something of today, or of a day before it.
    fn today(&self) -> bool {
        self.confirmed && self.says()
    }
}

/// Says of each mark whether a later one corrected it or took it back, and which of those before it its writer had. A
/// correction that was taken back corrects nothing.
pub(crate) fn correct(marks: &mut [Mark]) {
    let mut places: BTreeMap<String, usize> = BTreeMap::new();
    for (at, mark) in marks.iter_mut().enumerate() {
        let named = mark.considered.iter().flat_map(|had| &had.answers);
        mark.knew = named.filter_map(|version| places.get(version).copied()).collect();
        places.insert(mark.version.clone(), at);
    }
    for at in 0..marks.len() {
        let (before, rest) = marks.split_at_mut(at);
        if rest[0].is == TAKEN_BACK
            && let Some(back) = place_of(before, &rest[0].of)
        {
            before[back].taken_back = true;
        }
    }
    for at in 0..marks.len() {
        let over = (marks[at].is == SAME)
            .then(|| place_of(marks, &marks[at].of))
            .flatten();
        marks[at].lapsed = marks[at].taken_back || over.is_some_and(|over| marks[over].taken_back);
        let (before, rest) = marks.split_at_mut(at);
        let mark = &rest[0];
        if mark.corrects.is_empty() || mark.lapsed {
            continue;
        }
        if let Some(wrong) = place_of(before, &mark.corrects) {
            before[wrong].corrected = true;
        }
    }
}

impl Footing {
    fn of(item: &Item, version: &str, said: Said) -> Self {
        Self {
            said,
            version: version.to_owned(),
            also: Vec::new(),
            state: item.state.clone(),
            list: item.list.clone(),
            roadmap: item.roadmap.clone(),
            serves: item.serves.clone(),
            breaks: item.breaks.clone(),
            releases: item.releases.clone(),
        }
    }

    fn is_that_of(&self, item: &Item) -> bool {
        self.state == item.state
            && self.list == item.list
            && self.roadmap == item.roadmap
            && self.serves == item.serves
            && self.breaks == item.breaks
            && self.releases == item.releases
    }
}

/// One change of an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Written {
    version: String,
    seq: i64,
    /// Whether it says how the item stands: its state, its list, or what it is linked to.
    stands: bool,
}

impl Written {
    pub(crate) fn new(change: &Change) -> Self {
        let stands = change.set.as_ref().is_some_and(|set| {
            set.state.is_some()
                || set.closed.is_some()
                || set.list.is_some()
                || set.kind.is_some()
                || set.roadmap.is_some()
                || set.serves.is_some()
                || set.breaks.is_some()
                || set.releases.is_some()
        });
        Self {
            version: change.version().to_owned(),
            seq: change.seq,
            stands,
        }
    }
}

impl Item {
    /// How far whoever has the first `all` changes of the item has read it.
    fn read(&self, all: usize) -> ReadTo<'_> {
        let had = &self.written[..all];
        ReadTo {
            last: had.last().map_or("", |last| &last.version),
            all,
            standing: had.iter().filter(|change| change.stands).count(),
        }
    }

    /// Whether somebody changed how the item stands, or what it is linked to, without knowing what somebody else had read of
    /// it, and that one not this. Whoever had the last change that was read writes a higher sequence. So one that was
    /// written beside it stands before it, where there are more than were read then, or after it with the same sequence, and
    /// no clock is asked. One that was made over exactly what was read counts as made after the answer.
    ///
    /// A comment beside it is no such change, but it tells of one: whoever comments there and then says how the item stands
    /// writes a higher sequence. Of an answer whose changes are not all here yet nobody knows.
    fn beside(&self, to: &str) -> bool {
        let Some(had) = ReadTo::parse(to) else { return true };
        let Some(at) = self.written.iter().position(|change| change.version == had.last) else {
            return true;
        };
        let all = at + 1;
        if all < had.all {
            return true;
        }
        let after = &self.written[all..];
        if all == had.all && after.iter().all(|change| change.seq > self.written[at].seq) {
            return false;
        }
        self.read(all).standing != had.standing || after.iter().any(|change| change.stands)
    }

    /// Adds a footing when the change left the item otherwise than the last.
    pub(crate) fn follow(&mut self, change: &Change, said: Said) {
        if self.trail.last().is_some_and(|had| had.is_that_of(self)) {
            let set = change.set.as_ref();
            let stands =
                set.is_some_and(|set| set.state.is_some() || set.list.is_some() || set.closed.is_some());
            if let Some(had) = self.trail.last_mut().filter(|_| stands) {
                had.also.push(change.version().to_owned());
            }
            return;
        }
        let now = Footing::of(self, change.version(), said);
        self.trail.push(now);
    }

    /// The last footing from which on what `is` reads is no longer what it was: in before it and not after it, or the
    /// other way round.
    pub(crate) fn crossed(&self, into: bool, is: impl Fn(&Footing) -> bool) -> Option<&Footing> {
        self.crossed_at(into, is).map(|at| &self.trail[at])
    }

    fn crossed_at(&self, into: bool, is: impl Fn(&Footing) -> bool) -> Option<usize> {
        (0..self.trail.len()).rev().find(|at| {
            let before = *at > 0 && is(&self.trail[at - 1]);
            is(&self.trail[*at]) == into && before != into
        })
    }
}

impl Requirement {
    /// The mark that counts today: of the confirmed ones the latest by the moment it is true from, then by the order
    /// they were written in.
    #[must_use]
    pub fn mark(&self) -> Option<&Mark> {
        let today = self.marks.iter().filter(|mark| mark.today());
        today.max_by_key(|mark| mark.from)
    }

    /// The last answer that this mark is still so.
    fn still_so(&self, mark: &Mark) -> Option<&Mark> {
        let mut last = self.marks.iter().rev();
        last.find(|one| one.is == SAME && one.of == mark.version && !one.gone())
    }

    /// Every answer that the mark with that version is still so, which counts for nothing once that one is taken back.
    #[must_use]
    pub fn goes_with(&self, version: &str) -> Vec<&Mark> {
        goes_with(&self.marks, version)
    }

    /// Whether it takes back an answer that is here.
    pub(crate) fn takes_back(&self, mark: &Mark) -> bool {
        mark.is == TAKEN_BACK && place_of(&self.marks, &mark.of).is_some()
    }

    fn ever_held(&self) -> bool {
        self.marks.iter().any(|mark| mark.today() && mark.is == HOLDS)
    }

    /// Whether it held, or held in part, before the mark `last`.
    fn held_before(&self, last: &Mark) -> bool {
        self.marks.iter().any(|mark| {
            mark.today() && [HOLDS, IN_PART].contains(&mark.is.as_str()) && mark.from <= last.from
        })
    }

    /// The marks that were said ahead: of each release, or of each other moment, the last one said, when nobody has
    /// confirmed it.
    fn coming(&self) -> Vec<&Mark> {
        let counts = |mark: &&Mark| mark.says();
        let mut coming = Vec::new();
        for (at, mark) in self.marks.iter().enumerate() {
            let later = self.marks[at + 1..].iter().filter(counts);
            let later: Vec<&str> = later.flat_map(|next| moments(next.since.as_ref())).collect();
            let mut said = moments(mark.since.as_ref()).into_iter();
            if counts(&mark) && !mark.confirmed && said.any(|of| !later.contains(&of)) {
                coming.push(mark);
            }
        }
        coming
    }

    /// The edits of the demand that a mark has to consider.
    fn last_edits(&self) -> &[Edit] {
        &self.edits[self.edits.len().saturating_sub(MAX_EDITS)..]
    }

    /// Marks every answer that the writer of the mark at that place had before them, and what the writers of those had.
    fn known_by(&self, place: usize, known: &mut [bool]) {
        let mut next = vec![place];
        while let Some(last) = next.pop() {
            for &had in &self.marks[last].knew {
                if !known[had] {
                    known[had] = true;
                    next.push(had);
                }
            }
        }
    }

    /// The versions of the answers that no other answer knew, the last first.
    pub(crate) fn last_answers(&self) -> Vec<String> {
        let mut known = vec![false; self.marks.len()];
        let mut last = Vec::new();
        for (at, mark) in self.marks.iter().enumerate().rev() {
            if last.len() < MAX_ANSWERS && !known[at] {
                last.push(mark.version.clone());
                self.known_by(at, &mut known);
            }
        }
        last
    }

    /// The places of the answers that count over the mark of today, by what they say of the work, and whether each was said
    /// over it: that mark, every answer that it is still so, and what its writer did not know. An answer that its writer had
    /// read counts only for work of which they had not read all, and one that somebody gave to another mark after this one
    /// was said counts for nothing. So does one that was taken back, or whose mark was.
    fn counting(&self, today: &Mark) -> Vec<(usize, bool)> {
        let now = self.marks.iter().position(|mark| mark.version == today.version);
        let now = now.unwrap_or_default();
        let mut before = vec![false; self.marks.len()];
        self.known_by(now, &mut before);
        let mut after = vec![false; self.marks.len()];
        let mut count = Vec::new();
        for (at, mark) in self.marks.iter().enumerate() {
            after[at] = mark.knew.iter().any(|&had| had == now || after[had]);
            if mark.lapsed || mark.is == TAKEN_BACK {
                continue;
            }
            let still = mark.is == SAME;
            let of_today = at == now || still && mark.of == today.version;
            if of_today || !after[at] && (still || mark.confirmed) {
                count.push((at, of_today || !before[at]));
            }
        }
        count
    }

    /// Whether the answer at that place, that a mark is still so, answers no more than what its writer was asked: they took
    /// an answer for good that counts for nothing, and had not heard so. Whatever that one had silenced was never put to
    /// them. `known` is the answers they had. A mark says how it is, whatever was asked.
    fn partly(&self, place: usize, known: &[bool]) -> bool {
        if self.marks[place].is != SAME {
            return false;
        }
        let knew = || self.marks.iter().zip(known).filter(|(_, known)| **known);
        let told: BTreeSet<&str> = knew()
            .filter(|(by, _)| by.is == TAKEN_BACK)
            .map(|(by, _)| by.of.as_str())
            .collect();
        knew().any(|(had, _)| {
            let heard =
                told.contains(had.version.as_str()) || had.is == SAME && told.contains(had.of.as_str());
            had.lapsed && !heard
        })
    }
}

/// How everything stood in the eyes of each answer that counts ([`Board::views`]).
struct Views<'a> {
    all: Vec<Considered>,
    /// The place of the answer that each view has an item from, by the item; `None` for none, in the eyes of nobody.
    from: BTreeMap<&'a str, Vec<Option<usize>>>,
    /// The answers that settle only what their writers were asked: the answers they knew, and those questions.
    partly: Vec<(Vec<bool>, &'a [String])>,
}

impl Views<'_> {
    /// Whether a cause that is found in that view was answered since, by somebody who was asked it.
    fn answered(&self, view: usize, item: &str, cause: &Cause<'_>) -> bool {
        let from = self.from.get(item);
        let had = from.and_then(|from| from[view.min(from.len() - 1)]);
        let mut partly = self.partly.iter();
        partly.any(|(knew, asked)| {
            had.is_none_or(|had| knew[had]) && asked.iter().any(|asked| cause.answered_by(asked))
        })
    }
}

impl Considered {
    /// Whether the answer had the item.
    fn has(&self, id: &str) -> bool {
        self.serves.contains_key(id) || self.breaks.contains_key(id)
    }

    /// Whether the item stands alike in both.
    fn same(&self, other: &Self, id: &str) -> bool {
        self.serves.get(id) == other.serves.get(id)
            && self.breaks.get(id) == other.breaks.get(id)
            && self.releases.get(id) == other.releases.get(id)
    }

    /// The edits, or the releases, of the questions of that kind which its writer was asked.
    fn asked_of(&self, cause: &str) -> Vec<String> {
        let of = |line: &String| {
            let (kind, rest) = line.split_once(' ')?;
            let first = rest.split(' ').next().filter(|_| kind == cause);
            first.map(str::to_owned)
        };
        self.asked.iter().filter_map(of).collect()
    }

    /// Takes how the item stood from an answer.
    fn take(&mut self, from: &Self, id: &str) {
        let word = |to: &mut BTreeMap<String, String>, from: &BTreeMap<String, String>| {
            to.extend(from.get(id).map(|word| (id.to_owned(), word.clone())));
        };
        word(&mut self.serves, &from.serves);
        word(&mut self.breaks, &from.breaks);
        let named = from.releases.get(id);
        self.releases
            .extend(named.map(|named| (id.to_owned(), named.clone())));
    }
}

/// How far somebody has read an item: the version of its last change, how many changes it had, and how many of those said
/// how it stands.
struct ReadTo<'a> {
    last: &'a str,
    all: usize,
    standing: usize,
}

impl std::fmt::Display for ReadTo<'_> {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "{}.{}.{}", self.last, self.all, self.standing)
    }
}

impl<'a> ReadTo<'a> {
    /// Reads what was written so; `None` for any other text.
    fn parse(text: &'a str) -> Option<Self> {
        let mut parts = text.split('.');
        let last = parts.next()?;
        let (all, standing) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let read = Self { last, all, standing };
        let good = valid_version(last) && (1..=MAX_CHANGES).contains(&all) && standing <= all;
        (good && read.to_string() == text).then_some(read)
    }
}

/// The items by their ids, each once, the first that count.
fn by_id<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<&'a Item> {
    let items: BTreeMap<&str, &Item> = items.into_iter().map(|item| (item.id.as_str(), item)).collect();
    items.into_values().take(MAX_CONSIDERED).collect()
}

/// What happened to an item that counts for a requirement between how it stood at the last answer and how it stands
/// now, or when it began to count. What is done under a roadmap item that is not is no cause: work goes on as it was meant
/// to.
fn serves_cause(was: &str, now: &str, itself: bool) -> Option<&'static str> {
    if was == now {
        return None;
    }
    match now {
        LATER => Some("put_off"),
        DROPPED => Some("dropped"),
        DONE | ENDED if itself => Some("ended"),
        ON_THE_LISTS if was == DONE || itself && is_ended(was) => Some("opened_again"),
        _ => None,
    }
}

/// The same of an item that breaks it: in doubt while no answer had it and it is not done and `out`, and again when it was dropped, came back, or was
/// mended while the mark still says that something is missing.
fn breaks_cause(was: Option<&str>, now: &str, today: &str, out: bool) -> Option<&'static str> {
    match (was.filter(|was| *was != GONE), now) {
        (None, DONE) if out => None,
        (None, _) => Some("breaks"),
        (Some(was), now) if was == now => None,
        (_, DROPPED) => Some("dropped"),
        (_, ENDED) => Some("ended"),
        (_, DONE) => (today != HOLDS).then_some("ended"),
        (Some(DONE), _) => Some("opened_again"),
        _ => None,
    }
}

impl Board {
    pub(crate) fn stood(&self, footing: &Footing) -> &'static str {
        self.stands_by_itself(&footing.state, &footing.list)
    }

    /// The change after which the item stands as it does now: of its own, of its roadmap item's when that one put it off,
    /// or the hiding of its list. Not itself is how it stands whatever its roadmap item does.
    pub(crate) fn turned(&self, item: &Item, itself: bool) -> Said {
        let Some(last) = item.trail.last() else {
            return Said::default();
        };
        let word = self.stood(last);
        let put_off = itself && word == ON_THE_LISTS && self.stands(item) == LATER;
        let above = self.roadmap_of(item).filter(|_| put_off);
        let so = |had: &&Footing| {
            self.stood(had) == word
                && above.is_none_or(|above| had.roadmap == above.id && !self.in_progress(&had.list))
        };
        let since = item.trail[..item.trail.len() - 1]
            .iter()
            .rev()
            .take_while(so)
            .last();
        let said = &since.unwrap_or(last).said;
        if let Some(put) = above
            .map(|above| self.turned(above, true))
            .filter(|put| put.at > said.at)
        {
            return put;
        }
        let hidden = self.hid.get(&item.list);
        let hidden = hidden.filter(|hid| item.state == OPEN && word == LATER && hid.at > said.at);
        hidden.unwrap_or(said).clone()
    }

    /// How the item stood when it began to count for the requirement: to say what finished work was for changes nothing
    /// that was said, and to open it again after that does. Its own changes are held against each other by their order,
    /// and only those of two things by their times.
    fn before(&self, item: &Item, id: &str, itself: bool) -> &'static str {
        let serves = |footing: &Footing| footing.serves.iter().any(|served| served == id);
        let above = self.roadmap_of(item).filter(|_| !itself);
        let began = match above {
            None => item.crossed_at(true, serves),
            Some(above) => item.crossed_at(true, |footing| footing.roadmap == above.id),
        };
        let Some(mut at) = began else {
            return ON_THE_LISTS;
        };
        let mut when = item.trail[at].said.at;
        let since = above.and_then(|above| above.crossed(true, serves));
        if let Some(since) = since.map(|since| since.said.at).filter(|since| *since > when) {
            when = since;
            at += item.trail[at..]
                .iter()
                .take_while(|had| had.said.at < when)
                .count();
        }
        self.stood_at(item, at, when, itself)
    }

    /// How the item stood before its step `next`, at the time `when`; before the first, as it was made. `itself` is with
    /// what its roadmap item did to it then.
    fn stood_at(&self, item: &Item, next: usize, when: Instant, itself: bool) -> &'static str {
        let Some(had) = item.trail.get(next.saturating_sub(1)) else {
            return ON_THE_LISTS;
        };
        let mut word = self.stood(had);
        let hidden_since = self.hid.get(&had.list).is_some_and(|hid| hid.at >= when);
        if word == LATER && had.state == OPEN && hidden_since {
            word = ON_THE_LISTS;
        }
        if !itself || word != ON_THE_LISTS || self.in_progress(&had.list) || item.is_roadmap() {
            return word;
        }
        let above = self.item(&had.roadmap).filter(|above| above.is_roadmap());
        let put_off = above.is_some_and(|above| {
            let next = above.trail.iter().take_while(|had| had.said.at < when).count();
            self.stood_at(above, next, when, false) == LATER
        });
        if put_off { LATER } else { word }
    }

    /// Whether the item stood otherwise at the footing by which `is` stopped being so than when it had begun to be.
    fn changed_within(&self, item: &Item, is: impl Fn(&Footing) -> bool) -> bool {
        item.crossed_at(false, &is).is_some_and(|left| {
            let within = item.trail[..left].iter().rev().take_while(|had| is(had)).count();
            self.stood(&item.trail[left]) != self.stood(&item.trail[left - within])
        })
    }

    /// The items behind the requirements.
    #[must_use]
    pub fn behind(&self) -> Behind<'_> {
        fn add<'a>(to: &mut BTreeMap<&'a str, Vec<&'a Item>>, id: &'a str, item: &'a Item) {
            let had = to.entry(id).or_default();
            if had.last().is_none_or(|last| last.id != item.id) {
                had.push(item);
            }
        }
        let mut behind = Behind::default();
        let requirements = self.requirements();
        if requirements.is_empty() {
            return behind;
        }
        for by in requirements {
            if !by.replaces.is_empty() && by.replaces != by.record.id {
                behind.replacing.entry(&by.replaces).or_default().push(by);
            }
        }
        for item in self.items() {
            for footing in &item.trail {
                for id in &footing.serves {
                    add(&mut behind.serving, id, item);
                }
                for id in &footing.breaks {
                    add(&mut behind.breaking, id, item);
                }
                if !footing.roadmap.is_empty() && !item.is_roadmap() {
                    add(&mut behind.under, &footing.roadmap, item);
                }
            }
        }
        behind
    }

    /// How an item stands in what the requirement asks of those that serve it, and whether it serves it itself.
    fn serves_for(&self, item: &Item, id: &str) -> (&'static str, bool) {
        if item.serves.iter().any(|served| served == id) {
            return (self.stands(item), true);
        }
        let above = self.roadmap_of(item);
        if above.is_some_and(|above| above.serves.iter().any(|served| served == id)) {
            // That its roadmap item was put off is said of that one.
            return (self.stands_by_itself(&item.state, &item.list), false);
        }
        (GONE, false)
    }

    /// What a mark of the requirement written now considers.
    #[must_use]
    pub fn considers(&self, requirement: &Requirement, behind: &Behind<'_>) -> Considered {
        let mut now = self.standing(requirement, behind);
        for item in behind.carriable(&requirement.record.id) {
            for read in [Some(item), self.roadmap_of(item)].into_iter().flatten() {
                let to = read.read(read.written.len());
                now.read.insert(read.id.clone(), to.to_string());
            }
        }
        now.answers = requirement.last_answers();
        now
    }

    /// How everything behind the requirement stands now.
    fn standing(&self, requirement: &Requirement, behind: &Behind<'_>) -> Considered {
        let id = requirement.record.id.as_str();
        let mut now = Considered::default();
        for item in behind.counted(id) {
            let word = self.serves_for(item, id).0;
            now.serves.insert(item.id.clone(), word.to_owned());
        }
        for item in behind.breakers(id) {
            let breaks = item.breaks.iter().any(|broken| broken == id);
            let word = if breaks { self.stands(item) } else { GONE };
            now.breaks.insert(item.id.clone(), word.to_owned());
        }
        let edits = requirement.last_edits().iter();
        now.edits = edits.map(|edit| edit.version.clone()).collect();
        for item in behind.carriable(id) {
            let named = self.in_releases(item).into_iter();
            let named: BTreeMap<_, _> = named.map(|(id, word)| (id.to_owned(), word.to_owned())).collect();
            if !named.is_empty() {
                now.releases.insert(item.id.clone(), named);
            }
        }
        now
    }

    /// Whether the answer takes the place, for an item, of the answers that its writer knew: when nobody changed the item,
    /// or the roadmap item over it, beside it, or when the item stands as the answer had it, which asks what its writer was
    /// asked.
    fn settles(&self, had: &Considered, id: &str, now: &Considered) -> bool {
        let Some(item) = self.item(id) else { return true };
        if had.same(now, id) {
            return true;
        }
        if had.read.get(id).is_none_or(|to| item.beside(to)) {
            return false;
        }
        let above = self.roadmap_of(item);
        let above = above.and_then(|above| Some((above, had.read.get(&above.id)?)));
        above.is_none_or(|(above, to)| !above.beside(to))
    }

    /// How everything stood in the eyes of whoever answered over the mark of today: one view, and more where the answers of
    /// two count for one item. `now` is how everything stands.
    ///
    /// An answer settles only what its writer had seen. For an item it takes the place of every answer they knew, unless
    /// somebody changed the item beside what they had read and it does not stand as they had it: then those count too. And
    /// of two answers that did not know each other both count, until somebody answers who had them. An edit of the demand
    /// and a release that was dropped are no standing: whoever saw one has answered it.
    ///
    /// One that answers only what its writer was asked ([`Requirement::partly`]) counts too, and takes the place of none
    /// before it: these count beside it, and where there is none, that nobody had answered does. What it was asked it has
    /// answered for all of them ([`Views::answered`]).
    fn views<'a>(&self, requirement: &'a Requirement, today: &Mark, now: &Considered) -> Views<'a> {
        let marks = &requirement.marks;
        let count = requirement.counting(today);
        let (mut answers, mut partly) = (Vec::new(), Vec::new());
        let mut view = Considered::default();
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for (at, over) in count {
            let Some(had) = &marks[at].considered else {
                continue;
            };
            let mut known = vec![false; marks.len()];
            requirement.known_by(at, &mut known);
            let some = requirement.partly(at, &known);
            if some {
                partly.push((known.clone(), had.asked.as_slice()));
            }
            if over && some {
                view.dropped.extend(had.asked_of(RELEASE_DROPPED));
                view.edits.extend(had.asked_of(DEMAND));
            } else if over {
                view.dropped.extend(had.dropped.iter().cloned());
                view.edits.extend(had.edits.iter().cloned());
            }
            ids.extend(had.serves.keys().chain(had.breaks.keys()).map(String::as_str));
            answers.push((at, had, known, some));
        }
        let mut views = vec![view];
        let mut from = BTreeMap::new();
        for id in ids {
            let mut counts: Vec<Option<(usize, &Considered)>> = Vec::new();
            let mut settle: Vec<&[bool]> = Vec::new();
            let mut whole = false;
            for (at, had, known, some) in answers.iter().rev() {
                if !had.has(id) || settle.iter().any(|knew| knew[*at]) {
                    continue;
                }
                counts.push(Some((*at, had)));
                whole |= !some;
                if !some && self.settles(had, id, now) {
                    settle.push(known);
                }
            }
            if !whole {
                counts.push(None);
            }
            while views.len() < counts.len() {
                // The last that counts for an item stands in every view after it.
                views.extend(views.last().cloned());
            }
            for (at, view) in views.iter_mut().enumerate() {
                if let Some((_, had)) = counts[at.min(counts.len() - 1)] {
                    view.take(had, id);
                }
            }
            from.insert(id, counts.iter().map(|had| had.map(|(at, _)| at)).collect());
        }
        Views {
            all: views,
            from,
            partly,
        }
    }

    /// Whether everything behind the requirement stands as it did at the last answer over its mark of today, and at each of
    /// several that did not know each other: to give that answer again would say nothing.
    #[must_use]
    pub fn seen(&self, requirement: &Requirement, behind: &Behind<'_>) -> bool {
        let Some(today) = requirement.mark() else {
            return false;
        };
        let now = self.standing(requirement, behind);
        let views = self.views(requirement, today, &now);
        views.all.iter().all(|had| self.as_in(&now, had, today))
    }

    /// Whether everything stands now as in what was considered.
    fn as_in(&self, now: &Considered, had: &Considered, today: &Mark) -> bool {
        let same = |now: &BTreeMap<String, String>, had: &BTreeMap<String, String>| {
            now.iter().all(|(id, word)| had.get(id) == Some(word))
        };
        let mut items = now.serves.keys().chain(now.breaks.keys());
        let mut dropped = self.dropped(today.since.as_ref());
        same(&now.serves, &had.serves)
            && same(&now.breaks, &had.breaks)
            && now.edits.iter().all(|edit| had.edits.contains(edit))
            && items.all(|id| now.releases.get(id) == had.releases.get(id))
            && dropped.all(|release| had.dropped.contains(&release.record.id))
    }

    /// How the page reads a requirement.
    #[must_use]
    pub fn reading<'a>(&'a self, requirement: &'a Requirement, behind: &Behind<'a>) -> Reading<'a> {
        let id = requirement.record.id.as_str();
        let mark = requirement.mark();
        let (mut replaced, mut replaced_by) = (false, Vec::new());
        for by in behind.replacing.get(id).into_iter().flatten() {
            let held = by.ever_held();
            if held || by.mark().is_none_or(|mark| mark.is != IS_DROPPED) {
                replaced_by.push(by.record.id.as_str());
            }
            replaced |= held;
        }
        let reads = match mark {
            _ if replaced => "replaced",
            None => UNSAID,
            Some(mark) => match mark.is.as_str() {
                HOLDS => HOLDS,
                IN_PART => IN_PART,
                IS_DROPPED => IS_DROPPED,
                _ if requirement.held_before(mark) => "no_longer",
                _ => "not_yet",
            },
        };
        let doubted = mark.filter(|mark| !replaced && mark.is != IS_DROPPED);
        Reading {
            reads,
            mark,
            same: mark.and_then(|mark| requirement.still_so(mark)).map(Still::of),
            coming: requirement.coming(),
            replaced_by,
            doubt: doubted.and_then(|mark| self.doubt(requirement, mark, behind)),
        }
    }

    /// What stands otherwise than when somebody last said that today's mark is so, in the eyes of any who had not seen the
    /// other's answer.
    fn doubt<'a>(
        &'a self,
        requirement: &'a Requirement,
        today: &'a Mark,
        behind: &Behind<'a>,
    ) -> Option<Doubt<'a>> {
        let views = self.views(requirement, today, &self.standing(requirement, behind));
        let mut after: Vec<Cause<'a>> = Vec::new();
        if today.is != DOES_NOT_HOLD {
            let edits = requirement.last_edits().iter();
            let answered = |edit: &&Edit| views.all.iter().any(|had| had.edits.contains(&edit.version));
            after.extend(edits.filter(|edit| !answered(edit)).map(|edit| Cause {
                cause: DEMAND,
                item: "",
                release: "",
                said: edit.said.clone(),
                edit: &edit.version,
            }));
        }
        for view in 0..views.all.len() {
            let before = after.len();
            for cause in self.causes(requirement, today, (&views, view), behind) {
                match after[..before].iter_mut().find(|had| had.happened(&cause)) {
                    None => after.push(cause),
                    Some(had) if cause.said.at > had.said.at => *had = cause,
                    Some(_) => {}
                }
            }
        }
        after.sort_by(|a, b| {
            (a.said.at, a.cause, a.item, a.release).cmp(&(b.said.at, b.cause, b.item, b.release))
        });
        let since = after.first()?.said.at;
        Some(Doubt { since, after })
    }

    /// What stands otherwise than one view had it.
    fn causes<'a>(
        &'a self,
        requirement: &'a Requirement,
        today: &'a Mark,
        (views, view): (&Views<'_>, usize),
        behind: &Behind<'a>,
    ) -> Vec<Cause<'a>> {
        let had = &views.all[view];
        let id = requirement.record.id.as_str();
        let mut after: Vec<Cause<'a>> = Vec::new();
        let of = |found: Option<(&'static str, Said)>, item: &'a Item| {
            found.map(|(cause, said)| Cause {
                cause,
                item: &item.id,
                release: "",
                said,
                edit: "",
            })
        };
        for item in behind.counted(id) {
            let was = had.serves.get(&item.id).map(String::as_str);
            let answered = was.filter(|was| *was != GONE);
            let (word, itself) = self.serves_for(item, id);
            let found = if word == GONE {
                self.left(item, id, was, behind)
                    .map(|left| ("unlinked", left.said.clone()))
            } else {
                let was = answered.unwrap_or_else(|| self.before(item, id, itself));
                serves_cause(was, word, itself).map(|cause| (cause, self.turned(item, itself)))
            };
            after.extend(of(found, item));
        }
        let breaks = |footing: &Footing| footing.breaks.iter().any(|broken| broken == id);
        for item in behind.breakers(id) {
            let was = had.breaks.get(&item.id).map(String::as_str);
            let found = if item.breaks.iter().any(|broken| broken == id) {
                breaks_cause(was, self.stands(item), &today.is, self.is_out(item)).map(|cause| {
                    let since = item.crossed(true, breaks).filter(|_| cause == "breaks");
                    (
                        cause,
                        since.map_or_else(|| self.turned(item, true), |since| since.said.clone()),
                    )
                })
            } else {
                let left = item.crossed(false, breaks).filter(|left| match was {
                    Some(GONE | DONE) => false,
                    Some(_) => true,
                    None => {
                        ![ON_THE_LISTS, DONE].contains(&self.stood(left)) && self.changed_within(item, breaks)
                    }
                });
                left.map(|left| ("unlinked", left.said.clone()))
            };
            after.extend(of(found, item));
        }
        let moved: BTreeSet<&str> = after.iter().map(|cause| cause.item).collect();
        let releases = self.release_causes(requirement, today, (views, view), behind, &moved);
        after.retain(|cause| !views.answered(view, cause.item, cause));
        after.extend(releases);
        after
    }

    /// Says from when each of a requirement's marks is true. One that is said of the moment it was written at comes after
    /// every mark before it in the order they were written in, though the clock of another machine ran ahead: its writer
    /// had read them.
    pub(crate) fn date(&self, marks: &mut [Mark]) {
        let mut last = Instant::NONE;
        for mark in marks {
            mark.from = self.since(mark);
            if mark.from == mark.said.at {
                mark.from = mark.from.max(last);
            }
            if mark.today() {
                last = last.max(mark.from);
            }
        }
    }

    /// The end of a mark's day, or when it was written if that was earlier; when the last of its
    /// releases came out; and when it was written if one of them is not out, or not on this board yet.
    fn since(&self, mark: &Mark) -> Instant {
        match &mark.since {
            None => mark.said.at,
            Some(since) if since.before => Instant::NONE,
            Some(since) if !since.date.is_empty() => moment(&since.date, mark.said.at),
            Some(since) => {
                let out = since.releases.iter().map(|id| self.release(id)?.out_at());
                let out: Option<Vec<Instant>> = out.collect();
                out.and_then(|out| out.into_iter().max()).unwrap_or(mark.said.at)
            }
        }
    }

    /// Whether what is said from that moment on is so already.
    #[must_use]
    pub fn is_so(&self, since: Option<&Since>, at: Instant) -> bool {
        match since {
            None => true,
            Some(since) if since.before => true,
            Some(since) if !since.date.is_empty() => has_come(&since.date, at),
            Some(since) => {
                let mut releases = since.releases.iter().map(|id| self.release(id));
                releases.all(|one| one.is_some_and(Release::is_out))
            }
        }
    }

    /// Those of the releases a mark is said of that were dropped.
    pub(crate) fn dropped<'a>(&'a self, since: Option<&'a Since>) -> impl Iterator<Item = &'a Release> {
        let named = since.into_iter().flat_map(|since| &since.releases);
        named.filter_map(|id| self.release(id)).filter(|one| one.dropped)
    }

    /// Whether every release that counts for the item is out with it.
    fn is_out(&self, item: &Item) -> bool {
        let named = self.in_releases(item);
        named.values().all(|word| [CARRIED, EARLIER].contains(word))
    }

    /// The place of the footing by which the item began to count for the requirement; `None` for one that does not count
    /// now.
    fn began(&self, item: &Item, id: &str) -> Option<usize> {
        let serves = |footing: &Footing| footing.serves.iter().any(|served| served == id);
        if item.serves.iter().any(|served| served == id) {
            return item.crossed_at(true, serves);
        }
        if item.breaks.iter().any(|broken| broken == id) {
            return item.crossed_at(true, |footing| footing.breaks.iter().any(|broken| broken == id));
        }
        let above = self.roadmap_of(item)?;
        if !above.serves.iter().any(|served| served == id) {
            return None;
        }
        let at = item.crossed_at(true, |footing| footing.roadmap == above.id)?;
        let since = above.crossed(true, serves)?.said.at;
        let later = item.trail[at + 1..].iter();
        Some(at + later.take_while(|had| had.said.at <= since).count())
    }

    /// What happened to the releases that the work is to go out in: an item left one, or it came out without it; one came
    /// out with work for the requirement; or one of the mark's own was dropped. `moved` is the items that are a cause
    /// already, by how they stand.
    fn release_causes<'a>(
        &'a self,
        requirement: &Requirement,
        today: &'a Mark,
        (views, view): (&Views<'_>, usize),
        behind: &Behind<'a>,
        moved: &BTreeSet<&str>,
    ) -> Vec<Cause<'a>> {
        let had = &views.all[view];
        let came_out = |release: &'a str, said: &Said| Cause {
            cause: RELEASED,
            item: "",
            release,
            said: said.clone(),
            edit: "",
        };
        let id = requirement.record.id.as_str();
        let mut out = Vec::new();
        let mut released: BTreeMap<&str, &Said> = BTreeMap::new();
        for item in behind.carriable(id) {
            let Some(began) = self.began(item, id) else {
                continue;
            };
            let since = item.trail[began].said.at;
            let mut answers = [&had.serves, &had.breaks].into_iter();
            let seen = answers.any(|words| words.get(&item.id).is_some_and(|word| word != GONE));
            let was: BTreeMap<&str, &str> = if seen {
                let words = had.releases.get(&item.id).into_iter().flatten();
                words.map(|(id, word)| (id.as_str(), word.as_str())).collect()
            } else {
                // What it named since it began to count, it was to go out in.
                let named = item.trail[began..].iter().flat_map(|footing| &footing.releases);
                named.map(|id| (id.as_str(), PLANNED)).collect()
            };
            let now = self.in_releases(item);
            for (release, word) in &now {
                if *word != CARRIED || was.get(release) == Some(&CARRIED) {
                    continue;
                }
                let Some(said) = self.release(release).and_then(|one| one.said_of(&item.id)) else {
                    continue;
                };
                if !seen && said.at < since || views.answered(view, &item.id, &came_out(release, said)) {
                    continue;
                }
                let last = released.entry(*release).or_insert(said);
                if said.at > last.at {
                    *last = said;
                }
            }
            if moved.contains(item.id.as_str()) || ![ON_THE_LISTS, DONE].contains(&self.stands(item)) {
                continue;
            }
            for (release, was) in was {
                let now = now.get(release).copied().unwrap_or_default();
                let slipped = self.slipped(item, release, was, now);
                let slipped = slipped.filter(|(_, said)| seen || said.at >= since);
                let slipped = slipped.map(|(release, said)| Cause {
                    cause: "slipped",
                    item: &item.id,
                    release,
                    said: said.clone(),
                    edit: "",
                });
                out.extend(slipped.filter(|cause| !views.answered(view, &item.id, cause)));
            }
        }
        out.extend(
            released
                .into_iter()
                .map(|(release, said)| came_out(release, said)),
        );
        let dropped = self.dropped(today.since.as_ref());
        let dropped = dropped.filter(|one| !had.dropped.contains(&one.record.id));
        out.extend(dropped.map(|one| Cause {
            cause: RELEASE_DROPPED,
            item: "",
            release: &one.record.id,
            said: one.dropped_by.clone(),
            edit: "",
        }));
        out
    }

    /// What took an item out of a release between how it was in it at the last answer and how it is now, with that
    /// release; `None` when nothing did.
    fn slipped<'a>(&'a self, item: &'a Item, id: &str, was: &str, now: &str) -> Option<(&'a str, &'a Said)> {
        let release = self.release(id);
        if now == WITHOUT && was != WITHOUT {
            return release.and_then(|one| Some((one.record.id.as_str(), one.said_of(&item.id)?)));
        }
        if now.is_empty() && [CARRIED, EARLIER].contains(&was) {
            // It was out, and that was taken back.
            let one = release?;
            let said = if one.dropped {
                Some(&one.dropped_by)
            } else {
                one.without(&item.id)
            };
            return Some((&one.record.id, said?));
        }
        if !now.is_empty() || was != PLANNED {
            return None;
        }
        let names = |footing: &Footing| footing.releases.iter().any(|named| named == id);
        if let Some(one) = release.filter(|one| one.dropped && item.releases.contains(&one.record.id)) {
            return Some((&one.record.id, &one.dropped_by));
        }
        let left = item.crossed_at(false, names)?;
        let named = item.trail[..left]
            .last()?
            .releases
            .iter()
            .find(|named| *named == id)?;
        Some((named, &item.trail[left].said))
    }

    /// The footing by which an item stopped counting for a requirement, when that is a cause: somebody who tidies up
    /// answers no doubt by it. One that no answer had, and that was open, or stood as it did when it was named, with
    /// nothing given up under it, was named by mistake.
    fn left<'a>(
        &self,
        item: &'a Item,
        id: &str,
        was: Option<&str>,
        behind: &Behind<'_>,
    ) -> Option<&'a Footing> {
        if was == Some(GONE) {
            return None;
        }
        let given_up = |stands: &str| [LATER, DROPPED].contains(&stands);
        let serves = |footing: &Footing| footing.serves.iter().any(|served| served == id);
        if let Some(left) = item.crossed(false, serves) {
            let mut under = behind.under.get(item.id.as_str()).into_iter().flatten();
            let counts = was.is_some()
                || self.stood(left) != ON_THE_LISTS && self.changed_within(item, serves)
                || item.is_roadmap()
                    && under.any(|work| given_up(self.stands_by_itself(&work.state, &work.list)));
            return counts.then_some(left);
        }
        // Under a roadmap item that serves it still: this one was taken off. When it is the other that stopped serving,
        // that one says so.
        let under = |footing: &Footing| {
            let above = self.item(&footing.roadmap).filter(|above| above.is_roadmap());
            above.is_some_and(|above| above.serves.iter().any(|served| served == id))
        };
        let at = item.crossed_at(false, under)?;
        let left = &item.trail[at];
        // Unless an answer had this work, it is held against how it stood when it began to count: under one that served
        // the requirement by then. One that came to serve it later says nothing of what was given up before.
        let served_by = |footing: &Footing, when: Instant| {
            let above = self.item(&footing.roadmap).filter(|_| under(footing));
            let then = above.and_then(|above| above.trail.iter().rfind(|had| had.said.at <= when));
            then.is_some_and(serves)
        };
        let steps = item.trail[..=at].windows(2).rev();
        let counted = steps.take_while(|step| served_by(&step[0], step[1].said.at));
        let began = counted.last().map(|step| self.stood(&step[0]));
        let stood = self.stood(left);
        let was_given_up = given_up(stood) && began.is_some_and(|began| began != stood);
        (stood != DONE && (was.is_some() || was_given_up)).then_some(left)
    }
}

/// A cause that is open: what it is, the ids of its item and of its release, and who did it when.
type Open = (&'static str, [String; 2], Said);

/// What was open on a board before an act: the causes that no answer had, by requirement, and the work items that were
/// done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Questions {
    causes: BTreeMap<String, Vec<Open>>,
    done: BTreeSet<String>,
    reads: BTreeMap<String, &'static str>,
}

/// A requirement that reads otherwise after an act than before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Turned<'a> {
    pub requirement: &'a str,
    pub was: &'static str,
    pub reads: &'static str,
}

/// A requirement that an act left with a question: `new` is what puts in doubt what was said of it and did not before,
/// and `done` the work items that serve it and became done while nobody has said whether it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Question<'a> {
    #[serde(serialize_with = "its_id")]
    pub requirement: &'a Requirement,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub new: Vec<Cause<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<&'a str>,
}

fn its_id<S: serde::Serializer>(one: &&Requirement, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&one.record.id)
}

impl Board {
    /// What is open on the board now; none on a board with no requirement, where nothing is asked.
    #[must_use]
    pub fn questions(&self) -> Option<Questions> {
        let requirements = self.requirements();
        if requirements.is_empty() {
            return None;
        }
        let behind = self.behind();
        let mut open = Questions::default();
        for one in requirements {
            let reading = self.reading(one, &behind);
            open.reads.insert(one.record.id.clone(), reading.reads);
            if let Some(doubt) = reading.doubt {
                let causes = doubt.after.iter();
                let causes = causes.map(|cause| {
                    let about = [cause.item.to_owned(), cause.release.to_owned()];
                    (cause.cause, about, cause.said.clone())
                });
                open.causes.insert(one.record.id.clone(), causes.collect());
            }
        }
        let done = self.items().filter(|item| self.stands(item) == DONE);
        open.done = done.map(|item| item.id.clone()).collect();
        Some(open)
    }

    /// The causes that were open for a requirement and are not now: what whoever answered is told, because one may have
    /// come while they read.
    #[must_use]
    pub fn answered<'a>(&self, before: &'a Questions, requirement: &str) -> Vec<Cause<'a>> {
        let mut had = before.of(requirement);
        let one = self.requirement(requirement).filter(|_| !had.is_empty());
        let behind = self.behind();
        if let Some(doubt) = one.and_then(|one| self.reading(one, &behind).doubt) {
            had.retain(|had| !doubt.after.iter().any(|now| now.is(had)));
        }
        had
    }

    /// Each requirement that reads otherwise than before, though nobody marked it: a release that came out on another day,
    /// or was dropped, changes the order of the marks that were said of it. In the page's order.
    #[must_use]
    pub fn reads_otherwise(&self, before: &Questions) -> Vec<Turned<'_>> {
        let behind = self.behind();
        let mut turned = Vec::new();
        for one in self.requirements() {
            if self.project(&one.project).is_none_or(|project| project.dropped) {
                continue;
            }
            let id = one.record.id.as_str();
            let reads = self.reading(one, &behind).reads;
            if let Some(&was) = before.reads.get(id).filter(|was| **was != reads) {
                turned.push(Turned {
                    requirement: id,
                    was,
                    reads,
                });
            }
        }
        turned
    }

    /// What the board leaves to say that was not open before, of every requirement of a project that is not dropped.
    #[must_use]
    pub fn to_say(&self, before: &Questions) -> Vec<Question<'_>> {
        let behind = self.behind();
        let mut asks = Vec::new();
        for one in self.requirements() {
            if self.project(&one.project).is_none_or(|project| project.dropped) {
                continue;
            }
            let id = one.record.id.as_str();
            let reading = self.reading(one, &behind);
            let (mut new, mut done) = (Vec::new(), Vec::new());
            if let Some(doubt) = reading.doubt {
                let had = before.of(id);
                new = doubt.after;
                new.retain(|cause| !had.iter().any(|had| had.is(cause)));
            } else if reading.reads == UNSAID {
                // Whoever took the only mark back is asked of all that is done.
                let was = before.reads.get(id);
                let again = was.is_some_and(|was| ![UNSAID, "replaced"].contains(was));
                let serving = behind.serving.get(id).into_iter().flatten();
                let mut serving: Vec<&Item> = serving
                    .copied()
                    .filter(|item| item.serves.iter().any(|served| served == id))
                    .filter(|item| self.stands(item) == DONE && (again || !before.done.contains(&item.id)))
                    .collect();
                serving.sort_by_key(|item| (item.number, item.created_at, &item.id));
                done = serving.into_iter().map(|item| item.id.as_str()).collect();
            }
            if !new.is_empty() || !done.is_empty() {
                asks.push(Question {
                    requirement: one,
                    new,
                    done,
                });
            }
        }
        asks
    }
}

impl Questions {
    fn of(&self, requirement: &str) -> Vec<Cause<'_>> {
        let causes = self.causes.get(requirement).into_iter().flatten();
        let causes = causes.map(|(cause, [item, release], said)| Cause {
            cause,
            item,
            release,
            said: said.clone(),
            edit: "",
        });
        causes.collect()
    }
}

impl Cause<'_> {
    /// Whether two views found one thing. A release that came out is one, whichever of its items a view had not.
    fn happened(&self, other: &Cause<'_>) -> bool {
        (self.cause, self.item, self.release) == (other.cause, other.item, other.release)
            && (self.cause == RELEASED || self.said.at == other.said.at)
    }

    /// Whether two are one question: the same thing happened to the same item or release, though it happened to it again;
    /// and of the demand, the same edit.
    fn is(&self, other: &Cause<'_>) -> bool {
        (self.cause, self.item, self.release) == (other.cause, other.item, other.release)
            && (self.cause != DEMAND || self.said.at == other.said.at)
    }
}

impl<'a> Behind<'a> {
    /// Every item that ever counted for the requirement by what it was for: those that served it, and those under one of
    /// them.
    fn counted(&self, id: &str) -> Vec<&'a Item> {
        let serving = self.serving.get(id).into_iter().flatten().copied();
        let above = serving.clone().filter(|item| item.is_roadmap());
        let under = above.filter_map(|item| self.under.get(item.id.as_str()));
        by_id(serving.chain(under.flatten().copied()))
    }

    /// Every item whose releases matter to a requirement: those that count for it and those that break it.
    fn carriable(&self, id: &str) -> Vec<&'a Item> {
        let breaking = self.breaking.get(id).into_iter().flatten().copied();
        by_id(self.counted(id).into_iter().chain(breaking))
    }

    fn breakers(&self, id: &str) -> Vec<&'a Item> {
        by_id(self.breaking.get(id).into_iter().flatten().copied())
    }
}
