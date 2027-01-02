//! What the board's app reads of a board: every work item without its texts, what is no work item's, and a search
//! of the texts. The Go side has nothing of this: its commands print a folder.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Value, json};

use crate::board::Board;
use crate::change::{
    MAX_COMMENT, MAX_DESCRIPTION, MAX_LIST_NAME, MAX_LISTS, MAX_ROADMAP, MAX_TAG, MAX_TAGS, MAX_TITLE,
};
use crate::changed::{MAX_HAPPENED, MAX_WRITTEN};
use crate::decisions::{
    ANSWER, ANSWERED, APART, Decision, DecisionRef, MADE, MAX_DECISION, MAX_DECISION_LINK,
    MAX_DECISION_LINKS, MAX_OPTION, MAX_OPTIONS, OPEN, QUESTION, STANDS, TAKEN_BACK, decisions,
};
use crate::elsewhere::{EPIC, PersonElsewhere, ReleaseElsewhere, STANDS_OPEN, Theirs, is_by_its_release};
use crate::given::Given;
use crate::item::{Comment, Event, Item};
use crate::lists::List;
use crate::marks::{
    Behind, Cause, Footing, HOLDS, IN_PART, MAX_MARK_TEXT, MAX_RELEASES_NAMED, Mark, Question, Reading, Said,
    Still,
};
use crate::notes::{Waiting, waiting};
use crate::people::{Gateway, Named, Person, short_of};
use crate::projects::{
    MAX_HEADING, MAX_LABEL_OF_REQUIREMENT, MAX_LINKS, MAX_OUT_OF_SCOPE, MAX_PROJECT_NAME, MAX_PROJECT_TEXT,
    MAX_REQUIREMENT_TEXT, Project, Requirement, Text,
};
use crate::releases::{Contents, EARLIER, MAX_RELEASE, NOT_SAID, PLANNED, Release};
use crate::stands::{DONE, DROPPED, MAX_WAIT, MAX_WAITS, ON_THE_LISTS, Wait, state_words};
use crate::text::without_case;
use crate::time::Instant;
use crate::versions::{Standing, Writer};

/// The most characters a text may have, and the most of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub title: usize,
    pub description: usize,
    pub comment: usize,
    pub lists: usize,
    pub list_name: usize,
    pub tags: usize,
    pub tag: usize,
    pub roadmap: usize,
    pub waits: usize,
    pub wait: usize,
    /// Of a question and of an answer; of an option, and of why it was chosen or not.
    pub decision: usize,
    pub options: usize,
    pub option: usize,
    pub links: usize,
    pub link: usize,
}

pub const LIMITS: Limits = Limits {
    title: MAX_TITLE,
    description: MAX_DESCRIPTION,
    comment: MAX_COMMENT,
    lists: MAX_LISTS,
    list_name: MAX_LIST_NAME,
    tags: MAX_TAGS,
    tag: MAX_TAG,
    roadmap: MAX_ROADMAP,
    waits: MAX_WAITS,
    wait: MAX_WAIT,
    decision: MAX_DECISION,
    options: MAX_OPTIONS,
    option: MAX_OPTION,
    links: MAX_DECISION_LINKS,
    link: MAX_DECISION_LINK,
};

/// The most characters each text of a project and of a requirement may have, and the most requirements a work item
/// serves or breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectLimits {
    pub name: usize,
    pub text: usize,
    pub out_of_scope: usize,
    pub label: usize,
    pub heading: usize,
    pub title: usize,
    pub requirement_text: usize,
    /// What of a requirement holds, and what does not.
    pub mark: usize,
    pub comment: usize,
    pub links: usize,
    /// The name of a release, or of a line; and the most releases a work item, or a mark, names.
    pub release: usize,
    pub releases: usize,
}

pub const PROJECT_LIMITS: ProjectLimits = ProjectLimits {
    name: MAX_PROJECT_NAME,
    text: MAX_PROJECT_TEXT,
    out_of_scope: MAX_OUT_OF_SCOPE,
    label: MAX_LABEL_OF_REQUIREMENT,
    heading: MAX_HEADING,
    title: MAX_TITLE,
    requirement_text: MAX_REQUIREMENT_TEXT,
    mark: MAX_MARK_TEXT,
    comment: MAX_COMMENT,
    links: MAX_LINKS,
    release: MAX_RELEASE,
    releases: MAX_RELEASES_NAMED,
};

/// A work item without its texts, its comments counted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row<'a> {
    pub id: &'a str,
    pub number: i64,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub former_numbers: &'a [i64],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub former_keys: &'a [String],
    /// The number of its card in another tool, where it has another here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_there: Option<i64>,
    /// What the board in another tool is called that its card is on, or was on when that board was let go of.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub board_there: &'a str,
    /// What people call it by in another tool, where that is more than a number.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub key: &'a str,
    /// The tool where its card stands open and is marked as complete.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complete_on: Option<&'a str>,
    pub title: &'a str,
    pub list: &'a str,
    /// Where it stands in its list: a text to compare as it is with the others' there.
    pub place: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub assignee: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub assignee_id: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub assignee_may_be: &'a [String],
    pub tags: &'a [String],
    /// The mark as it was put on last: it counts while the item stands on the lists or as put off.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub urgent: bool,
    /// What was said of it last, and how it stands.
    pub state: &'a str,
    pub stands: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waits_on: Vec<Wait>,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub kind: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub roadmap: &'a str,
    /// Where a roadmap item is on the roadmap ([`Board::parts`]).
    #[serde(skip_serializing_if = "str::is_empty")]
    pub part: &'static str,
    /// The project it says it is in, and the one it is in: its own or its roadmap item's.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub project: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub in_project: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub serves: &'a [String],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub breaks: &'a [String],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub releases: &'a [String],
    /// How it is in each of them, which releases carried it that it does not name, and how it is in those that it is in
    /// because its roadmap item is.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub in_releases: BTreeMap<&'a str, &'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carried_by: Vec<&'a str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub with_roadmap: BTreeMap<&'a str, &'static str>,
    /// Whether it is done and out, so that the lists leave it out as they do what ended.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shipped: bool,
    pub created_at: Instant,
    pub updated_at: Instant,
    /// Whether it came from another tool and nothing has happened with it since.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub as_it_came: bool,
    /// How many files it has.
    #[serde(skip_serializing_if = "is_zero")]
    pub files: usize,
    pub comments: usize,
    /// How many of them each person wrote, their sessions' too: whoever reads this knows without the texts whether
    /// somebody else said something.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub commented: BTreeMap<&'a str, usize>,
    /// How many of them were there before the team followed the board that they are from: they are no news to anybody.
    #[serde(skip_serializing_if = "is_zero")]
    pub old_comments: usize,
    /// Who wrote the last of them with their own hand: empty when a session wrote it, so whoever reads this knows that this
    /// person has answered.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub answered_by: &'a str,
    /// The comments that are for somebody and that they have not answered, by their versions.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<&'a str, Vec<Waiting<'a>>>,
    /// What people were given with it by somebody else, by the id of the person.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub given: BTreeMap<String, Vec<Given>>,
}

