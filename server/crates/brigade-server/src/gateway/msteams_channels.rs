//! Microsoft Teams' channels, whole: what the endpoint does with a message of one, and the turn with one for one, against the
//! stand-in for Microsoft's services.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::endpoint::{self, Received, Route};
use super::msteams::Waits;
use super::standin::{Asked, Said, StandIn};
use super::state::{Kind, Team};
use super::testing::{APP_ID, CHECKOUT, DANA, DIRECTORY, ENGINEERING, World, microsoft};
use crate::jwt::testing::{key, token};
use crate::note;

const OUTSIDE: &str = "19:outside@thread.tacv2";

/// Sends the endpoint one request of Microsoft's, and answers what it said.
async fn sent(world: &World, api: &StandIn, body: &Value) -> String {
    let now = note::now().0 / 1_000_000_000;
    let claims = json!({"iss": "https://api.botframework.com", "aud": APP_ID, "nbf": now - 10, "exp": now + 3600,
                        "serviceurl": format!("{}/amer/", api.url)});
    let header = json!({"alg": "RS256", "typ": "JWT", "kid": "k1"});
    let bearer = format!("Bearer {}", token(&key("signing-key.der"), &header, &claims));
    let received = Received {
        method: "POST".to_owned(),
        path: "/gateway/msteams".to_owned(),
        headers: vec![("authorization".to_owned(), bearer)],
        body: body.to_string(),
    };
    let answer = endpoint::answer(&world.gateways, Route::MsTeams, &received).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    answer.body
}

/// Something of the team Engineering, by Dana.
fn of_the_team(api: &StandIn, kind: &str) -> Value {
    json!({
        "type": kind, "id": "f:1", "channelId": "msteams", "serviceUrl": format!("{}/amer/", api.url),
        "from": {"id": "29:dana", "aadObjectId": DANA, "name": "Dana Reed"},
        "recipient": {"id": format!("28:{APP_ID}"), "name": "Brigade"},
        "conversation": {"id": ENGINEERING, "conversationType": "channel", "tenantId": DIRECTORY},
        "channelData": {"tenant": {"id": DIRECTORY}, "team": {"id": ENGINEERING}},
    })
}

fn added(api: &StandIn) -> Value {
    let mut added = of_the_team(api, "conversationUpdate");
    added["membersAdded"] = json!([{"id": format!("28:{APP_ID}")}]);
    added
}

/// What Dana writes in a channel. `root` is the thread's first message, her own message's id where it starts one.
fn wrote(api: &StandIn, channel: &str, id: &str, root: &str, text: &str) -> Value {
    let mut message = of_the_team(api, "message");
    message["id"] = json!(id);
    message["text"] = json!(text);
    message["conversation"]["id"] = json!(format!("{channel};messageid={root}"));
    message["channelData"]["channel"] = json!({"id": channel});
    if text.contains("<at>Brigade</at>") {
        message["entities"] = json!([{"type": "mention", "text": "<at>Brigade</at>",
                                      "mentioned": {"id": format!("28:{APP_ID}"), "name": "Brigade"}}]);
    }
    message
}

/// What Microsoft was asked since `from`, each by its method with its whole target, and its body, without what the bot's token takes.
fn asked(api: &StandIn, from: usize) -> Vec<(String, Value)> {
    let is_a_token = |asked: &Asked| asked.named().ends_with("/token");
    let of_microsoft = |asked: &Asked| matches!(asked.named().as_str(), "GET /metadata" | "GET /keys");
    api.asked()
        .into_iter()
        .skip(from)
        .filter(|asked| !is_a_token(asked) && !of_microsoft(asked))
        .map(|asked| {
            let body = serde_json::from_str(asked.body()).unwrap_or(Value::Null);
            // The query says whether one person alone sees a post, and a name leaves it out.
            let named = asked.named();
            let method = named.split(' ').next().unwrap();
            (format!("{method} {}", asked.target()), body)
        })
        .collect()
}

/// [`asked`], but for the posts and the arrows alone.
fn done(api: &StandIn, from: usize) -> Vec<(String, Value)> {
    let mut asked = asked(api, from);
    asked.retain(|(named, _)| !named.starts_with("GET "));
    asked
}

const IN_CHECKOUT: &str = "/amer/v3/conversations/19%3Acheckout%40thread.tacv2";
const ALONE: &str = "?isTargetedActivity=true";

async fn teams(world: &World) -> Vec<Team> {
    let msteams = world.gateways.msteams.as_ref().unwrap();
    msteams.store.lock().await.teams().to_vec()
}

fn file(world: &World) -> String {
    std::fs::read_to_string(world.data.join("gateway/msteams.json")).unwrap()
}

/// A world in which the team has the app and was greeted.
async fn with_engineering(name: &str, api: &StandIn) -> World {
    let mut world = World::with_msteams(name, api).await;
    engineering_comes(&mut world, api).await;
    world
}

/// The team adds the app, and is greeted.
async fn engineering_comes(world: &mut World, api: &StandIn) {
    sent(world, api, &added(api)).await;
    world.pass().await;
    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    world.pass().await;
}

async fn session_writes(world: &mut World, body: &str, reply_to: Option<&str>) -> String {
    let gateway = world.gateway(Kind::MsTeams).await.session_id;
    let message = world.ops.send(&gateway, body, "", reply_to).await;
    world.pass().await;
    message
}

