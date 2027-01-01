//! The acts of a person in the app: what `brigade work-item` and `brigade roadmap` do, on work items named by their id
//! and against what the browser had read.
//!
//! An act is judged against one board and comes to one change file, or to none when the board is so already.
//! `tests/acts.rs` holds each to the command that does the same, by the file it writes or the reason it is refused with.

mod deciding;
mod filing;

use serde::Deserialize;

use crate::board::Board;
use crate::change::{
    Fields, MAX_COMMENT, MAX_DESCRIPTION, MAX_LABEL, MAX_LIST_NAME, MAX_LISTS, MAX_ROADMAP, MAX_TAG,
    MAX_TAGS, MAX_TITLE, ROADMAP, clean_label, valid_id,
};
use crate::goesto::GoesTo;
use crate::item::Item;
use crate::lists::{List, by_key};
use crate::marks::{
    DOES_NOT_HOLD, HOLDS, IN_PART, MAX_MARK_TEXT, MAX_RELEASES_NAMED, MarkFields, SAME, Since, TAKEN_BACK,
    has_come, valid_day,
};
use crate::notes::answered_by_hand;
use crate::people::{Person, same_member};
use crate::place::{Misplaced, Spot};
use crate::projects::{
    Links, MAX_HEADING, MAX_LABEL_OF_REQUIREMENT, MAX_LINKS, MAX_OUT_OF_SCOPE, MAX_PROJECT_NAME,
    MAX_PROJECT_TEXT, MAX_REQUIREMENT_TEXT, Project, ProjectFields, ProjectOver, Requirement,
    RequirementFields, RequirementOver, Text,
};
use crate::releases::{CARRIED, Dropped, MAX_RELEASE, MAX_SAID, Release, ReleaseFields, WITHOUT};
use crate::stands::{DONE, DROPPED, LATER, MAX_WAIT, MAX_WAITS, ON_THE_LISTS, OPEN, Wait};
use crate::text::{block, carries_credential, line, same_without_case};
use crate::versions::{Over, Standing, TextVersion};
use crate::write::{Author, File, Note, Refused, clean_block, clean_line, hexadecimal};

pub use deciding::{AddDecision, AnswerDecision, Decides};
pub use filing::{MAX_FILES, NewFile};

/// Whom a work item is assigned to.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum To {
    PersonId(String),
    /// A label that is no one person's, which only an undo writes.
    Label(String),
}

/// A new text, and the one it was written over.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NewText {
    pub was: String,
    pub is: String,
    /// Whoever settles a text that others stand beside names every version that they read, the one shown too, as
    /// `--settle` does: `is` then stands alone, also when it is what was shown.
    #[serde(default)]
    pub settles: Option<Vec<String>>,
}

/// A text to write, and what it is written over when that is more than the one shown.
type Settled = Option<Vec<String>>;

/// Waits as an answer of the server has them. A change file has no `decision`, `question` or `apart` in one, and one
/// that does is not read; an app sends back what it was shown.
fn waits_as_shown<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Wait>, D::Error> {
    #[derive(Default, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Shown {
        item: String,
        release: String,
        member: String,
        member_id: String,
        r#for: String,
        decision: String,
        question: String,
        apart: bool,
    }
    let shown = Vec::<Shown>::deserialize(from)?;
    let wait = |one: Shown| Wait {
        item: one.item,
        release: one.release,
        member: one.member,
        member_id: one.member_id,
        r#for: one.r#for,
        decision: one.decision,
        question: one.question,
        apart: one.apart,
    };
    Ok(shown.into_iter().map(wait).collect())
}

/// A board in another tool, by its id and its name as the page showed it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BoardThere {
    pub id: String,
    pub name: String,
}

/// `null` is a word of its own where the member may be left out too.
fn is_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Option<BoardThere>>, D::Error> {
    Option::deserialize(from).map(Some)
}

fn goes_to(board: Option<&BoardThere>) -> Result<GoesTo, Refusal> {
    let Some(board) = board else {
        return Ok(GoesTo::default());
    };
    let named = GoesTo {
        board: board.name.clone(),
        board_id: board.id.clone(),
    };
    named.clean().filter(|to| !to.is_only_here()).ok_or(Refusal {
        reason: Reason::NoSuchBoard,
        field: "board",
    })
}

/// One change, named as the commands name it (`Act` in `server/app/src/shapes.ts`). A member that may be `null` has to be
/// there: leaving out whom a work item is assigned to is no word for nobody.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Act {
    Add {
        title: String,
        #[serde(default)]
        description: String,
        list: Option<String>,
        assignee: Option<To>,
        #[serde(default)]
        tags: Vec<String>,
        kind: Option<Kind>,
        roadmap: Option<String>,
        project: Option<String>,
        #[serde(default)]
        serves: Vec<String>,
        /// The board in another tool that it goes on too, or `null`: it stays here alone. Left out, nothing is said of it.
        #[serde(default, deserialize_with = "is_said")]
        onto: Option<Option<BoardThere>>,
        #[serde(default)]
        files: Vec<NewFile>,
    },
    /// The files are those that the new description shows: both are one change.
    Edit {
        id: String,
        title: Option<NewText>,
        description: Option<NewText>,
        #[serde(default)]
        files: Vec<NewFile>,
    },
    /// Files that are on the server already are added, taken away or put back.
    Files {
        id: String,
        #[serde(default)]
        add: Vec<NewFile>,
        #[serde(default)]
        remove: Vec<String>,
        #[serde(default)]
        back: Vec<String>,
    },
    Move {
        id: String,
        list: String,
        place: Option<PlaceAt>,
    },
    Assign {
        id: String,
        #[serde(deserialize_with = "Option::deserialize")]
        to: Option<To>,
    },
    Tag {
        id: String,
        add: Vec<String>,
        remove: Vec<String>,
    },
    /// Marked as urgent, or no longer.
    Urgent {
        id: String,
        is: bool,
    },
    /// Which board in another tool it goes on too, or that it stays here alone.
    Onto {
        id: String,
        #[serde(deserialize_with = "Option::deserialize")]
        board: Option<BoardThere>,
        /// When a card was asked for of which nobody knows whether it was made, as the page said it: whoever sends this looked there, and has one
        /// made all the same. It is the server's to read, and is in no change.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unclear: Option<String>,
    },
    /// A comment, and the id of the person it is for: written in the app it is on their Home alone. `answers` is the
    /// comments for its writer that the page showed them, by their versions: one that came while the page was offline is
    /// not among them, and still waits.
    Comment {
        id: String,
        text: String,
        r#for: Option<String>,
        #[serde(default)]
        answers: Vec<String>,
        #[serde(default)]
        files: Vec<NewFile>,
    },
    /// How it is said to stand: open, put off, done or dropped.
    State {
        id: String,
        is: State,
    },
    /// Everything it waits on, each as the board has it. Whom an open question asks may be among them and is passed over:
    /// the question waits for them, and no list of the item's.
    Waits {
        id: String,
        #[serde(deserialize_with = "waits_as_shown")]
        on: Vec<Wait>,
    },
    Put {
        id: String,
        #[serde(deserialize_with = "Option::deserialize")]
        roadmap: Option<String>,
    },
    Order {
        roadmap: Vec<String>,
    },
    Lists {
        was: Vec<String>,
        lists: Vec<String>,
        /// The keys of the lists that may go though they hold open work items.
        #[serde(default)]
        drop: Vec<String>,
    },
    RenameList {
        list: String,
        name: String,
    },
    HideList {
        list: String,
    },
    UnhideList {
        list: String,
    },
    AddProject {
        name: String,
    },
    RenameProject {
        id: String,
        name: String,
        /// The name that was read, for whoever wants it renamed only from that.
        was: Option<String>,
    },
    EditProject {
        id: String,
        text: Option<NewText>,
        out_of_scope: Option<NewText>,
    },
    /// Out of every list, or back.
    DropProject {
        id: String,
        dropped: bool,
    },
    CommentProject {
        id: String,
        text: String,
    },
    AddRequirement {
        project: String,
        title: String,
        #[serde(default)]
        text: String,
        label: Option<String>,
        heading: Option<String>,
    },
    /// Of one that holds, or holds in part, it says which it is: `wording` asks for what it asked for before, and
    /// `demand` becomes a requirement of its own that takes this one's place once it holds.
    EditRequirement {
        id: String,
        title: Option<NewText>,
        text: Option<NewText>,
        #[serde(default)]
        wording: bool,
        #[serde(default)]
        demand: bool,
    },
    /// What somebody says of a requirement. One that holds in part has both texts.
    MarkRequirement {
        id: String,
        is: Says,
        #[serde(default)]
        does: String,
        #[serde(default)]
        does_not: String,
        since: Option<From>,
        /// The version of the mark that was wrong.
        corrects: Option<String>,
    },
    /// What was said last is still so.
    SameRequirement {
        id: String,
    },
    /// The mark of that version, or the answer that one is still so, was given in error and counts for nothing.
    TakeBackMark {
        id: String,
        version: String,
    },
    /// Among its project's others, under a heading, or both.
    PlaceRequirement {
        id: String,
        place: Option<PlaceAt>,
        heading: Option<String>,
    },
    CommentRequirement {
        id: String,
        text: String,
    },
    /// Which project a work item is in, or none of its own.
    InProject {
        id: String,
        #[serde(deserialize_with = "Option::deserialize")]
        project: Option<String>,
    },
    /// The requirements a work item serves, by id.
    Serves {
        id: String,
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    /// Those it breaks.
    Breaks {
        id: String,
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    /// The releases a work item is to go out in, by id. One that is out can be named too: whether it carried the item is
    /// said with `carried-release` then, where the command says both at once.
    Releases {
        id: String,
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    AddRelease {
        project: String,
        name: String,
        #[serde(default)]
        line: String,
        /// The day it came out, for one that is out already.
        published: Option<String>,
    },
    RenameRelease {
        id: String,
        name: String,
        was: Option<String>,
    },
    DropRelease {
        id: String,
        dropped: bool,
    },
    /// It is out, now or since a day, with what is done of the work that names it. Refused while something of it is not:
    /// that is put in another release first, or in none. Of one that is out already, it is the day that changes.
    PublishRelease {
        id: String,
        published: Option<String>,
    },
    /// Whether one that is out carried these work items, by id.
    CarriedRelease {
        id: String,
        items: Vec<String>,
        #[serde(default)]
        not: bool,
    },
    AddDecision(AddDecision),
    AnswerDecision(AnswerDecision),
    /// A question that is needed no longer, and why.
    WithdrawDecision {
        r#in: String,
        version: String,
        why: String,
    },
    /// The answer or the decision of that version was written down in error and counts for nothing.
    TakeBackDecision {
        r#in: String,
        version: String,
    },
}

/// What a person can say of how an item stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Open,
    Later,
    Done,
    Dropped,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            Self::Open => OPEN,
            Self::Later => LATER,
            Self::Done => DONE,
            Self::Dropped => DROPPED,
        }
    }
}

