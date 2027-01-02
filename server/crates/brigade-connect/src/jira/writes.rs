//! What Jira is told to do: the changes of [`crate::back`] as its requests. Every text goes in the body: an address is written down by
//! machines on the way.
//!
//! What can be refused by itself is a request of its own, so that it holds back nothing else. The step is the last of them: it can want
//! somebody who has the issue, and where it goes the rest can be closed. Then it gets its place there, and none where it did not go.

use std::collections::BTreeSet;

use brigade_board::text::line;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::asks::{Id, MARK};
use super::places::Places;
use super::text;
use super::tree::tree;
use super::way::May;
use crate::back::{Field, Goes, Turns};
use crate::made::{Made, NewCard};
use crate::source::SourceBoard;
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
    // Of who is to have it Jira says the id alone, which tells nobody anything.
    let of_fields = { refused.errors.iter() }.filter(|(field, _)| *field != "assignee");
    let of_fields = of_fields.filter_map(|(_, says)| says.as_str());
    let all = refused.error_messages.iter().map(String::as_str).chain(of_fields);
    let all: Vec<String> = all.map(line).filter(|one| !one.is_empty()).collect();
    clean(&all.join(" ")).text.chars().take(MOST_SAID).collect()
}

/// The space and the type of the issue that a request is to make.
#[must_use]
pub fn what(write: &Write) -> Option<(Id, Id)> {
    let body: Value = serde_json::from_str(&write.body).ok()?;
    let of = |field: &str| body["fields"][field]["id"].as_str()?.parse().ok();
    Some((of("project")?, of("issuetype")?))
}

/// The issue that Jira says it made, where people open the site at `site`.
#[must_use]
pub fn made(answer: &str, site: &str) -> Option<Made> {
    #[derive(Deserialize)]
    struct Is {
        id: String,
        key: String,
    }
    let Is { id, key } = serde_json::from_str(answer).ok()?;
    of_key(&id, &key, site)
}

/// The same of one that is known by its id and its key.
#[must_use]
pub fn of_key(id: &str, key: &str, site: &str) -> Option<Made> {
    id.parse::<Id>().ok()?;
    Some(Made {
        id: id.to_owned(),
        number: super::number_of(key),
        link: format!("{site}/browse/{key}"),
    })
}

/// Jira's requests for one space.
#[derive(Default)]
pub struct Asks {
    places: Places,
    /// The ids of the space, and of the type that new work gets there.
    makes: Option<(String, String)>,
    /// What the account may do there, where Jira said it.
    may: Option<BTreeSet<May>>,
}

impl Asks {
    /// `goes` are all that go to the space as it was read. What the account is known not to have the right to is not asked for: the space's
    /// page says it once, and not each work item.
    #[must_use]
    pub fn of(there: Option<&SourceBoard>, goes: &[Goes], may: Option<BTreeSet<May>>) -> Self {
        let places = there.map(|there| Places::of(there, goes));
        Self {
            places: places.unwrap_or_default(),
            makes: there.and_then(|there| Some((there.id.clone(), there.makes.clone()?.0))),
            may,
        }
    }