/// Why the last message of the session was not delivered.
async fn told(world: &World) -> String {
    let inbox = world.ops.inbox().await;
    inbox.last().unwrap()["body"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_team_that_adds_the_app_is_read_and_greeted_once_and_let_go_of_when_it_takes_it_away() {
    let api = StandIn::start(microsoft);
    let mut world = World::with_msteams("channels-adds", &api).await;
    let from = api.asked().len();
    // Microsoft tells it twice, and the endpoint waits for nobody.
    sent(&world, &api, &added(&api)).await;
    let mut installed = of_the_team(&api, "installationUpdate");
    installed["action"] = json!("add");
    sent(&world, &api, &installed).await;
    assert!(asked(&api, from).is_empty());

    world.pass().await;
    let known = teams(&world).await;
    let channels = |team: &Team| -> Vec<String> {
        team.channels
            .iter()
            .map(|channel| team.name_of(channel))
            .collect()
    };
    assert_eq!(known.len(), 1);
    assert_eq!(
        channels(&known[0]),
        [
            "#Engineering/General",
            "#Engineering/Checkout",
            "#Engineering/Outside"
        ]
    );
    assert!(done(&api, from).is_empty());

    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    world.pass().await;
    world.pass().await;
    let greetings = done(&api, from);
    assert_eq!(greetings.len(), 1);
    let (named, greeting) = &greetings[0];
    assert_eq!(
        named,
        "POST /amer/v3/conversations/19%3Aengineering%40thread.tacv2/activities"
    );
    let text = greeting["text"].as_str().unwrap();
    assert!(text.starts_with("<at>Dana Reed</at> added Brigade."), "{text}");
    assert_eq!(greeting["entities"][0]["mentioned"]["id"], "29:dana");
    // Who added it is not kept once they were named.
    assert!(!file(&world).contains("29:dana"));

    // A channel that came is read, and the team's are read again.
    let mut created = of_the_team(&api, "conversationUpdate");
    created["channelData"]["eventType"] = json!("channelCreated");
    sent(&world, &api, &created).await;
    assert!(teams(&world).await[0].listed_at.is_none());

    let mut gone = of_the_team(&api, "installationUpdate");
    gone["action"] = json!("remove");
    sent(&world, &api, &gone).await;
    assert!(teams(&world).await.is_empty());
    assert!(!file(&world).contains("Engineering"));
}

#[tokio::test]
async fn an_answer_in_a_channels_thread_reaches_the_session_without_a_mention_and_its_answer_comes_there() {
    let api = StandIn::start(microsoft);
    let mut world = with_engineering("channels-answer", &api).await;
    let from = api.asked().len();
    let first = session_writes(
        &mut world,
        "to: #checkout\n\n@dana@example.com Does it work?",
        None,
    )
    .await;
    let posted = done(&api, from);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].0, format!("POST {IN_CHECKOUT}/activities"));
    let text = posted[0].1["text"].as_str().unwrap();
    assert!(
        text.contains("<br><br><at>Dana Reed</at> Does it work?"),
        "{text}"
    );
    assert!(text.contains("Reply in this thread to answer."), "{text}");
    assert_eq!(posted[0].1["entities"][0]["mentioned"]["id"], "29:dana");

    let from = api.asked().len();
    let answer = wrote(&api, CHECKOUT, "150", "1700000000100", "It works.");
    sent(&world, &api, &answer).await;
    // Microsoft delivers it again.
    assert!(sent(&world, &api, &answer).await.contains("duplicate"));
    assert_eq!(
        done(&api, from),
        [(
            format!("PUT {IN_CHECKOUT}/activities/150/reactions/27a1_blackrightwardsarrow"),
            Value::Null
        )]
    );
    let inbox = world.ops.inbox().await;
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0]["reply_to"], json!(first));
    let body = inbox[0]["body"].as_str().unwrap();
    assert!(
        body.starts_with(&format!(
            "Microsoft Teams message from Dana Reed ({DANA}, unverified name) in #Engineering/Checkout:\n\nIt works.\n\n"
        )),
        "{body}"
    );
    assert!(body.contains(&format!("\nchannel: {CHECKOUT}\n")), "{body}");

    let from = api.asked().len();
    let id = inbox[0]["message_id"].as_str().unwrap().to_owned();
    session_writes(&mut world, "Thank you.", Some(&id)).await;
    let posted = done(&api, from);
    assert_eq!(posted.len(), 1);
    assert_eq!(
        posted[0].0,
        format!("POST {IN_CHECKOUT}/replyChains/1700000000100")
    );
    assert!(
        !posted[0].1["text"]
            .as_str()
            .unwrap()
            .contains("Reply in this thread")
    );
}

#[tokio::test]
async fn a_channels_message_to_nobody_is_dropped_and_leaves_nothing_behind() {
    let api = StandIn::start(microsoft);
    let mut world = with_engineering("channels-drops", &api).await;
    session_writes(&mut world, "to: #Checkout\n\nDoes it work?", None).await;
    let (from, before) = (api.asked().len(), file(&world));
    for (id, root, text) in [
        ("201", "201", "WORDS-NOBODY-KEEPS"),
        ("202", "201", "WORDS-NOBODY-KEEPS"),
        ("203", "203", "to: payments-api\nWORDS-NOBODY-KEEPS"),
        ("204", "204", "sessions"),
    ] {
        let answer = sent(&world, &api, &wrote(&api, CHECKOUT, id, root, text)).await;
        assert!(answer.contains("ignored"), "{answer}");
        assert!(!answer.contains("WORDS"), "{answer}");
    }
    assert!(asked(&api, from).is_empty());
    assert_eq!(file(&world), before);
    let inbox = world.ops.inbox().await;
    assert!(inbox.is_empty(), "{inbox:?}");
}

