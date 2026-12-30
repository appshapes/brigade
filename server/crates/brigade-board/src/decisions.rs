//! A decision with a form of its own: `internal/harness/workitem/decisions.go`, which says why.
//!
//! It is read among the comments of what it stands on. What it reads as is worked out from the names that its files
//! give each other: what somebody wrote takes the place of what they say they had before them, and of nothing else, and
//! what was taken back is left out before anything is worked out.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::change::{Change, clean_label, valid_id};
use crate::item::{Comment, Item};
use crate::json::{Malformed, Members};
use crate::marks::{Said, start_of};
use crate::people::{People, Who};
use crate::stands::{Wait, clean_waits, read_waits};
use crate::text::{block, cut, line, same_without_case};
use crate::versions::valid_version;

/// The longest question, and the longest answer.
pub const MAX_DECISION: usize = 4096;
pub const MAX_OPTIONS: usize = 8;
/// The longest text of an option, of why it was chosen or not, and of why a question was withdrawn.
pub const MAX_OPTION: usize = 1024;
pub const MAX_DECISION_LINKS: usize = 8;
pub const MAX_DECISION_LINK: usize = 512;
pub(crate) const MAX_NAMED: usize = 200;
const MAX_ASK: usize = 80;

pub const QUESTION: &str = "question";
pub const ANSWER: &str = "answer";
/// A decision with its question, which was never asked on the board.
pub const MADE: &str = "decision";
pub const WITHDRAWN: &str = "withdrawn";
pub const ENDED: &str = "ended";
pub const TAKEN_BACK: &str = "taken_back";

/// How a question ended that nobody answered: what was to be done then was done, or it is needed no longer.
pub const BY_DEFAULT: &str = "default";
pub const NOT_NEEDED: &str = "not_needed";

/// What a question reads as.
pub const OPEN: &str = "open";
pub const ANSWERED: &str = "answered";
/// Also what each of the answers reads as that were given apart and are not alike.
pub const APART: &str = "apart";
/// What anything else reads as, beside [`TAKEN_BACK`].
pub const STANDS: &str = "stands";
pub const SETTLED: &str = "settled";
pub const REPLACED: &str = "replaced";

/// Names a decision: where it stands, as `items/<id>`, `requirements/<id>` or `projects/<id>`, and its version.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionRef {
    pub r#in: String,
    pub version: String,
}

impl DecisionRef {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        place(&self.r#in).is_some() && valid_version(&self.version)
    }

    fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        Ok(Self {
            r#in: members.text("in")?,
            version: members.text("version")?,
        })
    }

    /// The one that a member of a change names; `None` when it can name no decision.
    pub(crate) fn of(members: &Members<'_>, name: &str) -> Result<Option<Self>, Malformed> {
        let named = members.get::<Members<'_>>(name)?;
        let named = named.map(|named| Self::read(&named)).transpose()?;
        Ok(named.filter(Self::is_valid))
    }
}

/// The directory and the id of what decisions stand on.
#[must_use]
pub fn place(text: &str) -> Option<(&str, &str)> {
    let known = ["items", "requirements", "projects"];
    text.split_once('/')
        .filter(|(dir, id)| known.contains(dir) && valid_id(id))
}

/// One thing that could be decided, and what became of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DecisionOption {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recommended: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chosen: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
}

/// A decision as a change carries it. Which members it has says which kind it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DecisionFields {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<DecisionOption>,
    /// Who is asked, the day an answer is needed by, and the id that `brigade decision` gave.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ask: String,
    /// The version of the question, and then of each answer that the writer had.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// The person who said it; `by_session` that a session decided it, and no person said it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given_by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given_by_id: String,
    /// A change's `waiting_id` for them: they are its writer.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given_by_waiting_id: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_session: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// What is waited on once it is decided: empty for nothing, and `None` when nobody said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Vec<Wait>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<DecisionRef>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub withdrawn: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ended: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub how: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub taken_back: String,
}

