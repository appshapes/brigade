//! The made-up spaces in `testdata/spaces`, each with what is drawn of it beside it.
//!
//! A directory has what Jira would answer, in the form in which a real one did, and in `settled.json` what the team's owner said.
//! `board.txt` is what comes of it, for a person to read. After a change that is meant,
//! `BRIGADE_WRITE_ANSWERS=1 cargo test -p brigade-connect --test spaces` writes it anew: read what is another than it was.
//!
//! Each thing that has to stay at Jira has a word in it that begins with `MARK`.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use brigade_board::Board;
use brigade_board::time::Instant;
use brigade_connect::arrive::Here;
use brigade_connect::jira::{Answered, JIRA, Out, Part, Settled, Space, Unreadable, read};
use brigade_connect::source::Source;
use brigade_connect::{Answers, Arrival, arrive};
use serde_json::{Value, json};

/// The account that reads the spaces.
const ACCOUNT: &str = "account-brigade";

fn read_at() -> Instant {
    Instant::parse("2027-01-02T09:00:00Z").unwrap()
}

/// What Jira answered of one space.
struct Texts {
    space: String,
    statuses: String,
    versions: Vec<String>,
    issues: Vec<String>,
    /// Beside the id of the issue that they are of.
    comments: Vec<(String, String)>,
    settled: Settled,
}

fn directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/spaces")
}

impl Texts {
    fn of(name: &str) -> Self {
        let text = |file: &str| fs::read_to_string(directory().join(name).join(file)).ok();
        let pages = |kind: &str| {
            (1..)
                .map_while(|nth| text(&format!("{kind}-{nth}.json")))
                .collect()
        };
        let settled: Value =
            text("settled.json").map_or(json!({}), |text| serde_json::from_str(&text).unwrap());
        let dropped = settled["dropped"].as_array().into_iter().flatten();
        let project: Value = serde_json::from_str(&text("space.json").unwrap()).unwrap();
        let first = project["id"].as_str().unwrap().parse::<i64>().unwrap() * 100;
        let comments = (1..50).filter_map(|nth| {
            Some((
                (first + nth).to_string(),
                text(&format!("comments-{nth}-1.json"))?,
            ))
        });
        Self {
            space: text("space.json").unwrap(),
            statuses: text("statuses.json").unwrap(),
            versions: pages("versions"),
            issues: pages("issues"),
            comments: comments.collect(),
            settled: Settled {
                out: None,
                dropped: dropped.map(|id| id.as_str().unwrap().to_owned()).collect(),
            },
        }
    }

    fn read(&self) -> Result<Space, Unreadable> {
        let versions: Vec<&str> = self.versions.iter().map(String::as_str).collect();
        let issues: Vec<&str> = self.issues.iter().map(String::as_str).collect();
        let comments: Vec<(&str, &str)> = { self.comments.iter() }
            .map(|(id, text)| (id.as_str(), text.as_str()))
            .collect();
        let answered = Answered {
            site: "https://quay.example",
            space: &self.space,
            statuses: &self.statuses,
            versions: &versions,
            issues: &issues,
            comments: &comments,
        };
        read(&answered, ACCOUNT, &self.settled, read_at())
    }

    /// The same with something else about the issue of that number.
    fn with(mut self, number: i64, changes: impl Fn(&mut Value)) -> Self {
        for page in &mut self.issues {
            let mut all: Value = serde_json::from_str(page).unwrap();
            for issue in all["issues"].as_array_mut().unwrap() {
                if issue["key"].as_str().unwrap().ends_with(&format!("-{number}")) {
                    changes(&mut issue["fields"]);
                }
            }
            *page = all.to_string();
        }
        self
    }
}

fn arrival(space: &Space) -> (Arrival, Board) {
    let source = Source {
        tool: JIRA,
        boards: vec![space.board.clone()],
    };
    let before = Board::default();
    let here = Here {
        board: &before,
        people: &[],
        known: None,
        connection: "00000000000000ee",
        read_at: read_at(),
        keeps: true,
    };
    let arrival = arrive(&source, &here, &Answers::default());
    let board = arrival.board(&before).unwrap();
    (arrival, board)
}

