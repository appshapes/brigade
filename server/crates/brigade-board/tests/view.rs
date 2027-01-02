//! Holds the crate to the examples that the board's app is built against (`server/app/examples`): their change files
//! folded are the examples' answers, member for member.

use std::fs;
use std::path::Path;

use brigade_board::Board;
use brigade_board::time::Instant;
use brigade_board::view::{LIMITS, Search};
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
        let Search { found, more, .. } = board.search(asks["query"].as_str().unwrap(), 50);
        assert_eq!(json!(found), wanted["found"], "{asks}");
        assert!(!more);
    }
}

/// What came from another tool: the board's people, a work item whole, what a search finds of it and what was written there.
#[test]
fn what_came_from_another_tool_is_the_examples() {
    let files = example("files");
    let all = files["files"].as_array().unwrap()[..first()].iter();
    let all = all.chain(files["elsewhere"].as_array().unwrap());
    let all = all.map(|file| (file["path"].as_str().unwrap(), file["text"].as_str().unwrap()));
    let board = Board::of(all.map(|(path, text)| (path, text.as_bytes())));
    let wanted = example("elsewhere");
    for one in wanted.as_array().unwrap() {
        let (asks, wanted) = (&one["asks"], &one["answers"]["result"]);
        let text = |name: &str| asks[name].as_str().unwrap();
        match one["request"].as_str().unwrap() {
            "changes" => {
                assert_eq!(json!(board.frame())["people"], wanted["people"]);
                let item = board.by_number().pop().unwrap();
                assert_eq!(json!([board.row(item, &board.parts())]), wanted["items"]);
            }
            "item" => {
                let item = board.item(text("id")).unwrap();
                assert_eq!(board.whole(item), wanted["item"]);
            }
            "search" => assert_eq!(
                json!(board.search(text("query"), 50).found),
                wanted["found"],
                "{asks}"
            ),
            "written" => {
                let at = |name| Instant::parse(text(name)).unwrap();
                assert_eq!(
                    json!(board.written_rows(at("from"), at("until")).0),
                    wanted["written"]
                );
            }
            other => panic!("{other}"),
        }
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

/// A sentence is of the open work that it names, and of nothing else.
#[test]
fn a_sentence_is_of_the_open_work_that_it_names() {
    let id = |n: usize| format!("00000000000000a{n}");
    let of = |n: usize, list: &str| {
        let set = json!({"number": n, "title": format!("t{n}"), "list": list});
        change(&id(n), 1, n, &json!({"set": set}))
    };
    let mut changes = vec![
        of(1, "doing"),
        of(2, "todo"),
        of(3, "doing"),
        of(4, "doing"),
        of(5, "done"),
    ];
    let mut roadmap = json!({"number": 6, "title": "t6", "list": "doing", "kind": "roadmap"});
    changes.push(change(&id(6), 1, 6, &json!({"set": roadmap.take()})));
    let say = |changes: &[(String, String)], text: &str| {
        let one = (Some(id(9)), "kim".to_owned(), text.to_owned(), None);
        let all = made(changes).sayings(std::iter::once(one));
        (all[0].on.clone(), all[0].first, all[0].many)
    };
    let ids = |all: &[usize]| all.iter().map(|n| id(*n)).collect::<Vec<_>>();
    assert_eq!(say(&changes, "1: it is built"), (ids(&[1]), true, false));
    assert_eq!(
        say(&changes, "QA of 3 and 1, then 3"),
        (ids(&[3, 1]), false, false)
    );
    assert_eq!(
        say(&changes, "Leading 1, 2, 3 and 4"),
        (ids(&[1, 2, 3, 4]), false, true)
    );
    // What is over and what is no work item does not make them many.
    assert_eq!(
        say(&changes, "1: 5 of 6 are built, 2 and 3 are next"),
        (ids(&[1, 2, 3]), true, false)
    );
    // Of two that have one number the older one keeps it.
    let mut twice = changes.clone();
    twice.push(change(
        &id(7),
        1,
        7,
        &json!({"set": {"number": 1, "title": "t7", "list": "doing"}}),
    ));
    assert_eq!(say(&twice, "1: it is built"), (ids(&[1]), true, false));
    for other in [
        "5 is done",
        "",
        "6: the goal",
        "9 of them",
        "nothing",
        "0.1 is out",
    ] {
        assert_eq!(say(&changes, other), (vec![], false, false), "{other}");
    }
    // One of a session that is nobody's is there for the work in progress that it names: no page has the others.
    let nobodys = |text: &str| {
        let one = (None, "kim".to_owned(), text.to_owned(), None);
        made(&changes).sayings(std::iter::once(one)).len()
    };
    let there = [
        "1: it is built",
        "2 and 3",
        "2 is next",
        "5 is done",
        "",
        "nothing",
    ]
    .map(nobodys);
    assert_eq!(there, [1, 1, 0, 0, 0, 0]);

    let since = |changes: &[(String, String)], n: usize| {
        let board = made(changes);
        board
            .whole(board.item(&id(n)).unwrap())
            .get("in_progress_since")
            .cloned()
    };
    assert_eq!(since(&changes, 1), Some(json!("2026-12-01T09:01:00Z")));
    assert_eq!((since(&changes, 2), since(&changes, 6)), (None, None));
    // It went back, and came again; what else was done to it since changes nothing.
    for (n, minute, set) in [
        (2, 20, json!({"list": "todo"})),
        (3, 30, json!({"list": "doing"})),
        (4, 40, json!({"title": "another"})),
    ] {
        changes.push(change(&id(1), n, minute, &json!({"set": set})));
    }
    assert_eq!(since(&changes, 1), Some(json!("2026-12-01T09:30:00Z")));
    changes.push(change(&id(1), 5, 50, &json!({"set": {"state": "later"}})));
    assert_eq!(since(&changes, 1), None);
    // What is put off is open, and what is over is not.
    assert_eq!(say(&changes, "1: on"), (ids(&[1]), true, false));
    changes.push(change(&id(1), 6, 55, &json!({"set": {"state": "dropped"}})));
    assert_eq!(say(&changes, "1: on"), (vec![], false, false));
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
        let found = board.search(query, 50).found;
        found.iter().map(|one| one.id.to_owned()).collect()
    };
    // Two words in two texts of one work item; of two found in a title the last changed is first.
    assert_eq!(ids("Closed street"), ["00000000000000a1", "00000000000000a3"]);
    assert_eq!(ids("street nowhere"), [""; 0]);
    assert_eq!(ids(" \n "), [""; 0]);
    let Search { found, more, .. } = board.search("STRASSE", 50);
    assert!(found.is_empty() && !more);
    let found = board.search("straße", 50).found;
    let [before, word, after] = &found[0].excerpt;
    assert!(
        before.starts_with('…') && before.ends_with("word the "),
        "{before}"
    );
    assert_eq!(word, "Straße");
    assert!(after.starts_with(" is closed and so on "), "{after}");
    let found = board.search("istiklal", 50).found;
    assert!(found.is_empty() || found[0].excerpt[1] == "İstiklal");
    let Search { found, more, .. } = board.search("street", 1);
    assert_eq!((found.len(), more), (1, true));
    // A question is read up to its two hundredth character, in the middle of a word too.
    assert_eq!(
        ids(&format!("{}street and nothing else", "closed ".repeat(28))),
        ["00000000000000a1", "00000000000000a3"]
    );
}

/// The requirement's label, its title, its text and its comments are looked in, and its project's name counts for each.
#[test]
fn a_search_finds_requirements_of_every_project() {
    let file = |kind: &str, id: &str, n: usize, minute: usize, more: Value| {
        let (_, text) = change(id, n, minute, &more);
        (format!("{kind}/{id}/{n:09}-1796115600000-0000000{n}.json"), text)
    };
    let project = |id: &str, name: &str| file("projects", id, 1, 1, json!({"project": {"name": name}}));
    let (lantern, harbour, gone) = ("00000000000000d1", "00000000000000d2", "00000000000000d3");
    let requirement = |id: &str, minute: usize, of: &str, label: &str, title: &str, text: &str| {
        let more = json!({"requirement": {"project": of, "label": label, "title": title, "text": text, "place": "5"}});
        file("requirements", id, 1, minute, more)
    };
    let board = made(&[
        project(lantern, "Lantern"),
        project(harbour, "Harbour"),
        project(gone, "Gone"),
        file("projects", gone, 2, 2, json!({"project": {"dropped": true}})),
        requirement(
            "00000000000000e1",
            3,
            lantern,
            "R17",
            "A note can be printed",
            "On paper, like Harbour does.",
        ),
        requirement(
            "00000000000000e2",
            4,
            harbour,
            "R17",
            "A berth is found at night",
            "",
        ),
        requirement(
            "00000000000000e3",
            5,
            harbour,
            "R2",
            "A receipt can be printed",
            "",
        ),
        requirement("00000000000000e4", 6, gone, "R17", "A letter can be printed", ""),
        requirement(
            "00000000000000e5",
            7,
            "00000000000000df",
            "R17",
            "Of no project that is there",
            "",
        ),
        file(
            "requirements",
            "00000000000000e2",
            2,
            8,
            json!({"comment": "The lamp is broken."}),
        ),
        file(
            "requirements",
            "00000000000000e3",
            2,
            9,
            json!({"mark": {"is": "dropped", "confirmed": true}}),
        ),
        change(
            "00000000000000a1",
            1,
            9,
            &json!({"set": {"number": 1, "title": "Say what R17 is", "list": "todo"}}),
        ),
        change(
            "00000000000000a2",
            1,
            1,
            &json!({"set": {"number": 2, "title": "Printed on both sides", "list": "todo"}}),
        ),
    ]);
    let ids = |query: &str| -> Vec<String> {
        let found = board.search(query, 50).found;
        found.iter().map(|one| one.id[14..].to_owned()).collect()
    };
    // By its label, before what was changed later: in the order of the projects' names, and first where the name is typed too.
    assert_eq!(
        ids("r17"),
        ["e2", "e1", "e4", "a1"],
        "that of a dropped project last"
    );
    assert_eq!(ids("lantern R17"), ["e1"]);
    assert_eq!(ids("R17 harbour"), ["e2", "e1"]);
    assert_eq!(
        ids("harbour R1"),
        ["e2", "e1"],
        "the beginning of a label is in the label"
    );
    // Of two projects that share a word, first the one that has more of what was typed, though its name comes later.
    let shared = made(&[
        project(lantern, "Brigade app"),
        project(harbour, "Brigade server"),
        requirement(
            "00000000000000e1",
            3,
            lantern,
            "R17",
            "Shows what the server said",
            "",
        ),
        requirement("00000000000000e2", 4, harbour, "R17", "Answers in time", ""),
        file(
            "requirements",
            "00000000000000e2",
            2,
            5,
            json!({"requirement": {"label": "P3"}}),
        ),
    ]);
    let found = shared.search("brigade server r17", 50).found;
    let ids_of: Vec<&str> = found.iter().map(|one| one.id).collect();
    assert_eq!(
        ids_of,
        ["00000000000000e2", "00000000000000e1"],
        "and by a label that it had before"
    );
    // Among the work items by one rule.
    assert_eq!(ids("printed"), ["e3", "e4", "e1", "a2"]);
    // One of a dropped project says so.
    let letter = json!(board.search("letter", 50).found);
    assert_eq!(letter[0]["requirement"]["dropped_project"], "Gone");
    assert_eq!(ids("paper"), ["e1"]);
    assert_eq!(ids("lamp"), ["e2"]);
    // The name of a project is nothing that somebody wrote in the requirement.
    assert_eq!(ids("harbour"), ["e1"]);
    let found = board.search("receipt", 50).found;
    assert_eq!(
        json!(found),
        json!([{
            "id": "00000000000000e3", "in": "title", "excerpt": ["A ", "receipt", " can be printed"],
            "requirement": {"project": harbour, "label": "R2", "title": "A receipt can be printed", "reads": "dropped"},
        }])
    );
    // So many of each kind, and said of each whether there are more.
    let one = board.search("printed", 1);
    let ids: Vec<&str> = one.found.iter().map(|one| one.id).collect();
    assert_eq!(ids, ["00000000000000e3", "00000000000000a2"]);
    assert_eq!((one.more, one.more_requirements), (false, true));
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
            0,
            json!({"name": "Kim three", "into": "00000000000000c1"}),
        ),
        person("00000000000000c4", 1, json!({"labels": [{"label": "pat"}]})),
    ]);
    assert_eq!(
        json!(board.frame().people),
        json!([
            {"id": "00000000000000c1", "name": "Kim", "former_ids": ["00000000000000c2", "00000000000000c3"], "came": "2026-12-01T09:00:00Z", "came_as": "00000000000000c3"},
            {"id": "00000000000000c4", "name": "pat", "came": "2026-12-01T09:01:00Z"},
        ])
    );
}

