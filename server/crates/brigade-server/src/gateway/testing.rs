//! What the gateways' tests share: a directory of the test's own, a running engine, a team with one member's
//! session, and gateways pointed at a stand-in on loopback.
//!
//! Every secret here is an obvious fake.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use brigade_core::hash::sha256_hex;
use hyper::body::Bytes;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::config::{self, MailProvider, MailTeam, Secret};
use super::member::{Member, Outgoing, Session};
use super::served::Served;
use super::standin::StandIn;
use super::state::Kind;
use super::turns::{Tally, Turns};
use super::{Gateways, Team};
use crate::engine::{self, Client, Settings, Started};
use crate::options::LogKind;

/// The bot token every test's Slack gateway carries.
pub const BOT_TOKEN: &str = "xoxb-FAKE-BOT-TOKEN-MUST-NOT-LEAK";
/// The signing secret every test's Slack app has.
pub const SIGNING_SECRET: &str = "fake-signing-secret";
/// The key every test's mail provider is asked with.
pub const API_KEY: &str = "fake-provider-key-MUST-NOT-LEAK";
/// A webhook secret in Resend's shape: `whsec_` and base64.
pub const WEBHOOK_SECRET: &str = "whsec_ZmFrZS13ZWJob29rLXNlY3JldA==";

/// A directory of the test's own.
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brigade-gateway-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A running engine on the file log.
pub fn engine_on(data: &Path) -> Client {
    started_on(data).client
}

fn started_on(data: &Path) -> Started {
    engine::start(Settings {
        data: data.to_path_buf(),
        log: LogKind::File,
        feed_control: String::new(),
        feed_self: String::new(),
        driver_dir: None,
        snapshot_every: 2000,
        feed_roll_bytes: 16 << 20,
        app: None,
        keeps_files: false,
    })
    .unwrap()
}

/// A team and its first member, with one session: `ops`, in every test that needs one team.
pub struct Ops {
    /// The team.
    pub team_ref: String,
    /// The team's join secret.
    pub join_secret: String,
    /// The member's principal.
    pub principal_ref: String,
    /// The member's session.
    pub session: String,
    member: Member,
    engine: Client,
    /// The hash of the member's credential: what the engine knows the team's owner by.
    owner: String,
}

/// Creates the team `ops`, whose creator is labelled `alice@example.com` and has the session
/// `payments-api`.
pub async fn team(engine: &Client) -> Ops {
    team_named(engine, "ops", "alice@example.com", "payments-api").await
}

/// Creates a team whose creator has one session.
pub async fn team_named(engine: &Client, team_name: &str, human_label: &str, session_name: &str) -> Ops {
    let body = json!({"team_name": team_name, "human_label": human_label});
    let created = engine
        .ask(None, true, true, "/v1/team/create", Bytes::from(body.to_string()))
        .await
        .unwrap();
    let text = |name: &str| created[name].as_str().unwrap().to_owned();
    let member = Member::new(engine.clone(), &text("credential"));
    let owner = sha256_hex(&text("credential"));
    let coding = Session {
        name: session_name,
        description: "",
        harness: "claude-code",
        harness_version: "2.1.0",
    };
    let team_ref = text("team_ref");
    let session = member.register(&team_ref, &coding, None).await.unwrap();
    Ops {
        team_ref,
        join_secret: text("join_secret"),
        principal_ref: text("principal_ref"),
        session,
        member,
        engine: engine.clone(),
        owner,
    }
}

impl Ops {
    /// Gives the member one more session, and answers its id.
    pub async fn another(&self, session_name: &str) -> String {
        let coding = Session {
            name: session_name,
            description: "",
            harness: "claude-code",
            harness_version: "2.1.0",
        };
        self.member.register(&self.team_ref, &coding, None).await.unwrap()
    }

    /// Has three sessions of the member under one name, `payments-api`, one of them closed, and answers the five
    /// characters of the two that are there.
    pub async fn three_of_a_name(&self) -> [String; 2] {
        let gone = self.another("payments-api").await;
        self.administer("/v1/session/close", &json!({"session_id": gone}))
            .await;
        let there = self.another("payments-api").await;
        let roster = self.roster().await;
        assert_eq!(roster.iter().filter(|one| one["state"] == "offline").count(), 1);
        [&there, &self.session].map(|id| id[id.len() - 5..].to_owned())
    }

