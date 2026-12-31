//! The server's own gateways, which are no people (work item 796): who says so, what the board shows of one, and that nothing can be
//! given to it. With it what is said of anybody. Every test also holds that the log alone gives the same state.

use std::collections::BTreeMap;

use brigade_board::people::MAX_SAYS;
use brigade_core::access;
use brigade_core::people::Carries;

use super::access::{reason, with_a_board};
use super::*;

const MAIL_LINE: &str = "A gateway, not a person: carries email between people and sessions";

impl Rig {
    /// The server says which gateways it runs for the team: all there are, or one that took its place.
    fn runs(&mut self, running: &[(&Member, Carries)], all: bool) {
        let running: BTreeMap<String, Carries> = running
            .iter()
            .map(|(who, carries)| (who.principal.clone(), *carries))
            .collect();
        let (now, team) = (self.now(), self.team.clone());
        let said = access::gateways(&mut self.state, &team, (&running, all), now, &mut self.entropy);
        self.log.extend(said.entry.into_iter().chain(said.more));
    }

    /// A team with a board and a mail gateway that the server has said nothing of yet.
    fn with_mail() -> (Self, Member, Member) {
        let (mut rig, dana, _) = with_a_board();
        let mail = rig.join("mail gateway");
        (rig, dana, mail)
    }

    fn on_board(&self, id: &str) -> brigade_board::people::Person {
        self.board().people.now(id).unwrap().clone()
    }

    fn is_gone(&self, id: &str) -> bool {
        self.state.teams[&self.team].gone().iter().any(|gone| gone == id)
    }

    fn describe(&mut self, who: &Member, id: &str, says: &str) -> Result<Value, Error> {
        self.owner(who, "/v1/board/describe", json!({"person_id": id, "says": says}))
    }
}

#[test]
fn the_server_says_which_installation_is_a_gateway_and_the_board_shows_it_as_one() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let id = rig.person(&mail).unwrap();
    // Before that it is somebody with that label, and neither the label nor a session says anything else.
    assert_eq!(rig.on_board(&id).gateway, None);
    assert!(!rig.is_gone(&id));
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.person(&mail).as_ref(), Some(&id));
    let person = rig.on_board(&id);
    let gateway = person.gateway.clone().unwrap();
    assert_eq!((gateway.kind.as_str(), gateway.name.as_str()), ("email", "Email"));
    assert_eq!((gateway.says.as_str(), gateway.ended), (MAIL_LINE, false));
    // The name is nobody's word, and what somebody wrote of it is told apart from what it says by itself.
    assert_eq!((person.name.as_str(), &person.named), ("Email", &None));
    assert_eq!(person.says, "");
    let answered = listed(&mut rig, &dana, &id);
    assert_eq!(
        (&answered["name"], answered.get("named")),
        (&json!("Email"), None)
    );
    assert_eq!(answered["labels"], json!(["mail gateway"]));
    assert_eq!(
        answered["gateway"],
        json!({"kind": "email", "name": "Email", "says": MAIL_LINE})
    );
    // Nobody can give it anything, and nobody waits for the owner's word.
    assert!(rig.is_gone(&id));
    assert_eq!(waiting(&rig.people(&dana)), Vec::<Value>::new());
    // The same again, and a heartbeat, write nothing.
    let entries = rig.log.len();
    rig.runs(&[(&mail, Carries::Email)], true);
    rig.runs(&[(&mail, Carries::Email)], false);
    assert_eq!(rig.log.len(), entries);
    rig.done();
}

#[test]
fn what_somebody_calls_a_gateway_stands_and_what_it_is_called_by_itself_is_no_given_name() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    let name = |rig: &mut Rig, name: &str| {
        let answered = rig.owner(&dana, "/v1/board/name", json!({"person_id": id, "name": name}));
        answered.unwrap()["name"].clone()
    };
    assert_eq!(name(&mut rig, "Post"), "Post");
    assert!(rig.on_board(&id).named.is_some());
    rig.describe(&dana, &id, "Write to it from any address").unwrap();
    assert_eq!(rig.on_board(&id).says, "Write to it from any address");
    // The server says it at each start, and what somebody wrote stays.
    rig.runs(&[(&mail, Carries::Email)], true);
    let person = rig.on_board(&id);
    assert_eq!(
        (person.name.as_str(), person.says.as_str()),
        ("Post", "Write to it from any address")
    );
    // Given what it has by itself, or nothing, it is as it was before: it follows what a later server calls it.
    for (again, says) in [("Email", MAIL_LINE), ("", "")] {
        name(&mut rig, "Post");
        rig.describe(&dana, &id, "Mine").unwrap();
        assert_eq!(name(&mut rig, again), "Email");
        assert_eq!(rig.describe(&dana, &id, says).unwrap()["says"], MAIL_LINE);
        let person = rig.on_board(&id);
        assert_eq!((person.named, person.says.as_str()), (None, ""));
    }
    rig.done();
}

