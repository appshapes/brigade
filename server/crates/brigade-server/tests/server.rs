//! The server as a process: started, asked over HTTP, killed and started again.
//!
//! The rules themselves are `brigade-core`'s tests and the conformance suite's. These tests are what only a
//! running process can show: that what was answered is still there after a kill, that a receive that waits
//! is answered when it should be, and that the listener does what the operator told it.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

mod common;

use common::{Scratch, Server, import_team, log_arguments, parse, remove_team, request, text};

/// The longest wait a receive may ask for (docs/backend-rest-v1.md, section 4: 0 to 30). A test that holds that
/// a waiting receive was answered by a change asks for it, and holds that the answer came before it ran out.
const LONGEST_WAIT: u64 = 30;

/// A member of a team on a server: its credential, its team and one session.
struct Member {
    credential: String,
    team_ref: String,
    session: String,
}

fn register(server: &Server, credential: &str, team_ref: &str, name: &str) -> String {
    let registration = json!({
        "team_ref": team_ref, "harness": "test", "harness_version": "1", "session_name": name,
        "activity": "busy", "inbound": "accept",
    });
    text(
        &server.ok(credential, "/v1/session/register", &registration),
        "session_id",
    )
}

/// Creates a team with two members, each with one session.
fn team_of_two(server: &Server) -> (Member, Member, String) {
    let (status, created) = server.post(
        None,
        "/v1/team/create",
        &json!({"team_name": "ops", "human_label": "alice"}),
    );
    assert_eq!(status, 200, "{created}");
    let created = &created["result"];
    let (secret, team_ref) = (text(created, "join_secret"), text(created, "team_ref"));
    let alice = text(created, "credential");
    let (status, joined) = server.post(
        None,
        "/v1/team/join",
        &json!({"join_secret": secret, "human_label": "bob"}),
    );
    assert_eq!(status, 200, "{joined}");
    let bob = text(&joined["result"], "credential");
    let a = register(server, &alice, &team_ref, "alpha");
    let b = register(server, &bob, &team_ref, "beta");
    (
        Member {
            credential: alice,
            team_ref: team_ref.clone(),
            session: a,
        },
        Member {
            credential: bob,
            team_ref,
            session: b,
        },
        secret,
    )
}

fn send(server: &Server, from: &Member, to: &Member, body: &str, key: &str) -> Value {
    let request = json!({
        "sender_session_id": from.session, "recipient_session_id": to.session, "body": body, "idempotency_key": key,
    });
    server.ok(&from.credential, "/v1/message/send", &request)
}

fn bodies(result: &Value) -> Vec<String> {
    result["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| text(message, "body"))
        .collect()
}

/// What was answered is still there after the process is killed, and after it is stopped and started.
fn everything_answered_survives(log: &str) {
    let scratch = Scratch::new(&format!("survives-{log}"));
    let arguments = log_arguments(log, &scratch);
    let server = Server::start(&scratch, &arguments);
    let (alice, bob, secret) = team_of_two(&server);
    let first = send(&server, &alice, &bob, "acknowledged before the kill", "k1");
    let second = send(&server, &alice, &bob, "still unacknowledged", "k2");
    send(&server, &alice, &bob, "and this one", "k3");
    let acked = json!({"session_id": bob.session, "message_ids": [first["message_id"]]});
    server.ok(&bob.credential, "/v1/message/ack", &acked);
    let before = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session, "limit": 1}),
    );
    let cursor = text(&before, "cursor");
    server.kill();

    let server = Server::start(&scratch, &arguments);
    // Every unacknowledged message is there, in order, with the id it had; the acknowledged one is not.
    let after = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(bodies(&after), ["still unacknowledged", "and this one"]);
    assert_eq!(after["messages"][0]["message_id"], second["message_id"]);
    assert_eq!(text(&after, "cursor"), cursor);
    // The cursor from before the kill still stands for what it stood for.
    send(&server, &alice, &bob, "after the restart", "k4");
    let since = json!({"session_id": bob.session, "after": cursor});
    assert_eq!(
        bodies(&server.ok(&bob.credential, "/v1/message/receive", &since)),
        ["after the restart"]
    );
    // An idempotency key from before the kill answers with the first send, and an acknowledgement is kept.
    let again = send(&server, &alice, &bob, "acknowledged before the kill", "k1");
    assert_eq!(
        (again["duplicate"].clone(), again["message_id"].clone()),
        (json!(true), first["message_id"].clone())
    );
    assert_eq!(
        server.ok(&bob.credential, "/v1/message/ack", &acked),
        json!({"acked": [first["message_id"]], "unknown": []})
    );
    // The team, its members, their sessions and the join secret are as they were.
    let listed = server.ok(
        &alice.credential,
        "/v1/session/list",
        &json!({"team_ref": alice.team_ref}),
    );
    assert_eq!(listed["sessions"].as_array().unwrap().len(), 2);
    let (status, _) = server.post(None, "/v1/team/join", &json!({"join_secret": secret}));
    assert_eq!(status, 200);

    // A stop writes a snapshot, and a start from it holds the same.
    server.stop();
    let snapshots = std::fs::read_dir(scratch.path("data").join("snapshots"))
        .unwrap()
        .count();
    assert!(snapshots >= 1);
    let server = Server::start(&scratch, &arguments);
    let after = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(
        bodies(&after),
        ["still unacknowledged", "and this one", "after the restart"]
    );
    let members = server.ok(
        &alice.credential,
        "/v1/team/members",
        &json!({"team_ref": alice.team_ref}),
    );
    assert_eq!(members["members"].as_array().unwrap().len(), 3);
    server.stop();
}

#[test]
fn everything_answered_survives_a_kill_on_the_file_log() {
    everything_answered_survives("file");
}

#[cfg(feature = "cavalry")]
#[test]
fn everything_answered_survives_a_kill_on_the_cavalry_feed() {
    everything_answered_survives("cavalry");
}

/// A process held still for longer than Cavalry's liveness timeouts, as a virtual machine is while it is
/// moved, comes back with its Cavalry client closed. The next append connects again and loses nothing.
#[cfg(feature = "cavalry")]
#[test]
fn a_server_that_was_held_still_goes_on_where_it_stopped() {
    let scratch = Scratch::new("held-still");
    let arguments = log_arguments("cavalry", &scratch);
    let server = Server::start(&scratch, &arguments);
    let (alice, bob, _) = team_of_two(&server);
    send(&server, &alice, &bob, "before the pause", "p1");

    let signal = |name: &str| {
        let status = Command::new("kill")
            .arg(name)
            .arg(server.child.id().to_string())
            .status()
            .unwrap();
        assert!(status.success());
    };
    signal("-STOP");
    std::thread::sleep(Duration::from_secs(12));
    signal("-CONT");

    send(&server, &alice, &bob, "after the pause", "p2");
    send(&server, &alice, &bob, "and one more", "p3");
    let pending = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(
        bodies(&pending),
        ["before the pause", "after the pause", "and one more"]
    );
    // The pause was long enough to close the client, so this is the path that was taken.
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(said.contains("connected again"), "{said}");
    server.kill();

    // What the feed holds after all that is each record once, in order.
    let server = Server::start(&scratch, &arguments);
    let pending = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(
        bodies(&pending),
        ["before the pause", "after the pause", "and one more"]
    );
    server.stop();
}

/// A feed is rolled when a snapshot is taken, and the recordings every kept snapshot stands for are let go
/// of. With a snapshot every few records and a roll at every one, a short run does both many times; what was
/// answered is all there after a kill, and the feed's directory does not grow with every recording.
#[cfg(feature = "cavalry")]
#[test]
fn the_feed_is_rolled_and_let_go_of_as_snapshots_cover_it() {
    let scratch = Scratch::new("rolled");
    let mut arguments = log_arguments("cavalry", &scratch);
    arguments.extend(["--snapshot-every".to_owned(), "4".to_owned()]);
    arguments.extend(["--feed-roll-bytes".to_owned(), "1".to_owned()]);
    let server = Server::start(&scratch, &arguments);
    let (alice, bob, _) = team_of_two(&server);
    let mut kept = Vec::new();
    // Eighteen sends stay inside a session's minute; the heartbeats between them are records too.
    for number in 0..18 {
        let sent = send(
            &server,
            &alice,
            &bob,
            &format!("message {number}"),
            &format!("r{number}"),
        );
        if number % 8 == 0 {
            kept.push(format!("message {number}"));
        } else {
            let acked = json!({"session_id": bob.session, "message_ids": [sent["message_id"]]});
            server.ok(&bob.credential, "/v1/message/ack", &acked);
        }
        for member in [&alice, &bob] {
            let beat = json!({"session_id": member.session, "heartbeat": {}});
            server.ok(&member.credential, "/v1/session/heartbeat", &beat);
        }
    }
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    let rolls = said.matches("was rolled at position").count();
    assert!(rolls >= 10, "{rolls} rolls:\n{said}");
    assert!(said.contains("let go of"), "{said}");
    assert!(!said.contains("was not let go of"), "{said}");
    // Each recording has a file of its own. With none let go of there would be one for every roll.
    let files = std::fs::read_dir(scratch.path("data").join("feed"))
        .unwrap()
        .count();
    assert!(
        files < rolls,
        "{files} files in the feed's directory after {rolls} rolls"
    );
    server.kill();

    let server = Server::start(&scratch, &arguments);
    let pending = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(bodies(&pending), kept);
    // A key from the first messages still answers with the first send: the state came through the snapshots.
    let again = send(&server, &alice, &bob, "message 0", "r0");
    assert_eq!(again["duplicate"], json!(true));
    send(&server, &alice, &bob, "after the restart", "r-after");
    server.stop();

    let server = Server::start(&scratch, &arguments);
    let pending = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    kept.push("after the restart".to_owned());
    assert_eq!(bodies(&pending), kept);
    server.stop();
}

#[test]
fn a_receive_that_waits_is_answered_when_it_should_be() {
    let scratch = Scratch::new("waits");
    let server = Arc::new(Server::start(&scratch, &log_arguments("file", &scratch)));
    let (alice, bob, _) = team_of_two(&server);
    // Each request asks for the longest wait the contract allows, so that an answer before it ends was
    // given by the change and not by the wait's end: what is held is that order, and not how fast this
    // machine answers (work item 451). The contract's second is the server's wake on each change of
    // state (http.rs), which this order holds.
    let waiting = |member: &Member| {
        let (server, credential) = (Arc::clone(&server), member.credential.clone());
        let request = json!({"session_id": member.session, "wait_seconds": LONGEST_WAIT});
        std::thread::spawn(move || {
            let started = Instant::now();
            let (status, envelope) = server.post(Some(&credential), "/v1/message/receive", &request);
            (status, envelope, started.elapsed())
        })
    };

    // With nothing to wait for, and with no wait asked, the answer is at once.
    let (status, envelope) = server.post(
        Some(&bob.credential),
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!((status, envelope["result"]["messages"].clone()), (200, json!([])));

    // A message accepted while the request waits is its answer.
    let held = waiting(&bob);
    std::thread::sleep(Duration::from_millis(400));
    send(&server, &alice, &bob, "while you waited", "w1");
    let (status, envelope, took) = held.join().unwrap();
    assert_eq!(status, 200);
    assert_eq!(bodies(&envelope["result"]), ["while you waited"]);
    assert!(
        took < Duration::from_secs(LONGEST_WAIT),
        "answered after {took:?}, at the end of its wait: the change did not wake it"
    );

    // A wait that sees nothing ends when its time has passed, with an empty answer and a cursor.
    let request = json!({"session_id": alice.session, "wait_seconds": 1});
    let started = Instant::now();
    let (status, envelope) = server.post(Some(&alice.credential), "/v1/message/receive", &request);
    assert_eq!((status, envelope["result"]["messages"].clone()), (200, json!([])));
    assert!(envelope["result"]["cursor"].is_string());
    assert!(
        started.elapsed() >= Duration::from_millis(900),
        "{:?}",
        started.elapsed()
    );

    // A member that leaves is refused within the second, although its request had long to wait.
    let held = waiting(&alice);
    std::thread::sleep(Duration::from_millis(400));
    server.ok(
        &alice.credential,
        "/v1/team/leave",
        &json!({"team_ref": alice.team_ref}),
    );
    let (status, envelope, took) = held.join().unwrap();
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (403, "unauthorized")
    );
    assert!(
        took < Duration::from_secs(LONGEST_WAIT),
        "answered after {took:?}, at the end of its wait: the change did not wake it"
    );

    // So is one whose credential is revoked. The message in bob's inbox is acknowledged first, so that the
    // request has nothing to answer with and waits.
    let pending = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    let acked = json!({"session_id": bob.session, "message_ids": [pending["messages"][0]["message_id"]]});
    server.ok(&bob.credential, "/v1/message/ack", &acked);
    let held = waiting(&bob);
    std::thread::sleep(Duration::from_millis(400));
    server.ok(&bob.credential, "/v1/credential/revoke", &json!({}));
    let (status, envelope, took) = held.join().unwrap();
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (401, "unauthenticated")
    );
    assert!(
        took < Duration::from_secs(LONGEST_WAIT),
        "answered after {took:?}, at the end of its wait: the change did not wake it"
    );
}