/// A decision as it is read, among the comments of what it stands on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub version: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<DecisionOption>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ask: String,
    /// The version that an answer, a withdrawal, an end or a taking back is of.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given_by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given_by_id: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_session: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Vec<Wait>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<DecisionRef>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub how: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(flatten)]
    pub reading: DecisionReading,
    /// Where it stands, the answers its writer had, and who wrote it.
    #[serde(skip)]
    pub(crate) r#in: String,
    #[serde(skip)]
    pub(crate) knew: Vec<String>,
    #[serde(skip)]
    pub(crate) said: Said,
}

/// What a decision reads as, by the others of the board.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DecisionReading {
    /// Empty for a taking back of nothing that is here.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub reads: &'static str,
    /// What settles a question now: one, or several that were given apart.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settled: Vec<DecisionRef>,
    /// What took the place of a decision.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<DecisionRef>,
    /// What this one was decided apart from, and is not alike.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub apart: Vec<DecisionRef>,
}

/// Whether a text can be the id of an ask.
#[must_use]
pub fn valid_ask(id: &str) -> bool {
    (1..=MAX_ASK).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn long(text: &str, most: usize) -> String {
    cut(block(text), most)
}

fn day(text: &str) -> String {
    start_of(text).map_or_else(String::new, |_| text.to_owned())
}

fn version(text: &str) -> String {
    Some(text)
        .filter(|text| valid_version(text))
        .unwrap_or_default()
        .to_owned()
}

impl DecisionFields {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let options = members.objects("options")?;
        let options = options.iter().map(|option| {
            Ok(DecisionOption {
                text: option.text("text")?,
                recommended: option.get("recommended")?.unwrap_or_default(),
                chosen: option.get("chosen")?.unwrap_or_default(),
                why: option.text("why")?,
            })
        });
        let replaces = members.objects("replaces")?;
        Ok(Self {
            question: members.text("question")?,
            options: options.collect::<Result<_, _>>()?,
            of: members.text("of")?,
            of_id: members.text("of_id")?,
            by: members.text("by")?,
            ask: members.text("ask")?,
            answers: members.texts("answers")?.unwrap_or_default(),
            answer: members.text("answer")?,
            given_by: members.text("given_by")?,
            given_by_id: members.text("given_by_id")?,
            given_by_waiting_id: members.text("given_by_waiting_id")?,
            by_session: members.get("by_session")?.unwrap_or_default(),
            given: members.text("given")?,
            links: members.texts("links")?.unwrap_or_default(),
            next: read_waits(members, "next")?,
            replaces: replaces.iter().map(DecisionRef::read).collect::<Result<_, _>>()?,
            withdrawn: members.text("withdrawn")?,
            ended: members.text("ended")?,
            how: members.text("how")?,
            why: members.text("why")?,
            taken_back: members.text("taken_back")?,
        })
    }

    /// Which change of a decision this is, by the first of these that it says; empty for one that says none.
    pub(crate) fn kind(&self) -> &'static str {
        let answered = !self.answer.is_empty() || self.options.iter().any(|option| option.chosen);
        match () {
            () if !self.taken_back.is_empty() => TAKEN_BACK,
            () if !self.withdrawn.is_empty() => WITHDRAWN,
            () if !self.ended.is_empty() && !self.how.is_empty() => ENDED,
            () if !self.answers.is_empty() && answered => ANSWER,
            () if !self.question.is_empty() && answered => MADE,
            () if !self.question.is_empty() => QUESTION,
            () => "",
        }
    }

    /// Caps and sanitises what a file says of a decision, and gives back what its kind has and nothing else of it.
    pub(crate) fn clean(self) -> Option<Self> {
        let mut all = Self {
            question: long(&self.question, MAX_DECISION),
            answer: long(&self.answer, MAX_DECISION),
            why: long(&self.why, MAX_OPTION),
            taken_back: version(&self.taken_back),
            withdrawn: version(&self.withdrawn),
            ended: version(&self.ended),
            how: Some(self.how)
                .filter(|how| [BY_DEFAULT, NOT_NEEDED].contains(&how.as_str()))
                .unwrap_or_default(),
            ..Self::default()
        };
        for option in self.options {
            let option = DecisionOption {
                text: long(&option.text, MAX_OPTION),
                why: long(&option.why, MAX_OPTION),
                ..option
            };
            if !option.text.is_empty() && all.options.len() < MAX_OPTIONS {
                all.options.push(option);
            }
        }
        for name in self.answers {
            if valid_version(&name) && !all.answers.contains(&name) && all.answers.len() < MAX_NAMED {
                all.answers.push(name);
            }
        }
        let kind = all.kind();
        let none = Self::default;
        match kind {
            TAKEN_BACK => {
                let taken_back = all.taken_back;
                return Some(Self { taken_back, ..none() });
            }
            WITHDRAWN => {
                let (withdrawn, why) = (all.withdrawn, all.why);
                return Some(Self {
                    withdrawn,
                    why,
                    ..none()
                });
            }
            ENDED => {
                let (ended, how, answer) = (all.ended, all.how, all.answer);
                return Some(Self {
                    ended,
                    how,
                    answer,
                    ..none()
                });
            }
            "" => return None,
            _ => {}
        }
        let id = |id: String| Some(id).filter(|id| valid_id(id)).unwrap_or_default();
        let mut out = Self {
            options: all.options,
            question: if kind == ANSWER {
                String::new()
            } else {
                all.question
            },
            ..none()
        };
        if kind == QUESTION {
            out.of = clean_label(&self.of);
            out.of_id = id(self.of_id);
            out.by = day(&self.by);
            out.ask = Some(self.ask).filter(|ask| valid_ask(ask)).unwrap_or_default();
            return Some(out);
        }
        out.answer = all.answer;
        out.given = day(&self.given);
        out.given_by = clean_label(&self.given_by);
        out.given_by_id = id(self.given_by_id);
        out.given_by_waiting_id = id(self.given_by_waiting_id);
        out.by_session = self.by_session;
        if out.given_by.is_empty() != out.by_session {
            // Nobody's word is made of a doubt.
            (out.given_by, out.given_by_id, out.by_session) = (String::new(), String::new(), true);
            out.given_by_waiting_id.clear();
        }
        for link in self.links {
            let link = cut(line(&link), MAX_DECISION_LINK);
            if !link.is_empty() && !out.links.contains(&link) && out.links.len() < MAX_DECISION_LINKS {
                out.links.push(link);
            }
        }
        out.next = self.next.map(clean_waits);
        if kind == ANSWER {
            out.answers = all.answers;
            return Some(out);
        }
        for named in self.replaces {
            if named.is_valid() && !out.replaces.contains(&named) && out.replaces.len() < MAX_NAMED {
                out.replaces.push(named);
            }
        }
        Some(out)
    }
}