    fn may(&self, what: May) -> bool {
        self.may.as_ref().is_none_or(|may| may.contains(&what))
    }
}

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
        let Turns { on, off } = &goes.set.people;
        // It has one person: whoever comes onto it takes the place of whoever had it.
        let has = { goes.set.everybody.iter().flatten().chain(on).next() }.map(|id| json!({"accountId": id}));
        let gives = (self.may(May::Assign) && (has.is_some() || !off.is_empty()))
            .then(|| write("PUT", &goes.card, "", &json!({"fields": {"assignee": has}})))
            .flatten();
        let Turns { on, off } = &goes.set.labels;
        let turns = { on.iter().map(|label| json!({"add": label})) }
            .chain(off.iter().map(|label| json!({"remove": label})));
        let turns: Vec<Value> = turns.collect();
        let tags = (!turns.is_empty())
            .then(|| write("PUT", &goes.card, "", &json!({"update": {"labels": turns}})))
            .flatten();
        // One step is where it stands and how, so both have gone with it or neither.
        let step = goes.set.way.as_ref().and_then(|way| {
            let body = json!({"transition": {"id": way}});
            write("POST", &goes.card, "/transitions", &body)
        });
        let of_step = BTreeSet::from([Field::List, Field::State]);
        let (of_who, of_tags) = (BTreeSet::from([Field::Person]), BTreeSet::from([Field::Tags]));
        let mut all: Vec<Ask> = [(of, says), (of_who, gives), (of_tags, tags), (of_step, step)]
            .into_iter()
            .filter_map(|(of, write)| {
                Some(Ask {
                    of,
                    write: write?,
                    needs: None,
                })
            })
            .collect();
        let needs = all.iter().position(|ask| ask.of.contains(&Field::List));
        let place = self.may(May::Rank).then(|| self.places.puts(goes)).flatten();
        let place = place.map(|beside| Ask {
            of: BTreeSet::from([Field::Place]),
            write: Write {
                method: "PUT",
                path: "/rest/agile/1.0/issue/rank".to_owned(),
                body: beside.to_string(),
            },
            needs,
        });
        all.extend(place);
        all
    }

    fn comment(&self, card: &str, text: &str) -> Option<Write> {
        write("POST", card, "/comment", &json!({"body": tree(text)}))
    }

    /// It is made with no more than what it is: the rest goes to it once it is there ([`crate::source::Takes::made_with`]).
    fn makes(&mut self, card: &NewCard, mark: Option<&str>) -> Option<Write> {
        // Without one nobody could find it again when the answer is lost, and it would be made twice.
        let (mark, (space, of)) = mark.zip(self.makes.as_ref())?;
        let mut fields = json!({
            "project": {"id": space},
            "issuetype": {"id": of},
            "summary": card.title,
        });
        if !card.text.trim().is_empty() {
            fields["description"] = tree(&card.text);
        }
        let body = json!({"fields": fields, "properties": [{"key": MARK, "value": {"mark": mark}}]});
        Some(Write {
            method: "POST",
            path: "/rest/api/3/issue".to_owned(),
            body: body.to_string(),
        })
    }

    fn may_not(&self) -> BTreeSet<Field> {
        let all = [(May::Assign, Field::Person), (May::Rank, Field::Place)];
        let may_not = all.into_iter().filter(|(what, _)| !self.may(*what));
        may_not.map(|(_, field)| field).collect()
    }

    fn became(&mut self, _: &str, _: &str) {}

    fn did_not_move(&mut self, card: &str) {
        self.places.did_not_move(card);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What goes there has the form that it has here, calls nobody, and is known as ours when it comes back.
    #[test]
    fn a_comment_goes_in_its_form() {
        let text =
            "Kim, in a coding session:\n\nThe **gate** is @sam's:\n- see https://quay.example/3\n- or ask";
        let write = Asks::default().comment("10107", text).unwrap();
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
        assert!(Asks::default().comment("10107/../7", text).is_none());
    }

    /// A new issue says what it is and nothing that Jira could refuse it for, and can be found by its mark.
    #[test]
    fn new_work_is_made_with_its_words_and_its_mark() {
        let there = SourceBoard {
            id: "10001".to_owned(),
            makes: Some(("10004".to_owned(), "Task".to_owned())),
            ..SourceBoard::default()
        };
        let card = NewCard {
            title: "Paint the rail".to_owned(),
            text: "Use **blue**.".to_owned(),
            people: vec!["kim-7".to_owned()],
            labels: vec!["quay".to_owned()],
            ..NewCard::default()
        };
        let mut asks = Asks::of(Some(&there), &[], None);
        let write = asks.makes(&card, Some("3f2a")).unwrap();
        assert_eq!((write.method, write.path.as_str()), ("POST", "/rest/api/3/issue"));
        let body: Value = serde_json::from_str(&write.body).unwrap();
        let is = json!({
            "fields": {
                "project": {"id": "10001"},
                "issuetype": {"id": "10004"},
                "summary": "Paint the rail",
                "description": tree("Use **blue**."),
            },
            "properties": [{"key": "brigade", "value": {"mark": "3f2a"}}],
        });
        assert_eq!(body, is);
        assert!(asks.makes(&card, None).is_none());
        assert!(Asks::default().makes(&card, Some("3f2a")).is_none());

        let answer = r#"{"id": "10107", "key": "QUAY-18", "self": "https://quay.example/10107"}"#;
        let is = made(answer, "https://quay.example").unwrap();
        assert_eq!(
            (is.id.as_str(), is.number, is.link.as_str()),
            ("10107", 18, "https://quay.example/browse/QUAY-18")
        );
        assert_eq!(made("{}", "https://quay.example"), None);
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
        let errors = json!({"assignee": "User 'kim-7' cannot be assigned issues.", "labels": "Too many."});
        assert_eq!(of(json!({"errors": errors})), "Too many.");
        assert!(!of(json!({"errorMessages": ["Use password: tide-and-9-gulls first"]})).contains("gulls"));
        assert_eq!(of(json!({"errorMessages": ["a".repeat(900)]})).len(), MOST_SAID);
        assert_eq!(
            [says("<html>"), says(""), of(json!({"errorMessages": [7]}))],
            ["", "", ""]
        );
    }
}