#[test]
fn the_transport_is_the_contracts() {
    let scratch = Scratch::new("transport");
    let server = Server::start(&scratch, &log_arguments("file", &scratch));
    let authority = server.url.strip_prefix("http://").unwrap().to_owned();
    let whole = |bytes: &[u8]| {
        let mut stream = TcpStream::connect(&authority).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        stream.write_all(bytes).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        response
    };
    let raw = |bytes: &[u8]| parse(&whole(bytes));

    // What the server is, with no credential: the contract, its own name and version, and that it carries
    // the administration endpoints and the ones that take a team in and move it, which the adapter asks
    // before it sends a command of either kind.
    let (status, info) = server.post(None, "/v1/info", &json!({}));
    assert_eq!(status, 200);
    assert_eq!(info["result"]["contract_version"], json!("1"));
    assert_eq!(info["result"]["server"]["name"], json!("brigade-server"));
    assert_eq!(
        info["result"]["server"]["version"],
        json!(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        info["result"]["capabilities"],
        json!([
            "team.admin",
            "team.take_in",
            "team.move",
            "board.exchange",
            "board.people"
        ])
    );

    // An unknown path is 404 whatever the method; a known one that is not a POST is refused.
    let (status, envelope) = server.post(None, "/v1/team/delete", &json!({}));
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (404, "not_found")
    );
    let (status, _) = raw(format!("GET /nowhere HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes());
    assert_eq!(status, 404);
    // Nobody can sign in at this server, and a browser reads so as a page of its own (work item 722). A program, and
    // whoever asks for one of the contract's paths, is answered as before.
    let browser = |path: &str| {
        let asked =
            format!("GET {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: text/html,*/*;q=0.8\r\n\r\n");
        String::from_utf8(whole(asked.as_bytes())).unwrap()
    };
    for path in ["/", "/app/", "/app/sign-in"] {
        let page = browser(path);
        assert!(page.starts_with("HTTP/1.1 404 "), "{path}: {page}");
        assert!(
            page.contains("content-security-policy: default-src 'none';"),
            "{path}: {page}"
        );
        assert!(
            page.contains("<h1>The board does not open in a browser here yet</h1>"),
            "{path}: {page}"
        );
    }
    assert!(browser("/v1/info").contains("content-type: application/json"));
    let (status, envelope) = raw(format!("GET /app/ HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes());
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (404, "not_found")
    );
    let (status, envelope) = raw(format!("GET /v1/info HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes());
    assert_eq!(
        (status, text(&envelope["error"]["details"], "field").as_str()),
        (400, "method")
    );

    // No credential, and one the server does not know, are 401 on everything but create and join.
    for credential in [None, Some("0123456789abcdef0123456789abcdef")] {
        let (status, envelope) = server.post(credential, "/v1/session/list", &json!({"team_ref": "t"}));
        assert_eq!(
            (status, text(&envelope["error"], "code").as_str()),
            (401, "unauthenticated")
        );
        assert_eq!(envelope["error"]["retryable"], json!(false));
    }

    // The credential is looked at before the request's shape: a request with both wrong is told the first.
    let (status, envelope) = server.post(None, "/v1/session/heartbeat", &json!({}));
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (401, "unauthenticated")
    );
    let forged = json!({"sender": {"principal_ref": "p"}});
    let (status, _) = server.post(
        Some("0123456789abcdef0123456789abcdef"),
        "/v1/message/send",
        &forged,
    );
    assert_eq!(status, 401);

    // A body that is not one JSON object, and one over the megabyte, are refused as the request's fault.
    let (status, envelope) = raw(&request(&authority, None, "/v1/team/create", "[1, 2", &[]));
    assert_eq!(
        (status, text(&envelope["error"]["details"], "reason").as_str()),
        (400, "malformed_json")
    );
    let long = format!("{{\"team_name\":\"{}\"}}", "x".repeat(1 << 20));
    let (status, envelope) = raw(&request(&authority, None, "/v1/team/create", &long, &[]));
    assert_eq!(
        (status, text(&envelope["error"]["details"], "reason").as_str()),
        (400, "too_long")
    );
    // A request sent in pieces with no length named is read like any other.
    let chunked = format!(
        "POST /v1/team/create HTTP/1.1\r\nHost: {authority}\r\nTransfer-Encoding: chunked\r\n\r\n\
         13\r\n{{\"team_name\":\"ops\"}}\r\n0\r\n\r\n"
    );
    let (status, envelope) = raw(chunked.as_bytes());
    assert_eq!(status, 200, "{envelope}");
    assert!(envelope["result"]["credential"].is_string());

    // The statuses the contract pairs with the codes that need a team to show.
    let (alice, bob, _) = team_of_two(&server);
    let cases = [
        (
            "/v1/session/list",
            json!({"team_ref": "no-such-team"}),
            403,
            "unauthorized",
        ),
        (
            "/v1/session/close",
            json!({"session_id": bob.session}),
            404,
            "not_found",
        ),
        (
            "/v1/session/register",
            json!({"team_ref": alice.team_ref}),
            400,
            "invalid_input",
        ),
    ];
    for (path, body, expected, code) in cases {
        let (status, envelope) = server.post(Some(&alice.credential), path, &body);
        assert_eq!(
            (status, text(&envelope["error"], "code").as_str()),
            (expected, code),
            "{path}"
        );
    }
    server.ok(
        &alice.credential,
        "/v1/session/close",
        &json!({"session_id": alice.session}),
    );
    let beat = json!({"session_id": alice.session, "heartbeat": {}});
    let (status, envelope) = server.post(Some(&alice.credential), "/v1/session/heartbeat", &beat);
    assert_eq!(
        (status, text(&envelope["error"]["details"], "reason").as_str()),
        (409, "session_closed")
    );
}

#[test]
fn a_creation_token_is_needed_where_the_operator_set_one() {
    let scratch = Scratch::new("token");
    let token_file = scratch.path("create-token");
    std::fs::write(&token_file, "let-me-make-a-team\n").unwrap();
    let mut arguments = log_arguments("file", &scratch);
    arguments.extend(["--create-token-file".to_owned(), token_file.display().to_string()]);
    let server = Server::start(&scratch, &arguments);
    let authority = server.url.strip_prefix("http://").unwrap().to_owned();
    let create = |headers: &[(&str, &str)]| {
        let mut stream = TcpStream::connect(&authority).unwrap();
        stream
            .write_all(&request(
                &authority,
                None,
                "/v1/team/create",
                r#"{"team_name":"ops"}"#,
                headers,
            ))
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        parse(&response)
    };
    let (status, envelope) = create(&[]);
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (403, "unauthorized")
    );
    let (status, _) = create(&[("Brigade-Create-Token", "not-the-token")]);
    assert_eq!(status, 403);
    let (status, envelope) = create(&[("Brigade-Create-Token", "let-me-make-a-team")]);
    assert_eq!(status, 200, "{envelope}");
    // The token gates creating a team and nothing else: joining one needs the team's secret alone.
    let secret = text(&envelope["result"], "join_secret");
    let (status, _) = server.post(None, "/v1/team/join", &json!({"join_secret": secret}));
    assert_eq!(status, 200);

    // Taking a team in puts a team on the server as creating one does, and is held to the same token:
    // without it the request is refused in a creation's words, whatever it holds, a team that is here
    // under the secret it presents included.
    let elsewhere = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let take_in = |held: &str, headers: &[(&str, &str)]| {
        let body = json!({"join_secret": held, "team_name": "ops"}).to_string();
        let mut stream = TcpStream::connect(&authority).unwrap();
        stream
            .write_all(&request(&authority, None, "/v1/team/take-in", &body, headers))
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        parse(&response)
    };
    let (_, uniform) = create(&[]);
    for held in [elsewhere.as_str(), secret.as_str(), "not-a-join-secret"] {
        for headers in [&[][..], &[("Brigade-Create-Token", "not-the-token")][..]] {
            let (status, envelope) = take_in(held, headers);
            assert_eq!(status, 403, "{envelope}");
            assert_eq!(envelope, uniform);
        }
    }
    // The order is a creation's (the contract's section 3b): that the body is one JSON object, then the
    // token, then what the object holds. So a caller without the token is told of a body that is no JSON
    // object, as on any path, and of nothing that is in one: members of the wrong type, which the caller
    // with the token is told of, read to it as the refusal of the token does.
    let raw = |path: &str, body: &str, headers: &[(&str, &str)]| {
        let mut stream = TcpStream::connect(&authority).unwrap();
        stream
            .write_all(&request(&authority, None, path, body, headers))
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        parse(&response)
    };
    let mistyped = r#"{"join_secret":7,"team_name":{"a":1}}"#;
    for path in ["/v1/team/create", "/v1/team/take-in"] {
        let (status, envelope) = raw(path, "{not json", &[]);
        assert_eq!(
            (status, text(&envelope["error"]["details"], "reason").as_str()),
            (400, "malformed_json"),
            "{path}"
        );
        let (status, envelope) = raw(path, mistyped, &[]);
        assert_eq!((status, &envelope), (403, &uniform), "{path}");
        let (status, envelope) = raw(path, mistyped, &[("Brigade-Create-Token", "let-me-make-a-team")]);
        assert_eq!(
            (status, text(&envelope["error"], "code").as_str()),
            (400, "invalid_input"),
            "{path}"
        );
    }
    let (status, envelope) = take_in(&elsewhere, &[("Brigade-Create-Token", "let-me-make-a-team")]);
    assert_eq!(status, 200, "{envelope}");
    assert_eq!(
        (&envelope["result"]["taken_in"], &envelope["result"]["owner"]),
        (&json!(true), &json!(true))
    );
    // Opening and closing a team's move is its owner's, by its credential, and needs no token.
    let owner = text(&envelope["result"], "credential");
    let opened = server.ok(&owner, "/v1/team/open-move", &json!({"team_ref": ELSEWHERE}));
    assert_eq!(opened["replaced"], json!(false));
    let closed = server.ok(&owner, "/v1/team/close-move", &json!({"team_ref": ELSEWHERE}));
    assert_eq!(closed["closed"], json!(true));
    // Nothing the server wrote about itself holds the token, the secret or the ticket. It is the server's
    // own lines that are read: they say that the team was taken in and that its move was opened.
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(
        said.contains(&format!("took in team ops ({ELSEWHERE})")),
        "{said}"
    );
    assert!(
        said.contains(&format!("opened the move of team ops ({ELSEWHERE})")),
        "{said}"
    );
    assert!(!said.contains("let-me-make-a-team"), "{said}");
    assert!(!said.contains("kept-from-the-other-backend"), "{said}");
    let ticket = text(&opened, "ticket");
    assert!(!said.contains(ticket.rsplit('.').next().unwrap()), "{said}");
}

/// A server that is started to be stopped by a test of its own, with a shell that already waits to send
/// SIGTERM: one byte to the shell sends it, and no process is started between the wish and the signal.
struct Armed {
    /// The server. It is killed and reaped when the test ends, however it ends.
    server: Server,
    /// The shell that sends the signal when it reads a line. It ends by itself when its input closes.
    shell: std::process::Child,
    scratch: Scratch,
}

impl Armed {
    fn start(test: &str) -> Self {
        let scratch = Scratch::new(test);
        let stderr = std::fs::File::create(scratch.path("stderr")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
            .arg("--data")
            .arg(scratch.path("data"))
            .args(["--listen", "127.0.0.1:0", "--address-file"])
            .arg(scratch.path("address"))
            .args(log_arguments("file", &scratch))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .unwrap();
        let shell = Command::new("sh")
            .args(["-c", &format!("read go && kill -TERM {}", child.id())])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let server = Server {
            child,
            url: String::new(),
            stderr: scratch.path("stderr"),
        };
        Self {
            server,
            shell,
            scratch,
        }
    }

    fn said(&self) -> String {
        std::fs::read_to_string(self.scratch.path("stderr")).unwrap_or_default()
    }

    /// Whether the address file is there, whole.
    fn says_where_it_listens(&self) -> bool {
        std::fs::read_to_string(self.scratch.path("address")).is_ok_and(|url| url.ends_with('\n'))
    }

    /// Sends the signal and answers how the server ended, within thirty seconds.
    fn stop(&mut self) -> std::process::ExitStatus {
        self.shell.stdin.take().unwrap().write_all(b"\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(ended) = self.server.child.try_wait().unwrap() {
                let sent = self.shell.wait().unwrap();
                assert!(sent.success(), "the signal was not sent: {sent}");
                return ended;
            }
            assert!(
                Instant::now() < deadline,
                "the server did not end within thirty seconds of its stop:\n{}",
                self.said()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// A stop that comes at the first sight of the address is heard (work item 374).
///
/// The address file is what tells a test, a script or an operator's unit that the server is up, so a stop can
/// follow it at once. Until work item 374 the file was written before the server listened for SIGTERM and
/// SIGINT. A stop inside that moment ended the process by the signal's default action: no last snapshot, and
/// a status of "signal: 15". A gateway test that stops a server the moment it has started failed one run in
/// four on a loaded machine.
///
/// The stop here is as close behind the file as a test can put it: the shell that sends the signal already
/// waits, and the test looks for the file without a pause.
#[test]
fn a_stop_at_the_first_sight_of_the_address_is_heard() {
    for round in 0..24 {
        let mut armed = Armed::start(&format!("stop-at-first-sight-{round}"));
        let deadline = Instant::now() + Duration::from_secs(30);
        while !armed.says_where_it_listens() {
            assert!(
                armed.server.child.try_wait().unwrap().is_none() && Instant::now() < deadline,
                "round {round}: the server did not say where it listens:\n{}",
                armed.said()
            );
            std::hint::spin_loop();
        }
        let ended = armed.stop();
        let said = armed.said();
        assert!(
            ended.success(),
            "round {round}: the server ended with {ended}:\n{said}"
        );
        // It stopped as a server stops, by its own word, not by the signal's default action.
        assert!(
            said.contains("listening on") && said.contains("stopping"),
            "round {round}:\n{said}"
        );
    }
}

/// A stop at any moment of a start ends in one of three ways, and never in a fourth.
///
/// Before the server listens for signals, while it reads its log, the signal ends it at once and nothing has
/// said that it is up. From then on a stop is a stop: one that comes before the server is up ends the start
/// without the address file and without `listening on`, and one that comes after ends a server that had said
/// both. The fourth way is the one work item 374 found: the address file there and the process ended by the
/// signal. The stops here come from none to sixty milliseconds after the start, to land in each of the three.
#[test]
fn a_stop_at_any_moment_of_a_start_never_ends_a_server_that_said_it_was_up_by_the_signal() {
    let (mut by_signal, mut before_up, mut after_up) = (0, 0, 0);
    for round in 0..31_u64 {
        let mut armed = Armed::start(&format!("stop-at-any-moment-{round}"));
        std::thread::sleep(Duration::from_millis(round * 2));
        let ended = armed.stop();
        let (said, address) = (armed.said(), armed.says_where_it_listens());
        let told = format!("round {round}: ended with {ended}, the address file there: {address}:\n{said}");
        if ended.success() {
            assert!(said.contains("stopping"), "{told}");
            // The file and the line come together or not at all.
            assert_eq!(address, said.contains("listening on"), "{told}");
            if address {
                after_up += 1;
            } else {
                assert!(said.contains("the stop came before the server was up"), "{told}");
                before_up += 1;
            }
        } else {
            assert!(!address && !said.contains("listening on"), "{told}");
            by_signal += 1;
        }
    }
    // How many ended each way depends on the machine, so it is said and not held: on a laptop the first
    // few end by the signal, a rare one before the server was up, and the rest after.
    println!("{by_signal} by the signal, {before_up} before the server was up, {after_up} after");
}

#[test]
fn a_stop_answers_what_is_being_answered_and_a_lost_key_is_never_replaced() {
    let scratch = Scratch::new("stop");
    let arguments = log_arguments("file", &scratch);
    let server = Arc::new(Server::start(&scratch, &arguments));
    let (alice, bob, _) = team_of_two(&server);
    send(&server, &alice, &bob, "kept across the stop", "s1");

    // A receive that has long to wait is answered at the stop, with the empty answer it had, and the
    // server ends cleanly.
    let held = {
        let (server, credential) = (Arc::clone(&server), alice.credential.clone());
        let request = json!({"session_id": alice.session, "wait_seconds": LONGEST_WAIT});
        std::thread::spawn(move || {
            let started = Instant::now();
            let (status, envelope) = server.post(Some(&credential), "/v1/message/receive", &request);
            (status, envelope, started.elapsed())
        })
    };
    std::thread::sleep(Duration::from_millis(400));
    let pid = server.child.id().to_string();
    assert!(
        Command::new("kill")
            .arg("-TERM")
            .arg(&pid)
            .status()
            .unwrap()
            .success()
    );
    let (status, envelope, took) = held.join().unwrap();
    assert_eq!(
        (status, envelope["result"]["messages"].clone()),
        (200, json!([])),
        "{envelope}"
    );
    // Before its wait ran out: the stop answered it, and not the wait's end (work item 451).
    assert!(
        took < Duration::from_secs(LONGEST_WAIT),
        "answered after {took:?}, at the end of its wait: the stop did not answer it"
    );
    let mut server = Arc::try_unwrap(server)
        .ok()
        .expect("the only holder of the server");
    assert!(server.child.wait().unwrap().success());

    // The key is what opens the log. A directory that holds a log and no key is refused, not given a new
    // key that opens nothing.
    let key = scratch.path("data").join("record.key");
    let kept = std::fs::read(&key).unwrap();
    std::fs::remove_file(&key).unwrap();
    let refused = Server::try_start(&scratch, &arguments)
        .err()
        .expect("a start with no key");
    assert!(refused.contains("no record.key"), "{refused}");
    assert!(!key.exists());
    std::fs::write(&key, kept).unwrap();
    let server = Server::start(&scratch, &arguments);
    let pending = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(bodies(&pending), ["kept across the stop"]);
    server.stop();
}

#[test]
fn a_principals_bounds_are_told_as_a_limit_and_a_restart_forgets_only_its_failed_joins() {
    let scratch = Scratch::new("bounds");
    let arguments = log_arguments("file", &scratch);
    let server = Server::start(&scratch, &arguments);
    let (alice, _bob, secret) = team_of_two(&server);
    let limit = |error: &Value| {
        (
            error["code"].clone(),
            error["details"]["reason"].clone(),
            error["retryable"].clone(),
        )
    };
    // The teams one principal creates in an hour: the one it has, four more, and the sixth is refused as
    // the contract tells a limit, with the wait until the first leaves the hour.
    let more = json!({"team_name": "more", "human_label": "alice"});
    for _ in 1..5 {
        let (status, made) = server.post(Some(&alice.credential), "/v1/team/create", &more);
        assert_eq!(status, 200, "{made}");
    }
    let (status, error) = refused(&server, Some(&alice.credential), "/v1/team/create", &more);
    assert_eq!(
        (status, limit(&error)),
        (429, (json!("rate_limited"), json!("team_create"), json!(true))),
        "{error}"
    );
    let wait = error["retry_after_ms"].as_u64().unwrap();
    assert!((3_000_000..=3_600_000).contains(&wait), "{error}");
    // The joins one principal fails: five wrong secrets, and the sixth join is refused unheard although its
    // secret is the right one.
    let (carol, _) = join(&server, &secret, "carol");
    let wrong = format!(
        "{}.not-the-secret-of-the-team",
        secret.rsplit_once('.').unwrap().0
    );
    for _ in 0..5 {
        let (_, error) = refused(
            &server,
            Some(&carol),
            "/v1/team/join",
            &json!({"join_secret": wrong}),
        );
        assert_eq!(error["code"], json!("unauthorized"), "{error}");
    }
    let right = json!({"join_secret": secret});
    let (status, error) = refused(&server, Some(&carol), "/v1/team/join", &right);
    assert_eq!(
        (status, limit(&error)),
        (429, (json!("rate_limited"), json!("join_attempts"), json!(true))),
        "{error}"
    );
    let wait = error["retry_after_ms"].as_u64().unwrap();
    assert!((60_000..=900_000).contains(&wait), "{error}");
    // A caller with no credential is held by neither: it is a new principal each time.
    for _ in 0..6 {
        let (_, error) = refused(&server, None, "/v1/team/join", &json!({"join_secret": wrong}));
        assert_eq!(error["code"], json!("unauthorized"), "{error}");
    }

    // A kill and a start. The teams are in the log, so their count is what it was. The failed joins were
    // in the memory of the process that was killed, so the next join is heard.
    server.kill();
    let server = Server::start(&scratch, &arguments);
    let (status, error) = refused(&server, Some(&alice.credential), "/v1/team/create", &more);
    assert_eq!(
        (status, error["details"]["reason"].clone()),
        (429, json!("team_create"))
    );
    let (status, joined) = server.post(Some(&carol), "/v1/team/join", &right);
    assert_eq!(
        (status, joined["result"]["rejoined"].clone()),
        (200, json!(true)),
        "{joined}"
    );
    server.stop();
}

#[test]
fn one_directory_has_one_server() {
    let scratch = Scratch::new("one");
    let arguments = log_arguments("file", &scratch);
    let _first = Server::start(&scratch, &arguments);
    let second = Server::try_start(&scratch, &arguments)
        .err()
        .expect("a second server on one directory");
    assert!(second.contains("another server is running"), "{second}");
}

/// A reference as a backend that names its teams with UUIDs makes one.
const ELSEWHERE: &str = "0f0f0f0f-0f0f-4f0f-8f0f-0f0f0f0f0f0f";

/// Writes the join secret of a team that lives elsewhere to a file of the test's own, as a member's secret
/// file holds it, and returns the file and the secret. The secret is put together here, because the
/// repository's secret scan refuses a file that holds a whole one.
fn secret_file(scratch: &Scratch, team_ref: &str, random: &str) -> (PathBuf, String) {
    let secret = format!("brg1.{team_ref}.{random}");
    let file = scratch.path(&format!("{random}.join-secret"));
    std::fs::write(&file, format!("{secret}\n")).unwrap();
    (file, secret)
}

#[test]
fn a_team_that_lives_elsewhere_is_taken_in_and_joined_with_the_secret_it_has() {
    let scratch = Scratch::new("import");
    let arguments = log_arguments("file", &scratch);
    let (file, secret) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");

    // On a directory that holds nothing yet, the command takes the team in, says so and ends. It listens on
    // nothing, and the engine leaves its snapshot behind as it does at every stop.
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!("took in team \"ops\" ({ELSEWHERE})")),
        "{wrote}"
    );
    assert!(!wrote.contains("listening on"), "{wrote}");
    assert!(!wrote.contains("kept-from-the-other-backend"), "{wrote}");
    assert!(!scratch.path("address").exists());
    let snapshots = std::fs::read_dir(scratch.path("data").join("snapshots"))
        .unwrap()
        .count();
    assert_eq!(snapshots, 1);

    // A server on that directory has the team: a member joins with the secret it already has, and its
    // session is registered and listed as on a team that was created here.
    let server = Server::start(&scratch, &arguments);
    let (status, joined) = server.post(
        None,
        "/v1/team/join",
        &json!({"join_secret": secret, "human_label": "alice"}),
    );
    assert_eq!(status, 200, "{joined}");
    let joined = &joined["result"];
    assert_eq!(
        (
            text(joined, "team_ref").as_str(),
            text(joined, "team_name").as_str()
        ),
        (ELSEWHERE, "ops")
    );
    let credential = text(joined, "credential");
    let session = register(&server, &credential, ELSEWHERE, "alpha");
    let listed = server.ok(&credential, "/v1/session/list", &json!({"team_ref": ELSEWHERE}));
    assert_eq!(listed["team_name"], json!("ops"));
    let sessions = listed["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["session_id"], json!(session));

    // While the server runs on the directory nothing is taken in beside it: the command is refused in the
    // words a second server is, and the team it named is not there.
    let (other_file, other) = secret_file(
        &scratch,
        "1e1e1e1e-1e1e-4e1e-8e1e-1e1e1e1e1e1e",
        "never-taken-in-anywhere",
    );
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "other", &other_file);
    assert_eq!(status, Some(1), "{wrote}");
    assert!(wrote.contains("another server is running"), "{wrote}");
    assert!(!wrote.contains("took in team"), "{wrote}");
    assert!(!wrote.contains("never-taken-in-anywhere"), "{wrote}");
    let (status, envelope) = server.post(None, "/v1/team/join", &json!({"join_secret": other}));
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (403, "unauthorized")
    );
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(!said.contains("kept-from-the-other-backend"), "{said}");
    assert!(!said.contains("never-taken-in-anywhere"), "{said}");
    server.stop();

    // The same secret again, under whatever name: the team is already here, and it is left as it is.
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "renamed", &file);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!("team \"ops\" ({ELSEWHERE}) is already here")),
        "{wrote}"
    );
    assert!(!wrote.contains("took in team"), "{wrote}");
    assert!(!wrote.contains("kept-from-the-other-backend"), "{wrote}");

    let server = Server::start(&scratch, &arguments);
    let members = server.ok(&credential, "/v1/team/members", &json!({"team_ref": ELSEWHERE}));
    assert_eq!(members["team_name"], json!("ops"));
    assert_eq!(members["members"].as_array().unwrap().len(), 1);
    // The command that was refused while the server ran left nothing behind either.
    let (status, _) = server.post(None, "/v1/team/join", &json!({"join_secret": other}));
    assert_eq!(status, 403);
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(!said.contains("kept-from-the-other-backend"), "{said}");
    server.stop();
}

#[test]
fn a_team_is_not_taken_in_from_a_file_that_holds_no_join_secret_for_it() {
    let scratch = Scratch::new("import-refused");
    let arguments = log_arguments("file", &scratch);
    let refused = |file: &Path, why: &str| {
        let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", file);
        assert_eq!(status, Some(1), "{wrote}");
        assert!(wrote.contains(why), "{wrote}");
        assert!(!wrote.contains("took in team"), "{wrote}");
        wrote
    };

    // A file that is not there, and one that holds nothing but the end of a line.
    refused(&scratch.path("no-such-file"), "could not be read");
    let empty = scratch.path("empty");
    std::fs::write(&empty, " \n").unwrap();
    refused(&empty, "holds no join secret");
    // A text that is no join secret is refused, and no sentence repeats what the file held.
    let not_one = scratch.path("not-one");
    std::fs::write(&not_one, "what-the-file-held is no join secret\n").unwrap();
    let wrote = refused(
        &not_one,
        "the team was not taken in: invalid_input: join_secret is malformed",
    );
    assert!(!wrote.contains("what-the-file-held"), "{wrote}");

    // A team that is here under one secret is not taken in under another, and neither secret is repeated.
    let (file, secret) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    let (other_file, other) = secret_file(&scratch, ELSEWHERE, "another-secret-for-the-reference");
    let wrote = refused(
        &other_file,
        "conflict: a team of that reference is here under another join secret",
    );
    assert!(!wrote.contains("another-secret-for-the-reference"), "{wrote}");
    assert!(!wrote.contains("kept-from-the-other-backend"), "{wrote}");

    // The command serves nothing, so it is refused with what serving takes, before it touches a directory.
    let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
        .arg("--data")
        .arg(scratch.path("untouched"))
        .args([
            "--import-team",
            "ops",
            "--listen",
            "127.0.0.1:0",
            "--join-secret-file",
        ])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("does not go with --listen"));
    assert!(!scratch.path("untouched").exists());

    // After all of it the team opens to the secret it was taken in with, and to no other.
    let server = Server::start(&scratch, &arguments);
    let (status, _) = server.post(None, "/v1/team/join", &json!({"join_secret": other}));
    assert_eq!(status, 403);
    let (status, joined) = server.post(None, "/v1/team/join", &json!({"join_secret": secret}));
    assert_eq!(status, 200, "{joined}");
    assert_eq!(text(&joined["result"], "team_ref"), ELSEWHERE);
    server.stop();
}

