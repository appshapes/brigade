//! Microsoft Teams, outbound: one turn of one team's gateway.
//!
//! It is Slack's turn ([`super::slack_out`]) with Teams' calls: what waits is taken oldest first, the person found
//! among those who added the app, the text posted in their chat, the thread kept and the message acknowledged. A
//! message that cannot be delivered is acknowledged once its sender was told. One that Microsoft says to try later, and
//! all of them while the bot has no token, stay in the inbox.

use brigade_gateway::msteams::{self as rules, Target};
use brigade_gateway::notes::{self, msteams as nt};
use brigade_gateway::providers::msteams::NoToken;
use brigade_gateway::{Envelope, ThreadLookup};
use tokio::sync::watch;

use super::msteams::{MsTeamsSide, Trouble};
use super::presence::Failure;
use super::served::Served;
use super::state::Place;
use super::turns::{Tally, tell_sender};
use super::{Gateways, threads};
use crate::note;

/// How many people whose address is not known yet are asked for in one search.
const LOOKED_UP_AT_ONCE: usize = 20;

/// What became of the search for a person.
enum Found {
    Place(Place),
    Nobody,
    Several,
}

/// What a delivery leaves for the messages after it.
enum Next {
    GoOn,
    /// The bot has no token: nothing else can be posted this turn either.
    Stop,
}

/// One turn of one team's gateway.
///
/// # Errors
/// The engine refused the receive or an acknowledgement, or the gateway's file could not be written. What the turn had
/// not reached waits for the next one.
pub async fn turn(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    gateway: &Served,
    tally: &mut Tally,
    stopping: &watch::Receiver<bool>,
) -> Result<(), Failure> {
    for m in &gateway.inbox().await? {
        // A server that is stopping starts no delivery: what is left waits for the one that starts.
        if *stopping.borrow() {
            break;
        }
        if matches!(deliver(gateways, msteams, gateway, m, tally).await?, Next::Stop) {
            break;
        }
    }
    Ok(())
}

/// The person a target names, among those whose place is known.
async fn among(msteams: &MsTeamsSide, target: &Target) -> Found {
    let store = msteams.store.lock().await;
    let mut matching = store.places().iter().filter(|place| match target {
        Target::Person(id) => place.person == *id,
        Target::Address(address) => place.addresses.contains(address),
    });
    match (matching.next(), matching.next()) {
        (None, _) => Found::Nobody,
        (Some(place), None) => Found::Place(place.clone()),
        (Some(_), Some(_)) => Found::Several,
    }
}

/// Finds the person a target names. By an address, whoever has it is asked for again when that was said more than a
/// day ago; and when nobody has it, those are asked for whose address Microsoft has not said yet.
async fn found(gateways: &Gateways, msteams: &MsTeamsSide, target: &Target) -> Result<Found, Trouble> {
    let found = among(msteams, target).await;
    if matches!(target, Target::Person(_)) {
        return Ok(found);
    }
    let asked_for = match &found {
        Found::Several => return Ok(found),
        Found::Place(place) => vec![place.clone()],
        Found::Nobody => {
            let store = msteams.store.lock().await;
            let unknown = store.places().iter().filter(|place| place.looked_up_at.is_none());
            unknown.take(LOOKED_UP_AT_ONCE).cloned().collect()
        }
    };
    for place in &asked_for {
        match msteams.identified(gateways, place, note::now()).await {
            // What Microsoft will not say now it may never say: the person is then known by their id alone.
            Ok(()) | Err(Trouble::Service(_)) => {}
            Err(trouble) => return Err(trouble),
        }
    }
    Ok(among(msteams, target).await)
}

