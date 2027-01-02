use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::jira::asks::{self, Ask};
use brigade_connect::jira::way::Named;
use brigade_connect::jira::writes::Asks;
use brigade_connect::jira::{Answered, Settled, read};
use brigade_connect::source::SourceBoard;
use brigade_connect::tells::Requests;
use serde_json::{Value, json};

use super::calls::{Calls, refusal};
use super::reading::whole;
use super::{ASKED_EVERY, ASKED_EVERY_WHEN_REFUSED, Jira, LASTS, Setting};
use crate::gateway::config::Secret;
use crate::gateway::jira::{ACCOUNT, Jira as StandIn, RANKS, SECRET};
use crate::gateway::standin::Said;
use crate::tool::{NotDone, There};
use crate::trello::looks::Bar;
use crate::trello::{Looked, Trouble};

pub fn setting(at: &StandIn) -> Setting {
    Setting {
        site: "quay.example".to_owned(),
        client_id: "an-id".to_owned(),
        client_secret: Secret::of(SECRET),
        at: Some(at.stand_in.url.clone()),
    }
}

fn started(spaces: &[&str]) -> (StandIn, Calls) {
    let at = StandIn::as_written(spaces);
    let calls = Calls::new(setting(&at));
    (at, calls)
}

fn read_at() -> Moment {
    Moment::parse("2027-01-02T09:00:00Z").unwrap()
}

/// What the module makes of the files of a space, as they are.
pub fn of_files(name: &str) -> SourceBoard {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../brigade-connect/testdata/spaces");
    let text = |file: &str| fs::read_to_string(directory.join(name).join(file)).ok();
    let pages = |kind: &str| -> Vec<String> {
        (1..)
            .map_while(|nth| text(&format!("{kind}-{nth}.json")))
            .collect()
    };
    fn texts(of: &[String]) -> Vec<&str> {
        of.iter().map(String::as_str).collect()
    }
    let (space, statuses) = (text("space.json").unwrap(), text("statuses.json").unwrap());
    let (versions, issues, comments) = (pages("versions"), pages("issues"), pages("comments-4"));
    let named = pages("named-4");
    let named: Vec<(&str, &str)> = named.iter().map(|text| ("1004104", text.as_str())).collect();
    let of_4: Vec<(&str, &str)> = comments.iter().map(|text| ("1004104", text.as_str())).collect();
    let answered = Answered {
        site: "https://quay.example",
        space: &space,
        statuses: &statuses,
        versions: &texts(&versions),
        rows: &texts(&issues),
        issues: &texts(&issues),
        comments: &of_4,
        forms: &[],
        named: &named,
        now: None,
        ..Answered::default()
    };
    read(&answered, ACCOUNT, &Settled::default(), read_at()).unwrap()
}

async fn of_jira(at: &StandIn, calls: &Calls) -> Result<SourceBoard, Trouble> {
    let (settled, count) = (Settled::default(), AtomicUsize::new(0));
    let whole = whole(
        calls,
        at.id(0),
        (&settled, read_at()),
        (&BTreeSet::new(), read_at()),
        &count,
    )
    .await?;
    let (space, _) = whole.space(&settled, read_at())?;
    assert!(count.load(Ordering::Relaxed) >= space.cards.len());
    Ok(space)
}

#[tokio::test]
async fn a_space_is_read_in_as_many_answers_as_it_takes_and_nothing_else_is_asked() {
    for name in ["versions", "epics", "one-hidden"] {
        // Another one is there, which nobody named.
        let (at, calls) = started(&[name, if name == "epics" { "versions" } else { "epics" }]);
        assert_eq!(of_jira(&at, &calls).await.unwrap(), of_files(name), "{name}");
        let other = at.id(1).to_string();
        for asked in at.stand_in.asked() {
            // The ids of its issues begin with its own.
            let whole = format!("{} {}", asked.target(), asked.body());
            assert!(!whole.contains(&other) && !whole.contains("changelog"), "{whole}");
        }
    }
}