/// An address is not cut down to a name that somebody else goes by or went by. A label of their own changes nothing of it.
#[test]
fn an_address_is_whole_beside_whoever_had_the_short_form() {
    let change = |seq: usize, nth: usize, person: Value| {
        let id = format!("{nth:016x}");
        let text = json!({"v": 1, "item": id, "seq": seq, "at": "2026-12-01T09:00:00Z", "person": person});
        (
            format!("people/{id}/{seq:09}-1796115600000-00000001.json"),
            text.to_string(),
        )
    };
    let person = |nth, one| change(1, nth, one);
    let again = |nth, one| change(2, nth, one);
    let labels = |all: &[&str]| {
        json!(
            all.iter()
                .map(|label| json!({"label": label}))
                .collect::<Vec<_>>()
        )
    };
    let board = made(&[
        person(
            1,
            json!({"name": "samuel", "labels": labels(&["Robin", "samuel"])}),
        ),
        person(
            2,
            json!({"name": "robin@example.org", "labels": labels(&["robin@example.org"])}),
        ),
        person(
            3,
            json!({"name": "Kim Ortiz", "labels": labels(&["kim", "kim@example.com"]), "named": {"label": "kim@example.com"}}),
        ),
        person(
            4,
            json!({"name": "zed", "labels": labels(&["pat@example.com", "zed"])}),
        ),
        person(
            5,
            json!({"name": "Pat P", "labels": labels(&["pat@example.org"]), "named": {"label": "pat@example.org"}}),
        ),
        // What turned out to be somebody has their labels too.
        person(
            6,
            json!({"name": "max", "labels": labels(&["max"]), "into": "0000000000000007"}),
        ),
        person(
            7,
            json!({"name": "max@example.com", "labels": labels(&["max@example.com"])}),
        ),
        person(8, json!({"name": "@home", "labels": labels(&["@home"])})),
        // A name that was given, or invited by, is no label, and somebody was shown by it all the same.
        person(9, json!({"name": "Jo", "labels": labels(&[])})),
        again(9, json!({"name": "jbn", "labels": labels(&["jbn"])})),
        person(
            10,
            json!({"name": "jo@example.com", "labels": labels(&["jo@example.com"])}),
        ),
        // Their own name from before is nobody else's.
        person(11, json!({"name": "Eve", "labels": labels(&[])})),
        again(
            11,
            json!({"name": "eve@example.com", "labels": labels(&["eve@example.com"])}),
        ),
        person(12, json!({"name": "ada", "labels": labels(&["@ada", "ada"])})),
        person(
            13,
            json!({"name": "@ada@example.org", "labels": labels(&["@ada@example.org"])}),
        ),
    ]);
    let frame = board.frame();
    let whole: Vec<&str> = frame
        .people
        .iter()
        .filter(|who| who.whole)
        .map(|who| who.name)
        .collect();
    assert_eq!(
        whole,
        ["robin@example.org", "Pat P", "jo@example.com", "@ada@example.org"]
    );
}

