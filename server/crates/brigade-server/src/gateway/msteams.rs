//! The bot in Microsoft Teams: whether a request is Microsoft's and for it, its token, and who a person is.
//!
//! A request carries a token that Microsoft signed. [`MsTeamsSide::checked`] is the one place that says whether it
//! holds, and it takes nothing on trust: the signature against the keys Microsoft publishes for Teams, who issued it, that it is for this bot, and the time. The address of the service it names is what a request's
//! own has to equal, and it is one of Microsoft's hosts, because the bot's token is sent there.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use brigade_core::Timestamp;
use brigade_gateway::msteams::{self as rules, Mention};
use brigade_gateway::providers::msteams::{self as service, Failed, Member, NoToken, Text};
use brigade_gateway::{HttpRequest, msteams};
use serde::Deserialize;
use tokio::sync::Mutex;

use super::Gateways;
use super::config::{self, Secret};
use super::state::{Channel, Place, Store, Team};
use crate::jwt::{self, Key, Keys};
use crate::outbound::Reply;

/// The file of the gateway's bookkeeping, beside `state.json`.
pub const STORE: &str = "msteams.json";

/// How far Microsoft's clock and this one may be apart, in seconds: the five minutes its page names.
const CLOCKS_APART: i64 = 300;

/// How long before its end a token of the bot's is asked for anew.
const RENEWED_BEFORE: Duration = Duration::from_secs(300);

/// How long what Microsoft says of who a person is stands: an address can become somebody else's.
const KNOWN_FOR_SECONDS: i64 = 24 * 60 * 60;

/// The longest that a chat is left alone which Microsoft could not write to just now.
const LONGEST_PAUSE: Duration = Duration::from_secs(600);

/// The short times that the gateway gives Microsoft and leaves it alone for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Waits {
    /// How long a turn may ask Microsoft who people are.
    pub turn: Duration,
    /// How long one question of who a person is may take. The turns of every gateway wait for it.
    pub look_up: Duration,
    /// How long the question what a team or a channel is called may take. Everything goes on without its answer.
    pub name: Duration,
    /// The same for a team's first channel, whose name Microsoft Graph says.
    pub first_name: Duration,
    /// How long nobody asks again for what Microsoft refused or did not answer: the bot's token, its keys, or who a person is.
    pub again: Duration,
    /// How long the arrow may take, and how long the words after it. With who they are asked before both, the answer to
    /// Microsoft is within the 25 seconds it waits, but for the one request in a day that waits for Microsoft's own keys.
    pub telling: Duration,
    /// For how long a chat is left alone that Microsoft could not write to just now, where it does not say; each time after
    /// that it is twice as long, up to the longest.
    pub pause: Duration,
}

impl Waits {
    pub const OF_A_SERVER: Self = Self {
        turn: Duration::from_secs(5),
        look_up: Duration::from_secs(3),
        name: Duration::from_secs(1),
        first_name: Duration::from_secs(1),
        again: Duration::from_secs(60),
        telling: Duration::from_secs(5),
        pause: Duration::from_secs(5),
    };

    /// What a gateway begins with. With a stand-in for Microsoft, which a test alone has, it is sixty times as long, because
    /// a machine may be held for some seconds at any place. A test of one of these times sets that one, and holds only what
    /// is so however slow the machine is.
    fn new(has_a_stand_in: bool) -> Self {
        let of = Self::OF_A_SERVER;
        let times = if has_a_stand_in { 60 } else { 1 };
        Self {
            turn: of.turn * times,
            look_up: of.look_up * times,
            name: of.name * times,
            first_name: of.first_name * times,
            again: of.again * times,
            telling: of.telling * times,
            pause: of.pause * times,
        }
    }
}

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
    /// The bot's token for Microsoft Graph, which says what kind a channel is.
    graph_token: Mutex<Held>,
    /// Held while a channel's kind is asked for, so that two messages in a new channel ask once.
    asking_a_kind: Mutex<()>,
    /// Who wrote in a channel, as Microsoft said within a day, by the channel and the id Teams gives them. It is not written
    /// down.
    writers: std::sync::Mutex<HashMap<(String, String), (Instant, Member)>>,
    /// The members of a Teams team, as they were last read, for the addresses a session mentions.
    members: std::sync::Mutex<HashMap<String, (Instant, Vec<Mention>)>>,
    /// The chats that are not written to for a while.
    pauses: std::sync::Mutex<HashMap<String, Pause>>,
    /// When it was last asked who a person is, by their id: an answer that did not come is not asked for at once again,
    /// and the others have their turn before.
    asked: std::sync::Mutex<HashMap<(String, String), Instant>>,
    pub(super) waits: Waits,
    /// When a turn first saw that somebody is to be greeted, by their chat.
    to_greet: std::sync::Mutex<HashMap<String, Instant>>,
}

