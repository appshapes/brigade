//! What Jira is told to do: the changes of [`crate::back`] as its requests. Every text goes in the body: an address is written down by
//! machines on the way.
//!
//! It takes a title, a text, the step of an issue and a comment. The rest is work item 838, and is never due until then
//! ([`crate::source::Takes::fields`]).

use std::collections::BTreeSet;

use brigade_board::text::line;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::asks::Id;
use super::text;
use super::tree::tree;
use crate::back::{Field, Goes};
use crate::made::NewCard;
use crate::tells::{Ask, Requests, Write};
use crate::withheld::clean;

/// The longest that is handed on of what Jira says to a request that it did not take, in characters.
const MOST_SAID: usize = 300;

fn write(method: &'static str, issue: &str, what: &str, body: &Value) -> Option<Write> {
    let issue: Id = issue.parse().ok()?;
    Some(Write {
        method,
        path: format!("/rest/api/3/issue/{issue}{what}"),
        body: body.to_string(),
    })
}

/// A text of ours as Jira gives it back and [`text::markdown`] reads it.
#[must_use]
pub fn comes_back(text: &str) -> String {
    text::markdown(&tree(text).to_string()).text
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
        let (mut fields, mut of) = (Map::new(), BTreeSet::new());
        if let Some(title) = &goes.set.title {
            fields.insert("summary".to_owned(), json!(title));
            of.insert(Field::Title);
        }
        if let Some(text) = &goes.set.text {
            fields.insert("description".to_owned(), tree(text));
            of.insert(Field::Text);
        }
        let says = (!of.is_empty())
            .then(|| write("PUT", &goes.card, "", &json!({"fields": fields})))
            .flatten();
        // One step is where it stands and how, so both have gone with it or neither.
        let step = goes.set.way.as_ref().and_then(|way| {
            let body = json!({"transition": {"id": way}});
            write("POST", &goes.card, "/transitions", &body)
        });
        let of_step = BTreeSet::from([Field::List, Field::State]);
        [(of, says), (of_step, step)]
            .into_iter()
            .filter_map(|(of, write)| {
                Some(Ask {
                    of,
                    write: write?,
                    needs: None,
                })
            })
            .collect()
    }

    fn comment(&self, card: &str, text: &str) -> Option<Write> {
        write("POST", card, "/comment", &json!({"body": tree(text)}))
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

    /// What goes there has the form that it has here, calls nobody, and is known as ours when it comes back.
    #[test]
    fn a_comment_goes_in_its_form() {
        let text =
            "Kim, in a coding session:\n\nThe **gate** is @sam's:\n- see https://quay.example/3\n- or ask";
        let write = Asks.comment("10107", text).unwrap();
        assert_eq!(
            (write.method, write.path.as_str()),
            ("POST", "/rest/api/3/issue/10107/comment")
        );
        let body: Value = serde_json::from_str(&write.body).unwrap();
        let words = |text: &str| json!({"type": "text", "text": text});
        let paragraph = |content: Value| json!({"type": "paragraph", "content": content});
        let link = json!([{"type": "link", "attrs": {"href": "https://quay.example/3"}}]);
        let is = json!({"type": "doc", "version": 1, "content": [
            paragraph(json!([words("Kim, in a coding session:")])),
            paragraph(json!([
                words("The "),
                {"type": "text", "text": "gate", "marks": [{"type": "strong"}]},
                words(" is @sam's:"),
            ])),
            {"type": "bulletList", "content": [
                {"type": "listItem", "content": [paragraph(json!([
                    words("see "),
                    {"type": "text", "text": "https://quay.example/3", "marks": link},
                ]))]},
                {"type": "listItem", "content": [paragraph(json!([words("or ask")]))]},
            ]},
        ]});
        assert_eq!(body["body"], is);
        // Jira's page has a blank line before each list, and that is no change of anybody's.
        assert_eq!(comes_back(text), text.replace("sam's:\n", "sam's:\n\n"));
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