#[test]
fn a_gateway_that_joins_anew_is_the_one_it_was_and_waits_for_nobody() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    rig.leave(&mail);
    let again = rig.join("mail gateway");
    assert_eq!(rig.person(&again), None, "a label alone makes it nobody");
    rig.runs(&[(&again, Carries::Email)], false);
    assert_eq!(rig.person(&again).as_ref(), Some(&id));
    assert_eq!(waiting(&rig.people(&dana)), Vec::<Value>::new());
    assert!(!rig.on_board(&id).gateway.unwrap().ended);
    // Another kind is another one.
    let slack = rig.join("slack gateway");
    rig.runs(&[(&slack, Carries::Slack)], false);
    let other = rig.person(&slack).unwrap();
    assert_ne!(other, id);
    assert_eq!(rig.on_board(&other).name, "Slack");
    assert!(
        !rig.on_board(&id).gateway.unwrap().ended,
        "one gateway's word ends no other"
    );
    rig.done();
}

#[test]
fn a_gateway_that_the_server_has_no_more_is_said_to_have_ended_and_keeps_its_name() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.clock = 400;
    rig.push(&dana, vec![item(2, 350, "mail gateway", None, None)]);
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    rig.runs(&[], true);
    let person = rig.on_board(&id);
    assert!(person.gateway.unwrap().ended);
    assert_eq!(maker(&rig, 2), ("Email".to_owned(), id.clone()));
    assert_eq!(listed(&mut rig, &dana, &id)["gateway"]["ended"], json!(true));
    assert!(rig.is_gone(&id));
    let entries = rig.log.len();
    rig.runs(&[], true);
    assert_eq!(rig.log.len(), entries);
    // It is there again with the configuration.
    rig.runs(&[(&mail, Carries::Email)], true);
    assert!(!rig.on_board(&id).gateway.unwrap().ended);
    rig.done();
}

#[test]
fn whoever_has_a_computer_of_their_own_beside_a_gateway_is_a_person() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    let laptop = rig.join("kim");
    let kim = rig.person(&laptop).unwrap();
    rig.owner(&dana, "/v1/board/join", json!({"into": id, "person_id": kim}))
        .unwrap();
    let person = rig.on_board(&id);
    assert_eq!((person.gateway, person.name.as_str()), (None, "mail gateway"));
    assert!(!rig.is_gone(&id));
    // The server's word at the next heartbeat changes nothing about that, and writes nothing.
    let entries = rig.log.len();
    rig.runs(&[(&mail, Carries::Email)], false);
    assert_eq!(rig.log.len(), entries);
    rig.done();
}

#[test]
fn a_team_whose_board_is_not_here_yet_has_no_gateway_on_it_until_it_is() {
    let (mut rig, dana) = Rig::new("dana");
    let mail = rig.join("mail gateway");
    let entries = rig.log.len();
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.log.len(), entries);
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    rig.runs(&[(&mail, Carries::Email)], false);
    let id = rig.person(&mail).unwrap();
    assert_eq!(rig.on_board(&id).name, "Email");
    rig.done();
}

#[test]
fn a_person_or_the_teams_owner_says_what_somebody_does() {
    let (mut rig, dana, sam) = with_a_board();
    let (dana_id, sam_id) = (rig.person(&dana).unwrap(), rig.person(&sam).unwrap());
    let said = rig.describe(&sam, &sam_id, "  Design,\nand the app  ").unwrap();
    assert_eq!(
        (&said["says"], said.get("name")),
        (&json!("Design, and the app"), None)
    );
    assert_eq!(said["changed"], json!(true));
    assert_eq!(
        rig.describe(&dana, &sam_id, "Design, and the app").unwrap()["changed"],
        json!(false)
    );
    assert_eq!(listed(&mut rig, &dana, &sam_id)["says"], "Design, and the app");
    // A name leaves it, and it leaves the name.
    rig.owner(
        &dana,
        "/v1/board/name",
        json!({"person_id": sam_id, "name": "Sam"}),
    )
    .unwrap();
    rig.describe(&dana, &sam_id, "Design").unwrap();
    assert_eq!(rig.on_board(&sam_id).name, "Sam");
    rig.owner(&dana, "/v1/board/name", json!({"person_id": sam_id, "name": ""}))
        .unwrap();
    let person = rig.on_board(&sam_id);
    assert_eq!((person.name.as_str(), person.says.as_str()), ("sam", "Design"));
    // Whoever else asks is refused, and so is what no line holds.
    let error = rig.describe(&sam, &dana_id, "The owner").unwrap_err();
    assert_eq!(reason(&error), "not_yours");
    let error = rig.owner(&sam, "/v1/board/describe", json!({})).unwrap_err();
    assert_eq!(refused(&error), (Code::InvalidInput, "says"));
    let error = rig
        .describe(&sam, &sam_id, &"x".repeat(MAX_SAYS + 1))
        .unwrap_err();
    assert_eq!(refused(&error), (Code::InvalidInput, "says"));
    assert_eq!(error.details.get("limit").map(String::as_str), Some("80"));
    let error = rig.describe(&sam, &sam_id, "\u{200b}").unwrap_err();
    assert_eq!(reason(&error), "nothing_to_read");
    let secret = ["brg1", "team", "a-secret-part-that-is-long-enough"].join(".");
    let error = rig.describe(&sam, &sam_id, &secret).unwrap_err();
    assert_eq!(reason(&error), "secret_shaped");
    assert!(!error.message.contains(&secret));
    assert_eq!(rig.describe(&sam, &sam_id, "").unwrap()["says"], "");
    assert_eq!(rig.on_board(&sam_id).says, "");
    rig.done();
}