/// How long a greeting waits. Microsoft tells twice, within a second, that the app was added, and only one of the two may
/// say that somebody else did it.
// In a test it passes with [`MsTeamsSide::a_minute_passes`] alone, however slow the machine is.
const GREETS_AFTER: Duration = Duration::from_secs(if cfg!(test) { 59 } else { 3 });

/// How long who is in a Teams team stands, where a session's text mentions somebody by their address.
const MEMBERS_HOLD: Duration = Duration::from_secs(3600);

/// How many pages of a Teams team's members are read, of 500 each.
const MOST_PAGES: usize = 10;

/// The most writers that are held in memory.
const MOST_WRITERS: usize = 10_000;

/// Which of Microsoft's services a call goes to. Each takes a token of its own.
#[derive(Clone, Copy)]
enum Api {
    Bot,
    Graph,
}

/// How long a chat is left alone.
#[derive(Clone, Copy)]
struct Pause {
    until: Instant,
    lasts: Duration,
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
            waits: Waits::new(config.stand_in.is_some()),
            stand_in: config.stand_in,
            keys: Mutex::new(Published::default()),
            token: Mutex::new(Held::None),
            graph_token: Mutex::new(Held::None),
            asking_a_kind: Mutex::new(()),
            writers: std::sync::Mutex::new(HashMap::new()),
            members: std::sync::Mutex::new(HashMap::new()),
            pauses: std::sync::Mutex::new(HashMap::new()),
            asked: std::sync::Mutex::new(HashMap::new()),
            to_greet: std::sync::Mutex::new(HashMap::new()),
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
        // Only the keys that sign for Teams are among these.
        let (_, claims) = jwt::signed(keys, token)?;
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
        let failed_just_now = known.failed_at.is_some_and(|at| at.elapsed() < self.waits.again);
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
        // It publishes the keys of every channel, some two hundred of them. One that signs for another is none here:
        // whoever holds it cannot speak for Teams.
        keys.keys
            .retain(|key| key.endorsements.iter().any(|channel| channel == rules::CHANNEL));
        Some(keys.keys).filter(|keys| !keys.is_empty())
    }

    /// The bot's token, asked for when there is none or it is about to end. The secret is read from its file again
    /// each time, so one that was replaced is used without a restart.
    async fn token(&self, gateways: &Gateways, api: Api) -> Result<String, NoToken> {
        let (held, scope) = match api {
            Api::Bot => (&self.token, service::SERVICE),
            Api::Graph => (&self.graph_token, service::GRAPH_SCOPE),
        };
        let mut held = held.lock().await;
        match &*held {
            Held::Token { token, until } if Instant::now() < *until => return Ok(token.clone()),
            Held::Refused { at, why } if at.elapsed() < self.waits.again => return Err(why.clone()),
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
            let request =
                service::token_request(login, &self.directory, &self.app_id, secret?.reveal(), scope);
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
        self.called_of(gateways, Api::Bot, request).await
    }

    async fn called_of(
        &self,
        gateways: &Gateways,
        api: Api,
        request: impl Fn(&str) -> HttpRequest,
    ) -> Result<Reply, Trouble> {
        let mut again = false;
        loop {
            let token = self.token(gateways, api).await.map_err(Trouble::Token)?;
            let reply = gateways.asked_or(&request(&token)).await.map_err(|none| {
                Trouble::Service(if none.unsent {
                    Failed::unsent(&none.why)
                } else {
                    Failed::unanswered(&none.why)
                })
            })?;
            if reply.status != 401 || again {
                return Ok(reply);
            }
            again = true;
            let held = match api {
                Api::Bot => &self.token,
                Api::Graph => &self.graph_token,
            };
            *held.lock().await = Held::None;
        }
    }

    /// Whether what Microsoft said of who a person is still stands.
    #[must_use]
    pub fn is_known(place: &Place, now: Timestamp) -> bool {
        place
            .looked_up_at
            .is_some_and(|at| now < at.plus_seconds(KNOWN_FOR_SECONDS))
    }

    /// Asks Microsoft who each of these people is, one after the other until `until`, and writes down what it says.
    /// Whoever was asked for within a minute is passed over, and who was not asked for the longest comes first.
    /// Answers whether anything was learned.
    ///
    /// # Errors
    /// The bot has no token, or the file could not be written.
    pub async fn look_up(
        &self,
        gateways: &Gateways,
        mut people: Vec<Place>,
        until: Instant,
    ) -> Result<bool, Trouble> {
        let of = |place: &Place| (place.person.clone(), place.conversation.clone());
        let asked_at = |place: &Place| {
            let asked = self.asked.lock().ok()?;
            asked.get(&of(place)).copied()
        };
        people.retain(|place| asked_at(place).is_none_or(|at| at.elapsed() >= self.waits.again));
        // One that was never asked for is before every other.
        people.sort_by_key(asked_at);
        let mut learned = false;
        for place in people {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            if let Ok(mut asked) = self.asked.lock() {
                asked.retain(|_, at| at.elapsed() < self.waits.again * 60);
                asked.insert(of(&place), Instant::now());
            }
            let identified = self.identified(gateways, &place, crate::note::now());
            match tokio::time::timeout(left.min(self.waits.look_up), identified).await {
                Ok(Ok(())) => learned = true,
                Err(_) | Ok(Err(Trouble::Service(_))) => {}
                Ok(Err(trouble)) => return Err(trouble),
            }
        }
        Ok(learned)
    }

    /// Asks Microsoft who the person at a place is, and writes it down. A place whose person is not in that chat, not who
    /// the request said, not of the directory, or does not have the app any more, is let go of. Only an answer that names
    /// them makes it theirs.
    async fn identified(&self, gateways: &Gateways, place: &Place, now: Timestamp) -> Result<(), Trouble> {
        let reply = self
            .called(gateways, |token| {
                service::member_request(token, &place.service_url, &place.conversation, &place.user)
            })
            .await?;
        // `None` for a place that is not theirs or is no more.
        let theirs = match service::member_answer(reply.status, &reply.body) {
            Ok(member) => self.is_theirs(place, &member).then_some(member),
            // Microsoft does not know them in that chat, so it is not theirs: what is for them would be read by another.
            Err(failed) if failed.is_gone() || failed.status == 404 => None,
            Err(failed) => return Err(Trouble::Service(failed)),
        };
        let mut store = self.store.lock().await;
        match theirs {
            Some(member) => store.identify(place, &member.name, member.addresses, now),
            None => store.disown(place),
        }
        .map_err(Trouble::Store)
    }

    /// Whether a member whom Microsoft names is who a request said, and of the directory. The request was of this directory,
    /// and so is a guest in it, whatever directory they come from.
    fn is_theirs(&self, place: &Place, member: &Member) -> bool {
        let is_of_it = member.is_a_guest || member.directory.is_empty() || member.directory == self.directory;
        member.person == place.person && is_of_it
    }

    /// Who wrote in a channel, as Microsoft says it: asked for once a day, and held in memory alone.
    pub async fn who_wrote(&self, gateways: &Gateways, place: &Place) -> Who {
        let key = (place.conversation.clone(), place.user.clone());
        let day = Duration::from_secs(KNOWN_FOR_SECONDS.unsigned_abs());
        let held = self.writers.lock().ok().and_then(|mut writers| {
            writers.retain(|_, (at, _)| at.elapsed() < day);
            writers.get(&key).map(|(_, member)| member.clone())
        });
        let member = if let Some(member) = held {
            member
        } else {
            let asked = self.called(gateways, |token| {
                service::member_request(token, &place.service_url, &place.conversation, &place.user)
            });
            let Ok(Ok(reply)) = tokio::time::timeout(self.waits.look_up, asked).await else {
                return Who::Unsaid;
            };
            let member = match service::member_answer(reply.status, &reply.body) {
                Ok(member) => member,
                Err(failed) if failed.is_gone() || failed.status == 404 => return Who::Stranger,
                Err(_) => return Who::Unsaid,
            };
            if let Ok(mut writers) = self.writers.lock() {
                if writers.len() >= MOST_WRITERS {
                    writers.clear();
                }
                writers.insert(key, (Instant::now(), member.clone()));
            }
            member
        };
        if !self.is_theirs(place, &member) {
            return Who::Stranger;
        }
        let mut place = place.clone();
        if !member.name.is_empty() {
            place.name = member.name;
        }
        Who::Theirs(place)
    }

    /// Reads what each of these Teams teams is called and which channels it has, one after the other until `until`. One that
    /// was asked for within a minute is passed over. One that the bot is not in any more is let go of. Answers whether
    /// anything was learned.
    ///
    /// # Errors
    /// The bot has no token, or the file could not be written.
    pub async fn read_teams(
        &self,
        gateways: &Gateways,
        teams: Vec<Team>,
        until: Instant,
    ) -> Result<bool, Trouble> {
        let mut learned = false;
        for team in teams {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.may_ask((team.id.clone(), String::new())) {
                continue;
            }
            match tokio::time::timeout(left.min(self.waits.look_up), self.read_team(gateways, &team)).await {
                Ok(Ok(is_unnamed)) => {
                    learned = true;
                    if is_unnamed {
                        self.name_first(gateways, &team.id).await?;
                    }
                }
                Err(_) | Ok(Err(Trouble::Service(_))) => {}
                Ok(Err(trouble)) => return Err(trouble),
            }
        }
        Ok(learned)
    }

    /// Whether something may be asked of Microsoft now, which it then is: once a minute at most.
    fn may_ask(&self, key: (String, String)) -> bool {
        self.asked.lock().is_ok_and(|mut asked| {
            // The older ones say who was asked for longest ago.
            asked.retain(|_, at| at.elapsed() < self.waits.again * 60);
            let is_new = asked.get(&key).is_none_or(|at| at.elapsed() >= self.waits.again);
            if is_new {
                asked.insert(key, Instant::now());
            }
            is_new
        })
    }

    /// Reads one, and answers whether its list leaves out what the first channel is called.
    async fn read_team(&self, gateways: &Gateways, team: &Team) -> Result<bool, Trouble> {
        match self.name(gateways, team).await {
            // The word that the app was taken out of the team was lost.
            Err(Trouble::Service(failed)) if failed.is_gone() => {
                let mut store = self.store.lock().await;
                return store
                    .forget_team(&team.id)
                    .map(|()| false)
                    .map_err(Trouble::Store);
            }
            named => named?,
        }
        self.read_channels(gateways, team).await
    }

    /// Reads the channels of one team, and whether its first one is without a name there.
    async fn read_channels(&self, gateways: &Gateways, team: &Team) -> Result<bool, Trouble> {
        let reply = self
            .called(gateways, |token| {
                service::channels_request(token, &team.service_url, &team.id)
            })
            .await?;
        let mut store = self.store.lock().await;
        match service::channels_answer(reply.status, &reply.body) {
            Ok(channels) => {
                let is_unnamed = channels
                    .iter()
                    .any(|channel| channel.id == team.id && channel.name.is_empty());
                let listed = store.list_channels(&team.id, channels, crate::note::now());
                listed.map(|()| is_unnamed)
            }
            Err(failed) if failed.is_gone() => store.forget_team(&team.id).map(|()| false),
            Err(failed) => return Err(Trouble::Service(failed)),
        }
        .map_err(Trouble::Store)
    }

    /// Asks Microsoft Graph what a team's first channel is called, which whoever made the team may have chosen. Everything goes
    /// on without its answer, so it waits for a moment only.
    async fn name_first(&self, gateways: &Gateways, team: &str) -> Result<(), Trouble> {
        let group = {
            let store = self.store.lock().await;
            let team = store.teams().iter().find(|known| known.id == team);
            team.and_then(|team| team.group.clone())
        };
        let Some(group) = group else {
            return Ok(());
        };
        let asked = self.ask_graph(gateways, &group, team);
        let Ok(Ok(reply)) = tokio::time::timeout(self.waits.first_name, asked).await else {
            return Ok(());
        };
        let Ok((kind, name)) = service::channel_answer(reply.status, &reply.body) else {
            return Ok(());
        };
        let first = Channel {
            id: team.to_owned(),
            name,
            kind,
        };
        let mut store = self.store.lock().await;
        store.learn_channel(team, first).map_err(Trouble::Store)
    }

    /// Asks Microsoft Graph for one channel.
    async fn ask_graph(&self, gateways: &Gateways, group: &str, channel: &str) -> Result<Reply, Trouble> {
        let graph = self.stand_in.as_deref().unwrap_or(service::GRAPH);
        self.called_of(gateways, Api::Graph, |token| {
            service::channel_request(token, graph, group, channel)
        })
        .await
    }

    /// A team's first channel, whose id is the team's. A request could give a shared channel's id as its team's, so its kind is
    /// Microsoft's to say, as any other's. The bot service's list says it too, while Microsoft Graph does not answer. The
    /// channel comes without a kind where neither does.
    async fn first_channel(
        &self,
        gateways: &Gateways,
        team: &str,
    ) -> Result<Option<(Team, Channel)>, Trouble> {
        let known = async || {
            let store = self.store.lock().await;
            let of = store.teams().iter().find(|known| known.id == team).cloned()?;
            let first = of.channels.iter().find(|known| known.id == team).cloned();
            let first = first.unwrap_or_else(|| Channel {
                id: team.to_owned(),
                name: String::new(),
                kind: None,
            });
            Some((of, first))
        };
        let Some((mut of, mut first)) = known().await else {
            return Ok(None);
        };
        let mut asking = None;
        if first.kind.is_none() {
            asking = Some(self.asking_a_kind.lock().await);
            let Some(now) = known().await else {
                return Ok(None);
            };
            (of, first) = now;
        }
        let is_whole = !of.name.is_empty() && !first.name.is_empty() && first.kind.is_some();
        if !is_whole && self.may_ask((team.to_owned(), team.to_owned())) {
            if of.name.is_empty() || of.group.is_none() {
                let named = tokio::time::timeout(self.waits.name, self.name(gateways, &of)).await;
                if let Ok(Err(trouble @ Trouble::Store(_))) = named {
                    return Err(trouble);
                }
            }
            self.name_first(gateways, team).await?;
            if known().await.is_some_and(|(_, first)| first.kind.is_none()) {
                let read = tokio::time::timeout(self.waits.name, self.read_channels(gateways, &of)).await;
                if let Ok(Err(trouble @ Trouble::Store(_))) = read {
                    return Err(trouble);
                }
            }
        }
        drop(asking);
        Ok(known().await)
    }

    /// Asks what a Teams team is called, and which id the directory has for it.
    async fn name(&self, gateways: &Gateways, team: &Team) -> Result<(), Trouble> {
        let reply = self
            .called(gateways, |token| {
                service::team_request(token, &team.service_url, &team.id)
            })
            .await?;
        let said = service::team_answer(reply.status, &reply.body).map_err(Trouble::Service)?;
        let mut store = self.store.lock().await;
        store
            .name_team(&team.id, &said.name, said.group)
            .map_err(Trouble::Store)
    }

    /// A channel and its Teams team, with its kind, which Microsoft Graph is asked for until it says it, once a minute at most.
    /// The first channel's kind the bot service says as well, and that channel comes without one where neither does. `None` where it did not say it, also for want of a token of Graph's, which the bot's own does without, and for a team or a channel that is let go of.
    ///
    /// # Errors
    /// The bot has no token of its own, Microsoft refused or did not answer, or the file could not be written.
    pub async fn channel(
        &self,
        gateways: &Gateways,
        team: &str,
        channel: &str,
    ) -> Result<Option<(Team, Channel)>, Trouble> {
        if channel == team {
            return self.first_channel(gateways, team).await;
        }
        let known = async || {
            let store = self.store.lock().await;
            let team = store.teams().iter().find(|known| known.id == team).cloned()?;
            let channel = team.channels.iter().find(|known| known.id == channel).cloned();
            Some((team, channel))
        };
        let is_whole = |of: &Team, found: &Channel| found.kind.is_some() && !of.name.is_empty();
        if let Some((of, Some(found))) = known().await
            && is_whole(&of, &found)
        {
            return Ok(Some((of, found)));
        }
        let _asking = self.asking_a_kind.lock().await;
        let Some((mut of, found)) = known().await else {
            return Ok(None);
        };
        if let Some(found) = found.filter(|found| is_whole(&of, found)) {
            return Ok(Some((of, found)));
        }
        let key = (team.to_owned(), channel.to_owned());
        if !self.may_ask(key.clone()) {
            return Ok(None);
        }
        if of.group.is_none() || of.name.is_empty() {
            self.name(gateways, &of).await?;
            let Some((named, _)) = known().await else {
                return Ok(None);
            };
            of = named;
        }
        let Some(group) = of.group.as_deref() else {
            return Ok(None);
        };
        let reply = match self.ask_graph(gateways, group, channel).await {
            Err(trouble @ Trouble::Token(_)) => {
                let why = trouble.in_short();
                gateways.turned_away(
                    &format!("Microsoft gave no token to ask what kind a channel is ({why})"),
                    crate::note::now(),
                );
                return Ok(None);
            }
            asked => asked?,
        };
        let (kind, name) = match service::channel_answer(reply.status, &reply.body) {
            Err(failed) if failed.status == 404 => {
                let mut store = self.store.lock().await;
                store.forget_channel(channel).map_err(Trouble::Store)?;
                return Ok(None);
            }
            said => said.map_err(Trouble::Service)?,
        };
        let learned = Channel {
            id: channel.to_owned(),
            name,
            kind,
        };
        let mut store = self.store.lock().await;
        store.learn_channel(&of.id, learned).map_err(Trouble::Store)?;
        drop(store);
        if kind.is_some()
            && let Ok(mut asked) = self.asked.lock()
        {
            asked.remove(&key);
        }
        Ok(known()
            .await
            .and_then(|(team, channel)| Some((team, channel?)))
            .filter(|(_, channel)| channel.kind.is_some()))
    }

    /// The members of a Teams team who are known by one of these addresses. What Microsoft does not say within `until` leaves
    /// an address as text.
    pub async fn mentions(
        &self,
        gateways: &Gateways,
        team: &Team,
        addresses: &[String],
        until: Instant,
    ) -> Vec<Mention> {
        let held = self.members.lock().ok().and_then(|mut members| {
            members.retain(|_, (at, _)| at.elapsed() < MEMBERS_HOLD);
            members.get(&team.id).map(|(_, members)| members.clone())
        });
        let members = if let Some(members) = held {
            members
        } else {
            let left = until.saturating_duration_since(Instant::now());
            let Ok(Ok(members)) = tokio::time::timeout(left, self.members_of(gateways, team)).await else {
                return Vec::new();
            };
            if let Ok(mut held) = self.members.lock() {
                held.insert(team.id.clone(), (Instant::now(), members.clone()));
            }
            members
        };
        let wanted = |mention: &Mention| addresses.contains(&mention.address);
        let wanted: Vec<Mention> = members.into_iter().filter(wanted).collect();
        // Two people of one name have one mark, and nothing says whom Teams would take it for. Their addresses stay text.
        let is_one = |one: &Mention| {
            wanted
                .iter()
                .all(|two| two.id == one.id || two.mark() != one.mark())
        };
        wanted.iter().filter(|one| is_one(one)).cloned().collect()
    }

    async fn members_of(&self, gateways: &Gateways, team: &Team) -> Result<Vec<Mention>, Trouble> {
        let (mut found, mut after) = (Vec::new(), None);
        for _ in 0..MOST_PAGES {
            let reply = self
                .called(gateways, |token| {
                    service::members_request(token, &team.service_url, &team.id, after.as_deref())
                })
                .await?;
            let (members, next) =
                service::members_answer(reply.status, &reply.body).map_err(Trouble::Service)?;
            for member in members {
                let id = if member.user.is_empty() {
                    member.person
                } else {
                    member.user
                };
                found.extend(member.addresses.into_iter().map(|address| Mention {
                    address,
                    id: id.clone(),
                    name: member.name.clone(),
                }));
            }
            after = next;
            if after.is_none() {
                break;
            }
        }
        Ok(found)
    }

    /// Who added the app to a Teams team, to be named in its greeting; none where Microsoft does not say it.
    pub async fn added_by(&self, gateways: &Gateways, team: &Team) -> Option<Mention> {
        let by = team.added_by.as_deref()?;
        let by = self.mention(gateways, &team.service_url, &team.id, by).await;
        by.ok().flatten()
    }

    /// A mention of somebody in a channel, by either of their ids. `None` where Microsoft says that they are not in it.
    ///
    /// # Errors
    /// Microsoft did not say it.
    pub async fn mention(
        &self,
        gateways: &Gateways,
        service_url: &str,
        channel: &str,
        id: &str,
    ) -> Result<Option<Mention>, Trouble> {
        let asked = self.called(gateways, |token| {
            service::member_request(token, service_url, channel, id)
        });
        let Ok(reply) = tokio::time::timeout(self.waits.look_up, asked).await else {
            return Err(Trouble::Service(Failed::unanswered("no answer in time")));
        };
        let reply = reply?;
        let member = match service::member_answer(reply.status, &reply.body) {
            Ok(member) => member,
            Err(failed) if failed.is_gone() || failed.status == 404 => return Ok(None),
            Err(failed) => return Err(Trouble::Service(failed)),
        };
        Ok((!member.name.is_empty()).then(|| Mention {
            address: member.addresses.first().cloned().unwrap_or_default(),
            id: if member.user.is_empty() {
                id.to_owned()
            } else {
                member.user
            },
            name: member.name,
        }))
    }

    /// Whether Microsoft says that a person does not have the app any more. No answer, or another refusal, says nothing.
    pub async fn took_it_away(&self, gateways: &Gateways, place: &Place) -> bool {
        let asked = self.called(gateways, |token| {
            service::chat_request(
                token,
                &place.service_url,
                &self.app_id,
                &self.directory,
                &place.person,
            )
        });
        asked.await.is_ok_and(|reply| reply.status == 403)
    }

    /// Whose chat a message came from, as Microsoft says it: the place as it is known, asked for when that is a day old.
    ///
    /// # Errors
    /// The file could not be written.
    pub async fn who(&self, gateways: &Gateways, place: &Place, now: Timestamp) -> Result<Who, String> {
        let known = async || {
            let store = self.store.lock().await;
            store.places().iter().find(|known| known.is_same(place)).cloned()
        };
        if let Some(known) = known().await.filter(|known| Self::is_known(known, now)) {
            return Ok(Who::Theirs(known));
        }
        match tokio::time::timeout(self.waits.look_up, self.identified(gateways, place, now)).await {
            Ok(Ok(())) => Ok(known().await.map_or(Who::Stranger, Who::Theirs)),
            Ok(Err(Trouble::Store(why))) => Err(why),
            Err(_) | Ok(Err(_)) => Ok(Who::Unsaid),
        }
    }

    /// Whether somebody who is to be greeted has waited long enough for all that Microsoft says of it.
    pub fn may_greet(&self, conversation: &str) -> bool {
        self.to_greet.lock().is_ok_and(|mut seen| {
            let first = *seen.entry(conversation.to_owned()).or_insert_with(Instant::now);
            first.elapsed() >= GREETS_AFTER
        })
    }

    /// Lets go of when somebody was first to be greeted, so that one who adds the app again waits again.
    pub fn is_greeted(&self, conversation: &str) {
        if let Ok(mut seen) = self.to_greet.lock() {
            seen.remove(conversation);
        }
    }

    /// Puts the arrow on a person's message that went on. Whether it is there decides nothing.
    ///
    /// # Errors
    /// [`Trouble`], as it names.
    pub async fn react(&self, gateways: &Gateways, place: &Place, message: &str) -> Result<(), Trouble> {
        let reply = self
            .called(gateways, |token| {
                service::react_request(token, &place.service_url, &place.conversation, message)
            })
            .await?;
        service::post_answer(reply.status, &reply.body)
            .map(|_| ())
            .map_err(Trouble::Service)
    }

    /// Posts a text in a person's chat or in a channel: in the thread under `root`, or below everything else, where there is no such
    /// thread or the chat has none. `text` is handed whether it starts a thread of its own.
    ///
    /// # Errors
    /// [`Trouble`], as it names.
    pub async fn post(
        &self,
        gateways: &Gateways,
        place: &Place,
        root: Option<&str>,
        text: impl Fn(bool) -> Text,
    ) -> Result<Posted, Trouble> {
        if let (Some(root), Some(threads)) = (root, &place.threads) {
            match self.post_in(gateways, place, threads, root, &text(false)).await {
                Err(Trouble::Service(failed)) if failed.is_of_the_thread() => {}
                posted => return posted,
            }
        }
        let text = text(true);
        let posted = self
            .posted(gateways, place, |token| {
                service::post_request(token, &place.service_url, &place.conversation, &text)
            })
            .await;
        posted.map(|id| Posted { id, root: None })
    }

    /// Posts into one thread, and nowhere else where there is none. `threads` is the id that such a post takes.
    ///
    /// # Errors
    /// As with [`Self::post`], and where there is no such thread.
    pub async fn post_in(
        &self,
        gateways: &Gateways,
        place: &Place,
        threads: &str,
        root: &str,
        text: &Text,
    ) -> Result<Posted, Trouble> {
        let posted = self
            .posted(gateways, place, |token| {
                service::reply_request(token, &place.service_url, threads, root, text)
            })
            .await;
        posted.map(|id| Posted {
            id,
            root: Some(root.to_owned()),
        })
    }

    /// One post in a chat, and the message's id where Microsoft gave one.
    async fn posted(
        &self,
        gateways: &Gateways,
        place: &Place,
        request: impl Fn(&str) -> HttpRequest,
    ) -> Result<Option<String>, Trouble> {
        let reply = self.called(gateways, request).await?;
        let posted = service::post_answer(reply.status, &reply.body);
        if let Ok(mut pauses) = self.pauses.lock() {
            pauses.retain(|_, pause| pause.until.elapsed() < LONGEST_PAUSE);
            if posted.as_ref().is_err_and(Failed::passes) {
                let said = reply
                    .header("retry-after")
                    .and_then(|seconds| seconds.trim().parse().ok())
                    .map(Duration::from_secs);
                let before = pauses.get(&place.conversation).map(|pause| pause.lasts * 2);
                let lasts = said.or(before).unwrap_or(self.waits.pause).min(LONGEST_PAUSE);
                let until = Instant::now() + lasts;
                pauses.insert(place.conversation.clone(), Pause { until, lasts });
            } else {
                pauses.remove(&place.conversation);
            }
        }
        posted.map_err(Trouble::Service)
    }

    /// For how long yet a chat is not written to; zero for one that is.
    #[must_use]
    pub fn pauses(&self, conversation: &str) -> Duration {
        let pauses = self.pauses.lock();
        let pause = pauses.ok().and_then(|pauses| pauses.get(conversation).copied());
        pause.map_or(Duration::ZERO, |pause| {
            pause.until.saturating_duration_since(Instant::now())
        })
    }

    /// A minute later, for a test: whoever was asked for may be asked for again.
    #[cfg(test)]
    pub fn a_minute_passes(&self) {
        self.asked.lock().unwrap().clear();
        for seen in self.to_greet.lock().unwrap().values_mut() {
            *seen = seen.checked_sub(GREETS_AFTER).unwrap();
        }
    }

    /// How long the last pause of a chat was made, for a test: what is left of it depends on the machine.
    #[cfg(test)]
    pub fn paused_for(&self, conversation: &str) -> Option<Duration> {
        self.pauses
            .lock()
            .unwrap()
            .get(conversation)
            .map(|pause| pause.lasts)
    }

    /// The end of every pause that Microsoft asked for, for a test.
    #[cfg(test)]
    pub fn pauses_end(&self) {
        self.pauses.lock().unwrap().clear();
    }
}

