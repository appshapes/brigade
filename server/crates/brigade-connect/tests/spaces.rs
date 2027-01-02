//! The made-up spaces in `testdata/spaces`, each with what is drawn of it beside it.
//!
//! A directory has what Jira would answer, in the form in which a real one did, and in `settled.json` what the team's owner said.
//! `board.txt` is what comes of it, for a person to read. After a change that is meant,
//! `BRIGADE_WRITE_ANSWERS=1 cargo test -p brigade-connect --test spaces` writes it anew: read what is another than it was.
//!
//! Each thing that has to stay at Jira has a word in it that begins with `MARK`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use brigade_board::Board;
use brigade_board::item::Item;
use brigade_board::time::Instant;
use brigade_connect::arrive::{Here, Numbered};
use brigade_connect::back::Went;
use brigade_connect::follow::{Awaited, Following, Prints, board_then, follow};
use brigade_connect::jira::differs::differs;
use brigade_connect::jira::{
    Answered, EPIC, JIRA, Kept, Part, ROW, Settled, Unreadable, Wanted, read, wanted,
};
use brigade_connect::past::{Of, archived_here, archived_there, past};
use brigade_connect::source::{
    Behind, Gone, How, Line, NotHere, Other, Piece, ReleasesAre, Row, Source, SourceBoard, SourceCard,
    SourcePerson, SourceRelease, To, Wants, Way, Ways, When,
};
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
    forms: Vec<String>,
    /// The same in Jira's older form.
    named: Vec<(String, String)>,
    settled: Settled,
}

fn directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/spaces")
}

/// Leaves an issue the fields of those names.
fn only(issue: &mut Value, names: &[&str]) {
    let fields = issue["fields"].as_object_mut().unwrap();
    fields.retain(|name, _| names.contains(&name.as_str()));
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
        let beside = |kind: &str| -> Vec<(String, String)> {
            let of = |nth: i64| Some(((first + nth).to_string(), text(&format!("{kind}-{nth}-1.json"))?));
            (1..50).filter_map(of).collect()
        };
        Self {
            space: text("space.json").unwrap(),
            statuses: text("statuses.json").unwrap(),
            versions: pages("versions"),
            issues: pages("issues"),
            comments: beside("comments"),
            named: beside("named"),
            forms: Vec::new(),
            settled: Settled {
                out: None,
                dropped: Some(dropped.map(|id| id.as_str().unwrap().to_owned()).collect()),
                ..Settled::default()
            },
        }
    }

    /// The pages of issues, each issue as `of` leaves it. What is no page of them stays as it is.
    fn pages(&self, of: impl Fn(&mut Value) -> bool) -> Vec<String> {
        let page = |text: &String| {
            let Ok(mut all) = serde_json::from_str::<Value>(text) else {
                return text.clone();
            };
            if let Some(issues) = all["issues"].as_array_mut() {
                issues.retain_mut(&of);
            }
            all.to_string()
        };
        self.issues.iter().map(page).collect()
    }

    /// Reads as the server does: the rows of all, and then of some what is asked for of them.
    fn read(&self) -> Result<SourceBoard, Unreadable> {
        let rows = self.pages(|issue| {
            only(issue, &ROW);
            true
        });
        self.read_with(&rows, |of| {
            self.pages(|issue| {
                let is_in = |ids: &[String]| ids.iter().any(|id| issue["id"] == **id);
                let (is_card, is_epic) = (is_in(&of.cards), is_in(&of.epics));
                if is_epic {
                    only(issue, &EPIC);
                }
                is_card || is_epic
            })
        })
    }

    fn read_with(
        &self,
        rows: &[String],
        issues: impl Fn(&Wanted) -> Vec<String>,
    ) -> Result<SourceBoard, Unreadable> {
        let issues = issues(&self.answers(rows, &[], |answered| wanted(answered, &self.settled, read_at()))?);
        self.answers(rows, &issues, |answered| {
            read(answered, ACCOUNT, &self.settled, read_at())
        })
    }

    /// What `does` makes of the space with those rows and those issues.
    fn answers<T>(&self, rows: &[String], issues: &[String], does: impl FnOnce(&Answered<'_>) -> T) -> T {
        fn texts(of: &[String]) -> Vec<&str> {
            of.iter().map(String::as_str).collect()
        }
        fn beside(of: &[(String, String)]) -> Vec<(&str, &str)> {
            let of = of.iter();
            of.map(|(id, text)| (id.as_str(), text.as_str())).collect()
        }
        does(&Answered {
            site: "https://quay.example",
            space: &self.space,
            statuses: &self.statuses,
            versions: &texts(&self.versions),
            rows: &texts(rows),
            issues: &texts(issues),
            comments: &beside(&self.comments),
            named: &beside(&self.named),
            now: None,
            forms: &texts(&self.forms),
            ..Answered::default()
        })
    }

    /// The rows of the issues of those numbers.
    fn rows(&self, numbers: &[i64]) -> Vec<String> {
        self.pages(|issue| {
            only(issue, &ROW);
            numbers.contains(&number(issue["id"].as_str().unwrap()))
        })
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

fn releases(space: &SourceBoard) -> &[SourceRelease] {
    space.releases.as_deref().unwrap()
}

fn card<'a>(space: &'a SourceBoard, id: &str) -> Option<&'a SourceCard> {
    space.cards.iter().find(|card| card.id == id)
}

fn arrival(space: &SourceBoard) -> (Arrival, Board) {
    arrival_on(&Board::default(), space)
}

fn arrival_on(before: &Board, space: &SourceBoard) -> (Arrival, Board) {
    let source = Source {
        tool: JIRA,
        boards: vec![space.clone()],
    };
    let here = Here {
        board: before,
        people: &[],
        known: None,
        connection: "00000000000000ee",
        read_at: read_at(),
        numbers: Numbered::Kept,
    };
    let arrival = arrive(&source, &here, &Answers::default());
    let board = arrival.board(before).unwrap();
    (arrival, board)
}

