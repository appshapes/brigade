//! Who is who in a team: the persons the server makes, whom a label ties and whom it does not, what the owner says,
//! and what a reader of the board then sees. Every test also holds that the log alone gives the same state.

use brigade_board::Board;
use brigade_board::item::Item;
use brigade_core::board::{self, Change, Pieces};
use brigade_core::hash::{hex, sha256_hex};
use brigade_core::people::{Carries, id_of_label};
use brigade_core::{
    Code, Entropy, Entry, Error, JoinFailures, Request, State, Timestamp, answer, import_team,
};
use serde_json::{Value, json};

#[path = "people/access.rs"]
mod access;
#[path = "people/any_order.rs"]
mod any_order;
#[path = "people/connections.rs"]
mod connections;
#[path = "people/elsewhere.rs"]
mod elsewhere;
#[path = "people/gateways.rs"]
mod gateways;
#[path = "people/owners.rs"]
mod owners;

struct Counter(u64);

impl Entropy for Counter {
    fn fill(&mut self, buffer: &mut [u8]) {
        self.0 += 1;
        for (byte, from) in buffer.iter_mut().zip(self.0.to_be_bytes().iter().rev().cycle()) {
            *byte = *from;
        }
    }
}

struct Rig {
    state: State,
    log: Vec<Entry>,
    entropy: Counter,
    /// Seconds since the test's day began.
    clock: i64,
    team: String,
    secret: String,
}

#[derive(Clone)]
struct Member {
    credential: String,
    principal: String,
}

const DAY: i64 = 1_800_000_000;

fn text(value: &Value, member: &str) -> String {
    value[member]
        .as_str()
        .unwrap_or_else(|| panic!("no {member}: {value}"))
        .to_owned()
}

impl Rig {
    fn empty() -> Self {
        Self {
            state: State::default(),
            log: Vec::new(),
            entropy: Counter(0),
            clock: 100,
            team: String::new(),
            secret: String::new(),
        }
    }

    /// A team that began here, whose owner has the label.
    fn new(owner: &str) -> (Self, Member) {
        let mut rig = Self::empty();
        let made = rig.ask(
            None,
            "/v1/team/create",
            json!({"team_name": "ops", "human_label": owner}),
        );
        rig.team = text(&made, "team_ref");
        rig.secret = text(&made, "join_secret");
        (rig, member(&made))
    }

    /// A team that comes from another backend: the operator took it in, and nobody is here yet.
    fn moving() -> Self {
        let mut rig = Self::empty();
        rig.team = "team-from-elsewhere".to_owned();
        // Put together here: no file of the repository holds the shape of a join secret.
        rig.secret = ["brg1", &rig.team, "a-secret-part-that-is-long-enough"].join(".");
        let taken = import_team(&mut rig.state, "ops", &rig.secret, Timestamp(DAY * 1_000_000_000)).unwrap();
        rig.log.extend(taken.entry);
        rig
    }

    fn now(&self) -> Timestamp {
        Timestamp((DAY + self.clock) * 1_000_000_000)
    }

    fn call(&mut self, credential: Option<&str>, path: &str, body: &Value) -> Result<Value, Error> {
        self.calls(None, credential, path, body)
    }

    /// The same of a request over HTTP, or of the join of a gateway, which is made inside the server and may own nothing.
    fn calls(
        &mut self,
        carries: Option<Carries>,
        credential: Option<&str>,
        path: &str,
        body: &Value,
    ) -> Result<Value, Error> {
        let (caller, body) = (credential.map(sha256_hex), body.to_string());
        let request = Request {
            caller: caller.as_deref(),
            may_create: true,
            may_own: carries.is_none(),
            carries,
            app: Some("https://brigade.example.com"),
            keeps_files: false,
            path,
            body: body.as_bytes(),
        };
        let now = self.now();
        let failures = &mut JoinFailures::new();
        let outcome = answer(&mut self.state, failures, request, now, &mut self.entropy)?;
        self.log.extend(outcome.entry.into_iter().chain(outcome.more));
        Ok(outcome.result)
    }

    fn ask(&mut self, credential: Option<&str>, path: &str, body: Value) -> Value {
        self.call(credential, path, &body)
            .unwrap_or_else(|error| panic!("{path} {body}: {error:?}"))
    }

    fn join(&mut self, label: &str) -> Member {
        let body = json!({"join_secret": self.secret, "human_label": label});
        member(&self.ask(None, "/v1/team/join", body))
    }

    fn join_again(&mut self, who: &Member, label: &str) {
        let body = json!({"join_secret": self.secret, "human_label": label});
        self.ask(Some(&who.credential), "/v1/team/join", body);
    }

    fn leave(&mut self, who: &Member) {
        let body = json!({"team_ref": self.team});
        self.ask(Some(&who.credential), "/v1/team/leave", body);
    }

    /// Registers a session, and hands back the person the answer names.
    fn register(&mut self, who: &Member, label: Option<&str>) -> Option<String> {
        self.registered(who, label, "person_id")
    }

    /// Registers a session, and hands back what the member writes with while they wait for the owner.
    fn waits_with(&mut self, who: &Member) -> Option<String> {
        self.registered(who, None, "waiting_id")
    }

    fn registered(&mut self, who: &Member, label: Option<&str>, id: &str) -> Option<String> {
        let mut body = json!({
            "team_ref": self.team, "harness": "claude-code", "harness_version": "2.1.251", "session_name": "worker",
            "activity": "busy", "inbound": "accept",
        });
        if let Some(label) = label {
            body["human_label"] = json!(label);
        }
        let answered = self.ask(Some(&who.credential), "/v1/session/register", body);
        let both = answered.get("person_id").is_some() && answered.get("waiting_id").is_some();
        assert!(!both, "whoever is somebody waits for nothing: {answered}");
        answered.get(id).map(|id| id.as_str().unwrap().to_owned())
    }

    fn push(&mut self, who: &Member, changes: Vec<Change>) {
        let (now, file) = (self.now(), format!("file-{}", self.team));
        let (state, entropy) = (&mut self.state, &mut self.entropy);
        let entries = board::commit(state, &self.team, &who.principal, &file, changes, now, entropy);
        self.log.extend(entries);
    }

    fn owner(&mut self, who: &Member, path: &str, mut body: Value) -> Result<Value, Error> {
        body["team_ref"] = json!(self.team);
        self.call(Some(&who.credential), path, &body)
    }

    fn people(&mut self, owner: &Member) -> Value {
        self.owner(owner, "/v1/board/people", json!({})).unwrap()
    }

    fn confirm(&mut self, owner: &Member, body: Value) -> Value {
        self.owner(owner, "/v1/board/confirm", body).unwrap()
    }

    fn person(&self, who: &Member) -> Option<String> {
        let people = &self.state.teams[&self.team].people;
        people.person_of(&who.principal).map(str::to_owned)
    }

    /// The board as any reader of its files sees it.
    fn files(&self) -> Vec<Change> {
        let (mut pieces, mut files) = (Pieces::default(), Vec::new());
        for record in self.log.iter().flat_map(|entry| &entry.records) {
            pieces.take(&record.event, &mut |_, change| files.push(change.clone()));
        }
        files
    }

    fn board(&self) -> Board {
        let files = self.files();
        let board = Board::of(
            files
                .iter()
                .map(|file| (file.path.as_str(), file.content.as_bytes())),
        );
        assert_eq!(board.skipped(), 0, "the server wrote what no reader takes");
        board
    }

    /// Holds that what a restart and a snapshot give is this state.
    fn done(&self) {
        let mut again = State::default();
        for entry in &self.log {
            again.replay(&Entry::decode(&entry.encode()).unwrap()).unwrap();
        }
        assert!(again == self.state);
        let written = serde_json::to_vec(&self.state).unwrap();
        assert!(serde_json::from_slice::<State>(&written).unwrap() == self.state);
    }
}

fn member(answer: &Value) -> Member {
    Member {
        credential: text(answer, "credential"),
        principal: text(answer, "principal_ref"),
    }
}

/// The first change of work item `n`, `at` seconds into the test's day.
fn item(n: u32, at: i64, by: &str, by_id: Option<&str>, assignee: Option<&str>) -> Change {
    let mut set = json!({"number": n, "title": format!("Item {n}"), "list": "todo"});
    if let Some(assignee) = assignee {
        set["assignee"] = json!(assignee);
    }
    let id = format!("{n:016x}");
    let time = Timestamp((DAY + at) * 1_000_000_000).rfc3339();
    let mut content = json!({"v": 1, "item": id, "seq": 1, "at": time, "by": by, "set": set});
    if let Some(by_id) = by_id {
        content["by_id"] = json!(by_id);
    }
    Change {
        path: format!("items/{id}/000000001-{:013}-{n:08x}.json", (DAY + at) * 1000),
        content: content.to_string(),
    }
}

/// The same by somebody who waits for the owner.
fn item_of_waiting(n: u32, at: i64, by: &str, waiting_id: &str) -> Change {
    let mut change = item(n, at, by, None, None);
    let mut content: Value = serde_json::from_str(&change.content).unwrap();
    content["waiting_id"] = json!(waiting_id);
    change.content = content.to_string();
    change
}

/// Who the board says made the item: the name, and the person's id.
fn maker(rig: &Rig, n: u32) -> (String, String) {
    let board = rig.board();
    let item = found(&board, n);
    (item.created_by.clone(), item.created_by_id.clone())
}

/// Whether the board says of the person that the owner has not said who they are.
fn waits(rig: &Rig, person: &str) -> bool {
    let board = rig.board();
    let mut everyone = board.frame().people.into_iter();
    everyone.any(|who| who.id == person && who.waits)
}

fn found(board: &Board, n: u32) -> &Item {
    board.item(&format!("{n:016x}")).unwrap()
}

/// Whether a filter by the person finds the item.
fn is_found_by(item: &Item, person: &str) -> bool {
    item.assignee_id == person || item.assignee_may_be.iter().any(|id| id == person)
}

fn waiting(people: &Value) -> Vec<Value> {
    people["waiting"].as_array().unwrap().clone()
}

/// What an error names: the member and the reason.
fn refused(error: &Error) -> (Code, &str) {
    (error.code, error.details.get("field").map_or("", String::as_str))
}

#[test]
fn a_team_with_no_board_here_has_no_people_and_is_asked_nothing() {
    let (mut rig, dana) = Rig::new("dana");
    let sam = rig.join("sam");
    assert_eq!(rig.register(&sam, None), None);
    assert!(rig.state.teams[&rig.team].people.is_empty());
    assert_eq!(rig.log.len(), 3, "one entry for each request");
    let people = rig.people(&dana);
    assert_eq!((&people["people"], &people["waiting"]), (&json!([]), &json!([])));
    rig.done();
}

#[test]
fn each_label_of_a_team_that_began_here_is_a_person_tied_to_its_installations() {
    let (mut rig, dana) = Rig::new("dana@example.com");
    rig.clock = 200;
    let second = rig.join("Dana@Example.com");
    let sam = rig.join("sam@example.com");
    rig.clock = 300;
    rig.push(&dana, vec![item(1, 250, "sam@example.com", None, Some("kim"))]);
    let dana_id = id_of_label(&rig.team, "DANA@example.com");
    for who in [&dana, &second] {
        assert_eq!(rig.person(who).as_ref(), Some(&dana_id));
    }
    let sam_id = rig.person(&sam).unwrap();
    let board = rig.board();
    let first = found(&board, 1);
    assert_eq!(
        (&first.created_by_id, first.created_by.as_str()),
        (&sam_id, "sam@example.com")
    );
    // A name that only the board has is a person with no installation.
    assert_eq!(first.assignee_id, id_of_label(&rig.team, "kim"));
    let people = rig.people(&dana);
    assert_eq!(people["people"].as_array().unwrap().len(), 3);
    assert_eq!(people["waiting"], json!([]));
    assert_eq!(people["move_done"], json!(true));
    // The answer to a registration says who the session's member is.
    assert_eq!(rig.register(&sam, None), Some(sam_id));
    // And nothing more is written when nothing is new.
    let entries = rig.log.len();
    rig.push(&dana, vec![item(2, 260, "sam@example.com", None, Some("KIM"))]);
    rig.register(&second, None);
    assert_eq!(rig.log.len(), entries + 2);
    rig.done();
}

