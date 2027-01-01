//! A team's board on the running server: what a kill, a restored copy and an earlier server do to it, and the
//! connections that are kept.
//!
//! What the two requests answer is held on the server and on the stand-in alike by
//! `internal/adapters/rest/stub/board_test.go`, and a kill at each step of the engine's work by `engine.rs`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use brigade_board::Board;
use serde_json::{Value, json};

// This file uses part of what the tests of the running server share.
#[allow(dead_code)]
mod common;

use common::{Scratch, Server, log_arguments, parse, remove_team, request, text};

struct Team {
    credential: String,
    team_ref: String,
}

fn create(server: &Server) -> Team {
    let (status, created) = server.post(None, "/v1/team/create", &json!({"team_name": "ops"}));
    assert_eq!(status, 200, "{created}");
    Team {
        credential: text(&created["result"], "credential"),
        team_ref: text(&created["result"], "team_ref"),
    }
}

type Files = Vec<(String, String)>;

fn push(server: &Server, team: &Team, files: &[(String, String)]) -> Value {
    let changes: Vec<Value> = files
        .iter()
        .map(|(path, content)| json!({"path": path, "content": content}))
        .collect();
    let body = json!({"team_ref": team.team_ref, "changes": changes});
    server.ok(&team.credential, "/v1/board/push", &body)
}

/// Everything a team's board has, read in pages from `after`; and whether the first answer said `reset`.
fn read(server: &Server, team: &Team, after: Option<&str>) -> (Files, String, bool) {
    let (mut files, mut after, mut reset) = (Files::new(), after.map(str::to_owned), None);
    loop {
        let body = json!({"team_ref": team.team_ref, "after": after});
        let page = server.ok(&team.credential, "/v1/board/changes", &body);
        reset.get_or_insert(page["reset"] == true);
        for change in page["changes"].as_array().unwrap() {
            files.push((text(change, "path"), text(change, "content")));
        }
        after = Some(text(&page, "cursor"));
        if page["more"] == false {
            return (files, after.unwrap(), reset.unwrap());
        }
    }
}