/// Somebody a work item can be assigned to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Somebody<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// For one who was given that name: the label they go by, and who gave it, and when.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named: Option<&'a Named>,
    /// The ids of those who turned out to be this person.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub former_ids: Vec<&'a str>,
    /// Whether the team's owner has not said who they are.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// Whether their address is not to be cut at its at sign: somebody else goes or went by what is before it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// When the board had them first, for what goes by the order in which people came.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came: Option<Instant>,
    /// The id they had then, where they have another by now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came_as: Option<&'a str>,
    /// What they are in other tools, such as Trello.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub elsewhere: &'a [PersonElsewhere],
    /// Whether they are known from there alone, and cannot read the board yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_here: bool,
    /// What they or an owner of the team wrote of what they do.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub says: &'a str,
    /// For one that is no person but a gateway of the server's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gateway: Option<&'a Gateway>,
}

/// What of a board is no work item's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Frame<'a> {
    pub lists: &'a [List],
    pub past_lists: &'a [List],
    pub finished_list: Option<&'a str>,
    /// The ids of the open roadmap items, in order.
    pub roadmap: Vec<&'a str>,
    pub people: Vec<Somebody<'a>>,
    /// Every project that is not dropped, by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectRow<'a>>,
    /// The questions that wait for an answer, the oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<OpenQuestion<'a>>,
    /// The answers to what somebody asked with their own hand, the newest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Reply<'a>>,
}

/// How many answers a board names of those that one person was given.
const MOST_REPLIES: usize = 50;

/// An answer that somebody else gave to a question which a person put in the app, or a decision that took the question's
/// place: where it stands and to whom it is. A session is handed the answer to what it asked, and a person has it on their
/// Home.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reply<'a> {
    pub r#in: &'a str,
    pub version: &'a str,
    /// Who asked.
    pub to: &'a str,
    /// What was chosen, or said, on one line and cut where it is long: the page that it stands on has all of it.
    pub words: String,
    pub at: Instant,
    /// Whose answer it is, whoever wrote it down.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub by: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub by_id: &'a str,
    /// Whether a session of theirs decided it, and no person said it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_session: bool,
}

/// The texts of a comment, or of a decision, which has them in its parts.
fn said_in(comment: &Comment) -> Vec<&str> {
    let Some(decision) = &comment.decision else {
        return vec![&comment.text];
    };
    let options = decision.options.iter().flat_map(|one| [&one.text, &one.why]);
    [&decision.question, &decision.answer, &decision.why]
        .into_iter()
        .chain(options)
        .map(String::as_str)
        .collect()
}

/// A question that waits for its answer: where it stands, as `items/<id>`, and whom it asks, if anybody.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenQuestion<'a> {
    pub r#in: &'a str,
    pub version: &'a str,
    pub question: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub of: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub of_id: &'a str,
    /// The day an answer is needed by.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub needed_by: &'a str,
    /// It has answers that were given apart and are not alike.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub apart: bool,
    #[serde(flatten)]
    pub said: &'a Said,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde hands the field over so.
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// A project as the board names it: how many requirements it has, and how many of them read in each way. One that was
/// dropped or replaced reads in none of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProjectRow<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub requirements: usize,
    pub holds: usize,
    pub in_part: usize,
    pub does_not_hold: usize,
    /// Of those that do not hold, how many did before.
    #[serde(skip_serializing_if = "is_zero")]
    pub no_longer: usize,
    pub unsaid: usize,
    /// Of those that nobody has said today's state of, how many were said to hold with a release that is still to come.
    #[serde(skip_serializing_if = "is_zero")]
    pub awaits: usize,
    pub in_doubt: usize,
    /// Its releases, the dropped ones too, by line and when each came out: a work item names them by id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<ReleaseName<'a>>,
}

/// A release as the board names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReleaseName<'a> {
    pub id: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub line: &'a str,
    pub name: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub published: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dropped: bool,
    /// That it is an epic of another tool: those have no order, and none of them is the next.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub epic: bool,
    /// That it is not out after all, where the projects are listed: Home tells of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken_back: Option<TakenBack<'a>>,
    /// That it came out in another tool, there too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came_out: Option<CameOut<'a>>,
}

/// When a release came out and who said so, how many work items went out with it, and how many were to and did not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CameOut<'a> {
    #[serde(flatten)]
    pub said: &'a Said,
    pub went: usize,
    pub left: usize,
    /// The ids of the work items that were changed last by the release alone, when it came out or was taken back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub with_it: Vec<&'a str>,
}

/// When somebody said of a release that it is not out after all and who that was, and the ids of what it had carried.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TakenBack<'a> {
    #[serde(flatten)]
    pub said: &'a Said,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub had_carried: Vec<&'a str>,
    /// The ids of the work items that were changed last by the release alone, when it came out or was taken back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub with_it: Vec<&'a str>,
}

/// A release on its project's page, with the work items in it by number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReleaseRow<'a> {
    #[serde(flatten)]
    pub name: ReleaseName<'a>,
    /// Whether it has notes. What they say is asked for one release at a time ([`Board::notes_of`]): a page of many
    /// releases would carry them all.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_notes: bool,
    /// What it is in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<&'a ReleaseElsewhere>,
    /// What it came out with, and what it came out without.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<Work<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<Work<'a>>,
    /// What names it while nobody has said which.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unsaid: Vec<Work<'a>>,
    /// The ids of what it had carried, for one that is not out after all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub had_carried: Vec<&'a str>,
    /// What it came out with and was opened again since.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub again: Vec<Work<'a>>,
    /// What is to go out in it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<Work<'a>>,
    /// The roadmap items of what is to go out in it, or of what it carried once it is out, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roadmap: Vec<Goal<'a>>,
}

/// A roadmap item as a release has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Goal<'a> {
    pub id: &'a str,
    pub number: i64,
    pub title: &'a str,
    /// Its work items in this release.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub work: Vec<&'a str>,
    /// How much more of its work is still to go out and is not in this release.
    #[serde(skip_serializing_if = "is_zero")]
    pub more: usize,
    /// Of how much of its work nobody has said whether it was in this release.
    #[serde(skip_serializing_if = "is_zero")]
    pub unsaid: usize,
}

/// A work item as a project's page names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Work<'a> {
    pub id: &'a str,
    pub number: i64,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub key: &'a str,
    pub title: &'a str,
    pub stands: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub assignee: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waits_on: Vec<Wait>,
    /// When it was done, on work that serves a requirement of which nobody has said whether it holds: that is what asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_at: Option<Instant>,
}

/// What the app shows of the texts that something has, by their fields.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Texts<'a> {
    /// Who wrote the version shown of each that others stand beside.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub written: BTreeMap<&'static str, &'a Writer>,
    /// How many texts each has had that has had more than one.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub had: BTreeMap<&'static str, usize>,
}

impl<'a> Texts<'a> {
    fn of(each: [(&'static str, &'a Standing); 2]) -> Self {
        let writer = |(field, of): &(&'static str, &'a Standing)| Some((*field, of.by.as_ref()?));
        let turns = |(field, of): &(&'static str, &'a Standing)| (of.turns > 1).then_some((*field, of.turns));
        Self {
            written: each.iter().filter_map(writer).collect(),
            had: each.iter().filter_map(turns).collect(),
        }
    }

    /// Puts them beside what `whole` says already.
    fn put(&self, whole: &mut Value) {
        for (name, value) in json!(self).as_object().into_iter().flatten() {
            whole[name] = value.clone();
        }
    }
}

