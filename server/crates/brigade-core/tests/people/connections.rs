//! Which boards of another tool a team follows (work item 759). Every test also holds that the log alone gives the same
//! state.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::people::PersonElsewhere;
use brigade_core::access::Act;
use brigade_core::connections::{
    self, BETWEEN_TWO, Bringing, Brought, Cut, EndsGoTo, FilesCome, FilesSay, Followed, Found, Happened,
    Named, Since, Stage, bring, done, let_go,
};
use brigade_core::people::Known;
use brigade_core::trials::{FILES, For, JIRA, TRELLO, Trial};

use super::access::{reason, with_a_board};
use super::elsewhere::{named, shown};
use super::*;

const CONNECTION: &str = "00000000000000ee";
const HARBOUR: &str = "Harbour";

fn known(id: &str, name: &str, is: &str) -> Known {
    Known {
        elsewhere: PersonElsewhere {
            tool: "trello".to_owned(),
            id: id.to_owned(),
            name: format!("at-{id}"),
            shown: String::new(),
        },
        name: name.to_owned(),
        is: Some(is.to_owned()),
    }
}

fn goes(key: &str) -> BTreeMap<String, String> {
    [("list".to_owned(), key.to_owned())].into()
}

fn is(account: &str) -> String {
    format!("browser of {account}")
}

fn brought(board: &str) -> Brought {
    Brought {
        board: board.to_owned(),
        name: "Ferry app".to_owned(),
        link: "https://trello.com/b/1".to_owned(),
        goes: goes("next"),
        made: BTreeMap::from([("next".to_owned(), "Next up".to_owned())]),
        instead: true,
        empty: ["attic".to_owned()].into(),
        words: ["word".to_owned()].into(),
        added: "2026-12-30T08:00:00Z".to_owned(),
        space: None,
    }
}

impl Rig {
    /// A team whose owner is signed in and has turned the feature on for everybody.
    fn with_trello() -> (Self, Member, Member) {
        let (mut rig, dana, sam) = with_a_board();
        let link = rig.open(&dana).unwrap();
        rig.sign_in("dana", Some(&link)).unwrap();
        rig.turn(true);
        (rig, dana, sam)
    }

    fn turn(&mut self, on: bool) {
        self.turn_of(&TRELLO, on);
    }

    fn turn_of(&mut self, trial: &Trial, on: bool) {
        let is = on.then_some(For::Everybody);
        let act = Act::Trial(self.team.clone(), trial.name.to_owned(), is, BTreeSet::new());
        self.act("dana", &act).unwrap();
    }

    fn bringing(&self, board: &str, people: Vec<Known>) -> Bringing {
        Bringing {
            team_ref: self.team.clone(),
            connection: CONNECTION.to_owned(),
            tool: "trello",
            workspace: "w1".to_owned(),
            workspace_name: HARBOUR.to_owned(),
            boards: vec![brought(board)],
            whole: None,
            above: 12,
            files: None,
            people,
        }
    }

    fn brings(&mut self, account: &str, bringing: &Bringing) -> Result<Value, Error> {
        let now = self.now();
        let outcome = bring(
            &mut self.state,
            Some(&is(account)),
            bringing,
            now,
            &mut self.entropy,
        )?;
        Ok(self.took(outcome))
    }

    fn lets_go(&mut self, account: &str, board: &str) -> Result<Value, Error> {
        self.let_go_of(account, ("trello", board))
    }

    fn let_go_of(&mut self, account: &str, (tool, board): (&str, &str)) -> Result<Value, Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), tool, board);
        let outcome = let_go(&mut self.state, Some(&is(account)), of, now)?;
        Ok(self.took(outcome))
    }

    /// Lets go of the board, and brings it once more when that is done.
    fn brings_anew(&mut self, bringing: &Bringing) -> Value {
        self.lets_go("dana", &bringing.boards[0].board).unwrap();
        self.is_done(&bringing.boards[0].board, Stage::Leaving, BTreeMap::new());
        self.brings("dana", bringing).unwrap()["people"].clone()
    }

    fn is_done(&mut self, board: &str, was: Stage, goes: BTreeMap<String, String>) -> bool {
        self.is_done_with(board, was, (goes, 22))
    }

    fn is_done_with(&mut self, board: &str, was: Stage, went: (BTreeMap<String, String>, usize)) -> bool {
        let (now, team) = (self.now(), self.team.clone());
        let outcome = done(&mut self.state, (&team, CONNECTION, board), was, went, now);
        self.took(outcome)["done"] == true
    }

    /// What the team is told of a board: what happened, by whom, and how many work items are here from it.
    fn told(&self, board: &str) -> Option<(Happened, &str, usize)> {
        let told = self.state.teams[&self.team].told.get(board)?;
        assert_eq!((told.tool.as_str(), told.name.as_str()), ("trello", "Ferry app"));
        Some((told.is, &told.by, told.items))
    }

    fn stage(&self, board: &str) -> Option<Stage> {
        let team = &self.state.teams[&self.team];
        team.follows(CONNECTION, board).map(|followed| followed.is)
    }
}

#[test]
fn a_board_is_on_its_way_then_here_then_let_go_of() {
    let (mut rig, dana, sam) = Rig::with_trello();
    let sams = rig.person(&sam).unwrap();
    let all = vec![known("m1", "Mira Lund", ""), known("m2", "S. Okafor", &sams)];
    let bringing = rig.bringing("b1", all);
    let people = rig.brings("dana", &bringing).unwrap()["people"].clone();
    // The owner said who one of them is, and the other is somebody who is not here yet.
    assert_eq!(people["m2"], json!(sams));
    assert!(!shown(&rig, &sams).1);
    assert_eq!(
        shown(&rig, people["m1"].as_str().unwrap()),
        named("Mira Lund", true)
    );
    let team = &rig.state.teams[&rig.team];
    let followed = team.follows(CONNECTION, "b1").unwrap();
    assert_eq!(
        (&followed.by, &followed.goes, followed.is),
        (&rig.person(&dana).unwrap(), &goes("next"), Stage::Arriving)
    );

    // A second press changes nothing, whoever it says that somebody is.
    let entries = rig.log.len();
    let mut again = bringing.clone();
    again.people[0].is = Some(sams.clone());
    assert_eq!(rig.brings("dana", &again).unwrap(), json!({"is": "arriving"}));
    assert_eq!(rig.log.len(), entries);

    assert!(rig.is_done("b1", Stage::Arriving, goes("later")));
    assert_eq!(rig.stage("b1"), Some(Stage::Here));
    assert_eq!(rig.brings("dana", &again).unwrap(), json!({"is": "here"}));
    let team = &rig.state.teams[&rig.team];
    let followed = team.follows(CONNECTION, "b1").unwrap();
    assert_eq!(followed.goes, goes("later"));
    // How it was shown is of no use once it is here.
    assert!(followed.made.is_empty() && !followed.instead && followed.empty.is_empty());
    assert!(
        !rig.is_done("b1", Stage::Arriving, goes("next")),
        "it is here already"
    );

    rig.lets_go("dana", "b1").unwrap();
    assert_eq!(rig.stage("b1"), Some(Stage::Leaving));
    assert_eq!(reason(&rig.brings("dana", &bringing).unwrap_err()), "leaving");
    assert!(rig.is_done("b1", Stage::Leaving, BTreeMap::new()));
    assert!(rig.state.teams[&rig.team].connections.is_empty());
    let entries = rig.log.len();
    rig.lets_go("dana", "b1").unwrap();
    assert_eq!(rig.log.len(), entries, "it is gone already");
    rig.done();
}

/// What the owner says while the server is at work stands: an arrival that is let go of never becomes one that is here.
#[test]
fn a_board_that_is_let_go_of_on_its_way_does_not_arrive() {
    let (mut rig, ..) = Rig::with_trello();
    let bringing = rig.bringing("b1", Vec::new());
    rig.brings("dana", &bringing).unwrap();
    rig.lets_go("dana", "b1").unwrap();
    assert!(!rig.is_done("b1", Stage::Arriving, goes("next")));
    assert_eq!(rig.stage("b1"), Some(Stage::Leaving));
    rig.done();
}

