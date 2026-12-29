//! Microsoft Teams, inbound: what Microsoft tells the bot.
//!
//! Nothing of a request is read before its token holds. What it says is then held against the token and the
//! configuration: the address of the service is the one that was signed and is Microsoft's, and every directory it
//! names is ours. From a request the gateway learns where a person is reached, and lets go of it when they take the app
//! away. What a person writes is sent on to the session they name, the one whose message they quote or the one whose thread they wrote in, and otherwise
//! answered.
//!
//! Of a Teams team that added the app Microsoft sends every message of its channels. One that neither is written to the bot nor stands
//! in a thread with a session is dropped before anything is asked or written down, and so is every message of a channel that
//! people of other organizations can be in. What the gateway answers in a channel, the writer alone sees.

use std::time::Duration;

use brigade_core::Timestamp;
use brigade_core::hash::sha256_hex;
use brigade_gateway::msteams::{self as rules, ChannelNow, Inbound, What};
use brigade_gateway::notes::msteams::{Answered, Spot};
use brigade_gateway::notes::{self, msteams as nt};
use brigade_gateway::providers::msteams::Text;
use brigade_gateway::{Answer, SlackInbound, resolve_recipient_across};

use super::endpoint::{Received, answer_busy};
use super::msteams::{MsTeamsSide, Trouble, Unsigned, Who};
use super::served::{carried_before, detail};
use super::slack_in::BEING_CARRIED;
use super::state::{Channel, Greeting, Kind, Place};
use super::{Gateways, plain, threads};

/// How long the arrow may take, and how long the words after it. With who they are asked before both, the answer to Microsoft is
/// within the 25 seconds it waits, but for the one request in a day that waits for Microsoft's own keys.
const TELLS_FOR: Duration = Duration::from_secs(5);