#[tokio::test]
async fn what_is_missing_at_first_is_asked_for_again_and_a_count_that_changes_too() {
    let (at, calls) = started(&["epics"]);
    at.with(|there| {
        there.left_out = vec!["PIER-6"];
        there.too_many = 1;
    });
    assert_eq!(of_jira(&at, &calls).await.unwrap(), of_files("epics"));
    assert_eq!((at.count("bulkfetch"), at.count("project/search")), (3, 3));
}

/// When a comment is deleted between two pages, the next page passes over one, and that one can be for some only.
#[tokio::test]
async fn an_issue_whose_comments_are_others_meanwhile_is_read_again() {
    let (at, calls) = started(&["versions"]);
    let as_it_is = of_jira(&at, &calls).await.unwrap();
    at.with(|there| there.too_many_notes = 1);
    let (issues, again) = (at.count("bulkfetch"), of_jira(&at, &calls).await.unwrap());
    assert_eq!(again, as_it_is);
    assert_eq!(at.count("bulkfetch"), 2 * issues + 1);
    at.with(|there| there.too_many_notes = 2);
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::Down));
}

#[tokio::test]
async fn an_answer_that_is_too_long_is_asked_for_in_smaller_parts() {
    let (at, mut calls) = started(&["epics"]);
    of_jira(&at, &calls).await.unwrap();
    // The epics, and the cards.
    assert_eq!(at.count("bulkfetch"), 2);
    calls.most = 8_000;
    assert_eq!(of_jira(&at, &calls).await.unwrap(), of_files("epics"));
    assert!(at.count("bulkfetch") > 4, "{}", at.count("bulkfetch"));
    calls.most = 100;
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::TooLarge));
}

#[tokio::test]
async fn a_pass_that_is_over_is_followed_by_another_and_one_refusal_stops_nothing_else() {
    let (at, calls) = started(&["one-hidden"]);
    of_jira(&at, &calls).await.unwrap();
    assert_eq!(at.count("oauth"), 1);
    // Jira ends it before its time.
    at.with(|there| there.says = vec![Said::json(401, &json!({}))]);
    of_jira(&at, &calls).await.unwrap();
    assert_eq!(at.count("oauth"), 2);
    // What the account may not ask for is refused with the same number.
    at.with(|there| there.closed = Some("statuses"));
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::Refused));
    at.with(|there| there.closed = None);
    of_jira(&at, &calls).await.unwrap();
    assert_eq!(at.count("oauth"), 3);

    let (at, calls) = started(&["one-hidden"]);
    at.with(|there| there.lasts = 60);
    of_jira(&at, &calls).await.unwrap();
    assert!(at.count("oauth") > 1, "one that is at its end is not used");
}

/// Its operator reads which question it was. What somebody typed is not in the log, nor any id.
#[test]
fn the_log_says_what_jira_refuses() {
    let says = |ask: Ask| refusal(&ask.path, 401).replace("Jira answers 401 when this server asks for ", "");
    assert_eq!(says(asks::rights(10041)), "mypermissions");
    assert_eq!(
        says(asks::named(&Named::Key("FERRY".to_owned()))),
        "project/search"
    );
    assert_eq!(says(asks::versions(10041, 50)), "project/…/version");
    assert_eq!(says(asks::cards(&[20007])), "issue/bulkfetch");
    assert_eq!(says(asks::form(20007)), "issue/…");
}

/// The issue was deleted after it was read.
#[tokio::test]
async fn comments_that_are_not_there_any_more_do_not_say_that_the_space_is_gone() {
    let (at, calls) = started(&["versions"]);
    at.with(|there| there.missing = Some("comment"));
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::Refused));
    at.with(|there| there.missing = None);
    of_jira(&at, &calls).await.unwrap();
}