/// A board that was let go of before its first card is one that nobody has heard of, and comes for the first time after that.
#[test]
fn of_a_board_that_never_came_the_team_is_told_nothing() {
    let (mut rig, dana, _) = Rig::with_trello();
    let dana = rig.person(&dana).unwrap();
    let bringing = rig.bringing("b1", Vec::new());
    rig.brings("dana", &bringing).unwrap();
    rig.lets_go("dana", "b1").unwrap();
    assert!(rig.is_done_with("b1", Stage::Leaving, (BTreeMap::new(), 0)));
    assert_eq!((rig.stage("b1"), rig.told("b1")), (None, None));
    rig.brings("dana", &bringing).unwrap();
    assert!(rig.is_done_with("b1", Stage::Arriving, (goes("next"), 0)));
    assert_eq!(rig.told("b1"), Some((Happened::Came, dana.as_str(), 0)));
    // One that is empty came all the same, and is let go of.
    rig.lets_go("dana", "b1").unwrap();
    assert!(rig.is_done_with("b1", Stage::Leaving, (BTreeMap::new(), 0)));
    assert_eq!(rig.told("b1"), Some((Happened::LetGo, dana.as_str(), 0)));
    rig.done();
}

/// The team is told the last thing that happened to a board, once the server is through with it, and one thing of each.
#[test]
fn of_each_board_the_team_is_told_what_happened_last() {
    let (mut rig, dana, _) = Rig::with_trello();
    let dana = rig.person(&dana).unwrap();
    let bringing = rig.bringing("b1", Vec::new());
    rig.brings("dana", &bringing).unwrap();
    assert_eq!(rig.told("b1"), None);
    for (was, is) in [
        (Stage::Arriving, Happened::Came),
        (Stage::Leaving, Happened::LetGo),
        (Stage::Arriving, Happened::CameAgain),
        (Stage::Leaving, Happened::LetGo),
    ] {
        let before = rig.told("b1").map(|(is, ..)| is);
        match (was, before) {
            (Stage::Leaving, _) => drop(rig.lets_go("dana", "b1").unwrap()),
            (_, Some(_)) => drop(rig.brings("dana", &bringing).unwrap()),
            _ => {}
        }
        assert_eq!(rig.told("b1").map(|(is, ..)| is), before, "it is not done yet");
        assert!(rig.is_done("b1", was, goes("next")));
        assert_eq!(rig.told("b1"), Some((is, dana.as_str(), 22)));
    }
    // It is kept without the connection, and for the last ten boards.
    for nth in 0..10 {
        let board = format!("c{nth}");
        let bringing = rig.bringing(&board, Vec::new());
        rig.brings("dana", &bringing).unwrap();
        assert!(rig.is_done(&board, Stage::Arriving, goes("next")));
    }
    assert_eq!(rig.told("b1"), None);
    assert_eq!(rig.state.teams[&rig.team].told.len(), 10);
    rig.done();
}

#[test]
fn a_team_follows_one_workspace_until_the_last_board_of_it_is_gone() {
    let (mut rig, ..) = Rig::with_trello();
    for board in ["b1", "b2"] {
        let bringing = rig.bringing(board, Vec::new());
        rig.brings("dana", &bringing).unwrap();
        assert!(rig.is_done(board, Stage::Arriving, goes("next")));
    }
    let another = Bringing {
        connection: "00000000000000ff".to_owned(),
        workspace: "w2".to_owned(),
        workspace_name: "Quay".to_owned(),
        ..rig.bringing("b3", vec![known("m9", "Jonas Beck", "")])
    };
    for board in ["b1", "b2"] {
        let refused = rig.brings("dana", &another).unwrap_err();
        assert_eq!(reason(&refused), "another_workspace");
        assert!(refused.message.contains(HARBOUR), "{}", refused.message);
        rig.lets_go("dana", board).unwrap();
        assert!(rig.is_done(board, Stage::Leaving, BTreeMap::new()));
    }
    rig.brings("dana", &another).unwrap();
    assert_eq!(
        rig.state.teams[&rig.team]
            .connected("trello")
            .unwrap()
            .1
            .workspace,
        "w2"
    );
    rig.done();
}

/// A team follows ten spaces of Jira at most, each of which came by a press of its own. One of them that is brought again is none more, and for
/// one that it lets go of another can come.
#[test]
fn a_team_follows_ten_spaces_of_jira_and_no_more() {
    let (mut rig, ..) = Rig::with_trello();
    rig.turn_of(&JIRA, true);
    let space = |rig: &Rig, nth: usize| {
        let id = (10_041 + nth).to_string();
        Bringing {
            tool: "jira",
            boards: vec![Brought {
                space: Some(connections::Space::default()),
                ..brought(&id)
            }],
            ..rig.bringing(&id, Vec::new())
        }
    };
    for nth in 0..10 {
        let one = space(&rig, nth);
        rig.brings("dana", &one).unwrap();
    }
    let (again, more) = (space(&rig, 3), space(&rig, 10));
    rig.brings("dana", &again).unwrap();
    let refused = rig.brings("dana", &more).unwrap_err();
    assert_eq!(reason(&refused), "too_many_boards");
    assert_eq!(
        refused.message,
        "A team can follow 10 spaces of Jira. Let go of one before you bring another."
    );
    rig.let_go_of("dana", ("jira", "10041")).unwrap();
    rig.is_done("10041", Stage::Leaving, BTreeMap::new());
    rig.brings("dana", &more).unwrap();
}

/// Each tool has a switch of its own, and a team follows one tool at a time.
#[test]
fn a_team_follows_one_tool_and_each_has_its_own_switch() {
    let (mut rig, ..) = Rig::with_trello();
    let board = rig.bringing("b1", Vec::new());
    let its = connections::Space {
        versions: true,
        dropped: ["10105".to_owned()].into(),
        same: ["10041".to_owned()].into(),
        ..connections::Space::default()
    };
    let space = Bringing {
        tool: "jira",
        boards: vec![Brought {
            space: Some(its.clone()),
            ..brought("10041")
        }],
        connection: "00000000000000ff".to_owned(),
        ..rig.bringing("10041", Vec::new())
    };
    assert_eq!(reason(&rig.brings("dana", &space).unwrap_err()), "not_on");
    rig.turn_of(&JIRA, true);
    for (first, then, says) in [(&board, &space, "Trello"), (&space, &board, "Jira")] {
        rig.brings("dana", first).unwrap();
        let refused = rig.brings("dana", then).unwrap_err();
        assert_eq!(reason(&refused), "another_tool");
        let end = format!("A team can follow only one tool, and yours follows {says}.");
        assert!(refused.message.ends_with(&end), "{}", refused.message);
        let first_board = &first.boards[0].board;
        rig.let_go_of("dana", (first.tool, first_board)).unwrap();
        let of = (
            first.team_ref.as_str(),
            first.connection.as_str(),
            first_board.as_str(),
        );
        let team = &rig.state.teams[&rig.team];
        let followed = team.follows(&first.connection, first_board).unwrap();
        assert_eq!(followed.space.as_ref(), (first.tool == "jira").then_some(&its));
        let (now, went) = (rig.now(), (BTreeMap::new(), 0));
        let outcome = done(&mut rig.state, of, Stage::Leaving, went, now);
        rig.took(outcome);
    }
    rig.turn(false);
    rig.brings("dana", &space).unwrap();
    rig.turn_of(&JIRA, false);
    let refused = rig.let_go_of("dana", ("jira", "10041")).unwrap_err();
    assert_eq!(reason(&refused), "not_on");
    rig.done();
}

