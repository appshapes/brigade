//! Who is known from another tool and has not been let in (work item 757). Every test also holds that the log alone gives
//! the same state.

use brigade_board::elsewhere::with_behind;
use brigade_board::people::PersonElsewhere;
use brigade_core::board::pack;
use brigade_core::people::{Known, known_elsewhere};
use brigade_core::record::Event;

use super::access::with_a_board;
use super::*;

impl Rig {
    /// What the server does with the members of a board at Trello; their persons, in the same order.
    fn knows(&mut self, all: &[(&str, &str)]) -> Vec<String> {
        let all: Vec<_> = all.iter().map(|one| (*one, None)).collect();
        self.knows_who(&all)
    }

    /// The owner says who somebody there is.
    fn is(&mut self, one: (&str, &str), is: Option<&str>) {
        self.knows_who(&[(one, is)]);
    }

    fn knows_who(&mut self, all: &[((&str, &str), Option<&str>)]) -> Vec<String> {
        self.knows_from("trello", all)
    }

    /// The same of any tool. Only Trello tells what somebody signs in with.
    fn knows_from(&mut self, tool: &str, all: &[((&str, &str), Option<&str>)]) -> Vec<String> {
        let signs_in = |id: &str| {
            if tool == "trello" {
                format!("at-{id}")
            } else {
                String::new()
            }
        };
        let known: Vec<Known> = all
            .iter()
            .map(|((id, name), is)| Known {
                elsewhere: PersonElsewhere {
                    tool: tool.to_owned(),
                    id: (*id).to_owned(),
                    name: signs_in(id),
                    shown: String::new(),
                },
                name: (*name).to_owned(),
                is: is.map(str::to_owned),
            })
            .collect();
        let now = self.now();
        let (events, are) = known_elsewhere(&self.state.teams[&self.team], &known, now, &mut self.entropy);
        self.log.extend(pack(&mut self.state, events, now));
        all.iter().map(|((id, _), _)| are[*id].clone()).collect()
    }

    fn gone(&self) -> Vec<String> {
        self.state.teams[&self.team].gone()
    }
}

/// How the board's reader has a person: the name, and whether they are not here yet.
pub(crate) fn shown(rig: &Rig, id: &str) -> (String, bool) {
    let board = rig.board();
    let person = board.people.now(id).unwrap();
    (person.name.clone(), person.not_here)
}

pub(crate) fn named(name: &str, not_here: bool) -> (String, bool) {
    (name.to_owned(), not_here)
}

/// Whoever is on a board at Trello is a person once, who was never here and so is not gone, and no question for the owner.
#[test]
fn who_is_known_from_another_tool_is_a_person_who_is_not_here_yet() {
    let (mut rig, dana, _) = with_a_board();
    let [mira, sam] = rig
        .knows(&[("m1", "Mira Lund"), ("m2", "sam")])
        .try_into()
        .unwrap();
    assert_eq!(shown(&rig, &mira), named("Mira Lund", true));
    // Somebody here has that name: which of the two is meant is said until the owner says that they are one.
    assert_eq!(shown(&rig, &sam), named("sam (Trello)", true));
    assert_eq!(rig.gone(), Vec::<String>::new());
    assert_eq!(waiting(&rig.people(&dana)), Vec::<Value>::new());
    let files = rig.files().len();
    assert_eq!(
        rig.knows(&[("m2", "sam"), ("m1", "Mira Lund")]),
        [sam, mira.clone()]
    );
    assert_eq!(
        rig.files().len(),
        files,
        "nothing changed, and nothing is written"
    );
    rig.knows(&[("m1", "Mira Lund-Berg")]);
    assert_eq!(shown(&rig, &mira), named("Mira Lund-Berg", true));
    rig.done();
}