#[tokio::test]
async fn jira_is_left_alone_for_as_long_as_it_wants() {
    let (at, calls) = started(&["one-hidden"]);
    let busy = |seconds: &str| Said::json(429, &json!({})).with("Retry-After", seconds);
    at.with(|there| there.says = vec![busy("0"), busy("1")]);
    let before = std::time::Instant::now();
    of_jira(&at, &calls).await.unwrap();
    assert!(before.elapsed().as_millis() >= 1_000);
    at.with(|there| there.says = vec![busy("1800")]);
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::Busy));
    let asked = at.stand_in.asked().len();
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::Busy));
    assert_eq!(at.stand_in.asked().len(), asked);

    // A number that no clock can take is a long time, and no more.
    let (at, calls) = started(&["one-hidden"]);
    let longest = u64::MAX;
    at.with(|there| (there.lasts, there.says) = (longest, vec![busy(&longest.to_string())]));
    assert_eq!(of_jira(&at, &calls).await, Err(Trouble::Busy));
}

/// What Jira is told goes once, whatever it answers: a second time only by another pass, after the first was not taken.
#[tokio::test]
async fn what_jira_is_told_goes_once() {
    let (at, calls) = started(&["versions"]);
    at.with(|there| there.writes = true);
    let note = Asks::default().comment("1004104", "It is ready.").unwrap();
    let told = |at: &StandIn| at.count("issue/1004104/comment");
    let busy = Said::json(429, &json!({})).with("Retry-After", "1");
    let cannot = json!({"errorMessages": [], "errors": {"comment": "Not  now."}});
    for (says, is, times) in [
        (vec![Said::json(401, &json!({}))], Ok(()), 2),
        (vec![Said::json(503, &json!({}))], Err((Trouble::Down, None)), 1),
        (vec![Said::lost()], Err((Trouble::Down, None)), 1),
        (
            vec![Said::json(403, &cannot)],
            Err((Trouble::NotTaken, Some("Not now."))),
            1,
        ),
        (
            vec![Said::json(401, &json!({})), Said::json(401, &json!({}))],
            Err((Trouble::NotTaken, None)),
            2,
        ),
        (vec![busy], Err((Trouble::Busy, None)), 1),
    ] {
        let before = told(&at);
        at.with(|there| there.refuses = says);
        let is = is.map_err(|(why, says)| NotDone {
            why,
            says: says.map(str::to_owned),
            ..NotDone::from(why)
        });
        assert_eq!(calls.tells(&note).await, is);
        assert_eq!(told(&at) - before, times, "{is:?}");
    }
    // While Jira wants a pause nothing goes, and it goes once that is over.
    let before = (told(&at), std::time::Instant::now());
    assert_eq!(calls.tells(&note).await, Err(Trouble::Busy.into()));
    assert_eq!(told(&at), before.0);
    calls.turn_to_tell().await;
    assert!(before.1.elapsed() >= Duration::from_millis(900));
    assert_eq!(calls.tells(&note).await, Ok(()));
}

#[tokio::test]
async fn whoever_waits_while_the_server_is_not_let_in_has_the_same_answer() {
    let (at, calls) = started(&["one-hidden"]);
    at.with(|there| there.is_refused = true);
    let all = tokio::join!(calls.own(), calls.own(), calls.own());
    let all = [all.0, all.1, all.2].map(|own| own.err());
    assert_eq!(all, [Some(Trouble::Refused); 3]);
    assert_eq!(at.count("oauth"), 1);
    at.with(|there| there.is_refused = false);
    assert!(calls.own().await.is_ok());
    assert_eq!(at.count("oauth"), 2);
}

#[tokio::test]
async fn a_space_that_the_account_cannot_open_is_not_there() {
    let (at, calls) = started(&["one-hidden"]);
    let count = AtomicUsize::new(0);
    let read = whole(
        &calls,
        99,
        (&Settled::default(), read_at()),
        (&BTreeSet::new(), read_at()),
        &count,
    )
    .await;
    assert_eq!(read.err(), Some(Trouble::Gone));
    assert_eq!((at.count("search/jql"), at.count("bulkfetch")), (0, 0));
}

/// A server with the spaces `QUAY` and `PIER`.
fn way_in() -> (StandIn, Arc<Jira>) {
    let at = StandIn::start(&["versions", "epics"]);
    let jira = Arc::new(Jira::new(setting(&at)));
    (at, jira)
}

