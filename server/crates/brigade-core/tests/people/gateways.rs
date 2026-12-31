//! The server's own gateways, which are no people (work item 796): each is an entry that the server makes and that nobody becomes, what
//! the board shows of it, what an owner's mistake on an older server left, and that nothing can be given to it. With it what is said of
//! anybody. Every test also holds that the log alone gives the same state.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::people::MAX_SAYS;
use brigade_core::access;
use brigade_core::execute::set_owner;
use brigade_core::people::{Carries, Gateways, MAX_PEOPLE, id_of_gateway, set_apart};

use super::access::{invites_as, reason, with_a_board};
use super::any_order::Any;
use super::*;

const MAIL_LINE: &str = "A gateway, not a person: carries email between people and sessions";

impl Rig {
    /// The server says which gateways it runs for the team: all there are, or one that took its place.
    fn runs(&mut self, running: &[(&Member, Carries)], all: bool) {
        self.runs_of(running, &[], all);
    }

    /// The same, with those that it had and that its configuration names no more.
    fn runs_of(&mut self, running: &[(&Member, Carries)], had: &[(&Member, Carries)], all: bool) {
        let of = |all: &[(&Member, Carries)]| -> BTreeMap<String, Carries> {
            let all = all.iter();
            all.map(|(who, carries)| (who.principal.clone(), *carries))
                .collect()
        };
        let said = Gateways {
            running: of(running),
            had: of(had),
            all,
            just_made: false,
        };
        let (now, team) = (self.now(), self.team.clone());
        let of_team = access::gateways(&mut self.state, &team, &said, now, &mut self.entropy);
        self.log.extend(of_team.entry.into_iter().chain(of_team.more));
        self.holds(&said.running);
    }

    /// A word about one alone, as with a gateway's session, with nothing said of the others before.
    fn says_one(&mut self, who: &Member, carries: Carries) {
        let one = Gateways {
            running: BTreeMap::from([(who.principal.clone(), carries)]),
            ..Gateways::default()
        };
        let (now, team) = (self.now(), self.team.clone());
        let said = access::gateways(&mut self.state, &team, &one, now, &mut self.entropy);
        self.log.extend(said.entry.into_iter().chain(said.more));
    }

    /// What holds after every word of the server's.
    fn holds(&self, running: &BTreeMap<String, Carries>) {
        let team = self.team.clone();
        // Whatever it was, there is one entry of a kind, nobody else is a gateway, and an entry is nobody else.
        let people = &self.state.teams[&self.team].people;
        for (id, person) in &people.persons {
            let is_one = Carries::ALL
                .iter()
                .any(|carries| id_of_gateway(&team, *carries) == *id);
            assert_eq!(person.gateway.is_some(), is_one, "{id} {}", person.name);
            assert!(!is_one || people.now(id) == id && person.labels.is_empty() && !person.waits);
            assert!(!is_one || person.elsewhere.is_empty() && !person.not_here);
            assert!(!is_one || !self.state.teams[&team].is_owner_person(id));
        }
        // Whoever is in the team and stands at an entry is one that the server said to be it.
        for (principal, tie) in &people.ties {
            let gateway = people.persons[people.now(&tie.person_id)].gateway.as_ref();
            let is_own = gateway.is_none_or(|gateway| gateway.own.contains(principal));
            assert!(is_own || !self.state.teams[&team].active(principal));
        }
        for (principal, carries) in running {
            let is_owners = self.state.teams[&team].owner() == Some(principal);
            let is_in = self.state.teams[&team].active(principal);
            let person = people.person_of(principal);
            let is_one = person == Some(id_of_gateway(&team, *carries).as_str());
            assert!(is_owners || !is_in || !people.made || is_one, "{person:?}");
        }
    }

    /// The gateway joins as it does, inside the server. It is the gateway with the entry that makes it a member.
    fn joins(&mut self, label: &str, carries: Carries) -> Member {
        self.joins_as(None, label, carries).unwrap()
    }

    /// The same with the credential that it holds, as after somebody put it out.
    fn joins_as(&mut self, who: Option<&Member>, label: &str, carries: Carries) -> Result<Member, Error> {
        let body = json!({"join_secret": self.secret, "human_label": label});
        let entries = self.log.len();
        let credential = who.map(|who| who.credential.clone());
        let joined = self.calls(Some(carries), credential.as_deref(), "/v1/team/join", &body)?;
        assert!(
            self.log.len() <= entries + 1,
            "the join and the word are one entry"
        );
        let principal = text(&joined, "principal_ref");
        self.holds(&BTreeMap::from([(principal.clone(), carries)]));
        Ok(who.cloned().unwrap_or_else(|| member(&joined)))
    }

    /// An owner says yes to every line that waits.
    fn confirms_all(&mut self, owner: &Member) {
        let lines = waiting(&self.people(owner));
        let lines: Vec<Value> = lines.iter().map(|line| line["line"].clone()).collect();
        self.of_member(owner, "/v1/board/confirm", json!({"lines": lines}))
            .unwrap();
    }

    /// Somebody comes back on an older server, which left their computer with whom it had it.
    fn comes_back_there(&mut self, who: &Member, label: &str) {
        let had = self.state.teams[&self.team].people.clone();
        self.join_again(who, label);
        self.state.teams.get_mut(&self.team).unwrap().people = had;
    }

    /// Lets somebody in there with a link for the entry, which this server gives nobody.
    fn lets_in_there(&mut self, owner: &Member, name: &str, entry: &str) -> String {
        let theirs = self.lets_in(owner, name);
        let team = self.state.teams.get_mut(&self.team).unwrap();
        for account in team
            .access
            .accounts
            .values_mut()
            .filter(|account| account.person_id == theirs)
        {
            entry.clone_into(&mut account.person_id);
        }
        theirs
    }

    /// Somebody signs in by their own computer's link, and the account is kept as an older server does: under who the computer is.
    fn signs_in_from(&mut self, owner: &Member, who: &Member, name: &str) {
        let id = self.person(who).unwrap();
        self.lets_in_there(owner, name, &id);
        let team = self.state.teams.get_mut(&self.team).unwrap();
        let mut accounts = team.access.accounts.values_mut();
        let account = accounts.find(|account| account.person_id == id && account.name == name);
        let account = account.unwrap();
        account.invited = None;
        account.through = BTreeSet::from([who.principal.clone()]);
        // A sign-in by the computer's own link says for certain whose it is.
        team.people.ties.get_mut(&who.principal).unwrap().confirmed = true;
    }

    /// None of these accounts was let go of by a word of the server's.
    fn has_accounts(&self, accounts: &[String], when: &str) {
        let has = &self.state.teams[&self.team].access.accounts;
        assert!(accounts.iter().all(|account| has.contains_key(account)), "{when}");
    }

    /// The accounts that the server lets in.
    fn let_in(&self) -> Vec<String> {
        let team = &self.state.teams[&self.team];
        let accounts = team.access.accounts.keys();
        accounts
            .filter(|account| team.let_in(account).is_some())
            .cloned()
            .collect()
    }

    fn entry(&self, carries: Carries) -> String {
        id_of_gateway(&self.team, carries)
    }

    /// What 0.76.0 keeps of the people when it ran on this data in between.
    fn on_an_older_server(&mut self) {
        let team = self.state.teams.get_mut(&self.team).unwrap();
        for person in team.people.persons.values_mut() {
            (person.gateway, person.says) = (None, None);
        }
    }

    /// An owner joins two there, one of them an entry: what the join left in the state.
    fn joined_there(&mut self, into: &str, id: &str) {
        let people = &mut self.state.teams.get_mut(&self.team).unwrap().people;
        let person = people.persons.get_mut(id).unwrap();
        into.clone_into(&mut person.into);
        person.said.clear();
        let (called, elsewhere) = (person.called.take(), std::mem::take(&mut person.elsewhere));
        let into_person = people.persons.get_mut(into).unwrap();
        into_person.called = into_person.called.take().or(called);
        into_person.elsewhere.extend(elsewhere);
        for tie in people.ties.values_mut().filter(|tie| tie.person_id == id) {
            into.clone_into(&mut tie.person_id);
            tie.confirmed = true;
        }
    }

    /// Whom the last word of the server's said to stand alone again.
    fn alone(&self) -> Vec<String> {
        let last = &self.log[self.log.len() - 1];
        let said = { last.records.iter() }.find_map(|record| set_apart(&record.event, record.at));
        said.map(|(_, _, persons)| persons.to_vec()).unwrap_or_default()
    }

    /// Whom the page People tells an owner of, by name.
    fn told_apart(&mut self, owner: &Member, id: &str) -> Vec<String> {
        let people = listed(self, owner, id)["gateway"]["apart"]["people"].clone();
        let people = people.as_array().cloned().unwrap_or_default();
        people.iter().map(|one| text(one, "name")).collect()
    }

    /// Whom an owner can say to have been that gateway.
    fn before(&mut self, owner: &Member, id: &str) -> Value {
        let people = self.people(owner);
        let mut all = people["people"].as_array().unwrap().iter();
        all.find(|one| one["person_id"] == id).unwrap()["gateway"]["before"].clone()
    }

    /// An owner says of everybody whom the page names that they were that gateway.
    fn all_were(&mut self, owner: &Member, id: &str) {
        for one in self.before(owner, id).as_array().cloned().unwrap_or_default() {
            let join = json!({"into": id, "person_id": one["person_id"]});
            self.owner(owner, "/v1/board/join", join).unwrap();
        }
        assert_eq!(self.before(owner, id), Value::Null);
    }