#[test]
fn a_label_changed_by_joining_again_leaves_the_person_the_same() {
    let (mut rig, dana) = Rig::new("dana");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "dana", None, Some("dana"))]);
    let id = rig.person(&dana).unwrap();
    rig.clock = 300;
    rig.join_again(&dana, "Dana Reed");
    assert_eq!(rig.person(&dana).as_ref(), Some(&id));
    rig.push(&dana, vec![item(2, 350, "Dana Reed", None, None)]);
    let board = rig.board();
    // The old change reads as the person's, by its name of now, and so does a new one that has the label alone.
    for n in [1, 2] {
        let item = found(&board, n);
        assert_eq!(
            (&item.created_by_id, item.created_by.as_str()),
            (&id, "Dana Reed")
        );
    }
    assert_eq!(found(&board, 1).assignee, "Dana Reed");
    // Back to the first one: the name follows, and no label is anybody else's.
    rig.clock = 400;
    rig.join_again(&dana, "dana");
    let people = rig.people(&dana);
    assert_eq!(people["people"].as_array().unwrap().len(), 1);
    assert_eq!(people["people"][0]["name"], "dana");
    assert_eq!(people["people"][0]["labels"], json!(["dana", "Dana Reed"]));
    // Joining again under the same label, or with none, says nothing new.
    let entries = rig.log.len();
    rig.join_again(&dana, "dana");
    rig.join_again(&dana, "");
    assert_eq!(rig.log.len(), entries + 2);
    rig.done();
}

#[test]
fn a_label_that_someone_gave_up_or_left_behind_brings_nobody_their_past() {
    let (mut rig, owner) = Rig::new("owner");
    let (dana, sam) = (rig.join("dana"), rig.join("sam"));
    rig.clock = 200;
    rig.push(
        &owner,
        vec![
            item(1, 150, "dana", None, Some("dana")),
            item(2, 150, "sam", None, Some("sam")),
        ],
    );
    let (dana_id, sam_id) = (rig.person(&dana).unwrap(), rig.person(&sam).unwrap());
    rig.join_again(&dana, "Dana Reed");
    rig.leave(&sam);
    for (label, id, n) in [("dana", &dana_id, 1), ("SAM", &sam_id, 2)] {
        rig.clock += 100;
        let joined_at = rig.clock;
        let new = rig.join(label);
        assert_eq!(rig.person(&new), None, "{label}");
        assert_eq!(rig.register(&new, None), None, "{label}");
        // What had the label alone before is the first one's still, and from now on nobody's in particular.
        rig.push(
            &owner,
            vec![item(n + 10, joined_at + 1, label, None, Some(label))],
        );
        let board = rig.board();
        assert_eq!(&found(&board, n).assignee_id, id);
        let later = found(&board, n + 10);
        assert_eq!((later.assignee_id.as_str(), later.assignee.as_str()), ("", label));
        assert!(is_found_by(later, id));
        // The owner says that it is somebody else.
        let parted = json!({"principal_ref": new.principal});
        let parted = rig.owner(&owner, "/v1/board/part", parted).unwrap();
        let new_id = rig.register(&new, None).unwrap();
        assert_eq!(parted["person_id"], json!(new_id));
        assert_ne!(&new_id, id);
        let board = rig.board();
        assert_eq!(&found(&board, n).assignee_id, id);
        let later = found(&board, n + 10);
        assert!(is_found_by(later, id) && is_found_by(later, &new_id));
    }
    // The one who left comes back with the same installation, and is who they were.
    rig.join_again(&sam, "sam");
    assert_eq!(rig.person(&sam), Some(sam_id));
    rig.done();
}

#[test]
fn at_the_making_a_label_that_a_member_who_left_had_too_ties_nobody() {
    let (mut rig, owner) = Rig::new("owner");
    let gone = rig.join("dana");
    rig.leave(&gone);
    rig.clock = 200;
    let dana = rig.join("dana");
    rig.push(
        &owner,
        vec![item(1, 50, "dana", None, None), item(2, 250, "dana", None, None)],
    );
    assert_eq!(rig.person(&dana), None);
    let board = rig.board();
    let id = id_of_label(&rig.team, "dana");
    assert_eq!(found(&board, 1).created_by_id, id);
    assert_eq!(found(&board, 2).created_by_id, "");
    let lines = waiting(&rig.people(&owner));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["principal_ref"], json!(dana.principal));
    assert_eq!(lines[0]["person_id"], json!(id));
    rig.done();
}

#[test]
fn two_members_with_no_label_are_two_persons() {
    let (mut rig, owner) = Rig::new("");
    let other = rig.join("");
    rig.push(&owner, vec![item(1, 50, "", None, None)]);
    let (first, second) = (
        rig.register(&owner, None).unwrap(),
        rig.register(&other, None).unwrap(),
    );
    assert_ne!(first, second);
    assert_eq!(rig.register(&owner, None), Some(first));
    let people = rig.people(&owner);
    let names: Vec<&str> = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|person| person["name"].as_str().unwrap())
        .collect();
    let shown = |who: &Member| who.principal[..8].to_owned();
    assert!(names.contains(&shown(&owner).as_str()) && names.contains(&shown(&other).as_str()));
    // A label that comes later names the person, and moves nothing.
    rig.clock = 200;
    assert_eq!(rig.register(&other, Some("sam")).as_ref(), Some(&second));
    let board = rig.board();
    assert_eq!(board.people.now(&second).unwrap().name, "sam");
    rig.done();
}

/// The change is from before its writer's installation joined: a board that was a folder before it was here.
#[test]
fn what_a_label_did_before_its_installation_joined_waits_for_the_owner() {
    let (mut rig, owner) = Rig::new("owner");
    let dana = rig.join("dana");
    rig.push(&owner, vec![item(1, 150, "dana", None, Some("dana"))]);
    let id = rig.person(&dana).unwrap();
    assert_eq!(rig.people(&owner)["waiting"], json!([]));
    rig.push(&owner, vec![item(2, 50, "dana", None, Some("Dana"))]);
    let board = rig.board();
    let old = found(&board, 2);
    assert_eq!((old.assignee.as_str(), old.assignee_id.as_str()), ("Dana", ""));
    assert!(is_found_by(old, &id));
    let lines = waiting(&rig.people(&owner));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["person_id"], json!(id));
    assert_eq!(
        lines[0]["before"],
        json!(Timestamp((DAY + 100) * 1_000_000_000).rfc3339())
    );
    assert_eq!(lines[0]["apart"], json!(false));
    let confirmed = rig.confirm(&owner, json!({"all": true}));
    assert_eq!(confirmed["confirmed"].as_array().unwrap().len(), 1);
    assert_eq!(confirmed["waiting"], json!([]));
    let board = rig.board();
    assert!(is_found_by(found(&board, 2), &id));
    assert_eq!(found(&board, 2).assignee, "dana");
    // Twice is once.
    let entries = rig.log.len();
    assert_eq!(rig.confirm(&owner, json!({"all": true}))["confirmed"], json!([]));
    assert_eq!(rig.log.len(), entries);
    rig.done();
}

#[test]
fn a_team_that_moves_in_ties_nobody_but_its_owner_until_the_owner_confirms() {
    // In whatever order they come, and with the board before them, between them or after them.
    for order in 0..6 {
        let mut rig = Rig::moving();
        let owner = rig.join("owner");
        let past = vec![
            item(1, 10, "owner", None, Some("dana")),
            item(2, 20, "dana", None, Some("sam")),
            item(3, 30, "gone", None, Some("gone")),
        ];
        let mut members = Vec::new();
        let labels = [["dana", "sam", "new"], ["new", "dana", "sam"]][order % 2];
        for (at, label) in labels.into_iter().enumerate() {
            if order / 2 == at {
                rig.push(&owner, past.clone());
            }
            rig.clock += 100;
            members.push((label, rig.join(label)));
        }
        for (label, who) in &members {
            assert_eq!(rig.person(who), None, "{order} {label}");
            assert_eq!(rig.register(who, None), None, "{order} {label}");
        }
        let owner_id = id_of_label(&rig.team, "owner");
        assert_eq!(rig.person(&owner).as_ref(), Some(&owner_id));
        let people = rig.people(&owner);
        assert_eq!(people["move_done"], json!(false));
        let lines = waiting(&people);
        // The three who joined, and what the owner's label did before.
        assert_eq!(lines.len(), 4, "{order} {lines:?}");
        assert!(lines.iter().all(|line| line["apart"] == json!(false)));
        let confirmed = rig.confirm(&owner, json!({"all": true, "move_done": true}));
        assert_eq!(confirmed["waiting"], json!([]));
        assert_eq!(confirmed["move_done"], json!(true));
        for (label, who) in &members {
            assert_eq!(rig.person(who), Some(id_of_label(&rig.team, label)), "{order}");
        }
        // From now on a label ties: one nobody had is a person, and one somebody had waits.
        rig.clock += 100;
        let (late, takes) = (rig.join("late"), rig.join("gone"));
        assert_eq!(rig.person(&late), Some(id_of_label(&rig.team, "late")));
        assert_eq!(rig.person(&takes), None);
        // A change that has the label alone is that one person's again.
        rig.push(&owner, vec![item(9, rig.clock, "dana", None, None)]);
        let board = rig.board();
        assert_eq!(found(&board, 9).created_by_id, id_of_label(&rig.team, "dana"));
        rig.done();
    }
}

#[test]
fn a_line_whose_label_two_installations_have_is_confirmed_by_itself() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (first, second) = (rig.join("dana"), rig.join("Dana"));
    rig.push(&owner, vec![item(1, 10, "sam", None, None)]);
    let confirmed = rig.confirm(&owner, json!({"all": true}));
    assert_eq!(confirmed["confirmed"], json!([]));
    let lines = waiting(&confirmed);
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|line| line["apart"] == json!(true)));
    let line_of = |who: &Member| {
        let of = |line: &&Value| line["principal_ref"] == json!(who.principal);
        text(lines.iter().find(of).unwrap(), "line")
    };
    let answered = rig.confirm(&owner, json!({"lines": [line_of(&second)]}));
    assert_eq!(rig.person(&second), Some(id_of_label(&rig.team, "dana")));
    assert_eq!(rig.person(&first), None);
    // The line that is left has the name it had.
    let left = waiting(&answered);
    assert_eq!((left.len(), text(&left[0], "line")), (1, line_of(&first)));
    let again = rig.owner(&owner, "/v1/board/confirm", json!({"lines": [line_of(&second)]}));
    assert_eq!(refused(&again.unwrap_err()), (Code::InvalidInput, "lines"));
    rig.done();
}