/// When somebody came to the board stays as it was, whatever is said of them after that.
#[test]
fn a_person_came_with_their_first_change() {
    let person = |seq: usize, day: usize, name: &str| {
        let id = "00000000000000c1";
        let at = format!("2026-12-{day:02}T09:00:00Z");
        let text = json!({"v": 1, "item": id, "seq": seq, "at": at, "person": {"name": name}});
        (
            format!("people/{id}/{seq:09}-1796115600000-00000001.json"),
            text.to_string(),
        )
    };
    let board = made(&[person(1, 3, "kim"), person(2, 9, "Kim Ortiz")]);
    assert_eq!(
        json!(board.frame().people),
        json!([{"id": "00000000000000c1", "name": "Kim Ortiz", "came": "2026-12-03T09:00:00Z"}])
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
        assert_eq!(board.search(query, 50).found.len(), 1, "{query}");
    }
    assert!(board.search("winter", 50).found.is_empty());
}

/// What the app's page lists under a requirement and in what changed: a question with what came of it, a decision that its
/// demand follows from and stands elsewhere, and how much was decided on the work for it.
#[test]
fn a_decision_is_a_line_where_it_is_listed() {
    let (project, one, item) = ("00000000000000d1", "00000000000000e1", "00000000000000b1");
    let said = |dir: &str, id: &str, n: usize, more: &Value| {
        let mut change =
            json!({"v": 1, "item": id, "seq": n, "at": format!("2026-12-01T09:{n:02}:00Z"), "by": "kim"});
        let more = more.as_object().unwrap().clone();
        change.as_object_mut().unwrap().extend(more);
        (
            format!("{dir}/{id}/{n:09}-1796115600000-{n:08}.json"),
            change.to_string(),
        )
    };
    let long = format!("Teal,\n{}", "é".repeat(300));
    let on = json!({"question": "Who may book?", "options": [{"text": "Anybody", "chosen": true}, {"text": "Nobody"}], "given_by": "sam", "given": "2026-11-30"});
    let board = made(&[
        said("projects", project, 1, &json!({"project": {"name": "Lantern"}})),
        said(
            "items",
            item,
            2,
            &json!({"set": {"number": 1, "title": "Paint it", "kind": "roadmap", "project": project, "serves": {"add": [one]}}}),
        ),
        said("items", item, 3, &json!({"decision": on})),
        said(
            "requirements",
            one,
            4,
            &json!({"requirement": {"project": project, "label": "R1", "title": "Anybody books"}, "decided": {"in": format!("items/{item}"), "version": "00000003"}}),
        ),
        said(
            "requirements",
            one,
            5,
            &json!({"decision": {"question": "Which colour?", "of": "pat"}}),
        ),
        said(
            "requirements",
            one,
            6,
            &json!({"decision": {"answers": ["00000005"], "answer": long, "given_by": "pat"}}),
        ),
        said("requirements", one, 7, &json!({"comment": "Good."})),
        // One that waits is nothing decided yet, and one that was withdrawn asks again once that is taken back.
        said("items", item, 8, &json!({"decision": {"question": "Which day?"}})),
        said(
            "projects",
            project,
            9,
            &json!({"decision": {"question": "Do we pay?"}}),
        ),
        said(
            "projects",
            project,
            10,
            &json!({"decision": {"withdrawn": "00000009"}}),
        ),
        said(
            "projects",
            project,
            11,
            &json!({"decision": {"taken_back": "00000010"}}),
        ),
    ]);
    let whole = board.whole_project(board.project(project).unwrap());
    let row = &whole["requirements"][0];
    let lines = row["decisions"].as_array().unwrap();
    assert_eq!(lines.len(), 2, "{row}");
    // The question has its answer, on one line and cut.
    assert_eq!(
        (&lines[0]["kind"], &lines[0]["reads"]),
        (&json!("question"), &json!("answered"))
    );
    assert_eq!(
        (&lines[0]["question"], &lines[0]["given_by"]),
        (&json!("Which colour?"), &json!("pat"))
    );
    assert_eq!(lines[0]["at"], "2026-12-01T09:06:00Z");
    let answer = lines[0]["answer"].as_str().unwrap();
    assert!(
        answer.starts_with("Teal, éé") && answer.ends_with("é…"),
        "{answer}"
    );
    assert_eq!(answer.chars().count(), 201);
    assert_eq!(
        lines[1],
        json!({"in": format!("items/{item}"), "version": "00000003", "kind": "decision", "question": "Who may book?", "chosen": ["Anybody"],
            "given_by": "sam", "given": "2026-11-30", "reads": "stands", "at": "2026-12-01T09:03:00Z"})
    );
    assert_eq!(row["decided_in"], json!([{"item": item, "count": 1}]));
    let start = Instant::parse("2026-12-01T00:00:00Z").unwrap();
    let (rows, _) = board.changed_rows(board.project(project).unwrap(), start);
    let rows = json!(rows);
    let of = |what: &str| -> Vec<Value> {
        let all = rows.as_array().unwrap().iter();
        all.filter(|row| row["what"] == what).cloned().collect()
    };
    let (on_project, decided): (Vec<Value>, Vec<Value>) = of("decided")
        .into_iter()
        .partition(|row| row["line"]["in"] == format!("projects/{project}"));
    // An answer has the words of its question.
    assert_eq!(
        (&decided[0]["is"], &decided[0]["line"]["question"]),
        (&json!("answer"), &json!("Which colour?"))
    );
    assert_eq!(
        (&decided[0]["decision"], &decided[0]["requirement"]),
        (&json!("00000006"), &json!(one))
    );
    assert_eq!(
        (&decided[1]["item"]["number"], &decided[1]["line"]),
        (&json!(1), &lines[1])
    );
    let new = &of("demanded")[0];
    assert_eq!(
        (&new["decided"]["version"], &new["line"]),
        (&json!("00000003"), &lines[1])
    );
    assert_eq!(of("commented")[0].get("line"), None);
    let back = on_project.iter().find(|row| row["is"] == "taken_back").unwrap();
    assert_eq!(
        (&back["line"]["took"], &back["line"]["question"]),
        (&json!("withdrawn"), &json!("Do we pay?"))
    );
    assert!(lines.iter().all(|line| line.get("took").is_none()));
}