/// Moves what is known into the past, as if time had gone by.
pub fn time_passes(jira: &Jira, time: Duration) {
    jira.spaces().goes_by(time);
    jira.calls.goes_by(time);
    for (at, _) in jira.state().bars.values_mut() {
        *at = at.checked_sub(time).unwrap();
    }
    for way in jira.state().ways.values_mut() {
        let times = [
            Some(&mut way.ends),
            way.asked.as_mut(),
            way.seen.as_mut(),
            way.named.as_mut().map(|(_, since)| since),
        ];
        for at in times.into_iter().flatten() {
            *at = at.checked_sub(time).unwrap();
        }
    }
}

/// What the page of a team says that has this key on it, once Jira may be asked again.
pub async fn page(jira: &Arc<Jira>, team: &str, key: &str) -> Value {
    time_passes(jira, ASKED_EVERY);
    jira.look_for(team, team, Some(Jira::typed(key)), (false, &[]))
        .await
        .unwrap();
    jira.said(team)
}

pub fn code(said: &Value) -> &str {
    said["code"].as_str().unwrap()
}

#[tokio::test]
async fn until_the_code_is_there_the_page_says_the_same_of_every_key_and_names_no_space() {
    let (at, jira) = way_in();
    let first = page(&jira, "ferry", "").await;
    assert!(code(&first).starts_with("ferry-"));
    let own = json!({"name": "Brigade", "address": "brigade@serviceaccount.example"});
    let all = json!({"site": "quay.example", "account": own, "code": code(&first)});
    assert_eq!(first, all);
    assert_eq!(at.count("project"), 0);

    at.describe(0, "Boats, and ferry-2A2A of another day.");
    let mut said = Vec::new();
    // One that is there without the code, and one that Jira shows nobody like us: it does not tell that from one that is not there. Then one
    // that it refuses, in each of its two ways.
    for key in ["QUAY", "NOSUCH", "quay", "PIER", "REEF"] {
        at.with(|there| {
            there.missing = (key == "PIER").then_some("project");
            there.closed = (key == "REEF").then_some("project");
        });
        let mut one = page(&jira, "ferry", key).await;
        assert_eq!(one["key"], key.to_uppercase());
        one.as_object_mut().unwrap().remove("key");
        said.push(one);
    }
    assert!(said.iter().all(|one| *one == said[0]), "{said:?}");
    let mut as_before = said[0].clone();
    for of_time in ["for_seconds", "seen_seconds"] {
        assert_eq!(as_before.as_object_mut().unwrap().remove(of_time), Some(json!(0)));
    }
    assert_eq!(as_before, all);
    at.with(|there| there.closed = None);
    page(&jira, "ferry", "QUAY").await;
    // Somebody closed the page, and opens it again before they typed anything.
    jira.look_for("ferry", "ferry", None, (false, &[])).await.unwrap();
    assert_eq!(jira.said("ferry")["key"], "QUAY");
    // What can be no key is no question.
    let asked = at.stand_in.asked().len();
    assert_eq!(page(&jira, "ferry", "QUAY&keys=PIER").await, all);
    assert_eq!(at.stand_in.asked().len(), asked);
    for asked in at
        .stand_in
        .asked()
        .iter()
        .filter(|one| one.named().contains("project"))
    {
        let of = |key: &str| asked.target().contains(&format!("keys={key}&"));
        assert!(["QUAY", "NOSUCH", "PIER", "REEF"].into_iter().any(of));
    }
}