impl Decision {
    /// The decision that a change of what `in` names carries, as a comment, and the words of the history.
    pub(crate) fn of(change: &Change, r#in: &str, people: &People) -> Option<(Comment, &'static str)> {
        let fields = change.decision.as_ref()?;
        let who = |label: &str, id: &str| {
            if label.is_empty() {
                return (String::new(), id.to_owned());
            }
            let who = people.who(label, id, change.at);
            (who.name, who.id)
        };
        let (of, of_id) = who(&fields.of, &fields.of_id);
        let given_by = if fields.given_by.is_empty() {
            Who {
                id: fields.given_by_id.clone(),
                ..Who::default()
            }
        } else {
            let (id, waiting) = (&fields.given_by_id, &fields.given_by_waiting_id);
            people.writer(&fields.given_by, id, waiting, change.at)
        };
        let (given_by, given_by_id) = (given_by.name, given_by.id);
        let said = Said::of(change, people);
        let kind = fields.kind();
        let (to, words) = match kind {
            QUESTION => ("", "asked for a decision"),
            ANSWER => (fields.answers[0].as_str(), "answered a question"),
            WITHDRAWN => (fields.withdrawn.as_str(), "withdrew a question"),
            ENDED if fields.how == BY_DEFAULT => {
                (fields.ended.as_str(), "ended a question that nobody answered")
            }
            ENDED => (fields.ended.as_str(), "ended a question that is needed no longer"),
            TAKEN_BACK => (fields.taken_back.as_str(), "took back a decision"),
            _ => ("", "wrote down a decision"),
        };
        let decision = Self {
            version: change.version().to_owned(),
            kind,
            question: fields.question.clone(),
            options: fields.options.clone(),
            of,
            of_id,
            by: fields.by.clone(),
            ask: fields.ask.clone(),
            to: to.to_owned(),
            answer: fields.answer.clone(),
            given_by,
            given_by_id,
            by_session: fields.by_session,
            given: fields.given.clone(),
            links: fields.links.clone(),
            next: fields.next.as_ref().map(|next| people.name_each(next, change.at)),
            replaces: fields.replaces.clone(),
            how: fields.how.clone(),
            why: fields.why.clone(),
            reading: DecisionReading::default(),
            r#in: r#in.to_owned(),
            knew: fields.answers.iter().skip(1).cloned().collect(),
            said: said.clone(),
        };
        let comment = Comment {
            at: said.at,
            by: said.by,
            by_id: said.by_id,
            session: said.session,
            text: String::new(),
            decision: Some(Box::new(decision)),
            ..Comment::default()
        };
        Some((comment, words))
    }