/// The team's board once the space is on it, with its releases and what stays there.
fn drawn(space: &SourceBoard) -> String {
    let (arrival, board) = arrival(space);
    let mut out = String::new();
    let mut say = |text: String| writeln!(out, "{}", text.trim_end()).unwrap();
    say(format!("{} ({})", space.name, space.link));
    say(format!("The highest key is {}.", space.highest));
    say(format!("What ends work there: {:?}", space.ends));
    for list in &board.lists.current {
        let there = { space.lists.iter() }.find(|there| there.name == list.name);
        let means = there.and_then(|there| there.means);
        say(format!("\n== {} ({means:?})", list.name));
        let mut items: Vec<_> = board.items().filter(|item| item.list == list.key).collect();
        items.sort_by_key(|item| item.standing());
        for item in items {
            let from = item.elsewhere.as_ref().unwrap();
            let whole = board.whole(item);
            say(format!("\n{} {}", from.key, item.title));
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
            for release in item.releases.iter().map(|id| board.release(id).unwrap()) {
                assert_eq!(release.project, item.project);
                say(format!("    release: {}", release.name));
            }
            if from.list != list.name {
                say(format!("    in {} there", from.list));
            }
            if let Some(added) = &from.added {
                assert!(!added.complete);
                if let Some(due) = added.due {
                    say(format!("    due: {}", serde_json::to_string(&due).unwrap()));
                }
                for line in &added.lines {
                    let all = [line.text.as_str(), line.key.as_str(), line.link.as_str()];
                    let all: Vec<&str> = all.into_iter().filter(|text| !text.is_empty()).collect();
                    say(format!("    {}: {}", line.name, all.join(" ")));
                }
            }
            for line in whole["description"].as_str().unwrap_or_default().lines() {
                say(format!("    | {line}"));
            }
            if card(space, &from.id).unwrap().has_lost {
                say("    | (something of this text stays at Jira)".to_owned());
            }
            for file in &card(space, &from.id).unwrap().attached {
                say(format!("    file: {} by {}", file.name, file.by));
            }
            for note in whole["comments"].as_array().into_iter().flatten() {
                say(format!("    {}: {}", words(&note["by"]), words(&note["text"])));
            }
        }
    }
    say(format!(
        "\nWhat comes out: {:?}{}",
        space.releases_are.unwrap(),
        if space.could_be_versions {
            ", and it could be versions"
        } else {
            ""
        }
    ));
    for project in board.projects() {
        say(format!("In the project {}:", project.name));
        for release in { board.releases().into_iter() }.filter(|one| one.project == project.record.id) {
            let from = release.elsewhere.as_ref().unwrap();
            say(format!("- {} ({} {})", release.name, from.is, from.key));
            for line in release.notes.text.lines() {
                say(format!("    | {line}"));
            }
        }
    }
    for release in releases(space).iter().filter(|one| one.is_out) {
        say(format!("- out: {}", release.name));
    }
    say(format!("- will not come out: {:?}", space.releases_gone));
    say("\nWhat stays:".to_owned());
    for one in space.stays.iter().filter(|one| one.is == Piece::File) {
        say(format!("- the file {} of {}: {:?}", one.id, one.card, one.why));
    }
    for behind in &space.behind {
        say(format!("- {behind:?}"));
    }
    say(format!(
        "- texts that lost something: {}",
        space.cards.iter().filter(|one| one.has_lost).count()
    ));
    say(format!(
        "It uses {:?}, and {} fields of its own",
        space.uses, space.more_fields
    ));
    for left in &arrival.left {
        say(format!(
            "- {:?} {} {} {:?}",
            left.why, left.count, left.name, left.of
        ));
    }
    out
}

/// What the app gets to say what is different here. Its own test reads it (`server/app/test/differs.test.ts`).
fn different(space: &SourceBoard) -> String {
    let (arrival, _) = arrival(space);
    let said = serde_json::json!({ "there": differs(space, &BTreeSet::new()), "boards": arrival.boards, "left": arrival.left });
    format!("{}\n", serde_json::to_string_pretty(&said).unwrap())
}