/// A space of Jira is written to once its owner has said where work goes there when it ends here, and that is so as they said it is. Another
/// choice is the same yes: what was written here before it goes as it would have.
#[test]
fn what_ends_goes_where_the_owner_of_a_space_says() {
    let (mut rig, ..) = Rig::with_trello();
    rig.turn_of(&JIRA, true);
    let space = Bringing {
        tool: "jira",
        boards: vec![Brought {
            space: Some(connections::Space {
                dropped: ["10105".to_owned()].into(),
                ..connections::Space::default()
            }),
            ..brought("10041")
        }],
        ..rig.bringing("10041", Vec::new())
    };
    rig.brings("dana", &space).unwrap();
    let of = (space.team_ref.as_str(), space.connection.as_str(), "10041");
    let (now, went) = (rig.now(), (BTreeMap::new(), 0));
    let outcome = done(&mut rig.state, of, Stage::Arriving, went, now);
    rig.took(outcome);
    let ends = |done: &str, dropped: Option<&str>| EndsGoTo {
        done: done.to_owned(),
        dropped: dropped.map(str::to_owned),
        new_as: Some("10001".to_owned()),
    };
    let writes = |rig: &mut Rig, is_on: bool, ends: Option<&EndsGoTo>| {
        let (now, team) = (rig.now(), rig.team.clone());
        let of = (team.as_str(), "jira", "10041");
        let who = is("dana");
        let outcome =
            connections::write_back(&mut rig.state, Some(&who), of, ((is_on, false), None, ends), now)?;
        rig.took(outcome);
        let followed = rig.state.teams[&rig.team]
            .follows(&space.connection, "10041")
            .unwrap();
        let its = followed.space.clone().unwrap();
        Ok::<_, Error>((
            followed.writes.as_ref().map(|writes| writes.since),
            its.done_to,
            its.dropped_to,
        ))
    };
    for wrong in [
        None,
        Some(ends("10105", None)),
        Some(ends("10104", Some("10104"))),
    ] {
        let refused = writes(&mut rig, true, wrong.as_ref()).unwrap_err();
        assert_eq!(refused.code.as_str(), "invalid_input");
    }
    let to = |id: &str| Some(id.to_owned());
    let (since, done, dropped) = writes(&mut rig, true, Some(&ends("10104", Some("10105")))).unwrap();
    assert!(since.is_some());
    assert_eq!((done, dropped), (to("10104"), to("10105")));
    let other = writes(&mut rig, true, Some(&ends("10109", None))).unwrap();
    assert_eq!(other, (since, to("10109"), None));
    // To name nothing yet for dropped work is a word of its own.
    let (_, _, dropped) = writes(&mut rig, true, Some(&ends("10104", Some("")))).unwrap();
    assert_eq!(dropped, to(""));
    writes(&mut rig, true, Some(&ends("10109", None))).unwrap();
    // The switch for the files speaks of Trello alone, and is no yes to files for a space.
    for is_on in [false, true] {
        assert_eq!(rig.has_files(is_on, &["10041"])["goes_to"], Value::Null);
        let followed = rig.state.teams[&rig.team]
            .follows(&space.connection, "10041")
            .unwrap();
        assert!(followed.writes.is_some() && followed.gives.is_none());
    }
    // The type that new work gets there is proposed with the first word and chosen by itself. To choose one turns nothing on, or off.
    let new_work = |rig: &mut Rig, is_on: Option<bool>, new_as: Option<&str>| {
        let (now, team) = (rig.now(), rig.team.clone());
        let of = (team.as_str(), "jira", "10041");
        let who = is("dana");
        let outcome = connections::new_work(&mut rig.state, Some(&who), of, (is_on, new_as), now)?;
        rig.took(outcome);
        let followed = rig.state.teams[&rig.team]
            .follows(&space.connection, "10041")
            .unwrap();
        let new_as = followed.space.clone().unwrap().new_as;
        Ok::<_, Error>((followed.new_work.is_some(), new_as))
    };
    for (is_on, new_as, then) in [
        (None, Some("10004"), (false, "10004")),
        (Some(true), None, (true, "10004")),
        (None, Some("10002"), (true, "10002")),
        (Some(false), None, (false, "10002")),
    ] {
        let now = new_work(&mut rig, is_on, new_as).unwrap();
        assert_eq!(now, (then.0, to(then.1)), "{is_on:?} {new_as:?}");
    }
    // A server that forgot all three, as after one that does not know them: to choose a status chooses no type while new work goes there.
    for (is_on, then) in [(true, None), (false, to("10001"))] {
        new_work(&mut rig, Some(is_on), Some("10002")).unwrap();
        let team = rig.state.teams.get_mut(&rig.team).unwrap();
        let its = team.connections.get_mut(&space.connection).unwrap();
        let its = its.boards.get_mut("10041").unwrap().space.as_mut().unwrap();
        (its.done_to, its.dropped_to, its.new_as) = (None, None, None);
        writes(&mut rig, true, Some(&ends("10104", Some("")))).unwrap();
        assert_eq!(new_work(&mut rig, None, None).unwrap(), (is_on, then));
    }
    new_work(&mut rig, None, Some("10002")).unwrap();
    // Where else finished work goes is another word, and leaves the type as it is.
    writes(&mut rig, true, Some(&ends("10104", None))).unwrap();
    assert_eq!(new_work(&mut rig, None, None).unwrap(), (false, to("10002")));
    assert_eq!(writes(&mut rig, false, None).unwrap().0, None);
    let refused = new_work(&mut rig, None, Some("10004")).unwrap_err();
    assert_eq!(refused.details["reason"], "not_written");

    rig.done();
}

