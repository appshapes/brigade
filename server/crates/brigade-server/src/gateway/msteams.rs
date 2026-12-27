//! The bot in Microsoft Teams: whether a request is Microsoft's and for it, its token, and who a person is.
//!
//! A request carries a token that Microsoft signed. [`MsTeamsSide::checked`] is the one place that says whether it
//! holds, and it takes nothing on trust: the signature against the keys Microsoft publishes, that the key signs for
//! Teams, who issued it, that it is for this bot, and the time. The address of the service it names is what a request's
//! own has to equal, and it is one of Microsoft's hosts, because the bot's token is sent there.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use brigade_core::Timestamp;
use brigade_gateway::msteams as rules;
use brigade_gateway::providers::msteams::{self as service, Failed, NoToken};
use brigade_gateway::{HttpRequest, msteams};
use serde::Deserialize;
use tokio::sync::Mutex;

use super::Gateways;
use super::client::Reply;
use super::config::{self, Secret};
use super::state::{Place, Store};
use crate::jwt::{self, Key, Keys};

/// The file of the gateway's bookkeeping, beside `state.json`.
pub const STORE: &str = "msteams.json";

/// How far Microsoft's clock and this one may be apart, in seconds: the five minutes its page names.
const CLOCKS_APART: i64 = 300;

/// How long before its end a token of the bot's is asked for anew.
const RENEWED_BEFORE: Duration = Duration::from_secs(300);

/// How long nobody asks again for what Microsoft refused or did not answer: the bot's token, or its keys.
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// How long what Microsoft says of who a person is stands: an address can become somebody else's.
const KNOWN_FOR_SECONDS: i64 = 24 * 60 * 60;

/// For how long a chat that is written to too fast is left alone, where Microsoft does not say, and at most.
const PAUSE: u64 = 5;
const LONGEST_PAUSE: u64 = 600;

/// The bot every Teams gateway of the server speaks through.
pub struct MsTeamsSide {
    /// The bookkeeping: memberships, thread rows and people's places.
    pub store: Mutex<Store>,
    /// The bot's name, as people see it.
    pub bot_name: String,
    app_id: String,
    app_secret: Secret,
    directory: String,
    stand_in: Option<String>,
    keys: Mutex<Published>,
    token: Mutex<Held>,
    /// Until when a chat is not written to, because Microsoft asked for a pause.
    pauses: std::sync::Mutex<HashMap<String, Instant>>,
}

/// The keys as they were last read.
#[derive(Default)]
struct Published {
    keys: Vec<Key>,
    read_at: Option<Instant>,
    failed_at: Option<Instant>,
}

/// The bot's token.
enum Held {
    None,
    Token { token: String, until: Instant },
    Refused { at: Instant, why: NoToken },
}

/// What a request's token says, as far as it is used.
#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    exp: i64,
    #[serde(default)]
    nbf: i64,
    // Microsoft's page writes it one way and its own kits another.
    #[serde(default, alias = "serviceUrl")]
    serviceurl: String,
}

/// Why a request is not taken for Microsoft's.
#[derive(Debug, PartialEq, Eq)]
pub enum Unsigned {
    /// Its token does not hold: what is wrong with it, for the server's own line.
    Token(&'static str),
    /// Microsoft's keys could not be read, so nothing can be said of it.
    Keys,
}

#[derive(Deserialize)]
struct Metadata {
    jwks_uri: String,
}

impl MsTeamsSide {
    /// The bot of a configuration, with nothing asked of Microsoft yet.
    #[must_use]
    pub fn new(config: config::MsTeams, store: Store) -> Self {
        Self {
            store: Mutex::new(store),
            bot_name: config.bot_name,
            app_id: config.app_id,
            app_secret: config.app_secret,
            directory: config.directory,
            stand_in: config.stand_in,
            keys: Mutex::new(Published::default()),
            token: Mutex::new(Held::None),
            pauses: std::sync::Mutex::new(HashMap::new()),
        }
    }

    /// Whether every directory a request names is the configured one, and it names one.
    #[must_use]
    pub fn is_of_the_directory(&self, directories: &[String]) -> bool {
        !directories.is_empty()
            && directories
                .iter()
                .all(|id| id.eq_ignore_ascii_case(&self.directory))
    }

    /// Whether the bot's token may be sent to an address.
    #[must_use]
    pub fn is_the_service(&self, url: &str) -> bool {
        match &self.stand_in {
            Some(stand_in) => url
                .strip_prefix(stand_in.as_str())
                .is_some_and(|rest| rest.starts_with('/')),
            None => msteams::is_service_url(url),
        }
    }