    #[must_use]
    pub fn named(&self) -> DecisionRef {
        DecisionRef {
            r#in: self.r#in.clone(),
            version: self.version.clone(),
        }
    }

    /// Whether two answers that did not know each other are one: they chose the same, or where neither chose, one and the
    /// same gave them.
    fn is_like(&self, other: &Self) -> bool {
        let chose = |decision: &Self| -> Vec<String> {
            let chosen = decision.options.iter().filter(|option| option.chosen);
            chosen.map(|option| line(&option.text)).collect()
        };
        let (mine, theirs) = (chose(self), chose(other));
        let all_in = |some: &[String], of: &[String]| {
            some.iter()
                .all(|one| of.iter().any(|had| same_without_case(had, one)))
        };
        if mine.is_empty() && theirs.is_empty() {
            return self.has_giver_of(other);
        }
        all_in(&mine, &theirs) && all_in(&theirs, &mine)
    }

    /// Whether both are the word of one: of a person, or of a session's of one writer.
    fn has_giver_of(&self, other: &Self) -> bool {
        let giver = |one: &Self| {
            if one.by_session {
                (one.said.by_id.clone(), one.said.by.clone())
            } else {
                (one.given_by_id.clone(), one.given_by.clone())
            }
        };
        let ((mine, my_name), (theirs, their_name)) = (giver(self), giver(other));
        let same = mine == theirs && (!mine.is_empty() || same_without_case(&my_name, &their_name));
        self.by_session == other.by_session && same
    }
}

/// The decisions among some comments, in their order.
pub fn decisions(comments: &[Comment]) -> impl Iterator<Item = &Decision> {
    comments.iter().filter_map(|comment| comment.decision.as_deref())
}

/// Sets what the decisions among these comments read as, when the board has no others.
pub(crate) fn read_alone(comments: &mut [Comment]) {
    let mut readings = read_all(decisions(comments).collect());
    set_readings(comments, &mut readings);
}

fn set_readings(comments: &mut [Comment], readings: &mut BTreeMap<DecisionRef, DecisionReading>) {
    for decision in comments
        .iter_mut()
        .filter_map(|comment| comment.decision.as_mut())
    {
        decision.reading = readings.remove(&decision.named()).unwrap_or_default();
    }
}

/// All that one reaches along some names, itself only when it stands in a circle.
fn reached(from: usize, along: &[Vec<usize>]) -> BTreeSet<usize> {
    let (mut seen, mut next) = (BTreeSet::new(), along[from].clone());
    while let Some(at) = next.pop() {
        if seen.insert(at) {
            next.extend(&along[at]);
        }
    }
    seen
}

