//! Holds the acts of the board's app to the commands that do the same: each case is an act, and the change that `brigade
//! work-item`, `roadmap`, `project`, `requirement` or `release` wrote for it, or the reason it was refused with (ADR 0066). `make board-cases` has the
//! commands answer them again (`internal/harness/commands/workitem_acts_test.go`).

use brigade_board::Board;
use brigade_board::act::{Act, Made, Reason, Refusal};
use brigade_board::releases::ReleaseFields;
use brigade_board::time::Instant;
use brigade_board::write::Author;
use serde_json::{Value, json};

fn cases() -> Value {
    let cases = include_str!("../../../../internal/harness/workitem/testdata/acts.json");
    serde_json::from_str(cases).unwrap()
}

fn board(cases: &Value) -> Board {
    let of = |file: &Value, name: &str| file[name].as_str().unwrap().to_owned();
    let files = cases["files"].as_array().unwrap().iter();
    let files: Vec<(String, String)> = files.map(|file| (of(file, "path"), of(file, "text"))).collect();
    Board::of(files.iter().map(|(path, text)| (path.as_str(), text.as_bytes())))
}

fn made(board: &Board, act: &Value) -> Result<Made, Refusal> {
    let act: Act = serde_json::from_value(act.clone()).unwrap_or_else(|error| panic!("{act}: {error}"));
    let mut who = Author {
        member: "Kim Ortiz",
        person: "00000000000000c5",
        session: "",
        at: Instant::parse("2026-09-07T10:00:00.25Z").unwrap(),
        random: &mut |out| out.fill(7),
    };
    act.make(board, &mut who)
}

/// The change without what the clock, the randomness and the writer gave it.
fn told(made: Result<Made, Refusal>) -> Value {
    let file = match made {
        Err(refusal) => return json!({"refused": refusal.reason.word()}),
        Ok(Made { file: None, .. }) => return json!({}),
        Ok(Made { file: Some(file), .. }) => file,
    };
    let mut change: Value = serde_json::from_slice(&file.bytes).unwrap();
    assert_eq!(
        (&change["by"], &change["by_id"]),
        (&json!("Kim Ortiz"), &json!("00000000000000c5"))
    );
    assert_eq!(change.get("session"), None);
    let mut directory = file.path.rsplit_once('/').unwrap().0;
    let members = change.as_object_mut().unwrap();
    if let Some(new) = directory.strip_suffix("/0707070707070707") {
        directory = new;
        members.remove("item");
    }
    for name in ["v", "at", "by", "by_id"] {
        members.remove(name).unwrap();
    }
    json!({"in": directory, "change": change})
}

#[test]
fn every_act_is_the_commands() {
    let cases = cases();
    let board = board(&cases);
    let acts = cases["acts"].as_array().unwrap();
    let differs: Vec<String> = acts
        .iter()
        .filter_map(|case| {
            let told = told(made(&board, &case["act"]));
            let rule = case["rule"].as_str().unwrap();
            (told != case["gives"]).then(|| format!("{rule}\n  Go:   {}\n  Rust: {told}", case["gives"]))
        })
        .collect();
    assert!(differs.is_empty() && acts.len() > 80, "{}", differs.join("\n"));
}

/// What a command cannot be asked, because it reads the board itself.
#[test]
fn what_the_browser_had_read_is_held_against_the_board() {
    let board = board(&cases());
    let edit = |title: Value, description: Value| {
        let mut act = json!({"do": "edit", "id": "00000000000000b1"});
        for (name, text) in [("title", title), ("description", description)] {
            if text != Value::Null {
                act[name] = text;
            }
        }
        made(&board, &act)
    };
    let text = |was: &str, is: &str| json!({"was": was, "is": is});
    let changed = |field| {
        Err(Refusal {
            reason: Reason::TextChanged,
            field,
        })
    };
    let real = "From our own domain.\n\nToday.";
    assert_eq!(edit(text("Send mail", "Send it"), Value::Null), changed("title"));
    assert_eq!(edit(Value::Null, text("", "Now.")), changed("description"));
    // One text that somebody changed keeps the other one from being written too.
    assert_eq!(
        edit(text("Send the mail", "Send it"), text("", "Now.")),
        changed("description")
    );
    // As it was typed, before the board made it what it is.
    assert!(
        edit(
            text(" Send  the mail ", "Send it"),
            text(&format!("\n{real}\r\n"), "Now.")
        )
        .unwrap()
        .file
        .is_some()
    );
    // Somebody else wrote the same.
    assert_eq!(
        edit(text("Send mail", "Send the mail"), Value::Null)
            .unwrap()
            .file,
        None
    );
    let lists = |was: Value| {
        made(
            &board,
            &json!({"do": "lists", "was": was, "lists": ["todo", "done"], "drop": ["doing", "later"]}),
        )
    };
    let was = json!(["later", "todo", "doing", "done"]);
    assert!(lists(was).unwrap().file.is_some());
    for was in [
        json!(["todo", "later", "doing", "done"]),
        json!(["later", "todo", "done"]),
        json!([]),
    ] {
        assert_eq!(
            lists(was),
            Err(Refusal {
                reason: Reason::ListsChanged,
                field: "lists"
            })
        );
    }
}

