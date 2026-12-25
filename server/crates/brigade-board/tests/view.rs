//! Holds the crate to the examples that the board's app is built against (`server/app/examples`): their change files
//! folded are the examples' answers, member for member.

use std::fs;
use std::path::Path;

use brigade_board::Board;
use brigade_board::view::LIMITS;
use serde_json::{Value, json};

fn example(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../app/examples/{name}.json"));
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The answers of a file's examples that were done.
fn results(name: &str) -> Vec<(Value, Value)> {
    let of = |one: &Value| (one["asks"].clone(), one["answers"]["result"].clone());
    let all = example(name);
    let done = all.as_array().unwrap().iter();
    done.filter(|one| one["answers"]["ok"] == true).map(of).collect()
}

/// The board after the first `count` files.
fn board(count: usize) -> Board {
    let files = example("files");
    let files: Vec<(&str, &str)> = files["files"].as_array().unwrap()[..count]
        .iter()
        .map(|file| (file["path"].as_str().unwrap(), file["text"].as_str().unwrap()))
        .collect();
    Board::of(files.iter().map(|(path, text)| (*path, text.as_bytes())))
}

fn rows(board: &Board) -> Vec<Value> {
    let parts = board.parts();
    board
        .by_number()
        .iter()
        .map(|item| json!(board.row(item, &parts)))
        .collect()
}

fn first() -> usize {
    usize::try_from(example("files")["board"].as_u64().unwrap()).unwrap()
}

#[test]
fn the_board_is_the_examples() {
    let (_, wanted) = results("board").remove(0);
    let board = board(first());
    assert_eq!(json!(rows(&board)), wanted["items"]);
    assert_eq!(json!(LIMITS), wanted["limits"]);
    let frame = json!(board.frame());
    for (name, part) in frame.as_object().unwrap() {
        assert_eq!(part, &wanted[name], "{name}");
    }
}

#[test]
fn a_work_item_whole_is_the_examples() {
    for (asks, wanted) in results("item") {
        let board = board(first());
        let item = board.item(asks["id"].as_str().unwrap()).unwrap();
        assert_eq!(board.whole(item), wanted["item"]);
    }
}

#[test]
fn a_changed_row_is_the_examples() {
    let after = rows(&board(example("files")["files"].as_array().unwrap().len()));
    let (_, wanted) = results("changes").remove(0);
    let changed = wanted["items"].as_array().unwrap();
    assert!(!changed.is_empty());
    for row in changed {
        assert!(after.contains(row), "{row}");
    }
}

#[test]
fn a_search_is_the_examples() {
    for (asks, wanted) in results("search") {
        let board = board(first());
        let (found, more) = board.search(asks["query"].as_str().unwrap(), 50);
        assert_eq!(json!(found), wanted["found"], "{asks}");
        assert!(!more);
    }
}

/// A change file of the work item `id`.
fn change(id: &str, n: usize, minute: usize, more: &Value) -> (String, String) {
    let mut change =
        json!({"v": 1, "item": id, "seq": n, "at": format!("2026-12-01T09:{minute:02}:00Z"), "by": "kim"});
    change
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let path = format!("items/{id}/{n:09}-1796115600000-0000000{n}.json");
    (path, change.to_string())
}

#[test]
fn a_row_says_who_answered_last_with_their_own_hand() {
    let id = "00000000000000a1";
    let set = json!({"number": 1, "title": "One", "list": "todo"});
    let mut changes = vec![change(id, 1, 1, &json!({"set": set}))];
    let answered = |changes: &[(String, String)]| {
        let board = made(changes);
        rows(&board)[0].get("answered_by").cloned()
    };
    assert_eq!(answered(&changes), None);
    changes.push(change(
        id,
        2,
        2,
        &json!({"by_id": "00000000000000b1", "comment": "Yes."}),
    ));
    assert_eq!(answered(&changes), Some(json!("00000000000000b1")));
    // What a session of theirs wrote is not their own answer.
    changes.push(change(
        id,
        3,
        3,
        &json!({"by_id": "00000000000000b1", "session": "5e55", "comment": "It is done."}),
    ));
    assert_eq!(answered(&changes), None);
}

fn made(changes: &[(String, String)]) -> Board {
    Board::of(
        changes
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_bytes())),
    )
}