/// Delivers one message of the inbox, or tells its sender why not.
async fn deliver(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    gateway: &Served,
    m: &Envelope,
    tally: &mut Tally,
) -> Result<Next, Failure> {
    let carried = msteams.store.lock().await.by_brigade_id(&m.message_id);
    if notes::already_carried(carried.as_ref()) {
        gateway.acknowledge(&m.message_id).await?;
        return Ok(Next::GoOn);
    }
    let bot = &msteams.bot_name;
    let out = match rules::resolve_outbound(m) {
        Ok(out) => out,
        Err(reason) => return undeliverable(gateway, m, &reason, tally).await,
    };
    let place = match found(gateways, msteams, &out.target).await {
        Ok(Found::Place(place)) => place,
        Ok(Found::Nobody) => return undeliverable(gateway, m, &nt::nobody(&out.target, bot), tally).await,
        Ok(Found::Several) => return undeliverable(gateway, m, &nt::several(&out.target), tally).await,
        Err(trouble) => return later(trouble, tally),
    };
    if msteams.pauses(&place.conversation) {
        tally.again("429".to_owned());
        return Ok(Next::GoOn);
    }
    let text = rules::render(m, &out, &gateway.team_name);
    let posted = match msteams.post(gateways, &place, &text).await {
        Ok(posted) => posted,
        Err(Trouble::Service(failed)) if !failed.passes() => {
            let reason = if failed.is_not_there() {
                nt::not_there(&out.target, bot)
            } else if failed.status == 0 {
                nt::unanswered(&failed.message)
            } else {
                failed.message
            };
            return undeliverable(gateway, m, &reason, tally).await;
        }
        Err(trouble) => return later(trouble, tally),
    };
    let row = nt::thread_row_out(m, &out, &place.conversation, &place.person, posted.as_deref());
    msteams
        .store
        .lock()
        .await
        .record(threads::thread(&gateway.team_ref, &row, note::now()))
        .map_err(Failure::Broken)?;
    gateway.acknowledge(&m.message_id).await?;
    tally.delivered += 1;
    Ok(Next::GoOn)
}

/// Tells a message's sender why it was not delivered, and is done with it.
async fn undeliverable(
    gateway: &Served,
    m: &Envelope,
    reason: &str,
    tally: &mut Tally,
) -> Result<Next, Failure> {
    tell_sender(gateway, nt::undeliverable(m, reason), tally).await;
    gateway.acknowledge(&m.message_id).await?;
    tally.undeliverable += 1;
    Ok(Next::GoOn)
}