/// A member as the roster shows it to `credential`: the one whose label is `human_label`.
fn member_labelled(server: &Server, credential: &str, team_ref: &str, human_label: &str) -> Value {
    let roster = server.ok(credential, "/v1/team/members", &json!({"team_ref": team_ref}));
    roster["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["human_label"] == json!(human_label))
        .unwrap_or_else(|| panic!("{human_label} is not on the roster: {roster}"))
        .clone()
}

/// Joins a team as a new principal and returns its credential and its principal.
fn join(server: &Server, secret: &str, human_label: &str) -> (String, String) {
    let (status, joined) = server.post(
        None,
        "/v1/team/join",
        &json!({"join_secret": secret, "human_label": human_label}),
    );
    assert_eq!(status, 200, "{joined}");
    (
        text(&joined["result"], "credential"),
        text(&joined["result"], "principal_ref"),
    )
}

/// The status and the `error` of a request that is refused.
fn refused(server: &Server, credential: Option<&str>, path: &str, body: &Value) -> (u16, Value) {
    let (status, envelope) = server.post(credential, path, body);
    assert_eq!(envelope["ok"], json!(false), "{path}: {envelope}");
    (status, envelope["error"].clone())
}

#[test]
fn the_owner_rotates_revokes_bans_and_transfers_and_all_of_it_survives_a_kill() {
    let scratch = Scratch::new("administration");
    let arguments = log_arguments("file", &scratch);
    let server = Server::start(&scratch, &arguments);
    let (alice, bob, first) = team_of_two(&server);
    let team = json!({"team_ref": alice.team_ref});
    let bob_ref = text(
        &member_labelled(&server, &alice.credential, &alice.team_ref, "bob"),
        "principal_ref",
    );
    let alice_ref = text(
        &member_labelled(&server, &alice.credential, &alice.team_ref, "alice"),
        "principal_ref",
    );

    // Only the owner is answered. A member that is not the owner reads what a stranger to a team that
    // does not exist reads, byte for byte, and a request with no credential is told that first.
    let uniform = refused(
        &server,
        Some(&bob.credential),
        "/v1/team/members",
        &json!({"team_ref": "no-such-team"}),
    );
    assert_eq!(uniform.0, 403);
    assert_eq!(text(&uniform.1, "code"), "unauthorized");
    for (path, body) in [
        ("/v1/team/rotate-secret", team.clone()),
        (
            "/v1/team/revoke-member",
            json!({"team_ref": alice.team_ref, "principal_ref": alice_ref}),
        ),
        (
            "/v1/team/revoke-member",
            json!({"team_ref": alice.team_ref, "joined_secret_version_lte": 1}),
        ),
        (
            "/v1/team/transfer",
            json!({"team_ref": alice.team_ref, "principal_ref": bob_ref}),
        ),
    ] {
        assert_eq!(
            refused(&server, Some(&bob.credential), path, &body),
            uniform,
            "{path}"
        );
        let mut nowhere = body.clone();
        nowhere["team_ref"] = json!("no-such-team");
        assert_eq!(
            refused(&server, Some(&alice.credential), path, &nowhere),
            uniform,
            "{path}"
        );
        let (status, error) = refused(&server, None, path, &body);
        assert_eq!(
            (status, text(&error, "code").as_str()),
            (401, "unauthenticated"),
            "{path}"
        );
    }

    // A rotation: the five members of the contract's result, a secret for the same team, version two.
    let rotated = server.ok(&alice.credential, "/v1/team/rotate-secret", &team);
    let second = text(&rotated, "join_secret");
    let mut members: Vec<&String> = rotated.as_object().unwrap().keys().collect();
    members.sort();
    assert_eq!(
        members,
        [
            "join_secret",
            "rotated_at",
            "secret_version",
            "team_name",
            "team_ref"
        ]
    );
    assert_eq!(
        (
            &rotated["team_ref"],
            &rotated["team_name"],
            &rotated["secret_version"]
        ),
        (&json!(alice.team_ref), &json!("ops"), &json!(2))
    );
    assert!(text(&rotated, "rotated_at").ends_with('Z'));
    assert!(second.starts_with(&format!("brg1.{}.", alice.team_ref)));
    assert_ne!(second, first);
    // The secret the team had no longer joins, and is refused as one it never had is.
    let never = format!("brg1.{}.{}", alice.team_ref, "0".repeat(32));
    let rejected = refused(&server, None, "/v1/team/join", &json!({"join_secret": never}));
    assert_eq!(
        (rejected.0, text(&rejected.1, "code").as_str()),
        (403, "unauthorized")
    );
    for credential in [None, Some(bob.credential.as_str())] {
        assert_eq!(
            refused(
                &server,
                credential,
                "/v1/team/join",
                &json!({"join_secret": first})
            ),
            rejected
        );
    }
    // No member was touched: both are on the roster, at the version they joined with, and a member that
    // joins with the new secret is of its version.
    let (carol, carol_ref) = join(&server, &second, "carol");
    register(&server, &carol, &alice.team_ref, "gamma");
    let version = |label: &str| {
        member_labelled(&server, &alice.credential, &alice.team_ref, label)["joined_secret_version"].clone()
    };
    assert_eq!(
        (version("alice"), version("bob"), version("carol")),
        (json!(1), json!(1), json!(2))
    );

    // The step after a rotation: everyone that joined with the old secret, except the owner.
    let swept = server.ok(
        &alice.credential,
        "/v1/team/revoke-member",
        &json!({"team_ref": alice.team_ref, "joined_secret_version_lte": 1}),
    );
    assert_eq!(
        swept,
        json!({"team_ref": alice.team_ref, "max_version": 1, "revoked": 1, "sessions_closed": 1})
    );
    let list = json!({"team_ref": alice.team_ref});
    assert_eq!(
        refused(&server, Some(&bob.credential), "/v1/session/list", &list),
        uniform
    );
    // He comes back through the new secret as the member he was.
    let back = server.ok(&bob.credential, "/v1/team/join", &json!({"join_secret": second}));
    assert_eq!(
        (&back["rejoined"], &back["principal_ref"]),
        (&json!(true), &json!(bob_ref))
    );
    assert_eq!(version("bob"), json!(2));

    // One member revoked, banned, and the ban lifted.
    let revoke = |ban: Option<bool>| {
        let mut body = json!({"team_ref": alice.team_ref, "principal_ref": carol_ref});
        if let Some(ban) = ban {
            body["ban"] = json!(ban);
        }
        server.ok(&alice.credential, "/v1/team/revoke-member", &body)
    };
    let answer = |status: &str, changed: bool, sessions_closed: u32| {
        json!({
            "team_ref": alice.team_ref, "principal_ref": carol_ref, "status": status,
            "changed": changed, "sessions_closed": sessions_closed,
        })
    };
    assert_eq!(revoke(None), answer("revoked", true, 1));
    assert_eq!(revoke(None), answer("revoked", false, 0));
    assert_eq!(refused(&server, Some(&carol), "/v1/session/list", &list), uniform);
    let rejoin = json!({"join_secret": second});
    assert_eq!(
        server.ok(&carol, "/v1/team/join", &rejoin)["rejoined"],
        json!(true)
    );
    assert_eq!(revoke(Some(true)), answer("banned", true, 0));
    // A banned principal's join is the rejected join: the bytes a wrong secret gets, with the right one.
    assert_eq!(refused(&server, Some(&carol), "/v1/team/join", &rejoin), rejected);
    assert_eq!(revoke(Some(false)), answer("revoked", true, 0));
    assert_eq!(
        server.ok(&carol, "/v1/team/join", &rejoin)["rejoined"],
        json!(true)
    );
    assert_eq!(revoke(Some(true)), answer("banned", true, 0));

    // What the owner may not ask is the request's fault, and names the member.
    for (path, body) in [
        (
            "/v1/team/revoke-member",
            json!({"team_ref": alice.team_ref, "principal_ref": alice_ref}),
        ),
        (
            "/v1/team/revoke-member",
            json!({"team_ref": alice.team_ref, "principal_ref": bob_ref, "joined_secret_version_lte": 1}),
        ),
        (
            "/v1/team/transfer",
            json!({"team_ref": alice.team_ref, "principal_ref": carol_ref}),
        ),
    ] {
        let (status, error) = refused(&server, Some(&alice.credential), path, &body);
        assert_eq!(
            (
                status,
                text(&error, "code").as_str(),
                text(&error["details"], "field").as_str()
            ),
            (400, "invalid_input", "principal_ref"),
            "{path}"
        );
    }

    // A transfer: bob owns the team, and alice is a member whose next administration request is refused.
    let to_bob = json!({"team_ref": alice.team_ref, "principal_ref": bob_ref});
    assert_eq!(
        server.ok(&alice.credential, "/v1/team/transfer", &to_bob),
        json!({"team_ref": alice.team_ref, "principal_ref": bob_ref, "transferred": true})
    );
    assert_eq!(
        refused(&server, Some(&alice.credential), "/v1/team/rotate-secret", &team),
        uniform
    );
    server.ok(&alice.credential, "/v1/session/list", &list);
    server.kill();

    // After a kill the records are all there: the owner, the secret, the versions and the ban.
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        refused(&server, Some(&alice.credential), "/v1/team/rotate-secret", &team),
        uniform
    );
    assert_eq!(refused(&server, Some(&carol), "/v1/team/join", &rejoin), rejected);
    assert_eq!(
        refused(&server, None, "/v1/team/join", &json!({"join_secret": first})),
        rejected
    );
    assert_eq!(
        (
            member_labelled(&server, &bob.credential, &alice.team_ref, "alice")["joined_secret_version"]
                .clone(),
            member_labelled(&server, &bob.credential, &alice.team_ref, "bob")["joined_secret_version"]
                .clone()
        ),
        (json!(1), json!(2))
    );
    let third = server.ok(&bob.credential, "/v1/team/rotate-secret", &team);
    assert_eq!(third["secret_version"], json!(3));
    // A stop writes a snapshot, and a start from it holds the same.
    server.stop();
    let server = Server::start(&scratch, &arguments);
    assert_eq!(refused(&server, Some(&carol), "/v1/team/join", &rejoin), rejected);
    assert_eq!(
        server.ok(&bob.credential, "/v1/team/rotate-secret", &team)["secret_version"],
        json!(4)
    );
    // Nothing the server wrote about itself holds a join secret.
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    for secret in [&first, &second, &text(&third, "join_secret")] {
        assert!(!said.contains(secret.rsplit('.').next().unwrap()), "{said}");
    }
    server.stop();
}

#[test]
fn a_receive_that_waits_is_refused_at_its_members_revocation() {
    let scratch = Scratch::new("waits-revoked");
    let server = Arc::new(Server::start(&scratch, &log_arguments("file", &scratch)));
    let (alice, bob, secret) = team_of_two(&server);
    let (carol, _) = join(&server, &secret, "carol");
    let carol_session = register(&server, &carol, &alice.team_ref, "gamma");
    let bob_ref = text(
        &member_labelled(&server, &alice.credential, &alice.team_ref, "bob"),
        "principal_ref",
    );
    // A receive with the longest wait, and how long it took from its own start: answered before that wait
    // ran out, it was answered by the revocation and not by the wait's end (work item 451).
    let waiting = |credential: &str, session: &str| {
        let (server, credential) = (Arc::clone(&server), credential.to_owned());
        let request = json!({"session_id": session, "wait_seconds": LONGEST_WAIT});
        std::thread::spawn(move || {
            let started = Instant::now();
            let (status, envelope) = server.post(Some(&credential), "/v1/message/receive", &request);
            (status, envelope, started.elapsed())
        })
    };

    // The owner revokes one member by its principal.
    let held = waiting(&bob.credential, &bob.session);
    std::thread::sleep(Duration::from_millis(400));
    server.ok(
        &alice.credential,
        "/v1/team/revoke-member",
        &json!({"team_ref": alice.team_ref, "principal_ref": bob_ref}),
    );
    let (status, envelope, took) = held.join().unwrap();
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (403, "unauthorized")
    );
    assert!(
        took < Duration::from_secs(LONGEST_WAIT),
        "answered after {took:?}, at the end of its wait: the revocation did not wake it"
    );

    // The owner revokes every member that joined with the first secret.
    let held = waiting(&carol, &carol_session);
    std::thread::sleep(Duration::from_millis(400));
    let swept = server.ok(
        &alice.credential,
        "/v1/team/revoke-member",
        &json!({"team_ref": alice.team_ref, "joined_secret_version_lte": 1}),
    );
    assert_eq!(swept["revoked"], json!(1));
    let (status, envelope, took) = held.join().unwrap();
    assert_eq!(
        (status, text(&envelope["error"], "code").as_str()),
        (403, "unauthorized")
    );
    assert!(
        took < Duration::from_secs(LONGEST_WAIT),
        "answered after {took:?}, at the end of its wait: the revocation did not wake it"
    );

    // The owner's own receive is not disturbed by either: it waits its time out and is answered empty.
    let request = json!({"session_id": alice.session, "wait_seconds": 1});
    let (status, envelope) = server.post(Some(&alice.credential), "/v1/message/receive", &request);
    assert_eq!((status, envelope["result"]["messages"].clone()), (200, json!([])));
}

/// Runs the command that names a team's owner on `scratch`'s data directory, and returns its status and
/// everything it wrote.
fn set_owner(
    scratch: &Scratch,
    log: &[String],
    team_ref: &str,
    principal_ref: &str,
) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
        .arg("--data")
        .arg(scratch.path("data"))
        .args(log)
        .args(["--set-owner", team_ref, "--principal", principal_ref])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let wrote = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), wrote)
}

#[test]
fn the_first_to_join_a_team_that_was_taken_in_owns_it_and_the_operator_can_name_another() {
    let scratch = Scratch::new("owner");
    let arguments = log_arguments("file", &scratch);
    let (file, secret) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    let team = json!({"team_ref": ELSEWHERE});

    // The first member to join over HTTP owns the team: she rotates its secret, which keeps the reference
    // the team came with, and the member that joins after her does not.
    let server = Server::start(&scratch, &arguments);
    let (alice, alice_ref) = join(&server, &secret, "alice");
    let rotated = server.ok(&alice, "/v1/team/rotate-secret", &team);
    let second = text(&rotated, "join_secret");
    assert_eq!(
        (&rotated["team_ref"], &rotated["secret_version"]),
        (&json!(ELSEWHERE), &json!(2))
    );
    assert!(second.starts_with(&format!("brg1.{ELSEWHERE}.")));
    let (bob, bob_ref) = join(&server, &second, "bob");
    let (carol, carol_ref) = join(&server, &second, "carol");
    server.ok(&carol, "/v1/team/leave", &team);
    let (status, error) = refused(&server, Some(&bob), "/v1/team/rotate-secret", &team);
    assert_eq!((status, text(&error, "code").as_str()), (403, "unauthorized"));

    // While the server runs on the directory no owner is named beside it.
    let (status, wrote) = set_owner(&scratch, &arguments, ELSEWHERE, &bob_ref);
    assert_eq!(status, Some(1), "{wrote}");
    assert!(wrote.contains("another server is running"), "{wrote}");
    assert_eq!(
        refused(&server, Some(&bob), "/v1/team/rotate-secret", &team).0,
        403
    );
    server.stop();

    // A team the server does not hold, a principal that never was a member of the team and one that
    // left it are refused in one line each, which repeats nothing that was typed.
    let not_named = |team_ref: &str, principal_ref: &str, why: &str| {
        let (status, wrote) = set_owner(&scratch, &arguments, team_ref, principal_ref);
        assert_eq!(status, Some(1), "{wrote}");
        let refusal: Vec<&str> = wrote
            .lines()
            .filter(|line| line.contains("the owner was not named"))
            .collect();
        assert_eq!(refusal.len(), 1, "{wrote}");
        assert!(refusal[0].ends_with(why), "{wrote}");
        assert!(!wrote.contains("owned by"), "{wrote}");
        assert!(
            !wrote.contains(team_ref) && !wrote.contains(principal_ref),
            "{wrote}"
        );
    };
    not_named(
        "typed-no-such-team",
        &bob_ref,
        "the owner was not named: not_found: the server holds no team of that reference",
    );
    let not_a_member =
        "the owner was not named: invalid_input: principal_ref must be an active member of this team";
    not_named(
        ELSEWHERE.to_uppercase().as_str(),
        &bob_ref,
        "the server holds no team of that reference",
    );
    for principal_ref in ["typed-no-such-principal", carol_ref.as_str()] {
        let (status, wrote) = set_owner(&scratch, &arguments, ELSEWHERE, principal_ref);
        assert_eq!(status, Some(1), "{wrote}");
        assert!(wrote.contains(not_a_member), "{wrote}");
        assert!(
            !wrote.contains(principal_ref) && !wrote.contains("owned by"),
            "{wrote}"
        );
    }
    // The member that already owns the team: the command says so and changes nothing.
    let (status, wrote) = set_owner(&scratch, &arguments, ELSEWHERE, &alice_ref);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!(
            "team \"ops\" ({ELSEWHERE}) is already owned by {alice_ref} (\"alice\"): nothing changed"
        )),
        "{wrote}"
    );
    // Another member: one line that names the team and its owner, and nothing is served.
    let (status, wrote) = set_owner(&scratch, &arguments, ELSEWHERE, &bob_ref);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!(
            "team \"ops\" ({ELSEWHERE}) is now owned by {bob_ref} (\"bob\")"
        )),
        "{wrote}"
    );
    assert!(!wrote.contains("listening on"), "{wrote}");
    // The command serves nothing, so it is refused with what serving takes, and with the other command.
    for others in [
        &["--listen", "127.0.0.1:0"][..],
        &["--import-team", "ops", "--join-secret-file", "f"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
            .arg("--data")
            .arg(scratch.path("untouched"))
            .args(["--set-owner", ELSEWHERE, "--principal", &alice_ref])
            .args(others)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{others:?}");
        assert!(!scratch.path("untouched").exists());
    }

    // The server that starts again serves the owner the operator named, and the owner before him is a
    // member like any other.
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        server.ok(&bob, "/v1/team/rotate-secret", &team)["secret_version"],
        json!(3)
    );
    let (status, error) = refused(&server, Some(&alice), "/v1/team/rotate-secret", &team);
    assert_eq!((status, text(&error, "code").as_str()), (403, "unauthorized"));
    assert_eq!(
        server.ok(&alice, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    server.stop();
}

/// Runs the command that takes a team back on `scratch`'s data directory, and returns its status and
/// everything it wrote.
fn take_back(scratch: &Scratch, log: &[String], team_ref: &str, secret_file: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
        .arg("--data")
        .arg(scratch.path("data"))
        .args(log)
        .args(["--take-back", team_ref, "--secret-file"])
        .arg(secret_file)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let wrote = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), wrote)
}

