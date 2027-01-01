//! What Jira is told to do: the changes of [`crate::back`] as its requests. Every text goes in the body: an address is written down by
//! machines on the way.
//!
//! It takes the step of an issue and a comment. The rest is work item 838, and is never due until then
//! ([`crate::source::Takes::fields`]).

use std::collections::BTreeSet;

use brigade_board::text::line;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::asks::Id;
use super::text;
use crate::back::{Field, Goes};
use crate::made::NewCard;
use crate::tells::{Ask, Requests, Write};
use crate::withheld::clean;

/// The longest that is handed on of what Jira says to a request that it did not take, in characters.
const MOST_SAID: usize = 300;

fn post(issue: &str, what: &str, body: &Value) -> Option<Write> {
    let issue: Id = issue.parse().ok()?;
    Some(Write {
        method: "POST",
        path: format!("/rest/api/3/issue/{issue}/{what}"),
        body: body.to_string(),
    })
}

/// Words as Jira has them: each block of lines is a paragraph. A text of Jira's can tell somebody of itself, or show what stands behind a
/// link, by a node of its own. Here are words alone, so that none of ours does.
///
/// shortcut: the signs of Markdown stand there as they are written here, until a description goes there too and has a form (838).
fn document(text: &str) -> Value {
    let lines: Vec<&str> = text.lines().collect();
    // Jira takes no text that is empty.
    let blocks = { lines.split(|line| line.trim().is_empty()) }.filter(|block| !block.is_empty());
    let blocks = blocks.map(|block| {
        let words = block.iter().map(|line| json!({"type": "text", "text": line}));
        let all = words.flat_map(|words| [json!({"type": "hardBreak"}), words]);
        json!({"type": "paragraph", "content": all.skip(1).collect::<Vec<_>>()})
    });
    json!({"type": "doc", "version": 1, "content": blocks.collect::<Vec<_>>()})
}

/// A text of ours as Jira gives it back and [`text::markdown`] reads it.
#[must_use]
pub fn comes_back(text: &str) -> String {
    text::markdown(&document(text).to_string()).text
}

/// What Jira says to a request that it did not take, as one line with no password in it. Empty where it says nothing that can be read.
#[must_use]
pub fn says(answer: &str) -> String {
    #[derive(Default, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    struct Refused {
        error_messages: Vec<String>,
        errors: Map<String, Value>,
    }
    let refused: Refused = serde_json::from_str(answer).unwrap_or_default();
    let of_fields = refused.errors.values().filter_map(Value::as_str);
    let all = refused.error_messages.iter().map(String::as_str).chain(of_fields);
    let all: Vec<String> = all.map(line).filter(|one| !one.is_empty()).collect();
    clean(&all.join(" ")).text.chars().take(MOST_SAID).collect()
}

/// Jira's requests for one space.
pub struct Asks;

impl Requests for Asks {
    fn card(&mut self, goes: &Goes) -> Vec<Ask> {
        // One step is where it stands and how, so both have gone with it or neither.
        let step = goes.set.way.as_ref().and_then(|way| {
            let body = json!({"transition": {"id": way}});
            post(&goes.card, "transitions", &body)
        });
        let ask = step.map(|write| Ask {
            of: BTreeSet::from([Field::List, Field::State]),
            write,
            needs: None,
        });
        ask.into_iter().collect()
    }

    fn comment(&self, card: &str, text: &str) -> Option<Write> {
        post(card, "comment", &json!({"body": document(text)}))
    }

    fn makes(&mut self, _: &NewCard, _: Option<&str>) -> Option<Write> {
        None
    }

    fn became(&mut self, _: &str, _: &str) {}

    fn did_not_move(&mut self, _: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What goes there is words in paragraphs and nothing that Jira would read as more, and what comes back is known as ours.
    #[test]
    fn a_comment_is_words_in_paragraphs() {
        let text = "Kim, in a coding session:\n\nThe **gate** is @sam's:\n- see https://quay.example/3\n\n\n# 4 [x](y) \\ `z`\n";
        let write = Asks.comment("10107", text).unwrap();
        assert_eq!(
            (write.method, write.path.as_str()),
            ("POST", "/rest/api/3/issue/10107/comment")
        );
        let body: Value = serde_json::from_str(&write.body).unwrap();
        let words = |text: &str| json!({"type": "text", "text": text});
        let is = json!({"type": "doc", "version": 1, "content": [
            {"type": "paragraph", "content": [words("Kim, in a coding session:")]},
            {"type": "paragraph", "content": [
                words("The **gate** is @sam's:"),
                {"type": "hardBreak"},
                words("- see https://quay.example/3"),
            ]},
            {"type": "paragraph", "content": [words("# 4 [x](y) \\ `z`")]},
        ]});
        assert_eq!(body["body"], is);
        // The signs are Markdown by now, so it reads here as it was written.
        let back = comes_back(text);
        assert_ne!(back, text);
        assert!(
            back.contains("\\*\\*gate\\*\\*") && back.contains("\\# 4"),
            "{back}"
        );
        assert!(Asks.comment("10107/../7", text).is_none());
    }

    #[test]
    fn what_jira_says_is_one_line_without_a_password() {
        let of = |answer: Value| says(&answer.to_string());
        assert_eq!(
            of(json!({"errorMessages": ["Somebody has to\nhave it first"], "errors": {}})),
            "Somebody has to have it first"
        );
        assert_eq!(
            of(json!({"errorMessages": [], "errors": {"resolution": "It is required."}})),
            "It is required."
        );
        assert!(!of(json!({"errorMessages": ["Use password: tide-and-9-gulls first"]})).contains("gulls"));
        assert_eq!(of(json!({"errorMessages": ["a".repeat(900)]})).len(), MOST_SAID);
        assert_eq!(
            [says("<html>"), says(""), of(json!({"errorMessages": [7]}))],
            ["", "", ""]
        );
    }
}