/// Where a work item goes in its list, as the app says it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum PlaceAt {
    End(End),
    Back(Back),
    Beside(Beside),
}

/// An end of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Top,
    Bottom,
}

/// To a place that the work item had.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Back {
    pub back: String,
}

/// Directly after the one or, when that is not in the list, directly before the other.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beside {
    #[serde(default)]
    pub after: String,
    #[serde(default)]
    pub before: String,
}

impl PlaceAt {
    fn spot(&self) -> Spot<'_> {
        match self {
            Self::End(End::Top) => Spot::Top,
            Self::End(End::Bottom) => Spot::Bottom,
            Self::Back(Back { back }) => Spot::Back(back),
            Self::Beside(Beside { after, before }) => Spot::Beside(after, before),
        }
    }
}

/// The one kind a work item can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Roadmap,
}

/// Whether a requirement holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Says {
    Holds,
    InPart,
    DoesNotHold,
    Dropped,
}

impl Says {
    fn word(self) -> &'static str {
        match self {
            Self::Holds => HOLDS,
            Self::InPart => IN_PART,
            Self::DoesNotHold => DOES_NOT_HOLD,
            Self::Dropped => DROPPED,
        }
    }
}

/// From when a mark is true: a day, since before this was kept, or once those releases are out, by id.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum From {
    Date(String),
    Before(bool),
    Releases(Vec<String>),
}

/// Why an act is not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A title or a description is not what the browser had read.
    TextChanged,
    /// The lists or their order are not those the browser had.
    ListsChanged,
    /// A list that holds open work items would go, and is not named as one that may.
    ListNotEmpty,
    NoSuchWorkItem,
    NoSuchList,
    NoSuchPerson,
    /// The work item never had it, or it is taken away or here already.
    NoSuchFile,
    NotARoadmapItem,
    IsARoadmapItem,
    RoadmapItemClosed,
    Empty,
    TooLong,
    SecretShaped,
    TooMany,
    Duplicate,
    NameTaken,
    BoardFull,
    /// Nothing that it was to go beside is in the list any more, or it was to go back to where it never was.
    NeighboursGone,
    /// It would wait on itself, directly or through others.
    WaitsOnItself,
    /// It would wait on somebody who is known from another tool alone and cannot read the board yet.
    NotHereYet,
    /// It would wait on somebody, and for what is not said.
    WordsNeeded,
    /// So many work items were put at that spot that nothing more goes there.
    NoRoom,
    /// What is named is no board in another tool.
    NoSuchBoard,
    /// The work item has its card in another tool already.
    HasACard,
    NoSuchProject,
    NoSuchRequirement,
    /// The project gave that label already, to a requirement that has it or had it.
    LabelTaken,
    LabelForm,
    /// A project's name that would name something else: an id, or none.
    NameForm,
    TooManyLinks,
    /// An edit of a requirement that holds, or holds in part, does not say whether it asks for the same.
    WordingOrDemand,
    /// What holds in part says both what does and what does not, and no other mark does; and a day is a day.
    MarkForm,
    /// A mark says what is so, and that day has not come.
    SinceAhead,
    /// Nobody said anything that could be the same still, or the mark to correct is none that counts.
    NoSuchMark,
    /// The answer to take back counts for nothing already.
    MarkGone,
    /// That is a take-back, and no answer.
    MarkTakenBack,
    /// The project has none, or it was dropped.
    NoSuchRelease,
    /// Something that is to go out in it is not done.
    Unfinished,
    /// Nothing is carried by a release that is not out.
    NotOut,
    NotDone,
    /// It does not name the release that is said to have carried it.
    NotInRelease,
    /// Work that is put off or dropped goes out in no release.
    NotOnTheLists,
    /// A day it came out on is a day, and has come.
    DayForm,
    DayAhead,
    NoSuchDecision,
    NotAQuestion,
    /// The question is settled by something that the person had not read.
    AnsweredAlready,
    /// The place has that question, and it is open.
    AskedAlready,
    /// Another took its place.
    DecisionGone,
    /// A question is withdrawn, and not taken back.
    IsAQuestion,
    /// Nothing is chosen and nothing is answered.
    AnswerNeeded,
    TooManyOptions,
    /// It names an answer that is none of what stands.
    Version,
}

impl Reason {
    /// The word for it: the command's own, where the command has it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::TextChanged => "text_changed",
            Self::ListsChanged => "lists_changed",
            Self::ListNotEmpty => "list_not_empty",
            Self::NoSuchWorkItem => "no_such_work_item",
            Self::NoSuchList => "no_such_list",
            Self::NoSuchPerson => "no_such_person",
            Self::NoSuchFile => "no_such_file",
            Self::NotARoadmapItem => "not_a_roadmap_item",
            Self::IsARoadmapItem => "is_a_roadmap_item",
            Self::RoadmapItemClosed => "roadmap_item_closed",
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::SecretShaped => "secret_shaped",
            Self::TooMany => "too_many",
            Self::Duplicate => "duplicate",
            Self::NameTaken => "name_taken",
            Self::BoardFull => "board_full",
            Self::NeighboursGone => "neighbours_gone",
            Self::NoRoom => "no_room",
            Self::WaitsOnItself => "waits_on_itself",
            Self::NotHereYet => "not_here_yet",
            Self::WordsNeeded => "words_needed",
            Self::NoSuchBoard => "no_such_board",
            Self::HasACard => "has_a_card",
            Self::NoSuchProject => "no_such_project",
            Self::NoSuchRequirement => "no_such_requirement",
            Self::LabelTaken => "label_taken",
            Self::LabelForm => "label_form",
            Self::NameForm => "name_form",
            Self::TooManyLinks => "too_many_links",
            Self::WordingOrDemand => "wording_or_demand",
            Self::MarkForm => "mark_form",
            Self::SinceAhead => "since_ahead",
            Self::NoSuchMark => "no_such_mark",
            Self::MarkGone => "mark_gone",
            Self::MarkTakenBack => "mark_taken_back",
            Self::NoSuchRelease => "no_such_release",
            Self::Unfinished => "unfinished",
            Self::NotOut => "not_out",
            Self::NotDone => "not_done",
            Self::NotInRelease => "not_in_release",
            Self::NotOnTheLists => "not_on_the_lists",
            Self::DayForm => "day_form",
            Self::DayAhead => "day_ahead",
            Self::NoSuchDecision => "no_such_decision",
            Self::NotAQuestion => "not_a_question",
            Self::AnsweredAlready => "answered_already",
            Self::AskedAlready => "asked_already",
            Self::DecisionGone => "decision_gone",
            Self::IsAQuestion => "is_a_question",
            Self::AnswerNeeded => "answer_needed",
            Self::TooManyOptions => "too_many_options",
            Self::Version => "version",
        }
    }
}