#[tokio::test]
async fn what_is_answered_in_a_channel_its_writer_alone_sees() {
    let api = StandIn::start(microsoft);
    let world = with_engineering("channels-alone", &api).await;
    let mut n = 300;
    let mut answered = async |text: &str| {
        n += 1;
        let (id, from) = (n.to_string(), api.asked().len());
        sent(&world, &api, &wrote(&api, CHECKOUT, &id, &id, text)).await;
        let mut done = done(&api, from);
        let (named, body) = done.pop().unwrap();
        assert_eq!(named, format!("POST {IN_CHECKOUT}/replyChains/{id}{ALONE}"));
        assert_eq!(body["recipient"], json!({"id": "29:dana"}));
        (body["text"].as_str().unwrap().to_owned(), done.len())
    };
    let (list, _) = answered("<at>Brigade</at> sessions").await;
    assert!(
        list.contains("payments-api") && list.contains("mention Brigade with a first line"),
        "{list}"
    );
    let (refusal, _) = answered("<at>Brigade</at> to: login-fxi\nHello").await;
    assert!(
        refusal.contains("login-fxi") && refusal.contains("does not see a change"),
        "{refusal}"
    );
    let (refusal, _) = answered("<at>Brigade</at> Hello?").await;
    assert!(refusal.contains("it names no session"), "{refusal}");
    let inbox = world.ops.inbox().await;
    assert!(inbox.is_empty(), "{inbox:?}");

    // Who names a session that is there has the arrow, and reads which one it was.
    let (note, arrows) = answered("<at>Brigade</at> to: payments-api\nDoes the page need it?").await;
    assert_eq!(arrows, 1);
    assert!(note.starts_with("Sent to <b>payments-api</b>"), "{note}");
    assert!(
        note.ends_with(" Its answer comes in the thread of your message."),
        "{note}"
    );
    let inbox = world.ops.inbox().await;
    assert!(
        inbox[0]["body"]
            .as_str()
            .unwrap()
            .contains(":\n\nDoes the page need it?\n\n")
    );
}

/// What Dana writes to the bot after a slash, which nobody else in the channel sees.
fn unseen(api: &StandIn, channel: &str, id: &str, root: &str, text: &str) -> Value {
    let mut message = wrote(api, channel, id, root, text);
    message["recipient"]["isTargeted"] = json!(true);
    message
}

#[tokio::test]
async fn a_command_that_nobody_else_sees_is_answered_to_whoever_wrote_it_alone() {
    let api = StandIn::start(microsoft);
    let mut world = with_engineering("channels-command", &api).await;
    let of_checkout = format!("POST {IN_CHECKOUT}/activities{ALONE}");
    for (id, text, answer) in [
        ("701", "sessions", "payments-api"),
        ("702", "/sessions", "mention Brigade with a first line"),
        (
            "703",
            "help",
            "type <code>/</code> and choose <code>sessions</code>; you alone see the answer",
        ),
    ] {
        let from = api.asked().len();
        sent(&world, &api, &unseen(&api, CHECKOUT, id, id, text)).await;
        let told = done(&api, from);
        assert_eq!(told.len(), 1, "{told:?}");
        // It has no thread, so the answer stands below it, with its words above.
        assert_eq!(told[0].0, of_checkout);
        assert_eq!(told[0].1["recipient"], json!({"id": "29:dana"}));
        assert_eq!(
            told[0].1["entities"],
            json!([{"type": "targetedMessageInfo", "messageId": id}])
        );
        let words = told[0].1["text"].as_str().unwrap();
        assert!(words.contains(answer), "{words}");
    }
    // In a thread, the answer stands in it.
    session_writes(&mut world, "to: #checkout\n\nWhich of the two?", None).await;
    let from = api.asked().len();
    let message = unseen(&api, CHECKOUT, "704", "1700000000100", "sessions");
    sent(&world, &api, &message).await;
    let told = done(&api, from);
    assert_eq!(
        told[0].0,
        format!("POST {IN_CHECKOUT}/replyChains/1700000000100{ALONE}")
    );

    // Whatever else is written so goes to no session, in a session's thread neither: its answer would be seen by everybody.
    for (id, root, text) in [
        ("705", "705", "to: payments-api\nWORDS-NOBODY-KEEPS"),
        ("706", "706", "WORDS-NOBODY-KEEPS"),
        ("709", "709", "command: deploy\n\nWORDS-NOBODY-KEEPS"),
        ("707", "1700000000100", "WORDS-NOBODY-KEEPS"),
    ] {
        let from = api.asked().len();
        sent(&world, &api, &unseen(&api, CHECKOUT, id, root, text)).await;
        let told = done(&api, from);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].0.ends_with(ALONE), "{}", told[0].0);
        let words = told[0].1["text"].as_str().unwrap();
        assert!(words.contains("because only you can see it here"), "{words}");
    }
    let inbox = world.ops.inbox().await;
    assert!(inbox.is_empty(), "{inbox:?}");
    assert!(!file(&world).contains("WORDS-NOBODY-KEEPS"));

    // Sent before Teams made a command of it, everybody sees the word. The answer still its writer alone.
    let from = api.asked().len();
    sent(&world, &api, &wrote(&api, CHECKOUT, "710", "710", "/sessions")).await;
    let told = done(&api, from);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, format!("POST {IN_CHECKOUT}/replyChains/710{ALONE}"));
    assert_eq!(told[0].1["recipient"], json!({"id": "29:dana"}));
    assert!(told[0].1.get("entities").is_none());
    assert!(told[0].1["text"].as_str().unwrap().contains("payments-api"));

    // With anything more in it, nobody is asked about it and nothing of it is kept.
    let (from, before) = (api.asked().len(), file(&world));
    let answer = sent(
        &world,
        &api,
        &wrote(&api, CHECKOUT, "715", "715", "/sessions WORDS-NOBODY-KEEPS"),
    )
    .await;
    assert!(answer.contains("ignored"), "{answer}");
    assert_eq!((api.asked().len(), file(&world)), (from, before));

    // In a shared channel a command is dropped as everything is, however it was sent.
    for message in [
        unseen(&api, OUTSIDE, "708", "708", "sessions"),
        wrote(&api, OUTSIDE, "711", "711", "/sessions"),
    ] {
        let from = api.asked().len();
        let answer = sent(&world, &api, &message).await;
        assert!(answer.contains("ignored"), "{answer}");
        assert!(done(&api, from).is_empty());
    }
}