/// What each of these decisions reads as, when the board has no others.
fn read_all(mut all: Vec<&Decision>) -> BTreeMap<DecisionRef, DecisionReading> {
    all.sort_by(|a, b| (a.said.at, &a.version, &a.r#in).cmp(&(b.said.at, &b.version, &b.r#in)));
    let at: BTreeMap<(&str, &str), usize> = all
        .iter()
        .enumerate()
        .map(|(index, one)| ((one.r#in.as_str(), one.version.as_str()), index))
        .collect();
    let mut readings = vec![DecisionReading::default(); all.len()];
    for (index, one) in all.iter().enumerate().filter(|(_, one)| one.kind == TAKEN_BACK) {
        let of = at.get(&(one.r#in.as_str(), one.to.as_str()));
        if let Some(of) = of.filter(|of| ![QUESTION, TAKEN_BACK].contains(&all[**of].kind)) {
            readings[*of].reads = TAKEN_BACK;
            readings[index].reads = STANDS;
        }
    }
    let gone: Vec<bool> = readings
        .iter()
        .map(|reading| reading.reads == TAKEN_BACK)
        .collect();
    let counts = |index: usize| all[index].kind != TAKEN_BACK && !gone[index];
    // What each takes the place of, and what takes the place of each.
    let (mut over, mut by) = (vec![Vec::new(); all.len()], vec![Vec::new(); all.len()]);
    for (index, one) in all.iter().enumerate().filter(|(index, _)| counts(*index)) {
        let here = |name| at.get(&(one.r#in.as_str(), name)).copied();
        let to = here(one.to.as_str()).filter(|of| all[*of].kind == QUESTION);
        let knew = one.knew.iter().filter_map(|name| here(name));
        let replaces = one.replaces.iter();
        let replaces =
            replaces.filter_map(|named| at.get(&(named.r#in.as_str(), named.version.as_str())).copied());
        for of in to.into_iter().chain(knew).chain(replaces) {
            if of != index && counts(of) && !over[index].contains(&of) {
                over[index].push(of);
                by[of].push(index);
            }
        }
    }
    for index in (0..all.len()).filter(|index| counts(*index) && all[*index].kind != QUESTION) {
        // What stands in a circle with it is shown, and not followed.
        let under = if by[index].is_empty() {
            BTreeSet::new()
        } else {
            reached(index, &over)
        };
        let mut reads = STANDS;
        for other in by[index].iter().filter(|other| !under.contains(other)) {
            if all[*other].kind == MADE {
                readings[index].replaced_by.push(all[*other].named());
            } else {
                reads = SETTLED;
            }
        }
        readings[index].reads = if readings[index].replaced_by.is_empty() {
            reads
        } else {
            REPLACED
        };
    }
    for index in (0..all.len()).filter(|index| counts(*index)) {
        let is_question = all[index].kind == QUESTION;
        if by[index].is_empty() && !is_question {
            continue;
        }
        // Those that took its place and stand, the earliest first, and none in a circle with it.
        let under = reached(index, &over);
        let mut stand: Vec<usize> = reached(index, &by).into_iter().collect();
        stand.retain(|of| {
            !under.contains(of)
                && all[*of].kind != QUESTION
                && ![SETTLED, REPLACED].contains(&readings[*of].reads)
        });
        let settle: Vec<&Decision> = stand.iter().map(|of| all[*of]).collect();
        let reads = read_question(&settle);
        if is_question {
            readings[index].reads = reads;
            readings[index].settled = settle.iter().map(|one| one.named()).collect();
        }
        // Two that took the place of one decision apart are no more than two answers to one question.
        if reads == APART {
            for of in &stand {
                readings[*of].reads = APART;
                for other in stand.iter().filter(|other| *other != of) {
                    let named = all[*other].named();
                    if !readings[*of].apart.contains(&named) {
                        readings[*of].apart.push(named);
                    }
                }
            }
        }
    }
    all.iter().map(|one| one.named()).zip(readings).collect()
}

/// What a question reads as that those settle now.
fn read_question(by: &[&Decision]) -> &'static str {
    let answers: Vec<_> = by
        .iter()
        .filter(|one| ![WITHDRAWN, ENDED].contains(&one.kind))
        .collect();
    match (by.last(), answers.split_first()) {
        (None, _) => OPEN,
        (Some(last), None) => last.kind,
        (_, Some((first, others)))
            if answers.len() == by.len() && others.iter().all(|one| one.is_like(first)) =>
        {
            ANSWERED
        }
        _ => APART,
    }
}

impl Item {
    /// What the decisions on the item left waiting that stand, but those whose next somebody settled who said anew what
    /// the item waits on.
    fn next_waits(&self) -> impl Iterator<Item = Wait> {
        decisions(&self.comments)
            .filter(|one| one.reading.reads == STANDS && !self.settled_next.contains(&one.version))
            .flat_map(|one| {
                let next = one.next.iter().flatten();
                next.map(|wait| Wait {
                    decision: one.version.clone(),
                    ..wait.clone()
                })
            })
    }

    /// All that the item waits on by anybody's word, over or not: its own list, and what the decisions on it left
    /// waiting.
    #[must_use]
    pub fn waits_said(&self) -> Vec<Wait> {
        let mut out = self.waits_on.clone();
        for wait in self.next_waits() {
            if !out.iter().any(|had| had.same(&wait)) {
                out.push(wait);
            }
        }
        out
    }

    /// The versions of the decisions whose next a new list of what the item waits on takes the place of.
    #[must_use]
    pub fn next_settled(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for wait in self.next_waits() {
            if !out.contains(&wait.decision) {
                out.push(wait.decision);
            }
        }
        out
    }

    /// Whom the open questions on the item ask.
    pub(crate) fn question_waits(&self) -> impl Iterator<Item = Wait> {
        decisions(&self.comments)
            .filter(|one| {
                one.kind == QUESTION && [OPEN, APART].contains(&one.reading.reads) && !one.of.is_empty()
            })
            .map(|one| Wait {
                member: one.of.clone(),
                member_id: one.of_id.clone(),
                question: one.version.clone(),
                apart: one.reading.reads == APART,
                ..Wait::default()
            })
    }
}

impl Board {
    /// The comments of what a place names.
    #[must_use]
    pub fn comments_at(&self, r#in: &str) -> &[Comment] {
        let comments = match place(r#in) {
            Some(("items", id)) => self.item(id).map(|item| &item.comments),
            Some(("requirements", id)) => self.requirement(id).map(|one| &one.record.comments),
            Some((_, id)) => self.project(id).map(|project| &project.record.comments),
            None => None,
        };
        comments.map_or(&[], Vec::as_slice)
    }

    /// The other places with a decision that one here takes the place of, or that has to do with one here: those read
    /// differently with this one.
    pub fn bound_at<'a>(&'a self, r#in: &'a str) -> impl Iterator<Item = &'a str> {
        decisions(self.comments_at(r#in))
            .flat_map(|one| {
                let DecisionReading {
                    settled,
                    replaced_by,
                    apart,
                    ..
                } = &one.reading;
                one.replaces.iter().chain(settled).chain(replaced_by).chain(apart)
            })
            .map(|named| named.r#in.as_str())
            .filter(move |other| *other != r#in)
    }

    /// How many decisions a place has, those that were taken back and the taking back too. What any of the board reads as
    /// changes when this does somewhere, and never without.
    #[must_use]
    pub fn count_decisions(&self, r#in: &str) -> usize {
        decisions(self.comments_at(r#in)).count()
    }

    /// The decision that a ref names.
    #[must_use]
    pub fn decision(&self, named: &DecisionRef) -> Option<&Decision> {
        decisions(self.comments_at(&named.r#in)).find(|one| one.version == named.version)
    }

    /// Works out what every decision of the board reads as.
    pub(crate) fn decide(&mut self) {
        let projects = self
            .project_files
            .held()
            .flat_map(|one| decisions(&one.record.comments));
        let requirements = self
            .requirement_files
            .held()
            .flat_map(|one| decisions(&one.record.comments));
        let items = self.items().flat_map(|item| decisions(&item.comments));
        let all: Vec<&Decision> = projects.chain(requirements).chain(items).collect();
        if all.is_empty() {
            return;
        }
        let mut places: BTreeMap<String, BTreeMap<DecisionRef, DecisionReading>> = BTreeMap::new();
        for (named, reading) in read_all(all) {
            places
                .entry(named.r#in.clone())
                .or_default()
                .insert(named, reading);
        }
        for (r#in, mut readings) in places {
            let comments = match place(&r#in) {
                Some(("items", id)) => {
                    { self.folded.get_mut(id) }.map(|item| &mut Arc::make_mut(item).comments)
                }
                Some(("requirements", id)) => self
                    .requirement_files
                    .get_mut(id)
                    .map(|one| &mut one.record.comments),
                Some((_, id)) => self
                    .project_files
                    .get_mut(id)
                    .map(|project| &mut project.record.comments),
                None => None,
            };
            if let Some(comments) = comments {
                set_readings(comments, &mut readings);
            }
        }
    }
}
