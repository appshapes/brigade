//! The made-up spaces in `testdata/spaces`, each with what is drawn of it beside it.
//!
//! A directory has what Jira would answer, in the form in which a real one did, and in `settled.json` what the team's owner said.
//! `board.txt` is what comes of it, for a person to read. After a change that is meant,
//! `BRIGADE_WRITE_ANSWERS=1 cargo test -p brigade-connect --test spaces` writes it anew: read what is another than it was.
//!
//! Each thing that has to stay at Jira has a word in it that begins with `MARK`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use brigade_board::Board;
use brigade_board::time::Instant;
use brigade_connect::arrive::Here;
use brigade_connect::jira::differs::differs;
use brigade_connect::jira::{Answered, EPIC, JIRA, Part, ROW, Settled, Unreadable, Wanted, read, wanted};
use brigade_connect::releases::names;
use brigade_connect::source::{
    Behind, Line, NotHere, Other, ReleasesAre, Source, SourceBoard, SourceCard, SourcePerson, SourceRelease,
    Ways,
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
                dropped: Some(dropped.map(|id| id.as_str().unwrap().to_owned()).collect()),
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
        let only = |issue: &mut Value, names: &[&str]| {
            let fields = issue["fields"].as_object_mut().unwrap();
            fields.retain(|name, _| names.contains(&name.as_str()));
        };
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
        fn texts(of: &[String]) -> Vec<&str> {
            of.iter().map(String::as_str).collect()
        }
        let (versions, rows) = (texts(&self.versions), texts(rows));
        let comments: Vec<(&str, &str)> = { self.comments.iter() }
            .map(|(id, text)| (id.as_str(), text.as_str()))
            .collect();
        let answered = Answered {
            site: "https://quay.example",
            space: &self.space,
            statuses: &self.statuses,
            versions: &versions,
            rows: &rows,
            issues: &[],
            comments: &comments,
        };
        let issues = issues(&wanted(&answered, &self.settled, read_at())?);
        let answered = Answered {
            issues: &texts(&issues),
            ..answered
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

fn releases(space: &SourceBoard) -> &[SourceRelease] {
    space.releases.as_deref().unwrap()
}

fn card<'a>(space: &'a SourceBoard, id: &str) -> Option<&'a SourceCard> {
    space.cards.iter().find(|card| card.id == id)
}

fn arrival(space: &SourceBoard) -> (Arrival, Board) {
    let source = Source {
        tool: JIRA,
        boards: vec![space.clone()],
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
fn drawn(space: &SourceBoard) -> String {
    let (arrival, board) = arrival(space);
    let mut out = String::new();
    let mut say = |text: String| writeln!(out, "{}", text.trim_end()).unwrap();
    say(format!("{} ({})", space.name, space.link));
    say(format!("The highest key is {}.", space.highest));
    say(format!("What ends work there: {:?}", space.ends));
    let ahead: Vec<SourceRelease> = { releases(space).iter() }
        .filter(|one| !one.is_out)
        .cloned()
        .collect();
    let names = names(&ahead);
    for list in &board.lists.current {
        let there = { space.lists.iter() }.find(|there| there.name == list.name);
        let means = there.and_then(|there| there.means);
        say(format!("\n== {} ({means:?})", list.name));
        let mut items: Vec<_> = board.items().filter(|item| item.list == list.key).collect();
        items.sort_by_key(|item| item.standing());
        for item in items {
            let from = item.elsewhere.as_ref().unwrap();
            let whole = board.whole(item);
            let beside = card(space, &from.id).unwrap();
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
            for (_, name) in { ahead.iter().zip(&names) }.filter(|(one, _)| beside.releases.contains(&one.id))
            {
                say(format!("    release: {name}"));
            }
            for (name, text) in [("status", &beside.stands_as), ("ended as", &beside.ended_as)] {
                if !text.is_empty() {
                    say(format!("    {name}: {text}"));
                }
            }
            let other = |one: &Other| format!("{} {}", one.key, one.title.as_deref().unwrap_or("(no title)"));
            for line in &beside.lines {
                match line {
                    Line::Due(day) => say(format!("    due: {day}")),
                    Line::Priority(name) => say(format!("    priority: {name}")),
                    Line::PartOf(one) => say(format!("    part of {}", other(one))),
                    Line::Linked(all) => { all.iter() }
                        .for_each(|(word, one)| say(format!("    linked: {word} {}", other(one)))),
                    Line::ReportedBy(id) => {
                        let mut all = space.people.iter().chain(&space.former);
                        let name = &all.find(|one| one.id == *id).unwrap().name;
                        say(format!("    reported by: {name}"));
                    }
                }
            }
            for line in whole["description"].as_str().unwrap_or_default().lines() {
                say(format!("    | {line}"));
            }
            if beside.has_lost {
                say("    | (something of this text stays at Jira)".to_owned());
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
    for (release, name) in ahead.iter().zip(&names) {
        say(format!(
            "- {name} [{}] {}",
            release.name,
            release.day.as_deref().unwrap_or("")
        ));
        say(format!(
            "    {}",
            release.link.as_deref().unwrap_or("(no page at Jira)")
        ));
        say(format!("    {}", release.text));
    }
    for release in releases(space).iter().filter(|one| one.is_out) {
        say(format!("- out: {}", release.name));
    }
    say(format!("- will not come out: {:?}", space.releases_gone));
    say("\nWhat stays:".to_owned());
    for why in [NotHere::ForSome, NotHere::NoActivePerson] {
        let count = space.stays.iter().filter(|one| one.why == why).count();
        say(format!("- comments, {why:?}: {count}"));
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
    let said = serde_json::json!({ "there": differs(space), "boards": arrival.boards, "left": arrival.left });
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

#[test]
fn a_comment_that_stays_has_its_reason_and_counts_as_there() {
    let space = Texts::of("versions").read().unwrap();
    for card in &space.cards {
        let here = space.notes.iter().filter(|note| note.card == card.id).count();
        let there = space.stays.iter().filter(|one| one.card == card.id).count();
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