#[test]
fn what_only_the_app_can_ask() {
    let board = board(&cases());
    let refused = |act: Value| made(&board, &act).unwrap_err().reason;
    let nobody = json!({"person_id": "00000000000000ff"});
    assert_eq!(
        refused(json!({"do": "assign", "id": "00000000000000b1", "to": nobody})),
        Reason::NoSuchPerson
    );
    let goal = json!({"do": "add", "title": "x", "kind": "roadmap", "roadmap": "00000000000000a1"});
    assert_eq!(refused(goal), Reason::IsARoadmapItem);
    let no_lists = json!({"do": "lists", "was": ["later", "todo", "doing", "done"], "lists": []});
    assert_eq!(refused(no_lists), Reason::Empty);
    // A request has room for so many tags that comparing each with each would hold a board for minutes.
    let many: Vec<String> = (0..150_000).map(|n| format!("{n:x}")).collect();
    let tagged = json!({"do": "add", "title": "x", "tags": [many.join(",")]});
    assert_eq!(refused(tagged), Reason::TooMany);
    let under = |id: &str| json!({"do": "add", "title": "x", "roadmap": id});
    assert_eq!(refused(under("00000000000000a3")), Reason::RoadmapItemClosed);
    let made = made(&board, &under("00000000000000a1")).unwrap();
    assert_eq!(made.item.as_deref(), Some("0707070707070707"));
    assert_eq!(told(Ok(made))["change"]["set"]["roadmap"], "00000000000000a1");
    // One id is one work item's: a new one that comes to an id that is there is not made a part of that.
    let theirs = r#"{"v":1,"item":"0707070707070707","at":"2026-09-01T10:00:00Z","by":"Sam","set":{"title":"Another","list":"todo"}}"#;
    let path = "items/0707070707070707/000000001-1788256800000-0000000a.json";
    let taken = Board::of([(path, theirs.as_bytes())]);
    assert_eq!(
        self::made(&taken, &json!({"do": "add", "title": "x"})),
        Err(Refusal {
            reason: Reason::Duplicate,
            field: "act_id"
        })
    );
    // The app sends every wait there is, each as it read it: one on a member stays as it is, whoever goes by that name
    // by now, and a new one names a person by the id.
    let waits = |on: Value| json!({"do": "waits", "id": "00000000000000ba", "on": on});
    let (on, yes) = (
        json!({"item": "00000000000000b4"}),
        json!({"member": "alice@example.com", "member_id": "00000000000000c1", "for": "her yes"}),
    );
    assert_eq!(told(self::made(&board, &waits(json!([on, yes])))), json!({}));
    let bob = json!({"member_id": "00000000000000c2", "for": " a\nword "});
    let set = &told(self::made(&board, &waits(json!([yes, bob]))))["change"]["set"];
    let named = json!({"member": "bob@example.com", "member_id": "00000000000000c2", "for": "a word"});
    assert_eq!(set["waits_on"], json!([yes, named]));
    let wait_refused = |on: Value| self::made(&board, &waits(on)).unwrap_err();
    assert_eq!(
        wait_refused(json!([{"member_id": "00000000000000ff", "for": "x"}])).reason,
        Reason::NoSuchPerson
    );
    assert_eq!(wait_refused(json!([{}])).reason, Reason::Empty);
    let thirteen = vec![json!({"item": "00000000000000b4"}); 13];
    assert_eq!(wait_refused(json!(thirteen)).reason, Reason::TooMany);
    // The app says an end with no word until it asks for one, as the commands did before: it changes nothing over
    // what ended, and opens whatever ended or not.
    let closed = |what: &str, id: &str| {
        let told = told(self::made(&board, &json!({"do": what, "id": id})));
        told["change"]["set"].clone()
    };
    for (id, close, reopen) in [
        ("00000000000000b1", json!({"closed": true}), Value::Null),
        ("00000000000000b3", Value::Null, json!({"closed": false})),
        ("00000000000000b9", Value::Null, json!({"closed": false})),
        ("00000000000000b8", json!({"closed": true}), Value::Null),
    ] {
        assert_eq!(
            (closed("close", id), closed("reopen", id)),
            (close, reopen),
            "{id}"
        );
    }
    // Whom a work item goes to, and what it goes under, is said even when it is nobody and nothing.
    for act in [
        json!({"do": "assign", "id": "00000000000000b1"}),
        json!({"do": "put", "id": "00000000000000b1"}),
        json!({"do": "state", "id": "00000000000000b1", "is": "ended"}),
        json!({"do": "waits", "id": "00000000000000b1"}),
    ] {
        assert!(serde_json::from_value::<Act>(act).is_err());
    }
}

