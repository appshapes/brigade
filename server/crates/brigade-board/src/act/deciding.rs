//! The acts on decisions: what `brigade decision record`, `answer`, `withdraw` and `take-back` do. In the app it is the
//! person who is signed in that decides, and never a session.

use serde::Deserialize;

use super::{Made, Reason, Refusal, To, long_text, no, of};
use crate::board::Board;
use crate::decisions::{
    Decision, DecisionFields, DecisionOption, DecisionRef, MADE, MAX_DECISION, MAX_DECISION_LINK,
    MAX_DECISION_LINKS, MAX_OPTION, MAX_OPTIONS, OPEN, QUESTION, REPLACED, SETTLED, TAKEN_BACK, WITHDRAWN,
    decisions, place,
};
use crate::marks::{has_come, valid_day};
use crate::stands::Wait;
use crate::text::{line, same_without_case};
use crate::write::{Author, clean_block, clean_line};

/// A question, put to somebody or to nobody, or with an answer or a chosen option a decision that was never asked on the
/// board. `in` is what it stands on, as `items/<id>`, `requirements/<id>` or `projects/<id>`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AddDecision {
    pub r#in: String,
    pub question: String,
    /// Whom the question is put to, and the day an answer is needed by.
    pub of: Option<To>,
    pub by: Option<String>,
    #[serde(flatten)]
    pub decides: Decides,
    /// What it takes the place of.
    #[serde(default)]
    pub replaces: Vec<DecisionRef>,
}

/// What an answer and a decision share.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Decides {
    #[serde(default)]
    pub options: Vec<DecisionOption>,
    #[serde(default)]
    pub answer: String,
    /// The day it was decided, when that is not the day it is written.
    pub given: Option<String>,
    #[serde(default)]
    pub links: Vec<String>,
    /// What is waited on now: empty for nothing, and left out when nobody said.
    pub next: Option<Vec<Wait>>,
}

/// An answer to the question with that version. `over` is what the person had read that settles it: an answer takes the
/// place of nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AnswerDecision {
    pub r#in: String,
    pub version: String,
    #[serde(default)]
    pub over: Vec<String>,
    #[serde(flatten)]
    pub decides: Decides,
}

impl Decides {
    fn is_said(&self) -> bool {
        !self.answer.trim().is_empty() || self.options.iter().any(|option| option.chosen)
    }

    /// The options as they are said, each once.
    fn said(&self) -> Result<Vec<DecisionOption>, Refusal> {
        const FIELD: &str = "options";
        if self.options.len() > MAX_OPTIONS {
            return no(Reason::TooManyOptions, FIELD);
        }
        let mut said: Vec<DecisionOption> = Vec::with_capacity(self.options.len());
        for option in &self.options {
            let text = clean_block(&option.text, MAX_OPTION).map_err(of("option"))?;
            if said.iter().any(|had| is_option(had, &text)) {
                return no(Reason::Duplicate, FIELD);
            }
            said.push(DecisionOption {
                text,
                why: long_text(&option.why, MAX_OPTION, "why")?,
                ..option.clone()
            });
        }
        Ok(said)
    }