/// Leaves a message in the inbox for a later turn, and says why.
fn later(trouble: Trouble, tally: &mut Tally) -> Result<Next, Failure> {
    let (why, next) = match trouble {
        Trouble::Token(NoToken::Refused) => (
            "Microsoft does not take the bot's id and secret: the secret may have ended".to_owned(),
            Next::Stop,
        ),
        Trouble::Token(NoToken::Failed(why)) => (why, Next::Stop),
        Trouble::Service(failed) => (failed.status.to_string(), Next::GoOn),
        Trouble::Store(why) => return Err(Failure::Broken(why)),
    };
    tally.again(why);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use serde_json::{Value, json};

    use super::*;
    use crate::gateway::standin::{Asked, Said, StandIn};
    use crate::gateway::state::{Direction, Kind};
    use crate::gateway::testing::{APP_ID, APP_SECRET, DANA, DIRECTORY, World, microsoft};

    /// A person who added the app, as the endpoint writes them down.
    async fn added(world: &World, api: &StandIn, person: &str, address: Option<&str>) {
        let msteams = world.gateways.msteams.as_ref().unwrap();
        let mut store = msteams.store.lock().await;
        store
            .learn(Place {
                person: person.to_owned(),
                user: "29:dana".to_owned(),
                name: "Dana Reed".to_owned(),
                conversation: format!("a:{person}"),
                service_url: format!("{}/amer/", api.url),
                addresses: Vec::new(),
                looked_up_at: None,
            })
            .unwrap();
        if let Some(address) = address {
            store
                .identify(person, vec![address.to_owned()], note::now())
                .unwrap();
        }
    }

    fn posts(api: &StandIn) -> Vec<Asked> {
        let asked = api.asked();
        asked
            .into_iter()
            .filter(|asked| asked.named().ends_with("/activities"))
            .collect()
    }

    /// What the session was told last, without the message's id.
    async fn told(world: &World) -> String {
        let inbox = world.ops.inbox().await;
        let last: &Value = inbox.last().expect("a note to the session");
        assert_eq!(last["summary"], json!("teams gateway: not delivered"));
        let body = last["body"].as_str().unwrap();
        body.split_once(": ").unwrap().1.to_owned()
    }

    #[tokio::test]
    async fn a_sessions_message_is_posted_in_the_persons_chat_once_and_acknowledged() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-posts", &api).await;
        let roster = world.ops.roster().await;
        let own = roster
            .iter()
            .find(|row| row["harness"] == json!("gateway-msteams"));
        let own = own.expect("the gateway's session");
        assert_eq!(own["session_name"], json!("teams-gateway"));
        added(&world, &api, DANA, None).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        let body = "to: Dana@Example.com\n\nThe fix is <b>on</b> the *test* site.";
        let sent = world.ops.send(&gateway.session_id, body, "", None).await;
        let tallies = world.pass().await;
        assert_eq!((tallies[0].delivered, tallies[0].undeliverable), (1, 0));

        // The address was not known, so Microsoft was asked whose place it is, with a token got for the secret.
        let asked = api.asked();
        let names: Vec<String> = asked.iter().map(Asked::named).collect();
        assert_eq!(
            names,
            [
                format!("POST /{DIRECTORY}/oauth2/v2.0/token"),
                format!("GET /amer/v3/conversations/a%3A{DANA}/members/29%3Adana"),
                format!("POST /amer/v3/conversations/a%3A{DANA}/activities"),
            ]
        );
        assert_eq!(
            asked[0].body(),
            format!(
                "grant_type=client_credentials&client_id={APP_ID}&client_secret={APP_SECRET}\
                 &scope=https%3A%2F%2Fapi.botframework.com%2F.default"
            )
        );
        let text = asked[2].json()["text"].as_str().unwrap().to_owned();
        assert!(
            text.starts_with("<b>payments-api</b> · alice@example.com<br><br>"),
            "{text}"
        );
        assert!(
            text.contains("&#60;b&#62;on&#60;/b&#62; the &#42;test&#42; site."),
            "{text}"
        );

        // It is acknowledged, its row says where it went, and a turn after a crash before the acknowledgement would
        // find that row.
        assert_eq!(world.waiting(Kind::MsTeams).await, 0);
        let msteams = world.gateways.msteams.as_ref().unwrap();
        let row = msteams.store.lock().await.thread(&sent).unwrap().clone();
        assert_eq!((row.kind, row.direction), (Kind::MsTeams, Direction::Out));
        assert_eq!(row.thread_id.as_deref(), Some("1700000000100"));
        assert_eq!(row.actor.as_deref(), Some(DANA));
        // Nothing of Teams is in the file an earlier server reads.
        assert!(!world.data.join("gateway/state.json").exists());

        // The next message asks for neither the token nor the person again; their id in the directory does as well.
        world
            .ops
            .send(&gateway.session_id, &format!("to: {DANA}\n\nagain"), "", None)
            .await;
        world.pass().await;
        assert_eq!(api.asked().len(), 4);
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn a_message_that_goes_to_nobody_is_told_to_its_session() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-nobody", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        added(&world, &api, APP_ID, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        for (body, why) in [
            ("no lines at all", "no address: start the body"),
            ("to: @Dana\n\nhello", "is not an email address"),
            ("to: #general\n\nhello", "is not an email address"),
            (
                "to: pat@example.com\n\nhello",
                "nobody who added Brigade in Microsoft Teams is known by \"pat@example.com\"",
            ),
            (
                "to: dana@example.com\n\nhello",
                "more than one person in Microsoft Teams is known by",
            ),
        ] {
            world.ops.send(&gateway.session_id, body, "", None).await;
            assert_eq!(world.pass().await[0].undeliverable, 1, "{body}");
            let told = told(&world).await;
            assert!(told.contains(why), "{told}");
            assert_eq!(world.waiting(Kind::MsTeams).await, 0);
        }
        assert!(posts(&api).is_empty());
    }

    /// A world whose Microsoft answers the posts with what `said` says for the first, the second, and so on.
    async fn answering(name: &str, said: impl Fn(u32) -> Said + Send + Sync + 'static) -> (World, StandIn) {
        let count = Arc::new(AtomicU32::new(0));
        let api = StandIn::start(move |asked| {
            if asked.named().ends_with("/activities") {
                said(count.fetch_add(1, Ordering::SeqCst))
            } else {
                microsoft(asked)
            }
        });
        let world = World::with_msteams(name, &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        world
            .ops
            .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
            .await;
        (world, api)
    }

    #[tokio::test]
    async fn what_microsoft_says_to_try_later_waits_and_a_pause_it_asks_for_is_kept() {
        let fine = || Said::json(200, &json!({"id": "1"}));
        let (mut world, api) = answering("msteams-out-again", move |at| match at {
            0 => Said::json(502, &json!({"error": {"code": "ServiceError"}})),
            1 => Said::json(429, &json!({"error": {"code": "Throttled"}})).with("Retry-After", "30"),
            _ => fine(),
        })
        .await;
        for code in ["502", "429", "429"] {
            let tally = world.pass().await.remove(0);
            assert_eq!((tally.retry, tally.codes), (1, vec![code.to_owned()]));
            assert_eq!(world.waiting(Kind::MsTeams).await, 1);
        }
        // The third turn asked nothing: the pause is not over.
        assert_eq!(posts(&api).len(), 2);
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn a_refusal_of_microsofts_ends_the_delivery_and_its_words_are_not_repeated() {
        for (status, code, why) in [
            (403, "BotNotInConversationRoster", "no longer has Brigade"),
            (403, "NotEnoughPermissions", "answered 403, NotEnoughPermissions"),
            (413, "MessageSizeTooBig", "answered 413, MessageSizeTooBig"),
            (400, "see http://evil.example", "answered 400"),
        ] {
            let error = json!({"error": {"code": code, "message": "WORDS-OF-MICROSOFTS"}});
            let (mut world, _api) =
                answering("msteams-out-refused", move |_| Said::json(status, &error)).await;
            assert_eq!(world.pass().await[0].undeliverable, 1);
            let told = told(&world).await;
            assert!(told.contains(why), "{told}");
            assert!(!told.contains("WORDS") && !told.contains("evil"), "{told}");
        }
    }

    #[tokio::test]
    async fn a_token_that_is_not_taken_is_asked_for_anew_once_and_a_refused_secret_keeps_the_message() {
        let (mut world, api) = answering("msteams-out-token", |at| match at {
            0 => Said::json(401, &json!({})),
            _ => Said::json(200, &json!({"id": "1"})),
        })
        .await;
        assert_eq!(world.pass().await[0].delivered, 1);
        let tokens = |api: &StandIn| {
            let asked = api.asked();
            asked
                .iter()
                .filter(|asked| asked.named().ends_with("/token"))
                .count()
        };
        assert_eq!((posts(&api).len(), tokens(&api)), (2, 2));

        let api = StandIn::start(|_| Said::json(401, &json!({"error": "invalid_client"})));
        let mut world = World::with_msteams("msteams-out-secret", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        for _ in 0..2 {
            world
                .ops
                .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
                .await;
        }
        for _ in 0..3 {
            let tally = world.pass().await.remove(0);
            assert_eq!(tally.retry, 1);
            assert!(tally.codes[0].contains("Microsoft does not take the bot's id and secret"));
        }
        // Both wait, and Microsoft was asked once a minute and not once a turn.
        assert_eq!(world.waiting(Kind::MsTeams).await, 2);
        assert_eq!(tokens(&api), 1);
        assert!(world.ops.inbox().await.is_empty());
    }
}