#[tokio::test]
async fn a_space_is_there_once_its_description_has_the_code_and_nothing_in_it_is_read() {
    let (at, jira) = way_in();
    let word = code(&page(&jira, "ferry", "QUAI").await).to_owned();
    // The key is put right, and the code stays.
    assert_eq!(code(&page(&jira, "ferry", "QUAY").await), word);
    at.describe(0, &format!("Boats.\r\n{word}"));
    // Another team that names it has a code of its own.
    assert_eq!(page(&jira, "harbour", "QUAY").await["space"], Value::Null);

    let said = page(&jira, "ferry", "QUAY").await;
    let space = json!({"id": "10041", "key": "QUAY", "name": "Quay app"});
    assert_eq!((&said["space"], &said["code"]), (&space, &Value::Null));
    assert_eq!(said["administers"], Value::Null);
    for read in ["search/jql", "bulkfetch", "statuses", "version"] {
        assert_eq!(at.count(read), 0, "{read}");
    }
    // The code may go from there, and Jira is not asked again.
    at.describe(0, "Boats.");
    let asked = at.stand_in.asked().len();
    assert_eq!(page(&jira, "ferry", "QUAY").await, said);
    assert_eq!(at.stand_in.asked().len(), asked);
    // An answer that was asked for before the code was found, and came after it.
    jira.look_for_code("ferry", &word, Some(Named::Key("QUAY".to_owned())))
        .await;
    assert_eq!(jira.said("ferry"), said);

    // Another space takes another code, whether somebody says so or names it. The one that was used opens nothing more.
    at.describe(1, &word);
    let other = page(&jira, "ferry", "PIER").await;
    assert!(code(&other) != word && other["space"].is_null());
    let second = code(&other).to_owned();
    at.describe(1, &second);
    assert_eq!(page(&jira, "ferry", "PIER").await["space"]["key"], "PIER");
    jira.look_for("ferry", "ferry", None, (true, &[])).await.unwrap();
    assert!(![word, second].iter().any(|had| had == code(&jira.said("ferry"))));
}

#[tokio::test]
async fn a_space_is_read_for_the_team_whose_code_it_had_and_for_no_other() {
    let (at, jira) = way_in();
    let wait = Duration::from_secs(20);
    at.describe(0, code(&page(&jira, "ferry", "QUAY").await));
    let (quay, pier) = (at.id(0).to_string(), at.id(1).to_string());
    // Its code is there, and the server has not seen it.
    let as_named = Settled::default;
    assert!(jira.look("ferry", &quay, as_named(), wait).await.is_err());
    page(&jira, "ferry", "QUAY").await;
    page(&jira, "harbour", "QUAY").await;
    let mut refused = Vec::new();
    for (team, space) in [
        ("harbour", &quay),
        ("ferry", &pier),
        ("harbour", &"99".to_owned()),
    ] {
        let looked = jira.look(team, space, as_named(), wait).await;
        refused.push(format!("{:?}", looked.err().unwrap()));
    }
    assert!(refused.iter().all(|one| *one == refused[0]), "{refused:?}");
    assert_eq!((at.count("search/jql"), at.count("bulkfetch")), (0, 0));

    let read = async |settled: Settled| match jira.look("ferry", &quay, settled, wait).await {
        Ok(Looked::Read(reading)) => reading,
        _ => panic!("it is read within a moment"),
    };
    at.rename_status(0, "10104", "Out, password: Kv7hunter");
    let reading = read(as_named()).await;
    assert_eq!((&*reading.team_ref, &reading.board), ("ferry", &quay));
    let space = &reading.source.boards[0];
    assert_eq!((space.name.as_str(), space.cards.len()), ("Quay app", 7));
    let ids = [reading.id.clone()];
    assert!(jira.together("ferry", &ids).is_some());
    assert!(jira.together("harbour", &ids).is_none());

    // What the page is told beside the work, as the owner says what ends it. Another word has the space read anew.
    let there = jira.there("ferry", &reading).unwrap();
    assert_eq!(
        (&there["site"], &there["only_reads"]),
        (&json!("quay.example"), &json!(true))
    );
    let ended = |there: &Value| -> Vec<(String, bool)> {
        let ends = there["ends"].as_array().unwrap().iter();
        let end = |end: &Value| (end["id"].as_str().unwrap().to_owned(), end["is_dropped"] == true);
        ends.map(end).collect()
    };
    let ends = ended(&there);
    assert_eq!(ends, [("10104".to_owned(), false), ("10105".to_owned(), true)]);
    assert_eq!(there["ends"][0]["name"], "Out, password: [password left out]");
    let none = Settled {
        dropped: Some(BTreeSet::new()),
        ..Settled::default()
    };
    let other = read(none).await;
    assert_ne!(other.id, reading.id);
    assert_eq!(other.source.boards[0].cards.len(), 8);
    assert!(!ended(&jira.there("ferry", &other).unwrap())[1].1);
    // Somebody asked for another code: the page that is open still has the space of the one before no more.
    jira.look_for("ferry", "ferry", None, (true, &[])).await.unwrap();
    assert!(jira.together("ferry", &ids).is_none());
}