    fn names(&mut self, owner: &Member) -> Vec<String> {
        let people = self.people(owner)["people"].as_array().unwrap().clone();
        let mut names: Vec<String> = people.iter().map(|one| text(one, "name")).collect();
        names.sort();
        names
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
    let was = rig.person(&mail).unwrap();
    // Before that it is somebody with that label, and neither the label nor a session says anything else.
    assert_eq!(rig.on_board(&was).gateway, None);
    assert!(!rig.is_gone(&was));
    rig.runs(&[(&mail, Carries::Email)], true);
    // Then it is an entry of its own, which begins empty: who it was until now stays with all of it, and an owner is told.
    let id = rig.entry(Carries::Email);
    assert_eq!(rig.person(&mail).as_ref(), Some(&id));
    assert_ne!(was, id);
    assert_eq!(rig.on_board(&was).id, was);
    assert_eq!(rig.names(&dana), ["Email", "dana", "mail gateway", "sam"]);
    let told = json!([{"person_id": was, "name": "mail gateway"}]);
    assert_eq!(rig.before(&dana, &id), told);
    assert_eq!(rig.alone(), Vec::<String>::new(), "one thing is said of them");
    let person = rig.on_board(&id);
    let gateway = person.gateway.clone().unwrap();
    assert_eq!((gateway.kind.as_str(), gateway.name.as_str()), ("email", "Email"));
    assert_eq!((gateway.says.as_str(), gateway.ended), (MAIL_LINE, false));
    // The name is nobody's word, and what somebody wrote of it is told apart from what it says by itself.
    assert_eq!((person.name.as_str(), &person.named), ("Email", &None));
    assert_eq!(person.says, "");
    rig.all_were(&dana, &id);
    assert_eq!(rig.on_board(&was).id, id);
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
    assert_eq!(rig.names(&dana), ["Email", "dana", "sam"]);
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
    let (mut rig, dana, _) = with_a_board();
    let mail = rig.joins("mail gateway", Carries::Email);
    let id = rig.person(&mail).unwrap();
    assert_eq!(
        rig.names(&dana),
        ["Email", "dana", "sam"],
        "its label makes nobody"
    );
    let name = json!({"person_id": id, "name": "Post"});
    rig.owner(&dana, "/v1/board/name", name).unwrap();
    rig.describe(&dana, &id, "For the shop").unwrap();
    // It left, or its state was deleted and nobody took the old member out of the team: twice.
    rig.leave(&mail);
    assert!(rig.on_board(&id).gateway.unwrap().ended);
    for _ in 0..2 {
        let again = rig.joins("mail gateway", Carries::Email);
        assert_eq!(rig.person(&again).as_ref(), Some(&id));
        assert_eq!(waiting(&rig.people(&dana)), Vec::<Value>::new());
        let person = rig.on_board(&id);
        let shown = (person.name.as_str(), person.says.as_str());
        assert_eq!(shown, ("Post", "For the shop"));
        assert!(!person.gateway.unwrap().ended);
        let entries = rig.log.len();
        rig.runs(&[(&again, Carries::Email)], false);
        rig.runs(&[(&again, Carries::Email)], true);
        assert_eq!(rig.log.len(), entries);
        rig.runs(&[], true);
        assert!(rig.on_board(&id).gateway.unwrap().ended);
    }
    // Another kind is another one.
    let slack = rig.joins("slack gateway", Carries::Slack);
    let other = rig.person(&slack).unwrap();
    assert_ne!(other, id);
    assert_eq!(rig.on_board(&other).name, "Slack");
    assert_eq!(rig.names(&dana), ["Post", "Slack", "dana", "sam"]);
    rig.done();
}

#[test]
fn a_gateway_that_the_server_has_no_more_is_said_to_have_ended_and_keeps_its_name() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.clock = 400;
    rig.push(&dana, vec![item(2, 350, "mail gateway", None, None)]);
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    rig.all_were(&dana, &id);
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
fn nobody_can_be_joined_with_a_gateway_or_own_the_team_as_one_or_be_invited_as_one() {
    let (mut rig, dana, sam) = with_a_board();
    let mail = rig.joins("mail gateway", Carries::Email);
    let (id, sams) = (rig.person(&mail).unwrap(), rig.person(&sam).unwrap());
    let entries = rig.log.len();
    for (path, body) in [
        ("join", json!({"into": id, "person_id": sams})),
        ("join", json!({"into": sams, "person_id": id})),
        ("part", json!({"principal_ref": mail.principal})),
        ("part", json!({"person_id": id})),
        ("owner", json!({"person_id": id, "owner": true})),
        ("owner", json!({"person_id": id, "owner": false})),
        ("invite", json!({"person_id": id})),
        ("transfer", json!({"principal_ref": mail.principal})),
    ] {
        let of = if path == "transfer" { "team" } else { "board" };
        let error = rig
            .of_member(&dana, &format!("/v1/{of}/{path}"), body)
            .unwrap_err();
        assert_eq!(
            (error.code, reason(&error)),
            (Code::Conflict, "is_a_gateway"),
            "{path}"
        );
    }
    // Whoever runs the server is told so too.
    let now = rig.now();
    let error = set_owner(&mut rig.state, &rig.team, &mail.principal, now).unwrap_err();
    assert_eq!(reason(&error), "is_a_gateway");
    assert_eq!(rig.log.len(), entries);
    // Whoever is no owner is told what they are told of anybody.
    let error = rig.of_member(&sam, "/v1/board/join", json!({"into": id, "person_id": sams}));
    assert_ne!(reason(&error.unwrap_err()), "is_a_gateway");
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
fn only_a_person_made_of_nothing_but_the_gateways_own_computer_is_the_gateway_from_the_boards_first_moment() {
    // Nobody else, a colleague's computer by the same label, one that left, and work that has the label.
    for (how, beside) in [(0, 0), (1, 1), (2, 1), (3, 1)] {
        let (mut rig, dana) = Rig::new("dana");
        let mail = rig.join("mail gateway");
        let kim = (how == 1 || how == 2).then(|| rig.join("mail gateway"));
        if how == 2 {
            rig.leave(kim.as_ref().unwrap());
        }
        let by = if how == 3 { "mail gateway" } else { "dana" };
        rig.push(&dana, vec![item(1, 150, by, None, None)]);
        let said = Gateways {
            running: BTreeMap::from([(mail.principal.clone(), Carries::Email)]),
            all: true,
            just_made: true,
            ..Gateways::default()
        };
        let (now, team) = (rig.now(), rig.team.clone());
        let of_team = access::gateways(&mut rig.state, &team, &said, now, &mut rig.entropy);
        rig.log.extend(of_team.entry.into_iter().chain(of_team.more));
        rig.holds(&said.running);
        let names = rig.names(&dana);
        let called = names.iter().filter(|name| *name == "mail gateway");
        assert_eq!(called.count(), beside, "{how} {names:?}");
        if how == 1 {
            let entry = rig.entry(Carries::Email);
            assert_ne!(rig.person(kim.as_ref().unwrap()), Some(entry));
        }
        // The word stands: the same again, as at the next start, finds nothing to say.
        let entries = rig.log.len();
        rig.runs(&[(&mail, Carries::Email)], true);
        assert_eq!(rig.log.len(), entries, "{how}");
    }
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

#[test]
fn what_a_gateway_is_called_by_itself_is_free_for_somebody_else() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let gateway = rig.person(&mail).unwrap();
    rig.all_were(&dana, &gateway);
    // Whoever joins with it as their label is somebody at once, and a colleague can be given it.
    let laptop = rig.join("email");
    let theirs = rig.person(&laptop).unwrap();
    assert_ne!(theirs, gateway);
    let sam = rig.join("lee");
    let sam_id = rig.person(&sam).unwrap();
    rig.runs(&[], true);
    let named = json!({"person_id": sam_id, "name": "Slack"});
    assert_eq!(
        rig.owner(&dana, "/v1/board/name", named).unwrap()["name"],
        "Slack"
    );
    // What somebody called it is its name, and nobody else's.
    let post = json!({"person_id": gateway, "name": "Post"});
    rig.owner(&dana, "/v1/board/name", post).unwrap();
    let error = rig
        .owner(
            &dana,
            "/v1/board/name",
            json!({"person_id": sam_id, "name": "Post"}),
        )
        .unwrap_err();
    assert_eq!(reason(&error), "name_taken");
    // Its own label can be what it is called, too.
    let label = json!({"person_id": gateway, "name": "mail gateway"});
    let named = rig.owner(&dana, "/v1/board/name", label).unwrap();
    assert_eq!(
        (&named["name"], &named["changed"]),
        (&json!("mail gateway"), &json!(true))
    );
    rig.done();
}

#[test]
fn a_gateway_that_was_put_out_of_the_team_is_there_no_more() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    let ban = json!({"principal_ref": mail.principal, "ban": true});
    rig.of_member(&dana, "/v1/team/revoke-member", ban).unwrap();
    assert!(rig.on_board(&id).gateway.unwrap().ended);
    // The server that runs it all the same says so each minute, and it changes nothing.
    let entries = rig.log.len();
    rig.runs(&[(&mail, Carries::Email)], true);
    rig.runs(&[(&mail, Carries::Email)], false);
    assert_eq!(rig.log.len(), entries);
    assert!(rig.on_board(&id).gateway.unwrap().ended);
    rig.done();
}

#[test]
fn the_servers_word_about_a_gateway_gives_it_no_owners_place() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let id = rig.person(&mail).unwrap();
    assert!(!rig.state.teams[&rig.team].people.ties[&mail.principal].confirmed);
    assert_eq!(id, rig.entry(Carries::Email));
    // An owner whose computer runs under a gateway's name stays the person they are.
    let dana_id = rig.person(&dana).unwrap();
    rig.runs(&[(&dana, Carries::Slack), (&mail, Carries::Email)], true);
    assert_eq!(rig.on_board(&dana_id).gateway, None);
    rig.done();
}