/// What somebody wrote, or took, in another tool is no news to them here, and is to anybody else.
#[test]
fn a_row_says_what_somebody_did_elsewhere_themselves() {
    let (kim, item) = ("00000000000000c1", "00000000000000a1");
    let person = json!({"v": 1, "item": kim, "seq": 1, "at": "2026-12-01T08:00:00Z",
        "person": {"name": "Kim", "elsewhere": [{"tool": "trello", "id": "k1"}]}});
    let path = format!("people/{kim}/000000001-1796112000000-00000001.json");
    let took = json!({"theirs": {"tool": "trello", "by": "k1"}, "set": {"number": 1, "title": "One", "list": "todo", "assignee": "Kim", "assignee_id": kim}});
    let wrote =
        |by: &str| json!({"theirs": {"tool": "trello", "id": format!("c{by}"), "by": by}, "comment": "Yes."});
    let row = |changes: &[Value]| {
        let mut files = vec![(path.clone(), person.to_string())];
        files.extend((1..).zip(changes).map(|(n, one)| change(item, n, n, one)));
        rows(&made(&files)).remove(0)
    };
    let own = row(&[took.clone(), wrote("m1"), wrote("k1")]);
    assert_eq!(
        (&own["comments"], &own["commented"]),
        (&json!(2), &json!({kim: 1}))
    );
    assert_eq!((&own["answered_by"], &own["given"]), (&json!(kim), &Value::Null));
    let moved =
        json!({"theirs": {"tool": "trello", "by": "m1"}, "set": {"assignee": "Kim", "assignee_id": kim}});
    let free = json!({"set": {"assignee": "", "assignee_id": ""}});
    let theirs = row(&[took, wrote("k1"), wrote("m1"), free, moved]);
    assert_eq!(theirs.get("answered_by"), None);
    assert_eq!(theirs["given"][kim][0]["version"], json!("00000005"));
}