/// The token of a request's `Authorization` header.
fn bearer(received: &Received) -> Option<&str> {
    let (_, value) = received
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

fn unsigned(gateways: &Gateways, why: &str, now: Timestamp) -> Answer {
    gateways.turned_away(
        &format!("the endpoint of Microsoft Teams refused a request: its token {why}"),
        now,
    );
    nt::answer_unsigned()
}

/// Refuses a request that carries no token, before any of its body is read.
#[must_use]
pub fn refused_before_body(gateways: &Gateways, received: &Received, now: Timestamp) -> Option<Answer> {
    bearer(received)
        .is_none()
        .then(|| unsigned(gateways, "is not there", now))
}

/// Answers one request to the endpoint.
pub async fn answer(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    received: &Received,
    now: Timestamp,
) -> Answer {
    let signed_for = match msteams
        .checked(gateways, bearer(received).unwrap_or(""), now)
        .await
    {
        Ok(service_url) => service_url,
        Err(Unsigned::Token(why)) => return unsigned(gateways, why, now),
        Err(Unsigned::Keys) => {
            gateways.turned_away(
                "the endpoint of Microsoft Teams could not check a request: the keys Microsoft publishes could not be read",
                now,
            );
            return answer_busy();
        }
    };
    let Some(activity) = rules::parse_activity(&received.body) else {
        return nt::answer_unreadable();
    };
    let not_ours = |why: &str| {
        gateways.turned_away(
            &format!("the endpoint of Microsoft Teams refused a request of Microsoft's: {why}"),
            now,
        );
        nt::answer_not_ours()
    };
    if activity.channel != rules::CHANNEL {
        return not_ours("it is not of Teams");
    }
    if activity.service_url != signed_for {
        return not_ours("it names another service than the one it was signed for");
    }
    if !msteams.is_the_service(&activity.service_url) {
        return not_ours("the service it names is none the bot's token is sent to");
    }
    if !msteams.is_of_the_directory(&activity.directories) {
        return not_ours("it is of another directory");
    }
    let learn = async |place, greeting| msteams.store.lock().await.learn(Place::new(place, greeting));
    let written = match activity.what {
        What::Ignored(why) => return nt::answer_ignored(why),
        What::Gone { conversation } => {
            msteams.is_greeted(&conversation);
            msteams.store.lock().await.forget(&conversation)
        }
        // Who they are, the gateway's turn asks Microsoft, and it greets them then: this answer waits for nobody.
        What::Here(place) => learn(place, Some(Greeting::Due)).await,
        What::Ahead(place) => learn(place, Some(Greeting::First)).await,
        What::Updated(place) => learn(place, None).await,
        What::Wrote(place, message) => {
            return carried(gateways, msteams, place, Where::Chat, &message, now).await;
        }
        What::InTeam { team, by, is_ahead } => {
            let greeting = if is_ahead { Greeting::First } else { Greeting::Due };
            let mut store = msteams.store.lock().await;
            store.learn_team(team, Some(greeting), by)
        }
        What::OutOfTeam { id } => {
            msteams.is_greeted(&id);
            msteams.store.lock().await.forget_team(&id)
        }
        What::TeamChanged(team, channel) => {
            let mut store = msteams.store.lock().await;
            let id = team.id.clone();
            let learned = store.learn_team(team, None, None);
            learned
                .and_then(|()| match channel {
                    Some(ChannelNow::There { id: channel, name }) if !name.is_empty() => {
                        let kind = None;
                        store.learn_channel(
                            &id,
                            Channel {
                                id: channel,
                                name,
                                kind,
                            },
                        )
                    }
                    Some(ChannelNow::Gone { id }) => store.forget_channel(&id),
                    _ => Ok(()),
                })
                .and_then(|()| store.team_changed(&id))
        }
        What::Said(team, place, message) => {
            return said(gateways, msteams, team, place, &message, now).await;
        }
    };
    match written {
        Ok(()) => nt::answer_taken(),
        Err(why) => {
            gateways.turned_away(&why, now);
            notes::answer_failed("the gateway could not write down what it was told")
        }
    }
}

/// Carries a message a person wrote in a channel, where it is the gateway's. Any other is dropped, and nothing of it, its
/// writer or its channel is asked after or written down.
async fn said(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    team: rules::TeamsTeam,
    place: rules::Place,
    message: &Inbound,
    now: Timestamp,
) -> Answer {
    let team_id = team.id.clone();
    {
        let mut store = msteams.store.lock().await;
        if let SlackInbound::Ignore { reason } = rules::resolve_inbound(message, &place.conversation, &*store)
        {
            return nt::answer_ignored(&reason);
        }
        // A team that was lost is learned again from a message that is for the bot.
        if let Err(why) = store.learn_team(team, None, None) {
            gateways.turned_away(&why, now);
            return notes::answer_failed("the gateway could not write down what it was told");
        }
    }
    let channel = msteams.channel(gateways, &team_id, &place.conversation);
    let known = match tokio::time::timeout(TELLS_FOR, channel).await {
        Ok(Ok(known)) => known,
        Ok(Err(trouble)) => {
            gateways.turned_away(
                &format!(
                    "Microsoft did not say what kind a channel is, so a message in it was not sent on ({})",
                    trouble.in_short()
                ),
                now,
            );
            None
        }
        Err(_) => None,
    };
    let name;
    let stands = match known {
        Some((team, channel)) if channel.is_served() => {
            name = team.name_of(&channel);
            Where::Channel(&name)
        }
        Some((_, channel)) if channel.kind.is_some() => {
            return nt::answer_ignored("a channel that is not served");
        }
        _ => Where::UnknownChannel,
    };
    carried(gateways, msteams, place, stands, message, now).await
}

/// Where a person's message stands.
#[derive(Clone, Copy)]
enum Where<'a> {
    /// In their chat with the bot.
    Chat,
    /// In a channel that is served, by its name.
    Channel(&'a str),
    /// In a channel whose kind Microsoft does not say. Nothing is sent on from it, and only that is told.
    UnknownChannel,
}

/// What becomes of a person's message.
enum Became {
    /// It went on to a session. The arrow says so, and the note to which, where the person has to read it.
    Sent { note: Note, has_to_be_said: bool },
    /// It did not, or was no message for a session. The person reads why, or what they asked for.
    Told(String),
}

/// Which session a message went to, as it reads in the thread of the message, and as it reads below, where Teams has no such
/// thread and the answer comes there too.
struct Note {
    in_thread: String,
    below: String,
}

/// Carries a message a person wrote, once, and tells them what became of it.
///
/// Microsoft waits 25 seconds for this answer. It may deliver a message again after a failure, and does not promise to. So
/// a failure is no failure of the request: the person is told that their message did not go on, and with that the gateway is
/// done with it, since a second delivery would send what they were told is not sent.
async fn carried(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    place: rules::Place,
    stands: Where<'_>,
    message: &Inbound,
    now: Timestamp,
) -> Answer {
    let digest = sha256_hex(&format!("{}\n{}", place.conversation, message.id));
    let key = nt::received_key(&digest);
    let Some(_carrying) = gateways.carry(&key) else {
        return notes::answer_failed(BEING_CARRIED);
    };
    if msteams.store.lock().await.delivered(&key) {
        return notes::answer_duplicate();
    }
    let mut place = Place::new(place, None);
    let became = became(gateways, msteams, &mut place, stands, message, &key, now).await;
    let became = became.unwrap_or_else(|why| {
        gateways.turned_away(
            &format!("the endpoint of Microsoft Teams failed: {}", plain(&why)),
            now,
        );
        Became::Told(nt::failed())
    });
    if let Err(why) = msteams.store.lock().await.record_delivery(&key, now) {
        gateways.turned_away(&why, now);
    }
    // In the thread the message is in. A sentence on one that went on is under it, where the session's answer will come.
    let (note, root) = match became {
        Became::Sent { note, has_to_be_said } => {
            let arrow = msteams.react(gateways, &place, &message.id);
            let unmarked = in_time(arrow).await;
            if let Some(why) = &unmarked {
                gateways.turned_away(
                    &format!("Microsoft Teams did not take the arrow on a message that was sent on ({why})"),
                    now,
                );
            }
            if unmarked.is_none() && !has_to_be_said {
                return nt::answer_taken();
            }
            (note, Some(message.root.as_str()))
        }
        Became::Told(text) => (
            Note {
                in_thread: text.clone(),
                below: text,
            },
            // One that its writer alone sees has no thread of its own.
            (message.is_in_a_thread() || !(matches!(stands, Where::Chat) || message.is_unseen))
                .then_some(message.root.as_str()),
        ),
    };
    // In a channel nobody else has to read it.
    let only_for = (!matches!(stands, Where::Chat)).then(|| place.user.clone());
    let text = |is_below, answers| Text {
        text: if is_below { &note.below } else { &note.in_thread }.clone(),
        mentions: Vec::new(),
        only_for: only_for.clone(),
        answers,
    };
    let answers = message.is_unseen.then(|| message.id.clone());
    let told = async {
        let told = msteams.post(gateways, &place, root, |is_below| text(is_below, answers.clone()));
        match told.await {
            // The answer matters more than the words above it.
            Err(Trouble::Service(failed)) if answers.is_some() && failed.is_of_what_it_answers() => {
                msteams
                    .post(gateways, &place, root, |is_below| text(is_below, None))
                    .await
            }
            told => told,
        }
    };
    if let Some(why) = in_time(told).await {
        gateways.turned_away(
            &format!("Microsoft Teams did not take an answer to a person ({why})"),
            now,
        );
    }
    nt::answer_taken()
}

/// Waits for a call no longer than the answer to Microsoft allows, and says in short what went wrong.
async fn in_time<T>(call: impl Future<Output = Result<T, Trouble>>) -> Option<String> {
    match tokio::time::timeout(TELLS_FOR, call).await {
        Ok(Ok(_)) => None,
        Ok(Err(trouble)) => Some(trouble.in_short()),
        Err(_) => Some("no answer in time".to_owned()),
    }
}

async fn became(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    place: &mut Place,
    stands: Where<'_>,
    message: &Inbound,
    key: &str,
    now: Timestamp,
) -> Result<Became, String> {
    let channel = match stands {
        Where::Chat => None,
        Where::Channel(name) => Some(name),
        Where::UnknownChannel => return Ok(Became::Told(nt::kind_unsaid(&msteams.bot_name))),
    };
    // A place that was lost is learned again from whatever the person writes. Who they are is asked before anything is
    // answered, a word like `sessions` too.
    let who = if channel.is_some() {
        msteams.who_wrote(gateways, place).await
    } else {
        msteams.store.lock().await.learn(place.clone())?;
        msteams.who(gateways, place, now).await?
    };
    let spot = match channel {
        Some(_) => Spot::Channel(&msteams.bot_name),
        None => Spot::Chat,
    };
    match who {
        Who::Theirs(known) => *place = known,
        Who::Stranger => return Ok(Became::Told(nt::stranger())),
        Who::Unsaid => return Ok(Became::Told(nt::unplaced())),
    }
    if message.text.trim().is_empty() {
        return Ok(Became::Told(nt::wordless()));
    }
    let (resolution, last, is_a_guess) = {
        let store = msteams.store.lock().await;
        let last = store.last_of_a_session(&place.conversation);
        // A thread that a second session was brought into: which of them a plain word is for, the person reads. So it is
        // with a quote of the bot's own words, which are no session's.
        let is_a_guess = store.sessions_in_thread(&place.conversation, &message.root) > 1
            && message.quoted(&place.conversation, &*store).is_empty();
        (
            rules::resolve_inbound(message, &place.conversation, &*store),
            last.map(|row| (row.session_id.clone(), row.thread_id != row.provider_id)),
            is_a_guess,
        )
    };
    let is_a_command = matches!(
        &resolution,
        SlackInbound::Command { command, .. } if command == "sessions" || command == "help"
    );
    if message.is_unseen && !is_a_command {
        return Ok(Became::Told(nt::unseen(&msteams.bot_name)));
    }
    let connected = gateways
        .connected(Kind::MsTeams, "the Teams gateway has joined no team yet")
        .await?;
    let teams = connected.teams();
    let list = || nt::sessions(&teams, &connected.own_sessions(), connected.left_out);
    let (target, reply_to, summary, text) = match resolution {
        SlackInbound::Command { command, .. } if command == "sessions" => {
            return Ok(Became::Told(nt::sessions_answer(&list(), spot)));
        }
        SlackInbound::Command { .. } => {
            let names: Vec<&str> = teams.iter().map(|team| team.team_name).collect();
            return Ok(Became::Told(match channel {
                Some(_) => nt::team_greeting(&msteams.bot_name, &names, None),
                None => nt::greeting(&msteams.bot_name, &names),
            }));
        }
        SlackInbound::Message {
            target,
            reply_to,
            summary,
            text,
            ..
        } => (target, reply_to, summary, text),
        SlackInbound::Invalid { reason } => return Ok(Became::Told(nt::invalid(&reason))),
        SlackInbound::Unaddressed { .. } | SlackInbound::Ignore { .. }
            if message.is_in_a_thread() || !message.quotes.is_empty() =>
        {
            return Ok(Became::Told(nt::unknown_answer(spot)));
        }
        SlackInbound::Unaddressed { .. } | SlackInbound::Ignore { .. } => {
            let mut sessions = teams.iter().flat_map(|team| &team.sessions);
            let last = last.filter(|_| channel.is_none()).and_then(|(id, in_thread)| {
                let session = sessions.find(|session| session.session_id == id)?;
                Some((*session, in_thread))
            });
            return Ok(Became::Told(nt::unaddressed(last, spot)));
        }
    };
    if text.is_empty() {
        return Ok(Became::Told(nt::nothing_below()));
    }
    let recipient = match resolve_recipient_across(&target, &teams) {
        Ok(recipient) => recipient,
        Err(refusal) => {
            let said = nt::not_sent(&refusal, &list(), spot, connected.left_out);
            return Ok(Became::Told(said));
        }
    };
    let to = recipient.recipient.session.session_id.as_str();
    let of_its_team = |gateway: &&super::served::Served| gateway.team_ref == recipient.team_id;
    let gateway = connected
        .served
        .iter()
        .find(of_its_team)
        .ok_or("a session's team has no gateway")?;
    let said = place.said();
    let body = rules::inbound_body(&said, channel, message, &text);
    let send = nt::send(key, to, &body, summary.as_deref(), reply_to.as_deref());
    let sent = match gateway.send(&send).await {
        Err(refusal) if send.sends_again_unthreaded(refusal.code.as_str()) => {
            gateway.send(&send.unthreaded()).await
        }
        sent => sent,
    };
    let message_id = match sent {
        Ok(sent) => Some(sent.message_id),
        // A delivery before this one was cut short after its send, and Microsoft has said something else of the person
        // since: the session has the message.
        Err(refusal) if carried_before(&refusal) => None,
        Err(refusal) => {
            return Ok(Became::Told(nt::refused(refusal.code.as_str(), detail(&refusal))));
        }
    };
    if let Some(message_id) = message_id {
        let row = nt::thread_row_in(&message_id, to, &said, message, &body.summary);
        let row = threads::thread(&gateway.team_ref, &row, now);
        // The session has the message, so the person is not told anything else. The row is held, and written with the next.
        if let Err(why) = msteams.store.lock().await.record(row) {
            gateways.turned_away(&why, now);
        }
    }
    let note = |answer| nt::sent_note(&recipient, teams.len(), connected.left_out, answer);
    let (in_thread, below) = match channel {
        Some(_) => (Answered::InYourThread, Answered::InYourThread),
        None => (Answered::InThisThread, Answered::Here),
    };
    Ok(Became::Sent {
        note: Note {
            in_thread: note(in_thread),
            below: note(below),
        },
        has_to_be_said: nt::is_said(&recipient, connected.left_out) || is_a_guess,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU16, Ordering};

    use serde_json::{Value, json};

    use super::*;
    use crate::gateway::endpoint::{self, Route};
    use crate::gateway::standin::{Asked, Said, StandIn};
    use crate::gateway::testing::{APP_ID, DANA, DIRECTORY, World, microsoft};
    use crate::jwt::testing::{key, token};
    use crate::note;

    fn service(api: &StandIn) -> String {
        format!("{}/amer/", api.url)
    }

    /// What Microsoft's token says of a request it sends the bot now.
    fn claims(api: &StandIn) -> Value {
        let now = note::now().0 / 1_000_000_000;
        json!({"iss": "https://api.botframework.com", "aud": APP_ID, "nbf": now - 10, "exp": now + 3600,
               "serviceurl": service(api)})
    }

    /// Dana adds the app, or takes it away.
    fn installation(api: &StandIn, action: &str) -> Value {
        json!({
            "type": "installationUpdate", "action": action, "id": "f:1", "channelId": "msteams",
            "serviceUrl": service(api),
            "from": {"id": "29:dana", "aadObjectId": DANA},
            "recipient": {"id": format!("28:{APP_ID}"), "name": "Brigade"},
            "conversation": {"id": "a:chat/dana", "conversationType": "personal", "tenantId": DIRECTORY},
            "channelData": {"tenant": {"id": DIRECTORY}},
        })
    }

    fn with(value: &Value, pointer: &str, new: Value) -> Value {
        let mut value = value.clone();
        *value.pointer_mut(pointer).unwrap() = new;
        value
    }

    fn signed(kid: &str, by: &str, claims: &Value) -> String {
        token(
            &key(by),
            &json!({"alg": "RS256", "typ": "JWT", "kid": kid}),
            claims,
        )
    }

    async fn asked(world: &World, authorization: Option<&str>, body: &Value) -> Answer {
        let mut received = Received {
            method: "POST".to_owned(),
            path: "/gateway/msteams".to_owned(),
            headers: authorization
                .map(|value| ("authorization".to_owned(), value.to_owned()))
                .into_iter()
                .collect(),
            body: String::new(),
        };
        if let Some(answer) = endpoint::before_body(&world.gateways, Route::MsTeams, &received) {
            return answer;
        }
        received.body = body.to_string();
        endpoint::answer(&world.gateways, Route::MsTeams, &received).await
    }

    async fn sent(world: &World, api: &StandIn, body: &Value) -> Answer {
        let bearer = format!("Bearer {}", signed("k1", "signing-key.der", &claims(api)));
        asked(world, Some(&bearer), body).await
    }

    async fn places(world: &World) -> Vec<Place> {
        let msteams = world.gateways.msteams.as_ref().unwrap();
        msteams.store.lock().await.places().to_vec()
    }

    #[tokio::test]
    async fn a_person_who_adds_the_app_is_written_down_and_let_go_of_when_they_take_it_away() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-in-adds", &api).await;
        assert_eq!(
            Route::of(&world.gateways, "/gateway/msteams"),
            Some(Route::MsTeams)
        );
        assert_eq!(sent(&world, &api, &installation(&api, "add")).await.status, 200);
        let known = places(&world).await;
        assert_eq!(known.len(), 1);
        assert_eq!(
            (known[0].person.as_str(), known[0].conversation.as_str()),
            (DANA, "a:chat/dana")
        );
        assert!(known[0].addresses.is_empty());
        // The endpoint waited for nobody. The next turn asks Microsoft who they are, with the ids as parts of the
        // path, and is told both of their addresses.
        world.pass().await;
        let known = places(&world).await;
        assert_eq!(known[0].addresses, ["dana@example.com", "dana.reed@example.com"]);
        assert_eq!(known[0].name, "Dana Reed");
        let asked_for = api.asked();
        let member = asked_for
            .iter()
            .find(|asked| asked.named().contains("/members/"))
            .unwrap();
        assert_eq!(
            member.named(),
            "GET /amer/v3/conversations/a%3Achat%2Fdana/members/29%3Adana"
        );
        assert_eq!(
            member.header("authorization"),
            Some("Bearer bot-token-MUST-NOT-LEAK")
        );

        // The same said again, in the other form it comes in, changes nothing and asks nothing: who they are was said
        // today, and they were greeted. A message that goes to nobody is answered, and kept nowhere.
        let before = api.asked().len();
        let mut update = installation(&api, "");
        update["type"] = json!("conversationUpdate");
        update["membersAdded"] = json!([{"id": format!("28:{APP_ID}")}, {"id": "29:dana"}]);
        let mut message = installation(&api, "");
        message["type"] = json!("message");
        message["text"] = json!("WORDS-NOBODY-KEEPS");
        assert_eq!(sent(&world, &api, &update).await.status, 200);
        world.pass().await;
        assert_eq!(places(&world).await, known);
        assert_eq!(api.asked().len(), before);
        assert_eq!(sent(&world, &api, &message).await.status, 200);
        assert_eq!(api.asked().len(), before + 1);
        let file = std::fs::read_to_string(world.data.join("gateway/msteams.json")).unwrap();
        assert!(!file.contains("WORDS-NOBODY-KEEPS"));

        // An edit is none of these, and a person who takes the app away is let go of with their addresses.
        message["type"] = json!("messageUpdate");
        assert!(sent(&world, &api, &message).await.body.contains("ignored"));
        assert_eq!(
            sent(&world, &api, &installation(&api, "remove")).await.status,
            200
        );
        assert!(places(&world).await.is_empty());
        let file = std::fs::read_to_string(world.data.join("gateway/msteams.json")).unwrap();
        assert!(!file.contains("dana"));
    }

    /// What Dana writes: `root` is the first message of the thread, her own message's id where it is in none.
    fn wrote(api: &StandIn, id: &str, root: &str, text: &str) -> Value {
        let mut message = installation(api, "");
        message["type"] = json!("message");
        message["id"] = json!(id);
        message["text"] = json!(text);
        message["textFormat"] = json!("plain");
        message["channelData"]["chat"] = json!({"id": "19:dana@unq.gbl.spaces"});
        message["channelData"]["replyChain"] = json!({"id": root});
        message
    }

    /// What was posted and what was marked since `from`: each request's name and, of a post, its text.
    fn done(api: &StandIn, from: usize) -> Vec<(String, String)> {
        let asked = api.asked().into_iter().skip(from);
        let is_of_a_chat = |asked: &Asked| {
            let named = asked.named();
            ["/activities", "/replyChains/", "/reactions/"]
                .iter()
                .any(|part| named.contains(part))
        };
        asked
            .filter(is_of_a_chat)
            .map(|asked| {
                let body: Value = serde_json::from_str(asked.body()).unwrap_or(Value::Null);
                (asked.named(), body["text"].as_str().unwrap_or("").to_owned())
            })
            .collect()
    }

    const BELOW: &str = "POST /amer/v3/conversations/a%3Achat%2Fdana/activities";

    fn in_thread(root: &str) -> String {
        format!("POST /amer/v3/conversations/19%3Adana%40unq.gbl.spaces/replyChains/{root}")
    }

    fn arrow(id: &str) -> String {
        format!(
            "PUT /amer/v3/conversations/a%3Achat%2Fdana/activities/{id}/reactions/27a1_blackrightwardsarrow"
        )
    }

    /// A world in which Dana has the app and was greeted.
    async fn with_dana(name: &str, api: &StandIn) -> World {
        let mut world = World::with_msteams(name, api).await;
        assert_eq!(sent(&world, api, &installation(api, "add")).await.status, 200);
        greet_all(&mut world).await;
        world
    }

    /// The turns that find out who is new, and greet them once nothing more is to be said of it.
    async fn greet_all(world: &mut World) {
        world.pass().await;
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        world.pass().await;
    }

    fn quoting(mut message: Value, quoted: &[&str]) -> Value {
        let mark = |id: &&str| format!("<quoted messageId=\"{id}\"/>");
        let marks: String = quoted.iter().map(mark).collect();
        message["text"] = json!(format!("{marks}\n{}", message["text"].as_str().unwrap()));
        let entity =
            |id: &&str| json!({"type": "quotedReply", "quotedReply": {"messageId": id, "preview": "WORDS"}});
        let mut entities: Vec<Value> = quoted.iter().map(entity).collect();
        entities.push(json!({"type": "clientInfo", "platform": "Web"}));
        message["entities"] = json!(entities);
        message
    }

    #[tokio::test]
    async fn an_answer_that_quotes_a_sessions_message_reaches_that_session() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-quote", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        let asked = world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        world.pass().await;

        let from = api.asked().len();
        let answer = quoting(wrote(&api, "150", "150", "It works."), &["1700000000100"]);
        sent(&world, &api, &answer).await;
        assert_eq!(done(&api, from), [(arrow("150"), String::new())]);
        let inbox = world.ops.inbox().await;
        assert_eq!(inbox[0]["reply_to"], json!(asked));
        assert_eq!(inbox[0]["summary"], json!("Microsoft Teams: It works."));
        let body = inbox[0]["body"].as_str().unwrap();
        assert!(
            body.contains("\n\nIt works.\n\n") && !body.contains("quoted"),
            "{body}"
        );
        // The session's next word is in a thread under the answer, where the person can write as well.
        let from = api.asked().len();
        world
            .ops
            .send(&gateway, "Thank you.", "", inbox[0]["message_id"].as_str())
            .await;
        world.pass().await;
        assert_eq!(done(&api, from)[0].0, in_thread("150"));

        // A quote of a message that is no session's goes nowhere, one with nothing under it has no words, and a line `to:`
        // under a quote is for whom it names.
        for (id, quoted, text, says) in [
            (
                "160",
                "999",
                "It works.",
                "does not know which session it answers",
            ),
            ("170", "1700000000100", "", "because it has no text"),
            ("180", "1700000000100", "to: login-fxi\nLook", "login-fxi"),
        ] {
            let from = api.asked().len();
            sent(&world, &api, &quoting(wrote(&api, id, id, text), &[quoted])).await;
            let told = done(&api, from);
            assert_eq!(told.len(), 1, "{id}");
            assert!(told[0].1.contains(says), "{}", told[0].1);
        }
        assert_eq!(world.ops.inbox().await.len(), 1);
    }

    const NEVER_READ: &str = "Your message to <b>payments-api</b> was not read in 7 days, and it is no longer kept. Write it again if it still matters.";

    /// Dana writes to the session, in a message of its own for each of `ids`.
    async fn write_to_the_session(world: &World, api: &StandIn, ids: &[&str]) {
        let tail = &world.ops.session[world.ops.session.len() - 5..];
        for id in ids {
            let text = format!("to: {tail}\nhello");
            sent(world, api, &wrote(api, id, id, &text)).await;
        }
        assert_eq!(world.ops.inbox().await.len(), ids.len());
    }

    /// Days later. The gateway's own session has ended by then, and its next turn only finds that out.
    async fn days_later(world: &mut World, days: i64) {
        world.after_days(days);
        let tallies = world.pass().await;
        assert!(tallies.iter().all(|tally| tally.never_read == 0));
    }

    async fn told_never_read(world: &mut World) -> (u32, u32) {
        let tallies = world.pass().await;
        let sum = |of: fn(&crate::gateway::turns::Tally) -> u32| tallies.iter().map(of).sum();
        (sum(|tally| tally.never_read), sum(|tally| tally.retry))
    }

    #[tokio::test]
    async fn a_person_on_teams_whose_message_nobody_read_is_told_so_once_in_its_thread() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-never-read", &api).await;
        write_to_the_session(&world, &api, &["150"]).await;
        let from = api.asked().len();
        days_later(&mut world, 6).await;
        assert_eq!(told_never_read(&mut world).await, (0, 0));
        assert!(done(&api, from).is_empty());
        days_later(&mut world, 8).await;
        assert_eq!(told_never_read(&mut world).await, (1, 0));
        assert_eq!(told_never_read(&mut world).await, (0, 0));
        assert_eq!(done(&api, from), [(in_thread("150"), NEVER_READ.to_owned())]);
    }

    #[tokio::test]
    async fn a_person_who_has_the_app_no_more_is_not_told_that_nobody_read_theirs() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-never-read-gone", &api).await;
        write_to_the_session(&world, &api, &["150"]).await;
        sent(&world, &api, &installation(&api, "remove")).await;
        let from = api.asked().len();
        days_later(&mut world, 8).await;
        assert_eq!(told_never_read(&mut world).await, (0, 0));
        // It is done with: who adds the app again later hears nothing of it.
        sent(&world, &api, &installation(&api, "add")).await;
        greet_all(&mut world).await;
        assert!(done(&api, from).iter().all(|(_, text)| text != NEVER_READ));
    }

    /// A Microsoft that answers every post into a thread with a status, while it is not 200.
    fn with_threads_at(status: &Arc<AtomicU16>) -> impl Fn(&Asked) -> Said + Send + Sync + use<> {
        let status = Arc::clone(status);
        move |asked| match status.load(Ordering::SeqCst) {
            status if status != 200 && asked.named().contains("/replyChains/") => {
                Said::json(status, &json!({})).with("Retry-After", "30")
            }
            _ => microsoft(asked),
        }
    }

    #[tokio::test]
    async fn that_nobody_read_theirs_is_said_once_microsoft_takes_it_again() {
        let status = Arc::new(AtomicU16::new(200));
        let api = StandIn::start(with_threads_at(&status));
        let mut world = with_dana("msteams-in-never-read-busy", &api).await;
        write_to_the_session(&world, &api, &["150", "160"]).await;
        days_later(&mut world, 8).await;
        // Asked to wait, the gateway leaves the chat alone, and gives up neither.
        status.store(429, Ordering::SeqCst);
        let from = api.asked().len();
        assert_eq!(told_never_read(&mut world).await, (0, 2));
        assert_eq!(told_never_read(&mut world).await, (0, 2));
        assert_eq!(done(&api, from).len(), 1);
        status.store(200, Ordering::SeqCst);
        world.gateways.msteams.as_ref().unwrap().pauses_end();
        assert_eq!(told_never_read(&mut world).await, (2, 0));
    }

    #[tokio::test]
    async fn that_nobody_read_theirs_is_not_tried_again_once_microsoft_has_refused_it() {
        let status = Arc::new(AtomicU16::new(200));
        let api = StandIn::start(with_threads_at(&status));
        let mut world = with_dana("msteams-in-never-read-refused", &api).await;
        write_to_the_session(&world, &api, &["150"]).await;
        days_later(&mut world, 8).await;
        status.store(500, Ordering::SeqCst);
        let from = api.asked().len();
        // The server's line has the status, where Microsoft gave no word of its own.
        assert_eq!(world.pass().await[0].codes, ["500"]);
        assert_eq!(told_never_read(&mut world).await, (0, 0));
        assert_eq!(done(&api, from).len(), 1);
    }

    /// The older form of a quote: a block in the message's HTML, which the writer's client makes, and no entity.
    fn with_a_block(mut message: Value, quoted: &str) -> Value {
        let words = message["text"].as_str().unwrap();
        let html = format!(
            "<blockquote itemscope=\"\" itemtype=\"http://schema.skype.com/Reply\" itemid=\"{quoted}\">\
             <strong itemprop=\"mri\" itemid=\"28:bot\">Brigade</strong><span itemprop=\"time\" itemid=\"{quoted}\"></span>\
             <p itemprop=\"preview\">WORDS</p></blockquote>\n<p>{words}</p>"
        );
        message["attachments"] = json!([{"contentType": "text/html", "content": html}]);
        message
    }

    #[tokio::test]
    async fn a_quote_in_the_older_form_counts_for_a_sessions_message_in_that_chat_alone() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-older-quote", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        let asked = world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        world.pass().await;

        let from = api.asked().len();
        let answer = with_a_block(wrote(&api, "150", "150", "It works."), "1700000000100");
        sent(&world, &api, &answer).await;
        assert_eq!(done(&api, from), [(arrow("150"), String::new())]);
        let inbox = world.ops.inbox().await;
        assert_eq!(inbox[0]["reply_to"], json!(asked));
        let body = inbox[0]["body"].as_str().unwrap();
        assert!(
            body.contains("\n\nIt works.\n\n") && !body.contains("WORDS"),
            "{body}"
        );

        // A message of nobody's, and the person's own one, which went on to the session.
        for (id, quoted) in [("160", "999"), ("170", "150")] {
            let from = api.asked().len();
            let answer = with_a_block(wrote(&api, id, id, "And now?"), quoted);
            sent(&world, &api, &answer).await;
            let told = done(&api, from);
            assert_eq!(told.len(), 1, "{id}");
            assert!(told[0].1.contains("does not know which session it answers"));
        }
        // Where Microsoft says which message is quoted, the block says nothing.
        let from = api.asked().len();
        let answer = quoting(wrote(&api, "180", "180", "And now?"), &["999"]);
        sent(&world, &api, &with_a_block(answer, "1700000000100")).await;
        assert!(
            done(&api, from)[0]
                .1
                .contains("does not know which session it answers")
        );
        assert_eq!(world.ops.inbox().await.len(), 1);
    }

    #[tokio::test]
    async fn the_line_a_refusal_gives_writes_to_the_session_it_names() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-given-line", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        world.pass().await;
        let from = api.asked().len();
        sent(&world, &api, &wrote(&api, "150", "150", "It works.")).await;
        let told = done(&api, from)[0].1.clone();
        let line = told
            .split("<code>")
            .nth(1)
            .unwrap()
            .split("</code>")
            .next()
            .unwrap();
        assert!(world.ops.inbox().await.is_empty());

        let again = format!("{line}\nIt works.");
        sent(&world, &api, &wrote(&api, "160", "160", &again)).await;
        let inbox = world.ops.inbox().await;
        assert_eq!(inbox.len(), 1, "{told}");
        assert!(inbox[0]["body"].as_str().unwrap().contains("\n\nIt works.\n\n"));
    }

    /// Two sessions that are there have the name, and one that is not.
    async fn three_of_a_name(world: &World) -> [String; 2] {
        let gone = world.ops.another("payments-api").await;
        let close = json!({"session_id": gone});
        world.ops.administer("/v1/session/close", &close).await;
        let there = world.ops.another("payments-api").await;
        assert_eq!(
            world
                .ops
                .roster()
                .await
                .iter()
                .filter(|one| one["state"] == "offline")
                .count(),
            1
        );
        [&there, &world.ops.session].map(|id| id[id.len() - 5..].to_owned())
    }

    #[tokio::test]
    async fn a_name_of_several_sessions_is_answered_with_those_that_are_there() {
        let api = StandIn::start(microsoft);
        let world = with_dana("msteams-in-several", &api).await;
        let tails = three_of_a_name(&world).await;
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "150", "150", "to: payments-api\nIt works."),
        )
        .await;
        let told = done(&api, from)[0].1.clone();
        assert!(
            told.starts_with("The message was not sent: 2 sessions that are there now have the name "),
            "{told}"
        );
        for tail in &tails {
            assert_eq!(told.matches(&format!("<code>{tail}</code>")).count(), 1, "{told}");
        }
        assert!(
            told.contains("Please start a new message with a line <code>to: "),
            "{told}"
        );
        assert!(!told.contains("Sessions on Brigade team"), "one list: {told}");
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn an_older_quote_that_counts_for_nothing_leaves_a_thread_its_session() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-older-in-thread", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        world.pass().await;
        // A message of nobody's, the person's own one before it, and the session's.
        for (n, quoted) in ["999", "151", "1700000000100"].iter().enumerate() {
            let id = format!("15{}", n + 1);
            let from = api.asked().len();
            let word = with_a_block(wrote(&api, &id, "1700000000100", "It works."), quoted);
            sent(&world, &api, &word).await;
            assert_eq!(done(&api, from), [(arrow(&id), String::new())], "{quoted}");
            assert_eq!(world.ops.inbox().await.len(), n + 1, "{quoted}");
        }
    }

    #[tokio::test]
    async fn a_plain_word_in_a_thread_with_two_sessions_is_told_which_of_them_has_it() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-two", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        world.pass().await;
        let other = world.ops.another("login-fix").await;
        let root = "1700000000100";
        let to_other = format!("to: {}\nAnd yours?", &other[other.len() - 5..]);
        sent(&world, &api, &wrote(&api, "150", root, &to_other)).await;

        let from = api.asked().len();
        sent(&world, &api, &wrote(&api, "160", root, "Go on.")).await;
        let told = done(&api, from);
        assert_eq!(told[0].0, arrow("160"));
        assert!(told[1].1.starts_with("Sent to <b>login-fix</b>"), "{}", told[1].1);
        // A quote of the bot's own words says no more.
        let from = api.asked().len();
        let more = quoting(wrote(&api, "165", root, "And on."), &["1700000000200"]);
        sent(&world, &api, &more).await;
        let told = done(&api, from);
        assert!(told[1].1.starts_with("Sent to <b>login-fix</b>"), "{told:?}");
        // A quote of a session's says which.
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &quoting(wrote(&api, "170", root, "It works."), &[root]),
        )
        .await;
        assert_eq!(done(&api, from), [(arrow("170"), String::new())]);
        assert_eq!(world.ops.inbox().await.len(), 1);
        // Quotes of both name neither.
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &quoting(wrote(&api, "180", "180", "Both."), &[root, "150"]),
        )
        .await;
        assert!(
            done(&api, from)[0]
                .1
                .contains("does not know which session it answers")
        );
    }

    #[tokio::test]
    async fn where_the_arrow_is_not_taken_the_words_say_that_it_went_on() {
        let api = StandIn::start(|asked| {
            if asked.named().contains("/reactions/") {
                Said::json(429, &json!({}))
            } else {
                microsoft(asked)
            }
        });
        let world = with_dana("msteams-in-no-arrow", &api).await;
        let tail = world.ops.session[world.ops.session.len() - 5..].to_owned();
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "20", "20", &format!("to: {tail}\nHello")),
        )
        .await;
        let told = done(&api, from);
        assert!(
            told.last().unwrap().1.starts_with("Sent to <b>payments-api</b>"),
            "{told:?}"
        );
        assert_eq!(world.ops.inbox().await.len(), 1);
    }

    #[tokio::test]
    async fn a_guest_of_the_directory_writes_whatever_directory_they_come_from() {
        let api = StandIn::start(|asked| {
            if asked.named().contains("/members/") {
                let guest =
                    json!({"aadObjectId": DANA, "tenantId": APP_ID, "userRole": "guest", "name": "Dana"});
                Said::json(200, &guest)
            } else {
                microsoft(asked)
            }
        });
        let world = with_dana("msteams-in-guest", &api).await;
        sent(&world, &api, &wrote(&api, "20", "20", "to: payments-api\nHello")).await;
        assert_eq!(world.ops.inbox().await.len(), 1);
    }

    #[tokio::test]
    async fn an_answer_in_a_thread_reaches_the_session_and_its_next_message_comes_into_the_same_thread() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-thread", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        let asked = world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        let from = api.asked().len();
        world.pass().await;
        let posted = done(&api, from);
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].0, BELOW);
        assert!(
            posted[0]
                .1
                .contains("To answer, reply to this message with a quote.")
        );

        let from = api.asked().len();
        let answer = wrote(&api, "1700000000150", "1700000000100", "It works in Safari now.");
        assert_eq!(sent(&world, &api, &answer).await.status, 200);
        let inbox = world.ops.inbox().await;
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0]["reply_to"], json!(asked));
        let body = inbox[0]["body"].as_str().unwrap();
        assert!(
            body.contains("It works in Safari now.") && body.contains(DANA),
            "{body}"
        );
        // The arrow says all of it.
        assert_eq!(done(&api, from), [(arrow("1700000000150"), String::new())]);

        let from = api.asked().len();
        let answered = inbox[0]["message_id"].as_str().unwrap();
        world.ops.send(&gateway, "Thank you.", "", Some(answered)).await;
        assert_eq!(world.pass().await[0].delivered, 1);
        let posted = done(&api, from);
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].0, in_thread("1700000000100"));
        assert!(posted[0].1.ends_with("<br><br>Thank you."), "{}", posted[0].1);

        // What the person writes below it all is sent to nobody, and they are sent to that thread.
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "1700000000240", "1700000000240", "Is it quick?"),
        )
        .await;
        assert!(
            done(&api, from)[0]
                .1
                .contains("<b>payments-api</b>, write in the thread where it answered you.")
        );

        // And the person's next word in it goes to the session again.
        let more = wrote(&api, "1700000000250", "1700000000100", "And now it is quick.");
        sent(&world, &api, &more).await;
        assert_eq!(world.ops.inbox().await.len(), 2);
    }

    #[tokio::test]
    async fn an_answer_typed_below_is_sent_to_nobody_and_told_which_session_wrote_last() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-below", &api).await;
        // Before a session has written, there is none to name.
        let from = api.asked().len();
        sent(&world, &api, &wrote(&api, "1", "1", "Hello?")).await;
        assert!(
            done(&api, from)[0]
                .1
                .contains("To write to a session, start a new message")
        );

        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        world
            .ops
            .send(&gateway, "to: dana@example.com\n\nDoes it work?", "", None)
            .await;
        world.pass().await;
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "1700000000150", "1700000000150", "It works."),
        )
        .await;
        let told = done(&api, from);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, BELOW);
        assert!(told[0].1.contains(
            "because it names no session.<br><br>To answer <b>payments-api</b>, choose <b>Reply with quote</b> on its message. Or start a new message with a line <code>to: "
        ));

        // In a thread of no session's, the answer is in that thread.
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "1700000000160", "1700000000150", "It works."),
        )
        .await;
        let told = done(&api, from);
        assert_eq!(told[0].0, in_thread("1700000000150"));
        assert!(told[0].1.contains("does not know which session it answers"));
        // A picture alone has no words, and is not taken for an answer.
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "1700000000170", "1700000000100", " \n"),
        )
        .await;
        assert!(done(&api, from)[0].1.contains("because it has no text"));
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn a_person_sees_the_sessions_and_writes_to_one_first() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-first", &api).await;
        let tail = world.ops.session[world.ops.session.len() - 5..].to_owned();
        let from = api.asked().len();
        sent(&world, &api, &wrote(&api, "10", "10", "sessions")).await;
        sent(&world, &api, &wrote(&api, "11", "11", "help")).await;
        let told = done(&api, from);
        assert!(
            told[0].1.contains(&format!("<code>{tail}</code> payments-api")),
            "{}",
            told[0].1
        );
        assert!(!told[0].1.contains("teams-gateway"));
        assert!(told[1].1.starts_with("This is Brigade."));

        // By its name: which session has it, under the message.
        let from = api.asked().len();
        let first = wrote(&api, "20", "20", "to: payments-api\nDoes the page need it too?");
        sent(&world, &api, &first).await;
        let told = done(&api, from);
        assert_eq!(told[0].0, arrow("20"));
        assert_eq!(told[1].0, in_thread("20"));
        assert!(
            told[1].1.starts_with("Sent to <b>payments-api</b>")
                && told[1].1.ends_with("Its answer comes in this thread.")
        );
        let inbox = world.ops.inbox().await;
        assert!(
            inbox[0]["body"]
                .as_str()
                .unwrap()
                .contains("Does the page need it too?")
        );
        assert_eq!(inbox[0]["reply_to"], Value::Null);
        // Its answer comes into the thread that the person's message began.
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        let from = api.asked().len();
        world
            .ops
            .send(&gateway, "It does.", "", inbox[0]["message_id"].as_str())
            .await;
        world.pass().await;
        assert_eq!(done(&api, from)[0].0, in_thread("20"));

        // By its characters the arrow is enough, and a name that nobody has goes nowhere.
        let from = api.asked().len();
        sent(
            &world,
            &api,
            &wrote(&api, "30", "30", &format!("to: {tail}\nAnd here?")),
        )
        .await;
        assert_eq!(done(&api, from), [(arrow("30"), String::new())]);
        let from = api.asked().len();
        sent(&world, &api, &wrote(&api, "40", "40", "to: login-fxi\nAnd here?")).await;
        let told = done(&api, from);
        assert_eq!((told.len(), told[0].0.as_str()), (1, BELOW));
        assert!(told[0].1.contains("login-fxi") && told[0].1.contains(&tail));
        assert_eq!(world.ops.inbox().await.len(), 2);
    }

    #[tokio::test]
    async fn a_delivery_made_twice_is_carried_once_and_answered_once() {
        let api = StandIn::start(microsoft);
        let world = with_dana("msteams-in-twice", &api).await;
        let from = api.asked().len();
        let good = wrote(&api, "20", "20", "to: payments-api\nOnce");
        let bad = wrote(&api, "21", "21", "Once");
        for _ in 0..2 {
            for body in [&good, &bad] {
                assert_eq!(sent(&world, &api, body).await.status, 200);
            }
        }
        assert_eq!(world.ops.inbox().await.len(), 1);
        assert_eq!(done(&api, from).len(), 3);
        // Another message with that id in another chat is another message.
        let mut elsewhere = with(&good, "/conversation/id", json!("a:chat/another"));
        elsewhere["text"] = json!("to: payments-api\nAgain");
        sent(&world, &api, &elsewhere).await;
        assert_eq!(world.ops.inbox().await.len(), 2);
    }

    #[tokio::test]
    async fn a_delivery_that_comes_while_the_first_is_carried_or_after_a_crash_is_carried_once() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-again", &api).await;
        let from = api.asked().len();
        let message = wrote(&api, "20", "20", "to: payments-api\nOnce");
        let (first, second) = tokio::join!(sent(&world, &api, &message), sent(&world, &api, &message));
        assert_eq!((first.status, second.status), (200, 500));
        assert_eq!(done(&api, from).len(), 2);
        // The server ended after the send, and before it wrote down that there was one.
        world.crash_of("msteams.json", |state| {
            state["threads"] = json!([]);
            state["received"] = json!([]);
        });
        assert_eq!(sent(&world, &api, &message).await.status, 200);
        let inbox = world.ops.inbox().await;
        assert_eq!(inbox.len(), 1);
        // The session's answer finds the thread all the same.
        world.pass().await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        let from = api.asked().len();
        let answered = inbox[0]["message_id"].as_str();
        world.ops.send(&gateway, "Twice?", "", answered).await;
        world.pass().await;
        assert_eq!(done(&api, from)[0].0, in_thread("20"));
    }

    #[tokio::test]
    async fn a_second_message_in_a_thread_is_the_one_that_is_answered() {
        let api = StandIn::start(microsoft);
        let mut world = with_dana("msteams-in-second", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        sent(&world, &api, &wrote(&api, "20", "20", "to: payments-api\nHello")).await;
        let first = world.ops.inbox().await[0]["message_id"].clone();
        let second = world.ops.send(&gateway, "Which page?", "", first.as_str()).await;
        world.pass().await;
        sent(&world, &api, &wrote(&api, "30", "20", "The first.")).await;
        assert_eq!(world.ops.inbox().await[1]["reply_to"], json!(second));
    }

    #[tokio::test]
    async fn one_persons_threads_and_sessions_are_nobody_elses() {
        const PAT: &str = "aaaaaaaa-0000-4000-8000-000000000001";
        let api = StandIn::start(|asked| {
            if asked.named().ends_with("/members/29%3Apat") {
                Said::json(
                    200,
                    &json!({"id": "29:pat", "aadObjectId": PAT, "name": "Pat Wells"}),
                )
            } else {
                microsoft(asked)
            }
        });
        let mut world = with_dana("msteams-in-nobody-elses", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await.session_id;
        world
            .ops
            .send(&gateway, "to: dana@example.com\n\nFor Dana alone.", "", None)
            .await;
        world.pass().await;
        for (id, root, says) in [
            (
                "1700000000150",
                "1700000000100",
                "does not know which session it answers",
            ),
            ("1700000000160", "1700000000160", "To write to a session, start"),
        ] {
            let mut pats = wrote(&api, id, root, "What was that?");
            pats["from"] = json!({"id": "29:pat", "aadObjectId": PAT});
            pats["conversation"]["id"] = json!("a:chat/pat");
            pats["channelData"]["chat"]["id"] = json!("19:pat@unq.gbl.spaces");
            let from = api.asked().len();
            sent(&world, &api, &pats).await;
            let told = done(&api, from);
            assert!(told[0].1.contains(says), "{}", told[0].1);
            assert!(!told[0].1.contains("payments-api"));
            // A quote finds no message of another's chat either.
            let from = api.asked().len();
            pats["id"] = json!(format!("{id}1"));
            pats["channelData"]["replyChain"]["id"] = pats["id"].clone();
            sent(&world, &api, &quoting(pats.clone(), &["1700000000100"])).await;
            let told = done(&api, from);
            assert!(told[0].1.contains("does not know which session it answers"));
            // Nor does one in the older form.
            let from = api.asked().len();
            pats["id"] = json!(format!("{id}2"));
            pats["channelData"]["replyChain"]["id"] = pats["id"].clone();
            sent(&world, &api, &with_a_block(pats, "1700000000100")).await;
            let told = done(&api, from);
            assert!(told[0].1.contains("does not know which session it answers"));
        }
        assert!(world.ops.inbox().await.is_empty());

        // Dana's chat is another one now. The answer to what they wrote in the old one is not posted into its thread.
        sent(&world, &api, &wrote(&api, "20", "20", "to: payments-api\nHello")).await;
        let hello = world.ops.inbox().await[0]["message_id"].clone();
        sent(&world, &api, &installation(&api, "remove")).await;
        let mut again = installation(&api, "add");
        again["conversation"]["id"] = json!("a:chat/new");
        again["channelData"]["chat"] = json!({"id": "19:new@unq.gbl.spaces"});
        sent(&world, &api, &again).await;
        world.pass().await;
        let from = api.asked().len();
        world
            .ops
            .send(&gateway, "Hello yourself.", "", hello.as_str())
            .await;
        world.pass().await;
        let told = done(&api, from);
        assert_eq!(told[0].0, BELOW.replace("dana", "new"));
        assert!(
            told[0]
                .1
                .contains("To answer, reply to this message with a quote.")
        );
    }

    #[tokio::test]
    async fn chats_that_take_no_greeting_now_do_not_hold_up_another() {
        let api = StandIn::start(|asked| {
            let named = asked.named();
            if named.contains("unsaid/members/") {
                Said::json(503, &json!({}))
            } else if named.contains("/members/") {
                let n = named.chars().last().unwrap();
                let person = format!("aaaaaaaa-0000-4000-8000-00000000000{n}");
                Said::json(200, &json!({"name": "Somebody", "aadObjectId": person}))
            } else if named.contains("busy") {
                Said::json(503, &json!({}))
            } else {
                microsoft(asked)
            }
        });
        let mut world = World::with_msteams("msteams-in-busy", &api).await;
        for (n, chat) in ["busy1", "busy2", "busy3", "busy4", "busy5", "unsaid", "fine"]
            .iter()
            .enumerate()
        {
            let mut add = installation(&api, "add");
            add["conversation"]["id"] = json!(chat);
            add["from"] = json!({"id": format!("29:{n}"), "aadObjectId": format!("aaaaaaaa-0000-4000-8000-00000000000{n}")});
            sent(&world, &api, &add).await;
        }
        for _ in 0..3 {
            greet_all(&mut world).await;
        }
        let told: Vec<String> = done(&api, 0).into_iter().map(|(named, _)| named).collect();
        let to = |chat: &str| told.iter().filter(|named| named.contains(chat)).count();
        // A chat that Microsoft says to try later is left alone meanwhile, and one it has said nothing of gets nothing.
        assert_eq!((to("busy"), to("unsaid"), to("fine")), (5, 0, 1), "{told:?}");
    }

    #[tokio::test]
    async fn a_message_the_gateway_failed_on_is_told_to_the_person_and_not_sent_when_it_comes_again() {
        let api = StandIn::start(microsoft);
        let world = with_dana("msteams-in-failed", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        let membership = {
            let store = world.gateways.msteams.as_ref().unwrap().store.lock().await;
            store
                .membership(&gateway.team_ref, Kind::MsTeams)
                .unwrap()
                .clone()
        };
        // The team's owner ended the gateway's membership, so its roster is refused.
        world
            .ops
            .administer(
                "/v1/team/revoke-member",
                &json!({"team_ref": gateway.team_ref, "principal_ref": membership.principal_ref}),
            )
            .await;
        let from = api.asked().len();
        let message = wrote(&api, "20", "20", "to: payments-api\nHello");
        for _ in 0..2 {
            assert_eq!(sent(&world, &api, &message).await.status, 200);
        }
        let told = done(&api, from);
        assert_eq!(told.len(), 1);
        assert!(
            told[0].1.contains("something went wrong on the Brigade server"),
            "{}",
            told[0].1
        );
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn nobody_writes_to_a_session_whom_microsoft_does_not_know_in_the_chat() {
        for (what, member, says) in [
            (
                "nobody of the chat",
                (404, json!({"error": {"code": "MemberNotFoundInConversation"}})),
                "only people of this organization's directory",
            ),
            (
                "somebody of another directory",
                (
                    200,
                    json!({"id": "29:dana", "aadObjectId": DANA, "tenantId": APP_ID}),
                ),
                "only people of this organization's directory",
            ),
            (
                "Microsoft does not say",
                (503, json!({})),
                "Microsoft did not say who you are",
            ),
        ] {
            let api = StandIn::start(move |asked| {
                if asked.named().contains("/members/") {
                    Said::json(member.0, &member.1)
                } else {
                    microsoft(asked)
                }
            });
            let world = World::with_msteams("msteams-in-stranger", &api).await;
            let from = api.asked().len();
            for (id, text) in [("20", "to: payments-api\nHello"), ("21", "sessions")] {
                assert_eq!(
                    sent(&world, &api, &wrote(&api, id, id, text)).await.status,
                    200,
                    "{what}"
                );
            }
            let told = done(&api, from);
            assert_eq!(told.len(), 2, "{what}");
            for (_, text) in told {
                assert!(
                    text.contains(says) && !text.contains("payments-api"),
                    "{what}: {text}"
                );
            }
            assert!(world.ops.inbox().await.is_empty(), "{what}");
        }
    }

    #[tokio::test]
    async fn whoever_adds_the_app_is_greeted_once_and_whoever_had_it_put_there_is_not() {
        let api = StandIn::start(microsoft);
        let ahead = || {
            let mut ahead = installation(&api, "add");
            ahead["channelData"]["settings"] = json!({"backgroundInstall": true});
            ahead
        };
        let mut twin = installation(&api, "");
        twin["type"] = json!("conversationUpdate");
        twin["membersAdded"] = json!([{"id": format!("28:{APP_ID}")}]);

        let mut world = World::with_msteams("msteams-in-greeted", &api).await;
        for body in [&installation(&api, "add"), &twin] {
            sent(&world, &api, body).await;
        }
        assert!(
            done(&api, 0).is_empty(),
            "before Microsoft has said whose chat it is"
        );
        world.pass().await;
        assert!(done(&api, 0).is_empty(), "before all is said of it");
        greet_all(&mut world).await;
        world.pass().await;
        let told = done(&api, 0);
        assert_eq!(told.len(), 1);
        assert!(told[0].1.starts_with("This is Brigade.") && told[0].1.contains("<b>ops</b>"));
        // A new version of the app is no reason to greet again, and taking it away and adding it is.
        for (action, greeted) in [("add-upgrade", 1), ("remove", 1), ("add", 2)] {
            sent(&world, &api, &installation(&api, action)).await;
            // Who somebody is, is asked once a minute at most.
            world.gateways.msteams.as_ref().unwrap().a_minute_passes();
            greet_all(&mut world).await;
            assert_eq!(done(&api, 0).len(), greeted, "{action}");
        }

        // Taken away before the greeting and added again, it waits again for all that is said of it.
        let mut world = World::with_msteams("msteams-in-greeted-later", &api).await;
        let from = api.asked().len();
        sent(&world, &api, &installation(&api, "add")).await;
        world.pass().await;
        sent(&world, &api, &installation(&api, "remove")).await;
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        sent(&world, &api, &twin).await;
        world.pass().await;
        assert!(done(&api, from).is_empty());

        // Microsoft tells of it twice, and only one of the two may say that somebody else did it.
        for (n, twins) in [[ahead(), twin.clone()], [twin.clone(), ahead()]]
            .iter()
            .enumerate()
        {
            let mut world = World::with_msteams(&format!("msteams-in-ahead-{n}"), &api).await;
            let from = api.asked().len();
            for body in twins {
                sent(&world, &api, body).await;
                world.pass().await;
            }
            greet_all(&mut world).await;
            assert!(done(&api, from).is_empty());
            let gateway = world.gateway(Kind::MsTeams).await.session_id;
            for _ in 0..2 {
                world
                    .ops
                    .send(&gateway, "to: dana@example.com\n\nHello", "", None)
                    .await;
                world.pass().await;
            }
            let told = done(&api, from);
            assert!(told[0].1.starts_with(
                "Brigade carries messages between you and the coding sessions of Brigade team <b>ops</b>."
            ));
            assert!(told[1].1.starts_with("<b>payments-api</b>"));
        }
    }

    #[tokio::test]
    async fn where_the_chat_has_no_such_thread_the_text_comes_below() {
        for (status, code) in [(400, "BadArgument"), (404, "ActivityNotFoundInConversation")] {
            let api = StandIn::start(move |asked| {
                if asked.named().contains("/replyChains/") {
                    Said::json(status, &json!({"error": {"code": code}}))
                } else {
                    microsoft(asked)
                }
            });
            let mut world = with_dana("msteams-in-no-threads", &api).await;
            let from = api.asked().len();
            let first = wrote(&api, "20", "20", "to: payments-api\nHello");
            sent(&world, &api, &first).await;
            let told = done(&api, from);
            assert_eq!(told[2].0, BELOW, "{code}");
            assert!(told[2].1.ends_with("Its answer comes here."), "{}", told[2].1);
            let inbox = world.ops.inbox().await;
            let gateway = world.gateway(Kind::MsTeams).await.session_id;
            let from = api.asked().len();
            world
                .ops
                .send(&gateway, "Hello yourself.", "", inbox[0]["message_id"].as_str())
                .await;
            assert_eq!(world.pass().await[0].delivered, 1, "{code}");
            let told = done(&api, from);
            assert_eq!((told.len(), told[1].0.as_str()), (2, BELOW), "{code}");
            assert!(
                told[1]
                    .1
                    .contains("To answer, reply to this message with a quote.")
            );
            // It starts a thread of its own, and an answer there finds the session.
            sent(&world, &api, &wrote(&api, "30", "1700000000100", "And again")).await;
            assert_eq!(world.ops.inbox().await.len(), 2, "{code}");
        }
    }

    #[tokio::test]
    async fn a_request_that_is_not_microsofts_for_this_bot_teaches_nothing() {
        let api = StandIn::start(microsoft);
        let world = World::with_msteams("msteams-in-unsigned", &api).await;
        let body = installation(&api, "add");
        let good = claims(&api);
        let now = note::now().0 / 1_000_000_000;
        let theirs = |kid: &str, claims: &Value| format!("Bearer {}", signed(kid, "signing-key.der", claims));
        let unsigned = {
            let whole = signed("k1", "signing-key.der", &good);
            let (kept, _) = whole.rsplit_once('.').unwrap();
            format!("Bearer {kept}.")
        };
        let no_algorithm = format!(
            "Bearer {}",
            token(
                &key("signing-key.der"),
                &json!({"alg": "none", "kid": "k1"}),
                &good
            )
        );
        let cases = [
            ("no token", None),
            ("another scheme", Some("Basic abc".to_owned())),
            ("no token after the scheme", Some("Bearer ".to_owned())),
            ("no token at all", Some("Bearer abc".to_owned())),
            ("no signature", Some(unsigned)),
            ("no algorithm", Some(no_algorithm)),
            (
                "another's key",
                Some(format!("Bearer {}", signed("k1", "another-key.der", &good))),
            ),
            ("a key nobody published", Some(theirs("k9", &good))),
            ("a key for another channel", Some(theirs("k2", &good))),
            (
                "another issuer",
                Some(theirs(
                    "k1",
                    &with(&good, "/iss", json!("https://sts.windows.net/x/")),
                )),
            ),
            (
                "another bot",
                Some(theirs("k1", &with(&good, "/aud", json!(DIRECTORY)))),
            ),
            (
                "an ended token",
                Some(theirs("k1", &with(&good, "/exp", json!(now - 301)))),
            ),
            (
                "a token that has not begun",
                Some(theirs("k1", &with(&good, "/nbf", json!(now + 400)))),
            ),
            (
                "a token without a service",
                Some(theirs("k1", &with(&good, "/serviceurl", json!("")))),
            ),
        ];
        for (what, authorization) in cases {
            let answer = asked(&world, authorization.as_deref(), &body).await;
            assert_eq!(answer.status, 401, "{what}");
            assert!(places(&world).await.is_empty(), "{what}");
        }
        // The names of keys that nobody published had Microsoft's read once, and not once each.
        let reads = api.asked().iter().filter(|a| a.named() == "GET /keys").count();
        assert_eq!(reads, 1);
        // Clocks may be five minutes apart.
        let just_ended = theirs("k1", &with(&good, "/exp", json!(now - 200)));
        assert_eq!(asked(&world, Some(&just_ended), &body).await.status, 200);
        assert_eq!(places(&world).await.len(), 1);
    }

    #[tokio::test]
    async fn a_request_of_microsofts_for_somebody_else_teaches_nothing() {
        let api = StandIn::start(microsoft);
        let world = World::with_msteams("msteams-in-not-ours", &api).await;
        let good = installation(&api, "add");
        let mut nowhere = good.clone();
        nowhere["channelData"] = json!({});
        nowhere["conversation"]["tenantId"] = json!("");
        let other = json!("eeeeeeee-0000-4000-8000-000000000009");
        for (what, body) in [
            ("another channel", with(&good, "/channelId", json!("skype"))),
            (
                "another service than the signed one",
                with(&good, "/serviceUrl", json!(format!("{}/emea/", api.url))),
            ),
            (
                "another directory",
                with(&good, "/channelData/tenant/id", other.clone()),
            ),
            (
                "a conversation of another directory",
                with(&good, "/conversation/tenantId", other),
            ),
            ("no directory", nowhere),
        ] {
            assert_eq!(sent(&world, &api, &body).await.status, 403, "{what}");
            assert!(places(&world).await.is_empty(), "{what}");
        }
        // A service that was signed and is not Microsoft's gets no token of the bot's.
        let elsewhere = "https://evil.example/amer/";
        let claims = with(&claims(&api), "/serviceurl", json!(elsewhere));
        let bearer = format!("Bearer {}", signed("k1", "signing-key.der", &claims));
        let body = with(&good, "/serviceUrl", json!(elsewhere));
        assert_eq!(asked(&world, Some(&bearer), &body).await.status, 403);
        assert!(places(&world).await.is_empty());
        // What is Microsoft's and nothing the gateway carries is taken and changes nothing.
        for (what, body) in [
            (
                "a team's channel",
                with(&good, "/conversation/conversationType", json!("channel")),
            ),
            (
                "a group chat",
                with(&good, "/conversation/conversationType", json!("groupChat")),
            ),
            (
                "nobody of a directory",
                with(&good, "/from/aadObjectId", json!("")),
            ),
            ("another kind", with(&good, "/type", json!("typing"))),
        ] {
            let answer = sent(&world, &api, &body).await;
            assert_eq!(answer.status, 200, "{what}");
            assert!(places(&world).await.is_empty(), "{what}");
        }
        assert_eq!(sent(&world, &api, &json!(["no activity"])).await.status, 400);
        // No request of these had the bot's token asked for.
        assert!(!api.asked().iter().any(|a| a.named().ends_with("/token")));
    }

    #[tokio::test]
    async fn a_person_who_is_not_who_the_request_said_is_let_go_of_and_one_nobody_names_is_kept() {
        for (what, member, kept) in [
            (
                "another person",
                json!({"id": "29:dana", "aadObjectId": APP_ID, "email": "dana@example.com"}),
                false,
            ),
            (
                "a person of another directory",
                json!({"id": "29:dana", "objectId": DANA, "tenantId": APP_ID, "email": "dana@example.com"}),
                false,
            ),
            (
                "a person of whom only the name is said",
                json!({"id": "29:dana", "name": "Dana Reed", "tenantId": DIRECTORY}),
                false,
            ),
            (
                "a person without an address",
                json!({"id": "29:dana", "objectId": DANA}),
                true,
            ),
            (
                "a person whose app is gone",
                json!({"error": {"code": "BotNotInConversationRoster"}}),
                false,
            ),
            // As when somebody adds the app for another: whoever did it is not in that person's chat.
            (
                "a person who is not in the chat",
                json!({"error": {"code": "NotFound"}, "status": 404}),
                false,
            ),
        ] {
            let api = StandIn::start(move |asked| {
                if asked.named().contains("/members/") {
                    let refused = member["status"]
                        .as_u64()
                        .map_or(403, |status| u16::try_from(status).unwrap());
                    Said::json(if member["error"].is_null() { 200 } else { refused }, &member)
                } else {
                    microsoft(asked)
                }
            });
            let mut world = World::with_msteams("msteams-in-somebody-else", &api).await;
            assert_eq!(sent(&world, &api, &installation(&api, "add")).await.status, 200);
            world.pass().await;
            assert_eq!(places(&world).await.len(), usize::from(kept), "{what}");
        }
    }

    #[tokio::test]
    async fn whoever_is_named_beside_another_persons_chat_costs_that_person_nothing() {
        let api = StandIn::start(|asked| {
            if asked.named().ends_with("/members/29%3Apat") {
                Said::json(404, &json!({"error": {"code": "NotFound"}}))
            } else {
                microsoft(asked)
            }
        });
        let mut world = World::with_msteams("msteams-in-for-another", &api).await;
        let dana = installation(&api, "add");
        let mut pat = with(&dana, "/from/id", json!("29:pat"));
        pat["from"]["aadObjectId"] = json!(APP_ID);
        for body in [&dana, &pat] {
            assert_eq!(sent(&world, &api, body).await.status, 200);
        }
        assert_eq!(places(&world).await.len(), 2);
        world.pass().await;
        let left = places(&world).await;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].person, DANA);
        assert!(left[0].looked_up_at.is_some());
    }

    #[tokio::test]
    async fn without_microsofts_keys_nothing_is_taken_and_they_are_asked_for_once_a_minute() {
        let api = StandIn::start(|_| Said::json(500, &json!({})));
        let world = World::with_msteams("msteams-in-no-keys", &api).await;
        for _ in 0..3 {
            let answer = sent(&world, &api, &installation(&api, "add")).await;
            assert_eq!(answer.status, 503);
        }
        assert_eq!(api.asked().len(), 1);
        assert!(places(&world).await.is_empty());
    }
}
