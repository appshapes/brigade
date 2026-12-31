//! What the server wrote down of a followed board before an update tells it afterwards, and the other way round, that a card is as it was.
//!
//! The numbers were given by the build of 0.77.0. One that is another here would have every card of every board look changed after the
//! update, and again after going back: such a change needs a word of its own in what is written down, and not another number here.

use std::collections::BTreeSet;

use brigade_board::Board;
use brigade_board::time::Instant;
use brigade_connect::arrive::Here;
use brigade_connect::back::Went;
use brigade_connect::follow::{Awaited, Following, Prints, follow};
use brigade_connect::trello::{Answered, read};
use brigade_connect::{Answers, arrive};
use serde_json::{Value, json};

const LIST: &str = "6b34509b9f3bc1400538d0a1";
const FULL: &str = "6b34509b9f3bc1400538d0a2";

fn card(nth: usize, list: &str, more: &Value) -> Value {
    let mut card = json!({
        "id": format!("6b34512c7bd0d77a891018e{nth}"), "idShort": nth, "name": format!("Quay {nth}"), "desc": "The gate sticks.",
        "closed": false, "dueComplete": false, "due": null, "idList": list, "pos": 65536.5 * nth as f64, "idMembers": [], "idLabels": [],
        "shortUrl": format!("https://trello.com/c/quay{nth}"), "dateLastActivity": "2026-12-29T10:00:00.000Z",
        "badges": {"comments": 0, "attachments": 0}, "attachments": [], "cardRole": null,
    });
    card.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    card
}

#[test]
fn a_card_that_was_written_down_before_is_as_it_was() {
    let list = |id: &str, name: &str, pos: u32| json!({"id": id, "name": name, "closed": false, "pos": pos});
    let board = json!({
        "id": "6b3444be92b17fd20739d7c0", "name": "Ferry app", "closed": false, "shortUrl": "https://trello.com/b/ferry",
        "lists": [list(LIST, "Doing", 1), list(FULL, "Done", 2)], "labels": [], "members": [], "memberships": [], "prefs": {},
    });
    let cards = json!([
        card(1, LIST, &json!({})),
        card(2, LIST, &json!({"dueComplete": true})),
        card(
            3,
            FULL,
            &json!({"dueComplete": true, "due": "2027-01-05T12:00:00.000Z"})
        ),
        card(4, FULL, &json!({"pos": 3.25})),
    ]);
    let (board, cards) = (board.to_string(), cards.to_string());
    let answered = Answered {
        board: &board,
        cards: &[&cards],
        ..Answered::default()
    };
    let source = read(&[answered], "6b3444b7e106e98ad1ae65a9").unwrap();
    let none = Board::default();
    let here = |board| Here {
        board,
        people: &[],
        known: None,
        connection: "00000000000000ee",
        read_at: Instant::parse("2026-12-30T10:00:00Z").unwrap(),
        keeps: true,
    };
    let arrival = arrive(&source, &here(&none), &Answers::default());
    let goes = arrival.shown().goes;
    let came = arrival.board(&none).unwrap();
    let following = Following {
        awaited: &Awaited::default(),
        goes: &goes,
        since: Instant::default(),
        prints: &Prints::new(),
        key: b"a key",
        followed: &BTreeSet::new(),
        went: &Went::default(),
        for_others: &[],
    };
    let changes = follow(&source, &here(&came), &following).unwrap();
    let prints: Prints = { changes.prints.into_iter() }
        .filter_map(|(card, print)| Some((card, print?)))
        .collect();
    let then = json!({
        "6b34512c7bd0d77a891018e1": "a1551a1e2433980c7f83c37fa44ebd6ed1c8365a84ee2abeabf3f5a1eeaf5c2ee68e90e8d69152531b377607d1239bcca2d5b682c10f1af522d27eacb8d2c0c2c89ac6969da6c6cf",
        "6b34512c7bd0d77a891018e2": "f0e6317d423be7abaaeead98baab10c233da78b35f4eba05bae023c884dbd7e7475ddb18d4464d36542c116cdaf5836e91a912ef34f74b7c82b592d4de2e72373339373363383030",
        "6b34512c7bd0d77a891018e3": "1080729720777706918b6470430943596bebc72ec383dfe0a8bc1c7c494056ff824a91e20f1f7fc373167015a4ed53101aa2ba923b3895802d7ac1caec9580cf3033356230343830",
        "6b34512c7bd0d77a891018e4": "8b9ac86393bd0869be79f01cf038636e9718aa439fae1e4fd15c6c40fb06ef811b5f83ca2a2abffd16e522199fac1c56c75eaa71aa69e2a0a4d5900962f741053065303361313430",
    });
    assert_eq!(serde_json::to_value(prints).unwrap(), then);
}