#[test]
fn a_row_says_what_a_person_was_given_by_somebody_else() {
    let (dana, sam) = ("0123456789abcdef", "fedcba9876543210");
    let person = |id: &str, name: &str| {
        let person = json!({"name": name, "labels": [{"label": name}]});
        let text = json!({"v": 1, "item": id, "seq": 1, "at": "2026-12-01T08:00:00Z", "person": person});
        (
            format!("people/{id}/000000001-1796112000000-00000001.json"),
            text.to_string(),
        )
    };
    let people = [person(dana, "dana"), person(sam, "sam")];
    let by = |id: &str, name: &str, mut more: Value| {
        (more["by"], more["by_id"]) = (json!(name), json!(id));
        more
    };
    let to_sam = json!({"assignee": "sam", "assignee_id": sam});
    let on = |words: &str| json!({"member": "sam", "member_id": sam, "for": words});
    let first = by(
        dana,
        "dana",
        json!({"set": {"number": 1, "title": "One", "list": "todo", "assignee": "sam", "assignee_id": sam}}),
    );
    // How each was given: whether it waits, by whom, and at which change.
    let given = |changes: &[Value]| -> Vec<(String, String, u64)> {
        let mut files = people.to_vec();
        let changes = changes.iter().enumerate();
        files.extend(changes.map(|(n, more)| change("00000000000000b1", n + 1, n + 1, more)));
        let board = made(&files);
        let row = &rows(&board)[0];
        let all = row["given"][sam].as_array().cloned().unwrap_or_default();
        assert!(row["given"].get(dana).is_none(), "{row}");
        let told = all.iter().map(|one| {
            let what = if one["waits"] == true { "for:" } else { "" };
            let words = one["for"].as_str().unwrap_or_default();
            let version = u64::from_str_radix(one["version"].as_str().unwrap(), 16).unwrap();
            (
                format!("{what}{words}"),
                one["by_id"].as_str().unwrap_or_default().to_owned(),
                version,
            )
        });
        told.collect()
    };
    let version = |files: usize| {
        let (path, _) = change("00000000000000b1", files, files, &json!({}));
        let name = path.trim_end_matches(".json").rsplit('-').next().unwrap();
        u64::from_str_radix(name, 16).unwrap()
    };
    let one = |what: &str, at: usize| (what.to_owned(), dana.to_owned(), version(at));

    assert_eq!(given(std::slice::from_ref(&first)), [one("", 1)]);
    // Said again it is no news, and neither is what they take themselves.
    let again = by(dana, "dana", json!({"set": to_sam}));
    assert_eq!(given(&[first.clone(), again.clone()]), [one("", 1)]);
    let none = by(dana, "dana", json!({"set": {"assignee": "", "assignee_id": ""}}));
    assert_eq!(given(&[first.clone(), none.clone(), again]), [one("", 3)]);
    let own = by(sam, "sam", json!({"set": to_sam}));
    assert_eq!(given(&[first.clone(), none.clone(), own]), []);
    // A wait is new when it was not there before.
    let asks = by(dana, "dana", json!({"set": {"waits_on": [on("a yes")]}}));
    let more = by(
        dana,
        "dana",
        json!({"set": {"waits_on": [on("a yes"), on("a day")]}}),
    );
    assert_eq!(
        given(&[first.clone(), none.clone(), asks.clone(), more]),
        [one("for:a yes", 3), one("for:a day", 4)]
    );
    let own = by(sam, "sam", json!({"set": {"waits_on": [on("a yes")]}}));
    assert_eq!(given(&[first.clone(), none, own]), []);
    // What is put off or has ended gives nobody anything.
    for state in ["later", "done", "dropped"] {
        let ends = by(dana, "dana", json!({"set": {"state": state}}));
        assert_eq!(given(&[first.clone(), asks.clone(), ends]), [], "{state}");
    }
    // A decision that leaves it waiting gives it, and a list that names the same goes on from there.
    let decided = by(
        dana,
        "dana",
        json!({"decision": {"kind": "record", "question": "Which?", "answer": "This", "given_by": "dana", "given_by_id": dana, "next": [on("a look")]}}),
    );
    let first = by(
        dana,
        "dana",
        json!({"set": {"number": 1, "title": "One", "list": "todo"}}),
    );
    assert_eq!(given(&[first.clone(), decided.clone()]), [one("for:a look", 2)]);
    let said = by(dana, "dana", json!({"set": {"waits_on": [on("a look")]}}));
    let changes = [first.clone(), decided.clone(), said.clone()];
    assert_eq!(given(&changes), [one("for:a look", 2)]);
    // Taken off and asked for again it is new again.
    let off = by(
        dana,
        "dana",
        json!({"set": {"waits_on": [], "over": {"next": ["00000002"]}}}),
    );
    let changes = [first.clone(), decided.clone(), off, said];
    assert_eq!(given(&changes), [one("for:a look", 4)]);
    // Another decision in its place that leaves the same waiting is no news. One that comes after it was taken back is.
    let place = "items/00000000000000b1";
    let mut instead = decided.clone();
    instead["decision"]["replaces"] = json!([{"in": place, "version": "00000002"}]);
    let changes = [first.clone(), decided.clone(), instead];
    assert_eq!(given(&changes), [one("for:a look", 2)]);
    let back = by(
        dana,
        "dana",
        json!({"decision": {"kind": "taken_back", "taken_back": "00000002"}}),
    );
    let changes = [first.clone(), decided.clone(), back.clone()];
    assert_eq!(given(&changes), []);
    let changes = [first.clone(), decided.clone(), back, decided];
    assert_eq!(given(&changes), [one("for:a look", 4)]);
    // Whoever decided it themselves knows of it, though somebody else wrote it down.
    let own = by(
        dana,
        "dana",
        json!({"decision": {"kind": "record", "question": "Which?", "answer": "This", "given_by": "sam", "given_by_id": sam, "next": [on("a look")]}}),
    );
    assert_eq!(given(&[first, own]), []);
}

