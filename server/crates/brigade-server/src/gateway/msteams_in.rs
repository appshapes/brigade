//! Microsoft Teams, inbound: what Microsoft tells the bot.
//!
//! Nothing of a request is read before its token holds. What it says is then held against the token and the
//! configuration: the address of the service is the one that was signed and is Microsoft's, and every directory it
//! names is ours. So far the gateway learns one thing from a request, where a person is reached, and lets go of it
//! when they take the app away. What a person writes is not read and not kept.

use brigade_core::Timestamp;
use brigade_gateway::Answer;
use brigade_gateway::msteams::{self as rules, What};
use brigade_gateway::notes::{self, msteams as nt};

use super::Gateways;
use super::endpoint::{Received, answer_busy};
use super::msteams::{MsTeamsSide, Unsigned};
use super::state::Place;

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
    let written = match activity.what {
        What::Ignored(why) => return nt::answer_ignored(why),
        What::Gone { conversation } => msteams.store.lock().await.forget(&conversation),
        // Who they are, the gateway's turn asks Microsoft: the endpoint waits for nobody.
        What::Here(place) => msteams.store.lock().await.learn(Place {
            person: place.person,
            user: place.user,
            name: place.name,
            conversation: place.conversation,
            service_url: place.service_url,
            addresses: Vec::new(),
            looked_up_at: None,
        }),
    };
    match written {
        Ok(()) => nt::answer_taken(),
        Err(why) => {
            gateways.turned_away(&why, now);
            notes::answer_failed("the gateway could not write down what it was told")
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::gateway::endpoint::{self, Route};
    use crate::gateway::standin::{Said, StandIn};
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
        let member = asked_for.last().unwrap();
        assert_eq!(
            member.named(),
            "GET /amer/v3/conversations/a%3Achat%2Fdana/members/29%3Adana"
        );
        assert_eq!(
            member.header("authorization"),
            Some("Bearer bot-token-MUST-NOT-LEAK")
        );

        // The same said again, in the other form it comes in, and a message change nothing and ask nothing: who they
        // are was said today. What the message says is kept nowhere.
        let before = api.asked().len();
        let mut update = installation(&api, "");
        update["type"] = json!("conversationUpdate");
        update["membersAdded"] = json!([{"id": format!("28:{APP_ID}")}, {"id": "29:dana"}]);
        let mut message = installation(&api, "");
        message["type"] = json!("message");
        message["text"] = json!("WORDS-NOBODY-KEEPS");
        for body in [&update, &message] {
            assert_eq!(sent(&world, &api, body).await.status, 200);
        }
        world.pass().await;
        assert_eq!(places(&world).await, known);
        assert_eq!(api.asked().len(), before);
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