    /// Gives the team a session that says it is a mail gateway's, and answers its id.
    pub async fn gateway_of_mail(&self) -> String {
        let mail = Session {
            name: "mail-gateway",
            description: "",
            harness: brigade_gateway::resolve::HARNESS,
            harness_version: "0.1.0",
        };
        self.member.register(&self.team_ref, &mail, None).await.unwrap()
    }

    /// Sends a message from the member's session and answers its id.
    pub async fn send(&self, to: &str, body: &str, summary: &str, reply_to: Option<&str>) -> String {
        static SENT: AtomicU32 = AtomicU32::new(0);
        let key = format!("test-{}", SENT.fetch_add(1, Ordering::Relaxed));
        let sent = self
            .member
            .send(&Outgoing {
                sender_session_id: &self.session,
                recipient_session_id: to,
                body,
                summary,
                reply_to,
                idempotency_key: &key,
            })
            .await
            .unwrap();
        sent["message_id"].as_str().unwrap().to_owned()
    }

    /// Asks one of the administration requests as the member, who created the team and so owns it, the
    /// way a request over HTTP asks it.
    pub async fn administer(&self, path: &str, body: &Value) -> Value {
        self.engine
            .ask(
                Some(self.owner.clone()),
                false,
                true,
                path,
                Bytes::from(body.to_string()),
            )
            .await
            .unwrap()
    }

    /// Acknowledges a message the member's session received.
    pub async fn acknowledge(&self, message_id: &str) {
        self.member
            .acknowledge(&self.session, &[message_id])
            .await
            .unwrap();
    }

    /// What waits for the member's session, oldest first.
    pub async fn inbox(&self) -> Vec<Value> {
        self.member.receive(&self.session, 50).await.unwrap().0
    }

    /// The team's roster, the offline sessions too.
    pub async fn roster(&self) -> Vec<Value> {
        self.member.sessions(&self.team_ref, true).await.unwrap()
    }

    /// The team as a Slack gateway is configured to serve it.
    pub fn slack_team(&self) -> Team {
        Team::new(
            Kind::Slack,
            &Secret::of(&self.join_secret),
            "slack.teams[0].join_secret_file",
        )
        .unwrap()
    }
}

/// A Slack gateway's configuration for one team, its Web API at `api`.
pub fn slack(api: &str, join_secret: &str) -> config::Slack {
    config::Slack {
        bot_token: Secret::of(BOT_TOKEN),
        signing_secret: Secret::of(SIGNING_SECRET),
        bot_handle: "brigade".to_owned(),
        workspace: "example.slack.com".to_owned(),
        api: api.to_owned(),
        teams: vec![Secret::of(join_secret)],
    }
}

/// A mail gateway's configuration for one team, its provider's API at `api`. Anyone may write in.
pub fn mail(provider: MailProvider, api: &str, join_secret: &str) -> config::Mail {
    config::Mail {
        provider,
        api_key: Secret::of(API_KEY),
        webhook_secret: Secret::of(WEBHOOK_SECRET),
        api: Some(api.to_owned()),
        teams: vec![MailTeam {
            join_secret: Secret::of(join_secret),
            inbox: "ops@in.example.com".to_owned(),
            public_address: "ops@example.com".to_owned(),
            from: "Ops <ops@example.com>".to_owned(),
            allowed_senders: Vec::new(),
        }],
    }
}

/// The gateways of a configuration, their state under `data`.
pub fn gateways(data: &Path, engine: &Client, config: config::Gateways) -> Gateways {
    super::ready(config, data)
        .unwrap()
        .expect("a configuration with a gateway")
        .on(engine.clone())
}

/// A team, its gateways and the loop's place between two passes: what a test of a handler stands on.
pub struct World {
    /// The test's directory.
    pub data: PathBuf,
    /// The engine.
    pub engine: Client,
    /// The team `ops` and its member's session.
    pub ops: Ops,
    /// The gateways.
    pub gateways: Gateways,
    /// The loop, pass by pass.
    pub turns: Turns,
    /// What the gateways were configured with, for a server that is started again.
    config: config::Gateways,
    /// Says the server is not stopping; kept so that the loop's side of it stays open.
    stop: watch::Sender<bool>,
}