/// An owner brings a workspace by one press. What they left there is not asked of them again, and a board that is made later waits for one
/// of them, by its name alone, until they bring it or leave it there.
#[test]
fn of_a_whole_workspace_a_later_board_waits_for_an_owner() {
    let (mut rig, _, sam) = Rig::with_trello();
    rig.lets_in(&sam, "kim");
    let at = |id: &str| Named {
        id: id.to_owned(),
        name: format!("Board {id}"),
        link: String::new(),
    };
    let sees = |rig: &mut Rig, ids: &[&str]| {
        let (now, team) = (rig.now(), rig.team.clone());
        let there: Vec<Named> = ids.iter().map(|id| at(id)).collect();
        let entries = rig.log.len();
        let outcome = connections::sees(&mut rig.state, (&team, CONNECTION), &there, now);
        rig.took(outcome);
        rig.log.len() - entries
    };
    let wait = |rig: &Rig| -> Vec<(String, bool)> {
        let had = &rig.state.teams[&rig.team].connections[CONNECTION];
        let others = had.others.iter();
        others.map(|(id, one)| (id.clone(), one.left.is_none())).collect()
    };
    let of = |id: &str, waits: bool| (id.to_owned(), waits);

    // One board alone is no workspace: nobody is told of another.
    let mut first = rig.bringing("b1", Vec::new());
    rig.brings("dana", &first).unwrap();
    rig.is_done("b1", Stage::Arriving, goes("next"));
    assert!(!rig.its().anew);
    assert_eq!(sees(&mut rig, &["b1", "b2"]), 0);
    rig.lets_go("dana", "b1").unwrap();
    rig.is_done("b1", Stage::Leaving, BTreeMap::new());

    first.boards.push(brought("b2"));
    first.whole = Some(connections::Whole {
        added: "2026-12-30T07:00:00Z".to_owned(),
        boards: vec![at("b1"), at("b2"), at("b3")],
    });
    rig.brings("dana", &first).unwrap();
    assert_eq!(wait(&rig), [of("b3", false)]);
    for board in ["b1", "b2"] {
        let had = &rig.state.teams[&rig.team].connections[CONNECTION].boards[board];
        assert!(had.anew && had.together, "{board}");
        rig.is_done(board, Stage::Arriving, goes("next"));
    }
    let told = &rig.state.teams[&rig.team].told;
    let with = |board: &str| told[board].with.clone().unwrap();
    assert_eq!((with("b1"), with("b1").workspace.as_str()), (with("b2"), HARBOUR));

    // A new one waits, a name is followed, and nothing is written where nothing is another.
    assert_eq!(sees(&mut rig, &["b1", "b2", "b3"]), 0);
    assert_eq!(sees(&mut rig, &["b1", "b2", "b3", "b4", "b5"]), 1);
    assert_eq!(sees(&mut rig, &["b1", "b2", "b3", "b4", "b5"]), 0);
    assert_eq!(wait(&rig), [of("b3", false), of("b4", true), of("b5", true)]);

    // An owner leaves one there and brings the other.
    let leave = |rig: &mut Rig, who: &str| {
        let (now, team) = (rig.now(), rig.team.clone());
        let boards = ["b4".to_owned(), "b9".to_owned()].into();
        let left = connections::leave(&mut rig.state, Some(&is(who)), (&team, "trello"), &boards, now);
        left.map(|outcome| rig.took(outcome))
    };
    assert_eq!(reason(&leave(&mut rig, "kim").unwrap_err()), "not_owner");
    leave(&mut rig, "dana").unwrap();
    rig.brings("dana", &rig.bringing("b5", Vec::new())).unwrap();
    assert_eq!(wait(&rig), [of("b3", false), of("b4", false)]);

    // One that was closed there and is opened again is a new one. One that was let go of is not.
    sees(&mut rig, &["b1", "b2", "b4"]);
    sees(&mut rig, &["b1", "b2", "b3", "b4"]);
    assert_eq!(wait(&rig), [of("b3", true), of("b4", false)]);
    rig.lets_go("dana", "b2").unwrap();
    rig.is_done("b2", Stage::Leaving, BTreeMap::new());
    sees(&mut rig, &["b1", "b2", "b3", "b4"]);
    assert_eq!(wait(&rig), [of("b2", false), of("b3", true), of("b4", false)]);

    // The account was taken out of the workspace and added again. Whoever takes a board back has later ones wait again as well.
    let again = "2026-12-31T07:00:00Z".to_owned();
    let takes = |rig: &mut Rig| {
        let (now, team) = (rig.now(), rig.team.clone());
        let of = (team.as_str(), "trello", "b1");
        let taken =
            connections::take_again(&mut rig.state, Some(&is("dana")), of, (&again, Some(&again)), now);
        rig.took(taken.unwrap());
        rig.state.teams[&rig.team].connections[CONNECTION].whole.clone()
    };
    assert_eq!(takes(&mut rig), Some(again.clone()));
    let entries = rig.log.len();
    takes(&mut rig);
    assert_eq!(rig.log.len(), entries, "it is so already");
    rig.done();
}

/// However many boards come by one press, each of them is told of, and together they are one of the ten.
#[test]
fn what_came_by_one_press_is_kept_together() {
    let (mut rig, _, _) = Rig::with_trello();
    let ids: Vec<String> = (0..14).map(|nth| format!("b{nth:02}")).collect();
    let mut all = rig.bringing(&ids[0], Vec::new());
    all.boards = ids.iter().map(|id| brought(id)).collect();
    rig.brings("dana", &all).unwrap();
    for id in &ids {
        assert!(rig.is_done(id, Stage::Arriving, goes("next")));
    }
    let told = |rig: &Rig| rig.state.teams[&rig.team].told.len();
    assert_eq!(told(&rig), 14);
    for nth in 0..10 {
        rig.clock += 1;
        let board = format!("c{nth}");
        rig.brings("dana", &rig.bringing(&board, Vec::new())).unwrap();
        assert!(rig.is_done(&board, Stage::Arriving, goes("next")));
        assert_eq!(told(&rig), if nth == 9 { 10 } else { 15 + nth });
    }
    rig.done();
}

/// Said for a board that the account is on by itself, the yes stands on that: it ends when the account is taken off there.
#[test]
fn a_yes_stands_on_how_the_account_is_on_the_board_then() {
    let (mut rig, _, _) = Rig::with_trello();
    rig.brings("dana", &rig.bringing(BOARD, Vec::new())).unwrap();
    rig.is_done(BOARD, Stage::Arriving, goes("next"));
    let writes = |rig: &mut Rig, is_on: bool, stands: Option<&str>| {
        let (now, team) = (rig.now(), rig.team.clone());
        let of = (team.as_str(), TRELLO.name, BOARD);
        let said = connections::write_back(
            &mut rig.state,
            Some(&is("dana")),
            of,
            ((is_on, false), stands, None),
            now,
        );
        rig.took(said.unwrap());
        rig.its().added.clone()
    };
    let before = rig.its().added.clone();
    assert_eq!(writes(&mut rig, true, None), before);
    assert_eq!(writes(&mut rig, false, Some("2026-12-31T08:00:00Z")), before);
    assert_eq!(
        writes(&mut rig, true, Some("2026-12-31T08:00:00Z")),
        "2026-12-31T08:00:00Z"
    );
    rig.done();
}

#[test]
fn only_the_owner_brings_a_board_or_lets_go_of_one_and_only_where_it_is_on() {
    let (mut rig, _, sam) = Rig::with_trello();
    rig.lets_in(&sam, "kim");
    let bringing = rig.bringing("b1", vec![known("m1", "Mira Lund", "")]);
    let entries = rig.log.len();
    assert_eq!(reason(&rig.brings("kim", &bringing).unwrap_err()), "not_owner");
    assert_eq!(reason(&rig.lets_go("kim", "b1").unwrap_err()), "not_owner");
    assert_eq!(
        rig.brings("nobody", &bringing).unwrap_err().code,
        Code::Unauthenticated
    );
    let elsewhere = Bringing {
        team_ref: "another-team".to_owned(),
        ..bringing.clone()
    };
    assert_eq!(
        rig.brings("dana", &elsewhere).unwrap_err().code,
        Code::Unauthorized
    );
    assert_eq!(rig.log.len(), entries);
    rig.turn(false);
    let entries = rig.log.len();
    assert_eq!(reason(&rig.brings("dana", &bringing).unwrap_err()), "not_on");
    assert_eq!(reason(&rig.lets_go("dana", "b1").unwrap_err()), "not_on");
    assert_eq!(rig.log.len(), entries);
    rig.done();
}

/// The owner says that somebody is another person than they were known as: they are one then, with the work of both.
#[test]
fn whom_the_owner_says_somebody_is_they_are() {
    let (mut rig, _, sam) = Rig::with_trello();
    let sams = rig.person(&sam).unwrap();
    let mut bringing = rig.bringing("b1", vec![known("m2", "S. Okafor", "")]);
    let first = rig.brings("dana", &bringing).unwrap()["people"]["m2"].clone();
    assert_ne!(first, json!(sams));
    bringing.people = vec![known("m2", "S. Okafor", &sams)];
    assert_eq!(rig.brings_anew(&bringing)["m2"], json!(sams));
    let people = &rig.state.teams[&rig.team].people;
    assert_eq!(people.now(first.as_str().unwrap()), sams);
    assert!(!shown(&rig, &sams).1);
    bringing.people[0].is = None;
    assert_eq!(rig.brings_anew(&bringing)["m2"], json!(sams));
    rig.done();
}

/// The owner's word that somebody there is nobody of the team stands over a match that was made before.
#[test]
fn somebody_who_was_matched_wrongly_is_somebody_else_again() {
    let (mut rig, _, sam) = Rig::with_trello();
    let sams = rig.person(&sam).unwrap();
    let mut brings = |is: Option<&str>| {
        let known = Known {
            is: is.map(str::to_owned),
            ..known("m2", "S. Okafor", "")
        };
        let bringing = rig.bringing("b1", vec![known]);
        rig.brings_anew(&bringing)["m2"].as_str().unwrap().to_owned()
    };
    assert_eq!(brings(Some(&sams)), sams);
    // Nothing said: they are who they were.
    assert_eq!(brings(None), sams);
    let another = brings(Some(""));
    assert_ne!(another, sams);
    assert_eq!(
        [None, Some("")].map(&mut brings),
        [another.clone(), another.clone()]
    );
    assert_eq!(shown(&rig, &another), named("S. Okafor", true));
    assert!(!shown(&rig, &sams).1);
    rig.done();
}