#[test]
fn a_search_takes_every_word_in_any_case_and_says_the_line_around_the_first() {
    let item = |id: &str, number: i64, minute: usize, title: &str, text: &str| {
        let set = json!({"number": number, "title": title, "list": "todo", "description": text});
        change(id, 1, minute, &json!({"set": set}))
    };
    let far = format!(
        "{} the\n\n  Straße is\nclosed {}",
        "word ".repeat(30),
        "and so on ".repeat(30)
    );
    let board = made(&[
        item("00000000000000a1", 1, 1, "The street", "nothing"),
        item("00000000000000a2", 2, 2, "Another", &far),
        item("00000000000000a3", 3, 3, "A STREET again", "closed"),
        change(
            "00000000000000a1",
            2,
            4,
            &json!({"comment": "it is closed on İstiklal street"}),
        ),
    ]);
    let ids = |query: &str| -> Vec<String> {
        let (found, _) = board.search(query, 50);
        found.iter().map(|one| one.id.to_owned()).collect()
    };
    // Two words in two texts of one work item; of two found in a title the last changed is first.
    assert_eq!(ids("Closed street"), ["00000000000000a1", "00000000000000a3"]);
    assert_eq!(ids("street nowhere"), [""; 0]);
    assert_eq!(ids(" \n "), [""; 0]);
    let (found, more) = board.search("STRASSE", 50);
    assert!(found.is_empty() && !more);
    let (found, _) = board.search("straße", 50);
    let [before, word, after] = &found[0].excerpt;
    assert!(
        before.starts_with('…') && before.ends_with("word the "),
        "{before}"
    );
    assert_eq!(word, "Straße");
    assert!(after.starts_with(" is closed and so on "), "{after}");
    let (found, _) = board.search("istiklal", 50);
    assert!(found.is_empty() || found[0].excerpt[1] == "İstiklal");
    let (found, more) = board.search("street", 1);
    assert_eq!((found.len(), more), (1, true));
    // A question is read up to its two hundredth character, in the middle of a word too.
    assert_eq!(
        ids(&format!("{}street and nothing else", "closed ".repeat(28))),
        ["00000000000000a1", "00000000000000a3"]
    );
}

/// Somebody who turned out to be another is found by the address that had their id.
#[test]
fn a_person_is_shown_with_the_ids_they_had() {
    let person = |id: &str, minute: usize, more: Value| {
        let text = json!({"v": 1, "item": id, "seq": 1, "at": format!("2026-12-01T09:{minute:02}:00Z"), "person": more});
        (
            format!("people/{id}/000000001-1796115600000-00000001.json"),
            text.to_string(),
        )
    };
    let board = made(&[
        person("00000000000000c1", 1, json!({"name": "Kim"})),
        person(
            "00000000000000c2",
            1,
            json!({"name": "Kim too", "into": "00000000000000c3"}),
        ),
        person(
            "00000000000000c3",
            1,
            json!({"name": "Kim three", "into": "00000000000000c1"}),
        ),
        person("00000000000000c4", 1, json!({"labels": [{"label": "pat"}]})),
    ]);
    assert_eq!(
        json!(board.frame().people),
        json!([
            {"id": "00000000000000c1", "name": "Kim", "former_ids": ["00000000000000c2", "00000000000000c3"]},
            {"id": "00000000000000c4", "name": "pat"},
        ])
    );
}

#[test]
fn a_search_finds_a_question_its_options_and_its_answer() {
    let said = |minute: usize, decision: Value| {
        change("00000000000000a1", minute, minute, &json!({"decision": decision}))
    };
    let set = json!({"set": {"number": 1, "title": "Paint it", "list": "todo"}});
    let board = made(&[
        change("00000000000000a1", 1, 1, &set),
        said(
            2,
            json!({"question": "Which colour?", "options": [{"text": "Teal", "why": "calm"}]}),
        ),
        said(
            3,
            json!({"question": "How soon?", "answer": "By spring.", "given_by": "pat"}),
        ),
    ]);
    for query in ["colour", "teal", "calm", "soon spring", "paint teal spring"] {
        assert_eq!(board.search(query, 50).0.len(), 1, "{query}");
    }
    assert!(board.search("winter", 50).0.is_empty());
}