#[test]
fn the_operator_takes_back_a_team_whose_first_joiner_put_everyone_else_out() {
    use std::os::unix::fs::PermissionsExt;

    let scratch = Scratch::new("take-back");
    let arguments = log_arguments("file", &scratch);
    let (file, first) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    let team = json!({"team_ref": ELSEWHERE});

    // The secret leaked. Whoever had it joined first and so owns the team; the team's admin and a colleague
    // joined after. The owner rotates the secret and revokes everyone who joined with the old one: the
    // admin is out, holds no secret that joins, and nobody the operator could name is a member.
    let server = Server::start(&scratch, &arguments);
    let (mallory, _) = join(&server, &first, "mallory");
    let (alice, alice_ref) = join(&server, &first, "alice");
    let (bob, _) = join(&server, &first, "bob");
    register(&server, &alice, ELSEWHERE, "alpha");
    let second = text(
        &server.ok(&mallory, "/v1/team/rotate-secret", &team),
        "join_secret",
    );
    let swept = server.ok(
        &mallory,
        "/v1/team/revoke-member",
        &json!({"team_ref": ELSEWHERE, "joined_secret_version_lte": 1}),
    );
    assert_eq!(swept["revoked"], json!(2));
    let rejected = refused(
        &server,
        Some(&alice),
        "/v1/team/join",
        &json!({"join_secret": first}),
    );
    assert_eq!(rejected.0, 403);

    // While the server runs on the directory no team is taken back beside it, and nothing is left where
    // the secret was to go.
    let new_secret = scratch.path("ops.new-secret");
    let unfinished = scratch.path(".ops.new-secret.unfinished");
    let (status, wrote) = take_back(&scratch, &arguments, ELSEWHERE, &new_secret);
    assert_eq!(status, Some(1), "{wrote}");
    assert!(wrote.contains("another server is running"), "{wrote}");
    assert!(!new_secret.exists() && !unfinished.exists());
    server.stop();
    let (status, wrote) = set_owner(&scratch, &arguments, ELSEWHERE, &alice_ref);
    assert_eq!(status, Some(1), "{wrote}");

    // The place of the secret is checked before anything is changed: a path that is not absolute, a
    // directory that is not there and a file that is are refused in one line each, which does not repeat
    // the path. So is a team the server does not hold, and it leaves no file behind.
    let not_taken = |team_ref: &str, path: &Path, why: &str| {
        let (status, wrote) = take_back(&scratch, &arguments, team_ref, path);
        assert_eq!(status, Some(1), "{wrote}");
        let refusal: Vec<&str> = wrote
            .lines()
            .filter(|line| line.contains("the team was not taken back: "))
            .collect();
        assert_eq!(refusal.len(), 1, "{wrote}");
        assert!(refusal[0].ends_with(why), "{wrote}");
        assert!(!wrote.contains("took back team"), "{wrote}");
        assert!(!wrote.contains(&path.display().to_string()), "{wrote}");
        assert!(!unfinished.exists());
    };
    not_taken(
        ELSEWHERE,
        Path::new("typed/ops.new-secret"),
        "--secret-file takes an absolute path",
    );
    not_taken(
        ELSEWHERE,
        &scratch.path("no-such-directory/ops.new-secret"),
        "the directory of the file --secret-file names is not there",
    );
    not_taken(
        ELSEWHERE,
        &file,
        "the file --secret-file names is there already, and nothing is written over: name a file that is not \
         there",
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{first}\n"));
    not_taken(
        "typed-no-such-team",
        &new_secret,
        "not_found: the server holds no team of that reference",
    );
    assert!(!new_secret.exists());

    // The team is taken back: one line that names the team, how many memberships ended and the file, and
    // nothing of the secret. The file is its owner's alone and holds a join secret for the same team.
    let (status, wrote) = take_back(&scratch, &arguments, ELSEWHERE, &new_secret);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!(
            "took back team \"ops\" ({ELSEWHERE}): ended 1 membership, and its new join secret is in {new_secret:?}"
        )),
        "{wrote}"
    );
    assert!(!wrote.contains("listening on"), "{wrote}");
    assert_eq!(
        std::fs::metadata(&new_secret).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!unfinished.exists());
    let held = std::fs::read_to_string(&new_secret).unwrap();
    let third = held.strip_suffix('\n').expect("one line");
    let random = third
        .strip_prefix(&format!("brg1.{ELSEWHERE}."))
        .expect("a join secret for the same team");
    assert_eq!(random.len(), 32);
    assert!(random.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert!(third != first && third != second);
    assert!(!wrote.contains(random), "{wrote}");
    // Asked again with the same file it writes over nothing, and the team is as it was.
    not_taken(
        ELSEWHERE,
        &new_secret,
        "the file --secret-file names is there already, and nothing is written over: name a file that is not \
         there",
    );
    assert_eq!(std::fs::read_to_string(&new_secret).unwrap(), held);

    // The server that starts again holds a team with no member and no owner. Neither the secret that
    // leaked nor the one its owner rotated to joins, whoever presents it, and the owner it had is refused
    // as any stranger is.
    let server = Server::start(&scratch, &arguments);
    for old in [&first, &second] {
        for credential in [None, Some(mallory.as_str()), Some(alice.as_str())] {
            assert_eq!(
                refused(&server, credential, "/v1/team/join", &json!({"join_secret": old})),
                rejected
            );
        }
    }
    for (path, body) in [
        ("/v1/team/rotate-secret", team.clone()),
        ("/v1/team/members", team.clone()),
        (
            "/v1/team/transfer",
            json!({"team_ref": ELSEWHERE, "principal_ref": alice_ref}),
        ),
    ] {
        let (status, error) = refused(&server, Some(&mallory), path, &body);
        assert_eq!(
            (status, text(&error, "code").as_str()),
            (403, "unauthorized"),
            "{path}"
        );
    }
    // The admin joins with the secret from the file, as the member she was, and is the team's owner: she
    // is its one member, and she administers it.
    let back = server.ok(&alice, "/v1/team/join", &json!({"join_secret": third}));
    assert_eq!(
        (&back["rejoined"], &back["principal_ref"]),
        (&json!(true), &json!(alice_ref))
    );
    let members = server.ok(&alice, "/v1/team/members", &team);
    assert_eq!(members["members"].as_array().unwrap().len(), 1, "{members}");
    assert_eq!(members["members"][0]["joined_secret_version"], json!(3));
    // A member that joins after her is a member, and does not own the team.
    let back = server.ok(&bob, "/v1/team/join", &json!({"join_secret": third}));
    assert_eq!(back["rejoined"], json!(true));
    assert_eq!(
        refused(&server, Some(&bob), "/v1/team/rotate-secret", &team).0,
        403
    );
    assert_eq!(
        server.ok(&alice, "/v1/team/rotate-secret", &team)["secret_version"],
        json!(4)
    );
    // Nothing the server wrote about itself holds a join secret.
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    for secret in [&first, &second, third] {
        assert!(!said.contains(secret.rsplit('.').next().unwrap()), "{said}");
    }
    server.stop();
}

/// The newest snapshot of a data directory, as a file.
fn newest_snapshot(scratch: &Scratch) -> PathBuf {
    let mut files: Vec<PathBuf> = std::fs::read_dir(scratch.path("data").join("snapshots"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    files.pop().expect("a snapshot")
}

/// Everything under a directory: each path with its length and the time it was last written.
fn listing(dir: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(next) = left.pop() {
        for entry in std::fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let about = std::fs::symlink_metadata(&path).unwrap();
            let length = if about.is_dir() {
                left.push(path.clone());
                0
            } else {
                about.len()
            };
            found.push((path, length, about.modified().unwrap()));
        }
    }
    found.sort();
    found
}

/// One team as a snapshot holds it.
fn team_in(snapshot: &str, team_ref: &str) -> String {
    let state: Value = serde_json::from_str(snapshot.split_once('\n').unwrap().1).unwrap();
    assert!(state["teams"][team_ref].is_object(), "no team {team_ref}");
    state["teams"][team_ref].to_string()
}

/// A reference that a stranger took in is freed by the server's operator (work item 332, ADR 0011). A
/// team's reference is in its committed team file, so on a server that asks for no creation token anyone
/// takes it in with a join secret of their own, and the team whose reference it is is refused. The
/// operator removes the stranger's team between a stop and a start: one line says what was removed, the
/// reference is free, and the team's own take-in is answered as on a server that never held it. What a
/// start reads from the snapshot the command wrote, and what it reads from the log's entry, is the same.
fn the_operator_frees_a_reference_that_a_stranger_took_in(log: &str) {
    let scratch = Scratch::new(&format!("remove-team-{log}"));
    let arguments = log_arguments(log, &scratch);
    let data = scratch.path("data");
    let team = json!({"team_ref": ELSEWHERE});
    let server = Server::start(&scratch, &arguments);

    // A team of the server's own, which none of this is about: two members with a session each, and a
    // message that waits.
    let (alice, bob, others_secret) = team_of_two(&server);
    let waiting = send(&server, &alice, &bob, "waits in the other team", "k1");

    // A stranger takes the reference in with a join secret of their own invention, and owns the team. A
    // second of theirs joins, the two write to each other, and the stranger opens the team's move.
    let invented = format!("brg1.{ELSEWHERE}.invented-by-a-stranger");
    let (status, taken) = server.post(
        None,
        "/v1/team/take-in",
        &json!({"join_secret": invented, "team_name": "ops", "human_label": "mallory"}),
    );
    assert_eq!(status, 200, "{taken}");
    assert_eq!(
        (&taken["result"]["taken_in"], &taken["result"]["owner"]),
        (&json!(true), &json!(true))
    );
    let (mallory, mallory_ref) = (
        text(&taken["result"], "credential"),
        text(&taken["result"], "principal_ref"),
    );
    let (trent, _) = join(&server, &invented, "trent");
    let mu = Member {
        credential: mallory.clone(),
        team_ref: ELSEWHERE.to_owned(),
        session: register(&server, &mallory, ELSEWHERE, "mu"),
    };
    let tau = Member {
        credential: trent.clone(),
        team_ref: ELSEWHERE.to_owned(),
        session: register(&server, &trent, ELSEWHERE, "tau"),
    };
    send(&server, &mu, &tau, "a-body-only-the-removed-team-held", "k1");
    let strangers_ticket = text(&server.ok(&mallory, "/v1/team/open-move", &team), "ticket");

    // The team whose reference it is comes with the secret its members hold, and finds the reference
    // taken.
    let real = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let take_in = json!({"join_secret": real, "team_name": "ops", "human_label": "alice"});
    let (status, error) = refused(&server, None, "/v1/team/take-in", &take_in);
    assert_eq!(
        (status, text(&error, "code"), text(&error["details"], "reason")),
        (409, "conflict".to_owned(), "other_join_secret".to_owned())
    );

    // While the server runs on the directory no team is removed beside it.
    let (status, wrote) = remove_team(&data, &arguments, ELSEWHERE);
    assert_eq!(status, Some(1), "{wrote}");
    assert!(wrote.contains("another server is running"), "{wrote}");
    assert!(!wrote.contains("removed team"), "{wrote}");
    assert_eq!(
        server.ok(&mallory, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    server.stop();

    // A team the server does not hold is refused in one line, which repeats nothing that was typed. A
    // reference is compared as it was given, byte for byte: another case, a space before it or after it
    // and the end of a line after it are each another reference, which names no team.
    for no_such in [
        "typed-no-such-team",
        ELSEWHERE.to_uppercase().as_str(),
        format!(" {ELSEWHERE}").as_str(),
        format!("{ELSEWHERE} ").as_str(),
        format!("{ELSEWHERE}\n").as_str(),
    ] {
        let (status, wrote) = remove_team(&data, &arguments, no_such);
        assert_eq!(status, Some(1), "{wrote}");
        let refusal: Vec<&str> = wrote
            .lines()
            .filter(|line| line.contains("the team was not removed"))
            .collect();
        assert_eq!(refusal.len(), 1, "{wrote}");
        assert!(
            refusal[0]
                .ends_with("the team was not removed: not_found: the server holds no team of that reference"),
            "{wrote}"
        );
        assert!(
            !wrote.contains("removed team") && !wrote.contains(no_such),
            "{wrote}"
        );
    }
    // The command serves nothing and is one command: with what serving takes, and with any other of the
    // operator's commands, it is refused before it touches a directory.
    for others in [
        &["--listen", "127.0.0.1:0"][..],
        &["--gateway-config", "gateways.json"][..],
        &["--import-team", "ops", "--join-secret-file", "f"][..],
        &["--set-owner", ELSEWHERE, "--principal", "a-principal"][..],
        &["--take-back", ELSEWHERE, "--secret-file", "/f"][..],
        &["--open-move", ELSEWHERE, "--ticket-file", "/f"][..],
        &["--close-move", ELSEWHERE][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
            .arg("--data")
            .arg(scratch.path("untouched"))
            .args(["--remove-team", ELSEWHERE])
            .args(others)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{others:?}");
        assert!(!scratch.path("untouched").exists());
    }
    // The option is given once. Given twice it is a usage error, whichever references the two name:
    // neither team is removed, nothing is said of either, and nothing in the directory is touched.
    let held = listing(&data);
    for [first, second] in [
        [ELSEWHERE, alice.team_ref.as_str()],
        [alice.team_ref.as_str(), ELSEWHERE],
        [ELSEWHERE, ELSEWHERE],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
            .arg("--data")
            .arg(&data)
            .args(&arguments)
            .args(["--remove-team", first, "--remove-team", second])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let wrote = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{wrote}");
        assert!(
            wrote.starts_with("brigade-server: --remove-team is given once: one run removes one team\n"),
            "{wrote}"
        );
        // The usage follows the refusal. No line says that a team was removed, and neither reference
        // is repeated.
        assert!(
            !wrote.contains("removed team \"") && !wrote.contains(first) && !wrote.contains(second),
            "{wrote}"
        );
    }
    assert_eq!(listing(&data), held);
    // A directory that is no server's is refused before anything is made in it, in one line that names
    // the path and does not blame the reference. A path that was typed wrongly is not there afterwards,
    // and a directory that holds something else is as it was.
    let mistyped = scratch.path("data-mistyped");
    let not_a_servers = scratch.path("not-a-servers");
    std::fs::create_dir(&not_a_servers).unwrap();
    std::fs::write(not_a_servers.join("notes"), "kept as it is").unwrap();
    let kept = listing(&not_a_servers);
    for no_servers in [&mistyped, &not_a_servers] {
        let (status, wrote) = remove_team(no_servers, &arguments, ELSEWHERE);
        assert_eq!(status, Some(1), "{wrote}");
        let refusal = format!(
            "brigade-server: the team was not removed: {} is not a server's data directory: it holds no \
             record.key, which a server makes on its first start",
            no_servers.display()
        );
        assert_eq!(wrote.lines().count(), 1, "{wrote}");
        assert!(wrote.trim_end().ends_with(&refusal), "{wrote}");
        assert!(
            !wrote.contains("not_found") && !wrote.contains("removed team"),
            "{wrote}"
        );
    }
    assert!(!mistyped.exists());
    assert_eq!(listing(&not_a_servers), kept);

    // The team is removed: one line that says what was removed, the team's name, how many members its
    // roster showed and who owned it, by the reference and the label the roster showed. Nothing is
    // served, and nothing of a secret is in the line.
    let before = snapshots(&scratch);
    let (status, wrote) = remove_team(&data, &arguments, ELSEWHERE);
    assert_eq!(status, Some(0), "{wrote}");
    let line = format!(
        "brigade-server: removed team \"ops\" ({ELSEWHERE}) with its 2 members: it was owned by \
         {mallory_ref} (\"mallory\"), and its reference is free"
    );
    assert!(wrote.lines().any(|said| said.ends_with(&line)), "{wrote}");
    assert!(!wrote.contains("listening on"), "{wrote}");
    assert!(!wrote.contains("invented-by-a-stranger"), "{wrote}");
    // Asked again, it finds no team of that reference, and changes nothing.
    let (status, wrote) = remove_team(&data, &arguments, ELSEWHERE);
    assert_eq!(status, Some(1), "{wrote}");
    assert!(
        wrote.contains("not_found: the server holds no team of that reference"),
        "{wrote}"
    );

    // The snapshot the command wrote holds nothing of the team: not its reference, a session, a message
    // or a label. It names no format of its own, so a server before 0.9.0 reads it. The other team is in
    // it as it was in the snapshot before. That earlier snapshot is still kept, and what it holds of the
    // removed team stays there, as the log's earlier entries do, until the server lets them go.
    let written = snapshots(&scratch);
    assert_eq!(written.len(), before.len() + 1);
    let (earlier, newest) = (before.last().unwrap(), written.last().unwrap());
    assert_eq!((format_of(earlier), format_of(newest)), (3, 3));
    for held in [
        ELSEWHERE,
        mu.session.as_str(),
        tau.session.as_str(),
        "a-body-only-the-removed-team-held",
        "\"mallory\"",
        "\"trent\"",
    ] {
        assert!(earlier.contains(held), "the earlier snapshot never held {held}");
        assert!(!newest.contains(held), "the newest snapshot holds {held}");
    }
    assert_eq!(
        team_in(newest, &alice.team_ref),
        team_in(earlier, &alice.team_ref)
    );

    // What a member of the removed team is answered from then on. The server still knows its credential;
    // its principal is a member of nothing, and is told what any caller is told about a team that does
    // not exist, for the team and for the session it had there. The team's secret joins nothing.
    let gone = |server: &Server| {
        for (path, body) in [
            ("/v1/team/members", team.clone()),
            (
                "/v1/session/heartbeat",
                json!({"session_id": mu.session, "heartbeat": {"activity": "idle"}}),
            ),
            ("/v1/message/receive", json!({"session_id": mu.session})),
        ] {
            let (status, error) = refused(server, Some(&mallory), path, &body);
            assert_eq!(
                (
                    status,
                    text(&error, "code").as_str(),
                    text(&error, "message").as_str()
                ),
                (403, "unauthorized", "not an active member of this team"),
                "{path}"
            );
        }
        let (status, error) = refused(
            server,
            Some(&trent),
            "/v1/team/join",
            &json!({"join_secret": invented}),
        );
        assert_eq!(
            (status, text(&error, "message").as_str()),
            (403, "join secret rejected")
        );
    };
    // A start from the snapshot the command wrote: nothing is read from the log.
    let server = Server::start(&scratch, &arguments);
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(!said.contains("after the newest snapshot"), "{said}");
    gone(&server);
    server.stop();
    // A start that reads the removal from the log. The snapshot the command wrote is taken away, as one
    // that was never written, so the start reads the snapshot before it and the one entry after: the
    // record of the removal. It reaches the same state.
    std::fs::remove_file(newest_snapshot(&scratch)).unwrap();
    let server = Server::start(&scratch, &arguments);
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(
        said.contains("read 1 records after the newest snapshot"),
        "{said}"
    );
    gone(&server);

    // The reference is free: the team whose reference it is is taken in as on a server that never held
    // it. The caller owns it and is its one member, no session is in it, and no move is open.
    let (status, taken) = server.post(None, "/v1/team/take-in", &take_in);
    assert_eq!(status, 200, "{taken}");
    let taken = &taken["result"];
    let mut members: Vec<&String> = taken.as_object().unwrap().keys().collect();
    members.sort();
    assert_eq!(
        members,
        [
            "credential",
            "owner",
            "principal_ref",
            "taken_in",
            "team_name",
            "team_ref"
        ]
    );
    assert_eq!(
        (
            &taken["team_ref"],
            &taken["team_name"],
            &taken["taken_in"],
            &taken["owner"]
        ),
        (&json!(ELSEWHERE), &json!("ops"), &json!(true), &json!(true))
    );
    let (admin, admin_ref) = (text(taken, "credential"), text(taken, "principal_ref"));
    assert_ne!(admin_ref, mallory_ref);
    let roster = server.ok(&admin, "/v1/team/members", &team);
    assert_eq!(roster["members"].as_array().unwrap().len(), 1, "{roster}");
    assert_eq!(roster["members"][0]["principal_ref"], json!(admin_ref));
    let listed = server.ok(
        &admin,
        "/v1/session/list",
        &json!({"team_ref": ELSEWHERE, "include_offline": true}),
    );
    assert_eq!(listed["sessions"].as_array().unwrap().len(), 0, "{listed}");
    assert_eq!(
        server.ok(&admin, "/v1/team/open-move", &team)["replaced"],
        json!(false)
    );
    // The stranger's credential is refused, and its secret is the other secret now. The ticket of the
    // move it had opened admits nobody.
    gone(&server);
    let (status, error) = refused(
        &server,
        Some(&mallory),
        "/v1/team/take-in",
        &json!({"join_secret": invented, "team_name": "ops"}),
    );
    assert_eq!(
        (status, text(&error["details"], "reason").as_str()),
        (409, "other_join_secret")
    );
    let (status, _) = refused(
        &server,
        None,
        "/v1/team/join",
        &json!({"join_secret": strangers_ticket}),
    );
    assert_eq!(status, 403);

    // The other team is untouched: what waited for its member waits, under the id it had, its roster is
    // its two members, its sessions are there, and its secret joins.
    let after = server.ok(
        &bob.credential,
        "/v1/message/receive",
        &json!({"session_id": bob.session}),
    );
    assert_eq!(bodies(&after), ["waits in the other team"]);
    assert_eq!(after["messages"][0]["message_id"], waiting["message_id"]);
    let others = json!({"team_ref": alice.team_ref});
    assert_eq!(
        server.ok(&alice.credential, "/v1/team/members", &others)["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        server.ok(&alice.credential, "/v1/session/list", &others)["sessions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let (status, _) = server.post(None, "/v1/team/join", &json!({"join_secret": others_secret}));
    assert_eq!(status, 200);

    // A kill, as a power cut is: the team that was taken in is there, owned by the caller that took it
    // in, and the stranger is as far from it as before.
    let mut said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    server.kill();
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        server.ok(&admin, "/v1/team/open-move", &team)["replaced"],
        json!(true)
    );
    gone(&server);
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    server.stop();
    // Nothing the server wrote about itself holds a join secret or a ticket.
    assert!(
        said.contains(&format!(
            "member {admin_ref} took in team ops ({ELSEWHERE}) with the join secret it has on another \
             backend, and owns it"
        )),
        "{said}"
    );
    for secret in [&invented, &real, &strangers_ticket] {
        assert!(!said.contains(secret.rsplit('.').next().unwrap()), "{said}");
    }
}

#[test]
fn the_operator_frees_a_reference_that_a_stranger_took_in_on_the_file_log() {
    the_operator_frees_a_reference_that_a_stranger_took_in("file");
}

#[cfg(feature = "cavalry")]
#[test]
fn the_operator_frees_a_reference_that_a_stranger_took_in_on_the_cavalry_feed() {
    the_operator_frees_a_reference_that_a_stranger_took_in("cavalry");
}

/// A reference that was freed is free for anyone on a server that asks for no creation token, the
/// stranger it was taken from included. Two things keep it for its team before the server serves again:
/// the operator's own take-in of the team, with the secret file its admin sent, and a creation token.
#[test]
fn a_freed_reference_is_kept_for_its_team_by_the_operators_take_in_or_by_a_creation_token() {
    let scratch = Scratch::new("remove-team-then");
    let mut arguments = log_arguments("file", &scratch);
    let data = scratch.path("data");
    let invented = format!("brg1.{ELSEWHERE}.invented-by-a-stranger");
    let (file, real) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");
    let strangers = json!({"join_secret": invented, "team_name": "ops"});
    let admins = json!({"join_secret": real, "team_name": "ops", "human_label": "alice"});
    let removed = |line: &str| {
        let (status, wrote) = remove_team(&data, &arguments, ELSEWHERE);
        assert_eq!(status, Some(0), "{wrote}");
        let said = format!("brigade-server: removed team \"ops\" ({ELSEWHERE}) {line}");
        assert!(wrote.lines().any(|wrote| wrote.ends_with(&said)), "{wrote}");
    };

    // The stranger takes the reference in, with no label, and records that the team went to a server of
    // their own: the snapshot of that state names the format a record of a move has.
    let server = Server::start(&scratch, &arguments);
    let (status, taken) = server.post(None, "/v1/team/take-in", &strangers);
    assert_eq!(status, 200, "{taken}");
    let (mallory, mallory_ref) = (
        text(&taken["result"], "credential"),
        text(&taken["result"], "principal_ref"),
    );
    let ticket = format!("brg1.{ELSEWHERE}.the-secret-part-of-the-ticket");
    let went = json!({
        "team_ref": ELSEWHERE, "adapter": "rest", "url": "https://strangers.example", "ticket": ticket,
    });
    server.ok(&mallory, "/v1/team/move", &went);
    server.stop();
    assert_eq!(format_of(snapshots(&scratch).last().unwrap()), 4);
    // The line says that the record of where it went was removed with the team, and names an owner that
    // has no label by its reference alone. With the record gone, the snapshot is of the earlier format
    // again and holds nothing of the ticket.
    removed(&format!(
        "with its 1 member and the record of where it went: it was owned by {mallory_ref}, and its reference \
         is free"
    ));
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert_eq!(format_of(newest), 3);
    assert!(!newest.contains("the-secret-part-of-the-ticket") && !newest.contains("strangers.example"));

    // On a server that asks for no creation token the reference is free for anyone: the stranger takes
    // it in again, as a caller the server knows this time.
    let server = Server::start(&scratch, &arguments);
    let (status, again) = server.post(Some(&mallory), "/v1/team/take-in", &strangers);
    assert_eq!(status, 200, "{again}");
    assert_eq!(
        (&again["result"]["taken_in"], &again["result"]["owner"]),
        (&json!(true), &json!(true))
    );
    server.stop();

    // The operator removes the team again and, before the server serves, takes the team in with the
    // secret file its admin sent. A team that the operator took in has no member and no owner, and is
    // removed as any other.
    removed(&format!(
        "with its 1 member: it was owned by {mallory_ref}, and its reference is free"
    ));
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    removed("with no member: it had no owner, and its reference is free");
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    // The reference is the team's own when the server starts: the stranger's take-in is the one that is
    // refused, and the admin's joins the team it finds and owns it, as the first to join a team the
    // operator took in does.
    let server = Server::start(&scratch, &arguments);
    let (status, error) = refused(&server, Some(&mallory), "/v1/team/take-in", &strangers);
    assert_eq!(
        (status, text(&error["details"], "reason").as_str()),
        (409, "other_join_secret")
    );
    let (status, taken) = server.post(None, "/v1/team/take-in", &admins);
    assert_eq!(status, 200, "{taken}");
    assert_eq!(
        (&taken["result"]["taken_in"], &taken["result"]["owner"]),
        (&json!(false), &json!(true))
    );
    let admin_ref = text(&taken["result"], "principal_ref");
    server.stop();

    // Or the server asks for a creation token from this start on. The reference is free, and the
    // stranger takes nothing in without the token: its request is refused in a creation's words. The
    // admin, who was given the token's file, takes the team in and owns it.
    removed(&format!(
        "with its 1 member: it was owned by {admin_ref} (\"alice\"), and its reference is free"
    ));
    let token_file = scratch.path("create-token");
    std::fs::write(&token_file, "let-me-make-a-team\n").unwrap();
    arguments.extend(["--create-token-file".to_owned(), token_file.display().to_string()]);
    let server = Server::start(&scratch, &arguments);
    let authority = server.url.strip_prefix("http://").unwrap().to_owned();
    let take_in = |credential: Option<&str>, body: &Value, headers: &[(&str, &str)]| {
        let mut stream = TcpStream::connect(&authority).unwrap();
        stream
            .write_all(&request(
                &authority,
                credential,
                "/v1/team/take-in",
                &body.to_string(),
                headers,
            ))
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        parse(&response)
    };
    for credential in [None, Some(mallory.as_str())] {
        let (status, envelope) = take_in(credential, &strangers, &[]);
        assert_eq!(
            (status, text(&envelope["error"], "message").as_str()),
            (403, "this server does not let this caller create a team"),
            "{envelope}"
        );
    }
    let (status, envelope) = take_in(None, &admins, &[("Brigade-Create-Token", "let-me-make-a-team")]);
    assert_eq!(status, 200, "{envelope}");
    assert_eq!(
        (&envelope["result"]["taken_in"], &envelope["result"]["owner"]),
        (&json!(true), &json!(true))
    );
    server.stop();
}

/// Runs the command that opens a team's move on `scratch`'s data directory, and returns its status and
/// everything it wrote.
fn open_move(
    scratch: &Scratch,
    log: &[String],
    team_ref: &str,
    ticket_file: &Path,
    days: Option<&str>,
) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_brigade-server"));
    command
        .arg("--data")
        .arg(scratch.path("data"))
        .args(log)
        .args(["--open-move", team_ref, "--ticket-file"])
        .arg(ticket_file);
    if let Some(days) = days {
        command.args(["--ticket-days", days]);
    }
    let output = command.stdin(Stdio::null()).output().unwrap();
    let wrote = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), wrote)
}

/// Runs the command that closes a team's move on `scratch`'s data directory, and returns its status and
/// everything it wrote.
fn close_move(scratch: &Scratch, log: &[String], team_ref: &str) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
        .arg("--data")
        .arg(scratch.path("data"))
        .args(log)
        .args(["--close-move", team_ref])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let wrote = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), wrote)
}