/// It is not asked to be one. So everybody is one there, as on a Free site, or somebody made it one: Jira does not tell an id of ours which.
#[tokio::test]
async fn the_page_says_where_brigade_has_the_rights_of_an_admin() {
    for administers in [true, false] {
        let (at, jira) = way_in();
        at.with(|there| there.administers = administers);
        at.describe(0, code(&page(&jira, "ferry", "QUAY").await));
        let said = page(&jira, "ferry", "QUAY").await;
        assert_eq!(said["space"]["key"], "QUAY");
        assert_eq!(said["administers"] == true, administers);
    }
    // Where Jira does not say it, the space is not there yet: nobody presses without that sentence. And that is no silence of Jira's.
    let (at, jira) = way_in();
    at.describe(0, code(&page(&jira, "ferry", "QUAY").await));
    at.with(|there| there.closed = Some("mypermissions"));
    let said = page(&jira, "ferry", "QUAY").await;
    assert_eq!(
        (&said["space"], &said["trouble"]),
        (&Value::Null, &json!("refused"))
    );
}

#[tokio::test]
async fn brigade_only_reads_where_its_account_or_its_id_may_do_no_more() {
    let all = [
        None,
        Some("EDIT_ISSUES"),
        Some("ADD_COMMENTS"),
        Some("TRANSITION_ISSUES"),
    ];
    for (lacks, writes) in all.into_iter().flat_map(|lacks| [(lacks, true), (lacks, false)]) {
        let (at, jira) = way_in();
        at.with(|there| (there.lacks, there.writes) = (lacks, writes));
        at.describe(0, code(&page(&jira, "ferry", "QUAY").await));
        page(&jira, "ferry", "QUAY").await;
        let quay = at.id(0).to_string();
        let bar = match (lacks, writes) {
            (None, true) => None,
            (Some(_), true) => Some(Bar::Board),
            // Whoever runs the server comes first: a role alone would change nothing.
            (_, false) => Some(Bar::Key),
        };
        assert_eq!(jira.bars(&quay).await, Ok(bar), "{lacks:?}");
        assert_eq!(jira.theirs("ferry", &quay).unwrap().only_reads, bar.is_some());
        // That Jira does not say it is no answer.
        at.with(|there| there.closed = Some("mypermissions"));
        assert_eq!(jira.bars(&quay).await, Err(Trouble::Refused));
    }
    // Without one of these the rest goes all the same, and the page says what does not.
    for (lacks, says) in [
        ("ASSIGN_ISSUES", Some(vec!["assign"])),
        ("CREATE_ISSUES", Some(vec!["make"])),
        ("SCHEDULE_ISSUES", None),
        (RANKS, None),
    ] {
        let (at, jira) = way_in();
        at.with(|there| (there.lacks, there.writes) = (Some(lacks), true));
        let quay = at.id(0).to_string();
        assert_eq!(jira.there_now().lacks.get(&quay), None, "nobody asked yet");
        assert_eq!(jira.bars(&quay).await, Ok(None), "{lacks}");
        assert_eq!(jira.there_now().lacks.get(&quay), says.as_ref(), "{lacks}");
    }
}

/// The window asks again and again, Jira is asked every few seconds at the most, and a role that somebody gave meanwhile is seen then.
#[tokio::test]
async fn the_window_sees_by_itself_that_brigade_may_write_by_now() {
    let (at, jira) = way_in();
    at.with(|there| (there.lacks, there.writes) = (Some("EDIT_ISSUES"), true));
    let quay = at.id(0).to_string();
    let asked = || at.count("mypermissions");
    let said = jira.may_write(&quay).await.unwrap();
    assert_eq!(
        (&said["bar"], &said["account"]["name"]),
        (&json!("board_only_reads"), &json!("Brigade"))
    );
    assert!(said["account"]["address"].as_str().unwrap().contains('@'));
    at.with(|there| there.lacks = None);
    let again = jira.may_write(&quay).await.unwrap();
    assert_eq!((&again["bar"], asked()), (&said["bar"], 1));
    time_passes(&jira, ASKED_EVERY);
    let then = jira.may_write(&quay).await.unwrap();
    assert_eq!((then.get("bar"), asked()), (None, 2));
}