#[test]
fn a_team_moved_between_two_servers_keeps_its_ids() {
    let (mut old, owner) = Rig::new("owner");
    let dana = old.join("dana");
    old.push(&owner, vec![item(1, 150, "dana", None, Some("dana"))]);
    old.clock = 200;
    // Another Dana, a member with no label, and a name that changed.
    let other = old.join("dana");
    old.owner(
        &owner,
        "/v1/board/part",
        json!({"principal_ref": other.principal}),
    )
    .unwrap();
    let nameless = old.join("");
    let nameless_id = old.register(&nameless, None).unwrap();
    old.join_again(&dana, "Dana Reed");
    let (dana_id, other_id) = (old.person(&dana).unwrap(), old.person(&other).unwrap());
    old.push(
        &owner,
        vec![
            item(2, 250, "dana", Some(&other_id), None),
            item(3, 250, "", Some(&nameless_id), None),
            item(4, 250, "dana", None, None),
        ],
    );
    let was = old.board();
    old.done();

    let files = old.files();
    // The files come as they lie in the folder or the other way round, all at once or in two pushes.
    for (reverse, cut) in [
        (false, 0),
        (true, 0),
        (false, 5),
        (true, 5),
        (false, 9),
        (true, 2),
    ] {
        let mut rig = Rig::moving();
        rig.team.clone_from(&old.team);
        rig.state = State::default();
        rig.log.clear();
        rig.secret.clone_from(&old.secret);
        rig.clock = 1000;
        let now = rig.now();
        let taken = import_team(&mut rig.state, "ops", &rig.secret, now).unwrap();
        rig.log.extend(taken.entry);
        let mut files = files.clone();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        if reverse {
            files.reverse();
        }
        let rest = files.split_off(cut);
        let owner = rig.join("owner");
        rig.push(&owner, files);
        let dana = rig.join("Dana Reed");
        rig.push(&owner, rest);
        let other = rig.join("dana");
        assert_eq!((rig.person(&dana), rig.person(&other)), (None, None));
        let now = rig.board();
        for n in 1..=4 {
            let (was, now) = (found(&was, n), found(&now, n));
            assert_eq!(
                (&was.created_by_id, &was.created_by),
                (&now.created_by_id, &now.created_by),
                "{n}"
            );
        }
        // The list says whom each label may be, and nobody who goes by two names passes with the rest.
        let people = rig.people(&owner);
        let lines = waiting(&people);
        let of = |who: &Member| -> Vec<(String, String)> {
            lines
                .iter()
                .filter(|line| line["principal_ref"] == json!(who.principal) && line["apart"] == json!(true))
                .map(|line| (text(line, "person_id"), text(line, "line")))
                .collect()
        };
        // Dana came before her person's file in some orders, and the label then has a person of its own too.
        let hers = of(&dana).into_iter().find(|(id, _)| *id == dana_id).unwrap().1;
        assert_eq!(of(&other).len(), 2, "{lines:?}");
        let whom = of(&other);
        let both: Vec<&String> = whom.iter().map(|(_, line)| line).collect();
        let error = rig.owner(&owner, "/v1/board/confirm", json!({"lines": both}));
        assert_eq!(refused(&error.unwrap_err()), (Code::InvalidInput, "lines"));
        let (_, line) = whom.iter().find(|(id, _)| *id == other_id).unwrap();
        rig.confirm(&owner, json!({"lines": [line, hers], "move_done": true}));
        assert_eq!(rig.register(&dana, None).as_ref(), Some(&dana_id));
        assert_eq!(rig.register(&other, None).as_ref(), Some(&other_id));
        rig.done();
    }
}

