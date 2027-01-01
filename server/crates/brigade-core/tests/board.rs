//! The rules of a team's board: who may push and read, what is refused, and what the state keeps of it.

use brigade_core::board::{self, BEGINNING, BoardRequest, Change, Mark};
use brigade_core::hash::sha256_hex;
use brigade_core::{Code, Entropy, Entry, Error, JoinFailures, Request, State, Timestamp, answer, limits};
use serde_json::{Value, json};

struct Counter(u8);

impl Entropy for Counter {
    fn fill(&mut self, buffer: &mut [u8]) {
        self.0 += 1;
        buffer.fill(self.0);
    }
}

struct Rig {
    state: State,
    log: Vec<Entry>,
    entropy: Counter,
}

const NOW: Timestamp = Timestamp(1_800_000_000_000_000);

impl Rig {
    fn new() -> Self {
        Self {
            state: State::default(),
            log: Vec::new(),
            entropy: Counter(0),
        }
    }

    fn ask(&mut self, credential: Option<&str>, path: &str, body: &Value) -> Result<Value, Error> {
        let (caller, body) = (credential.map(sha256_hex), body.to_string());
        let request = Request {
            caller: caller.as_deref(),
            may_create: true,
            may_own: true,
            carries: None,
            app: Some("https://brigade.example.com"),
            keeps_files: false,
            path,
            body: body.as_bytes(),
        };
        let outcome = answer(
            &mut self.state,
            &mut JoinFailures::new(),
            request,
            NOW,
            &mut self.entropy,
        )?;
        self.log.extend(outcome.entry.into_iter().chain(outcome.more));
        Ok(outcome.result)
    }

    fn read(&self, credential: Option<&str>, path: &str, body: &[u8]) -> Result<BoardRequest, Error> {
        let caller = credential.map(sha256_hex);
        board::read(
            &self.state,
            Request {
                caller: caller.as_deref(),
                may_create: false,
                may_own: true,
                carries: None,
                app: Some("https://brigade.example.com"),
                keeps_files: false,
                path,
                body,
            },
        )
    }

    fn push(&mut self, team_ref: &str, principal_ref: &str, file: &str, changes: Vec<Change>) {
        let entries = board::commit(
            &mut self.state,
            team_ref,
            principal_ref,
            file,
            changes,
            NOW,
            &mut self.entropy,
        );
        self.log.extend(entries);
    }

    fn mark(&self, team_ref: &str) -> Option<&Mark> {
        self.state.teams[team_ref].board.as_ref()
    }
}

fn text(value: &Value, member: &str) -> String {
    value[member]
        .as_str()
        .unwrap_or_else(|| panic!("{value}"))
        .to_owned()
}

fn change(n: usize, content: &str) -> Change {
    Change {
        path: format!("items/00000000000000aa/{n:09}-1767225600000-0000000a.json"),
        content: content.to_owned(),
    }
}

fn reason(error: &Error) -> (Code, &str, &str) {
    let detail = |name| error.details.get(name).map_or("", String::as_str);
    (error.code, detail("field"), detail("reason"))
}