/// A service space has customers in it. It cannot be brought, and looks like one that is not there, whatever code it has. One that is here from
/// before is read no more.
#[tokio::test]
async fn a_service_space_is_not_there() {
    let (at, jira) = way_in();
    let (quay, wait) = (at.id(0).to_string(), Duration::from_secs(20));
    let word = code(&page(&jira, "ferry", "QUAY").await).to_owned();
    at.describe(0, &word);
    at.is_a(0, "service_desk");
    let said = page(&jira, "ferry", "QUAY").await;
    assert_eq!((code(&said), &said["space"]), (word.as_str(), &Value::Null));
    at.is_a(0, "business");
    assert_eq!(page(&jira, "ferry", "QUAY").await["space"]["key"], "QUAY");
    assert!(jira.look("ferry", &quay, Settled::default(), wait).await.is_ok());

    let is_on = async || jira.is_on(&quay).await;
    assert_eq!(is_on().await, Ok(true));
    at.is_a(0, "service_desk");
    assert_eq!(is_on().await, Ok(false));
}

/// Whoever shut it can have meant that, also where nobody has brought it yet.
#[tokio::test]
async fn a_space_that_was_found_and_then_shut_wants_another_code() {
    let (at, jira) = way_in();
    let (quay, wait) = (at.id(0).to_string(), Duration::from_secs(20));
    let first = code(&page(&jira, "ferry", "QUAY").await).to_owned();
    at.describe(0, &first);
    assert_eq!(page(&jira, "ferry", "QUAY").await["space"]["key"], "QUAY");
    at.shuts(0, true);
    assert!(jira.look("ferry", &quay, Settled::default(), wait).await.is_err());
    at.shuts(0, false);
    // The one from before stands there still.
    assert!(jira.look("ferry", &quay, Settled::default(), wait).await.is_err());
    let said = page(&jira, "ferry", "QUAY").await;
    assert!(code(&said) != first && said["space"].is_null());
    at.describe(0, code(&said));
    page(&jira, "ferry", "QUAY").await;
    assert!(jira.look("ferry", &quay, Settled::default(), wait).await.is_ok());
}

#[tokio::test]
async fn a_code_is_good_for_an_hour_and_jira_is_not_asked_more_often_for_another_key() {
    let (at, jira) = way_in();
    let given = code(&page(&jira, "ferry", "QUAY").await).to_owned();
    let asked = at.count("project/search");
    for key in ["PIER", "QUAY", "PIER"] {
        jira.look_for("ferry", "ferry", Some(Jira::typed(key)), (key == "QUAY", &[]))
            .await
            .unwrap();
    }
    assert_eq!(at.count("project/search"), asked);
    // Nor is there another code for the asking, before a space had this one.
    assert_eq!(code(&jira.said("ferry")), given);

    let (at, jira) = way_in();
    let first = code(&page(&jira, "ferry", "QUAY").await).to_owned();
    time_passes(&jira, LASTS);
    at.describe(0, &first);
    let later = page(&jira, "ferry", "QUAY").await;
    assert!(code(&later) != first && later["space"].is_null());
}

#[tokio::test]
async fn while_jira_does_not_take_the_secret_it_is_asked_once_a_minute() {
    let (at, jira) = way_in();
    at.with(|there| there.is_refused = true);
    assert_eq!(page(&jira, "ferry", "QUAY").await["trouble"], "refused");
    assert_eq!(page(&jira, "ferry", "QUAY").await["trouble"], "refused");
    assert_eq!(at.count("oauth"), 1);
    at.with(|there| there.is_refused = false);
    time_passes(&jira, ASKED_EVERY_WHEN_REFUSED);
    let said = page(&jira, "ferry", "QUAY").await;
    assert_eq!(
        (&said["trouble"], &said["seen_seconds"]),
        (&Value::Null, &json!(0))
    );
}