#[test]
fn what_somebody_does_goes_along_when_two_turn_out_to_be_one() {
    let (mut rig, dana, sam) = with_a_board();
    let laptop = rig.join("samuel");
    let (sam_id, other) = (rig.person(&sam).unwrap(), rig.person(&laptop).unwrap());
    rig.describe(&dana, &other, "Design").unwrap();
    let join = json!({"into": sam_id, "person_id": other});
    rig.owner(&dana, "/v1/board/join", join).unwrap();
    assert_eq!(rig.on_board(&sam_id).says, "Design");
    // What the one they are had already stays.
    let third = rig.join("sammy");
    let third_id = rig.person(&third).unwrap();
    rig.describe(&dana, &third_id, "Something else").unwrap();
    let join = json!({"into": sam_id, "person_id": third_id});
    rig.owner(&dana, "/v1/board/join", join).unwrap();
    assert_eq!(rig.on_board(&sam_id).says, "Design");
    rig.done();
}

#[test]
fn a_line_that_only_the_board_has_is_taken_away_as_well() {
    let (mut rig, dana, sam) = with_a_board();
    let id = rig.person(&sam).unwrap();
    rig.describe(&dana, &id, "Design").unwrap();
    // A server from before this one ran on its data in between, and kept nothing that it did not know.
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    team.people.persons.get_mut(&id).unwrap().says = None;
    assert_eq!(rig.on_board(&id).says, "Design");
    rig.describe(&sam, &id, "").unwrap();
    assert_eq!(rig.on_board(&id).says, "");
}

#[test]
fn a_gateway_that_an_owner_joined_with_a_person_before_is_set_apart_and_the_owner_is_told() {
    // Either can have been joined into the other.
    for is_into_kim in [true, false] {
        let (mut rig, dana, mail) = Rig::with_mail();
        let laptop = rig.join("kim");
        let (kim, was) = (rig.person(&laptop).unwrap(), rig.person(&mail).unwrap());
        rig.clock = 400;
        rig.push(&dana, vec![item(2, 390, "mail gateway", Some(&was), None)]);
        // Kim signed in, and owns the team too.
        let link = invites_as(&mut rig, &dana, &kim);
        rig.sign_in("kim", Some(&link)).unwrap();
        rig.of_member(&dana, "/v1/board/owner", json!({"person_id": kim, "owner": true}))
            .unwrap();
        let (into, id) = if is_into_kim { (&kim, &was) } else { (&was, &kim) };
        rig.owner(&dana, "/v1/board/join", json!({"into": into, "person_id": id}))
            .unwrap();
        rig.runs(&[(&mail, Carries::Email)], true);
        let entry = rig.entry(Carries::Email);
        // Who the two were stays with all of it, by the name that they had as one.
        let name = if is_into_kim { "kim" } else { "mail gateway" };
        assert_eq!(rig.alone(), [into.as_str()]);
        assert_eq!(rig.told_apart(&dana, &entry), [name]);
        assert_eq!(rig.before(&dana, &entry), Value::Null);
        assert_eq!(rig.person(&laptop).as_ref(), Some(into));
        assert_eq!(rig.person_of("kim").as_ref(), Some(into));
        assert!(rig.state.teams[&rig.team].is_owner_person(into));
        assert!(!rig.state.teams[&rig.team].is_owner_person(&entry));
        assert_eq!(rig.names(&dana), ["Email", "dana", name, "sam"]);
        assert_eq!(&maker(&rig, 2).1, into);
        // It is said once. It is no news any more after a month.
        let entries = rig.log.len();
        rig.runs(&[(&mail, Carries::Email)], false);
        rig.leave(&laptop);
        rig.runs(&[(&mail, Carries::Email)], true);
        assert_eq!(rig.on_board(&kim).name, name);
        assert_eq!(rig.log.len(), entries + 1);
        rig.clock += 30 * 24 * 3600 + 200;
        assert_eq!(rig.told_apart(&dana, &entry), Vec::<String>::new());
        rig.done();
    }
}

#[test]
fn whoever_was_joined_with_an_entry_on_an_older_server_is_set_apart_from_it() {
    for is_into_kim in [true, false] {
        let (mut rig, dana, mail) = Rig::with_mail();
        let (laptop, desk) = (rig.join("kim"), rig.join("kims-desk"));
        let (kim, at_desk) = (rig.person(&laptop).unwrap(), rig.person(&desk).unwrap());
        rig.runs(&[(&mail, Carries::Email)], true);
        let entry = rig.entry(Carries::Email);
        rig.on_an_older_server();
        let (into, id) = if is_into_kim {
            (&kim, &entry)
        } else {
            (&entry, &kim)
        };
        rig.joined_there(into, id);
        // The desk was joined with them afterwards.
        let now = rig.state.teams[&rig.team].people.now(&kim).to_owned();
        rig.joined_there(&now, &at_desk);
        rig.runs(&[(&mail, Carries::Email)], true);
        assert_eq!(rig.alone().len(), 1);
        let one = rig.person(&laptop).unwrap();
        assert_eq!(rig.person(&desk).as_ref(), Some(&one));
        assert!([&kim, &at_desk].contains(&&one));
        assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
        assert_eq!(rig.on_board(&entry).name, "Email");
        assert_eq!(rig.on_board(&one).gateway, None);
        let entries = rig.log.len();
        rig.runs(&[(&mail, Carries::Email)], true);
        assert_eq!(rig.log.len(), entries);
        assert_eq!(rig.told_apart(&dana, &entry).len(), 1);
    }
}

#[test]
fn an_account_or_a_computer_that_became_a_gateway_on_an_older_server_is_a_person_of_its_own() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    rig.on_an_older_server();
    // Somebody was let in as it there, and an owner confirmed a computer with the label "Email" as it.
    let link = rig.lets_in_there(&dana, "Kim Lee", &entry);
    let laptop = rig.join("lee");
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    let tie = team.people.ties.get_mut(&laptop.principal).unwrap();
    entry.clone_into(&mut tie.person_id);
    tie.confirmed = true;
    rig.runs(&[(&mail, Carries::Email)], true);
    let one = rig.person_of("Kim Lee").unwrap();
    assert_ne!(one, link);
    assert_ne!(one, entry);
    assert_eq!(rig.person(&laptop).as_ref(), Some(&one));
    assert_eq!(rig.on_board(&one).gateway, None);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
    assert_eq!(rig.alone(), [one.as_str()]);
}

#[test]
fn two_gateways_that_an_owner_joined_with_each_other_are_two() {
    // Before they had entries, and on an older server after that.
    for had_entries in [false, true] {
        let (mut rig, dana, mail) = Rig::with_mail();
        let slack = rig.join("slack gateway");
        let both = [(&mail, Carries::Email), (&slack, Carries::Slack)];
        if had_entries {
            rig.runs(&both, true);
            rig.on_an_older_server();
            let (email, other) = (rig.entry(Carries::Email), rig.entry(Carries::Slack));
            rig.joined_there(&email, &other);
        } else {
            let (one, other) = (rig.person(&mail).unwrap(), rig.person(&slack).unwrap());
            rig.owner(&dana, "/v1/board/join", json!({"into": one, "person_id": other}))
                .unwrap();
        }
        rig.runs(&both, true);
        let names = rig.names(&dana);
        for (gate, carries) in both {
            assert_eq!(rig.person(gate), Some(rig.entry(carries)));
            let is_it = |name: &&String| name.as_str() == carries.name();
            assert_eq!(names.iter().filter(is_it).count(), 1, "{names:?}");
        }
    }
}

#[test]
fn an_older_server_in_between_changes_nothing_but_the_lines() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let was = rig.person(&mail).unwrap();
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    rig.all_were(&dana, &entry);
    rig.on_an_older_server();
    assert_eq!(listed(&mut rig, &dana, &entry)["gateway"]["kind"], "email");
    assert!(rig.is_gone(&entry));
    rig.runs(&[(&mail, Carries::Email)], true);
    let gateway = rig.on_board(&entry).gateway.unwrap();
    assert_eq!((gateway.name.as_str(), gateway.ended), ("Email", false));
    assert_eq!(rig.on_board(&was).id, entry, "its past stays its own");
    assert_eq!(rig.alone(), Vec::<String>::new());
    // And one that was turned off meanwhile has ended.
    rig.on_an_older_server();
    rig.runs(&[], true);
    assert!(rig.on_board(&entry).gateway.unwrap().ended);
}