    /// Whether a request's token is Microsoft's, for this bot and in time. Answers the address of the service it was
    /// signed for.
    ///
    /// # Errors
    /// [`Unsigned`], as it names.
    pub async fn checked(
        &self,
        gateways: &Gateways,
        token: &str,
        now: Timestamp,
    ) -> Result<String, Unsigned> {
        let keys = self.published(gateways, &jwt::kid(token)).await?;
        self.read(&keys, token, now).map_err(Unsigned::Token)
    }

    fn read(&self, keys: &[Key], token: &str, now: Timestamp) -> Result<String, &'static str> {
        let (key, claims) = jwt::signed(keys, token)?;
        if !key.endorsements.iter().any(|channel| channel == rules::CHANNEL) {
            return Err("is signed with a key that is not for Teams");
        }
        let claims: Claims = jwt::part(claims).ok_or("does not say what a request needs")?;
        if claims.iss != rules::ISSUER {
            return Err("was issued by somebody else");
        }
        if !claims.aud.eq_ignore_ascii_case(&self.app_id) {
            return Err("is for another bot");
        }
        let now = now.0.div_euclid(1_000_000_000);
        if claims.exp.saturating_add(CLOCKS_APART) <= now {
            return Err("has ended");
        }
        if claims.nbf.saturating_sub(CLOCKS_APART) > now {
            return Err("has not begun");
        }
        if claims.serviceurl.is_empty() {
            return Err("names no service");
        }
        Ok(claims.serviceurl)
    }

    /// The keys Microsoft signs with, read again when they are old or have none named `kid`. Whoever sends a request
    /// can name a key that does not exist, so they are asked for at most once a minute, answered or not.
    async fn published(&self, gateways: &Gateways, kid: &str) -> Result<Vec<Key>, Unsigned> {
        // Held while they are read, so that many requests at once read them once.
        let mut known = self.keys.lock().await;
        let holds = known
            .read_at
            .is_some_and(|at| jwt::still_holds(&known.keys, at.elapsed(), Some(kid)));
        let failed_just_now = known.failed_at.is_some_and(|at| at.elapsed() < ASKED_AGAIN_AFTER);
        if !holds && !failed_just_now {
            match self.fetched(gateways).await {
                Some(keys) => {
                    *known = Published {
                        keys,
                        read_at: Some(Instant::now()),
                        failed_at: None,
                    };
                }
                None => known.failed_at = Some(Instant::now()),
            }
        }
        // Microsoft says to read them at least once a day. Keys that are older check nothing.
        let old = Duration::from_secs(24 * 60 * 60);
        match known.read_at {
            Some(at) if at.elapsed() < old => Ok(known.keys.clone()),
            _ => Err(Unsigned::Keys),
        }
    }

    async fn fetched(&self, gateways: &Gateways) -> Option<Vec<Key>> {
        let get = |url: String| HttpRequest {
            method: "GET",
            url,
            headers: vec![("Accept", "application/json".to_owned())],
            body: None,
        };
        let answered = |reply: Result<Reply, String>| reply.ok().filter(|reply| reply.status == 200);
        let metadata = match &self.stand_in {
            Some(stand_in) => format!("{stand_in}/metadata"),
            None => service::METADATA.to_owned(),
        };
        let reply = answered(gateways.asked(&get(metadata)).await)?;
        let metadata: Metadata = serde_json::from_str(&reply.body).ok()?;
        let reply = answered(gateways.asked(&get(metadata.jwks_uri)).await)?;
        let mut keys: Keys = serde_json::from_str(&reply.body).ok()?;
        // It publishes the keys of every channel, some two hundred of them.
        keys.keys
            .retain(|key| key.endorsements.iter().any(|channel| channel == rules::CHANNEL));
        Some(keys.keys).filter(|keys| !keys.is_empty())
    }