#[tokio::test]
async fn a_command_of_somebody_who_may_not_write_is_not_answered_with_the_sessions() {
    let api = StandIn::start(|asked| {
        if asked.named().starts_with("GET ") && asked.named().contains("/members/") {
            return Said::json(404, &json!({"error": {"code": "MemberNotFoundInConversation"}}));
        }
        microsoft(asked)
    });
    let world = with_engineering("channels-command-stranger", &api).await;
    for (id, text) in [
        ("711", "sessions"),
        ("712", "help"),
        ("713", "to: payments-api\nHello"),
    ] {
        let from = api.asked().len();
        sent(&world, &api, &unseen(&api, CHECKOUT, id, id, text)).await;
        let told = done(&api, from);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].0.ends_with(ALONE), "{}", told[0].0);
        let words = told[0].1["text"].as_str().unwrap();
        assert!(
            words.contains("only people of this organization's directory"),
            "{words}"
        );
        assert!(!words.contains("payments-api"), "{words}");
    }
    assert!(world.ops.inbox().await.is_empty());
}

#[tokio::test]
async fn an_answer_that_teams_does_not_show_to_one_person_alone_is_shown_to_nobody() {
    let api = StandIn::start(|asked| {
        // A name leaves the query out, and that is what says for whom a post is.
        if asked.target().ends_with(ALONE) {
            return Said::json(403, &json!({"error": {"code": "Forbidden"}}));
        }
        microsoft(asked)
    });
    let world = with_engineering("channels-command-refused", &api).await;
    for message in [
        wrote(&api, CHECKOUT, "731", "731", "/sessions"),
        unseen(&api, CHECKOUT, "732", "732", "sessions"),
        wrote(&api, CHECKOUT, "733", "733", "<at>Brigade</at> sessions"),
    ] {
        let from = api.asked().len();
        sent(&world, &api, &message).await;
        let told = done(&api, from);
        assert!(!told.is_empty());
        assert!(told.iter().all(|(named, _)| named.ends_with(ALONE)), "{told:?}");
    }
}

#[tokio::test]
async fn a_command_that_teams_no_longer_has_is_answered_without_its_words() {
    let api = StandIn::start(|asked| {
        if asked.body().contains("targetedMessageInfo") {
            return Said::json(
                404,
                &json!({"error": {"code": "TARGETED_MESSAGE_EXPIRED_OR_DELETED"}}),
            );
        }
        microsoft(asked)
    });
    let world = with_engineering("channels-command-gone", &api).await;
    let from = api.asked().len();
    sent(&world, &api, &unseen(&api, CHECKOUT, "721", "721", "sessions")).await;
    let told = done(&api, from);
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[1].1.get("entities").is_none());
    assert!(told[1].0.ends_with(ALONE));
    assert!(told[1].1["text"].as_str().unwrap().contains("payments-api"));
}

#[tokio::test]
async fn a_shared_channel_is_silent_and_one_whose_kind_microsoft_does_not_say_sends_nothing_on() {
    let api = StandIn::start(|asked| {
        if asked.named().starts_with("GET /v1.0/teams/") && asked.named().contains("secret") {
            return Said::json(403, &json!({"error": {"code": "Forbidden"}}));
        }
        microsoft(asked)
    });
    let mut world = with_engineering("channels-shared", &api).await;
    let text = "<at>Brigade</at> to: payments-api\nWORDS-NOBODY-KEEPS";
    let from = api.asked().len();
    let answer = sent(&world, &api, &wrote(&api, OUTSIDE, "401", "401", text)).await;
    assert!(answer.contains("ignored"), "{answer}");
    assert!(done(&api, from).is_empty());
    // Where the team did not agree to the permission, whoever writes reads that, alone, and nothing else.
    for (id, text) in [
        ("402", text),
        ("403", "<at>Brigade</at> sessions"),
        ("404", "/sessions"),
    ] {
        let from = api.asked().len();
        sent(&world, &api, &wrote(&api, "19:secret@thread.tacv2", id, id, text)).await;
        let told = done(&api, from);
        assert_eq!(told.len(), 1);
        assert!(told[0].0.ends_with(ALONE), "{}", told[0].0);
        let words = told[0].1["text"].as_str().unwrap();
        assert!(
            words.contains("did not say what kind of channel this is"),
            "{words}"
        );
        assert!(!words.contains("payments-api"), "{words}");
    }
    let inbox = world.ops.inbox().await;
    assert!(inbox.is_empty(), "{inbox:?}");
    assert!(!file(&world).contains("WORDS-NOBODY-KEEPS"));

    let from = api.asked().len();
    session_writes(&mut world, "to: #Outside\n\nHello", None).await;
    assert!(done(&api, from).is_empty());
    assert!(told(&world).await.contains("is a shared channel"));
}

#[tokio::test]
async fn somebody_whom_microsoft_does_not_place_writes_to_no_session_from_a_channel() {
    let api = StandIn::start(|asked| {
        if asked.named().contains("/members/") && asked.named().contains("checkout") {
            return Said::json(
                200,
                &json!({"id": "29:dana", "aadObjectId": DANA, "tenantId": "another", "userRole": "user"}),
            );
        }
        microsoft(asked)
    });
    let world = with_engineering("channels-stranger", &api).await;
    let from = api.asked().len();
    for (id, text) in [
        ("501", "<at>Brigade</at> to: payments-api\nHello"),
        ("502", "<at>Brigade</at> sessions"),
    ] {
        sent(&world, &api, &wrote(&api, CHECKOUT, id, id, text)).await;
    }
    let told = done(&api, from);
    assert_eq!(told.len(), 2);
    for (named, body) in told {
        assert!(named.ends_with(ALONE), "{named}");
        let text = body["text"].as_str().unwrap();
        assert!(
            text.contains("only people of this organization's directory"),
            "{text}"
        );
    }
    let inbox = world.ops.inbox().await;
    assert!(inbox.is_empty(), "{inbox:?}");
}