/// A requirement on its project's page, its comments counted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RequirementRow<'a> {
    pub id: &'a str,
    pub project: &'a str,
    pub label: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub former_labels: &'a [String],
    #[serde(skip_serializing_if = "str::is_empty")]
    pub heading: &'a str,
    /// Where it stands on the page: a text to compare as it is with the others' there.
    pub place: String,
    pub title: &'a Text,
    pub text: &'a Text,
    #[serde(flatten)]
    pub texts: Texts<'a>,
    /// How the page reads it.
    pub reads: &'static str,
    /// The mark that counts today, and those that say what is not so yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<&'a Mark>,
    /// The last that somebody said that `mark` is still so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same: Option<Still<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coming: Vec<&'a Mark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doubt: Option<InDoubt<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<&'a str>,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub replaces: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub served_by: Vec<Work<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub broken_by: Vec<Work<'a>>,
    pub comments: usize,
    /// What was decided on it and asked there, and then what its demand and its mark say they follow from.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<DecisionLine<'a>>,
    /// The work that serves it on which something was decided or asked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decided_in: Vec<DecidedIn<'a>>,
}

/// How much was decided or asked on a work item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DecidedIn<'a> {
    pub item: &'a str,
    pub count: usize,
}

/// A decision in a line of a page: an answer has the words of its question, and a question what came of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DecisionLine<'a> {
    pub r#in: &'a str,
    pub version: &'a str,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub of: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub of_id: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub given_by: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub given_by_id: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_session: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub given: &'a str,
    /// Why it ended that nobody answered: `default` where what was to be done then was done.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub how: &'a str,
    /// The kind of what a taking back took back: with an answer or a decision something is decided no longer, and with the
    /// others a question asks again.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub took: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub reads: &'static str,
    /// When what came of it was written, or else the question.
    pub at: Instant,
}

/// The most characters that a line has of one text: the whole stands where the decision does.
const IN_A_LINE: usize = 200;

/// A text on one line, cut where it is too long for that.
fn in_a_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(IN_A_LINE) {
        Some((end, _)) => format!("{}…", flat[..end].trim_end()),
        None => flat,
    }
}

/// The questions and the decisions that a page lists, which is not the answers: a question has those.
fn listed(comments: &[Comment]) -> impl Iterator<Item = &Decision> {
    decisions(comments).filter(|one| [QUESTION, MADE].contains(&one.kind) && one.reading.reads != TAKEN_BACK)
}

/// Whether something was decided with it that stands: a question that waits, was withdrawn or was closed has come to nothing.
fn is_decided(one: &Decision) -> bool {
    match one.kind {
        QUESTION => one.reading.reads == ANSWERED,
        MADE => [STANDS, APART].contains(&one.reading.reads),
        _ => false,
    }
}

/// Since when what was said of a requirement may not be so any more, and what happened, the oldest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InDoubt<'a> {
    pub since: Instant,
    pub after: Vec<Happened<'a>>,
}

/// One cause of a doubt, with the work item or the id of the release it happened to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Happened<'a> {
    pub cause: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<Work<'a>>,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub release: &'a str,
    #[serde(flatten)]
    pub said: Said,
}

/// One thing that changed for a project, with the work item it is about ([`crate::changed`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChangedRow<'a> {
    pub what: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub requirement: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub is: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<Work<'a>>,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub release: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub decision: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<&'a DecisionRef>,
    /// What `decision` or `decided` names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<DecisionLine<'a>>,
    #[serde(flatten)]
    pub said: Said,
}

/// One work item of a project that was finished, dropped or put off ([`crate::changed`]), with the roadmap item it is under.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FinishedRow<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<Work<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under: Option<Work<'a>>,
    #[serde(flatten)]
    pub said: Said,
}

/// One entry of a work item's or a roadmap item's history, by the id of the one it is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WrittenRow<'a> {
    pub item: &'a str,
    pub at: Instant,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub by: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub by_id: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub session: &'a str,
    /// For one that was made in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<&'a Theirs>,
    pub what: &'a str,
}

/// A requirement that an act left with a question: what puts it in doubt and did not before, or the work items that serve
/// it and became done while nobody has said whether it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToSay<'a> {
    pub requirement: RequirementRow<'a>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Happened<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<Work<'a>>,
}

/// What stands behind the requirements, and the work items that serve each and that break it, by its id and then by their
/// numbers.
#[derive(Default)]
struct Links<'a> {
    behind: Behind<'a>,
    serving: BTreeMap<&'a str, Vec<Work<'a>>>,
    breaking: BTreeMap<&'a str, Vec<Work<'a>>>,
}

/// Where a search found a work item or a requirement: what a requirement asks for is its title, and so is its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Title,
    Description,
    Comment,
}

/// What a search found, and of which kind there is more than it answers with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Search<'a> {
    pub found: Vec<Found<'a>>,
    /// More work items.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more_requirements: bool,
}

/// One work item or requirement that a search found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found<'a> {
    pub id: &'a str,
    pub r#in: Place,
    /// What is before the first word found, the word as it is written, and what is after.
    pub excerpt: [String; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<FoundRequirement<'a>>,
}

/// What the app says of a requirement it found, whose project it may not have read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FoundRequirement<'a> {
    pub project: &'a str,
    pub label: &'a str,
    pub title: &'a str,
    /// How the page reads it.
    pub reads: &'a str,
    /// Whether it was said to hold with a release that is still to come, and nobody has said how it is today.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub awaits: bool,
    /// The name of its project where that is dropped: the app has the names of the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dropped_project: Option<&'a str>,
}

/// What a search found, before it is put in order and cut.
struct Hit<'a> {
    id: &'a str,
    updated_at: Instant,
    /// With the name of its project where that is dropped.
    requirement: Option<(&'a Requirement, Option<&'a str>)>,
    /// Before everything else stand the requirements whose label is one of the words: the more of the words the name of
    /// its project has the sooner, and else in the order of the projects.
    rank: Rank,
    place: Place,
    text: &'a str,
    at: usize,
    length: usize,
}

type Rank = (bool, std::cmp::Reverse<usize>, usize);
const NOT_NAMED: Rank = (true, std::cmp::Reverse(0), 0);

/// The texts that a search looks in: the title's, the description's and each comment's.
fn texts_of<'a>(titles: &[&'a str], description: &'a str, comments: &'a [Comment]) -> Vec<(Place, &'a str)> {
    let titles = titles.iter().map(|text| (Place::Title, *text));
    titles
        .chain([(Place::Description, description)])
        .chain(
            comments
                .iter()
                .flat_map(said_in)
                .map(|text| (Place::Comment, text)),
        )
        .collect()
}

/// Where the first of `words` stands in the first text that has any, and its length, when every word is somewhere in
/// the texts or in `beside`, which is no text of its own and finds nothing alone.
fn first_of<'a>(
    texts: &[(Place, &'a str)],
    words: &[&str],
    beside: &str,
) -> Option<(Place, &'a str, usize, usize)> {
    // A character is one character without case too, so a place in the one text is that place in the other.
    let plain: Vec<String> = texts.iter().map(|(_, text)| without_case(text)).collect();
    let beside = without_case(beside);
    if !words
        .iter()
        .all(|word| beside.contains(word) || plain.iter().any(|text| text.contains(word)))
    {
        return None;
    }
    texts.iter().zip(&plain).find_map(|((place, text), plain)| {
        let (at, word) = words
            .iter()
            .filter_map(|word| Some((plain.find(word)?, word)))
            .min_by_key(|(at, word)| (*at, std::cmp::Reverse(word.len())))?;
        Some((*place, *text, plain[..at].chars().count(), word.chars().count()))
    })
}

/// How many releases are told of that came out or were taken back: Home has ten lines.
const MAX_RELEASES_TOLD: usize = 10;

/// Each of the work item's steps, as it stood before it and after it.
fn turns(item: &Item) -> impl Iterator<Item = (&Footing, &Footing)> {
    item.trail.windows(2).map(|pair| (&pair[0], &pair[1]))
}

fn release_name(release: &Release) -> ReleaseName<'_> {
    ReleaseName {
        id: &release.record.id,
        line: &release.line,
        name: &release.name,
        published: &release.published,
        dropped: release.dropped,
        epic: release.elsewhere.as_ref().is_some_and(|there| there.is == EPIC),
        taken_back: None,
        came_out: None,
    }
}