/// An act that is not done: why, and which member of it that is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub reason: Reason,
    pub field: &'static str,
}

fn no<T>(reason: Reason, field: &'static str) -> Result<T, Refusal> {
    Err(Refusal { reason, field })
}

/// Names the member of the act that the writer refused.
fn of(field: &'static str) -> impl Fn(Refused) -> Refusal {
    move |refused| Refusal {
        reason: match refused {
            Refused::Full | Refused::NumberTaken => Reason::BoardFull,
            Refused::TooLarge | Refused::TooLong | Refused::OneAtATime => Reason::TooLong,
            Refused::Empty => Reason::Empty,
            Refused::SecretShaped => Reason::SecretShaped,
            Refused::Misplaced(Misplaced::NoRoom) => Reason::NoRoom,
            Refused::Misplaced(Misplaced::NeighboursGone | Misplaced::NotItsPlace) => Reason::NeighboursGone,
        },
        field,
    }
}

/// A text that may be empty.
fn long_text(raw: &str, most: usize, field: &'static str) -> Result<String, Refusal> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    clean_block(raw, most).map_err(of(field))
}

fn description(raw: &str) -> Result<String, Refusal> {
    long_text(raw, MAX_DESCRIPTION, "description")
}

/// What a new text changes, and what it settles; none when it reads so already.
fn over(
    (has, standing, beside): (&str, &Standing, &[TextVersion]),
    new: Option<&NewText>,
    is: Option<String>,
    field: &'static str,
) -> Result<(Option<String>, Settled), Refusal> {
    let (Some(new), Some(is)) = (new, is) else {
        return Ok((None, None));
    };
    if let Some(read) = &new.settles {
        if standing.unread(read) {
            return no(Reason::TextChanged, field);
        }
        let writes = has != is || !beside.is_empty();
        return Ok((writes.then_some(is), writes.then(|| standing.all())));
    }
    if has == is {
        return Ok((None, None));
    }
    let was = if matches!(field, "title" | "demand") {
        line(&new.was)
    } else {
        block(&new.was)
    };
    if has != was {
        return no(Reason::TextChanged, field);
    }
    Ok((Some(is), None))
}

const fn of_text(text: &Text) -> (&str, &Standing, &[TextVersion]) {
    (text.text.as_str(), &text.standing, text.beside.as_slice())
}

/// The name of a release, or of a line, that would not read as something else where a release is named.
fn release_name(raw: &str, field: &'static str) -> Result<String, Refusal> {
    let name = clean_line(raw, MAX_RELEASE).map_err(of(field))?;
    let is_day = name.len() == 10
        && name.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    let is_word = ["none", "before"]
        .iter()
        .any(|word| same_without_case(word, &name));
    if valid_id(&name) || is_day || is_word || name.contains(',') {
        return no(Reason::NameForm, field);
    }
    Ok(name)
}

/// Refuses another name for what has another by now than the one that was read, when that was said.
fn renames(now: &str, was: Option<&String>, is: &str, field: &'static str) -> Result<(), Refusal> {
    match was {
        Some(was) if now != is && now != line(was) => no(Reason::TextChanged, field),
        _ => Ok(()),
    }
}

/// The day a release came out, as somebody gives it.
fn day_out(day: Option<&String>, who: &Author<'_>) -> Result<Option<String>, Refusal> {
    match day {
        Some(day) if !valid_day(day) => no(Reason::DayForm, "published"),
        Some(day) if !has_come(day, who.at) => no(Reason::DayAhead, "published"),
        day => Ok(day.cloned()),
    }
}

/// One word that people can cite: letters and digits, with a hyphen or a dot between two parts.
fn is_label(label: &str) -> bool {
    label.len() <= MAX_LABEL_OF_REQUIREMENT
        && label.starts_with(|first: char| first.is_ascii_alphabetic())
        && label
            .split(['-', '.'])
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

fn project_name(raw: &str) -> Result<String, Refusal> {
    const FIELD: &str = "project_name";
    let name = clean_line(raw, MAX_PROJECT_NAME).map_err(of(FIELD))?;
    if valid_id(&name) || same_without_case(&name, "none") {
        return no(Reason::NameForm, FIELD);
    }
    Ok(name)
}

fn heading_of(raw: &str) -> Result<String, Refusal> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    clean_line(raw, MAX_HEADING).map_err(of("heading"))
}

/// Tags as they were typed: split at their commas, the empty ones and the repeats dropped. The first one too many ends
/// it, because each is compared with those before it and a request has room for hundreds of thousands.
fn tags(typed: &[String]) -> Result<Vec<String>, Refusal> {
    let full = |text: &&str| !text.trim().is_empty();
    let words = || typed.iter().map(String::as_str).filter(full);
    for word in words() {
        if carries_credential(word) {
            return no(Reason::SecretShaped, "tags");
        }
        if !word.split(',').any(|piece| full(&piece)) {
            return no(Reason::Empty, "tags");
        }
    }
    let mut tags: Vec<String> = Vec::new();
    for piece in words().flat_map(|word| word.split(',')).filter(full) {
        let tag = clean_line(piece, MAX_TAG).map_err(of("tags"))?;
        if tags.iter().any(|had| same_without_case(had, &tag)) {
            continue;
        }
        if tags.len() == MAX_TAGS {
            return no(Reason::TooMany, "tags");
        }
        tags.push(tag);
    }
    Ok(tags)
}

fn list_named(raw: &str, field: &'static str) -> Result<String, Refusal> {
    clean_line(raw, MAX_LIST_NAME).map_err(of(field))
}

impl Board {
    fn item_of(&self, id: &str) -> Result<&Item, Refusal> {
        self.item(id).map_or_else(|| no(Reason::NoSuchWorkItem, "id"), Ok)
    }

    fn list_of(&self, key: &str) -> Result<&List, Refusal> {
        by_key(&self.lists.current, key).map_or_else(|| no(Reason::NoSuchList, "list"), Ok)
    }

    fn project_named(&self, id: &str) -> Result<&Project, Refusal> {
        self.project(id)
            .map_or_else(|| no(Reason::NoSuchProject, "project"), Ok)
    }

    fn requirement_of(&self, id: &str) -> Result<&Requirement, Refusal> {
        self.requirement(id)
            .map_or_else(|| no(Reason::NoSuchRequirement, "requirement"), Ok)
    }

    fn release_of(&self, id: &str) -> Result<&Release, Refusal> {
        self.release(id)
            .map_or_else(|| no(Reason::NoSuchRelease, "release"), Ok)
    }

    /// A release that something can still be put in or said of.
    fn kept_release(&self, id: &str) -> Result<&Release, Refusal> {
        let release = self.release_of(id)?;
        if release.dropped {
            return no(Reason::NoSuchRelease, "release");
        }
        Ok(release)
    }

    /// Refuses a name that another release of the line than `but` has.
    fn free_release(&self, project: &str, line: &str, name: &str, but: &str) -> Result<(), Refusal> {
        let taken = |one: &&Release| {
            one.project == project
                && !one.dropped
                && one.record.id != but
                && same_without_case(&one.line, line)
                && same_without_case(&one.name, name)
        };
        if self.releases().iter().any(taken) {
            return no(Reason::NameTaken, "release_name");
        }
        Ok(())
    }

    /// The change of the releases an item names; none when it changes nothing.
    fn releases_of(&self, item: &Item, add: &[String], remove: &[String]) -> Result<Option<Links>, Refusal> {
        let had = &item.releases;
        let mut links = Links::default();
        for id in add {
            let id = &self.kept_release(id)?.record.id;
            if had.contains(id) || links.add.contains(id) {
                continue;
            }
            if [LATER, DROPPED].contains(&self.stands(item)) {
                return no(Reason::NotOnTheLists, "release");
            }
            links.add.push(id.clone());
        }
        // One that is not on this board can be taken away too.
        let gone = had.iter().filter(|id| remove.contains(id) && !add.contains(id));
        links.drop = gone.cloned().collect();
        let most = links.drop.len().max(links.add.len());
        if most > MAX_RELEASES_NAMED
            || !links.add.is_empty() && had.len() + links.add.len() > MAX_RELEASES_NAMED
        {
            return no(Reason::TooManyLinks, "release");
        }
        Ok((links != Links::default()).then_some(links))
    }

    /// Refuses a name that another project than `but` has.
    fn free_name(&self, name: &str, but: &str) -> Result<(), Refusal> {
        let named = self.projects_named(name);
        if named.iter().any(|one| one.record.id != but) {
            return no(Reason::NameTaken, "project_name");
        }
        Ok(())
    }