fn file(n: usize) -> (String, String) {
    // Every seventh is longer than an entry of the log.
    let content = "é\\n".repeat(if n % 7 == 3 { 40_000 } else { n % 100 });
    (
        format!("items/{:016x}/{n:09}-1767225600000-0000000a.json", n % 5),
        format!("{{\"n\":{n},\"text\":\"{content}\"}}"),
    )
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// A server that is killed while members push, again and again, has every change it answered for, each once and
/// as it was; and a snapshot every few records puts many of the kills inside one.
fn every_change_answered_for_survives(log: &str) {
    let scratch = Scratch::new(&format!("board-kills-{log}"));
    let mut arguments = log_arguments(log, &scratch);
    arguments.extend(["--snapshot-every".to_owned(), "3".to_owned()]);
    let mut server = Server::start(&scratch, &arguments);
    let team = Arc::new(create(&server));
    let mut answered = 0;
    for round in 0..8 {
        let authority = server.url.strip_prefix("http://").unwrap().to_owned();
        let done = Arc::new(AtomicUsize::new(answered));
        let pushing = {
            let (team, done) = (Arc::clone(&team), Arc::clone(&done));
            std::thread::spawn(move || {
                // One push after another, two changes in each, until the server is gone.
                loop {
                    let from = done.load(Ordering::SeqCst);
                    let changes: Vec<Value> = [file(from), file(from + 1)]
                        .iter()
                        .map(|(path, content)| json!({"path": path, "content": content}))
                        .collect();
                    let body = json!({"team_ref": team.team_ref, "changes": changes}).to_string();
                    let mut answer = Vec::new();
                    let asked = TcpStream::connect(&authority).and_then(|mut stream| {
                        stream.write_all(&request(
                            &authority,
                            Some(&team.credential),
                            "/v1/board/push",
                            &body,
                            &[],
                        ))?;
                        stream.read_to_end(&mut answer)
                    });
                    if asked.is_err() || !answer.ends_with(b"}\n") {
                        return;
                    }
                    assert_eq!(parse(&answer).0, 200);
                    done.store(from + 2, Ordering::SeqCst);
                }
            })
        };
        let enough = answered + 8 + round;
        let deadline = Instant::now() + Duration::from_secs(60);
        while done.load(Ordering::SeqCst) < enough {
            assert!(Instant::now() < deadline, "the pushes were too slow");
            std::thread::sleep(Duration::from_millis(1 + round as u64));
        }
        server.kill();
        pushing.join().unwrap();
        answered = done.load(Ordering::SeqCst);

        server = Server::start(&scratch, &arguments);
        let (files, _, _) = read(&server, &team, None);
        // The push that was under way may be in it, whole or its first change alone.
        assert!(
            (answered..=answered + 2).contains(&files.len()),
            "{answered} were answered for, and there are {}",
            files.len()
        );
        for (n, has) in files.iter().enumerate() {
            assert!(*has == file(n), "change {n} is not what was pushed");
        }
    }
    server.stop();
}

#[test]
fn every_change_answered_for_survives_a_kill_on_the_file_log() {
    every_change_answered_for_survives("file");
}

#[cfg(feature = "cavalry")]
#[test]
fn every_change_answered_for_survives_a_kill_on_the_cavalry_feed() {
    every_change_answered_for_survives("cavalry");
}

/// A server put back to an older copy of its disk does not recognise a cursor of later, says so, and has the whole
/// board again once a member's machine pushed what it has. A cursor from before the copy still stands.
#[test]
fn a_server_restored_from_an_older_copy_is_filled_again() {
    let scratch = Scratch::new("board-restored");
    let arguments = log_arguments("file", &scratch);
    let server = Server::start(&scratch, &arguments);
    let team = create(&server);
    let files: Files = (0..12).map(file).collect();
    push(&server, &team, &files[..5]);
    let (_, early, _) = read(&server, &team, None);
    server.stop();
    copy(&scratch.join("data"), &scratch.join("copy"));
    let server = Server::start(&scratch, &arguments);
    push(&server, &team, &files[5..]);
    let (all, late, _) = read(&server, &team, Some(&early));
    assert_eq!(all, files[5..]);
    server.kill();

    std::fs::rename(scratch.join("data"), scratch.join("lost")).unwrap();
    std::fs::rename(scratch.join("copy"), scratch.join("data")).unwrap();
    let server = Server::start(&scratch, &arguments);
    // The cursor says that the server has what came before it, and nothing of what was pushed after: a caller goes by
    // what it read, and pushes the rest again (the contract's section 3d).
    assert_eq!(read(&server, &team, Some(&early)), (vec![], early, false));
    let (has, _, reset) = read(&server, &team, Some(&late));
    assert!(reset && has == files[..5]);
    // Another change came to the restored server first, so its later positions are others than they were.
    let new = file(40);
    push(&server, &team, std::slice::from_ref(&new));
    let answer = push(&server, &team, &files);
    assert_eq!(answer["known"].as_array().unwrap().len(), 5);
    assert_eq!(answer["accepted"].as_array().unwrap().len(), 7);
    let (has, _, reset) = read(&server, &team, Some(&late));
    assert!(reset && has == [&files[..5], &[new], &files[5..]].concat());
    server.stop();
}

/// The boards the two copies of the rules are held to, each pushed whole to one team and, backwards and in halves
/// that overlap, to another: the server hands on what it was given, and of its own the files of the people alone, and
/// both make one board.
#[test]
fn a_board_that_arrives_in_halves_ends_as_one_that_arrives_whole() {
    let scratch = Scratch::new("board-halves");
    let server = Server::start(&scratch, &log_arguments("file", &scratch));
    let boards =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../internal/harness/workitem/testdata/boards");
    let mut held = 0;
    for entry in std::fs::read_dir(boards).unwrap() {
        let case: Value = serde_json::from_slice(&std::fs::read(entry.unwrap().path()).unwrap()).unwrap();
        // The files a member's machine pushes as they are, first of one name first.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        for source in case["files"].as_array().into_iter().flatten() {
            if let (Some(path), Some(text)) = (source["path"].as_str(), source["text"].as_str()) {
                files.entry(path.to_owned()).or_insert(text.to_owned());
            }
        }
        let files: Files = files.into_iter().collect();
        let (one, other) = (create(&server), create(&server));
        for some in files.chunks(400) {
            push(&server, &one, some);
        }
        let backwards: Files = files.iter().rev().cloned().collect();
        let half = backwards.len() / 2;
        for some in [&backwards[half..], &backwards[..(half + 3).min(files.len())]] {
            for some in some.chunks(400) {
                push(&server, &other, some);
            }
        }
        // Who the labels are is each team's own: another team has other ids for them.
        let given = |team: &Team| -> Files {
            let theirs = read(&server, team, None).0.into_iter();
            theirs
                .filter(|file| files.contains(file) || !file.0.starts_with("people/"))
                .collect()
        };
        let (whole, halves) = (given(&one), given(&other));
        let folded = |files: &Files| {
            let board = Board::of(files.iter().map(|(path, text)| (path.as_str(), text.as_bytes())));
            format!("{board:?}")
        };
        assert_eq!(folded(&whole), folded(&halves), "{}", case["rule"]);
        // Nothing is in either that was not pushed.
        assert!(whole.iter().all(|file| files.contains(file)));
        let (mut a, mut b) = (whole, halves);
        a.sort();
        b.sort();
        assert!(a == b, "{}", case["rule"]);
        held += usize::from(a.len() > 1);
    }
    assert!(held > 30, "{held} boards");
    server.stop();
}