impl World {
    /// A team whose gateways are the ones `config` makes of its join secret. No gateway has had a turn.
    pub async fn new(name: &str, config: impl FnOnce(&str) -> config::Gateways) -> Self {
        // A test can have one after another of one name, and the engine of the one before may still be closing.
        static WORLDS: AtomicU32 = AtomicU32::new(0);
        let data = scratch(&format!("{name}-{}", WORLDS.fetch_add(1, Ordering::Relaxed)));
        let started = started_on(&data);
        // The engine closes once nobody has it any more, and writes the team's board and a snapshot then: the directory
        // goes after that.
        let (thread, over) = (started.thread, data.clone());
        std::thread::spawn(move || {
            let _ = thread.join();
            let _ = std::fs::remove_dir_all(over);
        });
        let engine = started.client;
        let ops = team(&engine).await;
        let config = config(&ops.join_secret);
        let gateways = gateways(&data, &engine, config.clone());
        let turns = Turns::new(&gateways);
        let (stop, _) = watch::channel(false);
        Self {
            data,
            engine,
            ops,
            gateways,
            turns,
            config,
            stop,
        }
    }

    /// The gateways as a server that ended without a word and was started again has them: whatever was
    /// being carried is forgotten, and what the state's file holds is all they know. `lost` is what of the
    /// file's content the ending took with it, for a test that ends the server between two writes.
    pub fn crash(&mut self, lost: impl FnOnce(&mut Value)) {
        self.crash_of("state.json", lost);
    }

    /// [`World::crash`] with another of the gateways' files.
    pub fn crash_of(&mut self, name: &str, lost: impl FnOnce(&mut Value)) {
        let file = self.data.join("gateway").join(name);
        let mut state: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        lost(&mut state);
        std::fs::write(&file, state.to_string()).unwrap();
        self.gateways = gateways(&self.data, &self.engine, self.config.clone());
        self.turns = Turns::new(&self.gateways);
    }

    /// A team with a Slack gateway whose Slack is `api`, after the turn that made it a member.
    pub async fn with_slack(name: &str, api: &StandIn) -> Self {
        let api = format!("{}/api", api.url);
        let mut world = Self::new(name, |join_secret| config::Gateways {
            slack: Some(slack(&api, join_secret)),
            mail: None,
            msteams: None,
        })
        .await;
        world.pass().await;
        world
    }

    /// A team with a mail gateway whose provider is at `api`, after the turn that made it a member.
    pub async fn with_mail(name: &str, provider: MailProvider, api: &StandIn) -> Self {
        let mut world = Self::new(name, |join_secret| config::Gateways {
            slack: None,
            mail: Some(mail(provider, &api.url, join_secret)),
            msteams: None,
        })
        .await;
        world.pass().await;
        world
    }

    /// One pass of the loop: every gateway's turn, and what each did.
    pub async fn pass(&mut self) -> Vec<Tally> {
        self.turns.pass(&self.gateways, &self.stop.subscribe()).await
    }

    /// The gateway of a kind, as an endpoint finds it.
    pub async fn gateway(&self, kind: Kind) -> Served {
        self.gateways
            .served(kind)
            .await
            .into_iter()
            .next()
            .expect("a gateway with a session")
    }

    /// Moves the engine's clock this many days ahead of the machine's.
    pub fn after_days(&self, days: i64) {
        engine::tests::move_clock(&self.data, days * 24 * 60 * 60);
    }

    /// What waits for the gateway's session of a kind.
    pub async fn waiting(&self, kind: Kind) -> usize {
        self.gateway(kind).await.inbox().await.unwrap().0.len()
    }
}

/// The bot's id in every test of the Teams gateway.
pub const APP_ID: &str = "aaaaaaaa-0000-4000-8000-000000000001";
/// The configured directory.
pub const DIRECTORY: &str = "dddddddd-0000-4000-8000-000000000002";
/// The bot's secret.
pub const APP_SECRET: &str = "fake~app-secret-MUST-NOT-LEAK";

/// A Teams gateway's configuration for one team, Microsoft's services at `api`.
pub fn msteams(api: &str, join_secret: &str) -> config::MsTeams {
    config::MsTeams {
        app_id: APP_ID.to_owned(),
        app_secret: Secret::of(APP_SECRET),
        directory: DIRECTORY.to_owned(),
        bot_name: "Brigade".to_owned(),
        stand_in: Some(api.to_owned()),
        teams: vec![Secret::of(join_secret)],
    }
}