/// The ticket a file holds, and its random half: one line, a join secret of `team_ref` minted as the
/// server mints one, in a file of its owner's alone.
fn ticket_in(file: &Path, team_ref: &str) -> (String, String) {
    use std::os::unix::fs::PermissionsExt;

    assert_eq!(
        std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let held = std::fs::read_to_string(file).unwrap();
    let ticket = held.strip_suffix('\n').expect("one line");
    let random = ticket
        .strip_prefix(&format!("brg1.{team_ref}."))
        .expect("a ticket for the same team");
    assert_eq!(random.len(), 32);
    assert!(random.bytes().all(|byte| byte.is_ascii_hexdigit()));
    (ticket.to_owned(), random.to_owned())
}

#[test]
fn a_team_that_moves_is_joined_with_its_ticket_until_the_move_is_replaced_or_closed() {
    let scratch = Scratch::new("move");
    let arguments = log_arguments("file", &scratch);
    let (file, secret) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");
    let team = json!({"team_ref": ELSEWHERE});
    let first_file = scratch.path("ops.move-ticket");
    let unfinished = scratch.path(".ops.move-ticket.unfinished");

    // The place of the ticket is checked before anything is changed: a path that is not absolute, a
    // directory that is not there and a file that is are refused in one line each, which does not repeat
    // the path. So is a team the server does not hold, and it leaves no file behind.
    let not_opened = |team_ref: &str, path: &Path, why: &str| {
        let (status, wrote) = open_move(&scratch, &arguments, team_ref, path, None);
        assert_eq!(status, Some(1), "{wrote}");
        let refusal: Vec<&str> = wrote
            .lines()
            .filter(|line| line.contains("the move was not opened: "))
            .collect();
        assert_eq!(refusal.len(), 1, "{wrote}");
        assert!(refusal[0].ends_with(why), "{wrote}");
        assert!(!wrote.contains("opened the move of"), "{wrote}");
        assert!(!wrote.contains(&path.display().to_string()), "{wrote}");
        assert!(!unfinished.exists());
    };
    not_opened(
        ELSEWHERE,
        Path::new("typed/ops.move-ticket"),
        "--ticket-file takes an absolute path",
    );
    not_opened(
        ELSEWHERE,
        &scratch.path("no-such-directory/ops.move-ticket"),
        "the directory of the file --ticket-file names is not there",
    );
    not_opened(
        ELSEWHERE,
        &file,
        "the file --ticket-file names is there already, and nothing is written over: name a file that is not \
         there",
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("{secret}\n"));
    not_opened(
        "typed-no-such-team",
        &first_file,
        "not_found: the server holds no team of that reference",
    );
    assert!(!first_file.exists());
    // A number of days no ticket is given is refused by the command line, before a directory is touched.
    for days in ["0", "366"] {
        let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
            .arg("--data")
            .arg(scratch.path("untouched"))
            .args(["--open-move", ELSEWHERE, "--ticket-days", days, "--ticket-file"])
            .arg(&first_file)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{days}");
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("--ticket-days takes a number of days from 1 to 365")
        );
        assert!(!scratch.path("untouched").exists() && !first_file.exists());
    }

    // The move is opened: one line that names the team, the file and when the ticket ends, in UTC and to
    // the second, and nothing of the ticket. The file is its owner's alone and holds a join secret for
    // the same team that is not the team's own. Nothing is served.
    let (status, wrote) = open_move(&scratch, &arguments, ELSEWHERE, &first_file, None);
    assert_eq!(status, Some(0), "{wrote}");
    let said = format!(
        "opened the move of team \"ops\" ({ELSEWHERE}): its ticket is in {first_file:?} and admits until "
    );
    let line = wrote
        .lines()
        .find(|line| line.contains(&said))
        .unwrap_or_else(|| panic!("{wrote}"));
    let ends_at = line.rsplit(' ').next().unwrap();
    assert_eq!(ends_at.len(), "2026-12-14T03:12:45Z".len(), "{line}");
    assert!(ends_at.ends_with('Z') && ends_at.as_bytes()[10] == b'T', "{line}");
    assert!(!wrote.contains("admits nobody"), "{wrote}");
    assert!(!wrote.contains("listening on"), "{wrote}");
    assert!(!unfinished.exists());
    let (first, first_random) = ticket_in(&first_file, ELSEWHERE);
    assert!(first != secret);
    assert!(!wrote.contains(&first_random), "{wrote}");
    // The command's own stop left a snapshot of the new format, with the ticket's hash and never the
    // ticket: it is what the server that starts next reads the move from.
    let newest = std::fs::read_dir(scratch.path("data").join("snapshots"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .max()
        .unwrap();
    let snapshot = std::fs::read_to_string(newest).unwrap();
    assert!(snapshot.starts_with(r#"{"format":3,"#), "{snapshot}");
    assert!(snapshot.contains(r#""move_ticket":{"hash":""#), "{snapshot}");
    assert!(!snapshot.contains(&first_random), "{snapshot}");

    // A member comes in with the ticket before anyone has joined with the secret. It is a member, and
    // the team still has no owner: the member the secret lets in next is the owner.
    let server = Server::start(&scratch, &arguments);
    let (bob, bob_ref) = join(&server, &first, "bob");
    let (status, error) = refused(&server, Some(&bob), "/v1/team/rotate-secret", &team);
    assert_eq!((status, text(&error, "code").as_str()), (403, "unauthorized"));
    let (alice, alice_ref) = join(&server, &secret, "alice");
    assert_eq!(
        server.ok(
            &alice,
            "/v1/team/transfer",
            &json!({"team_ref": ELSEWHERE, "principal_ref": alice_ref})
        )["transferred"],
        json!(true)
    );
    assert_eq!(
        member_labelled(&server, &alice, ELSEWHERE, "bob")["joined_secret_version"],
        json!(1)
    );
    // The server says who came in and how, and that the member the secret let in owns the team.
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    for line in [
        format!("member {bob_ref} joined team ops ({ELSEWHERE}) with its move ticket, labelled \"bob\""),
        format!("member {alice_ref} joined team ops ({ELSEWHERE}), labelled \"alice\""),
        format!("member {alice_ref} owns team ops ({ELSEWHERE}) from now on"),
    ] {
        assert!(said.contains(&line), "{line}: {said}");
    }
    assert!(!said.contains(&format!("member {bob_ref} owns")), "{said}");

    // While the server runs on the directory no move is opened or closed beside it, and nothing is left
    // where a ticket was to go.
    let second_file = scratch.path("ops.second-ticket");
    let (status, wrote) = open_move(&scratch, &arguments, ELSEWHERE, &second_file, Some("1"));
    assert_eq!(status, Some(1), "{wrote}");
    assert!(wrote.contains("another server is running"), "{wrote}");
    assert!(!second_file.exists() && !scratch.path(".ops.second-ticket.unfinished").exists());
    let (status, wrote) = close_move(&scratch, &arguments, ELSEWHERE);
    assert_eq!(status, Some(1), "{wrote}");
    assert!(wrote.contains("another server is running"), "{wrote}");

    // The move is in the log: a server that was killed and starts again still opens to the ticket.
    server.kill();
    let server = Server::start(&scratch, &arguments);
    let (carol, _) = join(&server, &first, "carol");
    let rejected = refused(
        &server,
        None,
        "/v1/team/join",
        &json!({"join_secret": format!("brg1.{ELSEWHERE}.never-a-ticket-of-any-move")}),
    );
    assert_eq!(rejected.0, 403);
    server.stop();

    // A second move takes the place of the first, and the line says what became of the first ticket.
    let (status, wrote) = open_move(&scratch, &arguments, ELSEWHERE, &second_file, Some("1"));
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!(
            "opened the move of team \"ops\" ({ELSEWHERE}): its ticket is in {second_file:?}"
        )),
        "{wrote}"
    );
    assert!(
        wrote.contains("Z, and the ticket of the move it had admits nobody from now on"),
        "{wrote}"
    );
    let (second, second_random) = ticket_in(&second_file, ELSEWHERE);
    assert!(second != first);
    // The file of the first ticket is not written over by asking again for it.
    not_opened(
        ELSEWHERE,
        &first_file,
        "the file --ticket-file names is there already, and nothing is written over: name a file that is not \
         there",
    );
    assert_eq!(
        std::fs::read_to_string(&first_file).unwrap(),
        format!("{first}\n")
    );
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        refused(&server, None, "/v1/team/join", &json!({"join_secret": first})),
        rejected
    );
    let (dave, _) = join(&server, &second, "dave");
    server.stop();

    // The operator closes the move: one line, and the ticket is a wrong secret from then on, whoever
    // presents it. Every member that came in with a ticket is still one. Closing again changes nothing.
    let (status, wrote) = close_move(&scratch, &arguments, ELSEWHERE);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!(
            "closed the move of team \"ops\" ({ELSEWHERE}): its ticket admits nobody from now on"
        )),
        "{wrote}"
    );
    assert!(!wrote.contains("listening on"), "{wrote}");
    let (status, wrote) = close_move(&scratch, &arguments, ELSEWHERE);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(
        wrote.contains(&format!(
            "team \"ops\" ({ELSEWHERE}) has no move: nothing changed"
        )),
        "{wrote}"
    );
    let (status, wrote) = close_move(&scratch, &arguments, "typed-no-such-team");
    assert_eq!(status, Some(1), "{wrote}");
    assert!(
        wrote.contains("the move was not closed: not_found: the server holds no team of that reference"),
        "{wrote}"
    );
    assert!(!wrote.contains("typed-no-such-team"), "{wrote}");
    let server = Server::start(&scratch, &arguments);
    for ticket in [&first, &second] {
        for credential in [None, Some(dave.as_str())] {
            assert_eq!(
                refused(
                    &server,
                    credential,
                    "/v1/team/join",
                    &json!({"join_secret": ticket})
                ),
                rejected
            );
        }
    }
    let roster = server.ok(&alice, "/v1/team/members", &team);
    assert_eq!(roster["members"].as_array().unwrap().len(), 4, "{roster}");
    server.ok(&carol, "/v1/team/members", &team);
    server.stop();

    // A rotation of the team's join secret closes a move that is open, and the server says so.
    let third_file = scratch.path("ops.third-ticket");
    let (status, wrote) = open_move(&scratch, &arguments, ELSEWHERE, &third_file, Some("365"));
    assert_eq!(status, Some(0), "{wrote}");
    assert!(!wrote.contains("admits nobody"), "{wrote}");
    let (third, third_random) = ticket_in(&third_file, ELSEWHERE);
    let server = Server::start(&scratch, &arguments);
    let (erin, _) = join(&server, &third, "erin");
    let rotated = server.ok(&alice, "/v1/team/rotate-secret", &team);
    assert_eq!(rotated["secret_version"], json!(2));
    assert_eq!(
        refused(
            &server,
            Some(&erin),
            "/v1/team/join",
            &json!({"join_secret": third})
        ),
        rejected
    );
    join(&server, &text(&rotated, "join_secret"), "frank");
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(
        said.contains(&format!(
            "the move of team ops ({ELSEWHERE}) is closed by the rotation of its join secret"
        )),
        "{said}"
    );
    // Nothing the server wrote about itself holds a ticket or a join secret.
    for random in [&first_random, &second_random, &third_random] {
        assert!(!said.contains(random.as_str()), "{said}");
    }
    assert!(!said.contains("kept-from-the-other-backend"), "{said}");
    server.stop();
    // The rotation closed it: there is nothing left for the operator to close.
    let (status, wrote) = close_move(&scratch, &arguments, ELSEWHERE);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(wrote.contains("has no move: nothing changed"), "{wrote}");
}

#[test]
fn a_gateway_that_joins_a_team_that_was_taken_in_first_does_not_own_it() {
    let scratch = Scratch::new("gateway-first");
    let mut arguments = log_arguments("file", &scratch);
    let (file, secret) = secret_file(&scratch, ELSEWHERE, "kept-from-the-other-backend");
    let (status, wrote) = import_team(&scratch.path("data"), &arguments, "ops", &file);
    assert_eq!(status, Some(0), "{wrote}");

    // A Slack gateway for the team. Every secret is an obvious fake, and its Slack is an address nothing
    // listens on: a gateway with nothing to carry asks Slack nothing.
    let put = |name: &str, held: &str| {
        let path = scratch.path(name);
        std::fs::write(&path, format!("{held}\n")).unwrap();
        path.display().to_string()
    };
    let config = json!({"slack": {
        "bot_token_file": put("slack-bot-token", "xoxb-FAKE-BOT-TOKEN-MUST-NOT-LEAK"),
        "signing_secret_file": put("slack-signing-secret", "fake-signing-secret-MUST-NOT-LEAK"),
        "api": "http://127.0.0.1:1/api",
        "teams": [{"join_secret_file": file.display().to_string()}],
    }});
    let gateways = scratch.path("gateways.json");
    std::fs::write(&gateways, config.to_string()).unwrap();
    arguments.extend(["--gateway-config".to_owned(), gateways.display().to_string()]);

    // The gateway takes its place before the server listens, so it is the team's first member. It joined
    // inside the server, and such a join never owns: the team still has no owner.
    let server = Server::start(&scratch, &arguments);
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(said.contains("the slack gateway joined team ops"), "{said}");
    let state: Value =
        serde_json::from_slice(&std::fs::read(scratch.path("data/gateway/state.json")).unwrap()).unwrap();
    let gateway = text(&state["memberships"][0], "credential");
    let team = json!({"team_ref": ELSEWHERE});
    let roster = server.ok(&gateway, "/v1/team/members", &team);
    assert_eq!(roster["members"].as_array().unwrap().len(), 1, "{roster}");
    let (status, error) = refused(&server, Some(&gateway), "/v1/team/rotate-secret", &team);
    assert_eq!((status, text(&error, "code").as_str()), (403, "unauthorized"));

    // The first member to join over HTTP is the second member of the team, and its owner.
    let (alice, alice_ref) = join(&server, &secret, "alice");
    assert_eq!(
        server.ok(&alice, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        server.ok(&alice, "/v1/team/rotate-secret", &team)["secret_version"],
        json!(2)
    );
    assert_eq!(
        server.ok(
            &alice,
            "/v1/team/transfer",
            &json!({"team_ref": ELSEWHERE, "principal_ref": alice_ref})
        )["transferred"],
        json!(true)
    );
    assert_eq!(
        refused(&server, Some(&gateway), "/v1/team/rotate-secret", &team).0,
        403
    );
    server.stop();
}

#[test]
fn the_listener_refuses_plain_http_off_loopback_before_it_touches_the_directory() {
    let scratch = Scratch::new("listen");
    let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
        .arg("--data")
        .arg(scratch.path("data"))
        .args(["--listen", "0.0.0.0:0"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("loopback"));
    assert!(!scratch.path("data").exists());
}

/// A certificate for `localhost` and its key, made by the `openssl` command; `None` where there is none.
fn self_signed(scratch: &Scratch) -> Option<(PathBuf, PathBuf)> {
    let (certificate, key) = (scratch.path("certificate.pem"), scratch.path("key.pem"));
    let made = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "2",
            "-subj",
            "/CN=localhost",
        ])
        .args(["-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1"])
        .args(["-addext", "basicConstraints=critical,CA:FALSE"])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&certificate)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    made.success().then_some((certificate, key))
}