    /// The part of the change that says what was decided and by whom, `put` being the options of the question.
    fn fields(
        &self,
        board: &Board,
        r#in: &str,
        put: &[DecisionOption],
        who: &Author<'_>,
    ) -> Result<DecisionFields, Refusal> {
        if !self.is_said() {
            return no(Reason::AnswerNeeded, "answer");
        }
        let mut links: Vec<String> = Vec::new();
        for link in &self.links {
            let link = clean_line(link, MAX_DECISION_LINK).map_err(of("links"))?;
            if !links.contains(&link) {
                links.push(link);
            }
        }
        if links.len() > MAX_DECISION_LINKS {
            return no(Reason::TooMany, "links");
        }
        let given = self.given.clone().unwrap_or_default();
        if !given.is_empty() && !valid_day(&given) {
            return no(Reason::DayForm, "given");
        }
        if !given.is_empty() && !has_come(&given, who.at) {
            return no(Reason::DayAhead, "given");
        }
        let item = place(r#in)
            .filter(|(dir, _)| *dir == "items")
            .and_then(|(_, id)| board.item(id));
        let next = self
            .next
            .as_ref()
            .map(|next| board.waits_of(item, &[], next, "next"));
        let (given_by, given_by_id) = board.assignee(&To::PersonId(who.person.to_owned()))?;
        Ok(DecisionFields {
            options: answered(put, self.said()?),
            answer: long_text(&self.answer, MAX_DECISION, "answer")?,
            given_by,
            given_by_id: given_by_id.unwrap_or_default(),
            given,
            links,
            next: next.transpose()?,
            ..DecisionFields::default()
        })
    }
}

fn is_option(option: &DecisionOption, text: &str) -> bool {
    same_without_case(&line(&option.text), &line(text))
}

/// The options of an answer to those that were put: what was said of each, in the words it was put in, and, once one is
/// chosen, the others as turned down.
fn answered(put: &[DecisionOption], said: Vec<DecisionOption>) -> Vec<DecisionOption> {
    let chosen = said.iter().any(|option| option.chosen);
    let mut out: Vec<DecisionOption> = Vec::new();
    for had in put {
        let of_it = said.iter().find(|option| is_option(option, &had.text));
        if of_it.is_none() && !chosen {
            continue;
        }
        let of_it = of_it.cloned().unwrap_or_default();
        out.push(DecisionOption {
            text: had.text.clone(),
            recommended: had.recommended || of_it.recommended,
            chosen: of_it.chosen,
            why: of_it.why,
        });
    }
    for option in &said {
        if !put.iter().any(|had| is_option(had, &option.text)) {
            out.push(option.clone());
        }
    }
    // Where they are too many together, the question alone keeps those that nothing was said of.
    while out.len() > MAX_OPTIONS {
        let Some(unsaid) = out
            .iter()
            .rposition(|option| !said.iter().any(|one| is_option(one, &option.text)))
        else {
            break;
        };
        out.remove(unsaid);
    }
    out
}

/// Refuses a place that the board has nothing at.
fn stands_at(board: &Board, r#in: &str) -> Result<(), Refusal> {
    let (there, reason) = match place(r#in) {
        Some(("requirements", id)) => (board.requirement(id).is_some(), Reason::NoSuchRequirement),
        Some(("projects", id)) => (board.project(id).is_some(), Reason::NoSuchProject),
        Some((_, id)) => (board.item(id).is_some(), Reason::NoSuchWorkItem),
        None => (false, Reason::NoSuchWorkItem),
    };
    if there { Ok(()) } else { no(reason, "in") }
}

fn decision_of<'a>(board: &'a Board, r#in: &str, version: &str) -> Result<&'a Decision, Refusal> {
    stands_at(board, r#in)?;
    let named = DecisionRef {
        r#in: r#in.to_owned(),
        version: version.to_owned(),
    };
    board
        .decision(&named)
        .map_or_else(|| no(Reason::NoSuchDecision, "version"), Ok)
}

fn question_of<'a>(board: &'a Board, r#in: &str, version: &str) -> Result<&'a Decision, Refusal> {
    let question = decision_of(board, r#in, version)?;
    if question.kind != QUESTION {
        return no(Reason::NotAQuestion, "version");
    }
    Ok(question)
}

/// What an act on a decision is about: the place, by its kind.
pub(super) fn about(board: &Board, r#in: &str) -> Made {
    let mut made = Made::default();
    match place(r#in) {
        Some(("requirements", id)) => {
            made.requirement = Some(id.to_owned());
            made.project = board.requirement(id).map(|one| one.project.clone());
        }
        Some(("projects", id)) => made.project = Some(id.to_owned()),
        Some((_, id)) => made.item = Some(id.to_owned()),
        None => {}
    }
    made
}

fn write(board: &Board, r#in: &str, fields: DecisionFields, who: &mut Author<'_>) -> Result<Made, Refusal> {
    let file = who.decide(board, r#in, fields).map_err(of("in"))?;
    let name = file.path.trim_end_matches(".json").rsplit_once('-');
    Ok(Made {
        decision: name.map(|(_, version)| version.to_owned()),
        file: Some(file),
        ..about(board, r#in)
    })
}

pub(super) fn add(act: &AddDecision, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
    let r#in = act.r#in.as_str();
    stands_at(board, r#in)?;
    let question = clean_block(&act.question, MAX_DECISION).map_err(of("question"))?;
    let mut fields = if act.decides.is_said() {
        act.decides.fields(board, r#in, &[], who)?
    } else {
        asks(act, board)?
    };
    fields.question = question;
    for named in &act.replaces {
        let Some(had) = board
            .decision(named)
            .filter(|had| ![TAKEN_BACK, WITHDRAWN].contains(&had.kind))
        else {
            return no(Reason::NoSuchDecision, "replaces");
        };
        if [REPLACED, TAKEN_BACK, SETTLED].contains(&had.reading.reads)
            || had.kind == QUESTION && !had.reading.settled.is_empty()
        {
            return no(Reason::DecisionGone, "replaces");
        }
        fields.replaces.push(had.named());
    }
    let asked = decisions(board.comments_at(r#in)).any(|had| {
        had.kind == QUESTION
            && had.reading.reads == OPEN
            && !fields.replaces.contains(&had.named())
            && same_without_case(&line(&had.question), &line(&fields.question))
    });
    if asked {
        return no(Reason::AskedAlready, "question");
    }
    write(board, r#in, fields, who)
}

/// A question that waits for its answer.
fn asks(act: &AddDecision, board: &Board) -> Result<DecisionFields, Refusal> {
    let says = &act.decides;
    if !act.replaces.is_empty() || !says.links.is_empty() || says.next.is_some() || says.given.is_some() {
        return no(Reason::AnswerNeeded, "answer");
    }
    let by = act.by.clone().unwrap_or_default();
    if !by.is_empty() && !valid_day(&by) {
        return no(Reason::DayForm, "by");
    }
    let (of, of_id) = match &act.of {
        Some(to) => {
            let asked = board.assignee(to)?;
            board.reads_this(asked.1.as_ref(), "of")?;
            asked
        }
        None => (String::new(), None),
    };
    Ok(DecisionFields {
        options: says.said()?,
        of,
        of_id: of_id.unwrap_or_default(),
        by,
        ..DecisionFields::default()
    })
}

pub(super) fn answer(act: &AnswerDecision, board: &Board, who: &mut Author<'_>) -> Result<Made, Refusal> {
    let r#in = act.r#in.as_str();
    let question = question_of(board, r#in, &act.version)?;
    let settled = &question.reading.settled;
    if settled.iter().any(|had| !act.over.contains(&had.version)) {
        return no(Reason::AnsweredAlready, "version");
    }
    let by_a_decision = |had: &DecisionRef| board.decision(had).is_some_and(|one| one.kind == MADE);
    if settled.iter().any(by_a_decision) {
        return no(Reason::DecisionGone, "over");
    }
    if act
        .over
        .iter()
        .any(|over| !settled.iter().any(|had| had.version == *over))
    {
        return no(Reason::Version, "over");
    }
    let mut fields = act.decides.fields(board, r#in, &question.options, who)?;
    fields.answers = [std::slice::from_ref(&question.version), act.over.as_slice()].concat();
    write(board, r#in, fields, who)
}

pub(super) fn withdraw(
    board: &Board,
    r#in: &str,
    version: &str,
    why: &str,
    who: &mut Author<'_>,
) -> Result<Made, Refusal> {
    let question = question_of(board, r#in, version)?;
    if question.reading.reads == WITHDRAWN {
        return Ok(about(board, r#in));
    }
    if !question.reading.settled.is_empty() {
        return no(Reason::AnsweredAlready, "version");
    }
    let fields = DecisionFields {
        withdrawn: question.version.clone(),
        why: clean_block(why, MAX_OPTION).map_err(of("why"))?,
        ..DecisionFields::default()
    };
    write(board, r#in, fields, who)
}

pub(super) fn take_back(
    board: &Board,
    r#in: &str,
    version: &str,
    who: &mut Author<'_>,
) -> Result<Made, Refusal> {
    let had = decision_of(board, r#in, version)?;
    match had.kind {
        QUESTION => return no(Reason::IsAQuestion, "version"),
        TAKEN_BACK => return no(Reason::NoSuchDecision, "version"),
        _ => {}
    }
    if had.reading.reads == TAKEN_BACK {
        return Ok(about(board, r#in));
    }
    let fields = DecisionFields {
        taken_back: had.version.clone(),
        ..DecisionFields::default()
    };
    write(board, r#in, fields, who)
}