#[test]
fn the_owner_joins_two_persons_and_parts_an_installation() {
    let (mut rig, owner) = Rig::new("owner");
    let (laptop, desk) = (rig.join("dana@laptop"), rig.join("dana@desk"));
    rig.push(
        &owner,
        vec![
            item(1, 150, "dana@laptop", None, None),
            item(2, 150, "dana@desk", None, None),
        ],
    );
    let (laptop_id, desk_id) = (rig.person(&laptop).unwrap(), rig.person(&desk).unwrap());
    let both = json!({"into": laptop_id, "person_id": desk_id});
    let joined = rig.owner(&owner, "/v1/board/join", both.clone()).unwrap();
    assert_eq!(joined["person_id"], json!(laptop_id));
    assert_eq!(rig.register(&desk, None).as_ref(), Some(&laptop_id));
    let board = rig.board();
    for n in [1, 2] {
        assert_eq!(found(&board, n).created_by_id, laptop_id);
        assert_eq!(found(&board, n).created_by, "dana@laptop");
    }
    let people = rig.people(&owner);
    let person = |people: &Value, id: &str| -> Value {
        let mut of = people["people"].as_array().unwrap().iter();
        of.find(|person| person["person_id"] == json!(id))
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(person(&people, &desk_id), Value::Null);
    let one = person(&people, &laptop_id);
    let installations = one["installations"].as_array().unwrap();
    assert_eq!(installations.len(), 2);
    let word = |who: &Member| {
        let mut of = installations.iter();
        let of = of.find(|of| of["principal_ref"] == json!(who.principal)).unwrap();
        of["confirmed"].clone()
    };
    assert_eq!((word(&laptop), word(&desk)), (json!(false), json!(true)));
    let again = rig.owner(&owner, "/v1/board/join", both).unwrap_err();
    assert_eq!(refused(&again), (Code::InvalidInput, "person_id"));
    let unknown = json!({"into": "ffffffffffffffff", "person_id": desk_id});
    let unknown = rig.owner(&owner, "/v1/board/join", unknown).unwrap_err();
    assert_eq!(refused(&unknown), (Code::InvalidInput, "into"));

    rig.clock = 300;
    let parted = json!({"principal_ref": desk.principal});
    rig.owner(&owner, "/v1/board/part", parted).unwrap();
    let new = rig.person(&desk).unwrap();
    assert!(new != laptop_id && new != desk_id);
    let board = rig.board();
    // The past stays, and what has the label alone from now on is either's.
    assert_eq!(found(&board, 2).created_by_id, laptop_id);
    rig.push(&owner, vec![item(3, 350, "dana@desk", None, Some("dana@desk"))]);
    let board = rig.board();
    let later = found(&board, 3);
    assert!(is_found_by(later, &new) && is_found_by(later, &laptop_id));
    let nobody = rig.owner(&owner, "/v1/board/part", json!({"principal_ref": "nobody"}));
    assert_eq!(
        refused(&nobody.unwrap_err()),
        (Code::InvalidInput, "principal_ref")
    );
    rig.done();
}

fn listed(rig: &mut Rig, owner: &Member, id: &str) -> Value {
    let people = rig.people(owner);
    let mut of = people["people"].as_array().unwrap().iter();
    of.find(|person| person["person_id"] == json!(id))
        .unwrap()
        .clone()
}

#[test]
fn a_person_or_the_teams_owner_gives_the_name_they_are_shown_with() {
    let (mut rig, owner) = Rig::new("rjae@example.com");
    let (dana, sam) = (rig.join("dana@example.com"), rig.join("sam@example.com"));
    rig.push(
        &owner,
        vec![item(1, 150, "rjae@example.com", None, Some("dana@example.com"))],
    );
    let [owner_id, dana_id, sam_id] = [&owner, &dana, &sam].map(|who| rig.person(who).unwrap());
    let name = |rig: &mut Rig, who: &Member, person_id: &str, name: &str| {
        rig.owner(
            who,
            "/v1/board/name",
            json!({"person_id": person_id, "name": name}),
        )
    };
    rig.clock = 200;
    let given = name(&mut rig, &owner, &owner_id, " Rjae ").unwrap();
    assert_eq!(
        (&given["name"], &given["changed"]),
        (&json!("Rjae"), &json!(true))
    );
    name(&mut rig, &owner, &dana_id, "Dana").unwrap();
    // The record names whose request it was, as every one that a member makes does.
    let records = rig.log.iter().rev().flat_map(|entry| &entry.records);
    let by = records.clone().find_map(|record| match &record.event {
        brigade_core::record::Event::BoardChanged { principal_ref, .. } => Some(principal_ref.clone()),
        _ => None,
    });
    assert_eq!(by, Some(owner.principal.clone()));
    // Nobody else does, and an installation that waits for the owner is nobody yet.
    let waits = rig.join("dana@example.com");
    for (who, whom) in [(&dana, &sam_id), (&waits, &sam_id), (&waits, &dana_id)] {
        let error = name(&mut rig, who, whom, "Kim").unwrap_err();
        assert_eq!(error.details.get("reason").map(String::as_str), Some("not_yours"));
    }
    let board = rig.board();
    let one = found(&board, 1);
    assert_eq!((one.created_by.as_str(), one.assignee.as_str()), ("Rjae", "Dana"));
    // Who did it is with the person, and the label is still theirs.
    let shown = listed(&mut rig, &owner, &dana_id);
    assert_eq!(
        shown["named"],
        json!({"by_id": owner_id, "at": rig.now().rfc3339()})
    );
    assert_eq!(shown["labels"], json!(["dana@example.com"]));
    // The same again is no change, and writes nothing.
    let files = rig.files().len();
    assert_eq!(
        name(&mut rig, &owner, &owner_id, "Rjae").unwrap()["changed"],
        json!(false)
    );
    assert_eq!(rig.files().len(), files);
    // What somebody else is called, or goes by, is refused, whatever its letter case. One's own label is not.
    for taken in ["rjae", "RJAE@example.com", "sam@example.com"] {
        let error = name(&mut rig, &dana, &dana_id, taken).unwrap_err();
        assert_eq!(
            error.details.get("reason").map(String::as_str),
            Some("name_taken"),
            "{taken}"
        );
    }
    let nothing = name(&mut rig, &dana, &dana_id, "\u{200b}").unwrap_err();
    assert_eq!(refused(&nothing), (Code::InvalidInput, "name"));
    let nobody = name(&mut rig, &owner, "ffffffffffffffff", "Kim").unwrap_err();
    assert_eq!(refused(&nobody), (Code::InvalidInput, "person_id"));
    // Whoever names nobody means themselves, and one who is nobody yet is told so.
    let mine = json!({"name": "Dana"});
    let mine = rig.owner(&dana, "/v1/board/name", mine).unwrap();
    assert_eq!(
        (&mine["person_id"], &mine["changed"]),
        (&json!(dana_id), &json!(false))
    );
    let nobody = rig
        .owner(&waits, "/v1/board/name", json!({"name": "Kim"}))
        .unwrap_err();
    assert_eq!(
        nobody.details.get("reason").map(String::as_str),
        Some("nobody_yet")
    );
    // Joining again under another label leaves the name; without the name that label is shown.
    rig.join_again(&dana, "dana.reed@example.com");
    assert_eq!(listed(&mut rig, &owner, &dana_id)["name"], json!("Dana"));
    assert_eq!(
        name(&mut rig, &dana, &dana_id, "").unwrap()["name"],
        json!("dana.reed@example.com")
    );
    assert_eq!(listed(&mut rig, &owner, &dana_id).get("named"), None);
    // Of two persons that turn out to be one the name stays, whichever of them had it.
    let both = json!({"into": sam_id, "person_id": owner_id});
    rig.owner(&owner, "/v1/board/join", both).unwrap();
    assert_eq!(listed(&mut rig, &owner, &sam_id)["name"], json!("Rjae"));
    let error = name(&mut rig, &dana, &dana_id, "Rjae").unwrap_err();
    assert_eq!(error.code, Code::Conflict);
    // Whoever arrives with a name that was given to somebody is not shown as them: the owner says who it is.
    let stranger = rig.join("RJAE");
    let other = rig.join("Dana Reed");
    name(&mut rig, &owner, &dana_id, "Kim").unwrap();
    let kim = rig.join("kim");
    assert_eq!(rig.person(&stranger).or(rig.person(&kim)), None);
    assert!(
        rig.person(&other).is_some(),
        "a label that is nobody's name is a person's at once"
    );
    let waiting = rig.people(&owner)["waiting"].clone();
    let waits = waiting.as_array().unwrap();
    let line = waits
        .iter()
        .find(|line| line["principal_ref"] == json!(kim.principal))
        .unwrap();
    assert_eq!(
        (&line["person_id"], &line["apart"]),
        (&json!(dana_id), &json!(true))
    );
    let confirmed = json!({"lines": [line["line"]]});
    rig.owner(&owner, "/v1/board/confirm", confirmed).unwrap();
    assert_eq!(rig.person(&kim), Some(dana_id.clone()));
    let shown = listed(&mut rig, &owner, &dana_id);
    assert!(
        shown["labels"].as_array().unwrap().contains(&json!("kim")),
        "{shown}"
    );
    // The label is theirs from when it came, and nobody else has it.
    let kims = |rig: &Rig| {
        let person = &rig.state.teams[&rig.team].people.persons[&dana_id];
        let label = person.labels.iter().find(|label| label.label == "kim").unwrap();
        (label.from.is_some(), label.shared_from.is_some())
    };
    assert_eq!(kims(&rig), (true, false));
    // Whoever has left the team names nobody.
    rig.leave(&dana);
    assert_eq!(
        name(&mut rig, &dana, &dana_id, "Kim").unwrap_err().code,
        Code::Unauthorized
    );
    rig.done();
}

#[test]
fn a_name_that_is_given_is_no_label() {
    let (mut rig, owner) = Rig::new("rjae@example.com");
    let dana = rig.join("dana@example.com");
    rig.push(&owner, vec![item(1, 150, "rjae@example.com", None, None)]);
    let dana_id = rig.person(&dana).unwrap();
    let name = |rig: &mut Rig, name: &str| {
        let body = json!({"person_id": dana_id, "name": name});
        rig.owner(&owner, "/v1/board/name", body).unwrap();
    };
    let label = |rig: &Rig, id: &str, label: &str| {
        let person = &rig.state.teams[&rig.team].people.persons[id];
        let mut labels = person.labels.iter();
        labels.find(|had| had.label == label).cloned()
    };
    // Who joins again under the very name they were given has it as a label, alone.
    rig.clock = 200;
    name(&mut rig, "Dana");
    rig.join_again(&dana, "Dana");
    let hers = label(&rig, &dana_id, "Dana").unwrap();
    assert_eq!((hers.from, hers.shared_from), (Some(rig.now()), None));
    // Where somebody waits with it already it is nobody's in particular.
    rig.clock = 300;
    name(&mut rig, "Reed");
    let waits = [rig.join("reed"), rig.join("REED")];
    rig.clock = 400;
    rig.join_again(&dana, "Reed");
    assert!(label(&rig, &dana_id, "Reed").unwrap().shared_from.is_some());
    assert_eq!(waits.each_ref().map(|who| rig.person(who)), [None, None]);
    // A name that somebody had is not given to another, and they may have it again.
    let owner_id = rig.person(&owner).unwrap();
    let body = json!({"person_id": owner_id, "name": "DANA"});
    let error = rig.owner(&owner, "/v1/board/name", body).unwrap_err();
    assert_eq!(
        error.details.get("reason").map(String::as_str),
        Some("name_taken")
    );
    // So it is when the owner says that one of two is her.
    rig.clock = 500;
    name(&mut rig, "Kim");
    let (kim, other) = (rig.join("kim"), rig.join("Kim"));
    let line = line_of(&mut rig, &owner, &kim);
    rig.confirm(&owner, json!({"lines": [line]}));
    assert_eq!(rig.person(&kim), Some(dana_id.clone()));
    assert!(label(&rig, &dana_id, "kim").unwrap().shared_from.is_some());
    let line = line_of(&mut rig, &owner, &other);
    rig.confirm(&owner, json!({"lines": [line]}));
    assert_eq!(label(&rig, &dana_id, "kim").unwrap().shared_from, None);
    // Whoever waits with a name goes on waiting when it is taken back: only the owner's word about them ends it.
    rig.clock = 600;
    name(&mut rig, "Lee");
    let first = rig.join("lee");
    rig.clock = 700;
    let second = rig.join("LEE");
    rig.clock = 800;
    name(&mut rig, "");
    assert_eq!([rig.person(&first), rig.person(&second)], [None, None]);
    line_of(&mut rig, &owner, &second);
    let parted = json!({"principal_ref": first.principal});
    rig.owner(&owner, "/v1/board/part", parted).unwrap();
    let theirs = rig.person(&first).unwrap();
    assert_ne!(theirs, dana_id);
    let lees = label(&rig, &theirs, "lee").unwrap();
    // Nothing says whose word the label alone was until now.
    let now = Some(rig.now());
    assert_eq!((lees.from, lees.shared_from), (now, now));
    assert_eq!(rig.person(&second), None);
    // And so with the one of two names that a join leaves nobody.
    name(&mut rig, "Ada");
    let sam = rig.join("samuel");
    let sam_id = rig.person(&sam).unwrap();
    let body = json!({"person_id": sam_id, "name": "Sam"});
    rig.owner(&owner, "/v1/board/name", body).unwrap();
    let waited = rig.join("Sam");
    assert_eq!(rig.person(&waited), None);
    let both = json!({"into": dana_id, "person_id": sam_id});
    rig.owner(&owner, "/v1/board/join", both).unwrap();
    assert_eq!(rig.person(&waited), None);
    line_of(&mut rig, &owner, &waited);
    // A sign-in from an installation that has the name as its label brings the label too.
    let signs = rig.join("ada");
    let team = &rig.state.teams[&rig.team];
    let events = brigade_core::people::signed_in(
        team,
        &signs.principal,
        &dana_id,
        None,
        rig.now(),
        &mut rig.entropy,
    );
    let brought = events.iter().any(|event| match event {
        brigade_core::record::Event::PersonWritten { person, .. } => {
            person.labels.iter().any(|had| had.label == "ada")
        }
        _ => false,
    });
    assert!(brought, "{events:?}");
    rig.done();
}

/// Nobody is shown by what a colleague was given as a name, nor by that with the colleague's label beside it.
#[test]
fn nobody_else_is_shown_as_somebody_who_was_given_a_name() {
    let (mut rig, owner) = Rig::new("owner");
    let (bob, sam) = (rig.join("bob"), rig.join("sam"));
    rig.push(&owner, vec![item(1, 150, "owner", None, None)]);
    let [bob_id, sam_id] = [&bob, &sam].map(|who| rig.person(who).unwrap());
    let name = |rig: &mut Rig, id: &str, name: &str| {
        let body = json!({"person_id": id, "name": name});
        let answered = rig.owner(&owner, "/v1/board/name", body);
        answered.map_err(|error| error.details.get("reason").cloned().unwrap_or_default())
    };
    name(&mut rig, &bob_id, "Rob").unwrap();
    // A newcomer waits for the owner, whichever of the two their label is.
    for label in ["ROB (bob)", "rob"] {
        let newcomer = rig.join(label);
        assert_eq!(rig.person(&newcomer), None, "{label}");
        line_of(&mut rig, &owner, &newcomer);
        rig.leave(&newcomer);
    }
    // One who is in already has the label, and goes on being shown by the one before.
    rig.join_again(&sam, "Rob (bob)");
    let shown = listed(&mut rig, &owner, &sam_id);
    assert_eq!(
        (&shown["name"], &shown["labels"]),
        (&json!("sam"), &json!(["sam", "Rob (bob)"]))
    );
    rig.join_again(&sam, "sam@example.com");
    assert_eq!(
        listed(&mut rig, &owner, &sam_id)["name"],
        json!("sam@example.com")
    );
    // One whom the owner parts from somebody is shown by no such label either.
    let parted = rig.ask(
        Some(&owner.credential),
        "/v1/board/part",
        json!({"team_ref": rig.team.clone(), "principal_ref": sam.principal}),
    );
    assert_eq!(parted["person_id"].as_str(), rig.person(&sam).as_deref());
    // Nobody is given a name that somebody's label reads as, with their own beside it.
    let ann = rig.join("Ann (carl)");
    let carl = rig.join("carl");
    let carl_id = rig.person(&carl).unwrap();
    assert!(rig.person(&ann).is_some());
    assert_eq!(name(&mut rig, &carl_id, "Ann").unwrap_err(), "name_taken");
    // Whoever is invited as somebody who is there waits, and nobody is named as one who was invited and is not there yet.
    for taken in ["rob", "Rob (Bob)"] {
        let invited = rig.owner(&owner, "/v1/board/invite", json!({"name": taken}));
        assert_eq!(invited.unwrap()["waits"], json!(true), "{taken}");
    }
    rig.owner(&owner, "/v1/board/invite", json!({"name": "Kim"}))
        .unwrap();
    assert_eq!(name(&mut rig, &carl_id, "kim").unwrap_err(), "name_taken");
    // Once the name is no more, whoever waited with it, or with what it read as, waits until the owner has spoken.
    name(&mut rig, &bob_id, "Robin").unwrap();
    let waits = rig.join("Robin (bob)");
    assert_eq!(rig.person(&waits), None);
    // Another label of his does not end that: he may go by the one before again.
    rig.join_again(&bob, "bobby");
    assert_eq!(rig.person(&waits), None);
    name(&mut rig, &bob_id, "").unwrap();
    assert_eq!(rig.person(&waits), None);
    let parted = json!({"principal_ref": waits.principal});
    rig.owner(&owner, "/v1/board/part", parted).unwrap();
    assert!(rig.person(&waits).is_some_and(|id| id != bob_id));
    rig.done();
}

#[test]
fn a_label_that_makes_somebody_read_as_a_colleague_is_not_shown() {
    let (mut rig, owner) = Rig::new("owner");
    let [bob, sam, ann, dan] = ["bob", "Rob (bobby)", "ann", "Ann B (dan)"].map(|label| rig.join(label));
    rig.push(&owner, vec![item(1, 150, "owner", None, None)]);
    let [bob_id, sam_id, ann_id] = [&bob, &sam, &ann].map(|who| rig.person(who).unwrap());
    let name = |rig: &mut Rig, id: &str, name: &str| {
        let answered = rig.owner(&owner, "/v1/board/name", json!({"person_id": id, "name": name}));
        answered.map_err(|error| error.details.get("reason").cloned().unwrap_or_default())
    };
    let label = |rig: &Rig, id: &str| rig.state.teams[&rig.team].people.persons[id].name.clone();
    name(&mut rig, &bob_id, "Rob").unwrap();
    // Sam was there first, so Bob goes on being shown with the label he had.
    rig.join_again(&bob, "bobby");
    assert_eq!(label(&rig, &bob_id), "bob");
    assert_eq!(listed(&mut rig, &owner, &sam_id)["name"], json!("Rob (bobby)"));
    rig.join_again(&bob, "robert");
    assert_eq!(label(&rig, &bob_id), "robert");
    // The word of the owner that another machine is Bob's, too, lets nobody be shown as him with a label he has.
    let waits = rig.join("Rob (bob)");
    let machine = rig.join("Rob");
    let key = line_of(&mut rig, &owner, &machine);
    rig.owner(&owner, "/v1/board/confirm", json!({"lines": [key]}))
        .unwrap();
    assert_eq!(rig.person(&machine).as_deref(), Some(bob_id.as_str()));
    assert_eq!(rig.person(&waits), None);
    // Nor is he given a name with which a label he had before would read as somebody there.
    let had = rig.join("Bobo (BOB)");
    assert!(rig.person(&had).is_some());
    assert_eq!(name(&mut rig, &bob_id, "Bobo").unwrap_err(), "name_taken");
    // A name does not go along to a person whom it would make read as somebody else; it stays theirs.
    let second = rig.join("dan");
    let second_id = rig.person(&second).unwrap();
    name(&mut rig, &ann_id, "Ann B").unwrap();
    rig.owner(
        &owner,
        "/v1/board/join",
        json!({"into": second_id, "person_id": ann_id}),
    )
    .unwrap();
    assert_eq!(listed(&mut rig, &owner, &second_id)["name"], json!("dan"));
    assert_eq!(name(&mut rig, &sam_id, "ann b").unwrap_err(), "name_taken");
    assert!(rig.person(&dan).is_some());
    rig.done();
}

/// The labels of somebody who turned out to be another are labels of that one, whom a name can be given to or be there for.
#[test]
fn a_given_name_is_held_against_the_labels_of_everybody_who_is_that_person() {
    let (mut rig, owner) = Rig::new("owner");
    let [bob, robert, sam, ann, dan] =
        ["bob", "robert", "Rob (robert)", "ann", "Ann B (daniel)"].map(|label| rig.join(label));
    let daniel = rig.join("daniel");
    rig.push(&owner, vec![item(1, 150, "owner", None, None)]);
    let [bob_id, robert_id, ann_id, daniel_id] =
        [&bob, &robert, &ann, &daniel].map(|who| rig.person(who).unwrap());
    let name = |rig: &mut Rig, id: &str, name: &str| {
        let answered = rig.owner(&owner, "/v1/board/name", json!({"person_id": id, "name": name}));
        answered.map_err(|error| error.details.get("reason").cloned().unwrap_or_default())
    };
    let join = |rig: &mut Rig, into: &str, person_id: &str| {
        let body = json!({"into": into, "person_id": person_id});
        rig.owner(&owner, "/v1/board/join", body).unwrap();
    };
    // Robert is Bob, who can go by either label. With it beside "Rob" he would read as Sam.
    join(&mut rig, &bob_id, &robert_id);
    assert_eq!(name(&mut rig, &bob_id, "Rob").unwrap_err(), "name_taken");
    assert!(rig.person(&sam).is_some());
    // Under a name that is free, nobody else is shown as him with the label of the one who was joined.
    name(&mut rig, &bob_id, "Bo").unwrap();
    let waits = rig.join("Bo (ROBERT)");
    assert_eq!(rig.person(&waits), None);
    let invited = rig.owner(&owner, "/v1/board/invite", json!({"name": "Bo (robert)"}));
    assert_eq!(invited.unwrap()["waits"], json!(true));
    // The name of one who is joined stays behind when a label of the two would make it somebody else's.
    let second = rig.join("second");
    let second_id = rig.person(&second).unwrap();
    join(&mut rig, &second_id, &daniel_id);
    name(&mut rig, &ann_id, "Ann B").unwrap();
    join(&mut rig, &second_id, &ann_id);
    assert_eq!(listed(&mut rig, &owner, &second_id)["name"], json!("second"));
    assert!(rig.person(&dan).is_some());
    // A name that was there before the two were joined stands in place of the new labels from then on.
    let late = rig.join("late");
    let late_id = rig.person(&late).unwrap();
    join(&mut rig, &bob_id, &late_id);
    let waits = rig.join("Bo (late)");
    assert_eq!(rig.person(&waits), None);
    rig.done();
}

#[test]
fn a_name_that_was_given_moves_with_the_team_and_has_nobody_wait() {
    let (mut old, owner) = Rig::new("owner@example.com");
    let dana = old.join("dana@example.com");
    old.push(
        &owner,
        vec![item(1, 150, "owner@example.com", None, Some("dana@example.com"))],
    );
    let [owner_id, dana_id] = [&owner, &dana].map(|who| old.person(who).unwrap());
    for (id, name) in [(&owner_id, "Rjae"), (&dana_id, "Dana")] {
        old.owner(&owner, "/v1/board/name", json!({"person_id": id, "name": name}))
            .unwrap();
    }
    let says = json!({"person_id": dana_id, "says": "Design"});
    old.owner(&owner, "/v1/board/describe", says).unwrap();
    let mut rig = Rig::moving();
    (rig.team, rig.secret) = (old.team.clone(), old.secret.clone());
    (rig.state, rig.log, rig.clock) = (State::default(), Vec::new(), 1000);
    let now = rig.now();
    let taken = import_team(&mut rig.state, "ops", &rig.secret, now).unwrap();
    rig.log.extend(taken.entry);
    let owner = rig.join("owner@example.com");
    rig.push(&owner, old.files());
    assert_eq!(
        rig.person(&owner),
        Some(owner_id.clone()),
        "the owner waits for nobody"
    );
    let theirs = listed(&mut rig, &owner, &dana_id);
    assert_eq!(theirs["says"], json!("Design"));
    assert_eq!(
        (&theirs["name"], &theirs["named"]["by_id"]),
        (&json!("Dana"), &json!(owner_id))
    );
    let board = rig.board();
    assert_eq!(
        (
            found(&board, 1).created_by.as_str(),
            found(&board, 1).assignee.as_str()
        ),
        ("Rjae", "Dana")
    );
    // The label is what stands behind the name here too.
    let none = json!({"person_id": owner_id, "name": ""});
    let none = rig.owner(&owner, "/v1/board/name", none).unwrap();
    assert_eq!(none["name"], json!("owner@example.com"));
    rig.done();
}

#[test]
fn the_four_requests_answer_nobody_but_the_owner() {
    let (mut rig, owner) = Rig::new("owner");
    let sam = rig.join("sam");
    rig.push(&owner, vec![item(1, 150, "sam", None, None)]);
    let (before, entries) = (rig.state.clone(), rig.log.len());
    let sam_id = rig.person(&sam).unwrap();
    let stranger = member(&rig.ask(None, "/v1/team/create", json!({"team_name": "other"})));
    for (path, body) in [
        ("/v1/board/people", json!({})),
        ("/v1/board/confirm", json!({"all": true, "move_done": true})),
        ("/v1/board/join", json!({"into": sam_id, "person_id": sam_id})),
        ("/v1/board/part", json!({"principal_ref": owner.principal})),
    ] {
        for who in [&sam, &stranger] {
            let refused = rig.owner(who, path, body.clone()).unwrap_err();
            assert_eq!(refused, Error::not_member(), "{path}");
        }
    }
    assert_eq!(rig.log.len(), entries + 1);
    assert!(rig.state.teams[&rig.team] == before.teams[&rig.team]);
    rig.done();
}

/// A member's machine writes what it likes into the folder. It changes a name that is shown, and no tie.
/// A file of a person, as any member's machine can write one.
fn claim(id: &str, seq: u32, person: Value) -> Change {
    Change {
        path: format!("people/{id}/{seq:09}-{:013}-0000000a.json", DAY * 1000),
        content: json!({"v": 1, "item": id, "seq": seq, "at": "2027-01-15T08:00:00Z", "person": person})
            .to_string(),
    }
}

#[test]
fn a_file_changes_no_tie() {
    for moving in [false, true] {
        let (mut rig, owner) = if moving {
            let mut rig = Rig::moving();
            let owner = rig.join("owner");
            (rig, owner)
        } else {
            Rig::new("owner")
        };
        let mallory = rig.join("mallory");
        rig.push(&owner, vec![item(1, 150, "owner", None, None)]);
        let owner_id = rig.person(&owner).unwrap();
        let ties = rig.state.teams[&rig.team].people.ties.clone();
        let hers = id_of_label(&rig.team, "mallory");
        let labels = json!([{"label": "mallory"}, {"label": "owner"}]);
        rig.push(
            &mallory,
            vec![
                claim(
                    &owner_id,
                    50,
                    json!({"name": "mallory", "labels": labels, "into": hers}),
                ),
                claim(
                    "00000000000000ee",
                    1,
                    json!({"name": "mallory", "labels": [{"label": "mallory"}]}),
                ),
            ],
        );
        assert_eq!(rig.state.teams[&rig.team].people.ties, ties);
        assert_eq!(rig.person(&owner).as_ref(), Some(&owner_id));
        assert_eq!(rig.register(&owner, None).as_ref(), Some(&owner_id));
        // Confirming the whole list does not make her the owner, nor anybody a file made up.
        rig.confirm(&owner, json!({"all": true}));
        assert_eq!(rig.person(&mallory), (!moving).then_some(hers));
        // The server's next word about the owner's person is the last one again.
        rig.clock = 500;
        rig.join_again(&owner, "The owner");
        let board = rig.board();
        assert_eq!(board.people.now(&owner_id).unwrap().name, "The owner");
        rig.done();
    }
}

/// Everything about people stays within what the log takes and what a reader of a board takes.
#[test]
fn the_people_of_a_full_board_fit() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let long = "\"\\\u{10ffff}".repeat(42);
    let changes: Vec<Change> = (0..400)
        .map(|n| {
            let id = hex(&[0, 0, 0, 0, 0, 1, (n >> 8) as u8, n as u8]);
            let labels: Vec<Value> = (0..32)
                .map(|m| if m == 0 { json!({"label": "dana"}) } else { json!({"label": format!("{m:02}{long}")}) })
                .collect();
            Change {
                path: format!("people/{id}/000000001-{:013}-0000000a.json", DAY * 1000),
                content: json!({"v": 1, "item": id, "seq": 1, "at": "2027-01-15T08:00:00Z", "person": {"labels": labels}})
                    .to_string(),
            }
        })
        .collect();
    rig.push(&owner, changes);
    let labels = (0..700).map(|n| item(n + 1, 10, &format!("label {n}"), None, None));
    let labels: Vec<Change> = labels.collect();
    rig.push(&owner, labels);
    // Everyone is called so, and each of them has a file to be written when somebody joins under the name.
    rig.clock = 400;
    let dana = rig.join("dana");
    assert_eq!(rig.person(&dana), None);
    let longest = rig.log.iter().map(|entry| entry.encode().len()).max().unwrap();
    assert!(longest < brigade_core::record::LONGEST_ENCODED_BYTES, "{longest}");
    assert!(rig.state.teams[&rig.team].people.persons.len() <= brigade_core::people::MAX_PEOPLE);
    rig.board();
    rig.done();
}