/// No file of a member says that a teammate is not here, or that somebody is.
#[test]
fn a_file_says_nothing_of_who_is_here() {
    let (mut rig, dana, sam) = with_a_board();
    let mira = rig.knows(&[("m1", "Mira Lund")]).remove(0);
    let sams = rig.person(&sam).unwrap();
    for (id, name, not_here) in [(&mira, "Mira Lund", false), (&sams, "sam", true)] {
        let mut file = super::access::person_file(id, 400, name, &[]);
        let says = format!("\"person\":{{\"not_here\":{not_here},");
        file.content = file.content.replacen("\"person\":{", &says, 1);
        assert!(file.content.contains("not_here"));
        rig.push(&dana, vec![file]);
    }
    assert_eq!(shown(&rig, &mira), named("Mira Lund", true));
    assert_eq!(shown(&rig, &sams), named("sam", false));
    rig.done();
}

/// A team that moves in brings who is not here yet: they are the same person, they are not taken for gone, and the server
/// knows them again by their id there.
#[test]
fn a_team_that_moves_in_brings_who_is_not_here_yet() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let mira = "00000000000000c7";
    let mut file = super::access::person_file(mira, 400, "Mira Lund", &[]);
    let says = r#""person":{"not_here":true,"elsewhere":[{"tool":"trello","id":"m1","name":"at-m1"}],"#;
    file.content = file.content.replacen("\"person\":{", says, 1);
    rig.push(&owner, vec![file]);
    rig.confirm(&owner, json!({"all": true, "move_done": true}));
    assert_eq!(shown(&rig, mira), named("Mira Lund", true));
    assert_eq!(rig.gone(), Vec::<String>::new());
    assert_eq!(rig.knows(&[("m1", "Mira Lund")]), [mira]);
    assert_eq!(waiting(&rig.people(&owner)), Vec::<Value>::new());
    rig.done();
}

/// The owner's link lets them in as who they are, with what was theirs.
#[test]
fn whoever_is_invited_and_signs_in_is_here() {
    let (mut rig, dana, _) = with_a_board();
    let mira = rig.knows(&[("m1", "Mira Lund")]).remove(0);
    let link = super::access::invites_as(&mut rig, &dana, &mira);
    assert_eq!(
        shown(&rig, &mira),
        named("Mira Lund", true),
        "a link that waits lets nobody in"
    );
    rig.sign_in("mira", Some(&link)).unwrap();
    assert_eq!(rig.person_of("mira"), Some(mira.clone()));
    assert_eq!(shown(&rig, &mira), named("Mira Lund", false));
    // What they are called there is no word on what they are called here.
    rig.knows(&[("m1", "Somebody else")]);
    assert_eq!(shown(&rig, &mira), named("Mira Lund", false));
    assert_eq!(rig.gone(), Vec::<String>::new());
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": mira}))
        .unwrap();
    assert_eq!(rig.gone(), [mira]);
    rig.done();
}

/// Who joins under their name waits for the owner, who says that it is them.
#[test]
fn whoever_joins_under_the_name_is_them_by_the_owners_word_alone() {
    let (mut rig, dana, _) = with_a_board();
    let mira = rig.knows(&[("m1", "Mira Lund")]).remove(0);
    let desk = rig.join("Mira Lund");
    assert_eq!(rig.person(&desk), None);
    assert!(shown(&rig, &mira).1);
    let lines = waiting(&rig.people(&dana));
    assert_eq!(lines.len(), 1, "{lines:?}");
    rig.confirm(&dana, json!({"lines": [lines[0]["line"]]}));
    assert_eq!(rig.person(&desk), Some(mira.clone()));
    assert_eq!(shown(&rig, &mira), named("Mira Lund", false));
    rig.done();
}