#[test]
fn what_a_label_of_two_people_was_given_is_new_to_each() {
    let person = |id: &str, name: &str| {
        let labels = json!([{"label": "pat", "shared_from": "2026-11-01T00:00:00Z"}]);
        let person = json!({"name": name, "labels": labels});
        let text = json!({"v": 1, "item": id, "seq": 1, "at": "2026-11-01T08:00:00Z", "person": person});
        (
            format!("people/{id}/000000001-1796112000000-00000001.json"),
            text.to_string(),
        )
    };
    let (one, two) = ("0123456789abcdef", "fedcba9876543210");
    let set = json!({"number": 1, "title": "One", "list": "todo", "assignee": "pat"});
    let mut files = vec![person(one, "Pat One"), person(two, "Pat Two")];
    files.push(change(
        "00000000000000b1",
        1,
        1,
        &json!({"set": set, "by": "kim"}),
    ));
    let board = made(&files);
    let row = &rows(&board)[0];
    assert_eq!(row["assignee_may_be"].as_array().map(Vec::len), Some(2), "{row}");
    for id in [one, two] {
        assert_eq!(row["given"][id].as_array().map(Vec::len), Some(1), "{row}");
    }
}

/// What was said for a release to come is counted apart from what nobody ever said, until that release is out or dropped.
#[test]
fn a_project_counts_what_awaits_a_release() {
    let file = |kind: &str, id: &str, n: usize, minute: usize, more: Value| {
        let (_, text) = change(id, n, minute, &more);
        (format!("{kind}/{id}/{n:09}-1796115600000-0000000{n}.json"), text)
    };
    let (lantern, next, other) = ("00000000000000d1", "00000000000000f1", "00000000000000f2");
    let requirement = |nth: usize| {
        let more = json!({"requirement": {"project": lantern, "label": format!("R{nth}"), "title": "One", "place": "5"}});
        file("requirements", &format!("00000000000000e{nth}"), 1, 2, more)
    };
    let mark = |nth: usize, n: usize, mark: Value| {
        file(
            "requirements",
            &format!("00000000000000e{nth}"),
            n,
            3 + n,
            json!({ "mark": mark }),
        )
    };
    let release = |id: &str, name: &str| {
        file(
            "releases",
            id,
            1,
            1,
            json!({"release": {"project": lantern, "name": name}}),
        )
    };
    let mut changes = vec![
        file("projects", lantern, 1, 1, json!({"project": {"name": "Lantern"}})),
        release(next, "1.0"),
        release(other, "1.1"),
    ];
    changes.extend((1..=7).map(requirement));
    changes.extend([
        mark(1, 2, json!({"is": "holds", "since": {"releases": [next]}})),
        mark(
            2,
            2,
            json!({"is": "in_part", "does": "This.", "does_not": "That.", "since": {"releases": [next, other]}}),
        ),
        // It is not said to hold with it.
        mark(3, 2, json!({"is": "does_not_hold", "since": {"releases": [next]}})),
        // It is said how it is today, and what is to come changes no count.
        mark(4, 2, json!({"is": "does_not_hold", "confirmed": true})),
        mark(4, 3, json!({"is": "holds", "since": {"releases": [next]}})),
        mark(5, 2, json!({"is": "holds", "confirmed": true})),
        mark(5, 3, json!({"is": "does_not_hold", "confirmed": true})),
    ]);
    changes.push(change(
        "00000000000000a1",
        1,
        6,
        &json!({"set": {"number": 1, "title": "Serves R6", "list": "todo", "serves": {"add": ["00000000000000e6"]}}}),
    ));
    changes.push(change(
        "00000000000000a1",
        2,
        7,
        &json!({"set": {"state": "done"}}),
    ));
    changes.push(change(
        "00000000000000a1",
        3,
        9,
        &json!({"comment": "Well done."}),
    ));
    let row = |changes: &[(String, String)]| {
        let row = json!(made(changes).frame().projects[0]);
        ["does_not_hold", "no_longer", "unsaid", "awaits"].map(|count| row[count].as_u64().unwrap_or(0))
    };
    assert_eq!(row(&changes), [2, 1, 5, 2]);
    let board = made(&changes);
    let found = json!(board.search("R1", 50).found);
    assert_eq!(found[0]["requirement"]["awaits"], true, "and a search says so");
    let page = board.whole_project(board.project(lantern).unwrap());
    let work = &page["requirements"][5]["served_by"][0];
    assert_eq!(
        json!([work["done_at"], work["stands"]]),
        json!(["2026-12-01T09:07:00Z", "done"]),
        "the day it was done, and not that of the last comment"
    );
    // One of the two releases is out: what was said for it alone is asked about, and what names both waits still.
    let mut out = changes.clone();
    out.push(file(
        "releases",
        next,
        2,
        8,
        json!({"release": {"published": "2026-12-01"}}),
    ));
    assert_eq!(row(&out), [2, 1, 5, 1]);
    // What names a release that was dropped can be confirmed by nobody.
    let mut dropped = changes.clone();
    dropped.push(file(
        "releases",
        other,
        2,
        8,
        json!({"release": {"dropped": true}}),
    ));
    assert_eq!(row(&dropped), [2, 1, 5, 1]);
}

#[test]
fn what_a_gateway_is_called_by_itself_is_nobodys_label() {
    let id = "00000000000000a1";
    let person = json!({"name": "Slack", "gateway": {"kind": "slack", "name": "Slack"}});
    let of = |id: &str, person: &Value| {
        let file = json!({"v": 1, "item": id, "seq": 1, "at": "2026-01-01T00:00:00Z", "person": person});
        (
            format!("people/{id}/000000001-1767225600000-00000001.json"),
            file.to_string(),
        )
    };
    let read = |files: &[(String, String)]| {
        Board::of({ files.iter() }.map(|(path, file)| (path.as_str(), file.as_bytes())))
    };
    let board = read(&[of(id, &person)]);
    let gateway = board.people.now(id).unwrap();
    assert_eq!(gateway.name, "Slack");
    assert!(!gateway.goes_by("Slack"));
    let called = |board: &Board| -> Vec<String> {
        let found = board.people.called("slack");
        found.iter().map(|who| who.id.clone()).collect()
    };
    assert_eq!(called(&board), [id]);
    // Somebody who has that name is who it means.
    let lee = json!({"name": "Slack", "named": {"label": "lee"}, "labels": [{"label": "lee"}]});
    let board = read(&[of(id, &person), of("00000000000000b2", &lee)]);
    assert_eq!(called(&board), ["00000000000000b2"]);
}