/// The team's board once the space is on it, with its releases and what stays there.
fn drawn(space: &Space) -> String {
    let (arrival, board) = arrival(space);
    let mut out = String::new();
    let mut say = |text: String| writeln!(out, "{}", text.trim_end()).unwrap();
    say(format!("{} ({})", space.board.name, space.board.link));
    say(format!("The highest key is {}.", space.highest));
    for list in &board.lists.current {
        say(format!("\n== {}", list.name));
        let mut items: Vec<_> = board.items().filter(|item| item.list == list.key).collect();
        items.sort_by_key(|item| item.standing());
        for item in items {
            let from = item.elsewhere.as_ref().unwrap();
            let whole = board.whole(item);
            let beside = &space.beside[&from.id];
            say(format!("\n{} {}", beside.key, item.title));
            let words = |value: &Value| match value {
                Value::Array(all) => all
                    .iter()
                    .map(|one| one.as_str().unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(", "),
                value => value.as_str().unwrap_or_default().to_owned(),
            };
            for name in ["assignee", "tags"] {
                let text = words(&whole[name]);
                if !text.is_empty() {
                    say(format!("    {name}: {text}"));
                }
            }
            let goes_out = space.releases.iter().filter(|one| one.cards.contains(&from.id));
            for release in goes_out {
                say(format!("    release: {}", release.name));
            }
            for (name, text) in [
                ("status", &beside.status),
                ("resolution", &beside.resolution),
                ("due", &beside.due),
                ("priority", &beside.priority),
                ("reported by", &beside.reported_by),
            ] {
                if !text.is_empty() {
                    say(format!("    {name}: {text}"));
                }
            }
            let part_of = beside.part_of.iter().map(|other| ("part of", other));
            let linked = beside.linked.iter().map(|(words, other)| (words.as_str(), other));
            for (words, other) in part_of.chain(linked) {
                let title = other.title.as_deref().unwrap_or("(no title)");
                say(format!("    {words} {} {title}", other.key));
            }
            if !beside.more_versions.is_empty() {
                say(format!(
                    "    in these versions too: {}",
                    beside.more_versions.join(", ")
                ));
            }
            for line in whole["description"].as_str().unwrap_or_default().lines() {
                say(format!("    | {line}"));
            }
            if !beside.is_text_whole {
                say("    | (something of this text stays at Jira)".to_owned());
            }
            for note in whole["comments"].as_array().into_iter().flatten() {
                say(format!("    {}: {}", words(&note["by"]), words(&note["text"])));
            }
        }
    }
    say(format!("\nWhat comes out: {:?}", space.out.unwrap()));
    for release in &space.releases {
        say(format!("- {} [{}] {}", release.name, release.whole, release.day));
        say(format!(
            "    {}",
            release.link.as_deref().unwrap_or("(no page at Jira)")
        ));
        say(format!("    {}", release.text));
    }
    say("\nWhat stays:".to_owned());
    say(format!("{:#?}", space.stays));
    say(format!(
        "It uses {:?}, and {} fields of its own",
        space.uses, space.own_fields
    ));
    for left in &arrival.left {
        say(format!(
            "- {:?} {} {} {:?}",
            left.why, left.count, left.name, left.of
        ));
    }
    out
}

#[test]
fn each_space_is_drawn_as_the_text_beside_it() {
    let is_writing = std::env::var_os("BRIGADE_WRITE_ANSWERS").is_some();
    let mut wrong = String::new();
    for name in ["versions", "epics", "one-hidden"] {
        let said = drawn(&Texts::of(name).read().unwrap());
        let file = directory().join(name).join("board.txt");
        if is_writing {
            fs::write(&file, &said).unwrap();
        } else if fs::read_to_string(&file).unwrap_or_default() != said {
            writeln!(wrong, "{name}: its board.txt has another answer").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Nothing that only some may read, no mail address, nothing that somebody deleted and nothing of another space is in any part of what comes.
#[test]
fn what_has_to_stay_at_jira_is_nowhere_here() {
    let texts = Texts::of("versions");
    let raw = [
        texts.issues.concat(),
        texts.comments.iter().map(|(_, text)| text.as_str()).collect(),
    ]
    .concat();
    let marks: BTreeSet<&str> = raw.split('"').filter(|text| text.starts_with("MARK")).collect();
    assert!(marks.len() > 15, "{marks:?}");
    let space = texts.read().unwrap();
    let (arrival, _) = arrival(&space);
    let files = arrival.files(&Board::default()).unwrap();
    let written: Vec<u8> = files.into_iter().flat_map(|file| file.bytes).collect();
    let said = format!("{space:?} {arrival:?} {}", String::from_utf8(written).unwrap());
    assert!(!said.contains("MARK") && !said.contains("@quay.example"));
    assert!(said.contains("It works on my phone now."));
}

#[test]
fn hidden_issues_are_spoken_of_only_where_there_are_some() {
    // It has finished issues, epics and a part of an issue: Jira counts them all, and none of them is hidden.
    assert_eq!(Texts::of("epics").read().unwrap().stays.hidden, 0);
    assert_eq!(Texts::of("one-hidden").read().unwrap().stays.hidden, 1);
}

#[test]
fn finished_work_is_off_the_lists_after_two_weeks_and_once_it_is_out() {
    let is_shown = |number: i64, since: &str, out: Option<Out>| {
        let mut texts =
            Texts::of("versions").with(number, |fields| fields["statuscategorychangedate"] = json!(since));
        texts.settled.out = out;
        let space = texts.read().unwrap();
        let key = format!("QUAY-{number}");
        let card = space
            .board
            .cards
            .iter()
            .find(|card| space.beside[&card.id].key == key);
        card.unwrap().stands.is_open()
    };
    // It was read on 2027-01-02 at 9:00 UTC. The first has a version that is ahead, the second none, the third one that is out.
    for (number, since, out, shown) in [
        (6, "2026-11-01T10:00:00.000+0100", None, true),
        (6, "2026-11-01T10:00:00.000+0100", Some(Out::Epics), false),
        (7, "2026-12-19T10:00:01.000+0100", None, true),
        (7, "2026-12-19T10:00:00.000+0100", None, false),
        (8, "2026-12-19T10:00:01.000+0100", None, true),
        (8, "2026-12-19T10:00:00.000+0100", None, false),
        (7, "", None, true),
        // Work that is not going to be done is off them at once.
        (11, "2027-01-02T09:59:00.000+0100", None, false),
    ] {
        assert_eq!(is_shown(number, since, out), shown, "{number} {since} {out:?}");
    }
}

#[test]
fn versions_come_out_only_where_one_that_is_ahead_has_open_work() {
    let mut texts = Texts::of("versions");
    assert_eq!(texts.read().unwrap().out, Some(Out::Versions));
    let mut all: Value = serde_json::from_str(&texts.versions[0]).unwrap();
    for version in all["values"].as_array_mut().unwrap() {
        // Work is left in the one that is out and in the one that was put away: neither counts.
        if version["released"] == false && version["archived"] == false {
            version["issuesStatusForFixVersion"] =
                json!({"unmapped": 0, "toDo": 0, "inProgress": 0, "done": 3});
        }
    }
    texts.versions = vec![all.to_string()];
    let space = texts.read().unwrap();
    assert_eq!(space.out, Some(Out::Epics));
    let names: Vec<&str> = space
        .releases
        .iter()
        .map(|release| release.name.as_str())
        .collect();
    assert_eq!(names, ["Boarding without a signal"]);
    texts.settled.out = Some(Out::Versions);
    assert_eq!(texts.read().unwrap().releases.len(), 10);
}

#[test]
fn an_issue_that_was_moved_away_is_not_read() {
    let texts = Texts::of("versions").with(4, |fields| fields["project"]["id"] = json!("10042"));
    let space = texts.read().unwrap();
    assert!(!format!("{space:?}").contains("The boarding pass opens"));
    // Nor is one of a space of which nobody can say what its id is.
    let texts = Texts::of("epics").with(6, |fields| fields["project"] = Value::Null);
    assert!(!format!("{:?}", texts.read().unwrap()).contains("Pay back a cancelled crossing"));
}

#[test]
fn what_cannot_be_read_in_one_issue_stops_no_other() {
    let deep = format!("{}1{}", "[".repeat(5_000), "]".repeat(5_000));
    let mut texts = Texts::of("epics").with(6, |fields| {
        fields["description"] = json!("DEEP");
        fields["customfield_10099"] = json!("DEEP");
    });
    texts.issues[0] = texts.issues[0].replace("\"DEEP\"", &deep);
    let (space, before) = (texts.read().unwrap(), Texts::of("epics").read().unwrap());
    assert_eq!(space.board.cards.len(), before.board.cards.len());
    assert_eq!(space.stays.not_whole, 1);
}

#[test]
fn an_answer_that_is_none_of_jiras_is_named_without_its_words() {
    let part = |change: &dyn Fn(&mut Texts)| {
        let mut texts = Texts::of("versions");
        change(&mut texts);
        texts.read().map(|_| ()).unwrap_err().part
    };
    let not = || "<html>The harbour is closed</html>".to_owned();
    assert_eq!(part(&|texts| texts.space = not()), Part::Space);
    assert_eq!(part(&|texts| texts.statuses = not()), Part::Statuses);
    assert_eq!(part(&|texts| texts.versions[0] = not()), Part::Versions(0));
    assert_eq!(part(&|texts| texts.issues[1] = not()), Part::Issues(1));
    assert_eq!(part(&|texts| texts.comments[0].1 = not()), Part::Comments(0));
}