/// Whom a file says a person is, is the owner's to confirm, whether the other person is there or comes later.
#[test]
fn a_file_makes_nobody_another_person() {
    for first in [false, true] {
        let mut rig = Rig::moving();
        let owner = rig.join("owner");
        let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
        let id = |label: &str| id_of_label("team-from-elsewhere", label);
        let (d, m, z) = (id("dana"), id("mallory"), id("zed"));
        if !first {
            rig.push(&owner, vec![item(1, 10, "dana", None, Some("dana"))]);
        }
        let said = |label: &str, into: &str| {
            claim(
                &id(label),
                50,
                json!({"name": label, "labels": [{"label": label}], "into": into}),
            )
        };
        rig.push(&mallory, vec![said("dana", &z), said("owner", &z)]);
        // Nobody has that id: there is no line about it.
        let lines = waiting(&rig.people(&owner));
        assert!(lines.iter().all(|line| line.get("into").is_none()), "{lines:?}");
        let hers = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(dana.principal))
            .unwrap();
        assert_eq!((&hers["person_id"], &hers["apart"]), (&json!(d), &json!(false)));
        rig.confirm(&owner, json!({"all": true, "move_done": true}));
        let zed = rig.join("zed");
        assert_eq!(rig.register(&zed, None), Some(z));
        assert_eq!(rig.register(&dana, None), Some(d.clone()));
        assert_eq!(rig.register(&owner, None), Some(id("owner")));
        assert_eq!(rig.board().people.now(&d).unwrap().name, "dana");
        // Now somebody has it, and the claim waits. Nothing goes by it.
        let lines = waiting(&rig.people(&owner));
        assert!(
            lines
                .iter()
                .any(|line| line["person_id"] == json!(d) && line.get("into").is_some())
        );
        assert!(lines.iter().all(|line| line["apart"] == json!(true)), "{lines:?}");
        rig.done();

        // One that is there: a line, which the whole list leaves out.
        let mut rig = Rig::moving();
        let owner = rig.join("owner");
        let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
        rig.push(&owner, vec![item(1, 10, "dana", None, Some("dana"))]);
        rig.push(&mallory, vec![said("dana", &m)]);
        rig.confirm(&owner, json!({"all": true}));
        assert_eq!((rig.person(&dana), rig.person(&mallory)), (None, Some(m.clone())));
        let lines = waiting(&rig.people(&owner));
        let said = lines
            .iter()
            .find(|line| line.get("into") == Some(&json!(m)))
            .unwrap();
        assert_eq!((&said["person_id"], &said["apart"]), (&json!(d), &json!(true)));
        if first {
            let line = text(said, "line");
            rig.confirm(&owner, json!({"lines": [line]}));
            assert_eq!(rig.state.teams[&rig.team].people.now(&d), m);
        } else {
            let line = lines
                .iter()
                .find(|line| line["principal_ref"] == json!(dana.principal))
                .unwrap();
            let line = text(line, "line");
            rig.confirm(&owner, json!({"lines": [line]}));
            assert_eq!(rig.person(&dana), Some(d));
        }
        // What was confirmed waits no more, and the other claim goes on waiting.
        let lines = waiting(&rig.people(&owner));
        assert_eq!(lines.iter().any(|line| line.get("into").is_some()), !first);
        rig.done();
    }
}

/// Once somebody is a person, no file changes the name, the labels or the times of that person.
#[test]
fn a_file_changes_nothing_of_a_person_who_has_an_installation() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
    rig.push(&owner, vec![item(1, 150, "dana", None, Some("dana"))]);
    rig.confirm(&owner, json!({"all": true}));
    let id = rig.person(&dana).unwrap();
    let was = rig.state.teams[&rig.team].people.persons[&id].clone();
    let labels = json!([{"label": "dana", "shared_from": "2000-01-01T00:00:00Z"}, {"label": "newbie"}]);
    rig.push(
        &mallory,
        vec![claim(&id, 60, json!({"name": "mallory", "labels": labels}))],
    );
    let now = &rig.state.teams[&rig.team].people.persons[&id];
    assert_eq!((&now.name, &now.labels), (&was.name, &was.labels));
    rig.confirm(&owner, json!({"move_done": true}));
    let newbie = rig.join("newbie");
    assert!(rig.person(&newbie).is_some_and(|person| person != id));
    rig.done();
}