#[tokio::test]
async fn that_nobody_read_a_channels_message_is_said_in_its_thread_with_a_mention_of_its_writer() {
    let api = StandIn::start(microsoft);
    let mut world = with_engineering("channels-never-read", &api).await;
    let tail = world.ops.session[world.ops.session.len() - 5..].to_owned();
    let message = wrote(
        &api,
        CHECKOUT,
        "150",
        "150",
        &format!("<at>Brigade</at> to: {tail}\nhello"),
    );
    sent(&world, &api, &message).await;
    assert_eq!(world.ops.inbox().await.len(), 1);

    // Dana never added the app, and has no chat with the bot. The gateway's own session ended too, which its first turn finds
    // out, unless a minute went by since the last and it says that it is there first.
    world.after_days(8);
    let from = api.asked().len();
    for _ in 0..3 {
        world.pass().await;
    }
    let said = done(&api, from);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].0, format!("POST {IN_CHECKOUT}/replyChains/150"));
    assert_eq!(
        said[0].1["text"],
        "<at>Dana Reed</at> Your message to <b>payments-api</b> was not read in 7 days, and it is no longer kept. Write it again if it still matters."
    );
    assert_eq!(said[0].1["entities"][0]["mentioned"]["id"], "29:dana");
}

#[tokio::test]
async fn that_nobody_read_a_channels_message_is_said_to_its_writer_there_or_not_at_all() {
    // What Microsoft answers when it is asked who wrote, and to the post into the thread; and whether the gateway is done with it then.
    let cases = [
        ("away", 404, 200, true),
        ("refused", 400, 200, true),
        ("unsaid", 503, 200, false),
        ("no-thread", 200, 404, true),
        ("pause", 200, 429, false),
    ];
    for (name, member, thread, is_done) in cases {
        let is_later = Arc::new(AtomicBool::new(false));
        let api = StandIn::start({
            let is_later = Arc::clone(&is_later);
            move |asked| {
                let named = asked.named();
                let is_later = is_later.load(Ordering::Relaxed);
                if is_later && named.contains("/members/") && member != 200 {
                    return Said::json(
                        member,
                        &json!({"error": {"code": "MemberNotFoundInConversation"}}),
                    );
                }
                if is_later && named.contains("/replyChains/") && thread != 200 {
                    return Said::json(
                        thread,
                        &json!({"error": {"code": "ActivityNotFoundInConversation"}}),
                    );
                }
                microsoft(asked)
            }
        });
        let mut world = with_engineering(&format!("channels-never-read-{name}"), &api).await;
        let tail = world.ops.session[world.ops.session.len() - 5..].to_owned();
        let message = wrote(
            &api,
            CHECKOUT,
            "150",
            "150",
            &format!("<at>Brigade</at> to: {tail}\nhello"),
        );
        sent(&world, &api, &message).await;
        world.after_days(8);
        is_later.store(true, Ordering::Relaxed);
        let from = api.asked().len();
        // The first finds out that the gateway's own session ended too, or is the one that tells already.
        for _ in 0..2 {
            world.pass().await;
        }
        let posts = done(&api, from);
        assert!(
            posts.iter().all(|(named, _)| named.contains("/replyChains/")),
            "{name}: {posts:?}"
        );
        // While Microsoft wants a pause, it is not asked who wrote either.
        let from = api.asked().len();
        world.pass().await;
        let again = asked(&api, from);
        assert_eq!(again.is_empty(), name != "unsaid", "{name}: {again:?}");
        // Once Microsoft answers again, only what waited is told.
        is_later.store(false, Ordering::Relaxed);
        world.gateways.msteams.as_ref().unwrap().pauses_end();
        let from = api.asked().len();
        world.pass().await;
        assert_eq!(done(&api, from).len(), usize::from(!is_done), "{name}");
    }
}

#[tokio::test]
async fn a_first_channel_is_served_while_microsoft_does_not_say_what_its_team_is_called() {
    let api = StandIn::start(|asked| {
        let named = asked.named();
        let is_the_team = named.contains("/v3/teams/") && !named.ends_with("/conversations");
        if is_the_team || named.starts_with("GET /v1.0/teams/") {
            return Said::json(503, &json!({}));
        }
        microsoft(asked)
    });
    let world = World::with_msteams("channels-first-unnamed", &api).await;
    for id in ["7", "8"] {
        let from = api.asked().len();
        let message = wrote(&api, ENGINEERING, id, id, "<at>Brigade</at> sessions");
        sent(&world, &api, &message).await;
        let posted = done(&api, from);
        let text = posted[0].1["text"].as_str().unwrap();
        assert!(text.contains("right now"), "{text}");
    }
}

#[tokio::test]
async fn a_first_channel_whose_kind_microsoft_does_not_say_is_not_served() {
    // The list of the team's channels: empty is what Teams answers when it is asked for a shared channel as if it were a team.
    for (name, status) in [("empty", 200), ("unanswered", 503)] {
        let says = Arc::new(AtomicBool::new(false));
        let api = StandIn::start({
            let says = Arc::clone(&says);
            move |asked| {
                let named = asked.named();
                if !says.load(Ordering::Relaxed) {
                    if named.starts_with("GET /v1.0/teams/") {
                        return Said::json(503, &json!({}));
                    }
                    if named.contains("/v3/teams/") && named.ends_with("/conversations") {
                        return Said::json(status, &json!({"conversations": []}));
                    }
                }
                microsoft(asked)
            }
        });
        let mut world = World::with_msteams(&format!("channels-first-unsaid-{name}"), &api).await;
        sent(&world, &api, &added(&api)).await;
        world.pass().await;
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        let from = api.asked().len();
        world.pass().await;
        session_writes(
            &mut world,
            &format!("to: {ENGINEERING}\n\nWORDS-OF-A-SESSION"),
            None,
        )
        .await;
        assert!(
            done(&api, from).is_empty(),
            "{name}: neither a greeting nor a session's words"
        );
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        let before = world.ops.inbox().await.len();
        let text = "<at>Brigade</at> to: payments-api\nHello";
        sent(&world, &api, &wrote(&api, ENGINEERING, "7", "7", text)).await;
        assert_eq!(world.ops.inbox().await.len(), before, "{name}");
        let posted = done(&api, from);
        assert_eq!(posted.len(), 1, "{name}");
        let said = posted[0].1["text"].as_str().unwrap();
        assert!(said.contains("did not say what kind of channel"), "{said}");
        assert_eq!(posted[0].1["recipient"]["id"], "29:dana");

        // Once it is said, the team is greeted, and what waited goes there.
        says.store(true, Ordering::Relaxed);
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        let from = api.asked().len();
        for _ in 0..2 {
            world.pass().await;
        }
        let posted = done(&api, from);
        let mut texts = posted.iter().filter_map(|(_, post)| post["text"].as_str());
        assert!(texts.next().unwrap().contains("carries messages between"));
        if status == 200 {
            assert!(told(&world).await.contains("no channel"));
        } else {
            assert!(texts.next().unwrap().contains("WORDS-OF-A-SESSION"));
        }
        assert_eq!(texts.next(), None, "{name}");
    }
}