const BOARD: &str = "b1";

impl Rig {
    fn finds(&mut self, found: &Found) {
        let (now, team) = (self.now(), self.team.clone());
        let outcome = connections::found(&mut self.state, (&team, CONNECTION, BOARD), found, now);
        self.took(outcome);
    }

    fn meets(&mut self, name: &str) {
        let (now, team) = (self.now(), self.team.clone());
        let one = Known {
            is: None,
            ..known("t9", name, "")
        };
        let of = (team.as_str(), CONNECTION, BOARD);
        let outcome = connections::meet(&mut self.state, of, &[one], now, &mut self.entropy);
        self.took(outcome);
    }

    fn pauses(&mut self, account: &str, is_paused: bool) -> Result<(), Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), TRELLO.name, BOARD);
        let outcome = connections::pause(&mut self.state, Some(&is(account)), of, is_paused, now)?;
        self.took(outcome);
        Ok(())
    }

    fn takes_again(&mut self, account: &str, added: &str) -> Result<(), Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), TRELLO.name, BOARD);
        let outcome = connections::take_again(&mut self.state, Some(&is(account)), of, (added, None), now)?;
        self.took(outcome);
        Ok(())
    }

    fn writes(&mut self, account: &str, is_on: bool) -> Result<(), Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), TRELLO.name, BOARD);
        let outcome = connections::write_back(
            &mut self.state,
            Some(&is(account)),
            of,
            ((is_on, true), None, None),
            now,
        )?;
        self.took(outcome);
        Ok(())
    }

    fn new_work(&mut self, account: &str, board: &str, is_on: bool) -> Result<(), Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), TRELLO.name, board);
        let outcome =
            connections::new_work(&mut self.state, Some(&is(account)), of, (Some(is_on), None), now)?;
        self.took(outcome);
        Ok(())
    }

    /// Turns the files on for the team or off, by its owner, who was told of `goes_to`. The answer has the switch.
    fn has_files(&mut self, is_on: bool, goes_to: &[&str]) -> Value {
        let now = self.now();
        let is_for = is_on.then_some(For::Everybody);
        let goes_to = goes_to.iter().map(|id| (*id).to_owned()).collect();
        let act = Act::Trial(self.team.clone(), FILES.name.to_owned(), is_for, goes_to);
        let outcome =
            brigade_core::access::act(&mut self.state, Some(&is("dana")), &act, now, &mut self.entropy)
                .unwrap();
        let all = outcome.result["trials"].as_array().unwrap();
        let its = all.iter().find(|one| one["name"] == "files").unwrap().clone();
        self.took(outcome);
        its
    }

    fn says_of_files(&mut self, says: FilesSay) -> Option<Timestamp> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), TRELLO.name, BOARD);
        let outcome = connections::files_come(&mut self.state, Some(&is("dana")), of, says, now).unwrap();
        self.took(outcome);
        self.gives()
    }

    /// Since when a file that is added here goes to the board there.
    fn gives(&self) -> Option<Timestamp> {
        self.its().gives.as_ref().map(|gives| gives.since)
    }

    fn its(&self) -> &Followed {
        self.state.teams[&self.team].follows(CONNECTION, BOARD).unwrap()
    }

    fn with_a_board_here() -> (Self, Member, Member) {
        let (mut rig, dana, sam) = Self::with_trello();
        let bringing = rig.bringing(BOARD, Vec::new());
        rig.brings("dana", &bringing).unwrap();
        rig.is_done(BOARD, Stage::Arriving, goes("next"));
        (rig, dana, sam)
    }
}

fn cut(cut: Option<Cut>) -> Found {
    Found {
        cut: Some(cut),
        ..Found::default()
    }
}

#[test]
fn a_board_that_the_account_was_taken_off_waits_for_the_owner() {
    let (mut rig, _, sam) = Rig::with_a_board_here();
    assert_eq!((&rig.its().cut, &rig.its().paused), (&None, &None));
    rig.finds(&cut(Some(Cut::TakenOff)));
    let had = rig.its().cut.clone().unwrap();
    assert_eq!(had.is, Cut::TakenOff);
    // Added again it waits still, and since when stays.
    rig.finds(&cut(Some(Cut::AddedAgain)));
    let now = rig.its().cut.clone().unwrap();
    assert_eq!((now.is, now.since), (Cut::AddedAgain, had.since));

    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert!(rig.takes_again("sam", "2026-12-31T08:00:00Z").is_err());
    rig.takes_again("dana", "2026-12-31T08:00:00Z").unwrap();
    assert_eq!(
        (&rig.its().cut, rig.its().added.as_str()),
        (&None, "2026-12-31T08:00:00Z")
    );

    // One that was closed goes on when it is opened there, and nobody takes it again.
    rig.finds(&cut(Some(Cut::Closed)));
    rig.takes_again("dana", "x").unwrap();
    assert_eq!(rig.its().cut.as_ref().unwrap().is, Cut::Closed);
    rig.finds(&cut(None));
    assert_eq!(
        (&rig.its().cut, rig.its().added.as_str()),
        (&None, "2026-12-31T08:00:00Z")
    );
}

#[test]
fn only_the_owner_pauses_a_board_and_has_it_go_on() {
    let (mut rig, _, sam) = Rig::with_a_board_here();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert!(rig.pauses("sam", true).is_err());
    rig.pauses("dana", true).unwrap();
    let paused = rig.its().paused.clone().unwrap();
    rig.pauses("dana", true).unwrap();
    assert_eq!(rig.its().paused.as_ref(), Some(&paused), "once");
    rig.pauses("dana", false).unwrap();
    assert_eq!(rig.its().paused, None);
    rig.turn(false);
    assert!(rig.pauses("dana", true).is_err());
}

#[test]
fn only_the_owner_has_what_is_written_here_go_there() {
    let (mut rig, _, sam) = Rig::with_a_board_here();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert_eq!(rig.its().writes, None, "nobody has it who did not ask for it");
    assert!(rig.writes("sam", true).is_err());
    rig.writes("dana", true).unwrap();
    let said = rig.its().writes.clone().unwrap();
    rig.writes("dana", true).unwrap();
    assert_eq!(rig.its().writes.as_ref(), Some(&said), "once");
    // A pause is no end of it, and a board that is taken back is one that other people can be on.
    rig.pauses("dana", true).unwrap();
    rig.pauses("dana", false).unwrap();
    assert_eq!(rig.its().writes.as_ref(), Some(&said));
    rig.finds(&cut(Some(Cut::AddedAgain)));
    rig.takes_again("dana", "2026-12-31T08:00:00Z").unwrap();
    assert_eq!(rig.its().writes, None);
    rig.writes("dana", true).unwrap();
    rig.writes("dana", false).unwrap();
    assert_eq!(rig.its().writes, None);
    // One that is brought anew begins without.
    rig.writes("dana", true).unwrap();
    rig.lets_go("dana", BOARD).unwrap();
    assert!(rig.writes("dana", true).is_err());
    rig.is_done(BOARD, Stage::Leaving, BTreeMap::new());
    let bringing = rig.bringing(BOARD, Vec::new());
    rig.brings("dana", &bringing).unwrap();
    rig.is_done(BOARD, Stage::Arriving, goes("next"));
    assert_eq!(rig.its().writes, None);
}