/// The owner says that the two are one, whichever of them stays.
#[test]
fn whoever_turns_out_to_be_a_member_is_here() {
    for stays in [true, false] {
        let (mut rig, dana, sam) = with_a_board();
        let theirs = rig.knows(&[("m2", "Sam Okafor")]).remove(0);
        let sams = rig.person(&sam).unwrap();
        let (into, person_id) = if stays { (&sams, &theirs) } else { (&theirs, &sams) };
        rig.owner(
            &dana,
            "/v1/board/join",
            json!({"into": into, "person_id": person_id}),
        )
        .unwrap();
        assert_eq!(rig.knows(&[("m2", "Sam Okafor")]), std::slice::from_ref(into));
        assert_eq!(shown(&rig, &theirs), shown(&rig, &sams));
        assert!(!shown(&rig, &sams).1);
        assert_eq!(rig.gone(), Vec::<String>::new());
        rig.done();
    }
}

/// Two who are not here yet turn out to be one, who is not here either.
#[test]
fn two_who_are_not_here_are_one_who_is_not() {
    let (mut rig, dana, _) = with_a_board();
    let [one, other] = rig
        .knows(&[("m1", "Mira Lund"), ("m3", "Mira L.")])
        .try_into()
        .unwrap();
    rig.owner(&dana, "/v1/board/join", json!({"into": one, "person_id": other}))
        .unwrap();
    assert_eq!(
        rig.knows(&[("m1", "Mira Lund"), ("m3", "Mira L.")]),
        [one.clone(), one.clone()]
    );
    assert_eq!(shown(&rig, &other), named("Mira Lund", true));
    rig.done();
}

/// Nobody is made past half of what a team can have, so that the rest is there for who joins.
#[test]
fn a_large_board_there_leaves_room_for_the_team() {
    let (mut rig, _, _) = with_a_board();
    let all: Vec<Known> = (0..brigade_core::people::MAX_PEOPLE)
        .map(|n| Known {
            elsewhere: PersonElsewhere {
                tool: "trello".to_owned(),
                id: format!("m{n}"),
                name: format!("at{n}"),
                shown: String::new(),
            },
            ..Known::default()
        })
        .collect();
    let now = rig.now();
    let (events, are) = known_elsewhere(&rig.state.teams[&rig.team], &all, now, &mut rig.entropy);
    assert_eq!(are.len(), brigade_core::people::MOST_FROM_THE_BOARD - 2);
    rig.log.extend(pack(&mut rig.state, events, now));
    assert_eq!(shown(&rig, &are["m0"]), named("at0", true));
    rig.done();
}

/// The name on a comment from there makes nobody of the team, so a plain change by that name is by nobody the board knows.
#[test]
fn a_comment_from_there_makes_nobody_of_the_team() {
    let (mut rig, dana, _) = with_a_board();
    let before = rig.people(&dana)["people"].as_array().unwrap().len();
    for set in [json!(null), json!({"assignee": "Mira Lund"})] {
        let mut file = item(1, 150, "Mira Lund, on Trello", None, None);
        let mut content: Value = serde_json::from_str(&file.content).unwrap();
        content["theirs"] = json!({"tool": "trello", "id": "c1", "by": "m1"});
        content["comment"] = json!("From there.");
        if !set.is_null() {
            content["set"] = set;
        }
        file.content = content.to_string();
        rig.push(&dana, vec![file]);
    }
    assert_eq!(rig.people(&dana)["people"].as_array().unwrap().len(), before);
    rig.done();
}