#[tokio::test]
async fn a_name_that_two_channels_have_is_answered_with_their_whole_names() {
    let api = StandIn::start(|asked| {
        let named = asked.named();
        // Whoever made that team chose its first channel's name, which the list leaves out.
        if named.starts_with("GET /v1.0/teams/") && named.contains("design") {
            return Said::json(
                200,
                &json!({"displayName": "checkout", "membershipType": "standard"}),
            );
        }
        if named.contains("/v3/teams/19%3Adesign") {
            return if named.ends_with("/conversations") {
                Said::json(
                    200,
                    &json!({"conversations": [{"id": "19:design@thread.tacv2", "type": "standard"}]}),
                )
            } else {
                Said::json(
                    200,
                    &json!({"name": "Design", "aadGroupId": "eeee0000-0000-4000-8000-000000000005"}),
                )
            };
        }
        microsoft(asked)
    });
    let mut world = with_engineering("channels-two", &api).await;
    let mut second = added(&api);
    second["channelData"]["team"]["id"] = json!("19:design@thread.tacv2");
    sent(&world, &api, &second).await;
    world.pass().await;

    let from = api.asked().len();
    session_writes(&mut world, "to: #Checkout\n\nHello", None).await;
    assert!(
        told(&world)
            .await
            .contains("Write to one of them by its whole name: #Design/checkout, #Engineering/Checkout")
    );
    session_writes(&mut world, "to: #Nowhere\n\nHello", None).await;
    assert!(told(&world).await.contains("no channel \"#Nowhere\" is known"));
    assert!(done(&api, from).is_empty());
    session_writes(&mut world, "to: #design/Checkout\n\nHello", None).await;
    let posted = done(&api, from);
    assert_eq!(posted.len(), 1);
    assert_eq!(
        posted[0].0,
        "POST /amer/v3/conversations/19%3Adesign%40thread.tacv2/activities"
    );
}

#[tokio::test]
async fn a_first_channel_goes_by_general_until_microsoft_says_what_it_is_called() {
    let says = Arc::new(AtomicBool::new(false));
    let api = StandIn::start({
        let says = Arc::clone(&says);
        move |asked| {
            let named = asked.named();
            if named.starts_with("GET /v1.0/teams/") && named.contains("engineering") {
                return if says.load(Ordering::Relaxed) {
                    Said::json(
                        200,
                        &json!({"displayName": "Welcome", "membershipType": "standard"}),
                    )
                } else {
                    Said::json(403, &json!({"error": {"code": "Forbidden", "message": "no"}}))
                };
            }
            microsoft(asked)
        }
    });
    let mut world = with_engineering("channels-first", &api).await;
    let from = api.asked().len();
    session_writes(&mut world, "to: #general\n\nHello", None).await;
    assert_eq!(done(&api, from).len(), 1);
    assert!(!file(&world).contains("General"));

    // The name was a guess: once Microsoft says the channel's own, a message to the other goes nowhere.
    says.store(true, Ordering::Relaxed);
    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    let from = api.asked().len();
    session_writes(&mut world, "to: #general\n\nHello", None).await;
    assert!(told(&world).await.contains("no channel \"#general\" is known"));
    assert!(done(&api, from).is_empty());
    session_writes(&mut world, "to: #welcome\n\nHello", None).await;
    assert_eq!(done(&api, from).len(), 1);
}

#[tokio::test]
async fn what_the_first_channel_is_called_holds_up_nothing_while_microsoft_does_not_answer() {
    const NEW: &str = "19:new@thread.tacv2";
    let is_there = Arc::new(AtomicBool::new(false));
    let api = StandIn::start({
        let is_there = Arc::clone(&is_there);
        move |asked| {
            let named = asked.named();
            if named.starts_with("GET /v1.0/teams/") && named.contains("engineering") {
                std::thread::sleep(std::time::Duration::from_secs(600));
            }
            if named.starts_with("GET /v1.0/teams/") && named.contains("new%40") {
                return Said::json(200, &json!({"displayName": "New", "membershipType": "standard"}));
            }
            if is_there.load(Ordering::Relaxed)
                && named.contains("/v3/teams/")
                && named.ends_with("/conversations")
            {
                let channels = json!([{"id": ENGINEERING, "type": "standard"}, {"id": NEW, "name": "New"}]);
                return Said::json(200, &json!({"conversations": channels}));
            }
            microsoft(asked)
        }
    });
    let mut world = World::with_msteams("channels-first-hangs", &api).await;
    // The answer never comes, so any limit ends the waiting for it.
    world.gateways.msteams.as_mut().unwrap().waits.first_name = Waits::OF_A_SERVER.first_name;
    engineering_comes(&mut world, &api).await;

    // A channel of which no word came is found in the list, whose own answer was there.
    is_there.store(true, Ordering::Relaxed);
    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    let from = api.asked().len();
    session_writes(&mut world, "to: #new\n\nHello", None).await;
    let posted = done(&api, from);
    assert_eq!(posted.len(), 1, "{}", told(&world).await);
    assert!(posted[0].0.contains("19%3Anew"));

    // And whoever writes in the first channel is answered.
    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    let from = api.asked().len();
    let message = wrote(&api, ENGINEERING, "7", "7", "<at>Brigade</at> sessions");
    sent(&world, &api, &message).await;
    let posted = done(&api, from);
    assert_eq!(posted.len(), 1);
    let text = posted[0].1["text"].as_str().unwrap();
    assert!(text.contains("right now"), "{text}");
}