/// A tool that gives its work whole keys and its releases epics (work item 832): the app reads the key wherever it reads the
/// number, and of a release what it is there, and that somebody took it back.
#[test]
fn a_key_stands_with_the_number_and_an_epic_says_that_it_is_one() {
    let file = |kind: &str, id: &str, n: usize, minute: usize, more: Value| {
        let (_, text) = change(id, n, minute, &more);
        (format!("{kind}/{id}/{n:09}-1796115600000-0000000{n}.json"), text)
    };
    let (ferry, epic, work) = ("00000000000000d1", "00000000000000f1", "00000000000000a1");
    let there = json!({"tool": "jira", "id": "10015", "is": "epic", "key": "FERRY-15"});
    let mut changes = vec![
        file("projects", ferry, 1, 1, json!({"project": {"name": "Ferry app"}})),
        file(
            "releases",
            epic,
            1,
            2,
            json!({"release": {"project": ferry, "name": "The winter", "elsewhere": there}}),
        ),
        change(
            work,
            1,
            3,
            &json!({"set": {
                "number": 41, "title": "Tell the crew", "list": "doing", "project": ferry, "releases": {"add": [epic]},
                "elsewhere": {"tool": "jira", "id": "10041", "number": 41, "key": "FERRY-41", "stands": "open",
                    "added": {"lines": [{"name": "Linked", "text": "blocks", "key": "HARBOUR-112"}]}},
            }}),
        ),
    ];
    let board = made(&changes);
    assert_eq!(rows(&board)[0]["key"], "FERRY-41");
    let named = json!(board.frame().projects[0].releases[0]);
    assert_eq!(named["epic"], true);
    let page = board.whole_project(board.project(ferry).unwrap());
    let release = &page["releases"][0];
    assert_eq!(
        json!([release["elsewhere"], release["planned"][0]["key"]]),
        json!([there, "FERRY-41"])
    );
    let found = json!(board.search("harbour-112", 5).found);
    assert_eq!(found[0]["id"], work, "what a line names is found");
    let found = json!(board.search("ferry-41", 5).found);
    assert_eq!(json!([found[0]["id"], found[0]["in"]]), json!([work, "title"]));
    assert_eq!(
        json!(board.search("ferry-4", 5).found),
        json!([]),
        "a part of a key finds nothing"
    );

    changes.push(file(
        "releases",
        epic,
        2,
        4,
        json!({"release": {"published": "2026-12-01", "carried": {work: "00000003"}}}),
    ));
    changes.push(file(
        "releases",
        epic,
        3,
        5,
        json!({"release": {"published": ""}}),
    ));
    let board = made(&changes);
    let changed = json!(board.changed(board.project(ferry).unwrap(), Instant::NONE));
    let said: Vec<&Value> = changed
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["what"])
        .collect();
    assert_eq!(said, ["not_out", "project"]);
    let page = board.whole_project(board.project(ferry).unwrap());
    let release = &page["releases"][0];
    assert_eq!(
        json!([release["had_carried"], release["carried"]]),
        json!([[work], null])
    );
    // Home has it without the page: when, by whom, and what it had carried.
    let row = json!(board.frame())["projects"][0]["releases"][0].clone();
    assert_eq!(row["taken_back"]["had_carried"], json!([work]), "{row}");
    assert_eq!(row["taken_back"]["at"], changed[0]["at"], "{row}");
    // Nothing was said of the work: it did not come back with it.
    assert_eq!(row["taken_back"].get("with_it"), None, "{row}");
    // Work that came back with it did, also where it got another place in its list, until it is changed again.
    let with_it = |changes: &[(String, String)]| {
        json!(made(changes).frame())["projects"][0]["releases"][0]["taken_back"]["with_it"].clone()
    };
    changes.push(change(work, 2, 4, &json!({"set": {"state": "done"}})));
    let placed = json!({"list": "doing", "at": "5000000007"});
    changes.push(change(
        work,
        3,
        5,
        &json!({"set": {"state": "open", "place": placed}}),
    ));
    let board = made(&changes);
    let last = board.item(work).unwrap().history.last().unwrap();
    assert_eq!(last.what, "placed in Doing; reopened");
    assert_eq!(with_it(&changes), json!([work]));
    changes.push(change(work, 4, 6, &json!({"comment": "Not yet."})));
    assert_eq!(with_it(&changes), Value::Null);
}

