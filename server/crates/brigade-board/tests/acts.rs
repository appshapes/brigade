//! Holds the acts of the board's app to the commands that do the same: each case is an act, and the change that `brigade
//! work-item`, `roadmap`, `project`, `requirement` or `release` wrote for it, or the reason it was refused with (ADR 0066). `make board-cases` has the
//! commands answer them again (`internal/harness/commands/workitem_acts_test.go`).

use brigade_board::Board;
use brigade_board::act::{Act, MAX_FILES, Made, Reason, Refusal};
use brigade_board::files::{File, FileFields, MAX_FILES_IN_CHANGE};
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

/// Who makes it: a decision is the word of somebody whom the commands can name, by a label.
fn writer(act: &Act) -> (&'static str, &'static str) {
    match act {
        Act::AddDecision(_) | Act::AnswerDecision(_) => ("alice@example.com", "00000000000000c1"),
        _ => ("Kim Ortiz", "00000000000000c5"),
    }
}

fn made(board: &Board, act: &Value) -> Result<Made, Refusal> {
    let act: Act = serde_json::from_value(act.clone()).unwrap_or_else(|error| panic!("{act}: {error}"));
    let (member, person) = writer(&act);
    let mut who = Author {
        member,
        person,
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
    let by = (change["by"].as_str().unwrap(), change["by_id"].as_str().unwrap());
    let writers = [
        ("Kim Ortiz", "00000000000000c5"),
        ("alice@example.com", "00000000000000c1"),
    ];
    assert!(writers.contains(&by), "{by:?}");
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
    // Whom a work item goes to, and what it goes under, is said even when it is nobody and nothing.
    for act in [
        json!({"do": "assign", "id": "00000000000000b1"}),
        json!({"do": "put", "id": "00000000000000b1"}),
        json!({"do": "state", "id": "00000000000000b1", "is": "ended"}),
        json!({"do": "close", "id": "00000000000000b1"}),
        json!({"do": "waits", "id": "00000000000000b1"}),
    ] {
        assert!(serde_json::from_value::<Act>(act).is_err());
    }
}

/// A comment by a person's own hand names the comments for them that stand there and that their page showed them, but for what they wrote to themselves.
#[test]
fn a_comment_answers_what_stands_there_for_its_writer() {
    let (id, kim) = ("00000000000000a1", "00000000000000c5");
    let path = |seq: usize| format!("items/{id}/{seq:09}-1796115600000-0000000{seq}.json");
    let change = |seq: usize, more: Value| {
        let mut all = json!({"v": 1, "item": id, "seq": seq, "at": format!("2026-09-07T09:0{seq}:00Z")});
        all.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        (path(seq), all.to_string())
    };
    let says = |by: &str, text: &str| json!({"by": by, "by_id": by, "comment": text, "for": "Kim Ortiz", "for_id": kim});
    let files = [
        change(1, json!({"set": {"number": 1, "title": "One", "list": "todo"}})),
        change(2, says("00000000000000c1", "For Kim.")),
        change(3, says(kim, "For Kim, by Kim.")),
        change(4, json!({"by_id": "00000000000000c1", "comment": "For nobody."})),
    ];
    let board = Board::of(files.iter().map(|(path, text)| (path.as_str(), text.as_bytes())));
    let answers = |session, showed: Value| {
        let act: Act =
            serde_json::from_value(json!({"do": "comment", "id": id, "text": "Yes.", "answers": showed}))
                .unwrap();
        let mut who = Author {
            member: "Kim Ortiz",
            person: kim,
            session,
            at: Instant::parse("2026-09-07T10:00:00Z").unwrap(),
            random: &mut |out| out.fill(7),
        };
        let file = act.make(&board, &mut who).unwrap().file.unwrap();
        serde_json::from_slice::<Value>(&file.bytes)
            .unwrap()
            .get("answers")
            .cloned()
    };
    let all = json!(["00000002", "00000003", "00000004", "00000009"]);
    assert_eq!(answers("", all.clone()), Some(json!(["00000002"])));
    assert_eq!(answers("worker", all), None);
    // One that came while their page was offline: it had not shown them that one.
    assert_eq!(answers("", json!([])), None);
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

/// The commands ask through a person's gateway (`brigade decision --to`), and the app asks on the board alone.
#[test]
fn a_question_is_asked_answered_and_waited_for() {
    const ITEM: &str = "items/00000000000000b7";
    let cases = cases();
    let files = cases["files"].as_array().unwrap().iter();
    let mut files: Vec<(String, Vec<u8>)> = files
        .map(|file| {
            let of = |name: &str| file[name].as_str().unwrap().to_owned();
            (of("path"), of("text").into_bytes())
        })
        .collect();
    let read = |files: &[(String, Vec<u8>)]| {
        Board::of(
            files
                .iter()
                .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
        )
    };
    let options = json!([{"text": "Paper", "recommended": true}, {"text": "Glass"}]);
    let ask = json!({"do": "add-decision", "in": ITEM, "question": "Which page?", "of": {"person_id": "00000000000000c2"},
        "by": "2026-10-01", "options": options});
    let asked = made(&read(&files), &ask).unwrap();
    assert_eq!(asked.item.as_deref(), Some("00000000000000b7"));
    let version = asked.decision.unwrap();
    let file = asked.file.unwrap();
    assert!(file.path.ends_with(&format!("-{version}.json")));
    files.push((file.path, file.bytes));

    let board = read(&files);
    let open: Vec<Value> = board.frame().asked.iter().map(|one| json!(one)).collect();
    let mine = open.iter().find(|one| one["in"] == ITEM).unwrap();
    assert_eq!(
        (
            &mine["version"],
            &mine["question"],
            &mine["of_id"],
            &mine["needed_by"]
        ),
        (
            &json!(version),
            &json!("Which page?"),
            &json!("00000000000000c2"),
            &json!("2026-10-01")
        )
    );
    // One that has an answer, and one on what was dropped, wait for nobody.
    assert!(open.iter().all(|one| one["version"] != "00000302"));
    let item = board.item("00000000000000b7").unwrap();
    let whole = board.whole(item);
    let waits = whole["waits_on"].as_array().unwrap();
    assert_eq!((waits.len(), &waits[0]["question"]), (1, &json!(version)));
    // The question is what waits for them, and no list of the item's: sent back, it changes nothing.
    let same = json!({"do": "waits", "id": item.id, "on": waits});
    assert_eq!(made(&board, &same).unwrap().file, None);
    assert_eq!(made(&board, &ask).unwrap_err().reason, Reason::AskedAlready);

    let refused = |act: Value| made(&board, &act).unwrap_err();
    let question = |more: Value| {
        let mut act = json!({"do": "add-decision", "in": ITEM, "question": "And then?"});
        act.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        act
    };
    for (more, reason, field) in [
        (json!({"question": " "}), Reason::Empty, "question"),
        (json!({"by": "soon"}), Reason::DayForm, "by"),
        (json!({"next": []}), Reason::AnswerNeeded, "answer"),
        (
            json!({"options": [{"text": "a"}, {"text": "A"}]}),
            Reason::Duplicate,
            "options",
        ),
        (
            json!({"options": vec![json!({"text": "a"}); 9]}),
            Reason::TooManyOptions,
            "options",
        ),
        (
            json!({"of": {"person_id": "00000000000000ff"}}),
            Reason::NoSuchPerson,
            "to",
        ),
        (
            json!({"of": {"person_id": "00000000000000c8"}}),
            Reason::NotHereYet,
            "of",
        ),
        (
            json!({"in": "lists/00000000000000b7"}),
            Reason::NoSuchWorkItem,
            "in",
        ),
    ] {
        assert_eq!(refused(question(more)), Refusal { reason, field });
    }

    let answer = json!({"do": "answer-decision", "in": ITEM, "version": version, "options": [{"text": "glass", "chosen": true}], "next": []});
    let answered = made(&board, &answer).unwrap().file.unwrap();
    files.push((answered.path, answered.bytes));
    let board = read(&files);
    assert!(board.frame().asked.iter().all(|one| one.version != version));
    let whole = board.whole(board.item("00000000000000b7").unwrap());
    assert_eq!(whole.get("waits_on"), None);
}

/// What a file is, the server says: an app that says more than its id and its name is not heard.
#[test]
fn a_file_goes_on_a_work_item_with_a_text_and_is_taken_away_and_put_back() {
    let id = "00000000000000a1";
    let first = json!({"v": 1, "item": id, "seq": 1, "at": "2026-09-07T09:01:00Z", "set": {"number": 1, "title": "One", "list": "todo", "description": "Old."}});
    let mut files = vec![(
        format!("items/{id}/000000001-1796115600000-00000001.json"),
        first.to_string().into_bytes(),
    )];
    let read = |files: &[(String, Vec<u8>)]| {
        Board::of(
            files
                .iter()
                .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
        )
    };
    let print = |digit: &str| format!("sha256:{}", digit.repeat(64));
    let is = |id: &str, digit: &str| FileFields {
        id: id.to_owned(),
        size: 9,
        kind: "text/plain".to_owned(),
        print: print(digit),
        ..FileFields::default()
    };
    let (one, two) = ("00000000000000f1", "00000000000000f2");
    let known = [is(one, "1"), is(two, "2")];
    let mut times = 0;
    let mut does = |files: &mut Vec<(String, Vec<u8>)>, known: &[FileFields], act: Value| {
        let mut act: Act = serde_json::from_value(act).unwrap();
        act.say_files(known);
        times += 1;
        let mut who = Author {
            member: "Kim Ortiz",
            person: "00000000000000c5",
            session: "",
            at: Instant::parse("2026-09-07T10:00:00Z").unwrap(),
            random: &mut |out| out.fill(times),
        };
        let file = act.make(&read(files), &mut who)?.file;
        let is_new = file.is_some();
        files.extend(file.map(|file| (file.path, file.bytes)));
        Ok::<_, Refusal>(is_new)
    };
    let has = |files: &[(String, Vec<u8>)]| {
        let board = read(files);
        let names = |all: &[File]| all.iter().map(|file| file.name.clone()).collect::<Vec<_>>();
        let item = board.item(id).unwrap();
        (names(&item.files), names(&item.files_gone))
    };
    let named = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();

    // With a comment, in one change; and what the app says of its size is nothing.
    let act = json!({"do": "comment", "id": id, "text": "See ![a](file:00000000000000f1)", "files": [{"id": one, "name": "out/a.txt", "size": 1}]});
    assert_eq!(does(&mut files, &known, act), Ok(true));
    let change: Value = serde_json::from_slice(&files[1].1).unwrap();
    assert_eq!(
        change["files"],
        json!([{"id": one, "name": "a.txt", "size": 9, "kind": "text/plain", "print": print("1")}])
    );
    assert_eq!(change["comment"], "See ![a](file:00000000000000f1)");
    // One that is there already is added by nothing, and a description takes its files with it.
    let act = json!({"do": "files", "id": id, "add": [{"id": one, "name": "again"}]});
    assert_eq!(does(&mut files, &known, act), Ok(false));
    let act = json!({"do": "edit", "id": id, "description": {"was": "Old.", "is": "New."}, "files": [{"id": two, "name": "b.txt"}]});
    assert_eq!(does(&mut files, &known, act), Ok(true));
    assert_eq!(has(&files), (named(&["a.txt", "b.txt"]), named(&[])));
    assert_eq!(read(&files).files_named().len(), 2);

    // Taken away, and put back by its id, or by adding it once more while the server has it.
    for (nth, back) in [
        json!({"back": [one]}),
        json!({"add": [{"id": one, "name": "other"}]}),
    ]
    .into_iter()
    .enumerate()
    {
        let act = json!({"do": "files", "id": id, "remove": [one]});
        assert_eq!(does(&mut files, &[], act.clone()), Ok(true));
        assert_eq!(does(&mut files, &[], act), Ok(false));
        assert_eq!(has(&files), (named(&["b.txt"]), named(&["a.txt"])));
        assert!(read(&files).file(one).is_none() && read(&files).file(two).is_some());
        let mut act = back;
        (act["do"], act["id"]) = (json!("files"), json!(id));
        if act["add"].is_array() {
            assert!(does(&mut files, &[], act.clone()).is_err());
        }
        assert_eq!(does(&mut files, &known, act), Ok(true));
        assert_eq!(has(&files), (named(&["a.txt", "b.txt"]), named(&[])), "{nth}");
    }

    // A work item can be made with files on it.
    let act = json!({"do": "add", "title": "Two", "files": [{"id": two, "name": "b.txt"}]});
    assert_eq!(does(&mut files, &known, act), Ok(true));
    assert_eq!(
        read(&files).items().filter(|item| item.files.len() == 1).count(),
        1
    );

    // What is refused.
    let many = |count: usize| {
        (0..count)
            .map(|nth| is(&format!("{nth:016x}"), "3"))
            .collect::<Vec<_>>()
    };
    let add = |all: &[FileFields]| {
        let add: Vec<Value> = all
            .iter()
            .map(|file| json!({"id": file.id, "name": "c"}))
            .collect();
        json!({"do": "files", "id": id, "add": add})
    };
    let token = format!("ghp_{}", "a1B2".repeat(9));
    for (known, act, reason, field) in [
        (many(0), add(&many(1)), Reason::NoSuchFile, "add"),
        (many(21), add(&many(21)), Reason::TooMany, "files_at_once"),
        (
            many(0),
            json!({"do": "files", "id": id, "remove": ["0000000000000001"]}),
            Reason::NoSuchFile,
            "remove",
        ),
        (
            many(0),
            json!({"do": "files", "id": id, "back": ["0000000000000001"]}),
            Reason::NoSuchFile,
            "back",
        ),
        (
            many(1),
            json!({"do": "files", "id": id, "add": [{"id": many(1)[0].id, "name": token}]}),
            Reason::SecretShaped,
            "file_name",
        ),
    ] {
        assert_eq!(does(&mut files, &known, act), Err(Refusal { reason, field }));
    }
    let all = many(MAX_FILES);
    for some in all[..MAX_FILES - 2].chunks(MAX_FILES_IN_CHANGE) {
        assert_eq!(does(&mut files, &all, add(some)), Ok(true));
    }
    let refusal = Refusal {
        reason: Reason::TooMany,
        field: "files",
    };
    assert_eq!(does(&mut files, &all, add(&all[MAX_FILES - 1..])), Err(refusal));
    // Taking one away is never refused for that.
    assert_eq!(
        does(
            &mut files,
            &all,
            json!({"do": "files", "id": id, "remove": [one]})
        ),
        Ok(true)
    );
}

/// What is gone in the tool that a file came from is not named any more, and no act puts it back.
#[test]
fn a_file_that_is_gone_for_good_is_not_put_back() {
    let (id, file) = ("00000000000000a1", "00000000000000f1");
    let print = format!("sha256:{}", "1".repeat(64));
    let theirs = json!({"tool": "jira"});
    let changes = [
        json!({"set": {"number": 1, "title": "One", "list": "todo"}}),
        json!({"theirs": theirs, "files": [{"id": file, "name": "salaries.pdf", "size": 9, "print": print, "there": "20001"}]}),
        json!({"theirs": theirs, "files": [{"id": file, "gone": true, "for_good": true}]}),
    ];
    let files: Vec<(String, Vec<u8>)> = (1..)
        .zip(changes)
        .map(|(seq, mut change)| {
            (change["v"], change["item"], change["seq"]) = (json!(1), json!(id), json!(seq));
            change["at"] = json!("2026-09-07T09:01:00Z");
            let path = format!("items/{id}/{seq:09}-1796115600000-0000000{seq}.json");
            (path, change.to_string().into_bytes())
        })
        .collect();
    let board = Board::of(
        files
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
    );
    let item = board.item(id).unwrap();
    assert!(item.files.is_empty() && item.files_gone[0].for_good);
    assert!(!serde_json::to_string(item).unwrap().contains("salaries"));
    for (act, field) in [
        (json!({"back": [file]}), "back"),
        (json!({"add": [{"id": file, "name": "salaries.pdf"}]}), "add"),
    ] {
        let mut act = act;
        (act["do"], act["id"]) = (json!("files"), json!(id));
        let mut act: Act = serde_json::from_value(act).unwrap();
        act.say_files(&[FileFields {
            id: file.to_owned(),
            print: print.clone(),
            ..FileFields::default()
        }]);
        let mut who = Author {
            member: "Kim Ortiz",
            person: "00000000000000c5",
            session: "",
            at: Instant::parse("2026-09-07T10:00:00Z").unwrap(),
            random: &mut |out| out.fill(1),
        };
        let refusal = Refusal {
            reason: Reason::NoSuchFile,
            field,
        };
        assert_eq!(act.make(&board, &mut who).unwrap_err(), refusal);
    }
}