#[tokio::test]
async fn a_team_that_an_administrator_gave_the_app_is_told_with_a_sessions_first_message() {
    let api = StandIn::start(microsoft);
    let mut world = World::with_msteams("channels-ahead", &api).await;
    let mut ahead = added(&api);
    ahead["channelData"]["settings"] = json!({"backgroundInstall": true});
    sent(&world, &api, &added(&api)).await;
    sent(&world, &api, &ahead).await;
    world.pass().await;
    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    let from = api.asked().len();
    world.pass().await;
    assert!(done(&api, from).is_empty());
    for (at, says_it) in [(0, true), (1, false)] {
        session_writes(&mut world, "to: #Checkout\n\nHello", None).await;
        let text = done(&api, from)[at].1["text"].as_str().unwrap().to_owned();
        assert_eq!(
            text.contains("Microsoft sends Brigade every message"),
            says_it,
            "{text}"
        );
    }
}

#[tokio::test]
async fn a_thread_among_people_is_a_sessions_once_it_answers_there_and_not_before() {
    let api = StandIn::start(microsoft);
    let mut world = with_engineering("channels-thread", &api).await;
    let to_it = "<at>Brigade</at> to: payments-api\nLook at this?";
    sent(&world, &api, &wrote(&api, CHECKOUT, "601", "600", to_it)).await;
    let inbox = world.ops.inbox().await;
    assert_eq!(inbox.len(), 1);
    // Whoever else writes in that thread wrote to their colleagues.
    let answer = sent(
        &world,
        &api,
        &wrote(&api, CHECKOUT, "602", "600", "Lunch, anyone?"),
    )
    .await;
    assert!(answer.contains("ignored"), "{answer}");
    assert_eq!(world.ops.inbox().await.len(), 1);
    let id = inbox[0]["message_id"].as_str().unwrap().to_owned();
    session_writes(&mut world, "I am on it.", Some(&id)).await;
    sent(&world, &api, &wrote(&api, CHECKOUT, "603", "600", "Thank you.")).await;
    assert_eq!(world.ops.inbox().await.len(), 2);

    // A thread that begins with a message to a session is the session's from the start.
    sent(&world, &api, &wrote(&api, CHECKOUT, "700", "700", to_it)).await;
    sent(
        &world,
        &api,
        &wrote(&api, CHECKOUT, "701", "700", "On Safari, I mean."),
    )
    .await;
    assert_eq!(world.ops.inbox().await.len(), 4);

    // What the writer's client says that a message quotes makes it nobody's.
    let mut quotes = wrote(&api, CHECKOUT, "702", "702", "WORDS");
    quotes["attachments"] = json!([{"contentType": "text/html", "content":
        "<blockquote itemtype=\"http://schema.skype.com/Reply\" itemid=\"1700000000200\">x</blockquote><p>WORDS</p>"}]);
    let answer = sent(&world, &api, &quotes).await;
    assert!(answer.contains("ignored"), "{answer}");
}

#[tokio::test]
async fn a_kind_that_microsoft_does_not_say_is_asked_for_once_a_minute_and_holds_up_nobody() {
    // Graph refuses a team that did not agree to the permission, or the bot has no token for Graph at all.
    for (name, is_refused) in [("channels-kind-403", true), ("channels-kind-token", false)] {
        let api = StandIn::start(move |asked| {
            let named = asked.named();
            if is_refused && named.starts_with("GET /v1.0/teams/") {
                return Said::json(403, &json!({"error": {"code": "Forbidden"}}));
            }
            if !is_refused && named.ends_with("/token") && asked.body().contains("graph") {
                return Said::json(400, &json!({"error": "invalid_scope"}));
            }
            microsoft(asked)
        });
        let mut world = with_engineering(name, &api).await;
        let mut installed = of_the_team(&api, "installationUpdate");
        installed["action"] = json!("add");
        installed["conversation"] =
            json!({"id": "a:chat", "conversationType": "personal", "tenantId": DIRECTORY});
        installed["channelData"] = json!({"tenant": {"id": DIRECTORY}});
        sent(&world, &api, &installed).await;
        world.pass().await;

        let from = api.asked().len();
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        world.ops.send(&gateway, "to: #checkout\n\nHello", "", None).await;
        world
            .ops
            .send(&gateway, "to: dana@example.com\n\nHello, you", "", None)
            .await;
        for _ in 0..5 {
            world.pass().await;
        }
        let posts = done(&api, from);
        assert!(
            posts
                .iter()
                .any(|(_, body)| body["text"].as_str().unwrap().contains("Hello, you")),
            "{name}"
        );
        assert!(
            !posts.iter().any(|(named, _)| named.contains("checkout")),
            "{name}"
        );
        assert_eq!(world.waiting(Kind::MsTeams).await, 1, "{name}");
        let of_graph = |asked: &&Asked| {
            asked.named().starts_with("GET /v1.0/")
                || (asked.named().ends_with("/token") && asked.body().contains("graph"))
        };
        let asked = api.asked();
        let since = asked.iter().skip(from).filter(of_graph).count();
        assert!(since <= 2, "{name}: {since}");
    }
}