#[test]
fn a_gateway_that_joined_anew_on_an_older_server_leaves_a_person_that_an_owner_can_join_with_it() {
    let (mut rig, dana, old) = Rig::with_mail();
    let was = rig.person(&old).unwrap();
    rig.clock = 400;
    rig.push(&dana, vec![item(2, 390, "mail gateway", Some(&was), None)]);
    // It joined anew beside its old member and waited, and an owner said that it is somebody of its own.
    let mail = rig.join("mail gateway");
    rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": mail.principal}))
        .unwrap();
    let anew = rig.person(&mail).unwrap();
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    let told = json!([{"person_id": anew, "name": "mail gateway"}]);
    assert_eq!(rig.before(&dana, &entry), told);
    rig.all_were(&dana, &entry);
    assert_eq!(rig.names(&dana), ["Email", "dana", "mail gateway", "sam"]);
    // While its old member is in the team it may be somebody's.
    let join = json!({"into": entry, "person_id": was});
    let error = rig.owner(&dana, "/v1/board/join", join.clone()).unwrap_err();
    assert_eq!(reason(&error), "is_a_gateway");
    assert_eq!(rig.before(&dana, &entry), Value::Null);
    rig.leave(&old);
    // An owner is told who can be typed, for as long as somebody can.
    let told = json!([{"person_id": was, "name": "mail gateway"}]);
    assert_eq!(rig.before(&dana, &entry), told);
    let turned = json!({"into": was, "person_id": entry});
    let error = rig.owner(&dana, "/v1/board/join", turned).unwrap_err();
    assert_eq!(reason(&error), "is_a_gateway");
    rig.owner(&dana, "/v1/board/join", join).unwrap();
    assert_eq!(rig.before(&dana, &entry), Value::Null);
    assert_eq!(rig.names(&dana), ["Email", "dana", "sam"]);
    assert_eq!(maker(&rig, 2), ("Email".to_owned(), entry.clone()));
    // The server's next word leaves it so.
    let entries = rig.log.len();
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.log.len(), entries);
    rig.done();
}

#[test]
fn whoever_goes_by_a_gateways_label_is_a_person_and_nobody_is_asked_about_the_gateway() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    rig.all_were(&dana, &entry);
    // By its label and by its name, before it left and after.
    for label in ["mail gateway", "Email", "email"] {
        let laptop = rig.join(label);
        let theirs = rig.person(&laptop);
        assert_ne!(theirs.as_ref(), Some(&rig.entry(Carries::Email)));
        if label != "email" {
            assert!(theirs.is_some(), "{label} waits for nobody");
        }
    }
    let lines = waiting(&rig.people(&dana));
    assert!(
        lines
            .iter()
            .all(|line| line["person_id"] != json!(rig.entry(Carries::Email)))
    );
    rig.runs(&[(&mail, Carries::Email)], true);
    let people = rig.people(&dana);
    let everyone = people["people"].as_array().unwrap().iter();
    let gates = everyone.filter(|one| one.get("gateway").is_some()).count();
    assert_eq!(gates, 1);
    rig.done();
}

#[test]
fn a_file_of_a_team_that_moves_here_says_nothing_of_a_gateway() {
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let entry = rig.entry(Carries::Email);
    let gate = json!({"name": "Kim", "labels": [{"label": "kim"}], "gateway": {"kind": "email", "name": "Email", "says": "x"}});
    rig.push(
        &dana,
        vec![claim(&entry, 3, gate.clone()), claim("00000000000000aa", 1, gate)],
    );
    assert!(!rig.state.teams[&rig.team].people.persons.contains_key(&entry));
    assert_eq!(
        rig.on_board("00000000000000aa").gateway,
        None,
        "the server's own word follows"
    );
    let mail = rig.joins("mail gateway", Carries::Email);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
    let person = rig.on_board(&entry);
    assert_eq!((person.name.as_str(), person.labels.len()), ("Email", 0));
    assert_eq!(
        waiting(&rig.people(&dana))
            .iter()
            .filter(|line| line["person_id"] == json!(entry))
            .count(),
        0
    );
    rig.done();
}

#[test]
fn a_gateway_whose_label_somebody_has_is_another_and_gets_no_owners_place_either() {
    let (mut rig, dana, _) = with_a_board();
    let laptop = rig.join("slack gateway");
    let theirs = rig.person(&laptop).unwrap();
    let slack = rig.join("slack gateway");
    rig.runs(&[(&slack, Carries::Slack)], true);
    let id = rig.person(&slack).unwrap();
    assert_ne!(id, theirs);
    assert_eq!(rig.on_board(&theirs).gateway, None);
    assert_eq!(rig.on_board(&theirs).name, "slack gateway");
    assert_eq!(rig.names(&dana), ["Slack", "dana", "sam", "slack gateway"]);
    rig.done();
}

#[test]
fn a_computer_that_comes_back_is_never_the_gateway_that_it_was_joined_with() {
    // It was away when the two were set apart, or an owner said that whoever it was had been the gateway.
    for was_old in [false, true] {
        let (mut rig, dana, mail) = Rig::with_mail();
        let laptop = if was_old {
            rig.join("mail gateway")
        } else {
            rig.join("kim")
        };
        if was_old {
            let part = json!({"principal_ref": laptop.principal});
            rig.of_member(&dana, "/v1/board/part", part).unwrap();
            rig.leave(&mail);
            rig.runs(&[], true);
            let gate = rig.joins("mail gateway", Carries::Email);
            let (entry, one) = (rig.entry(Carries::Email), rig.person(&laptop).unwrap());
            rig.leave(&laptop);
            let join = json!({"into": entry, "person_id": one});
            rig.owner(&dana, "/v1/board/join", join).unwrap();
            assert_eq!(rig.person(&gate).as_ref(), Some(&entry));
        } else {
            let (kim, was) = (rig.person(&laptop).unwrap(), rig.person(&mail).unwrap());
            rig.owner(&dana, "/v1/board/join", json!({"into": was, "person_id": kim}))
                .unwrap();
            rig.leave(&laptop);
            rig.runs(&[(&mail, Carries::Email)], true);
        }
        rig.join_again(&laptop, "kim");
        let entry = rig.entry(Carries::Email);
        let one = rig.person(&laptop).unwrap();
        assert_ne!(one, entry);
        assert_eq!(rig.on_board(&one).gateway, None);
        // An owner can say whose it is, as of any computer.
        let dana_id = rig.person(&dana).unwrap();
        rig.owner(
            &dana,
            "/v1/board/join",
            json!({"into": dana_id, "person_id": one}),
        )
        .unwrap();
        rig.done();
    }
}

#[test]
fn a_computer_that_an_older_server_left_with_the_entry_is_a_person_after_the_next_word() {
    let (mut rig, _, mail) = Rig::with_mail();
    let laptop = rig.join("kim");
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    rig.on_an_older_server();
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    let tie = team.people.ties.get_mut(&laptop.principal).unwrap();
    entry.clone_into(&mut tie.person_id);
    tie.confirmed = false;
    rig.runs(&[(&mail, Carries::Email)], true);
    let one = rig.person(&laptop).unwrap();
    assert_ne!(one, entry);
    assert_eq!(rig.on_board(&one).name, "kim");
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
}

#[test]
fn what_somebody_wrote_while_they_waited_is_theirs_and_no_gateways() {
    for with_kim in [false, true] {
        let (mut rig, dana, mail) = Rig::with_mail();
        let was = rig.person(&mail).unwrap();
        // With a colleague whom an owner joined with it, or alone.
        if with_kim {
            let desk = rig.join("kim");
            let kim = rig.person(&desk).unwrap();
            rig.owner(&dana, "/v1/board/join", json!({"into": was, "person_id": kim}))
                .unwrap();
        }
        // With the gateway's label it waits, and the owner says that it is that one.
        let laptop = rig.join("mail gateway");
        let waiting_id = rig.state.teams[&rig.team].people.waiting_id_of(&laptop.principal);
        let waiting_id = waiting_id.unwrap().to_owned();
        rig.clock = 400;
        rig.push(
            &laptop,
            vec![item_of_waiting(2, 390, "mail gateway", &waiting_id)],
        );
        rig.confirms_all(&dana);
        assert_eq!(rig.person(&laptop).as_ref(), Some(&was));
        rig.runs(&[(&mail, Carries::Email)], true);
        let entry = rig.entry(Carries::Email);
        let one = rig.person(&laptop).unwrap();
        assert_ne!(one, entry);
        assert_eq!(maker(&rig, 2).1, one);
        rig.done();
    }
}

#[test]
fn a_word_about_one_gateway_makes_nobody_of_another() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let slack = rig.join("slack gateway");
    let both = [(&mail, Carries::Email), (&slack, Carries::Slack)];
    rig.runs(&both, true);
    let names = rig.names(&dana);
    // An older server forgot which installations are the gateways'.
    rig.on_an_older_server();
    rig.says_one(&mail, Carries::Email);
    assert_eq!(rig.names(&dana), names);
    rig.runs(&both, true);
    assert_eq!(rig.names(&dana), names);
    assert_eq!(
        rig.told_apart(&dana, &rig.entry(Carries::Slack)),
        Vec::<String>::new()
    );
    assert_eq!(rig.person(&slack), Some(rig.entry(Carries::Slack)));
}