/// One `POST` over TLS to a server named `localhost`, trusting `certificate` alone.
fn post_over_tls(url: &str, certificate: &Path, path: &str, body: &str) -> (u16, Value) {
    post_over_tls_as(url, certificate, "localhost", path, body)
}

/// One `POST` over TLS, trusting `certificate` alone, to a server that certificate calls `name`.
fn post_over_tls_as(
    url: &str,
    certificate: &Path,
    name: &'static str,
    path: &str,
    body: &str,
) -> (u16, Value) {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, ServerName};

    let authority = url.strip_prefix("https://").expect("an HTTPS server");
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_file(certificate).unwrap())
        .unwrap();
    let config =
        rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
    let name = ServerName::try_from(name).unwrap();
    let mut connection = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
    let mut stream = TcpStream::connect(authority).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut tls = rustls::Stream::new(&mut connection, &mut stream);
    tls.write_all(&request(authority, None, path, body, &[])).unwrap();
    let mut response = Vec::new();
    // The server closes after its answer; an end without TLS's goodbye is still the whole answer here.
    let _ = tls.read_to_end(&mut response);
    parse(&response)
}

#[test]
fn the_server_serves_tls_itself_when_it_is_given_a_certificate() {
    let scratch = Scratch::new("tls");
    let Some((certificate, key)) = self_signed(&scratch) else {
        eprintln!("skipped: this machine has no openssl command to make a certificate with");
        return;
    };
    let mut arguments = log_arguments("file", &scratch);
    arguments.extend(["--tls-cert".to_owned(), certificate.display().to_string()]);
    arguments.extend(["--tls-key".to_owned(), key.display().to_string()]);
    let server = Server::start(&scratch, &arguments);
    assert!(server.url.starts_with("https://"), "{}", server.url);

    let (status, envelope) = post_over_tls(
        &server.url,
        &certificate,
        "/v1/team/create",
        r#"{"team_name":"ops"}"#,
    );
    assert_eq!(status, 200, "{envelope}");
    assert!(envelope["result"]["credential"].is_string());

    // The start line names the certificate's fingerprint as `openssl` prints it, which is what a team file pins.
    let printed = Command::new("openssl")
        .args(["x509", "-noout", "-fingerprint", "-sha256", "-in"])
        .arg(&certificate)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&printed.stdout);
    let hex = printed
        .trim()
        .rsplit('=')
        .next()
        .unwrap()
        .replace(':', "")
        .to_lowercase();
    assert_eq!(hex.len(), 64, "{printed}");
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(said.contains(&format!("(certificate sha256:{hex})")), "{said}");

    // The same port does not answer plain HTTP.
    let authority = server.url.strip_prefix("https://").unwrap();
    let mut stream = TcpStream::connect(authority).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    stream
        .write_all(&request(authority, None, "/v1/info", "{}", &[]))
        .unwrap();
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    assert!(!String::from_utf8_lossy(&response).contains("contract_version"));
}

/// The fingerprint in the server's start line, as `sha256:<hex>`. The server writes where it listens before
/// it says so, and a start is known by the first, so the line is waited for: read at once, it is sometimes
/// not there yet on a loaded machine.
fn said_fingerprint(scratch: &Scratch) -> String {
    // A hang catcher, and no bound on how fast the server starts: thirty seconds, as the others (work item 451).
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
        if let Some(at) = said.rfind("(certificate sha256:")
            && said.len() >= at + 13 + 71
        {
            return said[at + 13..at + 13 + 71].to_owned();
        }
        assert!(
            Instant::now() < deadline,
            "no start line that names the certificate: {said}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_server_makes_its_own_certificate_once_and_keeps_it() {
    use std::os::unix::fs::PermissionsExt;

    let scratch = Scratch::new("own-certificate");
    let mut arguments = log_arguments("file", &scratch);
    arguments.push("--tls-self-signed".to_owned());
    let tls = scratch.path("data").join("tls");
    let (certificate, key) = (tls.join("certificate.pem"), tls.join("key.pem"));

    let first = {
        let server = Server::start(&scratch, &arguments);
        assert!(server.url.starts_with("https://"), "{}", server.url);
        // The certificate it made is the one it serves, and a client that trusts it alone is answered.
        let (status, envelope) = post_over_tls_as(
            &server.url,
            &certificate,
            "brigade-server",
            "/v1/team/create",
            r#"{"team_name":"ops"}"#,
        );
        assert_eq!(status, 200, "{envelope}");
        said_fingerprint(&scratch)
    };
    assert_eq!(first.len(), 71, "{first}");
    assert!(
        std::fs::read_to_string(scratch.path("stderr"))
            .unwrap()
            .contains("made the server's own certificate")
    );
    assert_eq!(
        std::fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(&tls).unwrap().permissions().mode() & 0o777,
        0o700
    );

    // A second start serves the same certificate: a new one would be one no team file pins.
    let pem = std::fs::read(&certificate).unwrap();
    {
        let _server = Server::start(&scratch, &arguments);
        assert_eq!(said_fingerprint(&scratch), first);
    }
    assert_eq!(std::fs::read(&certificate).unwrap(), pem);

    // Half of the pair is never replaced: the start is refused, by name.
    std::fs::remove_file(&key).unwrap();
    let refused = Server::try_start(&scratch, &arguments)
        .err()
        .expect("a refused start");
    assert!(refused.contains("not both"), "{refused}");
    assert_eq!(std::fs::read(&certificate).unwrap(), pem);
}

/// A team that lives elsewhere is taken in by a request of whoever presents its join secret, and that
/// caller owns it from the entry that takes it in. What the requests of the contract's section 3b
/// answered is still there after a kill, and after a stop and a start.
fn a_team_taken_in_by_request_stays_owned(log: &str) {
    let scratch = Scratch::new(&format!("take-in-by-request-{log}"));
    let arguments = log_arguments(log, &scratch);
    let secret = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let team = json!({"team_ref": ELSEWHERE});
    let server = Server::start(&scratch, &arguments);

    // The take-in: a request like any other, to a server that runs, with no credential. Its answer is the
    // team under the reference inside the secret, the caller's credential, and that the caller owns it.
    let request = json!({"join_secret": secret, "team_name": "ops", "human_label": "alice"});
    let (status, taken) = server.post(None, "/v1/team/take-in", &request);
    assert_eq!(status, 200, "{taken}");
    let taken = &taken["result"];
    let mut members: Vec<&String> = taken.as_object().unwrap().keys().collect();
    members.sort();
    assert_eq!(
        members,
        [
            "credential",
            "owner",
            "principal_ref",
            "taken_in",
            "team_name",
            "team_ref"
        ]
    );
    assert_eq!(
        (
            &taken["team_ref"],
            &taken["team_name"],
            &taken["taken_in"],
            &taken["owner"]
        ),
        (&json!(ELSEWHERE), &json!("ops"), &json!(true), &json!(true))
    );
    let (alice, alice_ref) = (text(taken, "credential"), text(taken, "principal_ref"));
    let session = register(&server, &alice, ELSEWHERE, "alpha");

    // The team's members join with the secret they have. A member that is not the owner moves nothing,
    // and reads what a stranger to a team that does not exist reads.
    let (bob, _) = join(&server, &secret, "bob");
    let uniform = refused(
        &server,
        Some(&bob),
        "/v1/team/members",
        &json!({"team_ref": "no-such-team"}),
    );
    assert_eq!(
        (uniform.0, text(&uniform.1, "code").as_str()),
        (403, "unauthorized")
    );
    for path in ["/v1/team/open-move", "/v1/team/close-move"] {
        assert_eq!(refused(&server, Some(&bob), path, &team), uniform, "{path}");
        let (status, error) = refused(&server, None, path, &team);
        assert_eq!(
            (status, text(&error, "code").as_str()),
            (401, "unauthenticated"),
            "{path}"
        );
    }
    // Another secret for the reference is a conflict, and a number of days no ticket is given is refused.
    let other = format!("brg1.{ELSEWHERE}.another-secret-for-the-reference");
    let (status, error) = refused(
        &server,
        None,
        "/v1/team/take-in",
        &json!({"join_secret": other, "team_name": "ops"}),
    );
    assert_eq!(
        (status, text(&error, "code"), text(&error["details"], "reason")),
        (409, "conflict".to_owned(), "other_join_secret".to_owned())
    );
    let (status, error) = refused(
        &server,
        Some(&alice),
        "/v1/team/open-move",
        &json!({"team_ref": ELSEWHERE, "ticket_days": 366}),
    );
    assert_eq!(
        (status, text(&error["details"], "field").as_str()),
        (400, "ticket_days")
    );

    // The owner opens the move: the answer is the one place the ticket is, and a member comes in with it.
    let opened = server.ok(
        &alice,
        "/v1/team/open-move",
        &json!({"team_ref": ELSEWHERE, "ticket_days": 7}),
    );
    let ticket = text(&opened, "ticket");
    assert!(ticket.starts_with(&format!("brg1.{ELSEWHERE}.")), "{opened}");
    assert_eq!(opened["replaced"], json!(false));
    let (carol, carol_ref) = join(&server, &ticket, "carol");
    assert_ne!(carol_ref, alice_ref);
    assert_eq!(
        refused(&server, Some(&carol), "/v1/team/close-move", &team),
        uniform
    );
    let mut said = std::fs::read_to_string(scratch.path("stderr")).unwrap();

    // A kill, as a power cut is: what was answered is there. The team, its three members, its owner and
    // its move.
    server.kill();
    let server = Server::start(&scratch, &arguments);
    let roster = server.ok(&alice, "/v1/team/members", &team);
    assert_eq!(roster["team_name"], json!("ops"));
    assert_eq!(roster["members"].as_array().unwrap().len(), 3);
    let listed = server.ok(
        &alice,
        "/v1/session/list",
        &json!({"team_ref": ELSEWHERE, "include_offline": true}),
    );
    assert_eq!(listed["sessions"][0]["session_id"], json!(session));
    for member in [&bob, &carol] {
        assert_eq!(
            refused(&server, Some(member), "/v1/team/open-move", &team),
            uniform
        );
    }
    // The ticket still admits, and the same request again finds the team here: nothing is taken in, and
    // the caller that took it in is its owner still. A caller with no credential joins as a member.
    let (dave, _) = join(&server, &ticket, "dave");
    let (status, again) = server.post(Some(&alice), "/v1/team/take-in", &request);
    assert_eq!(status, 200, "{again}");
    assert_eq!(
        again["result"],
        json!({
            "team_ref": ELSEWHERE, "team_name": "ops", "principal_ref": alice_ref, "taken_in": false,
            "owner": true,
        })
    );
    let (status, late) = server.post(None, "/v1/team/take-in", &request);
    assert_eq!(status, 200, "{late}");
    assert_eq!(
        (&late["result"]["taken_in"], &late["result"]["owner"]),
        (&json!(false), &json!(false))
    );
    // The owner closes the move, and the ticket admits nobody from then on.
    let closed = server.ok(&alice, "/v1/team/close-move", &team);
    assert_eq!(
        closed,
        json!({"team_ref": ELSEWHERE, "team_name": "ops", "closed": true})
    );
    let (status, error) = refused(&server, None, "/v1/team/join", &json!({"join_secret": ticket}));
    assert_eq!((status, text(&error, "code").as_str()), (403, "unauthorized"));
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());

    // A stop and a start, from the snapshot the stop wrote: the team is owned by the caller that took it
    // in, which administers it as the owner of a team that was created here does.
    server.stop();
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        server.ok(&alice, "/v1/team/close-move", &team)["closed"],
        json!(false)
    );
    let reopened = server.ok(&alice, "/v1/team/open-move", &team);
    assert_eq!(reopened["replaced"], json!(false));
    assert_eq!(
        refused(&server, Some(&dave), "/v1/team/close-move", &team),
        uniform
    );
    let rotated = server.ok(&alice, "/v1/team/rotate-secret", &team);
    assert_eq!(
        (&rotated["team_ref"], &rotated["secret_version"]),
        (&json!(ELSEWHERE), &json!(2))
    );
    assert_eq!(
        server.ok(&alice, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    server.stop();

    // What the server said of it: who took the team in and owns it, and that its owner opened and closed
    // its move. No line holds the join secret, a ticket or the hash of either.
    let took = format!(
        "member {alice_ref} took in team ops ({ELSEWHERE}) with the join secret it has on another backend, \
         and owns it"
    );
    assert!(said.contains(&took), "{said}");
    assert!(
        said.contains(&format!(
            "member {alice_ref} opened the move of team ops ({ELSEWHERE})"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "member {alice_ref} closed the move of team ops ({ELSEWHERE})"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "member {carol_ref} joined team ops ({ELSEWHERE}) with its move ticket"
        )),
        "{said}"
    );
    assert!(!said.contains("kept-from-the-other-backend"), "{said}");
    assert!(!said.contains("another-secret-for-the-reference"), "{said}");
    for held in [&ticket, &text(&reopened, "ticket")] {
        assert!(!said.contains(held.rsplit('.').next().unwrap()), "{said}");
    }
    // Nor the hash of either, which is what the log keeps of them.
    for held in [&secret, &other, &ticket, &text(&reopened, "ticket")] {
        assert!(!said.contains(&brigade_core::hash::sha256_hex(held)), "{said}");
    }
}

#[test]
fn a_team_taken_in_by_request_stays_owned_across_a_kill_on_the_file_log() {
    a_team_taken_in_by_request_stays_owned("file");
}

#[cfg(feature = "cavalry")]
#[test]
fn a_team_taken_in_by_request_stays_owned_across_a_kill_on_the_cavalry_feed() {
    a_team_taken_in_by_request_stays_owned("cavalry");
}

/// The format a snapshot names in its header line.
fn format_of(snapshot: &str) -> u64 {
    let header: Value = serde_json::from_str(snapshot.lines().next().unwrap()).unwrap();
    header["format"].as_u64().unwrap()
}

/// The record of where a team went (work item 341, ADR 0010; the contract's section 3c): its owner
/// records it, every active member reads it and is handed the ticket when it asks, and it is there after a
/// kill right behind the answer and after a stop and a start from a snapshot. The server keeps the ticket
/// whole, in its snapshot, which then names format 4; no line it says holds any of it. The team is left as
/// it is: nothing is refused for the record. The operator's `--take-back` clears it, and the snapshot of a
/// state that holds no record is format 3 again, which a server before 0.8.0 reads.
fn where_a_team_went_is_kept(log: &str) {
    const SECRET_PART: &str = "the-secret-part-of-the-ticket";
    let scratch = Scratch::new(&format!("moved-to-{log}"));
    let arguments = log_arguments(log, &scratch);
    let server = Server::start(&scratch, &arguments);
    let (alice, bob, secret) = team_of_two(&server);
    let team_ref = alice.team_ref.clone();
    let team = json!({"team_ref": team_ref});
    let ticket = format!("brg1.{team_ref}.{SECRET_PART}");
    let none = json!({"team_ref": team_ref, "moved": false});
    let with_ticket = json!({"team_ref": team_ref, "with_ticket": true});
    let mut said = String::new();

    // No move recorded, and a member that is not the owner records none: it reads the one refusal a
    // stranger to a team that does not exist reads, for a record and for a clear.
    assert_eq!(server.ok(&bob.credential, "/v1/team/moved", &with_ticket), none);
    let record = json!({
        "team_ref": team_ref, "adapter": "rest", "url": "https://brigade.example.com:8743",
        "certificate": "sha256:00ff", "ticket": ticket,
    });
    let clear = json!({"team_ref": team_ref, "clear": true});
    let uniform = refused(
        &server,
        Some(&bob.credential),
        "/v1/team/moved",
        &json!({"team_ref": "no-such-team"}),
    );
    assert_eq!(uniform.0, 403);
    for body in [&record, &clear] {
        assert_eq!(
            refused(&server, Some(&bob.credential), "/v1/team/move", body),
            uniform
        );
    }
    let (status, _) = refused(&server, None, "/v1/team/move", &record);
    assert_eq!(status, 401);
    // A ticket of another team is refused by the name of its member, in words that hold none of it.
    let mut foreign = record.clone();
    foreign["ticket"] = json!(format!("brg1.another-team.{SECRET_PART}"));
    let (status, error) = refused(&server, Some(&alice.credential), "/v1/team/move", &foreign);
    assert_eq!(
        (status, text(&error["details"], "field").as_str()),
        (400, "ticket")
    );
    assert!(!error.to_string().contains(SECRET_PART), "{error}");

    // A stop and a start before any record: the snapshot the stop wrote is of the format a server
    // before 0.8.0 reads, and holds nothing of a move.
    server.stop();
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    let written = snapshots(&scratch);
    assert_eq!(format_of(written.last().unwrap()), 3);
    assert!(written.iter().all(|snapshot| !snapshot.contains("moved_to")));
    let server = Server::start(&scratch, &arguments);

    // The owner records where the team went. The answer is the last thing the server does before it is
    // killed, and the record is there when it starts again: the answer was sent after the log held it.
    let recorded = server.ok(&alice.credential, "/v1/team/move", &record);
    assert_eq!(
        (
            &recorded["team_ref"],
            &recorded["moved"],
            &recorded["adapter"],
            &recorded["url"],
            &recorded["certificate"],
        ),
        (
            &json!(team_ref),
            &json!(true),
            &json!("rest"),
            &json!("https://brigade.example.com:8743"),
            &json!("sha256:00ff")
        )
    );
    assert!(recorded.get("ticket").is_none(), "{recorded}");
    assert!(recorded["recorded_at"].is_string(), "{recorded}");
    server.kill();
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    let server = Server::start(&scratch, &arguments);
    // Every active member reads it, and is handed the ticket only when it asks for it.
    assert_eq!(server.ok(&bob.credential, "/v1/team/moved", &team), recorded);
    let read = server.ok(&bob.credential, "/v1/team/moved", &with_ticket);
    assert_eq!(read["ticket"], json!(ticket));
    let mut without = read.clone();
    without.as_object_mut().unwrap().remove("ticket");
    assert_eq!(without, recorded);
    // The team is as it was: a member registers a session, a message is delivered, the secret joins.
    let beta = register(&server, &bob.credential, &team_ref, "beta-after");
    let bob_now = Member {
        credential: bob.credential.clone(),
        team_ref: team_ref.clone(),
        session: beta,
    };
    send(&server, &alice, &bob_now, "after the record", "k-after");
    let (carol, _) = join(&server, &secret, "carol");
    assert_eq!(server.ok(&carol, "/v1/team/moved", &team), recorded);

    // A stop: the snapshot holds the record, the ticket whole, and names format 4, which a server
    // before 0.8.0 passes over. A start from it has the record.
    server.stop();
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert_eq!(format_of(newest), 4);
    assert!(
        newest.contains(&ticket),
        "the newest snapshot does not hold the record's ticket"
    );
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        server.ok(&bob.credential, "/v1/team/moved", &with_ticket)["ticket"],
        json!(ticket)
    );
    // The owner clears it and records it again, as often as it likes.
    assert_eq!(server.ok(&alice.credential, "/v1/team/move", &clear), none);
    assert_eq!(server.ok(&bob.credential, "/v1/team/moved", &with_ticket), none);
    server.ok(&alice.credential, "/v1/team/move", &record);
    server.stop();
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());

    // What the server said of it: who recorded where the team went, and where, and who cleared it. No
    // line holds the ticket, whole or in part.
    let moved = format!(
        "recorded that team ops ({team_ref}) moved to https://brigade.example.com:8743 (adapter rest, \
         certificate sha256:00ff): its members' sessions follow it there, and the team stays here as it is"
    );
    assert!(said.contains(&moved), "{said}");
    assert!(
        said.contains(&format!("cleared the record of where team ops ({team_ref}) went")),
        "{said}"
    );
    assert!(!said.contains(SECRET_PART), "{said}");

    // The operator takes the team back, with the server stopped: the record is cleared with it, and the
    // command says so. Whoever joins with the new secret reads no move, and the snapshot of that state
    // is format 3 again and holds no ticket.
    let secret_file = scratch.path("ops.secret");
    let (status, wrote) = take_back(&scratch, &arguments, &team_ref, &secret_file);
    assert_eq!(status, Some(0), "{wrote}");
    assert!(wrote.contains("cleared the record of where it went"), "{wrote}");
    assert!(!wrote.contains(SECRET_PART), "{wrote}");
    let new_secret = std::fs::read_to_string(&secret_file).unwrap().trim().to_owned();
    let server = Server::start(&scratch, &arguments);
    let (status, _) = refused(&server, Some(&bob.credential), "/v1/team/moved", &team);
    assert_eq!(status, 403);
    let (dave, _) = join(&server, &new_secret, "dave");
    assert_eq!(server.ok(&dave, "/v1/team/moved", &with_ticket), none);
    let journal = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(!journal.contains(SECRET_PART), "{journal}");
    server.stop();
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert_eq!(format_of(newest), 3);
    assert!(!newest.contains(SECRET_PART) && !newest.contains("moved_to"));
}

