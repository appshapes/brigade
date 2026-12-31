//! The Microsoft Teams gateway over HTTP: Microsoft's requests to the server, and the server's to a stand-in for it.
//!
//! Each refusal has its test beside the code that makes it (`gateway/msteams_in.rs`). These hold that the server that
//! is shipped meets them, and that what it learned is there after a power cut.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rsa::PublicKeyComponents;
use ring::signature::KeyPair;
use serde_json::{Value, json};

#[allow(dead_code, reason = "shared with tests that need more of it")]
mod common;
#[allow(dead_code, reason = "shared with the app's tests")]
#[path = "common/door.rs"]
mod door;
#[allow(dead_code, reason = "shared with the gateways' tests")]
#[path = "common/standin.rs"]
mod standin;

use common::{Scratch, Server, log_arguments, text};
use standin::{Asked, Said, StandIn};

const APP_ID: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const DIRECTORY: &str = "dddddddd-0000-4000-8000-000000000002";
const DANA: &str = "dada0000-0000-4000-8000-000000000003";
const APP_SECRET: &str = "fake~app-secret-MUST-NOT-LEAK";
const BOT_TOKEN: &str = "fake-bot-token-MUST-NOT-LEAK";

fn microsoft(asked: &Asked) -> Said {
    let named = asked.named();
    if named == "GET /metadata" {
        let host = asked.header("host").unwrap_or_default();
        return Said::json(200, &json!({"jwks_uri": format!("http://{host}/keys")}));
    }
    if named == "GET /keys" {
        let public = PublicKeyComponents::<Vec<u8>>::from(door::key("signing-key.der").public_key());
        let (n, e) = (URL_SAFE_NO_PAD.encode(public.n), URL_SAFE_NO_PAD.encode(public.e));
        let key = json!({"kid": "k1", "kty": "RSA", "n": n, "e": e, "endorsements": ["msteams"]});
        return Said::json(200, &json!({"keys": [key]}));
    }
    if named.ends_with("/oauth2/v2.0/token") {
        return Said::json(200, &json!({"access_token": BOT_TOKEN, "expires_in": 3600}));
    }
    if named.contains("/members/") {
        return Said::json(
            200,
            &json!({"id": "29:dana", "aadObjectId": DANA, "email": "dana@example.com"}),
        );
    }
    Said::json(200, &json!({"id": "1700000000100"}))
}

fn put(scratch: &Scratch, name: &str, content: &str) -> String {
    let path = scratch.path(name);
    std::fs::write(&path, content).unwrap();
    path.display().to_string()
}

/// Everything the server keeps, one file after the other.
fn everything_under(folder: &Path) -> Vec<u8> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(everything_under(&path));
        } else {
            all.extend(std::fs::read(&path).unwrap_or_default());
        }
    }
    all
}

fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(Instant::now() < deadline, "waited for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The bodies of the messages posted in chats so far, once there are `count`.
fn posts(api: &StandIn, count: usize) -> Vec<Value> {
    until("the posts", || {
        let asked = api.asked();
        let posts = asked
            .iter()
            .filter(|asked| asked.named().ends_with("/activities"));
        let posts: Vec<Value> = posts.map(Asked::json).collect();
        (posts.len() >= count).then_some(posts)
    })
}

#[test]
fn who_adds_the_app_is_written_to_also_after_a_power_cut_and_a_request_nobody_signed_is_refused() {
    let scratch = Scratch::new("msteams");
    let mut arguments = log_arguments("file", &scratch);
    let server = Server::start(&scratch, &arguments);
    assert_eq!(server.post(None, "/gateway/msteams", &json!({})).0, 404);
    let (status, created) = server.post(
        None,
        "/v1/team/create",
        &json!({"team_name": "ops", "human_label": "alice@example.com"}),
    );
    assert_eq!(status, 200, "{created}");
    let created = &created["result"];
    let (team_ref, credential) = (text(created, "team_ref"), text(created, "credential"));
    server.stop();

    let api = StandIn::start(microsoft);
    let configuration = json!({"msteams": {
        "app_id": APP_ID,
        "app_secret_file": put(&scratch, "app.secret", APP_SECRET),
        "directory": DIRECTORY,
        "stand_in": api.url,
        "teams": [{"join_secret_file": put(&scratch, "ops.secret", &text(created, "join_secret"))}],
    }});
    let file = put(&scratch, "gateways.json", &configuration.to_string());
    arguments.extend(["--gateway-config".to_owned(), file]);
    let server = Server::start(&scratch, &arguments);
    let session = server.ok(
        &credential,
        "/v1/session/register",
        &json!({"team_ref": team_ref, "harness": "claude-code", "harness_version": "2.1.0",
                "session_name": "payments-api", "activity": "busy", "inbound": "accept", "lease_seconds": 600}),
    );
    let session = text(&session, "session_id");
    let gateway = until("the gateway's session", || {
        let roster = server.ok(&credential, "/v1/session/list", &json!({"team_ref": team_ref}));
        let rows = roster["sessions"].as_array().unwrap().clone();
        let row = rows
            .iter()
            .find(|row| row["harness"] == json!("gateway-msteams"))?;
        assert_eq!(row["session_name"], json!("teams-gateway"));
        Some(text(row, "session_id"))
    });

    let service = format!("{}/amer/", api.url);
    let added = json!({
        "type": "installationUpdate", "action": "add", "channelId": "msteams", "serviceUrl": service,
        "from": {"id": "29:dana", "name": "Dana Reed", "aadObjectId": DANA},
        "conversation": {"id": "a:chat", "conversationType": "personal"},
        "channelData": {"tenant": {"id": DIRECTORY}},
    });
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let claims = json!({"iss": "https://api.botframework.com", "aud": APP_ID, "nbf": now, "exp": now + 3600,
                        "serviceurl": service});
    let forged = door::token(&door::key("another-key.der"), &claims);
    for token in [None, Some(credential.as_str()), Some(&forged)] {
        assert_eq!(server.post(token, "/gateway/msteams", &added).0, 401);
    }
    let signed = door::token(&door::key("signing-key.der"), &claims);
    assert_eq!(server.post(Some(&signed), "/gateway/msteams", &added).0, 200);

    let send = |server: &Server, body: &str, key: &str| {
        server.ok(
            &credential,
            "/v1/message/send",
            &json!({"sender_session_id": session, "recipient_session_id": gateway, "body": body,
                    "idempotency_key": key}),
        )
    };
    send(
        &server,
        "to: dana@example.com\n\nThe fix is on the test site.",
        "first",
    );
    let both = posts(&api, 2);
    // The greeting waits a moment for all that Microsoft says of who came.
    for words in ["This is Brigade.", "The fix is on the test site."] {
        assert!(
            both.iter().any(|post| text(post, "text").contains(words)),
            "{words}"
        );
    }
    // One that is killed between a post and its row posts it once more: this is about what comes after both.
    let file = scratch.path("data").join("gateway/msteams.json");
    until("the row of the first post", || {
        let kept = std::fs::read_to_string(&file).unwrap();
        kept.contains("1700000000100").then_some(())
    });
    let answer = json!({
        "type": "message", "id": "1700000000150", "channelId": "msteams", "serviceUrl": service,
        "textFormat": "plain", "text": "<quoted messageId=\"1700000000100\"/>\nIt works in Safari now.",
        "entities": [{"type": "quotedReply", "quotedReply": {"messageId": "1700000000100"}}],
        "from": {"id": "29:dana", "name": "Dana Reed", "aadObjectId": DANA},
        "conversation": {"id": "a:chat", "conversationType": "personal"},
        "channelData": {"tenant": {"id": DIRECTORY}, "chat": {"id": "19:dana@unq.gbl.spaces"},
                        "replyChain": {"id": "1700000000150"}},
    });
    for token in [None, Some(&forged)] {
        assert_eq!(
            server
                .post(token.map(String::as_str), "/gateway/msteams", &answer)
                .0,
            401
        );
    }
    assert_eq!(server.post(Some(&signed), "/gateway/msteams", &answer).0, 200);
    let inbox = server.ok(
        &credential,
        "/v1/message/receive",
        &json!({"session_id": session}),
    );
    let inbox = inbox["messages"].as_array().unwrap();
    assert_eq!(inbox.len(), 1);
    assert!(text(&inbox[0], "body").contains("It works in Safari now."));

    // What people write to each other in a channel is dropped, and neither the log nor any file has a word of it, nor who wrote
    // it, nor where.
    let asked = api.asked().len();
    let in_a_channel = json!({
        "type": "message", "id": "1700000000777", "channelId": "msteams", "serviceUrl": service,
        "text": "WORDS-FOR-NOBODY-HERE",
        "from": {"id": "29:WRITER-FOR-NOBODY", "name": "Lee Marsh", "aadObjectId": "1ee00000-0000-4000-8000-00000000000e"},
        "conversation": {"id": "19:CHANNEL-FOR-NOBODY@thread.tacv2;messageid=1700000000777", "conversationType": "channel"},
        "channelData": {"tenant": {"id": DIRECTORY}, "team": {"id": "19:TEAM-FOR-NOBODY@thread.tacv2"},
                        "channel": {"id": "19:CHANNEL-FOR-NOBODY@thread.tacv2"}},
    });
    assert_eq!(
        server.post(Some(&signed), "/gateway/msteams", &in_a_channel).0,
        200
    );
    assert_eq!(api.asked().len(), asked);

    server.kill();
    let kept = everything_under(&scratch.path("data"));
    let logged = std::fs::read(scratch.path("stderr")).unwrap();
    let has = |all: &[u8], words: &str| all.windows(words.len()).any(|part| part == words.as_bytes());
    // The search finds what is there.
    assert!(has(&kept, "1700000000100"));
    for words in ["FOR-NOBODY", "Lee Marsh", "1ee00000-0000", "1700000000777"] {
        assert!(!has(&kept, words) && !has(&logged, words), "{words}");
    }
    let server = Server::start(&scratch, &arguments);
    send(&server, "to: dana@example.com\n\nAnd it is live.", "second");
    let all = posts(&api, 3);
    assert_eq!(all.len(), 3);
    assert!(text(&all[2], "text").contains("And it is live."));

    let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
    let kept = std::fs::read_to_string(scratch.path("data").join("gateway/msteams.json")).unwrap();
    for secret in [APP_SECRET, BOT_TOKEN] {
        assert!(!said.contains(secret) && !kept.contains(secret));
    }
    server.stop();
}

/// The owner's condition of work item 748: what the Teams gateway kept of a person goes thirty days after it was turned
/// off, and nothing else of that person in Brigade changes, also for one who is reached on Slack as well.
#[test]
fn a_person_on_slack_and_teams_loses_the_teams_chat_alone_when_that_gateway_has_been_off_for_thirty_days() {
    let scratch = Scratch::new("msteams-off");
    let plain = log_arguments("file", &scratch);
    let server = Server::start(&scratch, &plain);
    let (_, created) = server.post(
        None,
        "/v1/team/create",
        &json!({"team_name": "ops", "human_label": "dana@example.com"}),
    );
    let created = &created["result"];
    let (team_ref, credential) = (text(created, "team_ref"), text(created, "credential"));
    server.stop();

    let (teams, slack) = (StandIn::start(microsoft), StandIn::start(standin::slack));
    let join = json!([{"join_secret_file": put(&scratch, "ops.secret", &text(created, "join_secret"))}]);
    let on_slack = json!({
        "bot_token_file": put(&scratch, "bot.token", "xoxb-FAKE"),
        "signing_secret_file": put(&scratch, "signing.secret", "fake-signing-secret-MUST-NOT-LEAK"),
        "api": format!("{}/api", slack.url), "teams": join,
    });
    let on_teams = json!({
        "app_id": APP_ID, "app_secret_file": put(&scratch, "app.secret", APP_SECRET), "directory": DIRECTORY,
        "stand_in": teams.url, "teams": join,
    });
    let with = |name: &str, configuration: Value| {
        let mut arguments = plain.clone();
        arguments.extend([
            "--gateway-config".to_owned(),
            put(&scratch, name, &configuration.to_string()),
        ]);
        arguments
    };
    let both = with("both.json", json!({"slack": on_slack, "msteams": on_teams}));
    let slack_alone = with("slack.json", json!({"slack": on_slack}));
    let state = |name: &str| -> Value {
        serde_json::from_slice(&std::fs::read(scratch.path("data").join("gateway").join(name)).unwrap())
            .unwrap()
    };
    let roster = |server: &Server| {
        let roster = server.ok(
            &credential,
            "/v1/session/list",
            &json!({"team_ref": team_ref, "include_offline": true}),
        );
        roster["sessions"].as_array().unwrap().clone()
    };
    let gateways = |server: &Server, harness: &str| -> Vec<String> {
        let rows = roster(server);
        let rows = rows.iter().filter(|row| row["harness"] == json!(harness));
        rows.map(|row| text(row, "session_id")).collect()
    };
    let board = |server: &Server| {
        let read = json!({"team_ref": team_ref, "after": null});
        server.ok(&credential, "/v1/board/changes", &read)["changes"].clone()
    };

    let server = Server::start(&scratch, &both);
    let register = |name: &str| {
        let session = server.ok(
            &credential,
            "/v1/session/register",
            &json!({"team_ref": team_ref, "harness": "claude-code", "harness_version": "2.1.0", "session_name": name,
                    "activity": "busy", "inbound": "accept", "lease_seconds": 600}),
        );
        text(&session, "session_id")
    };
    let (writer, reader) = (register("payments-api"), register("web-app"));
    let send = |server: &Server, to: &str, body: &str| {
        let body = json!({"sender_session_id": writer, "recipient_session_id": to, "body": body, "idempotency_key": body});
        server.ok(&credential, "/v1/message/send", &body);
    };
    // Dana is on the board, and a work item is hers; a message waits for one of her sessions.
    let of_the_board = [
        ("people/00000000000000d1/000000001-1767225601000-00000001.json",
         r#"{"v":1,"item":"00000000000000d1","seq":1,"at":"2026-01-01T00:00:01Z","by":"dana@example.com","person":{"name":"Dana","labels":[{"label":"dana@example.com"}]}}"#),
        ("items/0000000000000001/000000001-1767225603000-00000003.json",
         r#"{"v":1,"item":"0000000000000001","seq":1,"at":"2026-01-01T00:00:03Z","by":"dana@example.com","set":{"number":1,"title":"The export","list":"todo","assignee":"dana@example.com"}}"#),
    ]
    .map(|(path, content)| json!({"path": path, "content": content}));
    server.ok(
        &credential,
        "/v1/board/push",
        &json!({"team_ref": team_ref, "changes": of_the_board}),
    );
    send(&server, &reader, "The export is ready for you.");

    // She adds the app in Teams, and a session writes to her there and on Slack.
    let service = format!("{}/amer/", teams.url);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let claims = json!({"iss": "https://api.botframework.com", "aud": APP_ID, "nbf": now, "exp": now + 3600,
                        "serviceurl": service});
    let signed = door::token(&door::key("signing-key.der"), &claims);
    let adds = |server: &Server| {
        let added = json!({
            "type": "installationUpdate", "action": "add", "channelId": "msteams", "serviceUrl": service,
            "from": {"id": "29:dana", "name": "Dana Reed", "aadObjectId": DANA},
            "conversation": {"id": "a:chat", "conversationType": "personal"},
            "channelData": {"tenant": {"id": DIRECTORY}},
        });
        assert_eq!(server.post(Some(&signed), "/gateway/msteams", &added).0, 200);
    };
    adds(&server);
    let in_teams = until("the Teams gateway", || {
        gateways(&server, "gateway-msteams").first().cloned()
    });
    let in_slack = until("the Slack gateway", || {
        gateways(&server, "gateway-slack").first().cloned()
    });
    send(&server, &in_teams, "to: dana@example.com\n\nHello in Teams.");
    send(&server, &in_slack, "to: dana@example.com\n\nHello on Slack.");
    // The greeting and the message.
    let before = posts(&teams, 2).len();
    let rows = |name: &str| state(name)["threads"].as_array().map_or(0, Vec::len);
    until("both messages' rows", || {
        let there = ["state.json", "msteams.json"]
            .iter()
            .all(|name| scratch.path("data").join("gateway").join(name).exists() && rows(name) == 1);
        there.then_some(())
    });
    let (membership, on_slack_before, board_before) = (
        state("msteams.json")["memberships"].clone(),
        state("state.json"),
        board(&server),
    );
    let written = board_before.to_string();
    assert!(written.contains("The export") && written.contains("people/00000000000000d1"));
    let who = |server: &Server| {
        let rows = roster(server);
        let rows = rows.iter().map(|row| {
            ["session_id", "session_name", "human_label", "principal_ref"].map(|at| row[at].clone())
        });
        let mut rows: Vec<String> = rows.map(|row| json!(row).to_string()).collect();
        rows.sort();
        rows
    };
    let who_before = who(&server);
    server.stop();

    // The Teams gateway is turned off: everything stays, and the day is written down.
    let server = Server::start(&scratch, &slack_alone);
    let mut off = until("the day it was turned off", || {
        let kept = state("msteams.json");
        kept["off_since"].is_number().then_some(kept)
    });
    assert!(off.to_string().contains("dana@example.com"));
    // A session writes to the gateway that is off: the message waits.
    send(
        &server,
        &in_teams,
        "to: dana@example.com\n\nHello again in Teams.",
    );
    server.stop();

    // Thirty days later: everything in the file is that much older.
    let earlier = |at: &mut Value| *at = json!(at.as_i64().unwrap() - 30 * 24 * 60 * 60 * 1_000_000_000);
    earlier(&mut off["off_since"]);
    for (rows, at) in [
        ("threads", "created_at"),
        ("received", "at"),
        ("places", "looked_up_at"),
    ] {
        for row in off[rows].as_array_mut().unwrap() {
            earlier(&mut row[at]);
        }
    }
    put(&scratch, "data/gateway/msteams.json", &off.to_string());
    let server = Server::start(&scratch, &slack_alone);
    let said = until("what it kept to go", || {
        let said = std::fs::read_to_string(scratch.path("stderr")).unwrap();
        said.contains("(people: 1, Teams teams: 0)").then_some(said)
    });
    assert!(!said.contains("Dana Reed"));
    assert_eq!(
        state("msteams.json"),
        json!({"format": 1, "memberships": membership, "threads": [], "received": []})
    );

    // The board has everything as it was, and one line more: that this gateway is there no more.
    let mut board_now = board(&server);
    let ended = board_now.as_array_mut().unwrap().pop().unwrap()["content"].to_string();
    assert!(
        ended.contains("Microsoft Teams") && ended.contains(r#"\"ended\":true"#),
        "{ended}"
    );
    assert_eq!(board_now, board_before);
    assert_eq!(who(&server), who_before);
    assert_eq!(state("state.json"), on_slack_before);
    let inbox = server.ok(&credential, "/v1/message/receive", &json!({"session_id": reader}));
    assert_eq!(
        inbox["messages"][0]["body"],
        json!("The export is ready for you.")
    );
    send(&server, &in_slack, "to: dana@example.com\n\nStill on Slack.");
    until("the second message on Slack", || {
        (rows("state.json") == 2).then_some(())
    });
    server.stop();

    // Turned on again it is the member it was, with its session and what waited there. Whoever wrote that is told that Dana
    // does not have the app; she adds it again, and is written to.
    let server = Server::start(&scratch, &both);
    assert_eq!(
        gateways(&server, "gateway-msteams"),
        std::slice::from_ref(&in_teams)
    );
    let told = until("the note to the writer", || {
        let inbox = server.ok(&credential, "/v1/message/receive", &json!({"session_id": writer}));
        inbox["messages"].as_array().unwrap().first().cloned()
    });
    assert_eq!(told["sender"]["session_id"], json!(in_teams), "{told}");
    adds(&server);
    send(&server, &in_teams, "to: dana@example.com\n\nAnd here you are.");
    let all = posts(&teams, before + 2);
    assert!(
        all[before..]
            .iter()
            .any(|post| text(post, "text").contains("And here you are."))
    );
    assert_eq!(who(&server), who_before);
    server.stop();
}