/// Two of one name there have what they sign in with behind it, and somebody of the team who is known from there too makes no
/// difference: they keep the name, and the other has it with that.
#[test]
fn two_of_one_name_there_are_told_apart_by_what_they_sign_in_with() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.knows(&[("m1", "Kim Ortiz")]).remove(0);
    assert_eq!(shown(&rig, &kim), named("Kim Ortiz", true));
    let both = [("m1", "Kim Ortiz"), ("m2", "KIM ORTIZ")];
    let other = rig.knows(&both).remove(1);
    assert_eq!(shown(&rig, &kim), named("Kim Ortiz (at-m1)", true));
    assert_eq!(shown(&rig, &other), named("KIM ORTIZ (at-m2)", true));
    let files = rig.files().len();
    rig.knows(&both);
    assert_eq!(
        rig.files().len(),
        files,
        "nothing changed, and nothing is written"
    );
    let people = rig.people(&dana)["people"].clone();
    let listed = people
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["person_id"] == json!(kim));
    assert_eq!(listed.unwrap()["name"], "Kim Ortiz (at-m1)");
    rig.knows(&[("m2", "Mira Lund")]);
    assert_eq!(shown(&rig, &kim), named("Kim Ortiz", true));
    assert_eq!(shown(&rig, &other), named("Mira Lund", true));

    // A long name is cut, and never what tells the two apart.
    let long = format!("Kim {}", "Ortiz ".repeat(20).trim_end());
    let ids = rig.knows(&[("m1", &long), ("m2", &long)]);
    for (id, there) in ids.iter().zip(["m1", "m2"]) {
        let (name, _) = shown(&rig, id);
        assert!(
            name.ends_with(&format!("Ortiz… (at-{there})")) && name.chars().count() <= 128,
            "{name}"
        );
    }

    // One of two is somebody of the team, who has that name here.
    let sam = rig.person(&sam).unwrap();
    rig.is(("m3", "sam"), Some(&sam));
    let another = rig.knows(&[("m4", "Sam")]).remove(0);
    assert_eq!(shown(&rig, &sam), named("sam", false));
    assert_eq!(shown(&rig, &another), named("Sam (at-m4)", true));
    rig.done();
}

/// Where a tool does not tell what somebody signs in with, each of one name gets a number, and keeps it.
#[test]
fn two_of_one_name_get_a_number_each_where_a_tool_has_nothing_else() {
    let (mut rig, _, _) = with_a_board();
    let kim = rig.knows_from("jira", &[(("j5", "Kim Ortiz"), None)]).remove(0);
    assert_eq!(shown(&rig, &kim), named("Kim Ortiz", true));
    // Whoever was there first is the first, whatever the order in which the tool names them.
    let both = [(("j1", "KIM ORTIZ"), None), (("j5", "Kim Ortiz"), None)];
    let other = rig.knows_from("jira", &both).remove(0);
    let two = |rig: &Rig| [shown(rig, &kim), shown(rig, &other)];
    let numbered = [
        named("Kim Ortiz (Jira 1)", true),
        named("KIM ORTIZ (Jira 2)", true),
    ];
    assert_eq!(two(&rig), numbered);
    let files = rig.files().len();
    rig.knows_from("jira", &both);
    assert_eq!(
        rig.files().len(),
        files,
        "nothing changed, and nothing is written"
    );

    // A third one takes the next, and the first has theirs still, also after the second has another name.
    let third = rig.knows_from("jira", &[(("j0", "Kim Ortiz"), None)]).remove(0);
    assert_eq!(shown(&rig, &third), named("Kim Ortiz (Jira 3)", true));
    assert_eq!(two(&rig), numbered);
    rig.knows_from("jira", &[(("j1", "Mira Lund"), None)]);
    assert_eq!(shown(&rig, &other), named("Mira Lund", true));
    assert_eq!(shown(&rig, &third), named("Kim Ortiz (Jira 3)", true));
    assert_eq!(shown(&rig, &kim), named("Kim Ortiz (Jira 1)", true));
    rig.done();
}

/// A server before this one wrote the tool behind both names, and kept nothing of it: the first word on the people mends
/// that, once.
#[test]
fn what_an_older_server_wrote_of_two_of_one_name_is_mended_once() {
    let (mut rig, _, _) = with_a_board();
    let both = [("m1", "Kim Ortiz"), ("m2", "Kim Ortiz")];
    let ids = rig.knows(&both);
    for id in &ids {
        let mut person = rig.state.teams[&rig.team].people.persons[id].clone();
        person.apart.clear();
        let written = Event::PersonWritten {
            team_ref: rig.team.clone(),
            person_id: id.clone(),
            person,
        };
        let now = rig.now();
        rig.log.extend(pack(&mut rig.state, vec![written], now));
    }
    let files = rig.files().len();
    for _ in 0..2 {
        rig.knows(&both);
        assert_eq!(rig.files().len(), files + 2);
    }
    assert_eq!(shown(&rig, &ids[0]), named("Kim Ortiz (at-m1)", true));
    rig.done();
}