#[test]
fn where_a_team_went_is_kept_across_a_kill_on_the_file_log() {
    where_a_team_went_is_kept("file");
}

#[cfg(feature = "cavalry")]
#[test]
fn where_a_team_went_is_kept_across_a_kill_on_the_cavalry_feed() {
    where_a_team_went_is_kept("cavalry");
}

/// A retry key as a client mints one: 32 random bytes in base64url, here the same in every run. No file
/// of the repository holds a real one.
const RETRY_KEY: &str = "Zm9yLXRoZS10YWtlLWluLW9mLXRoZS10ZXN0LW9ubHk";

/// What the snapshots of a data directory hold, as text, the newest last. A snapshot is the state in
/// clear; the log's entries are sealed, so a search of the log's bytes would find nothing whatever was in
/// them. The server keeps a few snapshots, so one that was written before a change is still there after
/// it: what the state is now is the newest.
fn snapshots(scratch: &Scratch) -> Vec<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(scratch.path("data").join("snapshots"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|file| std::fs::read_to_string(file).unwrap())
        .collect()
}

/// A take-in whose answer never reached its client is made again by the same client, with the key it
/// minted for the first, and is answered as the owner the first one made: with a new credential, while
/// the lost one admits nobody. The hash of the key is there after a kill right behind the first answer
/// and after a stop and a start, through a move the operator opens meanwhile, and the key itself is in
/// no line and no snapshot. The owner's own request, the first that leaves a record, ends it.
fn a_take_in_is_made_again_with_its_key(log: &str) {
    let scratch = Scratch::new(&format!("take-in-again-{log}"));
    let arguments = log_arguments(log, &scratch);
    let secret = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let team = json!({"team_ref": ELSEWHERE});
    let keyed = |secret: &str, key: &str| json!({"join_secret": secret, "team_name": "ops", "human_label": "alice", "retry_key": key});
    let key_hash = brigade_core::hash::sha256_hex(RETRY_KEY);
    let server = Server::start(&scratch, &arguments);

    // A key that is no key is refused by the name of its member, and nothing is taken in.
    let (status, error) = refused(&server, None, "/v1/team/take-in", &keyed(&secret, "too-short"));
    assert_eq!(
        (status, text(&error["details"], "field").as_str()),
        (400, "retry_key")
    );

    // The first request, with its key. Its answer is the last thing the server does before it is
    // killed: this is the answer that is lost.
    let (status, taken) = server.post(None, "/v1/team/take-in", &keyed(&secret, RETRY_KEY));
    assert_eq!(status, 200, "{taken}");
    let taken = &taken["result"];
    assert_eq!(
        (&taken["taken_in"], &taken["owner"]),
        (&json!(true), &json!(true))
    );
    let (lost, alice_ref) = (text(taken, "credential"), text(taken, "principal_ref"));
    let mut said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    server.kill();

    // After the kill the team, its owner and the hash of the key are there. The credential of the lost
    // answer is one the server knows (the positive control for what follows), and the client that
    // never saw it asks again with the secret, the key and no credential.
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        server.ok(&lost, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let (status, again) = server.post(None, "/v1/team/take-in", &keyed(&secret, RETRY_KEY));
    assert_eq!(status, 200, "{again}");
    let again = &again["result"];
    let mut members: Vec<&String> = again.as_object().unwrap().keys().collect();
    members.sort();
    assert_eq!(
        members,
        [
            "credential",
            "owner",
            "principal_ref",
            "taken_in",
            "team_name",
            "team_ref"
        ]
    );
    assert_eq!(
        (
            &again["principal_ref"],
            &again["taken_in"],
            &again["owner"],
            &again["team_name"]
        ),
        (&json!(alice_ref), &json!(false), &json!(true), &json!("ops"))
    );
    let second = text(again, "credential");
    assert_ne!(second, lost);
    // The lost credential admits nobody from then on, and the new one is the owner's. What is asked
    // with it here leaves no record: the first request of the owner's that does ends the key.
    let (status, error) = refused(&server, Some(&lost), "/v1/team/members", &team);
    assert_eq!((status, text(&error, "code").as_str()), (401, "unauthenticated"));
    assert_eq!(
        server.ok(&second, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "the request made again made a second member"
    );

    // Another key and no key, with the right secret, are the join of a new principal, and their
    // answers differ in nothing but who that is. The key with another secret is the conflict another
    // secret is, byte for byte.
    let another = "YW5vdGhlci1rZXktdGhhdC1ub2JvZHktbWludGVkLTE";
    let (status, wrong) = server.post(None, "/v1/team/take-in", &keyed(&secret, another));
    assert_eq!(status, 200, "{wrong}");
    let unkeyed = json!({"join_secret": secret, "team_name": "ops", "human_label": "alice"});
    let (status, none) = server.post(None, "/v1/team/take-in", &unkeyed);
    assert_eq!(status, 200, "{none}");
    for stranger in [&wrong["result"], &none["result"]] {
        assert_eq!(
            (&stranger["taken_in"], &stranger["owner"]),
            (&json!(false), &json!(false))
        );
        assert_ne!(stranger["principal_ref"], json!(alice_ref));
        assert!(stranger["credential"].is_string());
        assert_eq!(stranger.as_object().unwrap().len(), 6);
    }
    let other = format!("brg1.{ELSEWHERE}.another-secret-for-the-reference");
    let conflict = refused(&server, None, "/v1/team/take-in", &keyed(&other, RETRY_KEY));
    assert_eq!(
        (conflict.0, text(&conflict.1["details"], "reason").as_str()),
        (409, "other_join_secret")
    );
    let unkeyed_other = json!({"join_secret": other, "team_name": "ops"});
    assert_eq!(
        refused(&server, None, "/v1/team/take-in", &unkeyed_other),
        conflict
    );
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());

    // A stop, and the snapshot the stop wrote holds the hash of the key and never the key. While the
    // server is stopped its operator opens the team's move from the command line, which is nobody's
    // request. After the start the key is honoured still, the credential before the new one is unknown
    // in its turn, and the ticket with the key is the join the ticket is.
    server.stop();
    let written = snapshots(&scratch);
    assert!(
        written.last().unwrap().contains(&key_hash),
        "the newest snapshot does not hold the hash of the key"
    );
    assert!(
        written.iter().all(|snapshot| !snapshot.contains(RETRY_KEY)),
        "a snapshot holds the key in clear"
    );
    let ticket_file = scratch.path("ops.ticket");
    let (status, wrote) = open_move(&scratch, &arguments, ELSEWHERE, &ticket_file, None);
    assert_eq!(status, Some(0), "{wrote}");
    let ticket = std::fs::read_to_string(&ticket_file).unwrap().trim().to_owned();
    let server = Server::start(&scratch, &arguments);
    let (status, followed) = server.post(None, "/v1/team/take-in", &keyed(&ticket, RETRY_KEY));
    assert_eq!(status, 200, "{followed}");
    assert_eq!(followed["result"]["owner"], json!(false));
    assert_ne!(followed["result"]["principal_ref"], json!(alice_ref));
    let (status, third) = server.post(None, "/v1/team/take-in", &keyed(&secret, RETRY_KEY));
    assert_eq!(status, 200, "{third}");
    assert_eq!(
        (&third["result"]["principal_ref"], &third["result"]["owner"]),
        (&json!(alice_ref), &json!(true))
    );
    let third = text(&third["result"], "credential");
    let (status, _) = refused(&server, Some(&second), "/v1/team/members", &team);
    assert_eq!(status, 401);

    // The owner opens the move itself, with the credential it holds now: its own request, and the
    // first that leaves a record. That ends the key. The same request with the secret and the key is
    // the join of a new principal from then on, and nothing of the owner's is touched: a credential
    // that is in the owner's hands is not taken out of them by a request that arrives a second time.
    let opened = server.ok(&third, "/v1/team/open-move", &team);
    assert_eq!(opened["replaced"], json!(true));
    let (status, stranger) = server.post(None, "/v1/team/take-in", &keyed(&secret, RETRY_KEY));
    assert_eq!(status, 200, "{stranger}");
    assert_eq!(
        (&stranger["result"]["taken_in"], &stranger["result"]["owner"]),
        (&json!(false), &json!(false))
    );
    assert_ne!(stranger["result"]["principal_ref"], json!(alice_ref));
    assert_eq!(stranger["result"].as_object().unwrap().len(), 6);
    assert_eq!(
        server.ok(&third, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    // A kill does not bring the key back: the log says whose request opened the move.
    server.kill();
    let server = Server::start(&scratch, &arguments);
    let (status, later) = server.post(None, "/v1/team/take-in", &keyed(&secret, RETRY_KEY));
    assert_eq!(status, 200, "{later}");
    assert_eq!(later["result"]["owner"], json!(false));
    assert_ne!(later["result"]["principal_ref"], json!(alice_ref));
    assert_ne!(
        later["result"]["principal_ref"],
        stranger["result"]["principal_ref"]
    );
    // The owner's credential is the one it held: a key that ended replaces nothing.
    server.ok(&third, "/v1/team/close-move", &team);
    said.push_str(&std::fs::read_to_string(scratch.path("stderr")).unwrap());
    server.stop();
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert!(
        !newest.contains("take_in_retry") && !newest.contains("retry_key_in") && !newest.contains(&key_hash),
        "the newest snapshot keeps a key that its owner's own request ended"
    );
    assert!(
        written.iter().all(|snapshot| !snapshot.contains(RETRY_KEY)),
        "a snapshot holds the key in clear"
    );

    // What the server said: that the take-in was made again and its credential replaced, by whom, and
    // nothing of the key, its hash, a credential or the hash of one. The lines that are searched are
    // the server's own (the positive control is the line of the first take-in).
    let took = format!(
        "member {alice_ref} took in team ops ({ELSEWHERE}) with the join secret it has on another backend, \
         and owns it"
    );
    assert!(said.contains(&took), "{said}");
    let repeated = format!(
        "member {alice_ref} made its take-in of team ops ({ELSEWHERE}) again with the retry key of the \
         first: it has a new credential, and the one it had is not known any more"
    );
    assert_eq!(said.matches(&repeated).count(), 2, "{said}");
    for held in [RETRY_KEY, another, &lost, &second, &third] {
        assert!(!said.contains(held), "{said}");
        assert!(!said.contains(&brigade_core::hash::sha256_hex(held)), "{said}");
    }
    assert!(!said.contains("kept-from-the-other-backend"), "{said}");
}

#[test]
fn a_take_in_is_made_again_with_its_key_across_a_kill_on_the_file_log() {
    a_take_in_is_made_again_with_its_key("file");
}

#[cfg(feature = "cavalry")]
#[test]
fn a_take_in_is_made_again_with_its_key_across_a_kill_on_the_cavalry_feed() {
    a_take_in_is_made_again_with_its_key("cavalry");
}

/// One request of the owner a take-in made, asked with its own credential after a stop and a start from
/// the snapshot, ends the key: the same take-in with the key is a stranger's join from then on, and the
/// server says that a member joined. A kill does not bring the key back, and the next snapshot holds
/// nothing of it. `ask` makes the request with the owner's credential and returns the join secret the team
/// has after it.
fn an_owners_own_request_ends_its_retry_key(name: &str, ask: impl Fn(&Server, &str) -> String) {
    let scratch = Scratch::new(name);
    let arguments = log_arguments("file", &scratch);
    let secret = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let team = json!({"team_ref": ELSEWHERE});
    let keyed = |secret: &str| json!({"join_secret": secret, "team_name": "ops", "human_label": "alice", "retry_key": RETRY_KEY});
    let key_hash = brigade_core::hash::sha256_hex(RETRY_KEY);
    let server = Server::start(&scratch, &arguments);
    let (status, taken) = server.post(None, "/v1/team/take-in", &keyed(&secret));
    assert_eq!(status, 200, "{taken}");
    let alice_ref = text(&taken["result"], "principal_ref");
    // The state the server starts from holds the key: its hash with the team, which is the one fact of
    // a key that a snapshot holds. The way from the owner's own record back to the key is read off it
    // when the snapshot is read, and is not written.
    server.stop();
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert!(
        newest.contains(&key_hash) && newest.contains("take_in_retry") && !newest.contains("retry_key_in"),
        "the newest snapshot does not hold the key's hash with the team, or holds the way back to it"
    );
    let server = Server::start(&scratch, &arguments);
    // The positive control: before the owner asks anything, the take-in is made again.
    let (status, again) = server.post(None, "/v1/team/take-in", &keyed(&secret));
    assert_eq!(status, 200, "{again}");
    assert_eq!(
        (&again["result"]["principal_ref"], &again["result"]["owner"]),
        (&json!(alice_ref), &json!(true))
    );
    let held = text(&again["result"], "credential");

    let secret_now = ask(&server, &held);
    let (status, stranger) = server.post(None, "/v1/team/take-in", &keyed(&secret_now));
    assert_eq!(status, 200, "{stranger}");
    let stranger = &stranger["result"];
    assert_eq!(
        (&stranger["taken_in"], &stranger["owner"]),
        (&json!(false), &json!(false))
    );
    let stranger_ref = text(stranger, "principal_ref");
    assert_ne!(stranger_ref, alice_ref);
    let issued = text(stranger, "credential");

    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    let repeated = format!("member {alice_ref} made its take-in of team ops ({ELSEWHERE}) again");
    assert_eq!(said.matches(&repeated).count(), 1, "{said}");
    assert_eq!(
        said.matches(&format!("member {stranger_ref} joined team ops"))
            .count(),
        1,
        "{said}"
    );
    for held in [RETRY_KEY, held.as_str(), issued.as_str()] {
        assert!(!said.contains(held), "{said}");
        assert!(!said.contains(&brigade_core::hash::sha256_hex(held)), "{said}");
    }

    server.kill();
    let server = Server::start(&scratch, &arguments);
    let (status, later) = server.post(None, "/v1/team/take-in", &keyed(&secret_now));
    assert_eq!(status, 200, "{later}");
    assert_eq!(later["result"]["owner"], json!(false));
    assert_ne!(later["result"]["principal_ref"], json!(alice_ref));
    assert_eq!(
        server.ok(&issued, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    server.stop();
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert!(
        !newest.contains("take_in_retry") && !newest.contains("retry_key_in") && !newest.contains(&key_hash),
        "the newest snapshot keeps a key that its owner ended"
    );
}

/// The owner gives its own credential up: the record that makes a credential unknown names the principal
/// that held it. The request made again carries that credential, as a client that still has it in its
/// file does, and is a stranger's all the same.
#[test]
fn an_owner_that_gives_its_credential_up_ends_its_retry_key() {
    an_owners_own_request_ends_its_retry_key("take-in-again-no-credential", |server, held| {
        assert_eq!(
            server.ok(held, "/v1/credential/revoke", &json!({})),
            json!({"revoked": true})
        );
        let team = json!({"team_ref": ELSEWHERE});
        let (status, _) = refused(server, Some(held), "/v1/team/members", &team);
        assert_eq!(status, 401);
        format!("brg1.{ELSEWHERE}.kept-from-the-other-backend")
    });
}

/// The owner rotates the team's join secret: a rotation ends the key, whoever asks for it. The secret the
/// team was taken in with is another secret then, and the new one with the key is a stranger's join.
#[test]
fn an_owner_that_rotates_the_secret_ends_its_retry_key() {
    an_owners_own_request_ends_its_retry_key("take-in-again-rotated", |server, held| {
        let team = json!({"team_ref": ELSEWHERE});
        let rotated = text(&server.ok(held, "/v1/team/rotate-secret", &team), "join_secret");
        let old = json!({
            "join_secret": format!("brg1.{ELSEWHERE}.kept-from-the-other-backend"),
            "team_name": "ops", "retry_key": RETRY_KEY,
        });
        let (status, error) = refused(server, None, "/v1/team/take-in", &old);
        assert_eq!(
            (status, text(&error["details"], "reason").as_str()),
            (409, "other_join_secret")
        );
        rotated
    });
}

/// Writes the newest snapshot again with `change` made to the state it holds, and with the checksum of
/// what it holds then: what a build that wrote the state differently would have left in the directory.
fn rewrite_the_newest_snapshot(scratch: &Scratch, change: impl Fn(&mut Value)) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(scratch.path("data").join("snapshots"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    let newest = files.last().unwrap();
    let bytes = std::fs::read(newest).unwrap();
    let end_of_header = bytes.iter().position(|byte| *byte == b'\n').unwrap();
    let mut header: Value = serde_json::from_slice(&bytes[..end_of_header]).unwrap();
    let mut state: Value = serde_json::from_slice(&bytes[end_of_header + 1..]).unwrap();
    change(&mut state);
    let body = serde_json::to_vec(&state).unwrap();
    let mut covered = format!("{}\n{}\n", header["format"], header["position"]).into_bytes();
    covered.extend_from_slice(&body);
    header["sha256"] = json!(brigade_core::hash::sha256_hex_of(&covered));
    let mut written = serde_json::to_vec(&header).unwrap();
    written.push(b'\n');
    written.extend_from_slice(&body);
    std::fs::write(newest, written).unwrap();
}

/// What a team keeps is the one fact of a key, and the way from its owner back to it is read off that
/// when a snapshot is read. So a snapshot that says something else of the way back, or nothing, starts a
/// server on which the owner's own record ends the key: `way_back` is what the snapshot says, as the
/// member a 0.7.0 of before this rule wrote on the principal, or nothing.
///
/// With `the_owner_asks` the owner registers a session with the credential of the first answer, and the
/// same take-in is a stranger's join from then on, after a kill as well. No take-in is made again before
/// it: its join would write the way back by itself. Without, the take-in is made again: the positive
/// control that the snapshot the server started from keeps the key.
fn a_server_starts_from_a_snapshot_that_says_this_of_the_way_back(
    name: &str,
    log: &str,
    way_back: Option<&str>,
    the_owner_asks: bool,
) {
    let scratch = Scratch::new(name);
    let arguments = log_arguments(log, &scratch);
    let secret = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let team = json!({"team_ref": ELSEWHERE});
    let keyed =
        json!({"join_secret": secret, "team_name": "ops", "human_label": "alice", "retry_key": RETRY_KEY});
    let key_hash = brigade_core::hash::sha256_hex(RETRY_KEY);
    let server = Server::start(&scratch, &arguments);
    let (status, taken) = server.post(None, "/v1/team/take-in", &keyed);
    assert_eq!(status, 200, "{taken}");
    let (alice_ref, held) = (
        text(&taken["result"], "principal_ref"),
        text(&taken["result"], "credential"),
    );
    server.stop();

    // The snapshot the stop wrote, written again: the way back as it is to be read, and another name
    // for the team, by which the server shows that this is the snapshot it started from. A snapshot
    // whose checksum is wrong is passed over for the log, which would say nothing of this.
    let named = "ops, as the snapshot has it";
    rewrite_the_newest_snapshot(&scratch, |state| {
        state["teams"][ELSEWHERE]["team_name"] = json!(named);
        assert!(state["teams"][ELSEWHERE]["take_in_retry"]["key_hash"] == json!(key_hash));
        assert!(state["principals"][&alice_ref].get("retry_key_in").is_none());
        if let Some(way_back) = way_back {
            state["principals"][&alice_ref]["retry_key_in"] = json!(way_back);
        }
    });
    let server = Server::start(&scratch, &arguments);
    assert_eq!(
        server.ok(&held, "/v1/team/members", &team)["team_name"],
        json!(named),
        "the server did not start from the snapshot that was written again"
    );

    if !the_owner_asks {
        let (status, again) = server.post(None, "/v1/team/take-in", &keyed);
        assert_eq!(status, 200, "{again}");
        assert_eq!(
            (&again["result"]["principal_ref"], &again["result"]["owner"]),
            (&json!(alice_ref), &json!(true))
        );
        server.stop();
        return;
    }
    register(&server, &held, ELSEWHERE, "alpha");
    let stranger = |server: &Server| {
        let (status, joined) = server.post(None, "/v1/team/take-in", &keyed);
        assert_eq!(status, 200, "{joined}");
        assert_eq!(
            (&joined["result"]["taken_in"], &joined["result"]["owner"]),
            (&json!(false), &json!(false)),
            "the owner's own record did not end the key: {joined}"
        );
        assert_ne!(joined["result"]["principal_ref"], json!(alice_ref));
    };
    stranger(&server);
    // The owner's credential is the one it held: a key that ended replaces nothing.
    assert_eq!(
        server.ok(&held, "/v1/team/members", &team)["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // A kill, and the same snapshot with the log after it: the key is ended still.
    server.kill();
    let server = Server::start(&scratch, &arguments);
    stranger(&server);
    server.ok(&held, "/v1/team/members", &team);
    server.stop();
    let written = snapshots(&scratch);
    let newest = written.last().unwrap();
    assert!(
        !newest.contains("take_in_retry") && !newest.contains("retry_key_in") && !newest.contains(&key_hash),
        "the newest snapshot keeps a key that its owner ended"
    );
}

#[test]
fn the_way_back_to_a_key_is_read_off_what_the_team_keeps_whatever_a_snapshot_says_of_it() {
    // As this build writes a snapshot: nothing of the way back. As a 0.7.0 of before this rule wrote
    // it: the team, on the principal. And two that disagree: another team, and no team at all.
    let snapshots = [
        ("way-back-not-written", None),
        ("way-back-written", Some(ELSEWHERE)),
        (
            "way-back-to-another-team",
            Some("a-team-that-keeps-no-key-for-it"),
        ),
        ("way-back-to-nothing", Some("")),
    ];
    for (name, way_back) in snapshots {
        a_server_starts_from_a_snapshot_that_says_this_of_the_way_back(name, "file", way_back, true);
    }
    // The positive control: a server that starts from such a snapshot keeps the key.
    a_server_starts_from_a_snapshot_that_says_this_of_the_way_back(
        "way-back-control",
        "file",
        Some("a-team-that-keeps-no-key-for-it"),
        false,
    );
}

#[cfg(feature = "cavalry")]
#[test]
fn the_way_back_to_a_key_is_read_off_what_the_team_keeps_on_the_cavalry_feed() {
    a_server_starts_from_a_snapshot_that_says_this_of_the_way_back(
        "way-back-not-written-cavalry",
        "cavalry",
        None,
        true,
    );
    a_server_starts_from_a_snapshot_that_says_this_of_the_way_back(
        "way-back-to-another-team-cavalry",
        "cavalry",
        Some("a-team-that-keeps-no-key-for-it"),
        true,
    );
}

/// The conformance suite through the bundled `rest` adapter: the contract's section 6.
///
/// It needs the Go side's binaries, so the two tests below are marked ignored and `make server-test` runs
/// them, with `BRIGADE_BIN_DIR` naming the directory that holds `brigade` and `brigade-conformance`.
fn conformance(log: &str, slow: bool) {
    let bin = std::env::var_os("BRIGADE_BIN_DIR").map(PathBuf::from).expect(
        "BRIGADE_BIN_DIR names the directory of brigade and brigade-conformance; make server-test sets it",
    );
    let scratch = Scratch::new(&format!("conformance-{log}"));
    // Case C-59 needs a server where people can sign in. It asks for links and opens none, so no provider is asked.
    std::fs::write(scratch.path("secret"), "a-secret-of-no-provider").unwrap();
    std::fs::write(
        scratch.path("app.json"),
        json!({
            "address": "https://brigade.example.com",
            "providers": [{
                "name": "google",
                "client_id": "a-client-of-no-provider",
                "client_secret_file": scratch.path("secret"),
            }],
        })
        .to_string(),
    )
    .unwrap();
    let mut arguments = log_arguments(log, &scratch);
    arguments.extend([
        "--app-config".to_owned(),
        scratch.path("app.json").display().to_string(),
    ]);
    let server = Server::start(&scratch, &arguments);
    let mut suite = Command::new(bin.join("brigade-conformance"));
    if slow {
        suite.arg("--slow");
    }
    let output = suite
        .arg("--env")
        .arg(format!("BRIGADE_REST_URL={}", server.url))
        .arg("--adapter")
        .arg(bin.join("brigade"))
        .args(["--", "adapter", "rest"])
        .output()
        .unwrap();
    // The suite writes its report to stderr.
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    println!("{report}");
    assert!(output.status.success(), "{report}");
    // No case is skipped but the slow one, on the log that is not run with `--slow`. From server 0.8.0
    // that holds C-51 and C-52 too, the record of where a team went (the contract's section 3c): they
    // are named here, so that a suite which came to skip them again would not pass for one that ran them.
    let skipped = if slow {
        " 0 failed, 0 skipped"
    } else {
        " 0 failed, 1 skipped"
    };
    assert!(report.contains(skipped), "{report}");
    for case in ["C-51   PASS", "C-52   PASS"] {
        assert!(report.contains(case), "{case} is not in the report:\n{report}");
    }
    server.stop();
}

/// A front between the adapter and the server, as a proxy is: it hands every request to the server and
/// the server's answer back, one request to a connection. Once, for the first request to `lose`, it lets
/// the server answer and closes the adapter's connection with nothing: the server has done what it was
/// asked, and what it said about it never arrives. It returns its own address and the count of answers
/// it lost.
fn lossy_front(server_url: &str, lose: &'static str) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let upstream = server_url
        .strip_prefix("http://")
        .expect("a plain HTTP server")
        .to_owned();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let lost = Arc::new(AtomicUsize::new(0));
    let count = lost.clone();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let Ok(mut client) = client else { return };
            client.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
            // The request: its head, and as many bytes of body as the head says.
            let mut request = Vec::new();
            let mut chunk = [0_u8; 4096];
            let whole = loop {
                let head_end = request.windows(4).position(|window| window == b"\r\n\r\n");
                if let Some(head_end) = head_end {
                    let head = String::from_utf8_lossy(&request[..head_end]).to_ascii_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|length| length.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= head_end + 4 + length {
                        break true;
                    }
                }
                match client.read(&mut chunk) {
                    Ok(read) if read > 0 => request.extend_from_slice(&chunk[..read]),
                    _ => break false,
                }
            };
            if !whole {
                continue;
            }
            // The server answers one request to a connection and closes it.
            let Ok(mut server) = TcpStream::connect(&upstream) else {
                continue;
            };
            let mut answer = Vec::new();
            if server.write_all(&request).is_err() || server.read_to_end(&mut answer).is_err() {
                continue;
            }
            let asked = format!("POST {lose} ");
            if request.starts_with(asked.as_bytes())
                && answer.starts_with(b"HTTP/1.1 200")
                && count
                    .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                // The server took the request and answered it. The answer goes nowhere.
                continue;
            }
            let _ = client.write_all(&answer);
        }
    });
    (url, lost)
}

/// One command of the bundled `rest` adapter in the built `brigade`, as a member's machine runs it: its
/// configuration under `config`, the backend it is pointed at, the document on its stdin, and nothing of
/// the environment this test runs in. It returns the exit status, stdout and stderr.
fn adapter(
    bin: &Path,
    config: &Path,
    backend: &str,
    stdin: &str,
    arguments: &[&str],
) -> (Option<i32>, String, String) {
    let mut child = Command::new(bin.join("brigade"))
        .args(["adapter", "rest"])
        .args(arguments)
        .env_clear()
        .env("HOME", config.join("home"))
        .env("BRIGADE_CONFIG_DIR", config)
        .env("BRIGADE_STATE_DIR", config.join("state"))
        .env("BRIGADE_REST_URL", backend)
        .env("BRIGADE_LOG_LEVEL", "debug")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The whole of it through the two built programs: `brigade`'s `rest` adapter takes a team in on a running
/// `brigade-server`, the server's answer is lost on the way back, the same command run again owns the
/// team, and the owner opens the move.
///
/// It needs the Go side's binary, so it is marked ignored and `make server-test` runs it, as it runs the
/// conformance suite.
#[test]
#[ignore = "needs the Go side's binaries: make server-test"]
fn a_take_in_whose_answer_is_lost_is_run_again_by_the_built_adapter_and_owns_the_team() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::Ordering;
    let bin = std::env::var_os("BRIGADE_BIN_DIR").map(PathBuf::from).expect(
        "BRIGADE_BIN_DIR names the directory of brigade and brigade-conformance; make server-test sets it",
    );
    let scratch = Scratch::new("take-in-again-built-adapter");
    let server = Server::start(&scratch, &log_arguments("file", &scratch));
    let (front, lost) = lossy_front(&server.url, "/v1/team/take-in");
    let config = scratch.path("member");
    let profile = config.join("teams").join("default");
    let key_file = profile.join("take-in-key.json");
    let secret = format!("brg1.{ELSEWHERE}.kept-from-the-other-backend");
    let document = json!({"join_secret": secret, "team_name": "ops", "human_label": "alice"}).to_string();
    let envelope = |stdout: &str| -> Value {
        serde_json::from_str(stdout).unwrap_or_else(|_| panic!("not an envelope: {stdout}"))
    };

    // The first run: the server takes the team in, and the front loses what it answered. The command
    // fails as a backend that cannot be reached does, holds no credential, and has kept its key.
    let (status, stdout, stderr) = adapter(&bin, &config, &front, &document, &["team", "take-in"]);
    let mut written = format!("{stdout}{stderr}");
    assert_eq!(lost.load(Ordering::SeqCst), 1, "{stdout}{stderr}");
    assert_eq!(status, Some(9), "{stdout}{stderr}");
    assert_eq!(
        envelope(&stdout)["error"]["code"],
        json!("unavailable"),
        "{stdout}"
    );
    assert!(!profile.join("credential.json").exists());
    assert_eq!(
        std::fs::metadata(&key_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let kept: Value = serde_json::from_slice(&std::fs::read(&key_file).unwrap()).unwrap();
    let key = text(&kept, "key");
    assert_eq!(
        (&kept["url"], &kept["team_ref"]),
        (&json!(front), &json!(ELSEWHERE))
    );
    // The server did take the team in, and says who owns it: a principal nobody holds a credential for.
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(
        said.contains(&format!("took in team ops ({ELSEWHERE})")),
        "{said}"
    );

    // The same command again: the key it kept, the owner's answer, the credential kept and the key
    // gone.
    let (status, stdout, stderr) = adapter(&bin, &config, &front, &document, &["team", "take-in"]);
    written.push_str(&format!("{stdout}{stderr}"));
    assert_eq!(status, Some(0), "{stdout}{stderr}");
    let again = envelope(&stdout);
    assert_eq!(
        (
            &again["result"]["team_ref"],
            &again["result"]["taken_in"],
            &again["result"]["owner"]
        ),
        (&json!(ELSEWHERE), &json!(false), &json!(true)),
        "{stdout}"
    );
    assert!(profile.join("credential.json").exists());
    assert!(
        !key_file.exists(),
        "the key outlived the credential it stood in for"
    );
    assert_eq!(lost.load(Ordering::SeqCst), 1);
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(
        said.contains("made its take-in of team ops") && said.contains("again with the retry key"),
        "{said}"
    );

    // The owner opens the move from its machine, and the ticket in its file admits a member.
    let ticket_file = scratch.path("ops.ticket");
    let ticket_argument = ticket_file.display().to_string();
    let (status, stdout, stderr) = adapter(
        &bin,
        &config,
        &front,
        "",
        &["team", "open-move", "--ticket-file", &ticket_argument],
    );
    written.push_str(&format!("{stdout}{stderr}"));
    assert_eq!(status, Some(0), "{stdout}{stderr}");
    assert_eq!(envelope(&stdout)["result"]["replaced"], json!(false), "{stdout}");
    assert_eq!(
        std::fs::metadata(&ticket_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let ticket = std::fs::read_to_string(&ticket_file).unwrap();
    let (follower, follower_ref) = join(&server, ticket.trim(), "bob");
    assert_ne!(follower_ref, text(&again["result"], "principal_ref"));
    assert_eq!(
        server.ok(&follower, "/v1/team/members", &json!({"team_ref": ELSEWHERE}))["members"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "the team has its owner and the member the ticket let in, and nobody the lost answer left behind"
    );

    // The owner opened the move with the credential it kept: its own request, which ended the key. The
    // request the first run made, if it arrived a second time now, would be the join of a stranger,
    // and the owner's credential stays the one its machine holds.
    let late = json!({"join_secret": secret, "team_name": "ops", "human_label": "alice", "retry_key": key});
    let (status, late) = server.post(None, "/v1/team/take-in", &late);
    assert_eq!(status, 200, "{late}");
    assert_eq!(late["result"]["owner"], json!(false));
    assert_ne!(late["result"]["principal_ref"], again["result"]["principal_ref"]);
    let (status, stdout, stderr) = adapter(&bin, &config, &front, "", &["team", "close-move"]);
    written.push_str(&format!("{stdout}{stderr}"));
    assert_eq!(status, Some(0), "{stdout}{stderr}");

    // The key is on no stream of the adapter's runs, at debug level (the positive control is a debug
    // line), in no line of the server's and in no snapshot; and the snapshot of a team whose owner has
    // asked for something holds nothing of the key, its hash included.
    assert!(written.contains("\"level\":\"DEBUG\""), "{written}");
    assert!(!written.contains(&key), "{written}");
    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    assert!(!said.contains(&key), "{said}");
    server.stop();
    let stored = snapshots(&scratch);
    let newest = stored.last().unwrap();
    assert!(
        !newest.contains("take_in_retry") && !newest.contains(&brigade_core::hash::sha256_hex(&key)),
        "the newest snapshot keeps a key that its owner's own request ended"
    );
    assert!(stored.iter().all(|snapshot| !snapshot.contains(&key)));
}

/// On the file log, without the case that waits for a lease to run out: the rules are the same on either
/// log, and the slow case is run where it counts.
#[test]
#[ignore = "needs the Go side's binaries: make server-test"]
fn the_conformance_suite_is_green_on_the_file_log() {
    conformance("file", false);
}

/// On the Cavalry feed, `--slow` included: what the contract calls a correct server.
#[cfg(feature = "cavalry")]
#[test]
#[ignore = "needs the Go side's binaries: make server-test"]
fn the_conformance_suite_is_green_on_the_cavalry_feed() {
    conformance("cavalry", true);
}