    /// The change of the requirements an item names in `had`; none when it changes nothing.
    fn links_of(&self, had: &[String], add: &[String], remove: &[String]) -> Result<Option<Links>, Refusal> {
        let mut links = Links::default();
        for id in add {
            let id = &self.requirement_of(id)?.record.id;
            if !had.contains(id) && !links.add.contains(id) {
                if had.len() + links.add.len() == MAX_LINKS {
                    return no(Reason::TooManyLinks, "requirement");
                }
                links.add.push(id.clone());
            }
        }
        for id in had {
            // One that is not on this board can be taken away too.
            if remove.contains(id) && !add.contains(id) {
                if links.drop.len() == MAX_LINKS {
                    return no(Reason::TooManyLinks, "requirement");
                }
                links.drop.push(id.clone());
            }
        }
        Ok((links != Links::default()).then_some(links))
    }

    /// The project that an item in none is in by what it is for: that of the first requirement it comes to serve.
    fn project_served(&self, serves: Option<&Links>) -> Option<String> {
        let first = self.requirement(serves?.add.first()?)?;
        Some(self.project(&first.project)?.record.id.clone())
    }

    /// The open roadmap item with that id.
    fn roadmap_item_of(&self, id: &str) -> Result<&Item, Refusal> {
        match self.item(id) {
            None => no(Reason::NoSuchWorkItem, "roadmap"),
            Some(item) if !item.is_roadmap() => no(Reason::NotARoadmapItem, "roadmap"),
            Some(item) if item.ended() => no(Reason::RoadmapItemClosed, "roadmap"),
            Some(item) => Ok(item),
        }
    }

    /// What a release comes out with: the work that names it, or that is in it because its roadmap item is, each with the
    /// change after which it stands as done.
    fn finished(&self, release: &Release) -> Result<std::collections::BTreeMap<String, String>, Refusal> {
        let mut carried = std::collections::BTreeMap::new();
        let contents = self.contents();
        for item in contents.within(&release.record.id) {
            let by = self.done_by(item);
            if by.is_empty() {
                return no(Reason::Unfinished, "release");
            }
            carried.insert(item.id.clone(), by.to_owned());
        }
        if carried.len() > MAX_SAID {
            return no(Reason::TooMany, "items");
        }
        Ok(carried)
    }

    /// What an item is to wait on, each held against the board; what it waits on already stays as it is.
    fn waits_of(
        &self,
        item: Option<&Item>,
        had: &[Wait],
        on: &[Wait],
        field: &'static str,
    ) -> Result<Vec<Wait>, Refusal> {
        let on: Vec<&Wait> = on.iter().filter(|wait| wait.question.is_empty()).collect();
        if on.len() > MAX_WAITS {
            return no(Reason::TooMany, field);
        }
        let mut waits: Vec<Wait> = Vec::with_capacity(on.len());
        for wait in on {
            let wait = if had.iter().any(|had| had.same(wait)) && wait.item.is_empty() {
                wait.clone()
            } else if !wait.release.is_empty() {
                let Ok(release) = self.kept_release(&wait.release) else {
                    return no(Reason::NoSuchRelease, field);
                };
                Wait {
                    release: release.record.id.clone(),
                    ..Wait::default()
                }
            } else if !wait.item.is_empty() {
                let Some(other) = self.item(&wait.item) else {
                    return no(Reason::NoSuchWorkItem, field);
                };
                if item.is_some_and(|item| self.waits_on_itself(item, other)) {
                    return no(Reason::WaitsOnItself, field);
                }
                Wait {
                    item: other.id.clone(),
                    ..Wait::default()
                }
            } else {
                let to = if wait.member_id.is_empty() {
                    To::Label(wait.member.clone())
                } else {
                    To::PersonId(wait.member_id.clone())
                };
                let (member, id) = self.assignee(&to)?;
                self.reads_this(id.as_ref(), field)?;
                if line(&wait.r#for).is_empty() {
                    return no(Reason::WordsNeeded, "for");
                }
                Wait {
                    member,
                    member_id: id.unwrap_or_default(),
                    r#for: clean_line(&wait.r#for, MAX_WAIT).map_err(of("for"))?,
                    ..Wait::default()
                }
            };
            // What it waits on already stays as the board shows it.
            let had = had.iter().find(|had| had.same(&wait)).cloned();
            let wait = Wait {
                decision: String::new(),
                ..had.unwrap_or(wait)
            };
            if !waits.contains(&wait) {
                waits.push(wait);
            }
        }
        Ok(waits)
    }

    /// Refuses whoever is not here yet: nothing is asked of them and nothing waits for them, because they could not read it.
    fn reads_this(&self, id: Option<&String>, field: &'static str) -> Result<(), Refusal> {
        let who = id.and_then(|id| self.people.now(id));
        if who.is_some_and(|who| who.not_here) {
            return no(Reason::NotHereYet, field);
        }
        Ok(())
    }

    /// The label and the id that a change gives an assignee: a label that is one person's names that person too.
    fn assignee(&self, to: &To) -> Result<(String, Option<String>), Refusal> {
        let of_person = |who: &Person, label: &str| {
            // An older plugin of theirs looks for the label they go by, and for no name that they were given.
            let now = who.label();
            let label = if who.goes_by(now) { now } else { label };
            (label.to_owned(), Some(who.id.clone()))
        };
        match to {
            To::PersonId(id) => {
                let Some(who) = self.people.now(id) else {
                    return no(Reason::NoSuchPerson, "to");
                };
                let last = who.labels.last().map_or(&who.name, |had| &had.label);
                Ok(of_person(who, if last.is_empty() { &who.id } else { last }))
            }
            To::Label(raw) => {
                let label = clean_label(&clean_line(raw, MAX_LABEL).map_err(of("to"))?);
                Ok(match self.people.called(&label).as_slice() {
                    [who] => of_person(who, &label),
                    _ => (label, None),
                })
            }
        }
    }
}

/// Whether assigning the item so makes it somebody else's.
fn assigns(board: &Board, item: &Item, (label, id): &(String, Option<String>), who: &Author<'_>) -> bool {
    if let Some(id) = id {
        item.assignee_id != *id
    } else if label.is_empty() {
        !item.unassigned()
    } else if !same_member(label, &item.assignee) {
        true
    } else if item.assignee_id.is_empty() || board.people.called(label).is_empty() {
        false
    } else {
        // It is one person's of that name, and the label alone may not be.
        board.people.who(label, "", who.at).id != item.assignee_id
    }
}

/// What the names of an act's change are made of in place of randomness, so that an act that is sent again finds the
/// change it made. It is a hash of whose act it is, on which board, and of the act's own id: nobody else's act has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    item: [u8; 8],
    name: [u8; 4],
}

impl Key {
    #[must_use]
    pub fn of(hash: [u8; 12]) -> Self {
        let [a, b, c, d, e, f, g, h, name @ ..] = hash;
        Self {
            item: [a, b, c, d, e, f, g, h],
            name,
        }
    }

    /// Fills what an [`Author`] asks random bytes for: the id of a new work item, and the end of a file's name.
    pub fn fill(&self, out: &mut [u8]) {
        let from: &[u8] = if out.len() > self.name.len() {
            &self.item
        } else {
            &self.name
        };
        out.iter_mut().zip(from).for_each(|(to, from)| *to = *from);
    }
}

/// What an act comes to on a board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Made {
    /// The change to put on the board; none when the board is so already.
    pub file: Option<File>,
    /// The work item it is about, by id; none for an act on anything else.
    pub item: Option<String>,
    /// The requirement it is about.
    pub requirement: Option<String>,
    /// The release it is about.
    pub release: Option<String>,
    /// The project it is about, and that of the requirement or the release.
    pub project: Option<String>,
    /// The version of what was said of the requirement.
    pub said: Option<String>,
    /// The version of the answer that was taken back.
    pub took_back: Option<String>,
    /// The version of what was written of a decision.
    pub decision: Option<String>,
}

fn new_requirement(board: &Board, set: RequirementFields, who: &mut Author<'_>) -> Result<Made, Refusal> {
    let project = set.project.clone();
    let file = who.add_requirement(board, set).map_err(of("demand"))?;
    let id = file.path.split('/').nth(1).map(str::to_owned);
    if id.as_ref().is_some_and(|id| board.requirement(id).is_some()) {
        return no(Reason::Duplicate, "act_id");
    }
    Ok(Made {
        file: Some(file),
        requirement: id,
        project,
        ..Made::default()
    })
}