#[test]
fn new_work_goes_there_on_a_second_word_of_the_owner() {
    let (mut rig, _, sam) = Rig::with_a_board_here();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let why = |refused: Result<(), Error>| refused.unwrap_err().details["reason"].clone();
    assert_eq!(why(rig.new_work("dana", BOARD, true)), "not_written");
    rig.writes("dana", true).unwrap();
    assert_eq!(rig.its().new_work, None, "the first word is none for new work");
    assert!(rig.new_work("sam", BOARD, true).is_err());
    rig.new_work("dana", BOARD, true).unwrap();
    let said = rig.its().new_work.clone().unwrap();
    rig.new_work("dana", BOARD, true).unwrap();
    assert_eq!(rig.its().new_work.as_ref(), Some(&said), "once");
    // A work item has one card, so new work goes to one board: the last one that its owner said.
    let mut second = rig.its().clone();
    second.new_work = None;
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    let had = team.connections.get_mut(CONNECTION).unwrap();
    had.boards.insert("b2".to_owned(), second);
    rig.new_work("dana", "b2", true).unwrap();
    assert_eq!(rig.its().new_work, None);
    assert!(rig.its().writes.is_some());
    rig.new_work("dana", "b2", false).unwrap();
    // It ends with the first word, and a new one does not bring it back.
    rig.new_work("dana", BOARD, true).unwrap();
    rig.writes("dana", false).unwrap();
    assert_eq!(rig.its().new_work, None);
    rig.writes("dana", true).unwrap();
    assert_eq!(rig.its().new_work, None);
    rig.new_work("dana", BOARD, true).unwrap();
    rig.finds(&cut(Some(Cut::AddedAgain)));
    rig.takes_again("dana", "2026-12-31T08:00:00Z").unwrap();
    assert_eq!(rig.its().new_work, None);
    rig.lets_go("dana", BOARD).unwrap();
    assert_eq!(why(rig.new_work("dana", BOARD, true)), "not_followed");
}

#[test]
fn of_two_teams_that_follow_one_board_one_writes_there() {
    let (mut rig, _, _) = Rig::with_a_board_here();
    let mut other = rig.state.teams[&rig.team].clone();
    let had = other.connections.get_mut(CONNECTION).unwrap();
    let since = Since {
        is: "p9".to_owned(),
        since: rig.now(),
    };
    had.boards.get_mut(BOARD).unwrap().writes = Some(since.clone());
    other.team_ref = "f".repeat(32);
    let others = other.team_ref.clone();
    rig.state.teams.insert(others.clone(), other);
    let refused = |rig: &mut Rig| {
        let error = rig.writes("dana", true).unwrap_err();
        assert_eq!(error.details["reason"], "another_team_writes");
    };
    refused(&mut rig);
    // What the account does there is the other team's doing while that lasts, and stays so.
    let team = rig.team.clone();
    let for_others =
        |rig: &Rig, team: &str| connections::written_for_others(&rig.state, team, TRELLO.name, BOARD);
    assert_eq!(for_others(&rig, &team), [(since.since, None)]);
    // One that waits goes on, and one whose board is cut off has nothing there that could write: its yes ends with that of another,
    // so that there are never two when its board is read again.
    let theirs = |rig: &mut Rig, sets: &dyn Fn(&mut Followed)| {
        let of = rig.state.teams.get_mut(&others).unwrap();
        let had = of.connections.get_mut(CONNECTION).unwrap();
        sets(had.boards.get_mut(BOARD).unwrap());
    };
    let paused = since.clone();
    theirs(&mut rig, &|board| board.paused = Some(paused.clone()));
    refused(&mut rig);
    let at = since.since;
    theirs(&mut rig, &|board| {
        board.cut = Some(Since {
            is: Cut::MovedAway,
            since: at,
        });
    });
    rig.writes("dana", true).unwrap();
    let followed = rig.state.teams[&others].follows(CONNECTION, BOARD).unwrap();
    assert_eq!((&followed.writes, followed.wrote.len()), (&None, 1));
    assert_eq!(for_others(&rig, &team), [(at, Some(followed.wrote[0].until))]);
    assert_eq!(for_others(&rig, &others).len(), 1);
    // Right after the one wrote, nothing goes for the other yet, and that while is neither's.
    theirs(&mut rig, &|board| {
        board.wrote[0].until = at;
        board.cut = None;
    });
    let begins = |rig: &Rig| for_others(rig, &others)[0].0;
    assert_eq!(
        begins(&rig),
        at.plus_seconds(BETWEEN_TWO)
            .max(rig.its().writes.as_ref().unwrap().since)
    );
    let since = rig.its().writes.as_ref().unwrap().since;
    theirs(&mut rig, &|board| board.wrote[0].until = since);
    assert_eq!(begins(&rig), since.plus_seconds(BETWEEN_TWO));
    theirs(&mut rig, &|board| {
        board.wrote[0].until = at.minus_seconds(BETWEEN_TWO)
    });
    // What was written for a team that lets go of the board, also of one that wrote until then, is told from the other's all the same.
    rig.lets_go("dana", BOARD).unwrap();
    let ended = for_others(&rig, &others);
    assert!(ended.len() == 1 && ended[0].1.is_some(), "{ended:?}");
    rig.is_done(BOARD, Stage::Leaving, BTreeMap::new());
    assert_eq!(for_others(&rig, &others), ended);
    let bringing = rig.bringing(BOARD, Vec::new());
    rig.brings("dana", &bringing).unwrap();
    assert_eq!(for_others(&rig, &others), ended);
}

#[test]
fn whoever_is_new_there_is_known_as_nobody_of_the_team() {
    let (mut rig, _, _) = Rig::with_a_board_here();
    // Somebody of the same name as the owner is not the owner by that.
    rig.meets("dana");
    let people = &rig.state.teams[&rig.team].people;
    let theirs = |people: &brigade_core::people::People| {
        let mut all = people.persons.iter();
        let (id, person) = all
            .find(|(_, one)| one.elsewhere.iter().any(|of| of.is("trello", "t9")))
            .unwrap();
        (id.clone(), person.name.clone(), person.not_here)
    };
    let first = theirs(people);
    assert!(first.2);
    // Another name there is another name here, of the same person.
    rig.meets("Dana W");
    let then = theirs(&rig.state.teams[&rig.team].people);
    assert_eq!((then.0, then.1.as_str()), (first.0, "Dana W"));
    rig.finds(&Found {
        name: Some("Ferries".to_owned()),
        goes: Some(goes("doing")),
        cut: None,
    });
    assert_eq!(
        (rig.its().name.as_str(), &rig.its().goes),
        ("Ferries", &goes("doing"))
    );
}

impl Rig {
    fn is_here(&mut self, account: &str, member: &str, person: &str) -> Result<Value, Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), "trello", member);
        let browser = is(account);
        let outcome = connections::is_here(
            &mut self.state,
            Some(&browser),
            of,
            person,
            now,
            &mut self.entropy,
        )?;
        Ok(self.took(outcome))
    }
}