/// How many characters of a text an excerpt has before the word and after it.
const BEFORE: usize = 40;
const AFTER: usize = 100;

/// The longest question a search takes, in characters: what comes after is not looked for.
const MAX_QUERY: usize = 200;

/// One line of `text` around the character at `start`, where a word of `length` characters begins.
fn excerpt(text: &str, start: usize, length: usize) -> [String; 3] {
    let flat = |part: String| {
        let mut line = String::with_capacity(part.len());
        for c in part.chars() {
            let c = if c.is_whitespace() { ' ' } else { c };
            if c != ' ' || !line.ends_with(' ') {
                line.push(c);
            }
        }
        line
    };
    let from = start.saturating_sub(BEFORE);
    let mut characters = text.chars().skip(from);
    let before: String = characters.by_ref().take(start - from).collect();
    let word: String = characters.by_ref().take(length).collect();
    let after: String = characters.take(AFTER).collect();
    let cut = if from > 0 { "…" } else { "" };
    [format!("{cut}{}", flat(before)), word, flat(after)]
}

/// The decisions that a requirement's demand and one mark of it say they follow from.
fn named_by<'a>(one: &'a Requirement, mark: Option<&'a Mark>) -> impl Iterator<Item = &'a DecisionRef> {
    let mark = mark.and_then(|mark| mark.decided.as_ref());
    [one.title.decided.as_ref(), one.text.decided.as_ref(), mark]
        .into_iter()
        .flatten()
}