#[test]
fn each_space_is_drawn_as_the_text_beside_it() {
    let is_writing = std::env::var_os("BRIGADE_WRITE_ANSWERS").is_some();
    let mut wrong = String::new();
    for name in ["versions", "epics", "one-hidden"] {
        let space = Texts::of(name).read().unwrap();
        for (file, said) in [("board.txt", drawn(&space)), ("differs.json", different(&space))] {
            let path = directory().join(name).join(file);
            if is_writing {
                fs::write(&path, &said).unwrap();
            } else if fs::read_to_string(&path).unwrap_or_default() != said {
                writeln!(wrong, "{name}: its {file} has another answer").unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
fn what_has_no_room_or_no_free_name_here_is_said_all_the_same() {
    let mut space = Texts::of("versions").read().unwrap();
    let mut more = releases(&space)[1].clone();
    (more.id, more.name, more.link) = ("10299".to_owned(), "Harbour 9".to_owned(), None);
    space.releases.as_mut().unwrap().push(more);
    let card = space.cards.iter_mut().find(|card| card.key == "QUAY-13").unwrap();
    card.releases.push("10299".to_owned());
    let other = Other {
        id: "1004104".to_owned(),
        key: "QUAY-4".to_owned(),
        link: "https://quay.example/browse/QUAY-4".to_owned(),
        title: None,
    };
    let linked = vec![("relates to".to_owned(), other); 60];
    card.lines = vec![Line::Linked(linked), Line::ReportedBy("account-kim".to_owned())];
    card.ended_as = "Won't do".to_owned();
    let all = card.releases.clone();

    // A space of the same name is here already, with its project and its releases.
    let mut first = space.clone();
    first.id = "10042".to_owned();
    first.cards.clear();
    first.releases.as_mut().unwrap().clear();
    let (_, before) = arrival(&first);

    for (named, says) in [
        (8, None),
        (9, Some(("Version", "also 1.8"))),
        (10, Some(("Versions", "also 1.8 and 2027-02-01"))),
        (11, Some(("Versions", "also 1.8, 2027-02-01 and Harbour 9"))),
    ] {
        let card = space.cards.iter_mut().find(|card| card.key == "QUAY-13").unwrap();
        card.releases = all[..named].to_vec();
        let (_, board) = arrival_on(&before, &space);
        let item = board
            .items()
            .find(|item| item.title == "In very many versions")
            .unwrap();
        assert_eq!(board.project(&item.project).unwrap().name, "Quay app (Jira)");
        assert_eq!(item.releases.len(), 8);
        let lines = &item.elsewhere.as_ref().unwrap().added.as_ref().unwrap().lines;
        let of = |name: &str| lines.iter().filter(|line| line.name == name).count();
        assert_eq!((of("Linked"), of("Reported by"), of("Resolution")), (45, 1, 1));
        let last = lines.last().map(|line| (line.name.as_str(), line.text.as_str()));
        assert_eq!(last.filter(|(name, _)| name.starts_with("Version")), says);
        let releases = board.releases();
        let without_link = releases.iter().find(|one| one.name == "Harbour 9").unwrap();
        assert_eq!(
            without_link.notes.text,
            "Written in Jira: Harbour 9\nPlanned in Jira for January 15, 2027.\n\nBoarding works in the tunnel."
        );
    }
}

/// Once a space is here, the same space says nothing new: neither on the first look, nor on one that has the prints of the look before.
#[test]
fn the_same_space_once_more_writes_nothing() {
    for name in ["versions", "epics", "one-hidden"] {
        let mut space = Texts::of(name).read().unwrap();
        // A comment of the server's own account counts as one that stays there on the arrival alone, with every tool.
        space.notes.retain(|note| !note.is_own);
        let (came, board) = arrival(&space);
        let goes = came
            .lists
            .iter()
            .filter_map(|list| Some((list.id.clone(), list.to.clone()?)));
        let goes: BTreeMap<String, String> = goes.collect();
        let source = Source {
            tool: JIRA,
            boards: vec![space],
        };
        let mut prints = Prints::new();
        for look in 1..=2 {
            let here = Here {
                board: &board,
                people: &[],
                known: None,
                connection: "00000000000000ee",
                read_at: Instant::parse("2027-01-02T09:05:00Z").unwrap(),
                numbers: Numbered::Kept,
            };
            let following = Following {
                goes: &goes,
                since: read_at(),
                prints: &prints,
                key: b"a key",
                followed: &BTreeSet::new(),
                went: &Went::default(),
                awaited: &Awaited::default(),
                for_others: &[],
            };
            let changes = follow(&source, &here, &following).unwrap();
            let files: Vec<_> = { changes.files.iter() }
                .map(|file| format!("{} {}", file.path, String::from_utf8_lossy(&file.bytes)))
                .collect();
            assert!(files.is_empty(), "{name}, look {look}: {files:#?}");
            let of_them = changes
                .prints
                .into_iter()
                .filter_map(|(card, print)| Some((card, print?)));
            prints.extend(of_them);
            assert!(!prints.is_empty());
        }
    }
}

/// Nothing that only some may read, no mail address, nothing that somebody deleted and nothing of another space is in any part of what comes.
#[test]
fn what_has_to_stay_at_jira_is_nowhere_here() {
    let texts = Texts::of("versions");
    let raw = [
        texts.issues.concat(),
        texts.comments.iter().map(|(_, text)| text.as_str()).collect(),
        texts.named.iter().map(|(_, text)| text.as_str()).collect(),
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
fn a_card_says_what_is_known_of_it_and_a_person_has_their_page() {
    let space = Texts::of("versions").read().unwrap();
    for one in space.people.iter().chain(&space.former) {
        assert_eq!(one.link, format!("https://quay.example/jira/people/{}", one.id));
    }
    for card in &space.cards {
        assert_eq!(card.link, format!("https://quay.example/browse/{}", card.key));
        // Nobody asked Jira where it can go, and its place is in the rank alone.
        assert_eq!((&card.ways, card.order), (&Ways::Unknown, 0), "{}", card.key);
    }
    let in_a_list = |two: &&[SourceCard]| two[0].list == two[1].list && !two[1].rank.is_empty();
    let mut ranks = space.cards.windows(2).filter(in_a_list).peekable();
    assert!(ranks.peek().is_some());
    assert!(ranks.all(|two| two[0].rank <= two[1].rank));
}

/// What a program made comes all the same, and says who made it.
#[test]
fn a_program_and_somebody_without_a_name_do_not_come_along() {
    let space = Texts::of("versions").read().unwrap();
    let ids = |of: &[SourcePerson]| -> BTreeSet<String> { of.iter().map(|one| one.id.clone()).collect() };
    let named =
        |all: &[&str]| -> BTreeSet<String> { all.iter().map(|one| format!("account-{one}")).collect() };
    assert_eq!(ids(&space.people), named(&["kim", "mira", "mira-2"]));
    assert_eq!(ids(&space.former), named(&["invited", "program", "tomas"]));
    let (arrival, _) = arrival(&space);
    let of_program = arrival.cards.iter().find(|card| card.number == 5).unwrap();
    assert_eq!(of_program.by, "Tide bot, on Jira");
}

#[test]
fn hidden_issues_are_spoken_of_only_where_there_are_some() {
    // It has finished issues, epics and a part of an issue: Jira counts them all, and none of them is hidden.
    let hidden = |name: &str| {
        let behind = Texts::of(name).read().unwrap().behind;
        { behind.into_iter() }.find(|one| matches!(one, Behind::Hidden(_)))
    };
    assert_eq!(hidden("epics"), None);
    assert_eq!(hidden("one-hidden"), Some(Behind::Hidden(1)));
}

#[test]
fn finished_work_is_off_the_lists_after_two_weeks_and_once_it_is_out() {
    let is_shown = |number: i64, since: &str, out: Option<ReleasesAre>| {
        let mut texts =
            Texts::of("versions").with(number, |fields| fields["statuscategorychangedate"] = json!(since));
        texts.settled.out = out;
        let space = texts.read().unwrap();
        let key = format!("QUAY-{number}");
        space.cards.iter().any(|card| card.key == key)
    };
    // It was read on 2027-01-02 at 9:00 UTC. The first has a version that is ahead, the second none, the third one that is out.
    for (number, since, out, shown) in [
        (6, "2026-11-01T10:00:00.000+0100", None, true),
        (6, "2026-11-01T10:00:00.000+0100", Some(ReleasesAre::Epics), false),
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

/// What was finished there by then comes when the owner says so: each as it ended, on the day when it did, and into no release that is out.
#[test]
fn what_was_finished_before_the_space_came_comes_later_as_ended_work() {
    let since = json!("2026-12-15T10:00:00.000+0100");
    let mut texts =
        Texts::of("versions").with(10, |fields| fields["statuscategorychangedate"] = since.clone());
    let (comes, here) = arrival(&texts.read().unwrap());
    texts.settled.past = Some(BTreeSet::new());
    let listed = texts.read().unwrap();
    assert!({ listed.cards.iter() }.all(|card| card.is_in_part && card.title.is_empty()));
    let finished = archived_there(&listed, JIRA, &here);
    assert_eq!(finished, ["1004111", "1004110", "1004108"], "the latest first");

    texts.settled.past = Some(finished.into_iter().collect());
    let source = Source {
        tool: JIRA,
        boards: vec![texts.read().unwrap()],
    };
    let before = Here {
        board: &here,
        people: &[],
        known: None,
        connection: "00000000000000ee",
        read_at: read_at(),
        numbers: Numbered::Kept,
    };
    let files = past(&source, &before, &comes.shown().goes, read_at()).unwrap();
    let then = board_then(&here, &files);
    let of = Of {
        tool: JIRA,
        board: &source.boards[0].id,
        since: read_at(),
    };
    assert_eq!(archived_here(&then, of), 3);
    let ended = |key: &str| {
        let mut all = then.items();
        let is = |item: &&Item| item.elsewhere.as_ref().is_some_and(|from| from.key == key);
        let item = all.find(is).unwrap();
        assert!(!item.title.is_empty() && item.releases.is_empty());
        (item.state.clone(), item.said.state_at.unwrap().rfc3339())
    };
    let was = ("done".to_owned(), "2026-12-15T09:00:00Z".to_owned());
    assert_eq!(ended("QUAY-10"), was);
    assert_eq!(
        (ended("QUAY-8").0, ended("QUAY-11").0),
        ("done".to_owned(), "dropped".to_owned())
    );
    assert!(archived_there(&source.boards[0], JIRA, &then).is_empty());
}

#[test]
fn versions_come_out_only_where_one_that_is_ahead_has_open_work() {
    let mut texts = Texts::of("versions");
    let space = texts.read().unwrap();
    assert_eq!(space.releases_are, Some(ReleasesAre::Versions));
    assert!(!space.could_be_versions);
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
    assert_eq!(space.releases_are, Some(ReleasesAre::Epics));
    assert!(!space.could_be_versions);
    let ahead = |space: &SourceBoard| -> Vec<String> {
        let ahead = releases(space).iter().filter(|one| !one.is_out);
        ahead.map(|one| one.name.clone()).collect()
    };
    assert_eq!(ahead(&space), ["Boarding, without a signal"]);
    texts.settled.out = Some(ReleasesAre::Versions);
    assert_eq!(ahead(&texts.read().unwrap()).len(), 10);
    // Where its owner said epics, the page can offer the other.
    let mut texts = Texts::of("versions");
    texts.settled.out = Some(ReleasesAre::Epics);
    assert!(texts.read().unwrap().could_be_versions);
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
    assert_eq!(space.cards.len(), before.cards.len());
    assert_eq!(space.cards.iter().filter(|one| one.has_lost).count(), 1);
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
    assert_eq!(part(&|texts| texts.issues[1] = not()), Part::Rows(1));
    let texts = Texts::of("versions");
    let unread = texts.read_with(&texts.issues, |_| vec![texts.issues[0].clone(), not()]);
    assert_eq!(unread.unwrap_err().part, Part::Issues(1));
    assert_eq!(part(&|texts| texts.comments[0].1 = not()), Part::Comments(0));
}

#[test]
fn statuses_of_one_name_end_work_alike() {
    let mut texts = Texts::of("epics");
    let mut all: Value = serde_json::from_str(&texts.statuses).unwrap();
    let ends = |id: &str, name: &str| json!({"id": id, "name": name, "statusCategory": {"key": "done"}});
    // A team that manages its space itself can have a status for each type.
    for (nth, of_type) in all.as_array_mut().unwrap().iter_mut().take(2).enumerate() {
        let statuses = of_type["statuses"].as_array_mut().unwrap();
        statuses.push(ends(&format!("2000{nth}"), "Rejected"));
    }
    texts.statuses = all.to_string();
    texts.settled.dropped = Some(BTreeSet::from(["20001".to_owned()]));
    // The epic that is finished, too: what is not going to be done does not come out.
    let space = texts
        .with(10, |fields| fields["status"] = ends("20000", "rejected"))
        .with(4, |fields| fields["status"] = ends("20000", "rejected"))
        .read()
        .unwrap();
    assert_eq!(space.releases_gone, ["1005104"]);
    assert!(!releases(&space).iter().any(|one| one.id == "1005104"));
    let said: Vec<_> = { space.ends.iter() }
        .map(|end| (end.name.as_str(), end.is_dropped))
        .collect();
    assert_eq!(said, [("Done", false), ("Rejected", true)]);
    assert!(!space.cards.iter().any(|card| card.key == "PIER-10"));
}

/// Until the owner says it, what ends work that is not going to be done is known by its name. Jira has only one word for both.
#[test]
fn what_is_dropped_is_proposed_by_the_name_of_its_status() {
    let mut texts = Texts::of("versions");
    let said = texts.read().unwrap();
    texts.settled.dropped = None;
    assert_eq!(texts.read().unwrap(), said);
    texts.settled.dropped = Some(BTreeSet::new());
    let ends = texts.read().unwrap().ends;
    assert!(ends.len() == 2 && ends.iter().all(|end| !end.is_dropped));
}

/// A type can have a status of its own under a name that another has. Whoever chose the one is told of both as one.
#[test]
fn a_status_is_told_with_each_id_that_its_name_has() {
    let mut texts = Texts::of("versions");
    let also = |texts: &Texts| {
        let ends = texts.read().unwrap().ends.into_iter();
        ends.map(|end| (end.id, end.also)).collect::<Vec<_>>()
    };
    let one = |id: &str, also: &[&str]| (id.to_owned(), also.iter().map(|id| (*id).to_owned()).collect());
    assert_eq!(also(&texts), [one("10104", &[]), one("10105", &[])]);
    let mut types: Vec<Value> = serde_json::from_str(&texts.statuses).unwrap();
    let mut own = { types.iter() }
        .find(|one| one["name"] == "Task")
        .unwrap()
        .clone();
    (own["id"], own["name"]) = (json!("10099"), json!("Story"));
    for status in own["statuses"].as_array_mut().unwrap() {
        if status["id"] == "10104" {
            status["id"] = json!("910104");
        }
    }
    types.insert(0, own);
    texts.statuses = json!(types).to_string();
    assert_eq!(also(&texts), [one("910104", &["10104"]), one("10105", &[])]);
}

/// Each type of work item can have statuses of its own. What ends work there is told with the types that no such status is for, and as nothing that
/// a work item could go to where only an epic ends by it.
#[test]
fn a_status_that_a_type_lacks_is_told_with_that_type() {
    let mut texts = Texts::of("versions");
    let lacks = |texts: &Texts| {
        let ends = texts.read().unwrap().ends.into_iter();
        ends.map(|end| (end.name, end.lacks.unwrap().join(", ")))
            .collect::<BTreeMap<_, _>>()
    };
    let told = |shipped: &str, dropped: &str| {
        BTreeMap::from(
            [("Shipped", shipped), ("Not going to happen", dropped)]
                .map(|(name, lacks)| (name.to_owned(), lacks.to_owned())),
        )
    };
    assert_eq!(lacks(&texts), told("", "Subtask"));
    let mut types: Vec<Value> = serde_json::from_str(&texts.statuses).unwrap();
    for of_type in types.iter_mut().filter(|one| one["name"] == "Task") {
        let its = of_type["statuses"].as_array_mut().unwrap();
        its.retain(|status| status["name"] != "Shipped");
    }
    texts.statuses = json!(types).to_string();
    assert_eq!(lacks(&texts), told("Task", "Subtask"));

    // Each work item says it of its own type, for the ends that the owner named and for no other.
    let its = |texts: &Texts| {
        let cards = texts.read().unwrap().cards.into_iter();
        cards
            .filter(|card| !card.kind_lacks.is_empty())
            .map(|card| (card.kind, card.kind_lacks))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(its(&texts), BTreeMap::new());
    texts.settled.to_done = Some("10104".to_owned());
    let of_task = ("Task".to_owned(), vec![To::Done]);
    assert_eq!(its(&texts), BTreeMap::from([of_task.clone()]));
    texts.settled.to_dropped = Some("10105".to_owned());
    let of_subtask = ("Subtask".to_owned(), vec![To::Dropped]);
    assert_eq!(its(&texts), BTreeMap::from([of_task, of_subtask]));
}

/// A company can give its epics a status of their own. The owner is asked about it where an epic is a release, and it is the name of no list.
#[test]
fn an_epic_ends_in_a_status_that_no_card_has() {
    let abandoned = json!({"id": "20009", "name": "Abandoned", "statusCategory": {"key": "done"}});
    let texts = |out: ReleasesAre| {
        let mut texts = Texts::of("epics").with(4, |fields| fields["status"] = abandoned.clone());
        (texts.settled.out, texts.settled.dropped) = (Some(out), Some(BTreeSet::from(["20009".to_owned()])));
        texts.read().unwrap()
    };
    let space = texts(ReleasesAre::Epics);
    let said = |space: &SourceBoard| -> Vec<(String, bool)> {
        { space.ends.iter() }
            .map(|end| (end.name.clone(), end.is_dropped))
            .collect()
    };
    assert_eq!(
        said(&space),
        [("Done".to_owned(), false), ("Abandoned".to_owned(), true)]
    );
    assert_eq!(space.ends[1].lacks, None);
    assert_eq!(space.releases_gone, ["1005104"]);
    assert!(!releases(&space).iter().any(|one| one.id == "1005104"));
    assert!(!space.lists.iter().any(|list| list.name == "Abandoned"));
    assert_eq!(said(&texts(ReleasesAre::Versions)), [("Done".to_owned(), false)]);
}

#[test]
fn of_a_comment_that_is_read_twice_the_newer_one_holds() {
    let mut texts = Texts::of("versions");
    let (issue, text) = &mut texts.comments[0];
    let came = Texts::of("versions").read().unwrap().notes;
    let all: Value = serde_json::from_str(&texts.issues[0]).unwrap();
    let of_it = { all["issues"].as_array().unwrap().iter() }.find(|one| one["id"] == issue.as_str());
    let inline = of_it.unwrap()["fields"]["comment"]["comments"]
        .as_array()
        .unwrap();
    let comes = |note: &&Value| came.iter().any(|one| note["id"] == one.id.as_str());
    let mut note = inline.iter().find(comes).unwrap().clone();
    let id = note["id"].as_str().unwrap().to_owned();
    note["visibility"] = json!({"type": "role", "value": "Administrators"});
    let mut later: Value = serde_json::from_str(text).unwrap();
    later["comments"].as_array_mut().unwrap().push(note);
    *text = later.to_string();
    let space = texts.read().unwrap();
    assert!(!space.notes.iter().any(|note| note.id == id));
    assert!({ space.stays.iter() }.any(|stays| stays.id == id && stays.why == NotHere::ForSome));
}

/// Somebody can put them in another order between two pages.
#[test]
fn a_version_that_stands_on_two_pages_is_one_release() {
    let mut texts = Texts::of("versions");
    let once = texts.read().unwrap();
    texts.versions.push(texts.versions[0].clone());
    assert_eq!(texts.read().unwrap().releases, once.releases);
}

#[test]
fn a_comment_that_stays_has_its_reason_and_counts_as_there() {
    let space = Texts::of("versions").read().unwrap();
    for card in &space.cards {
        let here = space.notes.iter().filter(|note| note.card == card.id).count();
        let there = { space.stays.iter() }
            .filter(|one| one.card == card.id && one.is == Piece::Note)
            .count();
        assert_eq!(here + there, card.comments, "{}", card.number);
    }
}

/// Of an issue that only some may read, and of a card that was finished long ago, no more than the row is asked for, and it has no title.
#[test]
fn no_text_is_asked_for_of_what_stays_there() {
    assert!(!ROW.contains(&"summary") && !EPIC.contains(&"comment"));
    let texts = Texts::of("versions");
    let asked = RefCell::new(BTreeSet::new());
    let space = texts.read_with(&texts.issues, |of| {
        asked.borrow_mut().extend(of.cards.clone());
        texts.issues.clone()
    });
    let comes: BTreeSet<String> = { space.unwrap().cards.into_iter() }.map(|card| card.id).collect();
    assert_eq!(asked.into_inner(), comes);
}

/// Of one that stays there the title is the one that stands beside the link. Jira puts it there also where only some may read that issue.
#[test]
fn a_linked_issue_that_stays_there_has_its_title_unless_only_some_may_read_it() {
    let links_to_10 = || {
        Texts::of("versions").with(5, |fields| {
            fields["issuelinks"] = json!([{
                "type": {"inward": "is blocked by", "outward": "blocks"},
                "outwardIssue": {"id": "1004110", "key": "QUAY-10", "fields": {"summary": "Finished long ago"}},
            }]);
        })
    };
    let title = |texts: Texts| {
        let space = texts.read().unwrap();
        assert!(card(&space, "1004110").is_none());
        let linked = card(&space, "1004105")
            .unwrap()
            .lines
            .iter()
            .find_map(|line| match line {
                Line::Linked(all) => Some(all[0].1.clone()),
                _ => None,
            });
        linked.unwrap().title
    };
    assert_eq!(title(links_to_10()).as_deref(), Some("Finished long ago"));
    let for_some = links_to_10().with(10, |fields| fields["security"] = json!({"id": "1"}));
    assert_eq!(title(for_some), None);
}

#[test]
fn one_that_is_gone_when_it_is_to_be_read_does_not_come_without_its_text() {
    let texts = Texts::of("epics");
    let before = texts.read().unwrap();
    let space = texts
        .read_with(&texts.issues, |_| {
            texts.pages(|issue| !["PIER-6", "PIER-1"].contains(&issue["key"].as_str().unwrap()))
        })
        .unwrap();
    assert_eq!(space.cards.len(), before.cards.len() - 1);
    assert_eq!(releases(&space).len(), releases(&before).len() - 1);
    // Jira counted it, and its row was there: nobody is told that something is hidden.
    assert!(!space.behind.iter().any(|one| matches!(one, Behind::Hidden(_))));
}

/// The space `versions` after it was read whole, and what Jira has of it now.
struct Again {
    kept: Kept,
    texts: Texts,
}

/// The number of an issue there, by its id.
fn number(id: &str) -> i64 {
    id.parse::<i64>().unwrap() - 1_004_100
}

/// The open ones, by their numbers, each where it stands.
fn rows(space: &SourceBoard) -> BTreeMap<i64, Row> {
    let read = space.cards.iter().map(|card| Row {
        id: card.id.clone(),
        list: card.list.clone(),
        rank: card.rank.clone(),
        stands_since: card.stands_since,
        ..Row::default()
    });
    let all = read.chain(space.others.iter().cloned());
    all.map(|row| (number(&row.id), row)).collect()
}

fn read_now(space: &SourceBoard) -> Vec<i64> {
    let mut all: Vec<i64> = space.cards.iter().map(|card| number(&card.id)).collect();
    all.sort_unstable();
    all
}

impl Again {
    fn new() -> Self {
        let texts = Texts::of("versions");
        let kept = texts.answers(&texts.pages(|_| true), &[], |answered| {
            Kept::of(answered).unwrap()
        });
        let mut again = Self { kept, texts };
        again.reads(&[], read_at());
        again
    }

    fn with(mut self, number: i64, changes: impl Fn(&mut Value)) -> Self {
        self.texts = self.texts.with(number, changes);
        self
    }

    /// Takes in the rows of those issues, as what was changed.
    fn hears_of(&mut self, numbers: &[i64]) {
        let rows = self.texts.rows(numbers);
        let kept = &mut self.kept;
        self.texts
            .answers(&rows, &[], |answered| kept.takes(answered, false).unwrap());
    }

    /// Takes in the rows of all but those.
    fn goes_through(&mut self, but: &[i64]) {
        let rows = self.texts.pages(|issue| {
            let id = number(issue["id"].as_str().unwrap());
            !but.contains(&id)
        });
        let kept = &mut self.kept;
        self.texts
            .answers(&rows, &[], |answered| kept.takes(answered, true).unwrap());
    }

    /// Which issues are to be read now, by their numbers.
    fn wanted(&self, at: Instant) -> Vec<i64> {
        let wanted = self.kept.wanted(&self.texts.settled, at);
        let all = wanted.cards.iter().chain(&wanted.epics);
        let mut all: Vec<i64> = all.map(|id| number(id)).collect();
        all.sort_unstable();
        all
    }

    /// Reads those, and for `gone` Jira has no answer.
    fn reads(&mut self, gone: &[i64], at: Instant) -> SourceBoard {
        let wanted = self.wanted(at);
        let issues = self.texts.pages(|issue| {
            let id = number(issue["id"].as_str().unwrap());
            wanted.contains(&id) && !gone.contains(&id)
        });
        let (kept, settled) = (&mut self.kept, &self.texts.settled);
        self.texts.answers(&[], &issues, |answered| {
            kept.read(answered, ACCOUNT, settled, at).unwrap()
        })
    }
}

fn goes_to(fields: &mut Value, status: &str, name: &str, group: &str) {
    fields["status"] = json!({"id": status, "name": name, "statusCategory": {"key": group}});
    fields["statuscategorychangedate"] = json!("2027-01-02T08:30:00.000+0000");
}

#[test]
fn a_space_that_is_as_it_was_is_not_asked_for_again() {
    let mut again = Again::new();
    let whole = Texts::of("versions").read().unwrap();
    again.hears_of(&[]);
    assert_eq!(again.wanted(read_at()), [0_i64; 0]);
    let space = again.reads(&[], read_at());
    assert_eq!(read_now(&space), [0_i64; 0]);
    assert_eq!(rows(&space), rows(&whole));
    assert_eq!(
        (space.releases, space.lists, space.highest),
        (whole.releases, whole.lists, whole.highest)
    );
}

#[test]
fn of_what_was_changed_alone_the_whole_is_read() {
    let mut again = Again::new().with(5, |fields| {
        goes_to(fields, "10102", "Under way", "indeterminate");
        fields["summary"] = json!("Say how old it is");
    });
    again.hears_of(&[5]);
    assert_eq!(again.wanted(read_at()), [5]);
    let space = again.reads(&[], read_at());
    assert_eq!(read_now(&space), [5]);
    assert_eq!(rows(&space), rows(&again.texts.read().unwrap()));
    let card = &space.cards[0];
    assert_eq!(
        (card.title.as_str(), card.list.as_str()),
        ("Say how old it is", "10102")
    );
    // The name of its epic is known still.
    assert_eq!(card.tags[1].name, "Boarding, without a signal");
}

/// The search for what was changed can be a moment behind, and it never names an issue that is gone.
#[test]
fn the_rows_of_all_show_what_the_search_did_not() {
    let mut again = Again::new().with(4, |fields| goes_to(fields, "10101", "To do", "new"));
    again.goes_through(&[12]);
    assert_eq!(again.wanted(read_at()), [4]);
    let space = again.reads(&[], read_at());
    let stand = rows(&space);
    assert!(!stand.contains_key(&12));
    assert_eq!(stand[&4].list, "10101");
    assert_eq!(read_now(&space), [4]);
}

#[test]
fn what_could_not_be_read_is_wanted_until_it_was() {
    let mut again = Again::new();
    again.hears_of(&[5, 2]);
    assert_eq!(again.wanted(read_at()), [2, 5]);
    // Jira did not answer, and the next minute names another one.
    again.hears_of(&[4]);
    assert_eq!(again.wanted(read_at()), [2, 4, 5]);
    let space = again.reads(&[5], read_at());
    assert_eq!(read_now(&space), [4]);
    // It is gone, and is not asked for again and again.
    assert!(!rows(&space).contains_key(&5));
    assert_eq!(again.wanted(read_at()), [0_i64; 0]);
}

/// Nothing is changed at an issue when its version comes out, or when its 14 days are over.
#[test]
fn finished_work_leaves_by_what_is_known_of_it() {
    let mut again = Again::new();
    again.texts.versions = { again.texts.versions.iter() }
        .map(|page| {
            let mut all: Value = serde_json::from_str(page).unwrap();
            for version in all["values"].as_array_mut().unwrap() {
                if version["name"] == "1.8" {
                    version["released"] = json!(true);
                }
            }
            all.to_string()
        })
        .collect();
    again.hears_of(&[]);
    let stand = rows(&again.reads(&[], read_at()));
    assert!(!stand.contains_key(&6) && stand.contains_key(&7));
    let later = Instant::parse("2027-01-03T09:00:00Z").unwrap();
    assert!(!rows(&again.reads(&[], later)).contains_key(&7));
    assert_eq!(again.wanted(later), [0_i64; 0]);
}

/// Nothing of it is asked for then, and its row says so.
#[test]
fn one_that_only_some_may_read_from_now_on_is_gone_and_is_not_deleted() {
    let mut again = Again::new().with(5, |fields| fields["security"] = json!({"id": "1"}));
    again.hears_of(&[5]);
    assert_eq!(again.wanted(read_at()), [0_i64; 0]);
    let space = again.reads(&[], read_at());
    assert!(!rows(&space).contains_key(&5));
    let gone = Gone {
        card: "1004105".to_owned(),
        to: None,
        how: How::ForSome,
    };
    assert!(space.gone.contains(&gone));
}

#[test]
fn a_status_with_another_name_is_one_list_and_no_issue_is_read_for_it() {
    let mut again = Again::new();
    let statuses = again.texts.statuses.replace("In review", "Being read");
    assert_ne!(again.texts.statuses, statuses);
    again.texts.statuses = statuses;
    again.hears_of(&[]);
    assert_eq!(again.wanted(read_at()), [0_i64; 0]);
    let space = again.reads(&[], read_at());
    let named = space.lists.iter().filter(|list| list.id == "10103");
    let named: Vec<&str> = named.map(|list| list.name.as_str()).collect();
    assert_eq!(named, ["Being read"]);
}

/// A step by its id, to a status, with what its form asks for.
fn step(id: &str, (to, name, group): (&str, &str, &str), form: &Value) -> Value {
    json!({
        "id": id,
        "name": "A step",
        "to": {"id": to, "name": name, "statusCategory": {"key": group}},
        "hasScreen": *form != json!({}),
        "fields": form,
    })
}

fn way(id: &str, to: To, wants: &[(&str, When)]) -> Way {
    let wants = wants.iter().map(|(field, when)| Wants {
        field: (*field).to_owned(),
        when: *when,
    });
    Way {
        id: id.to_owned(),
        to,
        wants: wants.collect(),
    }
}

fn to_list(id: &str) -> To {
    To::List(id.to_owned())
}

const UNDER_WAY: (&str, &str, &str) = ("10102", "Under way", "indeterminate");

impl Texts {
    /// The issue with that number comes with these steps, as one of many: then Jira does not say what a form asks for.
    fn steps(mut self, number: i64, steps: &[Value]) -> Self {
        let mut steps = steps.to_vec();
        for step in &mut steps {
            step.as_object_mut().unwrap().remove("fields");
        }
        self.issues = self.pages(|issue| {
            if issue["key"] == format!("QUAY-{number}") {
                issue["transitions"] = json!(steps);
            }
            true
        });
        self
    }

    /// It was asked for by itself as well. It is as it came with the many, but for what `changes`.
    fn form(mut self, number: i64, steps: &[Value], changes: impl Fn(&mut Value)) -> Self {
        let mut form = Value::Null;
        for page in &self.issues {
            let all: Value = serde_json::from_str(page).unwrap();
            let mut issues = all["issues"].as_array().unwrap().iter();
            if let Some(issue) = issues.find(|issue| issue["key"] == format!("QUAY-{number}")) {
                form = issue.clone();
            }
        }
        form["transitions"] = json!(steps);
        form["editmeta"] = json!({"fields": {"summary": {}, "duedate": {}, "fixVersions": {}}});
        changes(&mut form["fields"]);
        self.forms.push(form.to_string());
        self
    }

    fn ways(&self, number: i64) -> Ways {
        let space = self.read().unwrap();
        let mut cards = space.cards.iter();
        cards.find(|card| card.number == number).unwrap().ways.clone()
    }
}

/// Statuses of one name are one list, and an end is one only where an owner chose the status for it.
#[test]
fn a_step_leads_to_a_list_or_to_an_end_that_was_chosen() {
    let none = json!({});
    let steps = [
        step("11", UNDER_WAY, &none),
        step("21", ("10111", "To Do", "new"), &none),
        step("31", ("20104", "shipped", "done"), &none),
        step("41", ("10105", "Not going to happen", "done"), &none),
        step("51", ("10999", "Made a moment ago", "new"), &none),
    ];
    let mut texts = Texts::of("versions").steps(5, &steps);
    let lists = [way("11", to_list("10102"), &[]), way("21", to_list("10101"), &[])];
    assert_eq!(texts.ways(5), Ways::These(lists.to_vec()));
    texts.settled.to_done = Some("10104".to_owned());
    texts.settled.to_dropped = Some("10105".to_owned());
    let ends = [way("31", To::Done, &[]), way("41", To::Dropped, &[])];
    assert_eq!(texts.ways(5), Ways::These([lists, ends].concat()));
    assert_eq!(
        Texts::of("versions").steps(5, &[]).ways(5),
        Ways::These(Vec::new())
    );
}

#[test]
fn a_form_wants_what_it_needs_and_the_issue_does_not_have() {
    let form = json!({
        "duedate": {"name": "Due date", "required": false},
        "fixVersions": {"name": "Fix versions", "required": true},
        "resolution": {"name": "Resolution", "required": true},
    });
    let steps = [
        step("31", ("10103", "In review", "indeterminate"), &form),
        step("11", UNDER_WAY, &json!({})),
    ];
    let wants = |has: Value| {
        let texts = Texts::of("versions").steps(5, &steps);
        let Ways::These(ways) = texts
            .form(5, &steps, |fields| fields["fixVersions"] = has.clone())
            .ways(5)
        else {
            panic!("they were read")
        };
        assert_eq!(ways[1], way("11", to_list("10102"), &[]));
        ways[0].clone()
    };
    let resolution = ("Resolution", When::OnlyDuring);
    let both = way(
        "31",
        to_list("10103"),
        &[("Fix versions", When::Before), resolution],
    );
    assert_eq!(wants(json!([])), both);
    assert_eq!(wants(Value::Null), both);
    // Somebody filled it in there.
    let has = json!([{"id": "1", "name": "1.8"}]);
    assert_eq!(wants(has), way("31", to_list("10103"), &[resolution]));
}

/// Else an issue would go without what its form needs, or its work item would say that there is no way.
#[test]
fn nothing_is_known_of_ways_that_were_not_read() {
    let form = json!({"resolution": {"name": "Resolution", "required": true}});
    let steps = [
        step("11", UNDER_WAY, &json!({})),
        step("31", ("10103", "In review", "indeterminate"), &form),
    ];
    let of = || Texts::of("versions");
    assert_eq!(of().ways(5), Ways::Unknown);
    assert_eq!(of().steps(5, &steps).ways(5), Ways::Unknown);
    // It does not say whether there is a form, what is on it, or whether that is needed.
    let without = |nth: usize, path: &str, name: &str| {
        let mut steps = steps.clone();
        let of = steps[nth].pointer_mut(path).unwrap();
        of.as_object_mut().unwrap().remove(name);
        steps
    };
    let first = without(0, "", "hasScreen");
    assert_eq!(of().steps(5, &first[..1]).ways(5), Ways::Unknown);
    for untold in [
        without(1, "", "fields"),
        without(1, "/fields/resolution", "required"),
    ] {
        let of = of().steps(5, &steps).form(5, &untold, |_| ());
        assert_eq!(of.ways(5), Ways::Unknown);
    }
    let goes_on = |fields: &mut Value| goes_to(fields, "10102", "Under way", "indeterminate");
    let is_for_some = |fields: &mut Value| fields["security"] = json!({"id": "7", "name": "Some"});
    let of_form = |changes: &dyn Fn(&mut Value)| of().steps(5, &steps).form(5, &steps, changes).ways(5);
    assert_eq!(of_form(&goes_on), Ways::Unknown);
    assert_eq!(of_form(&is_for_some), Ways::Unknown);
    let mut texts = of().steps(5, &steps).form(5, &steps, |_| ());
    assert!(matches!(texts.ways(5), Ways::These(ways) if ways.len() == 2));
    texts.forms = vec!["<html>The harbour is closed</html>".to_owned()];
    assert_eq!(texts.read().map(|_| ()).unwrap_err().part, Part::Forms(0));
}