    /// The bot's token, asked for when there is none or it is about to end. The secret is read from its file again
    /// each time, so one that was replaced is used without a restart.
    async fn token(&self, gateways: &Gateways) -> Result<String, NoToken> {
        let mut held = self.token.lock().await;
        match &*held {
            Held::Token { token, until } if Instant::now() < *until => return Ok(token.clone()),
            Held::Refused { at, why } if at.elapsed() < ASKED_AGAIN_AFTER => return Err(why.clone()),
            _ => {}
        }
        let secret = match self.app_secret.read_again() {
            None => Ok(self.app_secret.clone()),
            Some(read) => read.map_err(|kind| {
                NoToken::Failed(format!("the file of the bot's secret could not be read: {kind}"))
            }),
        };
        let asked = async {
            let login = self.stand_in.as_deref().unwrap_or(service::LOGIN);
            let request = service::token_request(login, &self.directory, &self.app_id, secret?.reveal());
            let reply = gateways.asked(&request).await.map_err(NoToken::Failed)?;
            service::token_answer(reply.status, &reply.body)
        };
        match asked.await {
            Ok(new) => {
                let holds = Duration::from_secs(new.seconds).saturating_sub(RENEWED_BEFORE);
                *held = Held::Token {
                    token: new.token.clone(),
                    until: Instant::now() + holds,
                };
                Ok(new.token)
            }
            Err(why) => {
                *held = Held::Refused {
                    at: Instant::now(),
                    why: why.clone(),
                };
                Err(why)
            }
        }
    }

    /// One call to the service with the bot's token. A token that the service does not take is asked for anew, once.
    ///
    /// # Errors
    /// There is no token, or the request got no answer.
    async fn called(
        &self,
        gateways: &Gateways,
        request: impl Fn(&str) -> HttpRequest,
    ) -> Result<Reply, Trouble> {
        let mut again = false;
        loop {
            let token = self.token(gateways).await.map_err(Trouble::Token)?;
            let reply = gateways
                .asked(&request(&token))
                .await
                .map_err(|why| Trouble::Service(Failed::unanswered(&why)))?;
            if reply.status != 401 || again {
                return Ok(reply);
            }
            again = true;
            *self.token.lock().await = Held::None;
        }
    }

    /// Asks Microsoft who the person at a place is, and writes it down, unless it said so within a day. A place whose
    /// person is not who the request said, or not of the directory, is let go of.
    ///
    /// # Errors
    /// Microsoft was not asked or did not answer, or the file could not be written.
    pub async fn identified(
        &self,
        gateways: &Gateways,
        place: &Place,
        now: Timestamp,
    ) -> Result<(), Trouble> {
        if place
            .looked_up_at
            .is_some_and(|at| now < at.plus_seconds(KNOWN_FOR_SECONDS))
        {
            return Ok(());
        }
        let reply = self
            .called(gateways, |token| {
                service::member_request(token, &place.service_url, &place.conversation, &place.user)
            })
            .await?;
        let member = service::member_answer(reply.status, &reply.body).map_err(Trouble::Service)?;
        let is_theirs = (member.person.is_empty() || member.person == place.person)
            && (member.directory.is_empty() || member.directory == self.directory);
        let mut store = self.store.lock().await;
        if is_theirs {
            store.identify(&place.person, member.addresses, now)
        } else {
            store.forget(&place.conversation)
        }
        .map_err(Trouble::Store)
    }

    /// Posts a text in a person's chat, and answers the message's id where Microsoft gave one.
    ///
    /// # Errors
    /// [`Trouble`], as it names.
    pub async fn post(
        &self,
        gateways: &Gateways,
        place: &Place,
        text: &str,
    ) -> Result<Option<String>, Trouble> {
        let reply = self
            .called(gateways, |token| {
                service::post_request(token, &place.service_url, &place.conversation, text)
            })
            .await?;
        if reply.status == 429 {
            let said = reply
                .header("retry-after")
                .and_then(|seconds| seconds.trim().parse().ok());
            let pause = Duration::from_secs(said.unwrap_or(PAUSE).min(LONGEST_PAUSE));
            if let Ok(mut pauses) = self.pauses.lock() {
                pauses.retain(|_, until| Instant::now() < *until);
                pauses.insert(place.conversation.clone(), Instant::now() + pause);
            }
        }
        service::post_answer(reply.status, &reply.body).map_err(Trouble::Service)
    }

    /// Whether Microsoft asked for a pause in a chat, and it is not over.
    #[must_use]
    pub fn pauses(&self, conversation: &str) -> bool {
        self.pauses.lock().is_ok_and(|pauses| {
            pauses
                .get(conversation)
                .is_some_and(|until| Instant::now() < *until)
        })
    }
}

/// Why something was not done with the service.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The bot has no token.
    Token(NoToken),
    /// The service refused, or did not answer.
    Service(Failed),
    /// The gateway's file could not be written.
    Store(String),
}