/// An answer that was given in error counts for nothing.
fn take_back(board: &Board, id: &str, version: &str, who: &mut Author<'_>) -> Result<Made, Refusal> {
    let one = board.requirement_of(id)?;
    let Some(mark) = one.marks.iter().find(|mark| mark.version == version) else {
        return no(Reason::NoSuchMark, "version");
    };
    if mark.is == TAKEN_BACK {
        return no(Reason::MarkTakenBack, "version");
    }
    if mark.gone() {
        return no(Reason::MarkGone, "version");
    }
    Ok(Made {
        file: Some(who.take_back(one, version).map_err(of("requirement"))?),
        requirement: Some(one.record.id.clone()),
        project: Some(one.project.clone()),
        took_back: Some(version.to_owned()),
        ..Made::default()
    })
}

/// The edit of a demand that asks for something else: a requirement of its own, beside the one whose place it takes once
/// it holds.
fn take_the_place(
    board: &Board,
    one: &Requirement,
    edit: RequirementFields,
    who: &mut Author<'_>,
) -> Result<Made, Refusal> {
    let place = board.place_of(None, &one.project, Spot::Beside(&one.record.id, ""));
    let text = edit.text.unwrap_or_else(|| one.text.text.clone());
    let set = RequirementFields {
        project: Some(one.project.clone()),
        title: edit.title.or_else(|| Some(one.title.text.clone())),
        text: (!text.is_empty()).then_some(text),
        heading: (!one.heading.is_empty()).then(|| one.heading.clone()),
        place: place.map_err(Refused::Misplaced).map_err(of("requirement"))?,
        replaces: Some(one.record.id.clone()),
        ..RequirementFields::default()
    };
    new_requirement(board, set, who)
}

