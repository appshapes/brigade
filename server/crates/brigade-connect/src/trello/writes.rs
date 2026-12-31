//! What Trello is told to do: the changes of [`crate::back`] as its requests. Every text goes in the body: an address is written down by
//! machines on the way.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::asks::is_id;
use crate::back::{Field, Goes, Set};
use crate::made::{Made, NewCard};
use crate::source::Label;

/// One request that changes something there.
#[derive(Clone, PartialEq, Eq)]
pub struct Write {
    pub method: &'static str,
    /// The path, with no word of anybody's in it.
    pub path: String,
    /// JSON, or empty for what has none.
    pub body: String,
}

/// The change of a card. All that is the card's own is one request, so that nobody sees half of it there. Each who comes onto it or goes off
/// it, and each label, is one of its own: a whole list of them would take off what somebody puts on it at this moment. Each has the fields
/// that it is of. None for what changes nothing, or has an id that is none. `number` is the one of its place ([`super::places::numbers`]).
#[must_use]
pub fn card(goes: &Goes, number: Option<f64>) -> Vec<(BTreeSet<Field>, Write)> {
    let Set {
        title,
        text,
        list,
        place,
        people,
        everybody,
        labels,
        stands,
    } = &goes.set;
    let mut body = Map::new();
    let mut set = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(name.to_owned(), value);
        }
    };
    set("name", title.as_ref().map(|title| json!(title)));
    set("desc", text.as_ref().map(|text| json!(text)));
    set("idList", list.as_ref().map(|list| json!(list)));
    set("pos", number.map(|number| json!(number)));
    set("idMembers", everybody.as_ref().map(|all| json!(all)));
    let switches = stands.map(super::switches);
    set("closed", switches.map(|(is_archived, _)| json!(is_archived)));
    set("dueComplete", switches.map(|(_, is_complete)| json!(is_complete)));
    let turns = [("idMembers", people), ("idLabels", labels)];
    let ids = turns
        .iter()
        .flat_map(|(_, turns)| turns.on.iter().chain(&turns.off));
    let mut ids = ids.chain(everybody.iter().flatten());
    if !is_id(&goes.card) || !ids.all(|id| is_id(id)) || list.as_ref().is_some_and(|list| !is_id(list)) {
        return Vec::new();
    }
    let at = format!("/1/cards/{}", goes.card);
    let mut all = Vec::new();
    if !body.is_empty() {
        let of = [
            (title.is_some(), Field::Title),
            (text.is_some(), Field::Text),
            (list.is_some() || place.is_some(), Field::List),
            (list.is_some() || place.is_some(), Field::Place),
            (everybody.is_some(), Field::Person),
            (stands.is_some(), Field::State),
        ];
        let of = of.into_iter().filter(|(is, _)| *is).map(|(_, field)| field);
        let write = Write {
            method: "PUT",
            path: format!("{at}?fields=id"),
            body: Value::Object(body).to_string(),
        };
        all.push((of.collect(), write));
    }
    for ((kind, turns), field) in turns.into_iter().zip([Field::Person, Field::Tags]) {
        let on = turns.on.iter().map(|id| Write {
            method: "POST",
            path: format!("{at}/{kind}"),
            body: json!({ "value": id }).to_string(),
        });
        let off = turns.off.iter().map(|id| Write {
            method: "DELETE",
            path: format!("{at}/{kind}/{id}"),
            body: String::new(),
        });
        all.extend(on.chain(off).map(|write| (BTreeSet::from([field]), write)));
    }
    all
}

/// Whether Trello would show a card of this title as something else: as a line between cards, or as what a link leads to.
fn is_no_card(title: &str) -> bool {
    let title = title.trim();
    let is_line = !title.is_empty() && title.bytes().all(|byte| byte == b'-');
    let is_link = ["http://", "https://"].iter().any(|scheme| {
        let start = title.get(..scheme.len()).unwrap_or_default();
        start.eq_ignore_ascii_case(scheme) && !title.contains(char::is_whitespace)
    });
    is_line || is_link
}

/// A new card, all of it in one request, so that nobody sees half of it there. None for one that would be no card, or has an id that is none.
#[must_use]
pub fn makes(card: &NewCard, number: f64) -> Option<Write> {
    let NewCard {
        title,
        text,
        list,
        place: _,
        people,
        labels,
    } = card;
    let mut ids = people.iter().chain(labels).chain([list]);
    if is_no_card(title) || !ids.all(|id| is_id(id)) {
        return None;
    }
    let body = json!({
        "name": title, "desc": text, "idList": list, "pos": number, "idMembers": people, "idLabels": labels,
    });
    Some(Write {
        method: "POST",
        path: "/1/cards".to_owned(),
        body: body.to_string(),
    })
}

/// What Trello says of a card that it just made; none where that cannot be read, and then the card is looked for.
#[must_use]
pub fn made(card: &str) -> Option<Made> {
    let of: super::Card = serde_json::from_str(card).ok()?;
    is_id(&of.id).then_some(Made {
        id: of.id,
        number: of.number,
        link: of.link,
    })
}

/// A comment on a card.
#[must_use]
pub fn comment(card: &str, text: &str) -> Option<Write> {
    is_id(card).then(|| Write {
        method: "POST",
        path: format!("/1/cards/{card}/actions/comments?fields=id"),
        body: json!({ "text": text }).to_string(),
    })
}

/// Takes a file off a card.
#[must_use]
pub fn takes_off(card: &str, attachment: &str) -> Option<Write> {
    (is_id(card) && is_id(attachment)).then(|| Write {
        method: "DELETE",
        path: format!("/1/cards/{card}/attachments/{attachment}"),
        body: String::new(),
    })
}

