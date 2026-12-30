//! What Trello is told to do: the changes of [`crate::back`] as its requests. Every text goes in the body: an address is written down by
//! machines on the way.

use serde_json::{Map, Value, json};

use super::asks::is_id;
use crate::back::{Goes, Set};
use crate::source::Label;

/// One request that changes something there.
#[derive(Clone, PartialEq, Eq)]
pub struct Write {
    pub method: &'static str,
    /// The path, with no word of anybody's in it.
    pub path: String,
    /// JSON.
    pub body: String,
}

/// The change of a card, all of it in one request, so that nobody sees half of it there. None for one that changes nothing, or of a
/// card whose id is none.
#[must_use]
pub fn card(goes: &Goes) -> Option<Write> {
    let Set {
        title,
        text,
        list,
        place,
        people,
        labels,
        archived,
        complete,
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
    set("pos", place.map(|place| json!(place)));
    set("idMembers", people.as_ref().map(|people| json!(people)));
    set("idLabels", labels.as_ref().map(|labels| json!(labels)));
    set("closed", archived.map(|is| json!(is)));
    set("dueComplete", complete.map(|is| json!(is)));
    let ids = { list.iter() }
        .chain(people.iter().flatten())
        .chain(labels.iter().flatten());
    if body.is_empty() || !is_id(&goes.card) || !{ ids }.all(|id| is_id(id)) {
        return None;
    }
    Some(Write {
        method: "PUT",
        path: format!("/1/cards/{}?fields=id", goes.card),
        body: Value::Object(body).to_string(),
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
    use std::collections::BTreeMap;

    use super::*;

    const CARD: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
    const LIST: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";

    fn goes(set: Set) -> Goes {
        Goes {
            card: CARD.to_owned(),
            number: 7,
            set,
            fields: BTreeMap::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_change_is_one_request_with_its_words_in_the_body() {
        let set = Set {
            title: Some("The gate & the quay".to_owned()),
            text: Some(String::new()),
            list: Some(LIST.to_owned()),
            place: Some(65536.5),
            people: Some(Vec::new()),
            archived: Some(true),
            complete: Some(true),
            ..Set::default()
        };
        let write = card(&goes(set)).unwrap();
        assert_eq!(
            (write.method, write.path.as_str()),
            ("PUT", "/1/cards/aaaaaaaaaaaaaaaaaaaaaaaa?fields=id")
        );
        let body: Value = serde_json::from_str(&write.body).unwrap();
        let then = json!({
            "name": "The gate & the quay", "desc": "", "idList": LIST, "pos": 65536.5, "idMembers": [], "closed": true,
            "dueComplete": true,
        });
        assert_eq!(body, then);
        let write = comment(CARD, "Dana:\n\nIt is \"under way\".").unwrap();
        assert!(!write.path.contains("Dana"));
        assert_eq!(write.body, r#"{"text":"Dana:\n\nIt is \"under way\"."}"#);
    }

    #[test]
    fn nothing_goes_with_an_id_that_is_none() {
        assert!(card(&goes(Set::default())).is_none());
        let to = |list: &str| {
            goes(Set {
                list: Some(list.to_owned()),
                ..Set::default()
            })
        };
        assert!(card(&to("../members/me")).is_none());
        assert!(
            card(&Goes {
                card: "x?name=y".to_owned(),
                ..to(LIST)
            })
            .is_none()
        );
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