#[test]
fn a_request_about_a_board_is_checked_in_the_order_of_every_request() {
    let mut rig = Rig::new();
    let made = rig
        .ask(None, "/v1/team/create", &json!({"team_name": "ops"}))
        .unwrap();
    let (credential, team) = (text(&made, "credential"), text(&made, "team_ref"));
    let other = rig
        .ask(None, "/v1/team/create", &json!({"team_name": "other"}))
        .unwrap();
    let stranger = text(&other, "credential");
    let good = json!({"team_ref": team, "changes": [change(1, "{}")]});

    for path in [board::PUSH_PATH, board::CHANGES_PATH] {
        assert!(board::known_path(path));
        let refused = |credential: Option<&str>, body: &[u8]| rig.read(credential, path, body).unwrap_err();
        // Before the credential: the size, and that it is one object.
        let long = vec![b' '; board::longest_body(path) + 1];
        assert_eq!(
            reason(&refused(None, &long)),
            (Code::InvalidInput, "body", "too_long")
        );
        assert_eq!(
            reason(&refused(None, b"[]")),
            (Code::InvalidInput, "", "malformed_json")
        );
        assert_eq!(refused(None, b"{}").code, Code::Unauthenticated);
        assert_eq!(
            refused(Some("not-a-credential-here"), b"{}").code,
            Code::Unauthenticated
        );
        assert_eq!(
            reason(&refused(Some(&credential), b"{}")),
            (Code::InvalidInput, "team_ref", "required")
        );
        // The team, before anything else the request holds; one that is not there reads the same.
        let foreign = refused(Some(&stranger), json!({"team_ref": team}).to_string().as_bytes());
        let missing = refused(Some(&stranger), br#"{"team_ref": "no-such-team"}"#);
        assert_eq!(foreign.code, Code::Unauthorized);
        assert_eq!(foreign.object(), missing.object());
    }
    let push = |body: Value| rig.read(Some(&credential), board::PUSH_PATH, body.to_string().as_bytes());
    assert_eq!(
        push(good).unwrap(),
        BoardRequest::Push {
            team_ref: team.clone(),
            principal_ref: text(&made, "principal_ref"),
            changes: vec![change(1, "{}")],
        }
    );
    // One change may be a mebibyte; two may not be more than one together.
    let (whole, over) = ("x".repeat(1 << 20), "x".repeat((1 << 20) + 1));
    assert!(push(json!({"team_ref": team, "changes": [change(1, &over)]})).is_ok());
    for (changes, wanted) in [
        (json!(null), ("changes", "required")),
        (json!([]), ("changes", "required")),
        (json!({}), ("", "malformed_json")),
        (json!([{"path": "x"}]), ("", "malformed_json")),
        (json!([{"path": "x", "content": 1}]), ("", "malformed_json")),
        (
            json!([change(1, &whole), change(2, "x")]),
            ("changes", "too_long"),
        ),
        (json!(vec![change(1, "{}"); 501]), ("changes", "too_long")),
    ] {
        let error = push(json!({"team_ref": team, "changes": changes})).unwrap_err();
        assert_eq!(reason(&error), (Code::InvalidInput, wanted.0, wanted.1));
    }
    assert!(push(json!({"team_ref": team, "changes": vec![change(1, "{}"); 500]})).is_ok());

    let changes = |body: Value| {
        rig.read(
            Some(&credential),
            board::CHANGES_PATH,
            body.to_string().as_bytes(),
        )
    };
    assert_eq!(
        changes(json!({"team_ref": team})).unwrap(),
        BoardRequest::Changes {
            team_ref: team.clone(),
            after: None,
            limit: limits::MAX_BOARD_CHANGES,
        }
    );
    for (member, value) in [
        ("limit", json!(0)),
        ("limit", json!(501)),
        ("wait_seconds", json!(31)),
        ("after", json!(7)),
    ] {
        let mut body = json!({"team_ref": team});
        body[member] = value;
        assert_eq!(reason(&changes(body).unwrap_err()).1, member);
    }
    assert_eq!(board::wait_seconds(br#"{"wait_seconds": 12}"#), 12);
    assert_eq!(board::wait_seconds(b"{}"), 0);
}

#[test]
fn the_state_keeps_how_far_a_board_goes_and_a_replay_ends_the_same() {
    let mut rig = Rig::new();
    let made = rig
        .ask(None, "/v1/team/create", &json!({"team_name": "ops"}))
        .unwrap();
    let (credential, team, principal) = (
        text(&made, "credential"),
        text(&made, "team_ref"),
        text(&made, "principal_ref"),
    );
    let registration = json!({
        "team_ref": team, "harness": "test", "harness_version": "1", "session_name": "a", "activity": "busy",
        "inbound": "accept",
    });
    let registered = rig
        .ask(Some(&credential), "/v1/session/register", &registration)
        .unwrap();
    assert!(
        registered["server_capabilities"]
            .as_array()
            .unwrap()
            .contains(&json!("board.exchange"))
    );
    let session = text(&registered, "session_id");
    let moved = |rig: &mut Rig, after: Value| {
        let body = json!({"session_id": session, "board_after": after});
        rig.ask(Some(&credential), "/v1/message/receive", &body).unwrap()["board_moved"].clone()
    };

    // A team nobody pushed a change of has no board, which a caller that asks from the beginning hears.
    assert_eq!(rig.mark(&team), None);
    assert_eq!(moved(&mut rig, json!(null)), Value::Null);
    assert_eq!(moved(&mut rig, json!(BEGINNING)), json!(false));

    let long = change(3, &"\u{1}".repeat(1 << 20));
    rig.push(
        &team,
        &principal,
        "file-a",
        vec![change(1, "{}"), change(2, "é"), long.clone()],
    );
    let mut by_hand = Mark::new("file-a");
    [change(1, "{}"), change(2, "é"), long]
        .iter()
        .for_each(|change| by_hand.advance(change));
    assert_eq!(rig.mark(&team), Some(&by_hand));
    assert_eq!(by_hand.position, 3);
    assert_eq!(moved(&mut rig, json!(BEGINNING)), json!(true));
    assert_eq!(moved(&mut rig, json!(by_hand.cursor())), json!(false));
    // A cursor of another board, or none at all, is one to ask with.
    assert_eq!(moved(&mut rig, json!("b1.3.00")), json!(true));
    assert_eq!(moved(&mut rig, json!("")), json!(true));

    // The file is named by the first push alone.
    rig.push(&team, &principal, "file-b", vec![change(4, "{}")]);
    assert_eq!(rig.mark(&team).map(|mark| mark.file.as_str()), Some("file-a"));

    let mut again = State::default();
    for entry in &rig.log {
        let read = Entry::decode(&entry.encode()).unwrap();
        again.replay(&read).unwrap();
    }
    assert!(again == rig.state);
    // And a state that was written reads back with its boards.
    let written = serde_json::to_vec(&rig.state).unwrap();
    assert!(serde_json::from_slice::<State>(&written).unwrap() == rig.state);

    // A log that ends inside the long change holds no part of it, and the change can be pushed again.
    let cut: Vec<&Entry> = rig.log.iter().take(rig.log.len() - 3).collect();
    let mut ended = State::default();
    cut.iter().for_each(|entry| ended.replay(entry).unwrap());
    assert_eq!(ended.teams[&team].board.as_ref().unwrap().position, 2);
    board::commit(
        &mut ended,
        &team,
        &principal,
        "x",
        vec![change(3, "short")],
        NOW,
        &mut Counter(90),
    );
    assert_eq!(ended.teams[&team].board.as_ref().unwrap().position, 3);
}

#[test]
fn a_push_ends_the_retry_key_of_its_principal_and_of_nobody_else() {
    let mut rig = Rig::new();
    // Put together here: no file of the repository holds the shape of a join secret.
    let secret = ["brg1", "north-team", "a-secret-part-that-is-long-enough"].join(".");
    let taken = rig
        .ask(
            None,
            "/v1/team/take-in",
            &json!({"join_secret": secret, "team_name": "ops", "retry_key": "a-key-of-twenty-two-characters-or-more"}),
        )
        .unwrap();
    let joined = rig
        .ask(None, "/v1/team/join", &json!({"join_secret": secret}))
        .unwrap();
    let keeps = |rig: &Rig| rig.state.teams["north-team"].take_in_retry.is_some();
    assert!(keeps(&rig));
    rig.push(
        "north-team",
        &text(&joined, "principal_ref"),
        "f",
        vec![change(1, "{}")],
    );
    assert!(keeps(&rig));
    rig.push(
        "north-team",
        &text(&taken, "principal_ref"),
        "f",
        vec![change(2, "{}")],
    );
    assert!(!keeps(&rig));
}