impl Board {
    /// The item's row, with the parts of the roadmap as [`Board::parts`] gives them.
    #[must_use]
    pub fn row<'a>(&'a self, item: &'a Item, parts: &BTreeMap<&str, &'static str>) -> Row<'a> {
        let mut commented = BTreeMap::new();
        // Whose comment it is: what somebody wrote in another tool is no news to them here.
        let whose = |comment: &'a Comment| match &comment.theirs {
            Some(theirs) => self.people.is_there(theirs).unwrap_or_default(),
            None => comment.by_id.as_str(),
        };
        let is_old = |comment: &Comment| comment.theirs.as_ref().is_some_and(|theirs| theirs.old);
        for by in item
            .comments
            .iter()
            .filter(|one| !is_old(one))
            .map(whose)
            .filter(|by| !by.is_empty())
        {
            *commented.entry(by).or_insert(0) += 1;
        }
        Row {
            id: &item.id,
            number: item.number,
            former_numbers: &item.former_numbers,
            former_keys: &item.former_keys,
            number_there: { item.elsewhere.as_ref() }
                .map(|from| from.number)
                .filter(|number| *number > 0 && *number != item.number),
            board_there: { item.elsewhere.as_ref() }.map_or("", |from| from.board.as_str()),
            key: item.key_there(),
            complete_on: { item.elsewhere.as_ref() }
                .filter(|from| from.is_complete() && from.stands == STANDS_OPEN)
                .map(|from| from.tool.as_str()),
            title: &item.title,
            list: &item.list,
            place: item.standing(),
            assignee: &item.assignee,
            assignee_id: &item.assignee_id,
            assignee_may_be: &item.assignee_may_be,
            tags: &item.tags,
            urgent: item.urgent,
            state: &item.state,
            stands: self.stands(item),
            waits_on: self.waits_shown(item),
            kind: &item.kind,
            roadmap: &item.roadmap,
            part: parts.get(item.id.as_str()).copied().unwrap_or_default(),
            project: &item.project,
            in_project: self.project_of(item).map_or("", |project| &project.record.id),
            serves: &item.serves,
            breaks: &item.breaks,
            releases: &item.releases,
            in_releases: self.hows(item, item.releases.iter().map(String::as_str)),
            carried_by: self.carried_by(item),
            with_roadmap: self.hows(item, self.with_roadmap(item)),
            shipped: self.shipped(item),
            created_at: item.created_at,
            updated_at: item.updated_at,
            as_it_came: item.as_it_came(),
            files: item.files.len(),
            comments: item.comments.len(),
            commented,
            old_comments: item.comments.iter().filter(|one| is_old(one)).count(),
            answered_by: item
                .comments
                .last()
                .filter(|last| last.session.is_empty())
                .map_or("", whose),
            notes: waiting(&item.comments),
            given: self.given(item),
        }
    }

    /// The work item with its texts, and its place and how it stands as its [`Row`] has them.
    #[must_use]
    pub fn whole(&self, item: &Item) -> Value {
        let mut whole = json!(item);
        Texts::of([("title", &item.titles), ("description", &item.descriptions)]).put(&mut whole);
        whole["place"] = item.standing().into();
        whole["stands"] = self.stands(item).into();
        let waits = self.waits_shown(item);
        if !waits.is_empty() {
            whole["waits_on"] = json!(waits);
        }
        if let Some(project) = self.project_of(item) {
            whole["in_project"] = project.record.id.as_str().into();
        }
        if let Some(part) = self.parts().get(item.id.as_str()).filter(|_| item.is_roadmap()) {
            whole["part"] = (*part).into();
        }
        for id in &item.releases {
            whole["in_releases"][id] = self.in_release(item, id).into();
        }
        let carried_by = self.carried_by(item);
        if !carried_by.is_empty() {
            whole["carried_by"] = carried_by.into();
        }
        let with_roadmap = self.hows(item, self.with_roadmap(item));
        if !with_roadmap.is_empty() {
            whole["with_roadmap"] = json!(with_roadmap);
        }
        if self.shipped(item) {
            whole["shipped"] = true.into();
        }
        if let Some(since) = self.in_progress_since(item) {
            whole["in_progress_since"] = json!(since);
        }
        whole
    }

    /// How the item is in each of those releases.
    fn hows<'a>(
        &self,
        item: &Item,
        releases: impl IntoIterator<Item = &'a str>,
    ) -> BTreeMap<&'a str, &'static str> {
        let each = releases.into_iter();
        each.map(|id| (id, self.in_release(item, id))).collect()
    }

    fn work<'a>(&'a self, item: &'a Item) -> Work<'a> {
        Work {
            id: &item.id,
            number: item.number,
            key: item.key_there(),
            title: &item.title,
            stands: self.stands(item),
            assignee: &item.assignee,
            waits_on: self.waits_shown(item),
            done_at: None,
        }
    }

    /// Causes as an answer has them, each with its work item.
    #[must_use]
    pub fn happened<'a>(&'a self, causes: Vec<Cause<'a>>) -> Vec<Happened<'a>> {
        let of = |cause: Cause<'a>| Happened {
            cause: cause.cause,
            item: self.item(cause.item).map(|item| self.work(item)),
            release: cause.release,
            said: cause.said,
        };
        causes.into_iter().map(of).collect()
    }

    fn requirement_row<'a>(&'a self, one: &'a Requirement, links: &mut Links<'a>) -> RequirementRow<'a> {
        let id = one.record.id.as_str();
        let reading = self.reading(one, &links.behind);
        let mut served_by = links.serving.remove(id).unwrap_or_default();
        if reading.reads == "unsaid" {
            for work in served_by.iter_mut().filter(|work| work.stands == DONE) {
                work.done_at = self.item(work.id).map(|item| self.turned(item, true).at);
            }
        }
        let decided_in = served_by.iter().filter_map(|work| {
            let all = decisions(&self.item(work.id)?.comments);
            let count = all.filter(|one| is_decided(one)).count();
            (count > 0).then_some(DecidedIn { item: work.id, count })
        });
        RequirementRow {
            id,
            project: &one.project,
            label: &one.label,
            former_labels: &one.former_labels,
            heading: &one.heading,
            place: one.standing(),
            title: &one.title,
            text: &one.text,
            texts: Texts::of([("title", &one.title.standing), ("text", &one.text.standing)]),
            reads: reading.reads,
            mark: reading.mark,
            same: reading.same,
            coming: reading.coming,
            doubt: reading.doubt.map(|doubt| InDoubt {
                since: doubt.since,
                after: self.happened(doubt.after),
            }),
            replaced_by: reading.replaced_by,
            replaces: &one.replaces,
            decided_in: decided_in.collect(),
            decisions: self.decisions_of(one, reading.mark),
            served_by,
            broken_by: links.breaking.remove(id).unwrap_or_default(),
            comments: one.record.comments.len(),
        }
    }

    /// Those on a requirement, and then those elsewhere that its demand and its mark name and the board has.
    fn decisions_of<'a>(&'a self, one: &'a Requirement, mark: Option<&'a Mark>) -> Vec<DecisionLine<'a>> {
        let mut named: Vec<&DecisionRef> = Vec::new();
        for by in named_by(one, mark) {
            let own = by.r#in.strip_prefix("requirements/") == Some(one.record.id.as_str());
            if !own && !named.contains(&by) {
                named.push(by);
            }
        }
        listed(&one.record.comments)
            .chain(named.into_iter().filter_map(|by| self.decision(by)))
            .map(|one| self.line(one))
            .collect()
    }

    /// A decision in a line.
    fn line<'a>(&'a self, one: &'a Decision) -> DecisionLine<'a> {
        // What takes an answer back is of the answer, and that of the question.
        let at = |version: &str| {
            let mut all = decisions(self.comments_at(&one.r#in));
            all.find(|had| !version.is_empty() && had.version == version)
        };
        let mut of = Some(one);
        for _ in 0..2 {
            of = of.and_then(|of| {
                if of.question.is_empty() {
                    at(&of.to)
                } else {
                    Some(of)
                }
            });
        }
        let question = of.map_or("", |of| &of.question);
        let took = Some(one).filter(|one| one.kind == TAKEN_BACK);
        let last = one.reading.settled.last().and_then(|by| self.decision(by));
        let last = last.unwrap_or(one);
        DecisionLine {
            r#in: &one.r#in,
            version: &one.version,
            kind: one.kind,
            question: in_a_line(question),
            of: &one.of,
            of_id: &one.of_id,
            chosen: last
                .options
                .iter()
                .filter(|option| option.chosen)
                .map(|option| in_a_line(&option.text))
                .collect(),
            answer: in_a_line(&last.answer),
            given_by: &last.given_by,
            given_by_id: &last.given_by_id,
            by_session: last.by_session,
            given: &last.given,
            how: &last.how,
            took: took.and_then(|one| at(&one.to)).map_or("", |of| of.kind),
            reads: one.reading.reads,
            at: last.said.at,
        }
    }

    /// The questions as an answer has them.
    #[must_use]
    pub fn asked<'a>(&'a self, questions: Vec<Question<'a>>) -> Vec<ToSay<'a>> {
        if questions.is_empty() {
            return Vec::new();
        }
        let mut links = self.links();
        let of = |question: Question<'a>| ToSay {
            requirement: self.requirement_row(question.requirement, &mut links),
            after: self.happened(question.new),
            done: question
                .done
                .into_iter()
                .filter_map(|id| Some(self.work(self.item(id)?)))
                .collect(),
        };
        questions.into_iter().map(of).collect()
    }

    fn links(&self) -> Links<'_> {
        let mut links = Links {
            behind: self.behind(),
            ..Links::default()
        };
        for item in self.by_number() {
            for id in &item.serves {
                links.serving.entry(id).or_default().push(self.work(item));
            }
            for id in &item.breaks {
                links.breaking.entry(id).or_default().push(self.work(item));
            }
        }
        links
    }

    /// The projects whose pages have the work item: those of the releases it names or that say something of it, and of the requirements that it, or a
    /// roadmap item it is under, serves or breaks, or did once, since a doubt can name it still.
    #[must_use]
    pub fn pages_of(&self, item: &Item) -> Vec<String> {
        let above = item.trail.iter().filter_map(|had| self.item(&had.roadmap));
        let trails = above.chain([item]).flat_map(|item| &item.trail);
        let linked: BTreeSet<&String> = trails
            .flat_map(|had| had.serves.iter().chain(&had.breaks))
            .collect();
        let of = linked
            .into_iter()
            .filter_map(|id| Some(self.requirement(id)?.project.clone()));
        // A release has the work under its roadmap items too.
        let above = item.trail.iter().filter_map(|had| self.item(&had.roadmap));
        let trails = above.chain([item]).flat_map(|item| &item.trail);
        let named = trails.flat_map(|had| &had.releases);
        let said_in = self.said_in.get(&item.id).into_iter().flatten();
        let named: BTreeSet<&String> = named.chain(said_in).collect();
        let in_releases = named
            .into_iter()
            .filter_map(|id| Some(self.release(id)?.project.clone()));
        of.chain(in_releases).collect()
    }

    /// A release with the work items in it.
    #[must_use]
    pub fn release_row<'a>(&'a self, release: &'a Release) -> ReleaseRow<'a> {
        self.row_of(release, &self.contents())
    }

    fn had_carried<'a>(&'a self, release: &Release) -> Vec<&'a str> {
        let had = self.carried(release).0;
        had.into_iter().map(|item| item.id.as_str()).collect()
    }

    /// The ids of the releases that Home can have a line for: the last that came out or were taken back. Of those that came out only such as did in
    /// another tool, since its board is followed. To tell of one that somebody published here as well, leave the tool out of it.
    fn told_last(&self) -> BTreeSet<&String> {
        let told = |release: &Release| match release.is_out() {
            true => { release.came_out.theirs.as_ref() }
                .is_some_and(|theirs| !theirs.old && !release.dropped)
                .then_some(release.came_out.at),
            // Also one that was dropped since: it was taken back all the same.
            false => release.was_out().then_some(release.out.at),
        };
        let mut all: Vec<(Instant, &Release)> = { self.releases().into_iter() }
            .filter_map(|release| Some((told(release)?, release)))
            .collect();
        all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        all.truncate(MAX_RELEASES_TOLD);
        all.into_iter().map(|(_, release)| &release.record.id).collect()
    }

    fn taken_back<'a>(&'a self, release: &'a Release) -> TakenBack<'a> {
        TakenBack {
            said: &release.out,
            had_carried: self.had_carried(release),
            with_it: self.only_by(release),
        }
    }

    fn came_out<'a>(&'a self, release: &'a Release) -> CameOut<'a> {
        let carried = self.carried(release).0;
        let went: BTreeSet<&str> = { carried.iter().filter(|item| !item.is_roadmap()) }
            .map(|item| item.id.as_str())
            .collect();
        // What was dropped or put off before was not to go out in it any more, though it still named it.
        let is_left = |item: &&Item| {
            let left = |(had, is): (&Footing, &Footing)| {
                let word = self.stood(had);
                is.said.at == release.came_out.at
                    && had.releases.contains(&release.record.id)
                    && !is.releases.contains(&release.record.id)
                    && (word == ON_THE_LISTS || word == DONE)
            };
            !item.is_roadmap() && !went.contains(item.id.as_str()) && turns(item).any(left)
        };
        CameOut {
            said: &release.came_out,
            went: went.len(),
            left: self.items().filter(is_left).count(),
            with_it: self.only_by(release),
        }
    }

    /// The ids of the work items that were changed last by the release alone, when it came out or was taken back: its line says it of all of them.
    /// What ended with it long ago and does not come back is one of them too, with nothing said of it when the release was taken back.
    fn only_by<'a>(&'a self, release: &Release) -> Vec<&'a str> {
        let id = &release.record.id;
        let (carried, without) = self.carried(release);
        let named: BTreeSet<&str> = { carried.iter().chain(&without) }
            .map(|item| item.id.as_str())
            .collect();
        let states = [state_words(DONE, OPEN), state_words(OPEN, DONE)];
        let is_link = |words: &str| {
            words == "said which release it is for" || words == "said that it is for no release now"
        };
        // That a release which was dropped there has it no more is nothing else, and nobody's act.
        let only_leaves = |item: &Item, event: &Event| {
            let leaves = |(had, is): (&Footing, &Footing)| {
                let others = had.releases.iter().filter(|one| *one != id);
                is.said.at == event.at && had.releases.contains(id) && others.eq(&is.releases)
            };
            release.dropped
                && event.at >= release.dropped_by.at
                && !release.turned.contains(&event.at)
                && event.by.is_empty()
                && event.theirs.is_some()
                && is_link(&event.what)
                && turns(item).any(leaves)
        };
        let only = |item: &&Item| {
            let mut last = { item.history.iter().rev() }
                .filter(|one| !one.is_quiet)
                .skip_while(|one| only_leaves(item, one))
                .peekable();
            let Some(at) = { last.peek() }
                .map(|one| one.at)
                .filter(|at| release.turned.contains(at))
            else {
                return false;
            };
            let has_turned = turns(item)
                .any(|(had, is)| is.said.at == at && had.releases.contains(id) != is.releases.contains(id));
            // What comes back stands between others in its list: that it got a place there is nothing more that somebody did.
            let is_its_own = |words: &str| {
                is_link(words) && has_turned
                    || words.starts_with("placed in ")
                    || states.iter().any(|one| one == words)
                    || is_by_its_release(words)
            };
            (has_turned || named.contains(item.id.as_str()))
                && last
                    .take_while(|one| one.at == at)
                    .all(|one| one.what.split("; ").all(is_its_own))
        };
        self.items().filter(only).map(|item| item.id.as_str()).collect()
    }

    /// The row of a release with what is in it.
    fn row_of<'a>(&'a self, release: &'a Release, contents: &Contents<'a>) -> ReleaseRow<'a> {
        let mut row = ReleaseRow {
            name: release_name(release),
            has_notes: release.has_notes(),
            elsewhere: release.elsewhere.as_ref(),
            carried: Vec::new(),
            had_carried: Vec::new(),
            without: Vec::new(),
            unsaid: Vec::new(),
            again: Vec::new(),
            planned: Vec::new(),
            roadmap: Vec::new(),
        };
        let id = release.record.id.as_str();
        for item in contents.within(id) {
            match self.in_release(item, id) {
                PLANNED => row.planned.push(self.work(item)),
                NOT_SAID => row.unsaid.push(self.work(item)),
                EARLIER => row.again.push(self.work(item)),
                _ => {}
            }
        }
        if release.is_out() {
            let of = |items: Vec<&'a Item>| items.into_iter().map(|item| self.work(item)).collect();
            let (carried, without) = self.carried(release);
            (row.carried, row.without) = (of(carried), of(without));
        } else if release.was_out() {
            row.had_carried = self.had_carried(release);
        }
        let all = contents.goes_out(release);
        row.roadmap = { contents.goals(release).into_iter() }
            .map(|(above, more, unsaid)| Goal {
                id: &above.id,
                number: above.number,
                title: &above.title,
                work: {
                    all.iter()
                        .filter(|item| !item.is_roadmap() && item.roadmap == above.id)
                }
                .map(|item| item.id.as_str())
                .collect(),
                more,
                unsaid,
            })
            .collect();
        row
    }

    /// The notes of one release, with those that were written at the same time beside them.
    #[must_use]
    pub fn notes_of(&self, release: &Release) -> Value {
        json!({"id": release.record.id, "notes": release.notes})
    }

    /// A project's page: its texts, its requirements in their order, its comments and its history.
    #[must_use]
    pub fn whole_project(&self, project: &Project) -> Value {
        let mut links = self.links();
        let of = self.requirements().into_iter();
        let rows: Vec<RequirementRow<'_>> = of
            .filter(|one| one.project == project.record.id)
            .map(|one| self.requirement_row(one, &mut links))
            .collect();
        let mut whole = json!(project);
        let scope = &project.out_of_scope.standing;
        Texts::of([("text", &project.text.standing), ("out_of_scope", scope)]).put(&mut whole);
        whole["requirements"] = json!(rows);
        let releases = self.releases().into_iter();
        let releases = releases.filter(|one| one.project == project.record.id && !one.dropped);
        let contents = self.contents();
        let releases = releases.map(|one| self.row_of(one, &contents));
        let releases: Vec<ReleaseRow<'_>> = releases.collect();
        whole["releases"] = json!(releases);
        whole
    }

    /// A requirement as its project's page has it, with its comments and its history in whole.
    #[must_use]
    pub fn whole_requirement(&self, requirement: &Requirement) -> Value {
        let mut whole = json!(self.requirement_row(requirement, &mut self.links()));
        let record = &requirement.record;
        whole["comments"] = json!(record.comments);
        whole["history"] = json!(record.history);
        whole["created_at"] = json!(record.created_at);
        whole["updated_at"] = json!(record.updated_at);
        whole
    }

    /// What changed for a project from a moment on, the latest first and at most [`MAX_HAPPENED`], and how much more
    /// there is.
    #[must_use]
    pub fn changed_rows<'a>(&'a self, project: &Project, from: Instant) -> (Vec<ChangedRow<'a>>, usize) {
        let mut all = self.changed(project, from);
        let more = all.len().saturating_sub(MAX_HAPPENED);
        all.truncate(MAX_HAPPENED);
        let rows = all.into_iter().map(|one| {
            let own = DecisionRef {
                r#in: match (one.requirement, one.item) {
                    ("", "") => format!("projects/{}", project.record.id),
                    ("", item) => format!("items/{item}"),
                    (requirement, _) => format!("requirements/{requirement}"),
                },
                version: one.decision.to_owned(),
            };
            let named = one.decided.or_else(|| (!one.decision.is_empty()).then_some(&own));
            ChangedRow {
                what: one.what,
                requirement: one.requirement,
                is: one.is,
                item: self.item(one.item).map(|item| self.work(item)),
                release: one.release,
                decision: one.decision,
                decided: one.decided,
                line: named.and_then(|by| self.decision(by)).map(|one| self.line(one)),
                said: one.said,
            }
        });
        (rows.collect(), more)
    }

    /// What work of a project was finished, dropped or put off from a moment on, the latest first and at most
    /// [`MAX_HAPPENED`], and how much more there is.
    #[must_use]
    pub fn finished_rows<'a>(&'a self, project: &Project, from: Instant) -> (Vec<FinishedRow<'a>>, usize) {
        let mut all = self.finished_since(project, from);
        let more = all.len().saturating_sub(MAX_HAPPENED);
        all.truncate(MAX_HAPPENED);
        let work = |id: &str| self.item(id).map(|item| self.work(item));
        let rows = all.into_iter().map(|one| FinishedRow {
            item: work(one.item),
            under: work(one.under),
            said: one.said,
        });
        (rows.collect(), more)
    }

    /// What was written on work items and roadmap items from a moment on and before another, the oldest first: the last
    /// [`MAX_WRITTEN`] of it, and how much more there is before these.
    #[must_use]
    pub fn written_rows(&self, from: Instant, until: Instant) -> (Vec<WrittenRow<'_>>, usize) {
        let mut rows: Vec<WrittenRow<'_>> = Vec::new();
        for item in self.items() {
            let mut within = item.history.iter().collect::<Vec<_>>();
            within.retain(|one| (from..until).contains(&one.at) && !one.is_quiet);
            rows.extend(within.into_iter().map(|one| WrittenRow {
                item: &item.id,
                at: one.at,
                by: &one.by,
                by_id: &one.by_id,
                session: &one.session,
                theirs: one.theirs.as_ref(),
                what: &one.what,
            }));
        }
        // Those of one work item stay in the order that its history has them in.
        rows.sort_by_key(|one| one.at);
        let more = rows.len().saturating_sub(MAX_WRITTEN);
        rows.drain(..more);
        (rows, more)
    }

    fn project_rows(&self) -> Vec<ProjectRow<'_>> {
        let mut rows: Vec<ProjectRow<'_>> = Vec::new();
        let mut at = BTreeMap::new();
        for project in self.projects().into_iter().filter(|project| !project.dropped) {
            at.insert(project.record.id.as_str(), rows.len());
            rows.push(ProjectRow {
                id: &project.record.id,
                name: &project.name,
                ..ProjectRow::default()
            });
        }
        if rows.is_empty() {
            return rows;
        }
        let told = self.told_last();
        for release in self.releases() {
            if let Some(row) = at.get(release.project.as_str()).and_then(|at| rows.get_mut(*at)) {
                let is_told = told.contains(&release.record.id);
                row.releases.push(ReleaseName {
                    taken_back: (is_told && !release.is_out()).then(|| self.taken_back(release)),
                    came_out: (is_told && release.is_out()).then(|| self.came_out(release)),
                    ..release_name(release)
                });
            }
        }
        let behind = self.behind();
        for requirement in self.requirements() {
            if let Some(row) = at
                .get(requirement.project.as_str())
                .and_then(|at| rows.get_mut(*at))
            {
                row.requirements += 1;
                let reading = self.reading(requirement, &behind);
                match reading.reads {
                    HOLDS => row.holds += 1,
                    IN_PART => row.in_part += 1,
                    "not_yet" => row.does_not_hold += 1,
                    "no_longer" => {
                        row.does_not_hold += 1;
                        row.no_longer += 1;
                    }
                    "unsaid" => {
                        row.unsaid += 1;
                        row.awaits += usize::from(self.awaits(&reading));
                    }
                    _ => {}
                }
                row.in_doubt += usize::from(reading.doubt.is_some());
            }
        }
        rows
    }

    /// Whether a requirement of which nobody has said how it is today was said to hold, in part too, with a release that is
    /// still to come. Once every release that was named is out, whoever knows is asked; what names one that was dropped is
    /// said of nothing.
    fn awaits(&self, reading: &Reading<'_>) -> bool {
        let of = |mark: &&Mark| -> Option<bool> {
            let since = mark.since.as_ref().filter(|since| !since.releases.is_empty())?;
            let releases: Option<Vec<_>> = since.releases.iter().map(|id| self.release(id)).collect();
            let releases = releases.filter(|all| all.iter().all(|one| !one.dropped))?;
            Some(releases.iter().all(|one| one.is_out()))
        };
        let holds = |mark: &&&Mark| [HOLDS, IN_PART].contains(&mark.is.as_str());
        reading.reads == "unsaid"
            && reading.coming.iter().all(|mark| of(mark) != Some(true))
            && reading
                .coming
                .iter()
                .filter(holds)
                .any(|mark| of(mark) == Some(false))
    }

    /// Everything but the work items.
    #[must_use]
    pub fn frame(&self) -> Frame<'_> {
        let mut former: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, now) in self.people.former() {
            former.entry(now).or_default().push(id);
        }
        let in_short = self.people.in_short();
        let is_anothers = |who: &Person, name: &str| {
            let had = in_short.get(&without_case(short_of(name)));
            name.contains('@') && had.is_some_and(|had| had.iter().any(|id| *id != who.id))
        };
        Frame {
            lists: &self.lists.current,
            past_lists: &self.lists.past,
            finished_list: self.finished_list().map(|list| list.key.as_str()),
            roadmap: self.roadmap().iter().map(|item| item.id.as_str()).collect(),
            people: self
                .people
                .everyone()
                .map(|who| {
                    let former_ids = former.remove(who.id.as_str()).unwrap_or_default();
                    let ids = former_ids.iter().copied().chain([who.id.as_str()]);
                    let came = self.people.came(ids);
                    Somebody {
                        id: &who.id,
                        // A file can have a person with no name; a label of theirs says more than an id.
                        name: [who.name.as_str()]
                            .into_iter()
                            .chain(who.labels.iter().map(|had| had.label.as_str()))
                            .find(|name| !name.is_empty())
                            .unwrap_or(&who.id),
                        named: who.named.as_ref().filter(|_| !who.name.is_empty()),
                        former_ids,
                        came: came.map(|(at, _)| at),
                        waits: who.waits,
                        whole: [who.name.as_str(), who.label()]
                            .iter()
                            .any(|name| is_anothers(who, name)),
                        came_as: came.map(|(_, id)| id).filter(|id| *id != who.id),
                        elsewhere: &who.elsewhere,
                        not_here: who.not_here,
                        says: &who.says,
                        gateway: who.gateway.as_ref(),
                    }
                })
                .collect(),
            projects: self.project_rows(),
            asked: self.open_questions(),
            replies: self.replies(),
        }
    }

    /// The answers that stand to what people asked in the app, on work, on projects and on requirements that are not dropped.
    fn replies(&self) -> Vec<Reply<'_>> {
        let mut projects = self.projects();
        projects.retain(|project| !project.dropped);
        let is_there = |id: &str| projects.iter().any(|project| project.record.id == id);
        let requirements = self
            .requirements()
            .into_iter()
            .filter(|one| is_there(&one.project));
        let places = self.items().map(|item| &item.comments);
        let places = places
            .chain(projects.iter().map(|project| &project.record.comments))
            .chain(requirements.map(|one| &one.record.comments));
        let mut replies = Vec::new();
        // One decision can take the place of several questions of theirs.
        let mut told: BTreeSet<(&str, &str)> = BTreeSet::new();
        for comments in places {
            let asked = |one: &&Decision| {
                one.kind == QUESTION && one.said.session.is_empty() && !one.said.by_id.is_empty()
            };
            for put in decisions(comments).filter(asked) {
                let settled = put.reading.settled.iter().filter_map(|by| self.decision(by));
                for one in settled.filter(|one| [ANSWER, MADE].contains(&one.kind)) {
                    let (by, by_id) = if one.given_by.is_empty() && one.given_by_id.is_empty() {
                        (&one.said.by, &one.said.by_id)
                    } else {
                        (&one.given_by, &one.given_by_id)
                    };
                    let to = put.said.by_id.as_str();
                    if by_id == to || !told.insert((to, one.version.as_str())) {
                        continue;
                    }
                    let chosen = one.options.iter().filter(|option| option.chosen);
                    let chosen: Vec<&str> = chosen.map(|option| option.text.as_str()).collect();
                    replies.push(Reply {
                        r#in: &one.r#in,
                        version: &one.version,
                        to,
                        words: if chosen.is_empty() {
                            in_a_line(&one.answer)
                        } else {
                            in_a_line(&chosen.join("; "))
                        },
                        at: one.said.at,
                        by,
                        by_id,
                        by_session: one.by_session,
                    });
                }
            }
        }
        replies.sort_by(|one, other| (other.at, other.version).cmp(&(one.at, one.version)));
        let mut had: BTreeMap<&str, usize> = BTreeMap::new();
        replies.retain(|one| {
            let had = had.entry(one.to).or_default();
            *had += 1;
            *had <= MOST_REPLIES
        });
        replies
    }

    /// Whether anybody ever wrote a decision or a question on it.
    #[must_use]
    pub fn has_decisions(&self) -> bool {
        self.items()
            .any(|item| decisions(&item.comments).next().is_some())
            || self
                .projects()
                .iter()
                .any(|one| decisions(&one.record.comments).next().is_some())
            || self
                .requirements()
                .iter()
                .any(|one| decisions(&one.record.comments).next().is_some())
    }

    /// The open questions on work that is on the lists, on requirements that ask for something still, and on projects.
    fn open_questions(&self) -> Vec<OpenQuestion<'_>> {
        let is_open = |one: &Decision| one.kind == QUESTION && [OPEN, APART].contains(&one.reading.reads);
        let items = self.items().filter(|item| self.stands(item) == ON_THE_LISTS);
        let mut projects = self.projects();
        projects.retain(|project| !project.dropped);
        let mut requirements = self.requirements();
        requirements.retain(|one| {
            decisions(&one.record.comments).any(is_open)
                && projects.iter().any(|project| project.record.id == one.project)
        });
        if !requirements.is_empty() {
            let behind = self.behind();
            requirements.retain(|one| ![DROPPED, "replaced"].contains(&self.reading(one, &behind).reads));
        }
        let mut asked: Vec<OpenQuestion<'_>> = items
            .flat_map(|item| decisions(&item.comments))
            .chain(
                projects
                    .iter()
                    .flat_map(|project| decisions(&project.record.comments)),
            )
            .chain(
                requirements
                    .iter()
                    .flat_map(|one| decisions(&one.record.comments)),
            )
            .filter(|one| is_open(one))
            .map(|one| OpenQuestion {
                r#in: &one.r#in,
                version: &one.version,
                question: &one.question,
                of: &one.of,
                of_id: &one.of_id,
                needed_by: &one.by,
                apart: one.reading.reads == APART,
                said: &one.said,
            })
            .collect();
        asked.sort_by(|one, other| (one.said.at, one.version).cmp(&(other.said.at, other.version)));
        asked
    }

    /// The work items and the requirements that have every word of `query`, letter case aside, in the title, the
    /// description or the comments: `most` of each, those found in a title first, then in a description, then in a
    /// comment, and the last changed first among each. The name of its project counts for a requirement: "Lantern R17"
    /// is one. One whose label is one of the words, or was, is before them all, and first the one whose project's name
    /// has the most of the others; the dropped projects come last there.
    #[must_use]
    pub fn search(&self, query: &str, most: usize) -> Search<'_> {
        // The last word may be half a one then, which every text with the whole one has too.
        let query = without_case(&query.chars().take(MAX_QUERY).collect::<String>());
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Search::default();
        }
        let mut hits: Vec<Hit<'_>> = Vec::new();
        for item in self.items() {
            // A whole key names the work item, as a label does a requirement. A part of one would find all that came from there.
            let key = item.key_there();
            let mut titles = vec![item.title.as_str()];
            titles.extend(Some(key).filter(|key| words.contains(&without_case(key).as_str())));
            let mut texts = texts_of(&titles, &item.description, &item.comments);
            // What stands beside the description is found as that is.
            let added = item.elsewhere.as_ref().and_then(|one| one.added.as_ref());
            texts.extend(
                added
                    .iter()
                    .flat_map(|one| one.texts())
                    .map(|text| (Place::Description, text)),
            );
            if let Some((place, text, at, length)) = first_of(&texts, &words, "") {
                hits.push(Hit {
                    id: &item.id,
                    updated_at: item.updated_at,
                    requirement: None,
                    rank: NOT_NAMED,
                    place,
                    text,
                    at,
                    length,
                });
            }
        }
        let mut projects = self.projects();
        projects.sort_by_key(|project| project.dropped);
        let projects: BTreeMap<&str, (usize, &Project)> = projects
            .into_iter()
            .enumerate()
            .map(|(nth, project)| (project.record.id.as_str(), (nth, project)))
            .collect();
        for one in self.requirements() {
            let Some((nth, project)) = projects.get(one.project.as_str()) else {
                continue;
            };
            let mut titles = vec![one.label.as_str()];
            titles.extend(one.former_labels.iter().map(String::as_str));
            let is_named = titles
                .iter()
                .any(|label| words.contains(&without_case(label).as_str()));
            titles.push(&one.title.text);
            let texts = texts_of(&titles, &one.text.text, &one.record.comments);
            if let Some((place, text, at, length)) = first_of(&texts, &words, &project.name) {
                hits.push(Hit {
                    id: &one.record.id,
                    updated_at: one.record.updated_at,
                    requirement: Some((one, project.dropped.then_some(project.name.as_str()))),
                    rank: if is_named {
                        let name = without_case(&project.name);
                        let names: Vec<&str> = name.split_whitespace().collect();
                        let named = words.iter().filter(|word| names.contains(word)).count();
                        (false, std::cmp::Reverse(named), *nth)
                    } else {
                        NOT_NAMED
                    },
                    place,
                    text,
                    at,
                    length,
                });
            }
        }
        hits.sort_by(|a, b| {
            let of = |hit: &Hit<'_>| (hit.rank, hit.place, std::cmp::Reverse(hit.updated_at));
            of(a).cmp(&of(b)).then_with(|| a.id.cmp(b.id))
        });
        // Each kind has its own `most`: a requirement takes no work item's place.
        let (mut items, mut requirements) = (0, 0);
        hits.retain(|hit| {
            let nth = if hit.requirement.is_some() {
                &mut requirements
            } else {
                &mut items
            };
            *nth += 1;
            *nth <= most
        });
        let is_any = requirements > 0;
        let behind = if is_any { self.behind() } else { Behind::default() };
        let found = hits.into_iter().map(|hit| Found {
            id: hit.id,
            r#in: hit.place,
            excerpt: excerpt(hit.text, hit.at, hit.length),
            requirement: hit.requirement.map(|(one, dropped_project)| {
                let reading = self.reading(one, &behind);
                FoundRequirement {
                    project: &one.project,
                    label: &one.label,
                    title: &one.title.text,
                    reads: reading.reads,
                    awaits: self.awaits(&reading),
                    dropped_project,
                }
            }),
        });
        Search {
            found: found.collect(),
            more: items > most,
            more_requirements: requirements > most,
        }
    }
}