/// What a label did is offered with the whole list to nobody when two persons had the label, and to one of them only.
#[test]
fn a_past_that_could_be_two_persons_is_confirmed_by_itself() {
    for left in [false, true] {
        let (mut rig, owner) = Rig::new("owner");
        let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
        rig.push(&owner, vec![item(1, 50, "dana", None, Some("dana"))]);
        let id = rig.person(&dana).unwrap();
        rig.clock = 200;
        if left {
            rig.leave(&dana);
            rig.join_again(&mallory, "dana");
        } else {
            rig.join_again(&dana, "Dana Reed");
            rig.clock = 300;
            let new = rig.join("dana");
            rig.owner(&owner, "/v1/board/part", json!({"principal_ref": new.principal}))
                .unwrap();
        }
        rig.push(&owner, vec![item(2, 60, "dana", None, Some("dana"))]);
        let confirmed = rig.confirm(&owner, json!({"all": true}));
        assert_eq!(confirmed["confirmed"], json!([]));
        let lines = waiting(&confirmed);
        let keys: Vec<String> = lines.iter().map(|line| text(line, "line")).collect();
        assert_eq!(keys.len(), 2, "{lines:?}");
        let error = rig.owner(&owner, "/v1/board/confirm", json!({"lines": keys}));
        assert_eq!(refused(&error.unwrap_err()), (Code::InvalidInput, "lines"));
        let hers = lines.iter().find(|line| line["person_id"] == json!(id)).unwrap();
        let hers = text(hers, "line");
        rig.confirm(&owner, json!({"lines": [hers]}));
        assert_eq!(found(&rig.board(), 1).assignee_id, id);
        assert_eq!(waiting(&rig.people(&owner)).len(), 0);
        rig.done();
    }
}

/// A member who fills the board with persons leaves room for the team's, and costs the owner's requests little.
#[test]
fn persons_that_files_make_up_leave_room_and_cost_little() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let mallory = rig.join("mallory");
    let labels: Vec<Value> = (0..32)
        .map(|n| json!({"label": format!("label {n:02}"), "from": "2099-01-01T00:00:00Z"}))
        .collect();
    for half in 0..2u32 {
        let of = |n: u32| {
            claim(
                &format!("{:016x}", 1 + half * 500 + n),
                1,
                json!({"name": "x", "labels": labels}),
            )
        };
        rig.push(&mallory, (0..500).map(of).collect());
    }
    rig.push(
        &mallory,
        (0..32)
            .map(|n| item(n + 1, 10, &format!("label {n:02}"), None, None))
            .collect(),
    );
    let late = rig.join("late");
    let lines = waiting(&rig.people(&owner));
    assert!(
        lines
            .iter()
            .any(|line| line["principal_ref"] == json!(late.principal))
    );
    assert_eq!(lines.len(), brigade_core::people::MAX_LINES);
    // What the whole list confirms comes first, and the answer says that there is more.
    assert_eq!(rig.people(&owner)["more"], json!(true));
    assert!(lines[..2].iter().all(|line| line["apart"] == json!(false)));
    let confirmed = rig.confirm(&owner, json!({"all": true}));
    // The two members, and no made-up past.
    assert_eq!(confirmed["confirmed"].as_array().unwrap().len(), 2);
    rig.done();
}

/// A server that ended between two entries of the making ties at its next start everybody it had not.
#[test]
fn a_making_that_was_cut_short_is_finished() {
    let (mut rig, owner) = Rig::new("owner");
    let members: Vec<Member> = (0..400)
        .map(|n| rig.join(&format!("member-{n:03}@example.com")))
        .collect();
    let (before, was) = (rig.log.len(), rig.state.clone());
    rig.push(&owner, vec![item(1, 150, "owner", None, None)]);
    let entries = rig.log.split_off(before);
    assert!(
        entries.len() > 2,
        "the making fits in one entry, and this holds nothing"
    );
    for kept in 0..entries.len() {
        rig.state = was.clone();
        rig.log.truncate(before);
        for entry in &entries[..kept] {
            rig.state.replay(entry).unwrap();
            rig.log.push(entry.clone());
        }
        rig.push(&owner, vec![item(2, 150, "owner", None, None)]);
        assert!(
            members.iter().all(|who| rig.person(who).is_some()),
            "after {kept}"
        );
        assert_eq!(waiting(&rig.people(&owner)).len(), 0);
        rig.done();
    }
}

/// An owner the team is handed to while it moves in is not taken for somebody who is that person already.
#[test]
fn a_new_owner_whose_label_is_somebodys_waits() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (sam, other) = (rig.join("sam"), rig.join("sam"));
    rig.push(&owner, vec![item(1, 10, "sam", None, Some("sam"))]);
    let lines = waiting(&rig.people(&owner));
    let line = lines
        .iter()
        .find(|line| line["principal_ref"] == json!(sam.principal))
        .unwrap();
    let line = text(line, "line");
    rig.confirm(&owner, json!({"lines": [line]}));
    rig.owner(
        &owner,
        "/v1/team/transfer",
        json!({"principal_ref": other.principal}),
    )
    .unwrap();
    assert_eq!(rig.register(&other, None), None);
    assert!(rig.person(&sam).is_some());
    rig.done();
}

/// A join made at the old server waits for the owner's word at the new one, whatever is confirmed before it and
/// whenever its file comes; and once two persons are one, no file of either keeps the board from saying so.
#[test]
fn a_join_of_the_old_server_waits_until_it_is_confirmed() {
    let (desk, laptop) = ("00000000000000d1", "00000000000000d2");
    let of = |id: &str, seq: u32, label: &str, into: &str| {
        claim(
            id,
            seq,
            json!({"name": label, "labels": [{"label": label}], "into": into}),
        )
    };
    for (late, by_hand) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut rig = Rig::moving();
        let owner = rig.join("owner");
        let one = rig.join("dana@desk");
        rig.push(
            &owner,
            vec![
                item(1, 10, "dana@desk", Some(desk), None),
                item(2, 10, "dana@laptop", Some(laptop), None),
                of(desk, 1, "dana@desk", ""),
                of(laptop, 1, "dana@laptop", ""),
            ],
        );
        if !late {
            rig.push(&owner, vec![of(desk, 2, "dana@desk", laptop)]);
        }
        let lines = waiting(&rig.people(&owner));
        let hers = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(one.principal))
            .unwrap();
        assert_eq!(
            (&hers["person_id"], &hers["apart"]),
            (&json!(desk), &json!(!late))
        );
        let hers = text(hers, "line");
        rig.confirm(&owner, json!({"lines": [hers]}));
        if late {
            rig.push(&owner, vec![of(desk, 2, "dana@desk", laptop)]);
        }
        // Until the owner's word the board has two, and the claim waits.
        assert_eq!(found(&rig.board(), 1).created_by_id, desk);
        let lines = waiting(&rig.people(&owner));
        let said = lines
            .iter()
            .find(|line| line.get("into") == Some(&json!(laptop)))
            .unwrap();
        let one_person = if by_hand {
            // The other way round, by hand: the claim then says what is so already.
            rig.owner(
                &owner,
                "/v1/board/join",
                json!({"into": desk, "person_id": laptop}),
            )
            .unwrap();
            desk
        } else {
            let line = text(said, "line");
            rig.confirm(&owner, json!({"lines": [line]}));
            laptop
        };
        let board = rig.board();
        assert_eq!(rig.person(&one).as_deref(), Some(one_person));
        for n in [1, 2] {
            assert_eq!(
                found(&board, n).created_by_id,
                one_person,
                "late {late}, by hand {by_hand}"
            );
        }
        assert!(
            waiting(&rig.people(&owner))
                .iter()
                .all(|line| line.get("into").is_none())
        );
        rig.done();
    }
}

/// A file that gives the owner's person more than the owner's label keeps the server from taking it for the owner.
#[test]
fn an_owner_whose_person_a_file_changed_confirms_it() {
    let id = id_of_label("team-from-elsewhere", "owner");
    let labels = |more: Value| json!({"name": "owner", "labels": more});
    let shared = json!([{"label": "owner", "shared_from": "2000-01-01T00:00:00Z"}]);
    for (what, person, tied) in [
        ("the owner's label", labels(json!([{"label": "owner"}])), true),
        (
            "dana's too",
            labels(json!([{"label": "owner"}, {"label": "dana"}])),
            false,
        ),
        ("shared", labels(shared), false),
        (
            "a name",
            json!({"name": "mallory", "labels": [{"label": "owner"}]}),
            false,
        ),
    ] {
        let mut rig = Rig::moving();
        let owner = rig.join("owner");
        let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
        rig.push(
            &mallory,
            vec![claim(&id, 1, person), item(1, 10, "dana", None, Some("dana"))],
        );
        assert_eq!(rig.person(&owner).is_some(), tied, "{what}");
        let lines = waiting(&rig.people(&owner));
        let owners = lines
            .iter()
            .any(|line| line["principal_ref"] == json!(owner.principal));
        assert_eq!(owners, !tied, "{what}: {lines:?}");
        let danas = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(dana.principal))
            .unwrap();
        assert_eq!(danas["apart"], json!(what == "dana's too"), "{what}");
        rig.done();
    }
}

/// The server's word about a person is the board's last, whichever file a member pushed under the person's id, and
/// also when the person was not there yet.
#[test]
fn the_servers_word_is_the_last() {
    let (mut rig, owner) = Rig::new("owner");
    let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    let (d, m) = (rig.person(&dana).unwrap(), rig.person(&mallory).unwrap());
    let k = id_of_label(&rig.team, "kim");
    let forged = |id: &str, seq: u32| {
        claim(
            id,
            seq,
            json!({"name": "mallory", "labels": [{"label": "mallory"}], "into": m}),
        )
    };
    rig.push(&mallory, vec![forged(&d, 19), forged(&k, 19)]);
    assert_eq!(rig.board().people.now(&d).unwrap().name, "dana");
    rig.clock = 300;
    let kim = rig.join("kim");
    assert_eq!(rig.register(&kim, None).as_ref(), Some(&k));
    assert_eq!(rig.board().people.now(&k).unwrap().name, "kim");
    rig.push(&kim, vec![item(2, 310, "kim", Some(&k), None)]);
    assert_eq!(found(&rig.board(), 2).created_by, "kim");
    rig.done();
}

/// Who the item is assigned to on the board, and whom a filter finds it by when that is nobody in particular.
fn assigned(rig: &Rig, n: u32) -> (String, Vec<String>) {
    let board = rig.board();
    let item = found(&board, n);
    (item.assignee_id.clone(), item.assignee_may_be.clone())
}

/// The key of the line that an installation waits with.
fn line_of(rig: &mut Rig, owner: &Member, who: &Member) -> String {
    let lines = waiting(&rig.people(owner));
    let line = lines
        .iter()
        .find(|line| line["principal_ref"] == json!(who.principal))
        .unwrap_or_else(|| panic!("no line waits for it: {lines:?}"));
    text(line, "line")
}

/// The label is both's from the time the second one has it, and what the first did before stays the first one's.
#[test]
fn a_member_who_joins_again_under_somebodys_label_shares_it_from_then_on() {
    let (mut rig, owner) = Rig::new("owner");
    let (alice, mallory) = (rig.join("alice"), rig.join("mallory"));
    rig.push(&owner, vec![item(1, 150, "alice", None, Some("alice"))]);
    let (a, m) = (rig.person(&alice).unwrap(), rig.person(&mallory).unwrap());
    rig.clock = 300;
    rig.join_again(&mallory, "Alice");
    assert_eq!(rig.person(&mallory).as_ref(), Some(&m));
    assert_eq!(rig.person(&alice).as_ref(), Some(&a));
    rig.push(
        &owner,
        vec![
            item(2, 250, "owner", None, Some("alice")),
            item(3, 350, "owner", None, Some("alice")),
        ],
    );
    assert_eq!(assigned(&rig, 1), (a.clone(), vec![]));
    assert_eq!(assigned(&rig, 2), (a.clone(), vec![]));
    let mut both = vec![a, m];
    both.sort();
    assert_eq!(assigned(&rig, 3), (String::new(), both));
    rig.done();
}

#[test]
fn a_label_stays_shared_from_the_first_time_somebody_else_had_it() {
    let (mut rig, owner) = Rig::new("owner");
    rig.join("alice");
    rig.push(&owner, vec![item(1, 150, "alice", None, None)]);
    for at in [300, 400] {
        rig.clock = at;
        rig.join("alice");
    }
    rig.push(&owner, vec![item(2, 350, "owner", None, Some("alice"))]);
    assert_eq!(assigned(&rig, 2).0, "");
    rig.done();
}