/// A removed team's board is gone with it, and another team under the same reference has none of it. The server
/// goes on, and starts again, on every log.
#[test]
fn a_removed_team_takes_its_board_with_it() {
    let scratch = Scratch::new("board-removed");
    let mut arguments = log_arguments("file", &scratch);
    arguments.extend(["--snapshot-every".to_owned(), "2".to_owned()]);
    let server = Server::start(&scratch, &arguments);
    let (gone, kept) = (create(&server), create(&server));
    push(&server, &gone, &[file(1), file(2)]);
    push(&server, &kept, &[file(3)]);
    server.stop();
    let (status, said) = remove_team(&scratch.join("data"), &arguments, &gone.team_ref);
    assert_eq!(status, Some(0), "{said}");
    let server = Server::start(&scratch, &arguments);
    let body = json!({"team_ref": gone.team_ref});
    assert_eq!(
        server.post(Some(&gone.credential), "/v1/board/changes", &body).0,
        403
    );
    for n in 4..16 {
        push(&server, &kept, &[file(n)]);
    }
    assert_eq!(read(&server, &kept, None).0, (3..16).map(file).collect::<Files>());
    let files = std::fs::read_dir(scratch.join("data").join("boards"))
        .unwrap()
        .count();
    assert_eq!(files, 1);
    server.stop();
}

/// Sends one request on a connection and reads its answer by its length: the head and the envelope.
fn on(stream: &mut TcpStream, bytes: &[u8]) -> std::io::Result<(String, Value)> {
    stream.write_all(bytes)?;
    let (mut head, mut byte) = (Vec::new(), [0]);
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length: "))
        .unwrap()
        .parse()
        .unwrap();
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    Ok((head, serde_json::from_slice(&body).unwrap()))
}

/// Whether the other side closed the connection, waiting for it for as long as `patience`.
fn closed(stream: &mut TcpStream, patience: Duration) -> bool {
    stream.set_read_timeout(Some(patience)).unwrap();
    matches!(stream.read(&mut [0]), Ok(0))
}

/// A connection is kept after a receive and after the two requests of a board, whatever they are answered, and
/// closed after every other request: one that is sent again there is made twice.
#[test]
fn a_connection_is_kept_only_where_a_repeat_does_no_harm() {
    let scratch = Scratch::new("board-connections");
    let server = Server::start(&scratch, &log_arguments("file", &scratch));
    let team = create(&server);
    let registration = json!({
        "team_ref": team.team_ref, "harness": "test", "harness_version": "1", "session_name": "a", "activity": "busy",
        "inbound": "accept",
    });
    let session = text(
        &server.ok(&team.credential, "/v1/session/register", &registration),
        "session_id",
    );
    let authority = server.url.strip_prefix("http://").unwrap();
    let ask = |path: &str, body: &Value| {
        // `keep-alive` is what every HTTP/1.1 client means by saying nothing.
        let headers = [("Connection", "keep-alive")];
        request(
            authority,
            Some(&team.credential),
            path,
            &body.to_string(),
            &headers,
        )
    };
    let kept = [
        (
            "/v1/board/push",
            json!({"team_ref": team.team_ref, "changes": [{"path": "x", "content": "{}"}]}),
        ),
        ("/v1/board/changes", json!({"team_ref": team.team_ref})),
        ("/v1/message/receive", json!({"session_id": session})),
        ("/v1/board/changes", json!({"team_ref": "another"})),
        ("/v1/board/push", json!({})),
    ];
    let wrote = server.wrote();
    let mut stream = wrote.or_said("a connection", TcpStream::connect(authority));
    for _ in 0..3 {
        for (path, body) in &kept {
            let (head, _) = wrote.or_said(path, on(&mut stream, &ask(path, body)));
            assert!(!head.contains("connection: close"), "{path}: {head}");
        }
    }
    // A kept connection that is not used is closed after a minute: one that ends sooner was not kept.
    let sooner = Duration::from_secs(50);
    // Every path of the contract but those three, whatever it is answered: the next request finds it closed.
    for path in [
        "/v1/info",
        "/v1/team/create",
        "/v1/team/join",
        "/v1/team/leave",
        "/v1/team/members",
        "/v1/team/rotate-secret",
        "/v1/team/revoke-member",
        "/v1/team/transfer",
        "/v1/team/take-in",
        "/v1/team/open-move",
        "/v1/team/close-move",
        "/v1/team/move",
        "/v1/team/moved",
        "/v1/session/register",
        "/v1/session/heartbeat",
        "/v1/session/list",
        "/v1/session/close",
        "/v1/message/send",
        "/v1/message/ack",
        "/v1/credential/revoke-nothing",
    ] {
        let mut stream = wrote.or_said(path, TcpStream::connect(authority));
        wrote.or_said(path, on(&mut stream, &ask("/v1/board/changes", &kept[1].1)));
        let (head, _) = wrote.or_said(path, on(&mut stream, &ask(path, &json!({}))));
        assert!(head.contains("connection: close"), "{path}: {head}");
        assert!(closed(&mut stream, sooner), "{path}");
    }

    // A stop ends, and the connection with it, though that one is kept and says nothing.
    let from = Instant::now();
    server.stop();
    assert!(from.elapsed() < sooner, "{:?}", from.elapsed());
    assert!(closed(&mut stream, sooner));
}