#[test]
fn somebody_whom_an_owner_took_for_the_gateway_keeps_what_is_theirs() {
    let (mut rig, dana, _) = with_a_board();
    // Kim has two computers, one with the gateway's label, and an owner said that the gateway is Kim as well.
    let (old, desk) = (rig.join("mail gateway"), rig.join("kim"));
    let (one, kim) = (rig.person(&old).unwrap(), rig.person(&desk).unwrap());
    rig.clock = 400;
    rig.push(&old, vec![item(2, 390, "mail gateway", Some(&one), None)]);
    rig.owner(&dana, "/v1/board/join", json!({"into": one, "person_id": kim}))
        .unwrap();
    let mail = rig.join("mail gateway");
    rig.confirms_all(&dana);
    assert_eq!(rig.person(&mail).as_ref(), Some(&one));
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
    for theirs in [&old, &desk] {
        assert_eq!(rig.person(theirs).as_ref(), Some(&one));
    }
    assert_eq!(maker(&rig, 2).1, one);
    assert_eq!(rig.told_apart(&dana, &entry).len(), 1);
    rig.done();
}

#[test]
fn a_gateways_earlier_self_goes_to_it_by_an_owners_word_alone() {
    // The server's bookkeeping has its earlier member, or does not know it any more.
    for has_both in [false, true] {
        let (mut rig, dana, old) = Rig::with_mail();
        let was = rig.person(&old).unwrap();
        rig.clock = 400;
        rig.push(&dana, vec![item(2, 390, "mail gateway", Some(&was), None)]);
        // Its state was lost, it joined anew, and an owner confirmed that it is the one it was.
        let mail = rig.join("mail gateway");
        rig.confirms_all(&dana);
        assert_eq!(rig.person(&mail).as_ref(), Some(&was));
        let entry = rig.entry(Carries::Email);
        if has_both {
            rig.runs_of(&[(&mail, Carries::Email)], &[(&old, Carries::Email)], true);
        } else {
            rig.leave(&old);
            rig.runs(&[(&mail, Carries::Email)], true);
        }
        assert_eq!(rig.names(&dana), ["Email", "dana", "mail gateway", "sam"]);
        assert_eq!(maker(&rig, 2).1, was);
        // An owner is told one thing of it.
        let told = json!([{"person_id": was, "name": "mail gateway"}]);
        assert_eq!(rig.before(&dana, &entry), told);
        assert_eq!(rig.told_apart(&dana, &entry), Vec::<String>::new());
        rig.all_were(&dana, &entry);
        assert_eq!(rig.names(&dana), ["Email", "dana", "sam"]);
        assert_eq!(maker(&rig, 2), ("Email".to_owned(), entry.clone()));
        rig.done();
    }
}

#[test]
fn a_colleague_whose_computer_left_before_the_update_keeps_what_they_did() {
    // With the gateway's label, before the board was here: only the label made the two one.
    let (mut rig, dana) = Rig::new("dana");
    let (old, mail) = (rig.join("mail gateway"), rig.join("mail gateway"));
    rig.push(&dana, vec![item(1, 90, "dana", None, None)]);
    let one = rig.person(&old).unwrap();
    assert_eq!(rig.person(&mail).as_ref(), Some(&one));
    rig.clock = 400;
    rig.push(&old, vec![item(2, 390, "mail gateway", Some(&one), None)]);
    rig.leave(&old);
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(maker(&rig, 2).1, one);
    assert_eq!(rig.names(&dana), ["Email", "dana", "mail gateway"]);
    rig.done();
    // And by an owner's words, where another computer of theirs was joined with it.
    let (mut rig, dana, _) = with_a_board();
    let (old, desk) = (rig.join("mail gateway"), rig.join("kim"));
    let (one, kim) = (rig.person(&old).unwrap(), rig.person(&desk).unwrap());
    rig.clock = 400;
    rig.push(&old, vec![item(2, 390, "mail gateway", Some(&one), None)]);
    rig.owner(&dana, "/v1/board/join", json!({"into": one, "person_id": kim}))
        .unwrap();
    let mail = rig.join("mail gateway");
    rig.confirms_all(&dana);
    rig.leave(&old);
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.person(&mail), Some(rig.entry(Carries::Email)));
    assert_eq!(rig.person(&desk).as_ref(), Some(&one));
    assert_eq!(maker(&rig, 2).1, one);
    rig.done();
}

#[test]
fn whoever_is_known_from_elsewhere_never_goes_along_with_a_gateways_past() {
    for (nth, more) in [
        json!({"not_here": true}),
        json!({"named": {"by_id": "00000000000000ab", "at": "2027-01-15T08:00:00Z"}}),
        json!({}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut rig = Rig::moving();
        let dana = rig.join("dana");
        let (was, kim) = ("00000000000000ab", "00000000000000ac");
        let one = json!({"name": "mail gateway", "labels": [{"label": "mail gateway"}]});
        let mut led = json!({"name": "Kim Ortiz", "into": was});
        for (name, value) in more.as_object().unwrap() {
            led[name] = value.clone();
        }
        rig.push(&dana, vec![claim(was, 1, one), claim(kim, 1, led)]);
        rig.joins("mail gateway", Carries::Email);
        let entry = rig.entry(Carries::Email);
        let join = json!({"into": entry, "person_id": was});
        rig.owner(&dana, "/v1/board/join", join).unwrap();
        let now = rig.state.teams[&rig.team].people.now(kim).to_owned();
        assert_ne!(now, entry, "{nth}");
        rig.done();
    }
}

#[test]
fn a_gateway_that_was_a_person_for_a_while_leaves_one_whom_an_owner_can_join_with_it() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let running = [(&mail, Carries::Email)];
    rig.runs(&running, true);
    let entry = rig.entry(Carries::Email);
    // An older server let the team be given to it, and whoever runs the server gave it back.
    rig.on_an_older_server();
    let owner = |rig: &mut Rig, who: &Member| {
        let team = rig.state.teams.get_mut(&rig.team).unwrap();
        who.principal.clone_into(&mut team.created_by);
    };
    owner(&mut rig, &mail);
    rig.runs(&running, true);
    assert_ne!(rig.person(&mail).as_ref(), Some(&entry));
    owner(&mut rig, &dana);
    rig.runs(&running, true);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
    assert_eq!(rig.before(&dana, &entry).as_array().map(Vec::len), Some(2));
    rig.all_were(&dana, &entry);
    assert_eq!(rig.names(&dana), ["Email", "dana", "sam"]);
}

#[test]
fn whoever_was_joined_with_one_of_two_gateways_that_were_joined_with_each_other_is_who_they_were() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let slack = rig.join("slack gateway");
    let kim = rig.join("kim");
    let running = [(&mail, Carries::Email), (&slack, Carries::Slack)];
    rig.runs(&running, true);
    let one = rig.person(&kim).unwrap();
    let named = json!({"person_id": one, "name": "Kim Ortiz"});
    rig.owner(&dana, "/v1/board/name", named).unwrap();
    rig.clock = 400;
    rig.push(&kim, vec![item(2, 390, "kim", Some(&one), None)]);
    let (mail_is, slack_is) = (rig.entry(Carries::Email), rig.entry(Carries::Slack));
    rig.all_were(&dana, &mail_is);
    rig.all_were(&dana, &slack_is);
    for (inner, outer) in [(&slack_is, &mail_is), (&mail_is, &slack_is)] {
        rig.on_an_older_server();
        rig.joined_there(inner, &one);
        rig.joined_there(outer, inner);
        rig.runs(&running, true);
        assert_eq!(rig.person(&kim).as_ref(), Some(&one));
        assert_eq!(rig.person(&mail).as_ref(), Some(&mail_is));
        assert_eq!(rig.person(&slack).as_ref(), Some(&slack_is));
        assert_eq!(maker(&rig, 2).1, one);
        // Nobody can say whose a name was that was given while they were one, and so no gateway has it.
        assert_eq!(rig.names(&dana), ["Email", "Slack", "dana", "kim", "sam"]);
        let named = json!({"person_id": one, "name": "Kim Ortiz"});
        rig.owner(&dana, "/v1/board/name", named).unwrap();
    }
    rig.done();
}

#[test]
fn whoever_has_nothing_any_more_comes_out_of_a_gateway_too() {
    // Kim's account ended, and Lee waited there with the gateway's label. An older server led both to the entry.
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    rig.all_were(&dana, &entry);
    rig.on_an_older_server();
    let (kim, lee) = ("00000000000000aa", "00000000000000ab");
    for (id, name) in [(kim, "Kim Ortiz"), (lee, "mail gateway")] {
        let person = brigade_core::people::Person {
            name: name.to_owned(),
            into: entry.clone(),
            ..Default::default()
        };
        let team = rig.state.teams.get_mut(&rig.team).unwrap();
        team.people.persons.insert(id.to_owned(), person);
    }
    rig.runs(&[(&mail, Carries::Email)], true);
    for id in [kim, lee] {
        assert_eq!(rig.state.teams[&rig.team].people.now(id), id);
    }
    assert_eq!(rig.told_apart(&dana, &entry), ["Kim Ortiz"]);
    assert_eq!(
        rig.before(&dana, &entry),
        json!([{"person_id": lee, "name": "mail gateway"}])
    );
    rig.all_were(&dana, &entry);
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.state.teams[&rig.team].people.now(kim), kim);
    assert_eq!(rig.state.teams[&rig.team].people.now(lee), entry);
}