/// Who wrote a message.
pub enum Who {
    /// The person whose chat it is.
    Theirs(Place),
    /// Nobody whom Microsoft knows in that chat, or somebody of another directory.
    Stranger,
    /// Microsoft did not say it.
    Unsaid,
}

/// A text that was posted.
#[derive(Debug, PartialEq, Eq)]
pub struct Posted {
    /// The message's id, where Microsoft gave one.
    pub id: Option<String>,
    /// The first message of the thread it went into; none for one that starts its own.
    pub root: Option<String>,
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

impl Trouble {
    /// It in a few words, for the server's own line: of a refusal, the status and Microsoft's word for it, and never its text.
    #[must_use]
    pub fn in_short(&self) -> String {
        match self {
            Self::Token(_) => "the bot has no token".to_owned(),
            Self::Service(failed) if failed.status == 0 => "no answer".to_owned(),
            Self::Service(failed) => format!("{} {}", failed.status, failed.code).trim_end().to_owned(),
            Self::Store(why) => why.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::testing::{World, microsoft};
    use super::*;
    use crate::gateway::standin::{Said, StandIn};

    fn asked_for(api: &StandIn, what: &str) -> usize {
        api.asked()
            .iter()
            .filter(|asked| asked.named().ends_with(what))
            .count()
    }

    /// Longer times are a stand-in's alone: a server's turns wait for Microsoft no longer than these.
    #[tokio::test]
    async fn a_server_waits_for_microsoft_for_a_few_seconds() {
        let world = World::with_msteams("msteams-waits", &StandIn::start(microsoft)).await;
        let of_one_with = |stand_in: Option<String>| {
            let mut config = super::super::testing::msteams("", "brg1.a.b");
            config.stand_in = stand_in;
            MsTeamsSide::new(config, Store::open_named(&world.data, "another.json").unwrap()).waits
        };
        let of = of_one_with(None);
        let seconds = [
            of.turn,
            of.look_up,
            of.name,
            of.first_name,
            of.again,
            of.telling,
            of.pause,
        ];
        assert_eq!(seconds.map(|time| time.as_secs()), [5, 3, 1, 1, 60, 5, 5]);
        assert_eq!(of_one_with(Some(String::new())).look_up, of.look_up * 60);
    }

    #[tokio::test]
    async fn keys_are_read_again_when_they_are_old_and_check_nothing_when_that_fails() {
        let api = StandIn::start(microsoft);
        let world = World::with_msteams("msteams-old-keys", &api).await;
        let bot = world.gateways.msteams.as_ref().unwrap();
        assert!(bot.published(&world.gateways, "k1").await.is_ok());
        assert!(bot.published(&world.gateways, "k1").await.is_ok());
        assert_eq!(asked_for(&api, "/keys"), 1);

        let hours = |hours: u64| Instant::now().checked_sub(Duration::from_secs(hours * 60 * 60));
        let Some(yesterday) = hours(25) else {
            return; // This machine's clock began less than a day ago.
        };
        bot.keys.lock().await.read_at = Some(yesterday);
        assert!(bot.published(&world.gateways, "k1").await.is_ok());
        assert_eq!(asked_for(&api, "/keys"), 2);

        // Microsoft does not answer: this day's keys still hold, and older ones do not.
        for (at, holds) in [(hours(13), true), (hours(25), false)] {
            let mut known = bot.keys.lock().await;
            (known.read_at, known.failed_at) = (at, Some(Instant::now()));
            drop(known);
            assert_eq!(bot.published(&world.gateways, "k1").await.is_ok(), holds);
        }
        assert_eq!(asked_for(&api, "/keys"), 2);
    }

    #[tokio::test]
    async fn a_token_is_asked_for_again_before_it_ends_with_the_secret_its_file_holds_then() {
        let api = StandIn::start(|asked| {
            if asked.body().contains("client_secret=the-first&") {
                // It ends within the five minutes in which a token is renewed.
                Said::json(200, &json!({"access_token": "one", "expires_in": 299}))
            } else if asked.body().contains("client_secret=the-second&") {
                Said::json(200, &json!({"access_token": "two", "expires_in": 3600}))
            } else {
                Said::json(401, &json!({"error": "invalid_client"}))
            }
        });
        let world = World::with_msteams("msteams-new-secret", &api).await;
        let file = world.data.join("app-secret");
        std::fs::write(&file, "the-first\n").unwrap();
        let mut config = super::super::testing::msteams(&api.url, "brg1.a.b");
        config.app_secret = Secret::kept_in(&file);
        let store = Store::open_named(&world.data, "another.json").unwrap();
        let bot = MsTeamsSide::new(config, store);
        for _ in 0..2 {
            assert_eq!(bot.token(&world.gateways, Api::Bot).await.as_deref(), Ok("one"));
        }
        assert_eq!(asked_for(&api, "/token"), 2);
        std::fs::write(&file, "the-second\n").unwrap();
        for _ in 0..2 {
            assert_eq!(bot.token(&world.gateways, Api::Bot).await.as_deref(), Ok("two"));
        }
        assert_eq!(asked_for(&api, "/token"), 3);
    }
}