/// What the stand-in for Microsoft's services answers when all is well: its keys, of which `k1` signs for Teams and
/// `k2`, the same key, for another channel; a token for the bot; Dana Reed for whoever is asked after; an id for
/// every post, in a chat or in a thread; and the team Engineering with its channels Checkout and Outside, the second of them
/// shared.
pub fn microsoft(asked: &super::standin::Asked) -> super::standin::Said {
    use super::standin::Said;
    let key = crate::jwt::testing::published_key(&crate::jwt::testing::key("signing-key.der"));
    let published = |kid: &str, channel: &str| json!({"kid": kid, "kty": "RSA", "n": key.n, "e": key.e, "endorsements": [channel]});
    let named = asked.named();
    match named.as_str() {
        "GET /metadata" => {
            let host = asked.header("host").unwrap_or_default();
            Said::json(200, &json!({"jwks_uri": format!("http://{host}/keys")}))
        }
        "GET /keys" => Said::json(
            200,
            &json!({"keys": [published("k1", "msteams"), published("k2", "telephony")]}),
        ),
        _ if named.ends_with("/oauth2/v2.0/token") => Said::json(
            200,
            &json!({"token_type": "Bearer", "expires_in": 3600, "access_token": "bot-token-MUST-NOT-LEAK"}),
        ),
        _ if named.contains("/members/") => Said::json(
            200,
            &json!({"id": "29:dana", "name": "Dana Reed", "aadObjectId": DANA, "tenantId": DIRECTORY,
                    "email": "Dana@Example.com", "userPrincipalName": "dana.reed@example.com"}),
        ),
        _ if named.contains("/pagedMembers") => Said::json(
            200,
            &json!({"members": [
                {"id": "29:dana", "name": "Dana Reed", "email": "dana@example.com"},
                {"id": "29:pat", "name": "Pat Wells", "email": "pat@example.com"},
            ]}),
        ),
        _ if named.starts_with("GET /v1.0/teams/") => {
            let kind = if named.contains("outside") {
                "shared"
            } else {
                "standard"
            };
            let name = if named.contains("engineering") {
                "General"
            } else {
                "Checkout"
            };
            Said::json(200, &json!({"displayName": name, "membershipType": kind}))
        }
        _ if named.contains("/v3/teams/") && named.ends_with("/conversations") => Said::json(
            200,
            &json!({"conversations": [{"id": ENGINEERING, "type": "standard"}, {"id": CHECKOUT, "name": "Checkout"},
                                      {"id": "19:outside@thread.tacv2", "name": "Outside", "type": "shared"}]}),
        ),
        _ if named.contains("/v3/teams/") => Said::json(
            200,
            &json!({"id": ENGINEERING, "name": "Engineering", "aadGroupId": "eeee0000-0000-4000-8000-000000000004"}),
        ),
        _ if named.ends_with("/activities") => Said::json(200, &json!({"id": "1700000000100"})),
        _ if named.contains("/replyChains/") => Said::json(200, &json!({"id": "1700000000200"})),
        // As some of Microsoft's servers do.
        _ if named.contains("/reactions/") && asked.header("content-length").is_none() => {
            Said::json(411, &json!({}))
        }
        _ if named.contains("/reactions/") => Said::json(200, &json!({})),
        _ => Said::json(
            404,
            &json!({"error": {"code": "NotFound", "message": "no such thing"}}),
        ),
    }
}

/// A Teams team, which is its first channel's id too.
pub const ENGINEERING: &str = "19:engineering@thread.tacv2";
/// A channel of it.
pub const CHECKOUT: &str = "19:checkout@thread.tacv2";

/// Dana Reed's id in the directory.
pub const DANA: &str = "dada0000-0000-4000-8000-000000000003";

impl World {
    /// A team with a Teams gateway whose Microsoft is `api`, after the turn that made it a member.
    pub async fn with_msteams(name: &str, api: &StandIn) -> Self {
        let mut world = Self::new(name, |join_secret| config::Gateways {
            msteams: Some(msteams(&api.url, join_secret)),
            ..config::Gateways::default()
        })
        .await;
        world.pass().await;
        world
    }
}