#[test]
fn an_owners_place_and_an_account_come_out_of_two_entries_that_were_joined_with_each_other() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let (slack, kim) = (rig.join("slack gateway"), rig.join("kim"));
    let running = [(&mail, Carries::Email), (&slack, Carries::Slack)];
    rig.runs(&running, true);
    let one = rig.person(&kim).unwrap();
    let (mail_is, slack_is) = (rig.entry(Carries::Email), rig.entry(Carries::Slack));
    rig.on_an_older_server();
    // Kim into Slack, who is made an owner there and signs in, and Slack into Email.
    rig.joined_there(&slack_is, &one);
    rig.lets_in_there(&dana, "account of kim", &slack_is);
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    team.owners.persons.insert(
        slack_is.clone(),
        serde_json::from_value(json!({"at": 1_800_000_300_000_000_000_i64, "by": {}})).unwrap(),
    );
    rig.joined_there(&mail_is, &slack_is);
    rig.runs(&running, true);
    assert_eq!(rig.person(&kim).as_ref(), Some(&one));
    assert_eq!(rig.person_of("account of kim").as_ref(), Some(&one));
    let team = &rig.state.teams[&rig.team];
    assert!(team.is_owner_person(&one));
    assert!(!team.is_owner_person(&mail_is) && !team.is_owner_person(&slack_is));
}

#[test]
fn a_computer_that_came_back_by_another_label_still_says_that_somebody_stands_there() {
    // Kim's computer had the gateway's label, has another one by now, and somebody else was joined with them.
    for is_into in [true, false] {
        let (mut rig, dana, _) = with_a_board();
        let kim = rig.join("mail gateway");
        let one = rig.person(&kim).unwrap();
        rig.clock = 400;
        rig.push(&kim, vec![item(2, 390, "mail gateway", Some(&one), None)]);
        let lee = rig.join("lee");
        let other = rig.person(&lee).unwrap();
        let (into, person) = if is_into { (&one, &other) } else { (&other, &one) };
        rig.owner(
            &dana,
            "/v1/board/join",
            json!({"into": into, "person_id": person}),
        )
        .unwrap();
        rig.leave(&kim);
        rig.comes_back_there(&kim, "kim");
        let mail = rig.join("mail gateway");
        rig.confirms_all(&dana);
        rig.runs(&[(&mail, Carries::Email)], true);
        let entry = rig.entry(Carries::Email);
        assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
        assert_ne!(rig.person(&kim).as_ref(), Some(&entry));
        assert_ne!(maker(&rig, 2).1, entry, "{is_into}");
    }
}

#[test]
fn an_account_comes_out_of_two_gateways_that_were_one_as_the_person_it_was() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let teams = rig.join("Microsoft Teams gateway");
    let kim = rig.join("kim");
    let (one, was, other) = (
        rig.person(&kim).unwrap(),
        rig.person(&mail).unwrap(),
        rig.person(&teams).unwrap(),
    );
    // None of the two has an entry yet, whoever signs in there is let in as the one that all of them are, and owns the team too.
    rig.joined_there(&was, &one);
    rig.lets_in_there(&dana, "account of kim", &was);
    rig.joined_there(&was, &other);
    let owner = json!({"person_id": was, "owner": true});
    let _ = rig.of_member(&dana, "/v1/board/owner", owner);
    rig.runs(&[(&mail, Carries::Email), (&teams, Carries::MsTeams)], true);
    let entries = Carries::ALL.map(|carries| rig.entry(carries));
    let now = rig.person_of("account of kim").unwrap();
    assert!(!entries.contains(&now));
    assert_eq!(rig.person(&kim).as_ref(), Some(&now));
    let people = &rig.state.teams[&rig.team].people;
    let owners = rig.state.teams[&rig.team].owners.persons.keys();
    assert!(
        owners
            .into_iter()
            .all(|id| !entries.iter().any(|entry| entry == people.now(id)))
    );
}

#[test]
fn whoever_signed_in_from_their_own_computer_keeps_their_account_and_stars_when_they_are_taken_out() {
    // Each into another entry, both into one, and the entry into the one with the other in it.
    for how in 0..3 {
        let (mut rig, dana, mail) = Rig::with_mail();
        let (slack, kim, lee) = (rig.join("slack gateway"), rig.join("kim"), rig.join("lee"));
        let running = [(&mail, Carries::Email), (&slack, Carries::Slack)];
        rig.runs(&running, true);
        let (one, other) = (rig.person(&kim).unwrap(), rig.person(&lee).unwrap());
        let (mail_is, slack_is) = (rig.entry(Carries::Email), rig.entry(Carries::Slack));
        rig.on_an_older_server();
        rig.signs_in_from(&dana, &kim, "account of kim");
        rig.signs_in_from(&dana, &lee, "account of lee");
        // What goes with an account that ends, if only for a moment.
        let team = rig.state.teams.get_mut(&rig.team).unwrap();
        for id in [&one, &other] {
            team.access.stars.insert(id.clone(), vec!["item:1".to_owned()]);
        }
        // An owner's place goes from the entry to one of them, which looks at every account anew.
        let team = rig.state.teams.get_mut(&rig.team).unwrap();
        let place = if how == 0 { &slack_is } else { &mail_is };
        team.owners.persons.insert(
            place.clone(),
            serde_json::from_value(json!({"at": 1_800_000_300_000_000_000_i64, "by": {}})).unwrap(),
        );
        rig.joined_there(if how == 0 { &slack_is } else { &mail_is }, &other);
        if how == 2 {
            rig.joined_there(&one, &mail_is);
        } else {
            rig.joined_there(&mail_is, &one);
        }
        let had = rig.let_in();
        assert_eq!(had.len(), 2, "{how}");
        rig.runs(&running, true);
        assert_eq!(rig.let_in(), had, "{how}");
        let signed_in = ["account of kim", "account of lee"].map(|account| rig.person_of(account).unwrap());
        assert_eq!(rig.person(&kim).as_ref(), Some(&signed_in[0]), "{how}");
        assert_eq!(rig.person(&lee).as_ref(), Some(&signed_in[1]), "{how}");
        assert!(
            !signed_in.iter().any(|id| [&mail_is, &slack_is].contains(&id)),
            "{how}"
        );
        let access = &rig.state.teams[&rig.team].access;
        assert_eq!(access.stars.len(), 2, "{how}");
        let owners = &rig.state.teams[&rig.team].owners.persons;
        assert!(
            ![&mail_is, &slack_is].iter().any(|id| owners.contains_key(*id)),
            "{how}"
        );
        let accounts = access.accounts.values();
        assert!(
            accounts.into_iter().all(|account| account.invited.is_none()),
            "{how}"
        );
    }
}

#[test]
fn whoever_has_a_name_of_their_own_is_no_gateways_past_while_they_have_it() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let one = rig.person(&mail).unwrap();
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    let asked = rig.before(&dana, &entry);
    assert_eq!(asked[0]["person_id"], one.as_str());
    let named = |rig: &mut Rig, name: &str| {
        let name = json!({"person_id": one, "name": name});
        rig.owner(&dana, "/v1/board/name", name).unwrap();
    };
    named(&mut rig, "Robin Vale");
    assert_eq!(rig.before(&dana, &entry), Value::Null);
    let join = json!({"into": entry, "person_id": one});
    let error = rig.owner(&dana, "/v1/board/join", join.clone()).unwrap_err();
    assert_eq!(reason(&error), "is_a_gateway");
    // The name is taken away, and the question is there again.
    named(&mut rig, "");
    assert_eq!(rig.before(&dana, &entry), asked);
    rig.owner(&dana, "/v1/board/join", join).unwrap();
}

#[test]
fn whoever_owned_the_team_and_left_is_no_gateways_past() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let owner = rig.join("mail gateway");
    let one = rig.person(&owner).unwrap();
    // Sam is an owner by name, so the team has one when its owning computer has left.
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    team.people.ties.get_mut(&sam.principal).unwrap().confirmed = true;
    team.owners.persons.insert(
        sams,
        serde_json::from_value(json!({"at": 1_800_000_300_000_000_000_i64, "by": {}})).unwrap(),
    );
    let give = json!({"principal_ref": owner.principal});
    rig.of_member(&dana, "/v1/team/transfer", give).unwrap();
    rig.leave(&owner);
    let mail = rig.join("mail gateway");
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    assert_eq!(rig.state.teams[&rig.team].owner(), Some(owner.principal.as_str()));
    assert_eq!(rig.before(&sam, &entry), Value::Null);
    let join = json!({"into": entry, "person_id": one});
    let error = rig.owner(&sam, "/v1/board/join", join).unwrap_err();
    assert_eq!(reason(&error), "is_a_gateway");
    assert!(!rig.state.teams[&rig.team].is_shown_as_owner(&entry));
}