#[tokio::test]
async fn a_team_the_bot_is_not_in_any_more_is_let_go_of_when_microsoft_refuses_it() {
    let is_out = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = is_out.clone();
    let api = StandIn::start(move |asked| {
        if seen.load(std::sync::atomic::Ordering::Relaxed) && asked.named().contains("/v3/teams/") {
            return Said::json(403, &json!({"error": {"code": "BotNotInConversationRoster"}}));
        }
        microsoft(asked)
    });
    let mut world = with_engineering("channels-lost", &api).await;
    is_out.store(true, std::sync::atomic::Ordering::Relaxed);
    world.gateways.msteams.as_ref().unwrap().a_minute_passes();
    session_writes(&mut world, "to: #typo\n\nHello", None).await;
    assert!(teams(&world).await.is_empty());
    assert!(!file(&world).contains("Engineering"));
}

#[tokio::test]
async fn a_private_channel_goes_by_the_name_it_has_now() {
    let api = StandIn::start(|asked| {
        if asked.named().starts_with("GET /v1.0/teams/") && asked.named().contains("release") {
            let name = if asked.named().contains("release2") {
                "Release"
            } else {
                "Old release"
            };
            return Said::json(200, &json!({"displayName": name, "membershipType": "private"}));
        }
        microsoft(asked)
    });
    let mut world = with_engineering("channels-private", &api).await;
    // Microsoft's list of the team's channels has no private one.
    let becomes = |event: &str, id: &str, name: &str| {
        let mut changed = of_the_team(&api, "conversationUpdate");
        changed["channelData"]["eventType"] = json!(event);
        changed["channelData"]["channel"] = json!({"id": id, "name": name});
        changed
    };
    let (first, second) = ("19:release1@thread.tacv2", "19:release2@thread.tacv2");
    for (event, id, name) in [
        ("channelMemberAdded", first, "Release"),
        ("channelRenamed", first, "Old release"),
        ("channelMemberAdded", second, "Release"),
    ] {
        sent(&world, &api, &becomes(event, id, name)).await;
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        world.pass().await;
    }
    for (to, channel) in [("Release", "release2"), ("Old release", "release1")] {
        let from = api.asked().len();
        session_writes(&mut world, &format!("to: #Engineering/{to}\n\nHello"), None).await;
        let posted = done(&api, from);
        assert_eq!(posted.len(), 1, "{to}");
        assert!(posted[0].0.contains(channel), "{}", posted[0].0);
    }

    // Two of one whole name are told apart by their ids, which a line `to:` takes.
    sent(&world, &api, &becomes("channelRenamed", first, "Release")).await;
    let from = api.asked().len();
    session_writes(&mut world, "to: #Release\n\nHello", None).await;
    assert!(done(&api, from).is_empty());
    let why = told(&world).await;
    assert!(
        why.contains(&format!(
            "{first} (#Engineering/Release), {second} (#Engineering/Release)"
        )),
        "{why}"
    );
    session_writes(&mut world, &format!("to: {first}\n\nHello"), None).await;
    assert_eq!(done(&api, from).len(), 1);

    sent(&world, &api, &becomes("channelDeleted", first, "Release")).await;
    assert!(!file(&world).contains("release1@thread.tacv2\",\"name"));
    session_writes(&mut world, "to: #Release\n\nHello", None).await;
    assert_eq!(done(&api, from).len(), 2);
}

#[tokio::test]
async fn a_team_whose_first_word_was_a_message_is_told_what_the_bot_is_by_a_sessions_first() {
    let api = StandIn::start(microsoft);
    let mut world = World::with_msteams("channels-late", &api).await;
    let first = wrote(&api, CHECKOUT, "801", "801", "<at>Brigade</at> sessions");
    sent(&world, &api, &first).await;
    sent(&world, &api, &added(&api)).await;
    world.pass().await;
    let from = api.asked().len();
    session_writes(&mut world, "to: #Checkout\n\nHello", None).await;
    let posted = done(&api, from);
    assert_eq!(posted.len(), 1);
    assert!(
        posted[0].1["text"]
            .as_str()
            .unwrap()
            .contains("Microsoft sends Brigade every message")
    );
}

#[tokio::test]
async fn a_shared_channel_that_a_request_calls_its_own_team_is_no_first_channel() {
    // Microsoft documents such an id for a private channel, and says nothing of a shared one.
    let its_own_team = |mut request: Value| {
        request["channelData"]["team"] = json!({"id": OUTSIDE});
        request
    };
    let text = "<at>Brigade</at> to: payments-api\nWORDS-NOBODY-KEEPS";
    let api = StandIn::start(microsoft);
    let mut world = with_engineering("channels-shared-itself", &api).await;
    // Only Microsoft Graph says what it is, and it goes on saying it after the list was read.
    let from = api.asked().len();
    for id in ["901", "902"] {
        let message = its_own_team(wrote(&api, OUTSIDE, id, id, text));
        let answer = sent(&world, &api, &message).await;
        assert!(answer.contains("ignored"), "{answer}");
        world.pass().await;
    }
    session_writes(&mut world, &format!("to: {OUTSIDE}\n\nHello"), None).await;
    assert!(done(&api, from).is_empty());
    assert!(
        world
            .ops
            .inbox()
            .await
            .iter()
            .all(|message| { !message["body"].as_str().unwrap().contains("WORDS-NOBODY-KEEPS") })
    );

    // The request itself says it: nothing is asked.
    let world = with_engineering("channels-shared-says-so", &api).await;
    let (from, before) = (api.asked().len(), file(&world));
    let mut message = its_own_team(wrote(&api, OUTSIDE, "903", "903", text));
    message["channelData"]["channel"]["type"] = json!("shared");
    let mut added = its_own_team(of_the_team(&api, "conversationUpdate"));
    added["channelData"]["eventType"] = json!("channelMemberAdded");
    added["channelData"]["channel"] = json!({"id": OUTSIDE, "name": "Outside", "type": "shared"});
    for request in [message, added] {
        let answer = sent(&world, &api, &request).await;
        assert!(answer.contains("ignored"), "{answer}");
    }
    assert!(asked(&api, from).is_empty());
    assert_eq!(file(&world), before);
}