/// The labels of a board with their ids, of the answer that has the board itself; none that cannot be read.
#[must_use]
pub fn labels(board: &str) -> Vec<(String, Label)> {
    let of: super::Board = serde_json::from_str(board).unwrap_or_default();
    let all = of.labels.into_iter().filter(|tag| is_id(&tag.id));
    let label = |tag: super::Tag| {
        let label = Label {
            name: tag.name,
            colour: tag.color,
        };
        (tag.id, label)
    };
    all.map(label).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::back::{InList, Turns};
    use crate::source::Stands;

    const CARD: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
    const LIST: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";

    fn goes(set: Set) -> Goes {
        Goes {
            card: CARD.to_owned(),
            number: 7,
            set,
            fields: BTreeMap::new(),
            tags: BTreeSet::new(),
            off: None,
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_change_has_its_words_in_the_body() {
        let set = Set {
            title: Some("The gate & the quay".to_owned()),
            text: Some(String::new()),
            list: Some(LIST.to_owned()),
            place: Some(InList::First),
            people: Turns {
                on: vec![LIST.to_owned()],
                off: vec![CARD.to_owned()],
            },
            stands: Some(Stands::Done),
            ..Set::default()
        };
        let all = card(&goes(set), Some(65536.5));
        let (of, write) = &all[0];
        let its = [Field::Title, Field::Text, Field::List, Field::Place, Field::State];
        assert_eq!(*of, BTreeSet::from(its));
        assert!({ all[1..].iter() }.all(|(of, _)| *of == BTreeSet::from([Field::Person])));
        assert_eq!(
            (write.method, write.path.as_str()),
            ("PUT", "/1/cards/aaaaaaaaaaaaaaaaaaaaaaaa?fields=id")
        );
        let body: Value = serde_json::from_str(&write.body).unwrap();
        let then = json!({
            "name": "The gate & the quay", "desc": "", "idList": LIST, "pos": 65536.5, "closed": true,
            "dueComplete": true,
        });
        assert_eq!(body, then);
        // Each who comes onto it or goes off it is one more, so that whoever else is on it stays.
        let more: Vec<_> = all[1..]
            .iter()
            .map(|(_, one)| (one.method, one.path.as_str(), one.body.as_str()))
            .collect();
        let at = "/1/cards/aaaaaaaaaaaaaaaaaaaaaaaa/idMembers";
        let on = format!(r#"{{"value":"{LIST}"}}"#);
        assert_eq!(
            more,
            [("POST", at, on.as_str()), ("DELETE", &format!("{at}/{CARD}"), "")]
        );
        let write = comment(CARD, "Dana:\n\nIt is \"under way\".").unwrap();
        assert!(!write.path.contains("Dana"));
        assert_eq!(write.body, r#"{"text":"Dana:\n\nIt is \"under way\"."}"#);
    }

    #[test]
    fn a_card_is_made_in_one_request_with_its_words_in_the_body() {
        let new = NewCard {
            title: "Paint the gate".to_owned(),
            text: "Both sides.".to_owned(),
            list: LIST.to_owned(),
            place: InList::First,
            people: vec![CARD.to_owned()],
            labels: Vec::new(),
        };
        let write = makes(&new, 65536.5).unwrap();
        assert_eq!((write.method, write.path.as_str()), ("POST", "/1/cards"));
        let body: Value = serde_json::from_str(&write.body).unwrap();
        let then = json!({
            "name": "Paint the gate", "desc": "Both sides.", "idList": LIST, "pos": 65536.5, "idMembers": [CARD],
            "idLabels": [],
        });
        assert_eq!(body, then);
        let titled = |title: &str| {
            let new = NewCard {
                title: title.to_owned(),
                ..new.clone()
            };
            makes(&new, 1.0)
        };
        for title in ["---", " ----- ", "https://example.com/a", "HTTP://example.com"] {
            assert!(titled(title).is_none(), "{title}");
        }
        for title in [
            "- the gate",
            "https://example.com is down",
            "Look at https://example.com",
        ] {
            assert!(titled(title).is_some(), "{title}");
        }
        let nowhere = NewCard {
            list: "../x".to_owned(),
            ..new.clone()
        };
        assert!(makes(&nowhere, 1.0).is_none());

        let answer =
            format!(r#"{{"id":"{CARD}","idShort":312,"shortUrl":"https://trello.com/c/a","name":"x"}}"#);
        let of = made(&answer).unwrap();
        assert_eq!(
            (of.id.as_str(), of.number, of.link.as_str()),
            (CARD, 312, "https://trello.com/c/a")
        );
        assert!(made("{}").is_none() && made("no").is_none());
    }

    #[test]
    fn nothing_goes_with_an_id_that_is_none() {
        assert!(card(&goes(Set::default()), None).is_empty());
        let to = |list: &str| {
            goes(Set {
                list: Some(list.to_owned()),
                ..Set::default()
            })
        };
        assert!(card(&to("../members/me"), None).is_empty());
        let nobody = Goes {
            card: "x?name=y".to_owned(),
            ..to(LIST)
        };
        assert!(card(&nobody, None).is_empty());
        assert!(comment("x/../y", "Hello").is_none());
    }

    #[test]
    fn the_labels_of_a_board_have_their_ids() {
        let board = format!(
            r#"{{"id":"{LIST}","labels":[{{"id":"{CARD}","name":"bug","color":"red"}},{{"id":"no","name":"x"}}]}}"#
        );
        let of = labels(&board);
        assert_eq!(of.len(), 1);
        assert_eq!(
            (of[0].0.as_str(), of[0].1.name.as_str(), of[0].1.colour.as_str()),
            (CARD, "bug", "red")
        );
        assert!(labels("[").is_empty());
    }
}