#[test]
fn nothing_of_a_colleague_whose_computer_left_goes_to_a_gateway_by_itself() {
    // The entry was joined into them on an older server.
    let (mut rig, dana, mail) = Rig::with_mail();
    let running = [(&mail, Carries::Email)];
    rig.runs(&running, true);
    let entry = rig.entry(Carries::Email);
    let laptop = rig.join("mail gateway");
    let part = json!({"principal_ref": laptop.principal});
    rig.of_member(&dana, "/v1/board/part", part).unwrap();
    let kim = rig.person(&laptop).unwrap();
    rig.on_an_older_server();
    rig.joined_there(&kim, &entry);
    rig.leave(&laptop);
    rig.runs(&running, true);
    assert_eq!(rig.state.teams[&rig.team].people.now(&kim), kim);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));

    // The gateway was parted there, and their computer confirmed as whom that made.
    let (mut rig, dana_too, mail) = Rig::with_mail();
    rig.of_member(
        &dana_too,
        "/v1/board/part",
        json!({"principal_ref": mail.principal}),
    )
    .unwrap();
    let one = rig.person(&mail).unwrap();
    let laptop = rig.join("mail gateway");
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    let mut tie = team.people.ties[&mail.principal].clone();
    one.clone_into(&mut tie.person_id);
    team.people.waiting.remove(&laptop.principal);
    team.people.ties.insert(laptop.principal.clone(), tie);
    rig.leave(&laptop);
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.state.teams[&rig.team].people.now(&one), one);

    // Both stood at one person, who was joined with another gateway.
    let (mut rig, dana) = Rig::new("dana");
    let (laptop, mail, slack) = (
        rig.join("mail gateway"),
        rig.join("mail gateway"),
        rig.join("slack gateway"),
    );
    rig.push(&dana, vec![item(1, 90, "dana", None, None)]);
    let (one, other) = (rig.person(&laptop).unwrap(), rig.person(&slack).unwrap());
    rig.owner(&dana, "/v1/board/join", json!({"into": other, "person_id": one}))
        .unwrap();
    rig.leave(&laptop);
    rig.runs(&[(&mail, Carries::Email), (&slack, Carries::Slack)], true);
    assert_eq!(rig.state.teams[&rig.team].people.now(&one), other);
    assert_ne!(rig.entry(Carries::Slack), other);
    rig.done();
}

#[test]
fn nobody_is_told_that_a_colleague_may_be_the_gateway_because_of_a_computer_at_its_entry() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let (laptop, desk) = (rig.join("lee"), rig.join("kim"));
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    rig.all_were(&dana, &entry);
    rig.on_an_older_server();
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    let tie = team.people.ties.get_mut(&laptop.principal).unwrap();
    entry.clone_into(&mut tie.person_id);
    rig.comes_back_there(&laptop, "kim");
    rig.leave(&laptop);
    rig.leave(&desk);
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.before(&dana, &entry), Value::Null);
    // And the computer is somebody's when it is there again, also in a team that is full.
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    for n in 0.. {
        if team.people.persons.len() >= MAX_PEOPLE {
            break;
        }
        let person = brigade_core::people::Person {
            name: format!("person {n}"),
            ..Default::default()
        };
        team.people
            .persons
            .insert(format!("{:016x}", 0xf000_0000_u64 + n), person);
    }
    rig.join_again(&laptop, "kim");
    assert_ne!(rig.person(&laptop).as_ref(), Some(&entry));
}

#[test]
fn what_a_gateway_wrote_with_elsewhere_goes_along_when_an_owner_says_who_it_was() {
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let (was, waited) = ("00000000000000ab", "00000000000000ac");
    let one = json!({"name": "mail gateway", "labels": [{"label": "mail gateway"}]});
    let led = json!({"name": "mail gateway", "into": was});
    rig.push(
        &dana,
        vec![
            claim(was, 1, one),
            claim(waited, 1, led),
            item(2, 90, "mail gateway", Some(waited), None),
        ],
    );
    rig.joins("mail gateway", Carries::Email);
    let entry = rig.entry(Carries::Email);
    let join = json!({"into": entry, "person_id": was});
    rig.owner(&dana, "/v1/board/join", join).unwrap();
    assert_eq!(rig.names(&dana), ["Email", "dana"]);
    assert_eq!(maker(&rig, 2), ("Email".to_owned(), entry));
    rig.done();
}

#[test]
fn a_gateways_own_past_that_moves_to_another_server_makes_nobody() {
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let entry = rig.entry(Carries::Email);
    let past = "00000000000000ab";
    let one = json!({"name": "Email", "gateway": {"kind": "email"}});
    let led = json!({"name": "Email", "into": entry});
    rig.push(
        &dana,
        vec![
            claim(&entry, 3, one),
            claim(past, 1, led),
            item(2, 90, "mail gateway", Some(past), None),
        ],
    );
    assert!(!rig.state.teams[&rig.team].people.persons.contains_key(past));
    assert_eq!(rig.names(&dana), ["dana"]);
    rig.done();
}