/// Whoever renames says the name they read: another name by now is somebody else's, and the same name is no conflict.
#[test]
fn a_name_is_changed_only_from_the_one_that_was_read() {
    let board = board(&cases());
    let (project, release) = ("00000000000000d1", "0000000000000022");
    let rename = |what: &str, id: &str, was: &str, name: &str| {
        made(&board, &json!({"do": what, "id": id, "was": was, "name": name})).map(|made| made.file.is_some())
    };
    let changed = |field| {
        Err(Refusal {
            reason: Reason::TextChanged,
            field,
        })
    };
    assert_eq!(
        rename("rename-project", project, " Lantern ", "Lantern two"),
        Ok(true)
    );
    assert_eq!(
        rename("rename-project", project, "Torch", "Lantern two"),
        changed("project_name")
    );
    assert_eq!(rename("rename-project", project, "Torch", "Lantern"), Ok(false));
    assert_eq!(rename("rename-release", release, "1.1", "1.1.0"), Ok(true));
    assert_eq!(
        rename("rename-release", release, "1.2", "1.1.0"),
        changed("release_name")
    );
}

/// A release with work that it does not name yet, and one that comes out now.
#[test]
fn a_release_is_said_in_acts_of_one_change() {
    let board = board(&cases());
    let release = "0000000000000021";
    let carried =
        json!({"do": "carried-release", "id": release, "items": ["0000000000000104", "0000000000000105"]});
    let refused = made(&board, &carried).unwrap_err();
    assert_eq!((refused.reason, refused.field), (Reason::NotInRelease, "items"));
    // The command says both at once; here it is named first, and nobody has said yet whether it was carried.
    let named = json!({"do": "releases", "id": "0000000000000105", "add": [release]});
    let named = told(made(&board, &named));
    assert_eq!(named["change"]["set"], json!({"releases": {"add": [release]}}));
    let now = json!({"do": "publish-release", "id": "0000000000000023"});
    let made = made(&board, &now).unwrap();
    assert_eq!(
        (made.release.as_deref(), made.project.as_deref()),
        (Some("0000000000000023"), Some("00000000000000d1"))
    );
    assert_eq!(
        told(Ok(made))["change"]["release"],
        json!({"published": "2026-09-07T10:00:00Z"})
    );
    // One published by a machine whose clock runs ahead does not stand after it.
    let id = "00000000000000ff";
    let path = format!("releases/{id}/000000001-1788861600000-0000ffff.json");
    let ahead = json!({"v": 1, "item": id, "seq": 1, "at": "2026-09-08T10:00:00Z", "release": {"project": "00000000000000d1", "name": "9.0", "published": "2026-09-08T10:00:00Z"}});
    let mut later = board.clone();
    later.put([(path.as_str(), ahead.to_string().as_bytes())]);
    let after = told(self::made(&later, &now));
    assert_eq!(
        after["change"]["release"],
        json!({"published": "2026-09-08T10:00:01Z"})
    );
}

/// What a release says of more work than one change holds is said in changes of its own, and reads as one.
#[test]
fn a_release_of_much_work_takes_more_than_one_change() {
    let board = board(&cases());
    let release = board.release("0000000000000022").unwrap();
    let ids = |from: usize, many: usize| (from..from + many).map(|n| format!("{n:016x}"));
    let set = ReleaseFields {
        published: Some("2026-09-01".to_owned()),
        carried: ids(1, 2500).map(|id| (id, "0000000a".to_owned())).collect(),
        without: ids(5000, 1001).collect(),
        ..ReleaseFields::default()
    };
    let mut last = 0_u8;
    let mut who = Author {
        member: "Kim Ortiz",
        person: "00000000000000c5",
        session: "",
        at: Instant::parse("2026-09-07T10:00:00Z").unwrap(),
        random: &mut |out| {
            last += 1;
            out.fill(last);
        },
    };
    let (files, done) = who.change_release(release, set);
    assert!(done.is_ok());
    let says: Vec<Value> = files
        .iter()
        .map(|file| serde_json::from_slice(&file.bytes).unwrap())
        .collect();
    let of = |name: &str| -> Vec<usize> {
        let many = |one: &Value| match &one["release"][name] {
            Value::Object(all) => all.len(),
            Value::Array(all) => all.len(),
            _ => 0,
        };
        says.iter().map(many).collect()
    };
    assert_eq!(
        (of("carried"), of("without")),
        (vec![1000, 1000, 500], vec![1000, 1, 0])
    );
    let seqs: Vec<&Value> = says.iter().map(|one| &one["seq"]).collect();
    assert_eq!(seqs, [&json!(2), &json!(3), &json!(4)]);
    // The last alone says that it is out, so one that stops half way is sent again.
    let out: Vec<bool> = says
        .iter()
        .map(|one| one["release"].get("published").is_some())
        .collect();
    assert_eq!(out, [false, false, true]);
}