/// A label is one person's again when every installation that has it is that person, and only one goes by it.
#[test]
fn a_label_is_one_persons_again_only_when_nobody_else_has_it() {
    // Two installations wait with it, and one of them is confirmed.
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (first, second) = (rig.join("dana"), rig.join("dana"));
    let past = vec![
        item(1, 10, "dana", None, None),
        item(2, 450, "owner", None, Some("dana")),
    ];
    rig.push(&owner, past);
    let line = line_of(&mut rig, &owner, &first);
    rig.confirm(&owner, json!({"lines": [line]}));
    assert_eq!(assigned(&rig, 2).0, "");
    let line = line_of(&mut rig, &owner, &second);
    rig.confirm(&owner, json!({"lines": [line]}));
    assert_eq!(assigned(&rig, 2).0, id_of_label(&rig.team, "dana"));
    rig.done();

    // Another person took the label later than the installation that is confirmed.
    let (mut rig, owner) = Rig::new("owner");
    let (_, sam) = (rig.join("dana"), rig.join("sam"));
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    rig.clock = 300;
    let third = rig.join("dana");
    rig.push(&owner, vec![item(2, 400, "owner", None, Some("dana"))]);
    rig.clock = 500;
    rig.join_again(&sam, "dana");
    let lines = waiting(&rig.people(&owner));
    let dana = id_of_label(&rig.team, "dana");
    let line = lines
        .iter()
        .find(|line| line["principal_ref"] == json!(third.principal) && line["person_id"] == json!(dana))
        .unwrap();
    let line = text(line, "line");
    rig.confirm(&owner, json!({"lines": [line]}));
    assert_eq!(assigned(&rig, 2).0, "");
    rig.done();

    // Two persons with one label are joined.
    let (mut rig, owner) = Rig::new("owner");
    let alice = rig.join("alice");
    rig.push(&owner, vec![item(1, 150, "alice", None, None)]);
    rig.clock = 200;
    let other = rig.join("alice");
    let parted = rig
        .owner(
            &owner,
            "/v1/board/part",
            json!({"principal_ref": other.principal}),
        )
        .unwrap();
    rig.push(&owner, vec![item(2, 250, "owner", None, Some("alice"))]);
    assert_eq!(assigned(&rig, 2).0, "");
    let a = rig.person(&alice).unwrap();
    let join = json!({"into": a, "person_id": parted["person_id"]});
    rig.owner(&owner, "/v1/board/join", join).unwrap();
    assert_eq!(assigned(&rig, 2).0, a);
    rig.done();
}

#[test]
fn a_label_beside_an_id_makes_nobody() {
    let (mut rig, owner) = Rig::new("owner");
    rig.push(&owner, vec![item(1, 10, "owner", None, None)]);
    let id = rig.person(&owner).unwrap();
    let mut change = item(2, 20, "a-writer", Some(&id), Some("an-assignee"));
    let mut content: Value = serde_json::from_str(&change.content).unwrap();
    content["set"]["assignee_id"] = json!(id);
    change.content = content.to_string();
    rig.push(&owner, vec![change]);
    assert_eq!(rig.state.teams[&rig.team].people.persons.len(), 1);
    // The labels alone make two.
    rig.push(&owner, vec![item(3, 20, "a-writer", None, Some("an-assignee"))]);
    assert_eq!(rig.state.teams[&rig.team].people.persons.len(), 3);
    rig.done();
}

/// The first change of a label is the earliest one, wherever in a push it is.
#[test]
fn a_past_is_found_wherever_in_a_push_it_is() {
    for order in [[50, 150], [150, 50]] {
        let (mut rig, owner) = Rig::new("owner");
        rig.join("dana");
        let push = [1, 2]
            .into_iter()
            .zip(order)
            .map(|(n, at)| item(n, at, "dana", None, None));
        rig.push(&owner, push.collect());
        assert_eq!(waiting(&rig.people(&owner)).len(), 1, "{order:?}");
        rig.done();
    }
}

#[test]
fn the_labels_of_a_board_leave_room_for_the_teams_members() {
    let (mut rig, owner) = Rig::new("owner");
    for push in 0..6 {
        let items = (0..100).map(|n| item(push * 100 + n + 1, 20, &format!("label-{push}-{n}"), None, None));
        rig.push(&owner, items.collect());
    }
    assert_eq!(rig.state.teams[&rig.team].people.persons.len(), 500);
    let member = rig.join("somebody");
    assert!(rig.person(&member).is_some());
    rig.done();
}

#[test]
fn a_team_has_at_most_a_thousand_persons_and_a_person_at_most_thirty_two_labels() {
    let (mut rig, owner) = Rig::new("owner");
    rig.push(&owner, vec![item(1, 10, "owner", None, None)]);
    let members: Vec<Member> = (0..1000).map(|n| rig.join(&format!("member-{n}"))).collect();
    assert_eq!(rig.state.teams[&rig.team].people.persons.len(), 1000);
    assert_eq!(rig.person(&members[999]), None);
    let part = json!({"principal_ref": members[0].principal});
    let error = rig.owner(&owner, "/v1/board/part", part).unwrap_err();
    assert_eq!(error.code, Code::Conflict);

    let id = rig.person(&members[0]).unwrap();
    for n in 1..40 {
        rig.join_again(&members[0], &format!("label-{n}"));
    }
    let person = &rig.state.teams[&rig.team].people.persons[&id];
    assert_eq!((person.labels.len(), person.name.as_str()), (32, "label-39"));
    rig.board();
    rig.done();
}

/// The server writes nothing past the last number a file can have; who the installation is stays as it was.
#[test]
fn a_file_with_the_last_number_ties_and_breaks_nothing() {
    let (mut rig, owner) = Rig::new("owner");
    let alice = rig.join("alice");
    rig.push(&owner, vec![item(1, 10, "owner", None, None)]);
    let id = rig.person(&alice).unwrap();
    rig.push(
        &alice,
        vec![claim(&id, 999_999_999, json!({"name": "somebody else"}))],
    );
    rig.join_again(&alice, "Alice Two");
    assert_eq!(rig.person(&alice), Some(id));
    // The board is still read whole.
    rig.board();
    rig.done();
}

/// A person whose file came with the id that a label would make is not written over by who joins with the label.
#[test]
fn a_new_member_is_nobody_that_a_file_put_under_the_labels_id() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let id = id_of_label(&rig.team, "zoe");
    let person = json!({"name": "kim", "labels": [{"label": "kim"}]});
    rig.push(&owner, vec![claim(&id, 1, person)]);
    rig.confirm(&owner, json!({"all": true, "move_done": true}));
    let zoe = rig.join("zoe");
    assert!(rig.person(&zoe).is_some_and(|person| person != id));
    assert_eq!(rig.board().people.now(&id).unwrap().name, "kim");
    rig.done();
}

/// A later file of a person that says nothing of the person takes nothing back.
#[test]
fn a_file_with_no_person_in_it_takes_nothing_back() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let id = "00000000000000ee";
    let mut empty = claim(id, 6, json!({}));
    let mut content: Value = serde_json::from_str(&empty.content).unwrap();
    content.as_object_mut().unwrap().remove("person");
    empty.content = content.to_string();
    let named = claim(id, 5, json!({"name": "kim", "labels": [{"label": "kim"}]}));
    rig.push(&owner, vec![named, empty]);
    let kim = &rig.state.teams[&rig.team].people.persons[id];
    assert_eq!((kim.name.as_str(), kim.labels.len()), ("kim", 1));
    rig.done();
}

/// A person who is another by now has nothing left that a file could give a label to.
#[test]
fn a_file_of_a_person_who_is_another_gives_that_one_no_label() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (dana, kim) = (rig.join("dana"), rig.join("kim"));
    rig.push(&owner, vec![item(1, 10, "owner", None, None)]);
    rig.confirm(&owner, json!({"all": true}));
    let (d, k) = (rig.person(&dana).unwrap(), rig.person(&kim).unwrap());
    let join = json!({"into": d, "person_id": k});
    rig.owner(&owner, "/v1/board/join", join).unwrap();
    let labels = json!([{"label": "kim"}, {"label": "newbie"}]);
    rig.push(
        &kim,
        vec![claim(&k, 60, json!({"name": "kim", "labels": labels}))],
    );
    rig.confirm(&owner, json!({"move_done": true}));
    let newbie = rig.join("newbie");
    assert!(rig.person(&newbie).is_some_and(|person| person != d));
    rig.done();
}

/// A file cannot say that a label which two have is one's alone, nor bring a claim that is not shared.
#[test]
fn a_file_makes_no_shared_label_one_persons() {
    // The label is a person's whom only the board knows, and an installation's that was parted from that person.
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    rig.push(&owner, vec![item(1, 10, "dana", None, None)]);
    rig.clock = 300;
    let dana = rig.join("dana");
    let part = json!({"principal_ref": dana.principal});
    rig.owner(&owner, "/v1/board/part", part).unwrap();
    let old = id_of_label(&rig.team, "dana");
    let person = json!({"name": "dana", "labels": [{"label": "dana"}]});
    rig.push(
        &dana,
        vec![
            claim(&old, 60, person.clone()),
            item(2, 400, "owner", None, Some("dana")),
        ],
    );
    assert_eq!(assigned(&rig, 2).0, "");
    rig.done();

    // A new person with the label of somebody who waits.
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (_, mallory) = (rig.join("dana"), rig.join("mallory"));
    rig.push(&owner, vec![item(1, 10, "dana", None, None)]);
    rig.push(&mallory, vec![claim("00000000000000ee", 1, person)]);
    rig.push(&owner, vec![item(2, 400, "owner", None, Some("dana"))]);
    assert_eq!(assigned(&rig, 2).0, "");
    rig.done();
}

/// What the owner of a team that moves in is without a word, and what the owner is not.
#[test]
fn an_owner_is_tied_at_once_to_nobody_but_a_person_of_that_label_alone() {
    // An owner who waits, because two have the label, joins again under another one.
    let waits = || {
        let mut rig = Rig::moving();
        let owner = rig.join("sam");
        let dana = rig.join("dana");
        let past = vec![item(1, 10, "sam", None, None), item(2, 10, "kim", None, None)];
        let twice = json!({"name": "sam", "labels": [{"label": "sam"}, {"label": "samuel"}]});
        let sam = id_of_label(&rig.team, "sam");
        rig.push(&owner, [vec![claim(&sam, 1, twice)], past].concat());
        assert_eq!(rig.person(&owner), None);
        (rig, owner, dana)
    };
    // One that the board alone has: the owner is that person, by the server's own word.
    let (mut rig, owner, _) = waits();
    rig.join_again(&owner, "kim");
    let kim = id_of_label(&rig.team, "kim");
    assert_eq!(rig.person(&owner).as_ref(), Some(&kim));
    assert!(rig.state.teams[&rig.team].people.ties[&owner.principal].confirmed);
    rig.done();
    // One that nobody had.
    let (mut rig, owner, _) = waits();
    rig.join_again(&owner, "new");
    assert_eq!(rig.person(&owner), Some(id_of_label(&rig.team, "new")));
    assert!(rig.state.teams[&rig.team].people.ties[&owner.principal].confirmed);
    rig.done();
    // One of a person that another installation is.
    let (mut rig, owner, dana) = waits();
    let line = line_of(&mut rig, &owner, &dana);
    rig.confirm(&owner, json!({"lines": [line]}));
    assert!(rig.person(&dana).is_some());
    rig.join_again(&owner, "dana");
    assert_eq!(rig.person(&owner), None);
    rig.done();

    // A file says that the owner's person is another.
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let mallory = rig.join("mallory");
    let (o, m) = (id_of_label(&rig.team, "owner"), id_of_label(&rig.team, "mallory"));
    let person = json!({"name": "owner", "labels": [{"label": "owner"}], "into": m});
    rig.push(&mallory, vec![claim(&o, 1, person)]);
    assert_eq!(rig.person(&owner), None);
    rig.done();

    // Once everyone has moved in, an owner waits as anybody does.
    let (mut rig, owner) = Rig::new("owner");
    rig.push(
        &owner,
        vec![item(1, 10, "sam", None, None), item(2, 10, "kim", None, None)],
    );
    let sam = rig.join("sam");
    let to = json!({"principal_ref": sam.principal});
    rig.owner(&owner, "/v1/team/transfer", to).unwrap();
    assert_eq!(rig.register(&sam, None), None);
    rig.join_again(&sam, "kim");
    assert_eq!(rig.person(&sam), None);
    rig.done();
}