impl Act {
    /// What the act came to when the board has its change already: `person` made it with that key. An act that wrote
    /// nothing left nothing to find, and is judged again.
    #[must_use]
    pub fn made(&self, board: &Board, person: &str, key: &Key) -> Option<Made> {
        let new = || hexadecimal(&key.item);
        let mut made = Made::default();
        let directory = match self {
            Self::AddProject { .. } => format!("projects/{}", made.project.insert(new())),
            Self::RenameProject { id, .. }
            | Self::EditProject { id, .. }
            | Self::DropProject { id, .. }
            | Self::CommentProject { id, .. } => format!("projects/{}", made.project.insert(id.clone())),
            Self::AddRequirement { .. } => format!("requirements/{}", made.requirement.insert(new())),
            Self::EditRequirement { demand: true, .. } => {
                format!("requirements/{}", made.requirement.insert(new()))
            }
            Self::EditRequirement { id, .. }
            | Self::MarkRequirement { id, .. }
            | Self::SameRequirement { id }
            | Self::TakeBackMark { id, .. }
            | Self::PlaceRequirement { id, .. }
            | Self::CommentRequirement { id, .. } => {
                format!("requirements/{}", made.requirement.insert(id.clone()))
            }
            Self::AddRelease { .. } => format!("releases/{}", made.release.insert(new())),
            Self::RenameRelease { id, .. }
            | Self::DropRelease { id, .. }
            | Self::PublishRelease { id, .. }
            | Self::CarriedRelease { id, .. } => {
                format!("releases/{}", made.release.insert(id.clone()))
            }
            Self::Add { .. } => format!("items/{}", made.item.insert(new())),
            Self::Edit { id, .. }
            | Self::Move { id, .. }
            | Self::Assign { id, .. }
            | Self::Tag { id, .. }
            | Self::Urgent { id, .. }
            | Self::Onto { id, .. }
            | Self::Comment { id, .. }
            | Self::Files { id, .. }
            | Self::State { id, .. }
            | Self::Waits { id, .. }
            | Self::Put { id, .. }
            | Self::InProject { id, .. }
            | Self::Serves { id, .. }
            | Self::Breaks { id, .. }
            | Self::Releases { id, .. } => format!("items/{}", made.item.insert(id.clone())),
            Self::AddDecision(AddDecision { r#in, .. })
            | Self::AnswerDecision(AnswerDecision { r#in, .. })
            | Self::WithdrawDecision { r#in, .. }
            | Self::TakeBackDecision { r#in, .. } => {
                made = deciding::about(board, r#in);
                made.decision = Some(hexadecimal(&key.name));
                r#in.clone()
            }
            Self::Order { .. } => "roadmap".to_owned(),
            Self::Lists { .. }
            | Self::RenameList { .. }
            | Self::HideList { .. }
            | Self::UnhideList { .. } => "lists".to_owned(),
        };
        if let Some(requirement) = made.requirement.as_ref().and_then(|id| board.requirement(id)) {
            made.project = Some(requirement.project.clone());
        }
        if let Some(release) = made.release.as_ref().and_then(|id| board.release(id)) {
            made.project = Some(release.project.clone());
        }
        match self {
            Self::MarkRequirement { .. } | Self::SameRequirement { .. } => {
                made.said = Some(hexadecimal(&key.name));
            }
            Self::TakeBackMark { version, .. } => made.took_back = Some(version.clone()),
            _ => {}
        }
        board
            .has_change(&directory, &hexadecimal(&key.name), person)
            .then_some(made)
    }

    /// Judges the act against a board and makes its change.
    ///
    /// # Errors
    /// Why it is not done. Nothing is to be written then.
    pub fn make(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        match self {
            Self::Add { .. } => self.add(board, who),
            Self::Edit { .. }
            | Self::Move { .. }
            | Self::Assign { .. }
            | Self::Tag { .. }
            | Self::Urgent { .. }
            | Self::Onto { .. }
            | Self::Comment { .. }
            | Self::Files { .. }
            | Self::State { .. }
            | Self::Waits { .. }
            | Self::Put { .. }
            | Self::InProject { .. }
            | Self::Serves { .. }
            | Self::Breaks { .. }
            | Self::Releases { .. } => self.change(board, who),
            Self::Order { .. }
            | Self::Lists { .. }
            | Self::RenameList { .. }
            | Self::HideList { .. }
            | Self::UnhideList { .. } => Ok(Made {
                file: self.arrange(board, who)?,
                ..Made::default()
            }),
            Self::AddProject { .. }
            | Self::RenameProject { .. }
            | Self::EditProject { .. }
            | Self::DropProject { .. }
            | Self::CommentProject { .. } => self.project(board, who),
            Self::AddRequirement { .. } => self.add_requirement(board, who),
            Self::AddRelease { .. }
            | Self::RenameRelease { .. }
            | Self::DropRelease { .. }
            | Self::PublishRelease { .. }
            | Self::CarriedRelease { .. } => self.release(board, who),
            Self::MarkRequirement { .. } | Self::SameRequirement { .. } => self.mark(board, who),
            Self::TakeBackMark { id, version } => take_back(board, id, version, who),
            Self::AddDecision(act) => deciding::add(act, board, who),
            Self::AnswerDecision(act) => deciding::answer(act, board, who),
            Self::WithdrawDecision { r#in, version, why } => {
                deciding::withdraw(board, r#in, version, why, who)
            }
            Self::TakeBackDecision { r#in, version } => deciding::take_back(board, r#in, version, who),
            Self::EditRequirement { .. }
            | Self::PlaceRequirement { .. }
            | Self::CommentRequirement { .. } => self.requirement(board, who),
        }
    }

    /// A new project, or one change of one.
    fn project(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let mut set = ProjectFields::default();
        let mut comment = String::new();
        let project = match self {
            Self::AddProject { name } => {
                let name = project_name(name)?;
                board.free_name(&name, "")?;
                set.name = Some(name);
                let file = who.add_project(board, set).map_err(of("project_name"))?;
                let id = file.path.split('/').nth(1).map(str::to_owned);
                if id.as_ref().is_some_and(|id| board.project(id).is_some()) {
                    return no(Reason::Duplicate, "act_id");
                }
                return Ok(Made {
                    file: Some(file),
                    project: id,
                    ..Made::default()
                });
            }
            Self::RenameProject { id, name, was } => {
                let name = project_name(name)?;
                let project = board.project_named(id)?;
                renames(&project.name, was.as_ref(), &name, "project_name")?;
                board.free_name(&name, &project.record.id)?;
                set.name = (name != project.name).then_some(name);
                project
            }
            Self::EditProject {
                id,
                text,
                out_of_scope,
            } => {
                let clean = |new: &Option<NewText>, most, field| {
                    new.as_ref()
                        .map(|new| long_text(&new.is, most, field))
                        .transpose()
                };
                let is = clean(text, MAX_PROJECT_TEXT, "project_text")?;
                let scope = clean(out_of_scope, MAX_OUT_OF_SCOPE, "out_of_scope")?;
                let project = board.project_named(id)?;
                let (settled, scope_settled);
                (set.text, settled) = over(of_text(&project.text), text.as_ref(), is, "project_text")?;
                let has = of_text(&project.out_of_scope);
                (set.out_of_scope, scope_settled) = over(has, out_of_scope.as_ref(), scope, "out_of_scope")?;
                set.over = set.over(project).map(|shown| ProjectOver {
                    text: settled.or(shown.text),
                    out_of_scope: scope_settled.or(shown.out_of_scope),
                });
                project
            }
            Self::DropProject { id, dropped } => {
                let project = board.project_named(id)?;
                if project.dropped && !dropped {
                    board.free_name(&project.name, &project.record.id)?;
                }
                set.dropped = (project.dropped != *dropped).then_some(*dropped);
                project
            }
            Self::CommentProject { id, text } => {
                comment = clean_block(text, MAX_COMMENT).map_err(of("text"))?;
                board.project_named(id)?
            }
            _ => return no(Reason::NoSuchProject, "do"),
        };
        let set = (set != ProjectFields::default()).then_some(set);
        let changes = set.is_some() || !comment.is_empty();
        let file = changes.then(|| who.change_project(project, set, &comment));
        Ok(Made {
            file: file.transpose().map_err(of("project"))?,
            project: Some(project.record.id.clone()),
            ..Made::default()
        })
    }

    fn add_requirement(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let Self::AddRequirement {
            project,
            title,
            text,
            label,
            heading,
        } = self
        else {
            return no(Reason::NoSuchRequirement, "do");
        };
        if label.as_ref().is_some_and(|label| !is_label(label)) {
            return no(Reason::LabelForm, "label");
        }
        let heading = heading.as_deref().map(heading_of).transpose()?;
        let title = clean_line(title, MAX_TITLE).map_err(of("demand"))?;
        let text = long_text(text, MAX_REQUIREMENT_TEXT, "requirement_text")?;
        let project = &board.project_named(project)?.record.id;
        if label
            .as_ref()
            .is_some_and(|label| board.has_label(project, label))
        {
            return no(Reason::LabelTaken, "label");
        }
        let set = RequirementFields {
            project: Some(project.clone()),
            label: label.clone(),
            title: Some(title),
            text: (!text.is_empty()).then_some(text),
            heading: heading.filter(|heading| !heading.is_empty()),
            ..RequirementFields::default()
        };
        new_requirement(board, set, who)
    }

    /// A new release, or one change of one.
    fn release(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let mut set = ReleaseFields::default();
        let release = match self {
            Self::AddRelease {
                project,
                name,
                line: on,
                published,
            } => {
                let name = release_name(name, "release_name")?;
                let on = match line(on) {
                    on if on.is_empty() => on,
                    on => release_name(&on, "line")?,
                };
                set.published = day_out(published.as_ref(), who)?;
                let project = &board.project_named(project)?.record.id;
                board.free_release(project, &on, &name, "")?;
                set.project = Some(project.clone());
                set.name = Some(name);
                set.line = (!on.is_empty()).then_some(on);
                let file = who.add_release(board, set).map_err(of("release_name"))?;
                let id = file.path.split('/').nth(1).map(str::to_owned);
                if id.as_ref().is_some_and(|id| board.release(id).is_some()) {
                    return no(Reason::Duplicate, "act_id");
                }
                return Ok(Made {
                    file: Some(file),
                    release: id,
                    project: Some(project.clone()),
                    ..Made::default()
                });
            }
            Self::RenameRelease { id, name, was } => {
                let name = release_name(name, "release_name")?;
                let one = board.release_of(id)?;
                renames(&one.name, was.as_ref(), &name, "release_name")?;
                board.free_release(&one.project, &one.line, &name, &one.record.id)?;
                set.name = (name != one.name).then_some(name);
                one
            }
            Self::DropRelease { id, dropped } => {
                let one = board.release_of(id)?;
                if one.dropped && !dropped {
                    board.free_release(&one.project, &one.line, &one.name, &one.record.id)?;
                }
                set.dropped = (one.dropped != *dropped).then_some(*dropped);
                one
            }
            Self::PublishRelease { id, published } => {
                let day = day_out(published.as_ref(), who)?;
                let one = board.kept_release(id)?;
                if one.is_out() {
                    set.published = day.filter(|day| *day != one.published);
                } else {
                    let now = || board.next_out(&one.project, who.at);
                    set.published = Some(day.unwrap_or_else(now));
                    set.carried = board.finished(one)?;
                }
                one
            }
            Self::CarriedRelease { id, items, not } => {
                let one = board.kept_release(id)?;
                if !one.is_out() {
                    return no(Reason::NotOut, "release");
                }
                for id in items {
                    let item = board.item_of(id)?;
                    let word = board.in_release(item, &one.record.id);
                    if *not {
                        if word != WITHOUT && !set.without.contains(&item.id) {
                            set.without.push(item.id.clone());
                        }
                        continue;
                    }
                    let by = board.done_by(item);
                    if by.is_empty() {
                        return no(Reason::NotDone, "items");
                    }
                    if !item.releases.contains(&one.record.id) {
                        return no(Reason::NotInRelease, "items");
                    }
                    if word != CARRIED {
                        set.carried.insert(item.id.clone(), by.to_owned());
                    }
                }
                if set.carried.len().max(set.without.len()) > MAX_SAID {
                    return no(Reason::TooMany, "items");
                }
                one
            }
            _ => return no(Reason::NoSuchRelease, "do"),
        };
        let file = if set == ReleaseFields::default() {
            None
        } else {
            let (mut files, done) = who.change_release(release, set);
            done.map_err(of("release"))?;
            files.pop()
        };
        Ok(Made {
            file,
            release: Some(release.record.id.clone()),
            project: Some(release.project.clone()),
            ..Made::default()
        })
    }

    /// What somebody says of a requirement, or that what was said last is so still.
    fn mark(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let (id, mut says) = match self {
            Self::MarkRequirement {
                id,
                is,
                does,
                does_not,
                since,
                corrects,
            } => {
                let since = match since {
                    None => None,
                    Some(From::Before(true)) => Some(Since {
                        before: true,
                        ..Since::default()
                    }),
                    Some(From::Date(day)) if valid_day(day) => {
                        if !has_come(day, who.at) {
                            return no(Reason::SinceAhead, "since");
                        }
                        Some(Since {
                            date: day.clone(),
                            ..Since::default()
                        })
                    }
                    Some(From::Releases(ids)) if !ids.is_empty() => {
                        if ids.len() > MAX_RELEASES_NAMED {
                            return no(Reason::TooMany, "since");
                        }
                        Some(Since {
                            releases: ids.clone(),
                            ..Since::default()
                        })
                    }
                    Some(_) => return no(Reason::MarkForm, "since"),
                };
                let in_part = *is == Says::InPart;
                let text = |raw: &str| long_text(raw, MAX_MARK_TEXT, "mark");
                let (does, does_not) = (text(does)?, text(does_not)?);
                if does.is_empty() == in_part || does_not.is_empty() == in_part {
                    return no(Reason::MarkForm, "mark");
                }
                let says = MarkFields {
                    is: is.word().to_owned(),
                    does,
                    does_not,
                    since,
                    corrects: corrects.clone().unwrap_or_default(),
                    ..MarkFields::default()
                };
                (id, Some(says))
            }
            Self::SameRequirement { id } => (id, None),
            _ => return no(Reason::NoSuchRequirement, "do"),
        };
        let one = board.requirement_of(id)?;
        if let Some(since) = says.as_mut().and_then(|says| says.since.as_mut()) {
            let mut named: Vec<String> = Vec::new();
            for id in &since.releases {
                let known = board.kept_release(id).ok();
                match known.filter(|release| release.project == one.project) {
                    None => return no(Reason::NoSuchRelease, "since"),
                    Some(_) if named.contains(id) => {}
                    Some(_) => named.push(id.clone()),
                }
            }
            since.releases = named;
        }
        let behind = board.behind();
        let reading = board.reading(one, &behind);
        let (mark, already) = match says {
            None if reading.mark.is_none() => return no(Reason::NoSuchMark, "mark"),
            None => {
                let same = MarkFields {
                    is: SAME.to_owned(),
                    ..MarkFields::default()
                };
                (same, true)
            }
            Some(says) => {
                let wrong = |had: &&crate::marks::Mark| had.version == says.corrects;
                if !says.corrects.is_empty()
                    && !one.marks.iter().find(wrong).is_some_and(crate::marks::Mark::says)
                {
                    return no(Reason::NoSuchMark, "corrects");
                }
                let so = |had: &crate::marks::Mark| {
                    (&had.is, &had.does, &had.does_not) == (&says.is, &says.does, &says.does_not)
                };
                let already =
                    says.since.is_none() && says.corrects.is_empty() && reading.mark.is_some_and(so);
                (says, already)
            }
        };
        // Said already, and nothing behind it stands otherwise.
        let file = (!already || reading.doubt.is_some() || !board.seen(one, &behind))
            .then(|| who.mark(board, one, mark, ""));
        let file = file.transpose().map_err(of("requirement"))?;
        Ok(Made {
            said: file.as_ref().map(|file| file.version().to_owned()),
            file,
            requirement: Some(one.record.id.clone()),
            project: Some(one.project.clone()),
            ..Made::default()
        })
    }

    /// One change of one requirement.
    fn requirement(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let mut set = RequirementFields::default();
        let mut comment = String::new();
        let requirement = match self {
            Self::EditRequirement {
                id,
                title,
                text,
                wording,
                demand: anew,
            } => {
                if *wording && *anew {
                    return no(Reason::WordingOrDemand, "demand");
                }
                let demand = title.as_ref().map(|title| clean_line(&title.is, MAX_TITLE));
                let demand = demand.transpose().map_err(of("demand"))?;
                let under = text
                    .as_ref()
                    .map(|text| long_text(&text.is, MAX_REQUIREMENT_TEXT, "requirement_text"))
                    .transpose()?;
                let one = board.requirement_of(id)?;
                let (settled, under_settled);
                (set.title, settled) = over(of_text(&one.title), title.as_ref(), demand, "demand")?;
                (set.text, under_settled) =
                    over(of_text(&one.text), text.as_ref(), under, "requirement_text")?;
                if set != RequirementFields::default() {
                    if *anew {
                        return take_the_place(board, one, set, who);
                    }
                    let reads = board.reading(one, &board.behind()).reads;
                    if !wording && [HOLDS, IN_PART].contains(&reads) {
                        return no(Reason::WordingOrDemand, "demand");
                    }
                    set.wording = *wording;
                    set.over = set.over(one).map(|shown| RequirementOver {
                        title: settled.or(shown.title),
                        text: under_settled.or(shown.text),
                    });
                }
                one
            }
            Self::PlaceRequirement { id, place, heading } => {
                let heading = heading.as_deref().map(heading_of).transpose()?;
                let one = board.requirement_of(id)?;
                set.heading = heading.filter(|heading| *heading != one.heading);
                if let Some(place) = place {
                    let placed = board.place_of(Some(one), &one.project, place.spot());
                    set.place = placed.map_err(Refused::Misplaced).map_err(of("requirement"))?;
                }
                one
            }
            Self::CommentRequirement { id, text } => {
                comment = clean_block(text, MAX_COMMENT).map_err(of("text"))?;
                board.requirement_of(id)?
            }
            _ => return no(Reason::NoSuchRequirement, "do"),
        };
        let set = (set != RequirementFields::default()).then_some(set);
        let changes = set.is_some() || !comment.is_empty();
        let file = changes.then(|| who.change_requirement(requirement, set, &comment));
        Ok(Made {
            file: file.transpose().map_err(of("requirement"))?,
            requirement: Some(requirement.record.id.clone()),
            project: Some(requirement.project.clone()),
            ..Made::default()
        })
    }

    fn add(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let Self::Add {
            title,
            description: text,
            list,
            assignee,
            tags: typed,
            kind,
            roadmap,
            project,
            serves,
            onto,
            files,
        } = self
        else {
            return no(Reason::NoSuchWorkItem, "do");
        };
        let title = clean_line(title, MAX_TITLE).map_err(of("title"))?;
        let text = description(text)?;
        let tags = tags(typed)?;
        let lists = &board.lists.current;
        let list = match list {
            // Where it is on the roadmap is read from the work under it.
            Some(_) if kind.is_some() => return no(Reason::IsARoadmapItem, "list"),
            None if kind.is_some() => None,
            Some(key) => Some(board.list_of(key)?),
            // Not one that is left out of the board, or the new work item would be born out of sight.
            None => match lists.iter().find(|list| !list.hidden).or_else(|| lists.first()) {
                Some(first) => Some(first),
                None => return no(Reason::NoSuchList, "list"),
            },
        };
        let assignee = assignee.as_ref().map(|to| board.assignee(to)).transpose()?;
        if kind.is_some() && roadmap.is_some() {
            return no(Reason::IsARoadmapItem, "roadmap");
        }
        if kind.is_some() && onto.is_some() {
            return no(Reason::IsARoadmapItem, "onto");
        }
        let onto = onto.as_ref().map(|onto| goes_to(onto.as_ref())).transpose()?;
        if kind.is_some() && board.roadmap().len() >= MAX_ROADMAP {
            return no(Reason::TooMany, "roadmap");
        }
        let under = roadmap.as_ref().map(|id| board.roadmap_item_of(id)).transpose()?;
        let project = project.as_ref().map(|id| board.project_named(id)).transpose()?;
        let serves = board.links_of(&[], serves, &[])?;
        let mut project = project.map(|project| project.record.id.clone());
        if project.is_none() && under.is_none_or(|under| board.project_of(under).is_none()) {
            project = board.project_served(serves.as_ref());
        }
        let (label, id) = assignee.map_or((None, None), |(label, id)| (Some(label), id));
        let set = Fields {
            title: Some(title),
            description: (!text.is_empty()).then_some(text),
            list: list.map(|list| list.key.clone()),
            assignee: label,
            assignee_id: id,
            tags: (!tags.is_empty()).then_some(tags),
            kind: kind.map(|Kind::Roadmap| ROADMAP.to_owned()),
            roadmap: under.map(|item| item.id.clone()),
            project,
            serves,
            goes_to: onto,
            ..Fields::default()
        };
        let files = filing::new(files, None)?;
        let file = who.add_with(board, set, files).map_err(of("title"))?;
        let item = file.path.split('/').nth(1).map(str::to_owned);
        // One work item is never made a part of another.
        if item.as_ref().is_some_and(|id| board.has_entry(id)) {
            return no(Reason::Duplicate, "act_id");
        }
        Ok(Made {
            file: Some(file),
            item,
            ..Made::default()
        })
    }

    /// One change of one work item.
    fn change(&self, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
        let mut set = Fields::default();
        let mut note = Note::default();
        let item = match self {
            Self::Edit {
                id,
                title,
                description: text,
                files,
            } => {
                let is = title
                    .as_ref()
                    .map(|title| clean_line(&title.is, MAX_TITLE))
                    .transpose();
                let is = is.map_err(of("title"))?;
                let reads = text.as_ref().map(|text| description(&text.is)).transpose()?;
                let item = board.item_of(id)?;
                let titles = (item.title.as_str(), &item.titles, item.title_beside.as_slice());
                let texts = (
                    item.description.as_str(),
                    &item.descriptions,
                    item.description_beside.as_slice(),
                );
                let (settled, text_settled);
                (set.title, settled) = over(titles, title.as_ref(), is, "title")?;
                (set.description, text_settled) = over(texts, text.as_ref(), reads, "description")?;
                set.over = Over::shown(item, &set).map(|shown| Over {
                    title: settled.or(shown.title),
                    description: text_settled.or(shown.description),
                    ..shown
                });
                note.files = filing::new(files, Some(item))?;
                item
            }
            Self::Move { id, list, place } => {
                let item = board.item_of(id)?;
                if item.is_roadmap() {
                    return no(Reason::IsARoadmapItem, "list");
                }
                let key = &board.list_of(list)?.key;
                if let Some(place) = place {
                    let placed = board.placed(item, key, place.spot());
                    set.place = placed.map_err(Refused::Misplaced).map_err(of("place"))?;
                }
                set.list = (*key != item.list).then(|| key.clone());
                // Whoever moves what was put off takes it up; who only gives it a place does not.
                if item.state == LATER && (set.list.is_some() || place.is_none()) {
                    set.state = Some(OPEN.to_owned());
                }
                item
            }
            Self::Assign { id, to } => {
                let item = board.item_of(id)?;
                let to = to
                    .as_ref()
                    .map(|to| board.assignee(to))
                    .transpose()?
                    .unwrap_or_default();
                if assigns(board, item, &to, who) {
                    (set.assignee, set.assignee_id) = (Some(to.0), to.1);
                }
                item
            }
            Self::Tag { id, add, remove } => {
                let add = tags(add)?;
                let item = board.item_of(id)?;
                let remove: Vec<String> = remove.iter().map(|tag| line(tag)).collect();
                let among = |tags: &[String], tag: &str| tags.iter().any(|had| same_without_case(had, tag));
                let kept = item.tags.iter().filter(|tag| !among(&remove, tag)).cloned();
                let mut next: Vec<String> = kept.collect();
                let new: Vec<String> = add.into_iter().filter(|tag| !among(&next, tag)).collect();
                next.extend(new);
                if next.len() > MAX_TAGS && next.len() > item.tags.len() {
                    return no(Reason::TooMany, "tags");
                }
                set.tags = (next != item.tags).then_some(next);
                item
            }
            Self::Urgent { id, is } => {
                let item = board.item_of(id)?;
                if item.is_roadmap() {
                    return no(Reason::IsARoadmapItem, "id");
                }
                set.urgent = (*is != item.urgent).then_some(*is);
                item
            }
            Self::Onto { id, board: onto, .. } => {
                let item = board.item_of(id)?;
                if item.is_roadmap() {
                    return no(Reason::IsARoadmapItem, "id");
                }
                if item.elsewhere.is_some() {
                    return no(Reason::HasACard, "id");
                }
                let to = goes_to(onto.as_ref())?;
                let is_so = to.is_only_here() && item.goes_to.as_ref().is_some_and(GoesTo::is_only_here);
                set.goes_to = (!is_so).then_some(to);
                item
            }
            Self::Comment {
                id,
                text,
                r#for,
                answers,
                files,
            } => {
                note.text = clean_block(text, MAX_COMMENT).map_err(of("text"))?;
                let item = board.item_of(id)?;
                note.files = filing::new(files, Some(item))?;
                if let Some(person) = r#for {
                    let to = board.assignee(&To::PersonId(person.clone()));
                    let (name, person) = to.map_err(|refused| Refusal {
                        field: "for",
                        ..refused
                    })?;
                    (note.r#for, note.for_id) = (name, person.unwrap_or_default());
                }
                if who.session.is_empty() {
                    let hand = board.people.who(who.member, who.person, who.at);
                    let label = board.people.label_now(&hand);
                    note.answers = answered_by_hand(&item.comments, (&label, &hand.id), answers);
                }
                item
            }
            Self::Files {
                id,
                add,
                remove,
                back,
            } => {
                let item = board.item_of(id)?;
                note.files = filing::change(item, add, remove, back)?;
                item
            }
            Self::State { id, is } => {
                let item = board.item_of(id)?;
                // A roadmap item from before stands as its list says until a change says a state, which takes it off the
                // lists.
                let by_its_list =
                    item.is_roadmap() && *is == State::Open && board.stands(item) != ON_THE_LISTS;
                let other = is.word() != item.state || by_its_list;
                set.state = other.then(|| is.word().to_owned());
                // Work that is put off or dropped goes out in no release that is still to come.
                if [State::Later, State::Dropped].contains(is) {
                    let left = board.unreleased(item).into_iter().take(MAX_RELEASES_NAMED);
                    let drop: Vec<String> = left.map(str::to_owned).collect();
                    set.releases = (!drop.is_empty()).then(|| Links {
                        drop,
                        ..Links::default()
                    });
                }
                item
            }
            Self::Waits { id, on } => {
                let item = board.item_of(id)?;
                // What the decisions on it left waiting is part of it: the new list takes the place of both.
                let had = item.waits_said();
                let waits = board.waits_of(Some(item), &had, on, "waits_on")?;
                let alike =
                    waits.len() == had.len() && waits.iter().zip(&had).all(|(one, had)| one.same(had));
                set.waits_on = (!alike).then_some(waits);
                item
            }
            Self::Put { id, roadmap } => {
                let item = board.item_of(id)?;
                if item.is_roadmap() {
                    return no(Reason::IsARoadmapItem, "id");
                }
                let under = roadmap.as_ref().map(|id| board.roadmap_item_of(id)).transpose()?;
                let under = under.map_or("", |under| &under.id);
                set.roadmap = (item.roadmap != under).then(|| under.to_owned());
                item
            }
            Self::InProject { id, project } => {
                let item = board.item_of(id)?;
                let project = project.as_ref().map(|id| board.project_named(id)).transpose()?;
                let project = project.map_or("", |project| &project.record.id);
                set.project = (item.project != project).then(|| project.to_owned());
                item
            }
            Self::Serves { id, add, remove } => {
                let item = board.item_of(id)?;
                set.serves = board.links_of(&item.serves, add, remove)?;
                if board.project_of(item).is_none() {
                    set.project = board.project_served(set.serves.as_ref());
                }
                item
            }
            Self::Breaks { id, add, remove } => {
                let item = board.item_of(id)?;
                set.breaks = board.links_of(&item.breaks, add, remove)?;
                item
            }
            Self::Releases { id, add, remove } => {
                let item = board.item_of(id)?;
                set.releases = board.releases_of(item, add, remove)?;
                item
            }
            _ => return no(Reason::NoSuchWorkItem, "do"),
        };
        let set = (set != Fields::default()).then_some(set);
        let changes = set.is_some() || !note.text.is_empty() || !note.files.is_empty();
        let file = changes.then(|| who.change_note(item, set, note)).transpose();
        Ok(Made {
            file: file.map_err(of("id"))?,
            item: Some(item.id.clone()),
            ..Made::default()
        })
    }

    /// The work item that makes room when it is put elsewhere in its list and back, for an act that was refused
    /// because there is none at that spot.
    #[must_use]
    pub fn crowded<'a>(&self, board: &'a Board) -> Option<&'a Item> {
        let Self::Move { id, list, place } = self else {
            return None;
        };
        board.crowded(board.item(id)?, list, place.as_ref()?.spot())
    }

    /// The lists that this would take off the board though they are not empty, for an act that was refused because of
    /// them, each with how much is in it.
    #[must_use]
    pub fn dropping<'a>(&self, board: &'a Board) -> Vec<Dropped<'a>> {
        let Self::Lists { lists, drop, .. } = self else {
            return Vec::new();
        };
        let names: Vec<&str> = lists.iter().map(String::as_str).collect();
        let next = board.lists.named(&names).unwrap_or_default();
        board.dropping(&next, drop)
    }

    /// One change of the lists or of the roadmap's order.
    fn arrange(&self, board: &Board, who: &mut Author<'_>) -> Result<Option<File>, Refusal> {
        let lists = &board.lists;
        let file = match self {
            Self::Order { roadmap } => {
                let mut next: Vec<String> = Vec::with_capacity(roadmap.len());
                for id in roadmap {
                    if next.contains(id) {
                        return no(Reason::Duplicate, "roadmap");
                    }
                    next.push(board.roadmap_item_of(id)?.id.clone());
                }
                let now: Vec<String> = board.roadmap().iter().map(|item| item.id.clone()).collect();
                let others: Vec<String> = now.iter().filter(|id| !next.contains(id)).cloned().collect();
                next.extend(others);
                if next.len() > MAX_ROADMAP {
                    return no(Reason::TooMany, "roadmap");
                }
                (next != now).then(|| who.set_order(board, next))
            }
            Self::Lists {
                was,
                lists: names,
                drop,
            } => {
                if names.len() > MAX_LISTS {
                    return no(Reason::TooMany, "lists");
                }
                let mut clean: Vec<String> = Vec::with_capacity(names.len());
                for name in names {
                    let name = list_named(name, "lists")?;
                    if clean.iter().any(|had| same_without_case(had, &name)) {
                        return no(Reason::Duplicate, "lists");
                    }
                    clean.push(name);
                }
                if clean.is_empty() {
                    return no(Reason::Empty, "lists");
                }
                if !lists.current.iter().map(|list| &list.key).eq(was) {
                    return no(Reason::ListsChanged, "lists");
                }
                let names: Vec<&str> = clean.iter().map(String::as_str).collect();
                let Ok(next) = lists.named(&names) else {
                    return no(Reason::Duplicate, "lists");
                };
                if next == lists.current {
                    return Ok(None);
                }
                for key in drop {
                    if by_key(&lists.current, key).is_none() {
                        return no(Reason::NoSuchList, "drop");
                    }
                    if by_key(&next, key).is_some() {
                        return no(Reason::Duplicate, "drop");
                    }
                }
                if !board.dropping(&next, drop).is_empty() {
                    return no(Reason::ListNotEmpty, "lists");
                }
                Some(who.set_lists(board, &next))
            }
            Self::RenameList { list, name } => {
                let name = list_named(name, "name")?;
                let list = board.list_of(list)?;
                match lists.renamed(&list.key, &name) {
                    Err(_) => return no(Reason::NameTaken, "name"),
                    Ok(None) => return no(Reason::NoSuchList, "list"),
                    Ok(Some(renamed)) => {
                        (renamed.name != list.name).then(|| who.rename_list(board, &renamed))
                    }
                }
            }
            Self::HideList { list } | Self::UnhideList { list } => {
                let hide = matches!(self, Self::HideList { .. });
                let list = board.list_of(list)?;
                (list.hidden != hide).then(|| who.hide_list(board, &list.key, hide))
            }
            _ => return no(Reason::NoSuchWorkItem, "do"),
        };
        file.transpose().map_err(of("lists"))
    }
}