#[test]
fn a_team_with_as_many_people_as_it_can_have_has_its_gateways_too() {
    let (mut rig, dana, mail) = Rig::with_mail();
    let laptop = rig.join("kim");
    let (kim, was) = (rig.person(&laptop).unwrap(), rig.person(&mail).unwrap());
    rig.owner(&dana, "/v1/board/join", json!({"into": was, "person_id": kim}))
        .unwrap();
    let team = rig.state.teams.get_mut(&rig.team).unwrap();
    let like = team.people.persons[&kim].clone();
    for n in 0.. {
        if team.people.persons.len() >= MAX_PEOPLE {
            break;
        }
        let mut one = like.clone();
        (one.name, one.labels) = (format!("person {n}"), Vec::new());
        one.into.clear();
        team.people
            .persons
            .insert(format!("{:016x}", 0xf000_0000_u64 + n), one);
    }
    rig.runs(&[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
    assert_eq!(rig.person(&laptop).as_ref(), Some(&was));
}

#[test]
fn a_person_with_a_gateways_label_from_a_computer_of_theirs_stays_one() {
    let (mut rig, dana, _) = with_a_board();
    // Kim's old computer had the label, and an owner said that both are Kim's.
    let (old, laptop) = (rig.join("mail gateway"), rig.join("kim"));
    let (one, kim) = (rig.person(&old).unwrap(), rig.person(&laptop).unwrap());
    rig.owner(&dana, "/v1/board/join", json!({"into": kim, "person_id": one}))
        .unwrap();
    let mail = rig.join("mail gateway");
    rig.confirms_all(&dana);
    assert_eq!(rig.person(&mail).as_ref(), Some(&kim));
    rig.runs(&[(&mail, Carries::Email)], true);
    assert_eq!(rig.person(&mail), Some(rig.entry(Carries::Email)));
    assert_eq!(rig.person(&old).as_ref(), Some(&kim));
    assert_eq!(rig.on_board(&one).id, kim);
    rig.done();
}

#[test]
fn a_gateway_that_is_turned_off_at_the_update_is_an_entry_that_ended() {
    let (mut rig, dana, mail) = Rig::with_mail();
    rig.runs_of(&[], &[(&mail, Carries::Email)], true);
    let entry = rig.entry(Carries::Email);
    assert_eq!(rig.person(&mail).as_ref(), Some(&entry));
    assert!(rig.on_board(&entry).gateway.unwrap().ended);
    assert_eq!(rig.names(&dana), ["Email", "dana", "mail gateway", "sam"]);
    rig.done();
}

/// The ids that lead to a person, and those that somebody waited with and that say so of them.
fn led_to(rig: &Rig, person: &str) -> Vec<String> {
    let people = &rig.state.teams[&rig.team].people;
    let all = people.persons.iter();
    let led = all.filter(|(id, one)| people.now(id) == person || one.said == person);
    led.map(|(id, _)| id.clone()).collect()
}

/// Whatever people, an owner and an older server do, in any order: after the server's word nobody's computer or account is a gateway,
/// a gateway is its entry and nobody else, and there is one of each kind.
#[test]
fn in_no_order_does_a_person_become_a_gateway_or_a_gateway_a_person() {
    const LABELS: [&str; 6] = ["kim", "lee", "Email", "Slack", "mail gateway", "slack gateway"];
    let kinds = [
        (Carries::Email, "mail gateway"),
        (Carries::Slack, "slack gateway"),
        (Carries::MsTeams, "Microsoft Teams gateway"),
    ];
    let teams = std::env::var("ANY_ORDER_TEAMS").map_or(300_u64, |teams| teams.parse().unwrap());
    for seed in 1..=teams {
        let mut draw = Any(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (mut rig, dana, sam) = with_a_board();
        let mut humans = vec![dana, sam];
        let mut gates: Vec<Option<Member>> = vec![None, None, None];
        let mut is_off = [false; 3];
        let mut away: Vec<Member> = Vec::new();
        let mut is_older = seed % 2 == 0;
        let mut accounts: Vec<String> = Vec::new();
        let mut given: Vec<String> = Vec::new();
        // The ids of which an owner said that they were a gateway.
        let mut were: BTreeSet<String> = BTreeSet::new();
        let mut did = Vec::new();
        for step in 0..30 {
            rig.clock += 10;
            let persons = &rig.state.teams[&rig.team].people;
            let ids: Vec<String> = { persons.persons.keys() }
                .filter(|id| persons.now(id) == id.as_str())
                .cloned()
                .collect();
            let (one, other) = (draw.of(&ids), draw.of(&ids));
            let what = draw.below(24);
            did.push((what, is_older, one.clone(), other.clone()));
            match what {
                0 | 1 => humans.push(rig.join(draw.of(&LABELS))),
                2 | 3 => {
                    let at = draw.below(3);
                    let (carries, label) = kinds[at];
                    gates[at] = Some(if is_older {
                        rig.join(label)
                    } else {
                        rig.joins(label, carries)
                    });
                }
                4 | 5 if one != other && is_older => rig.joined_there(&one, &other),
                4 | 5 => {
                    let join = json!({"into": one, "person_id": other});
                    let led = led_to(&rig, &other);
                    let is_entry = Carries::ALL.iter().any(|of| rig.entry(*of) == one);
                    if rig.owner(&humans[0], "/v1/board/join", join).is_ok() && is_entry {
                        were.extend(led);
                    }
                }
                // An owner says of whoever it is that they are the gateway, or the gateway them.
                12..=14 if !is_older => {
                    let at = draw.below(3);
                    let (carries, label) = kinds[at];
                    let entry = rig.entry(carries);
                    if !ids.contains(&entry) || one == entry {
                        continue;
                    }
                    let signs_in = accounts
                        .iter()
                        .any(|account| rig.person_of(account).as_ref() == Some(&one));
                    let is_here = |who: &Member| {
                        let is_in = rig.state.teams[&rig.team].active(&who.principal);
                        is_in && rig.person(who).as_ref() == Some(&one)
                    };
                    let is_somebody = humans.iter().chain(gates.iter().flatten()).any(is_here)
                        || signs_in
                        || rig.state.teams[&rig.team].people.persons[&one]
                            .labels
                            .iter()
                            .any(|had| had.label != label);
                    let told = rig.before(&humans[0], &entry);
                    let is_told = told
                        .as_array()
                        .is_some_and(|all| all.iter().any(|was| was["person_id"] == one.as_str()));
                    let turned = json!({"into": one, "person_id": entry});
                    let error = rig.owner(&humans[0], "/v1/board/join", turned).unwrap_err();
                    assert_eq!(reason(&error), "is_a_gateway", "{seed}: {did:?}");
                    let join = json!({"into": entry, "person_id": one});
                    let led = led_to(&rig, &one);
                    match rig.owner(&humans[0], "/v1/board/join", join) {
                        Ok(_) => {
                            assert!(!is_somebody && is_told, "{seed}: {did:?}");
                            were.extend(led);
                        }
                        Err(error) => {
                            assert_eq!(reason(&error), "is_a_gateway", "{seed}: {did:?}");
                            assert!(!is_told, "{seed}: {did:?}");
                        }
                    }
                }
                6 => {
                    let at = draw.below(humans.len() + 3);
                    let gate = at.checked_sub(humans.len()).and_then(|at| gates[at].as_ref());
                    if let Some(who) = humans.get(at).or(gate) {
                        let part = json!({"principal_ref": who.principal});
                        let _ = rig.of_member(&humans[0], "/v1/board/part", part);
                    }
                }
                7 => {
                    let _ = rig.of_member(&humans[0], "/v1/board/confirm", json!({"all": true}));
                }
                8 => {
                    let account = format!("account {step}");
                    if is_older {
                        rig.lets_in_there(&humans[0], &account, &one);
                    } else {
                        rig.lets_in(&humans[0], &account);
                    }
                    accounts.push(account);
                }
                9 => {
                    let owner = json!({"person_id": one, "owner": true});
                    let _ = rig.of_member(&humans[0], "/v1/board/owner", owner);
                }
                10 => {
                    // A name of a person's, which no gateway may have after that.
                    let is_ones = |who: &Member| rig.person(who).as_ref() == Some(&one);
                    let is_persons = humans.iter().any(is_ones) && !gates.iter().flatten().any(is_ones);
                    let name = format!("Person {step}");
                    let named = json!({"person_id": one, "name": name});
                    if is_persons && rig.owner(&humans[0], "/v1/board/name", named).is_ok() {
                        given.push(name);
                    }
                }
                11 if humans.len() > 2 => {
                    let gone = humans.swap_remove(2);
                    let out = json!({"principal_ref": gone.principal});
                    // An owner is not put out, but can leave.
                    let is_out = draw.below(2) == 0
                        && rig.of_member(&humans[0], "/v1/team/revoke-member", out).is_ok();
                    if !is_out {
                        rig.leave(&gone);
                    }
                    away.push(gone);
                }
                // Somebody comes back with the credential that they had.
                15 | 16 if !away.is_empty() => {
                    let at = draw.below(away.len());
                    let back = away.swap_remove(at);
                    let label = draw.of(&LABELS);
                    if is_older {
                        rig.comes_back_there(&back, label);
                    } else {
                        rig.join_again(&back, label);
                    }
                    humans.push(back);
                }
                // A gateway is put out, and comes back as the member it was.
                17 | 18 => {
                    let at = draw.below(3);
                    let (carries, label) = kinds[at];
                    let Some(gate) = gates[at].clone() else {
                        continue;
                    };
                    let out = json!({"principal_ref": gate.principal});
                    let _ = rig.of_member(&humans[0], "/v1/team/revoke-member", out);
                    if draw.below(2) == 0 {
                        if is_older {
                            rig.comes_back_there(&gate, label);
                        } else {
                            rig.joins_as(Some(&gate), label, carries).unwrap();
                        }
                    }
                }
                // Somebody signs in from their own computer.
                23 => {
                    let who = draw.of(&humans);
                    let tie = rig.state.teams[&rig.team].people.ties.get(&who.principal);
                    if tie.is_some() {
                        rig.signs_in_from(&humans[0], &who, &format!("own {step}"));
                    }
                }
                // Whoever runs the server turns one off, or on again.
                19 => {
                    let at = draw.below(3);
                    is_off[at] = !is_off[at];
                }
                // The team goes to somebody's computer and back, and never to a gateway.
                20 if !is_older => {
                    let at = draw.below(humans.len() + 3);
                    let gate = at.checked_sub(humans.len()).and_then(|at| gates[at].clone());
                    let Some(to) = humans.get(at).cloned().or(gate) else {
                        continue;
                    };
                    let person = rig.person(&to);
                    let is_entry =
                        person.is_some_and(|id| Carries::ALL.iter().any(|of| rig.entry(*of) == id));
                    let give = json!({"principal_ref": to.principal});
                    match rig.of_member(&humans[0], "/v1/team/transfer", give) {
                        Ok(_) => {
                            assert!(!is_entry, "{seed}: {did:?}");
                            let back = json!({"principal_ref": humans[0].principal});
                            rig.of_member(&to, "/v1/team/transfer", back).unwrap();
                        }
                        Err(error) if is_entry => {
                            // One that was put out is refused as nobody of the team.
                            let is_in = rig.state.teams[&rig.team].active(&to.principal);
                            assert!(
                                !is_in || reason(&error) == "is_a_gateway",
                                "{seed}: {did:?} {error:?}"
                            );
                        }
                        Err(_) => {}
                    }
                }
                _ => {
                    is_older = !is_older;
                    if is_older {
                        rig.on_an_older_server();
                    }
                }
            }
            // What a gateway wrote with while it waited is its own as well: the server knows whose installation waited with it.
            for gate in gates.iter().flatten() {
                let waited = rig.state.teams[&rig.team].people.waiting_id_of(&gate.principal);
                were.extend(waited.map(str::to_owned));
            }
            // Whoever is an owner looks from here on: the first one's computer can have been parted from the person who is.
            let mut every = 0..humans.len();
            let sees = |at: &usize| rig.owner(&humans[*at], "/v1/board/people", json!({})).is_ok();
            let Some(owner) = every.find(sees) else {
                break;
            };
            humans.swap(0, owner);
            if is_older {
                continue;
            }
            let had: Vec<(&Member, Carries)> = { gates.iter().zip(kinds) }
                .filter_map(|(gate, (carries, _))| Some((gate.as_ref()?, carries)))
                .collect();
            let is_on = |(_, carries): &&(&Member, Carries)| {
                let at = kinds.iter().position(|(of, _)| of == carries);
                at.is_some_and(|at| !is_off[at])
            };
            let running: Vec<_> = had.iter().filter(is_on).copied().collect();
            // Sometimes one of them is said alone first.
            if !running.is_empty() && draw.below(3) == 0 {
                let (gate, carries) = draw.of(&running);
                let signed_in = rig.let_in();
                rig.says_one(gate, carries);
                rig.has_accounts(&signed_in, &format!("{seed}: {did:?}"));
            }
            let signed_in = rig.let_in();
            rig.runs_of(&running, &had, true);
            rig.has_accounts(&signed_in, &format!("{seed}: {did:?}"));
            let entries = Carries::ALL.map(|carries| rig.entry(carries));
            let everyone = rig.people(&humans[0])["people"].as_array().unwrap().clone();
            for gateway in everyone.iter().filter(|one| one.get("gateway").is_some()) {
                assert!(!given.contains(&text(gateway, "name")), "{seed}: {did:?}");
            }
            for human in &humans {
                let person = rig.person(human);
                assert!(
                    !person.as_ref().is_some_and(|id| entries.contains(id)),
                    "{seed}: {did:?}"
                );
            }
            let people = &rig.state.teams[&rig.team].people;
            for id in people.persons.keys().filter(|id| !entries.contains(id)) {
                let is_gateway = entries.iter().any(|entry| entry == people.now(id));
                assert!(!is_gateway || were.contains(id), "{seed} {id}: {did:?}");
            }
            for account in &accounts {
                let person = rig.person_of(account);
                assert!(
                    person.is_some_and(|id| !entries.contains(&id)),
                    "{seed} {account}: {did:?}"
                );
            }
            // The word stands: the same again finds nothing to say.
            let said = rig.log.len();
            rig.runs_of(&running, &had, true);
            let more: Vec<_> = rig.log[said..]
                .iter()
                .flat_map(|entry| &entry.records)
                .map(|record| &record.event)
                .collect();
            assert!(more.is_empty(), "{seed}: {did:?}\n{more:#?}");
        }
    }
}