/// Somebody joined under the name of one who is known from there. Until the owner says that they are one, the name alone is
/// the one's who is here: they can be asked.
#[test]
fn whoever_waits_under_the_name_is_told_apart_from_who_is_not_here() {
    // Under another label that waits first, and then under that name.
    for first in [None, Some("sam")] {
        let (mut rig, dana, _) = with_a_board();
        let mira = rig.knows(&[("m1", "Mira Lund")]).remove(0);
        let desk = rig.join(first.unwrap_or("Mira Lund"));
        if first.is_some() {
            assert_eq!(rig.person(&desk), None);
            assert_eq!(shown(&rig, &mira), named("Mira Lund", true));
            rig.join_again(&desk, "Mira Lund");
        }
        assert_eq!(shown(&rig, &mira), named("Mira Lund (Trello)", true));
        let files = rig.files().len();
        rig.register(&desk, None);
        assert_eq!(
            rig.files().len(),
            files,
            "nothing changed, and nothing is written"
        );
        let people = rig.people(&dana);
        let lines = waiting(&people);
        let line = lines.iter().find(|line| line["person_id"] == json!(mira));
        let line = line.unwrap_or_else(|| panic!("{lines:?}"));
        rig.confirm(&dana, json!({"lines": [line["line"]]}));
        assert_eq!(rig.person(&desk), Some(mira.clone()));
        assert_eq!(shown(&rig, &mira), named("Mira Lund", false));
        rig.done();
    }
}

/// One who is known by their work alone turns out to be somebody from there: neither was here, whichever of them stays.
#[test]
fn who_is_joined_with_a_name_on_old_work_is_still_not_here() {
    for stays in [true, false] {
        let (mut rig, dana, _) = with_a_board();
        rig.push(&dana, vec![item(1, 150, "Mira L.", None, None)]);
        let old = id_of_label(&rig.team, "Mira L.");
        let mira = rig.knows(&[("m1", "Mira Lund")]).remove(0);
        let (into, person_id) = if stays { (&old, &mira) } else { (&mira, &old) };
        rig.owner(
            &dana,
            "/v1/board/join",
            json!({"into": into, "person_id": person_id}),
        )
        .unwrap();
        assert!(shown(&rig, into).1);
        assert_eq!(rig.gone(), Vec::<String>::new());
        rig.done();
    }
}

/// What tells two of a name apart is no part of the name that a team brings with it.
#[test]
fn a_team_that_moves_in_brings_the_plain_name() {
    let cut = format!("Kim {}", "Ortiz ".repeat(30));
    let long = brigade_board::change::clean_label(&cut);
    for (name, shown, plain) in [
        ("Kim (Trello)", "", "Kim"),
        ("Kim (at-m1)", "", "Kim"),
        ("Kim (at-m1)", "Kim", "Kim"),
        (&with_behind(&long, "at-m1"), &long, long.as_str()),
        // It is their name there.
        ("Kim (at-m1)", "Kim (at-m1)", "Kim (at-m1)"),
    ] {
        let mut rig = Rig::moving();
        let owner = rig.join("owner");
        let kim = "00000000000000c7";
        let mut file = super::access::person_file(kim, 400, name, &[]);
        let says = format!(
            r#""person":{{"not_here":true,"elsewhere":[{{"tool":"trello","id":"m1","name":"at-m1","shown":"{shown}"}}],"#
        );
        file.content = file.content.replacen("\"person\":{", &says, 1);
        rig.push(&owner, vec![file]);
        rig.confirm(&owner, json!({"all": true, "move_done": true}));
        assert_eq!(rig.state.teams[&rig.team].people.persons[kim].name, plain);
        rig.done();
    }
}