/// Home has one line for a release that came out in another tool or was taken back, and it stands for the work that the release alone
/// changed in that moment: what somebody did with it later, or beside, is news of its own.
#[test]
fn a_release_stands_for_the_work_that_it_alone_changed() {
    let file = |kind: &str, id: &str, n: usize, minute: usize, more: Value| {
        let (_, text) = change(id, n, minute, &more);
        (format!("{kind}/{id}/{n:09}-1796115600000-0000000{n}.json"), text)
    };
    let (lantern, out) = ("00000000000000d1", "00000000000000f1");
    let id = |nth: usize| format!("00000000000000a{nth}");
    let jira = json!({"tool": "jira"});
    let mut files = vec![
        file("projects", lantern, 1, 1, json!({"project": {"name": "Lantern"}})),
        file(
            "releases",
            out,
            1,
            1,
            json!({"release": {"project": lantern, "name": "1.4"}}),
        ),
    ];
    for nth in 1..=6 {
        let set = json!({"number": nth, "title": "One", "list": "done", "project": lantern, "releases": {"add": [out]}});
        files.push(change(&id(nth), 1, 2, &json!({ "set": set })));
    }
    let by_it = |nth: usize, n: usize, minute: usize, set: Value| {
        let theirs = json!({"tool": "jira", "why": "version"});
        change(
            &id(nth),
            n,
            minute,
            &json!({"by": "", "theirs": theirs, "set": set}),
        )
    };
    // It comes out with four, and the fifth goes on to none; the fourth gets another title in the same moment.
    let carried: serde_json::Map<_, _> = (1..=4).map(|nth| (id(nth), json!("00000002"))).collect();
    let came = json!({"published": "2026-12-01", "carried": carried, "without": [id(5)]});
    let mut is_out = files.clone();
    is_out.extend((1..=3).map(|nth| by_it(nth, 2, 10, json!({"state": "done"}))));
    is_out.push(by_it(4, 2, 10, json!({"state": "done", "title": "Another"})));
    is_out.push(by_it(5, 2, 10, json!({"releases": {"drop": [out]}})));
    // The sixth was dropped before, and was not to go out in it any more.
    is_out.push(by_it(6, 2, 9, json!({"state": "dropped"})));
    is_out.push(by_it(6, 3, 10, json!({"releases": {"drop": [out]}})));
    let of = |files: &[(String, String)], which: &str| {
        json!(made(files).frame())["projects"][0]["releases"][0][which].clone()
    };
    let released = |theirs: &Value| {
        let mut files = is_out.clone();
        files.push(file(
            "releases",
            out,
            2,
            10,
            json!({"by": "", "theirs": theirs, "release": came}),
        ));
        files
    };
    let there = released(&jira);
    let line = of(&there, "came_out");
    assert_eq!((&line["went"], &line["left"]), (&json!(4), &json!(1)), "{line}");
    assert_eq!(
        line["with_it"],
        json!([id(1), id(2), id(3), id(5), id(6)]),
        "{line}"
    );
    // Another day for it, said later, is no other coming out.
    let mut moved = there.clone();
    moved.push(file(
        "releases",
        out,
        3,
        15,
        json!({"by": "", "theirs": jira, "release": {"published": "2026-12-02"}}),
    ));
    assert_eq!(of(&moved, "came_out"), line);
    assert_eq!(of(&there, "taken_back"), Value::Null);
    // One that was out when its space came is no news, and of one that somebody here says is out Home says nothing.
    assert_eq!(
        of(&released(&json!({"tool": "jira", "old": true})), "came_out"),
        Value::Null
    );
    assert_eq!(of(&released(&Value::Null), "came_out"), Value::Null);

    // It is taken back. The second had been opened a minute before, and somebody ends the third again a minute after.
    let mut back = there;
    back.push(by_it(1, 3, 20, json!({"state": "open"})));
    back.push(by_it(2, 3, 19, json!({"state": "open"})));
    back.push(by_it(3, 3, 20, json!({"state": "open"})));
    back.push(change(&id(3), 4, 21, &json!({"set": {"state": "done"}})));
    back.push(by_it(5, 3, 20, json!({"releases": {"add": [out]}})));
    back.push(file(
        "releases",
        out,
        3,
        20,
        json!({"by": "", "theirs": jira, "release": {"published": ""}}),
    ));
    assert_eq!(of(&back, "came_out"), Value::Null);
    assert_eq!(of(&back, "taken_back")["with_it"], json!([id(1), id(5), id(6)]));
    // The version is deleted there after that, and its work is for no release any more: the line stays, and stands for the same.
    back.push(file(
        "releases",
        out,
        4,
        30,
        json!({"by": "", "theirs": jira, "release": {"dropped": true}}),
    ));
    // But not for one that somebody here took out of it, or that went on to another release there.
    let next = "00000000000000f2";
    back.push(file(
        "releases",
        next,
        1,
        25,
        json!({"release": {"project": lantern, "name": "1.5"}}),
    ));
    let takes_out = change(&id(1), 4, 30, &json!({"set": {"releases": {"drop": [out]}}}));
    let goes_on = by_it(1, 4, 30, json!({"releases": {"drop": [out], "add": [next]}}));
    // Nor for one that had left it in Jira before the release was dropped, where nobody is named for that.
    let had_left = by_it(1, 4, 25, json!({"releases": {"drop": [out]}}));
    for one in [takes_out, goes_on, had_left] {
        let mut files = back.clone();
        files.push(one);
        assert_eq!(of(&files, "taken_back")["with_it"], json!([id(5), id(6)]));
    }
    back.extend([1, 5].map(|nth| by_it(nth, 4, 30, json!({"releases": {"drop": [out]}}))));
    assert_eq!(of(&back, "taken_back")["with_it"], json!([id(1), id(5), id(6)]));
    // What somebody writes on one of them is news again.
    back.push(change(&id(1), 5, 40, &json!({"comment": "Is it?"})));
    assert_eq!(of(&back, "taken_back")["with_it"], json!([id(5), id(6)]));

    // Home has room for the last ten, and is told of no more.
    for nth in 10..22 {
        let (_, text) = change(
            &format!("00000000000000{nth}"),
            1,
            30 + nth,
            &json!({"by": "", "theirs": jira, "release": {"project": lantern, "name": format!("2.{nth}"), "published": "2026-12-01"}}),
        );
        back.push((
            format!("releases/00000000000000{nth}/000000001-1796115600000-000000{nth}.json"),
            text,
        ));
    }
    let frame = json!(made(&back).frame());
    let told = { frame["projects"][0]["releases"].as_array().unwrap().iter() }
        .filter(|one| one.get("came_out").or(one.get("taken_back")).is_some());
    let told: Vec<&str> = told.filter_map(|one| one["name"].as_str()).collect();
    assert_eq!(told.len(), 10, "{told:?}");
    assert!(
        !told.contains(&"1.4") && !told.contains(&"2.11") && told.contains(&"2.12"),
        "{told:?}"
    );
}