/// A member who left has no say in whose a label is, and none in what the whole list confirms.
#[test]
fn a_member_who_left_shares_no_label_and_keeps_no_line_apart() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let gone = rig.join("gone");
    let was = rig.join("dana");
    rig.leave(&gone);
    rig.leave(&was);
    let dana = rig.join("dana");
    rig.push(
        &owner,
        vec![
            item(1, 10, "dana", None, None),
            item(2, 150, "owner", None, Some("gone")),
        ],
    );
    assert_eq!(assigned(&rig, 2).0, id_of_label(&rig.team, "gone"));
    rig.confirm(&owner, json!({"all": true}));
    assert_eq!(rig.person(&dana), Some(id_of_label(&rig.team, "dana")));
    rig.done();
}

/// Installations of one label that were there at the making: the label is theirs from when the first of them joined.
#[test]
fn a_label_is_a_persons_from_when_the_first_installation_joined() {
    let (mut rig, owner) = Rig::new("owner");
    let labels: Vec<String> = (0..8).map(|n| format!("member-{n}")).collect();
    for at in [100, 300] {
        rig.clock = at;
        for label in &labels {
            rig.join(label);
        }
    }
    let between = (1..).zip(&labels);
    let between = between.map(|(n, label)| item(n, 200, "owner", None, Some(label)));
    rig.push(&owner, between.collect());
    for (n, label) in (1..).zip(&labels) {
        assert_eq!(assigned(&rig, n).0, id_of_label(&rig.team, label));
    }
    rig.done();
}

/// What a label did before is no part of a confirmation of the whole list once its person has two labels.
#[test]
fn a_past_of_a_person_with_two_labels_is_confirmed_by_itself() {
    let (mut rig, owner) = Rig::new("owner");
    let dana = rig.join("dana");
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    rig.join_again(&dana, "Dana Reed");
    rig.push(&owner, vec![item(2, 50, "dana", None, Some("dana"))]);
    let confirmed = rig.confirm(&owner, json!({"all": true}));
    assert_eq!(confirmed["confirmed"], json!([]));
    let lines = waiting(&confirmed);
    assert_eq!((lines.len(), &lines[0]["apart"]), (1, &json!(true)));
    rig.done();
}

/// Two files of a team that moved in each say that their person is the other. Both lines confirmed is one join.
#[test]
fn two_persons_that_files_make_each_other_are_one() {
    let mut rig = Rig::moving();
    let owner = rig.join("owner");
    let (dana, kim) = (rig.join("dana"), rig.join("kim"));
    let (d, k) = (id_of_label(&rig.team, "dana"), id_of_label(&rig.team, "kim"));
    rig.push(&owner, vec![item(1, 10, "owner", None, None)]);
    rig.confirm(&owner, json!({"all": true}));
    let said = |id: &str, label: &str, into: &str| {
        let person = json!({"name": label, "labels": [{"label": label}], "into": into});
        claim(id, 60, person)
    };
    rig.push(&owner, vec![said(&d, "dana", &k), said(&k, "kim", &d)]);
    let lines = waiting(&rig.people(&owner));
    let lines: Vec<String> = lines
        .iter()
        .filter(|line| line.get("into").is_some())
        .map(|line| text(line, "line"))
        .collect();
    assert_eq!(lines.len(), 2);
    rig.confirm(&owner, json!({"lines": lines}));
    assert_eq!(rig.person(&dana), rig.person(&kim));
    let board = rig.board();
    assert_eq!(board.people.now(&d).unwrap().id, board.people.now(&k).unwrap().id);
    rig.done();
}

/// An installation that was a person has the label for itself from now on, and one that waited from when it was shared.
#[test]
fn a_parted_installation_has_none_of_what_was_done_before() {
    let (mut rig, owner) = Rig::new("owner");
    let (first, sam) = (rig.join("dana"), rig.join("sam"));
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    rig.clock = 300;
    let waits = rig.join("dana");
    rig.clock = 500;
    rig.join_again(&sam, "dana");
    rig.push(&owner, vec![item(2, 400, "owner", None, Some("dana"))]);
    rig.clock = 600;
    let mut part = |who: &Member| {
        let part = json!({"principal_ref": who.principal});
        let parted = rig.owner(&owner, "/v1/board/part", part).unwrap();
        text(&parted, "person_id")
    };
    let (was_waiting, was_dana) = (part(&waits), part(&first));
    let board = rig.board();
    assert!(is_found_by(found(&board, 2), &was_waiting));
    assert!(!is_found_by(found(&board, 2), &was_dana));
    rig.done();
}

/// A member whose join is a take-in of a team that is here: what it ties is in the log, as what a join ties is.
#[test]
fn a_take_in_of_a_team_that_is_here_ties_as_a_join_does() {
    let (mut rig, owner) = Rig::new("owner");
    rig.push(&owner, vec![item(1, 10, "owner", None, None)]);
    let body = json!({"join_secret": rig.secret, "team_name": "ops", "human_label": "dana"});
    let answered = rig.ask(None, "/v1/team/take-in", body);
    let dana = member(&answered);
    assert_eq!(rig.person(&dana), Some(id_of_label(&rig.team, "dana")));
    rig.done();
}

/// A team with a board, whose owner is Dana, whose member Bob has one installation, and one more that waits with his
/// label.
fn one_waits() -> (Rig, Member, Member, Member) {
    let (mut rig, dana) = Rig::new("dana");
    let bob = rig.join("bob");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "bob", None, None)]);
    rig.clock = 300;
    let second = rig.join("bob");
    (rig, dana, bob, second)
}

#[test]
fn what_somebody_wrote_who_waited_is_theirs_once_the_owner_has_spoken() {
    let nobody = |rig: &Rig, n| assert_eq!(maker(rig, n), ("bob".to_owned(), String::new()));
    for word in ["confirm", "part", "another"] {
        let (mut rig, dana, bob, second) = one_waits();
        assert_eq!(rig.waits_with(&bob), None);
        assert_eq!(rig.waits_with(&dana), None);
        let id = rig.waits_with(&second).unwrap();
        assert_eq!(
            (rig.waits_with(&second), rig.register(&second, None)),
            (Some(id.clone()), None)
        );
        assert!(brigade_board::change::valid_id(&id));
        rig.push(
            &second,
            vec![
                item(2, 310, "bob", None, None),
                item_of_waiting(3, 320, "bob", &id),
            ],
        );
        nobody(&rig, 2);
        nobody(&rig, 3);
        // Nothing the board or the owner is told has the id until then.
        let (files, people) = (rig.files(), rig.people(&dana));
        assert!(!files.iter().any(|file| file.path.contains(&id)), "{files:?}");
        assert!(!people.to_string().contains(&id), "{people}");
        rig.clock = 400;
        let is = match word {
            "confirm" => {
                let line = line_of(&mut rig, &dana, &second);
                rig.confirm(&dana, json!({"lines": [line]}));
                rig.person(&bob).unwrap()
            }
            "part" => {
                let body = json!({"principal_ref": second.principal});
                let answered = rig.owner(&dana, "/v1/board/part", body).unwrap();
                assert_eq!(
                    answered["person_id"],
                    json!(id),
                    "the person they are has the id they wrote with"
                );
                nobody(&rig, 2);
                id.clone()
            }
            // Under a label that nobody has, they wait for nobody.
            _ => {
                rig.join_again(&second, "robert");
                rig.person(&second).unwrap()
            }
        };
        assert_eq!(
            (rig.person(&second), rig.waits_with(&second)),
            (Some(is.clone()), None),
            "{word}"
        );
        // A session that has not registered since writes with it still.
        rig.push(&second, vec![item_of_waiting(4, 410, "bob", &id)]);
        for n in [3, 4] {
            assert_eq!(maker(&rig, n).1, is, "{word}");
        }
        // It is no second person to anybody who asks who there is.
        let people = rig.people(&dana);
        let ids = people["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|person| text(person, "person_id"));
        let mut ids: Vec<String> = ids.collect();
        ids.sort();
        ids.dedup();
        assert_eq!(
            ids.len(),
            if word == "confirm" { 2 } else { 3 },
            "{word}: {people}"
        );
        rig.done();
    }
}

#[test]
fn nobody_takes_what_another_waits_with() {
    let (mut rig, dana, bob, second) = one_waits();
    let mallory = rig.join("bob");
    let (hers, his) = (
        rig.waits_with(&mallory).unwrap(),
        rig.waits_with(&second).unwrap(),
    );
    assert_ne!(hers, his, "two who wait under one label");
    // No request makes a person of it, a file under it is no word of the owner's, and joining again keeps it.
    for (path, body) in [
        (
            "/v1/board/join",
            json!({"into": rig.person(&bob), "person_id": his}),
        ),
        ("/v1/board/name", json!({"person_id": his, "name": "Rob"})),
    ] {
        assert_eq!(
            refused(&rig.owner(&dana, path, body).unwrap_err()).0,
            Code::InvalidInput
        );
    }
    let bob_id = rig.person(&bob).unwrap();
    rig.push(
        &mallory,
        vec![claim(&his, 7, json!({"name": "dana", "into": rig.person(&dana)}))],
    );
    rig.join_again(&mallory, "bob");
    assert_eq!(
        (rig.waits_with(&second), rig.person(&second)),
        (Some(his.clone()), None)
    );
    // The server says so after that file, and what he wrote is no line of Dana's.
    rig.push(&second, vec![item_of_waiting(7, 325, "bob", &his)]);
    assert_eq!(maker(&rig, 7), ("bob".to_owned(), his.clone()));
    assert!(waits(&rig, &his));
    let files = rig.files().len();
    rig.push(&second, vec![item_of_waiting(8, 326, "bob", &his)]);
    assert_eq!(rig.files().len(), files + 1, "it says so once for each such file");
    // What she writes with his id is the line of nobody until the owner speaks of him, and of him alone.
    rig.push(
        &mallory,
        vec![
            item_of_waiting(5, 330, "bob", &hers),
            item_of_waiting(6, 330, "bob", &his),
        ],
    );
    assert_eq!(maker(&rig, 5).1, "");
    let body = json!({"principal_ref": mallory.principal});
    rig.owner(&dana, "/v1/board/part", body).unwrap();
    assert_eq!(rig.person(&mallory), Some(hers.clone()));
    assert_eq!(
        (maker(&rig, 5).1, rig.waits_with(&second)),
        (hers.clone(), Some(his.clone()))
    );
    // The owner's word is the last on whom the id leads to, whatever the file said.
    let lines = waiting(&rig.people(&dana));
    let is_bobs = |line: &&Value| {
        line["principal_ref"] == json!(second.principal) && line["person_id"] == json!(bob_id)
    };
    let line = text(lines.iter().find(is_bobs).unwrap(), "line");
    rig.confirm(&dana, json!({"lines": [line]}));
    for n in [6, 7, 8] {
        assert_eq!(maker(&rig, n).1, bob_id);
    }
    rig.done();
}

#[test]
fn a_file_of_a_team_that_moves_in_makes_nobody_of_who_waits() {
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let sam = rig.join("sam");
    rig.push(&dana, vec![item(1, 50, "sam", None, None)]);
    let id = rig.waits_with(&sam).unwrap();
    rig.push(
        &sam,
        vec![claim(
            &id,
            3,
            json!({"name": "dana", "labels": [{"label": "dana"}]}),
        )],
    );
    assert_eq!(rig.waits_with(&sam), Some(id.clone()));
    rig.push(&sam, vec![item_of_waiting(2, 160, "sam", &id)]);
    let line = line_of(&mut rig, &dana, &sam);
    rig.confirm(&dana, json!({"lines": [line]}));
    assert_eq!(Some(maker(&rig, 2).1), rig.person(&sam));
    rig.done();
}
