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
    let deadline = Instant::now() + Duration::from_secs(30);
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