/// The owner puts right who somebody there is once the board is here, as often as they like. Nobody else does, and nobody becomes
/// somebody who is not in the team by it.
#[test]
fn a_wrong_match_is_put_right() {
    let (mut rig, dana, sam) = Rig::with_trello();
    let (danas, sams) = (rig.person(&dana).unwrap(), rig.person(&sam).unwrap());
    let all = vec![known("m1", "Mira Lund", ""), known("m2", "Kim Ortiz", &sams)];
    let bringing = rig.bringing("b1", all);
    assert_eq!(
        reason(&rig.is_here("dana", "m2", &danas).unwrap_err()),
        "not_here"
    );
    let people = rig.brings("dana", &bringing).unwrap()["people"].clone();
    let mira = people["m1"].as_str().unwrap().to_owned();
    assert_eq!(
        reason(&rig.is_here("dana", "m2", &danas).unwrap_err()),
        "not_here",
        "it is on its way"
    );
    assert!(rig.is_done("b1", Stage::Arriving, goes("next")));

    assert_eq!(
        reason(&rig.is_here("dana", "m9", &danas).unwrap_err()),
        "not_known"
    );
    for nobody in [mira.as_str(), "00000000000000ff"] {
        let refused = rig.is_here("dana", "m2", nobody).unwrap_err();
        assert_eq!(refused.code, brigade_core::error::Code::Conflict, "{nobody}");
    }
    let entries = rig.log.len();
    assert_eq!(
        rig.is_here("dana", "m2", &sams).unwrap(),
        json!({"person_id": sams})
    );
    assert_eq!(rig.log.len(), entries, "it is so already");

    let elsewhere = |rig: &Rig, person: &str| {
        let person = &rig.state.teams[&rig.team].people.persons[person];
        person
            .elsewhere
            .iter()
            .map(|one| one.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rig.is_here("dana", "m2", &danas).unwrap(),
        json!({"person_id": danas})
    );
    assert_eq!(
        (elsewhere(&rig, &sams), elsewhere(&rig, &danas)),
        (vec![], vec!["m2".to_owned()])
    );
    // Nobody of the team is somebody new, by the name they are shown by there and not by the one of whom they were taken for.
    let nobody = rig.is_here("dana", "m2", "").unwrap()["person_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(shown(&rig, &nobody), named("Kim Ortiz", true));
    assert_eq!(
        rig.is_here("dana", "m2", "").unwrap(),
        json!({"person_id": nobody})
    );
    // Once they are said to be somebody of the team they are one person with them, and can be parted from there again.
    assert_eq!(
        rig.is_here("dana", "m2", &sams).unwrap(),
        json!({"person_id": sams})
    );
    assert_eq!(rig.state.teams[&rig.team].people.now(&nobody), sams);
    let again = rig.is_here("dana", "m2", "").unwrap()["person_id"].clone();
    assert!(again != json!(nobody) && again != json!(sams));

    // One person here can be so many there, and whoever comes after that is left as they are.
    let more: Vec<_> = (10..18)
        .map(|nth| known(&format!("m{nth}"), &format!("No {nth}"), &danas))
        .collect();
    let bringing = rig.bringing("b2", more);
    rig.brings("dana", &bringing).unwrap();
    assert!(rig.is_done("b2", Stage::Arriving, goes("next")));
    assert_eq!(elsewhere(&rig, &danas).len(), 8);
    let entries = rig.log.len();
    assert_eq!(
        reason(&rig.is_here("dana", "m2", &danas).unwrap_err()),
        "too_many_people"
    );
    assert_eq!(rig.log.len(), entries);
    let bringing = rig.bringing("b3", vec![known("m2", "Kim Ortiz", &danas)]);
    assert_eq!(rig.brings("dana", &bringing).unwrap()["people"]["m2"], again);
    assert!(rig.is_done("b3", Stage::Arriving, goes("next")));

    let kim = rig.join("kim");
    let link = rig.open(&kim).unwrap();
    rig.sign_in("kim", Some(&link)).unwrap();
    assert_eq!(reason(&rig.is_here("kim", "m2", &sams).unwrap_err()), "not_owner");
    rig.turn(false);
    assert_eq!(reason(&rig.is_here("dana", "m2", &sams).unwrap_err()), "not_on");
    rig.done();
}

impl Rig {
    fn brings_past(&mut self, account: &str, cards: (usize, usize)) -> Result<Value, Error> {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), "trello", BOARD);
        let outcome = connections::bring_past(&mut self.state, Some(&is(account)), of, cards, now)?;
        Ok(self.took(outcome))
    }

    fn past_came(&mut self, items: usize) {
        let (now, team) = (self.now(), self.team.clone());
        let of = (team.as_str(), CONNECTION, BOARD);
        let outcome = connections::past_came(&mut self.state, of, (items, 0), now);
        self.took(outcome);
    }
}

#[test]
fn only_the_owner_has_the_archived_cards_of_a_board_come_and_once() {
    let (mut rig, _, sam) = Rig::with_a_board_here();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert!(rig.brings_past("sam", (0, 27)).is_err());
    // Nothing is on its way, so nothing has come.
    rig.past_came(27);
    assert_eq!(rig.its().past, None);

    rig.pauses("dana", true).unwrap();
    assert_eq!(reason(&rig.brings_past("dana", (0, 27)).unwrap_err()), "not_read");
    rig.pauses("dana", false).unwrap();
    rig.brings_past("dana", (0, 27)).unwrap();
    let asked = rig.its().past_that_comes().cloned().unwrap();
    assert_eq!((asked.had, asked.of, asked.came), (0, 27, None));
    rig.brings_past("dana", (12, 15)).unwrap();
    assert_eq!(rig.its().past.as_ref(), Some(&asked), "once");

    // They wait while the board is not read.
    rig.finds(&cut(Some(Cut::Closed)));
    assert_eq!(rig.its().past_that_comes(), None);
    rig.past_came(27);
    assert_eq!(rig.its().past.as_ref(), Some(&asked));
    rig.finds(&cut(None));
    rig.past_came(26);
    let past = rig.its().past.clone().unwrap();
    assert!(past.came.is_some() && past.items == 26);
    assert_eq!(rig.its().past_that_comes(), None);
    // More can be archived there that nobody here has seen open.
    rig.brings_past("dana", (26, 1)).unwrap();
    assert_eq!(
        rig.its().past_that_comes().map(|past| (past.had, past.of)),
        Some((26, 1))
    );

    rig.lets_go("dana", BOARD).unwrap();
    assert_eq!(
        reason(&rig.brings_past("dana", (27, 1)).unwrap_err()),
        "not_followed"
    );
}

#[test]
fn the_files_of_a_board_from_before_come_a_day_after_an_owner_saw_that_they_will() {
    let (mut rig, _, sam) = Rig::with_a_board_here();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let says = |rig: &mut Rig, account: &str, says: FilesSay| {
        let (now, team) = (rig.now(), rig.team.clone());
        let of = (team.as_str(), "trello", BOARD);
        let outcome = connections::files_come(&mut rig.state, Some(&is(account)), of, says, now)?;
        rig.took(outcome);
        Ok::<_, Error>(rig.its().files.clone())
    };
    assert_eq!(
        (rig.its().files.clone(), rig.its().files.since()),
        (FilesCome::Unsaid, None)
    );
    assert_eq!(
        says(&mut rig, "sam", FilesSay::Seen).unwrap_err().message,
        Error::not_owner().message
    );

    let seen = says(&mut rig, "dana", FilesSay::Seen).unwrap();
    let FilesCome::Seen(at) = seen else {
        panic!("{seen:?}");
    };
    assert_eq!(seen.since(), Some(at.plus_seconds(24 * 60 * 60)));
    // Looking at it again moves nothing.
    assert_eq!(says(&mut rig, "dana", FilesSay::Seen).unwrap(), seen);

    let yes = says(&mut rig, "dana", FilesSay::Come(true)).unwrap();
    let FilesCome::Yes(said) = &yes else {
        panic!("{yes:?}");
    };
    assert_eq!(yes.since(), Some(said.since));
    assert_eq!(says(&mut rig, "dana", FilesSay::Seen).unwrap(), yes);
    assert_eq!(says(&mut rig, "dana", FilesSay::Come(true)).unwrap(), yes);
    let no = says(&mut rig, "dana", FilesSay::Come(false)).unwrap();
    assert!(matches!(no, FilesCome::No(_)) && no.since().is_none(), "{no:?}");
    assert_eq!(says(&mut rig, "dana", FilesSay::Seen).unwrap(), no);

    // Whoever brings a board says it at the first look.
    for (files, comes) in [(Some(true), true), (Some(false), false)] {
        let bringing = Bringing {
            files,
            ..rig.bringing(BOARD, Vec::new())
        };
        rig.brings_anew(&bringing);
        assert_eq!(rig.its().files.since().is_some(), comes);
        assert_ne!(rig.its().files, FilesCome::Unsaid);
    }
}

/// What was here before an owner's yes, whatever its date says, is known as long as that yes stands, and one that is said again changes none
/// of it. Where the team had its files off, the next yes is another.
#[test]
fn the_files_from_before_a_yes_are_kept_beside_it() {
    let (mut rig, _, _) = Rig::with_a_board_here();
    rig.has_files(true, &[]);
    let notes = |rig: &mut Rig, who: &str, ids: &[String]| {
        let (now, team) = (rig.now(), rig.team.clone());
        let of = (team.as_str(), TRELLO.name);
        let ahead = ids.iter().cloned().collect();
        let noted = connections::were_before(&mut rig.state, Some(&is(who)), of, &ahead, now);
        noted.map(|outcome| rig.took(outcome))
    };
    let ids = |from: usize, to: usize| (from..to).map(|n| format!("{n:016x}")).collect::<Vec<_>>();
    let before = |rig: &Rig| rig.its().before.iter().cloned().collect::<Vec<_>>();
    assert!(notes(&mut rig, "kim", &ids(0, 1)).is_err());
    notes(&mut rig, "dana", &ids(0, 2)).unwrap();
    notes(&mut rig, "dana", &ids(2, 3)).unwrap();
    assert_eq!(
        before(&rig),
        ids(2, 3),
        "there was no yes that the first two were of"
    );
    rig.writes("dana", true).unwrap();
    notes(&mut rig, "dana", &ids(3, 4)).unwrap();
    assert_eq!(before(&rig), ids(2, 3));
    rig.has_files(false, &[]);
    notes(&mut rig, "dana", &ids(3, 5)).unwrap();
    assert_eq!(before(&rig), ids(3, 5));
    let refused = notes(&mut rig, "dana", &ids(4, 1_005)).unwrap_err();
    assert_eq!(refused.details["reason"], "clocks_ahead");
    assert_eq!(before(&rig), ids(3, 5));
}

#[test]
fn a_file_goes_there_by_an_act_of_an_owner_that_named_the_board() {
    let (mut rig, _, _) = Rig::with_a_board_here();
    // Nothing goes to a board that nothing is written to, and its name is not in what the switch says.
    assert_eq!(rig.has_files(true, &[BOARD])["goes_to"], Value::Null);
    assert_eq!(rig.gives(), None);

    // The yes for the board, whose window names the files.
    rig.writes("dana", true).unwrap();
    let since = rig.gives().unwrap();
    assert_eq!(rig.its().writes.as_ref().unwrap().since, since);
    // It ends with it, and with the board's own switch, which has the files of neither side come any more.
    rig.writes("dana", false).unwrap();
    assert_eq!(rig.gives(), None);
    rig.writes("dana", true).unwrap();
    assert_eq!(rig.says_of_files(FilesSay::Come(false)), None);
    assert_eq!(rig.says_of_files(FilesSay::Go), None);
    rig.clock += 60;
    let again = rig.says_of_files(FilesSay::Both);
    rig.clock += 60;
    assert!(again > Some(since) && matches!(rig.its().files, FilesCome::Yes(_)));
    // What stands so already is as it was.
    assert_eq!(rig.says_of_files(FilesSay::Both), again);
    assert_eq!(rig.says_of_files(FilesSay::Go), again);

    // A yes from while the team had no files: the switch names the board before it is pressed, and only what it named begins.
    rig.writes("dana", false).unwrap();
    rig.has_files(false, &[]);
    rig.writes("dana", true).unwrap();
    assert_eq!(rig.gives(), None);
    let off = rig.has_files(true, &[]);
    assert_eq!((&off["goes_to"], rig.gives()), (&Value::Null, None));
    let is_named = json!([{"id": BOARD, "name": rig.its().name}]);
    assert_eq!(rig.has_files(false, &[])["goes_to"], is_named);
    assert_eq!(rig.has_files(true, &[BOARD])["goes_to"], is_named);
    assert!(rig.gives() > again);

    // Files are off and on again. Where the switch did not name the board, the yes from before is no yes any more.
    rig.has_files(false, &[]);
    assert_eq!(rig.has_files(true, &[])["goes_to"], Value::Null);
    assert_eq!(rig.gives(), None);
    assert!(rig.its().writes.is_some() && rig.says_of_files(FilesSay::Go).is_some());

    // One that had both from before is asked for the files alone, and what comes from there stays as it was.
    rig.writes("dana", false).unwrap();
    rig.has_files(false, &[]);
    rig.writes("dana", true).unwrap();
    rig.has_files(true, &[]);
    let files = rig.its().files.clone();
    assert!(rig.says_of_files(FilesSay::Go).is_some());
    assert_eq!(rig.its().files, files);
}

/// The yes of an owner ends by their word also while the tool is off for the team, at Trello and at Jira alike. What waited under it is from
/// before any yes that is given later. Nothing else can be done with the tool meanwhile.
#[test]
fn an_owner_takes_a_yes_back_while_the_tool_is_off() {
    for trial in [&TRELLO, &JIRA] {
        let (mut rig, _, sam) = Rig::with_trello();
        rig.lets_in(&sam, "sam");
        rig.turn_of(&TRELLO, false);
        rig.turn_of(trial, true);
        let bringing = Bringing {
            tool: trial.name,
            ..rig.bringing(BOARD, Vec::new())
        };
        rig.brings("dana", &bringing).unwrap();
        rig.is_done(BOARD, Stage::Arriving, goes("next"));
        let says = |rig: &mut Rig, account: &str, is_on: bool| {
            let (now, team) = (rig.now(), rig.team.clone());
            let of = (team.as_str(), trial.name, BOARD);
            let yes = ((is_on, false), None, None);
            let said = connections::write_back(&mut rig.state, Some(&is(account)), of, yes, now)?;
            rig.took(said);
            Ok::<_, Error>(())
        };
        let named = |rig: &mut Rig| {
            let act = Act::Trials(rig.team.clone());
            let switches = rig.act("dana", &act).unwrap();
            let all = switches["trials"].as_array().unwrap();
            let sends = all.iter().filter(|one| one.get("sends_to").is_some());
            let sends: Vec<Value> = sends.map(|one| json!([one["name"], one["sends_to"]])).collect();
            sends
        };
        assert_eq!(named(&mut rig), [Value::Null; 0]);
        says(&mut rig, "dana", true).unwrap();
        let since = rig.its().writes.clone().unwrap().since;
        let stands = [json!([trial.name, [{"id": BOARD, "name": rig.its().name}]])];
        assert_eq!(named(&mut rig), stands);

        rig.turn_of(trial, false);
        assert_eq!(named(&mut rig), stands);
        let entries = rig.log.len();
        let refused = says(&mut rig, "sam", false).unwrap_err();
        assert_eq!(refused.details["reason"], "not_owner", "{}", trial.name);
        // A yes that stands is not given again, and none is given.
        let refused = says(&mut rig, "dana", true).unwrap_err();
        assert_eq!(refused.details["reason"], "not_on", "{}", trial.name);
        assert_eq!(rig.log.len(), entries);

        rig.clock += 60;
        says(&mut rig, "dana", false).unwrap();
        assert_eq!((&rig.its().writes, rig.its().wrote.len()), (&None, 1));
        assert_eq!(named(&mut rig), [Value::Null; 0]);
        let entries = rig.log.len();
        says(&mut rig, "dana", false).unwrap();
        assert_eq!(rig.log.len(), entries, "it stands so already");
        let refused = says(&mut rig, "dana", true).unwrap_err();
        assert_eq!(refused.details["reason"], "not_on", "{}", trial.name);

        // On again nothing goes there, and a new yes is from then on.
        rig.turn_of(trial, true);
        assert_eq!(rig.its().writes, None);
        rig.clock += 60;
        says(&mut rig, "dana", true).unwrap();
        assert!(rig.its().writes.clone().unwrap().since > since);
        // One that the account was taken off asks for a new yes, so nothing waits to go there.
        rig.finds(&cut(Some(Cut::Closed)));
        assert_eq!(named(&mut rig), stands);
        rig.finds(&cut(Some(Cut::TakenOff)));
        assert_eq!(named(&mut rig), [Value::Null; 0]);
        rig.done();
    }
}
