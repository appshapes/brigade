//! The board's app in a browser: who is let in, and how they sign in.
//!
//! Everything is under `/app/`: pages, and requests of the app's own under `/app/api/`, which are outside the
//! contract because the app and its server are always the same release. A request is a `POST` with a JSON body, from
//! the app's own page (its `Origin`) and with the app's own header, and is answered with the contract's envelope.
//!
//! What a sign-in needs until the provider sends the browser back is in a cookie that this process sealed, and
//! nowhere here: strangers begin as many as they like and fill nothing. Who is let in is `brigade_core::access`'s to
//! say, and this module only carries it. No line of the log has an account, an address, a link or a cookie.

pub mod config;
mod provider;

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use brigade_core::access::{Act, BROWSER_SECONDS, Invitation, SignIn};
use brigade_core::hash::sha256_hex;
use brigade_core::json::Document;
use brigade_core::{Error, Timestamp};
use brigade_log::{KEY_BYTES, Sealer};
use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue,
    LOCATION, ORIGIN, REFERRER_POLICY, SET_COOKIE, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS,
};
use hyper::{Method, Request, Response};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};

use self::config::Config;
use self::provider::{Provider, Refused};
use crate::engine::{AppAsk, Client};
use crate::gateway::client::Outbound;
use crate::gateway::refusals::Refusals;
use crate::http::{body_of, respond, response};
use crate::note::{note, now};

/// The cookie of a browser that is signed in.
const BROWSER_COOKIE: &str = "__Host-brigade";

/// The cookie of a browser that is at the provider.
const PENDING_COOKIE: &str = "__Host-brigade-signing-in";

/// How long a browser may be at the provider, in seconds.
const PENDING_SECONDS: i64 = 10 * 60;

/// The header that every request of the app's has, and no form of another page can.
const APP_HEADER: &str = "brigade-app";

/// The longest body of a request of the app's, in bytes.
const MAX_BODY_BYTES: usize = 64 << 10;

/// How many sign-ins are at a provider for the server at once.
const PLACES: usize = 32;

/// How long one waits for a place.
const PLACE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long before the server's secret at a provider ends its log says so, in nanoseconds.
const WARNED_AHEAD: i64 = 30 * 24 * 60 * 60 * 1_000_000_000;

/// How often that is looked at.
const LOOKED_AT_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// What a page may load and do: its own files, and nothing of anybody else's.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
                      base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const HTML: &str = "text/html; charset=utf-8";
const SCRIPT: &str = "text/javascript; charset=utf-8";

/// The app, on a server whose operator set up who signs in to it.
pub struct App {
    /// The server's public address.
    pub address: String,
    providers: Vec<Provider>,
    outbound: Outbound,
    /// What seals the cookies of this process's sign-ins.
    sealer: Sealer,
    places: Semaphore,
    /// The sign-ins that failed, said at most once a minute for each reason.
    refusals: Refusals,
}

/// A sign-in while its browser is at the provider.
#[derive(Serialize, Deserialize)]
struct Pending {
    provider: String,
    state: String,
    nonce: String,
    verifier: String,
    /// The hash of the link it came with.
    link: Option<String>,
    /// The hash of the cookie of the browser whose person gets this account too.
    added_to: Option<String>,
    ends_at: Timestamp,
}

impl Pending {
    /// Whether what a provider sent back is the answer to this sign-in, in time.
    fn is_answered(&self, state: Option<&str>, provider: &str, now: Timestamp) -> bool {
        state == Some(self.state.as_str()) && self.provider == provider && self.ends_at > now
    }
}

/// Text that nobody can guess.
fn unguessable() -> Result<String, Error> {
    let mut bytes = [0_u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::unavailable("the server has no randomness to give"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The value of a cookie that the request has.
fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut cookies = headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'));
    cookies.find_map(|one| one.trim().strip_prefix(name)?.strip_prefix('='))
}

/// The hash of the cookie of a browser that says it is signed in.
fn browser(headers: &HeaderMap) -> Option<String> {
    cookie(headers, BROWSER_COOKIE).map(sha256_hex)
}

/// Has the browser keep a cookie for that many seconds; none ends it.
fn keep(response: &mut Response<Full<Bytes>>, name: &str, value: &str, seconds: i64) {
    let line = format!("{name}={value}; Max-Age={seconds}; Path=/; Secure; HttpOnly; SameSite=Lax");
    if let Ok(line) = HeaderValue::from_str(&line) {
        response.headers_mut().append(SET_COOKIE, line);
    }
}

fn head(response: &mut Response<Full<Bytes>>, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, value);
    }
}

/// One file of the app's.
fn file(status: u16, kind: &str, body: String) -> Response<Full<Bytes>> {
    let mut file = response(status, body);
    head(&mut file, CONTENT_TYPE, kind);
    file
}

/// Sends the browser on.
fn sent_to(address: &str) -> Response<Full<Bytes>> {
    let mut sent = file(303, HTML, String::new());
    head(&mut sent, LOCATION, address);
    sent
}

/// Text as it is written in a page.
fn escaped(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '"' => written.push_str("&quot;"),
            _ => written.push(character),
        }
    }
    written
}

/// The page that says why nobody was signed in.
fn sorry(status: u16, why: &str) -> Response<Full<Bytes>> {
    file(
        status,
        HTML,
        include_str!("pages/sorry.html").replace("{{why}}", &escaped(why)),
    )
}

/// The value of one member of a query.
fn asked_for(query: &str, name: &str) -> Option<String> {
    let value = query
        .split('&')
        .find_map(|member| member.strip_prefix(name)?.strip_prefix('='))?;
    let (mut bytes, mut rest) = (Vec::with_capacity(value.len()), value.as_bytes());
    while let [byte, after @ ..] = rest {
        rest = after;
        bytes.push(match (byte, after) {
            (b'+', _) => b' ',
            (b'%', [high, low, after @ ..]) => {
                rest = after;
                let digit = |byte: u8| char::from(byte).to_digit(16);
                u8::try_from(digit(*high)? * 16 + digit(*low)?).ok()?
            }
            (byte, _) => *byte,
        });
    }
    String::from_utf8(bytes).ok()
}

/// A request's document, and the members of it that are asked for.
struct Asked(Document);

impl Asked {
    fn text(&self, name: &str) -> Result<Option<String>, Error> {
        Ok(self.0.named_text(name)?.filter(|text| !text.is_empty()))
    }

    fn must(&self, name: &str) -> Result<String, Error> {
        self.text(name)?.ok_or_else(|| Error::required(name))
    }

    fn says(&self, name: &str) -> Result<bool, Error> {
        Ok(self.0.named_boolean(name)?.unwrap_or(false))
    }

    /// What the server keeps of the link whose secret the request has.
    fn link(&self) -> Result<Option<String>, Error> {
        Ok(self.text("link")?.map(|secret| sha256_hex(&secret)))
    }
}

impl App {
    /// The app as the operator set it up.
    ///
    /// # Errors
    /// A sentence, when the system gives no randomness.
    pub fn new(config: Config) -> Result<Self, String> {
        let mut key = [0_u8; KEY_BYTES];
        SystemRandom::new()
            .fill(&mut key)
            .map_err(|_| "the system gives no randomness".to_owned())?;
        Ok(Self {
            address: config.address,
            providers: config.providers,
            outbound: Outbound::new(),
            sealer: Sealer::new(&key).map_err(|error| error.to_string())?,
            places: Semaphore::new(PLACES),
            refusals: Refusals::default(),
        })
    }

    /// Whether a request for that path is the app's.
    #[must_use]
    pub fn takes(path: &str) -> bool {
        path == "/app" || path.starts_with("/app/")
    }

    /// Whom people sign in with, for the server's own line.
    #[must_use]
    pub fn with_whom(&self) -> String {
        let titles: Vec<&str> = self.providers.iter().map(|of| of.kind.title()).collect();
        titles.join(" and ")
    }

    /// What the operator is to be told of the server's secrets at the providers.
    fn warnings(&self, now: Timestamp) -> Vec<String> {
        self.providers
            .iter()
            .filter_map(|provider| {
                let (ends, title) = (provider.secret_ends?, provider.kind.title());
                let day = ends.rfc3339();
                let day = day.split('T').next().unwrap_or_default();
                if ends <= now {
                    Some(format!(
                        "the server's client secret at {title} ended on {day}, by the app's configuration: unless its file \
                         has a newer one, nobody new signs in with {title}. Write the newer one's day there, and start \
                         the server again"
                    ))
                } else if ends.0.saturating_sub(now.0) <= WARNED_AHEAD {
                    Some(format!(
                        "the server's client secret at {title} ends on {day}: make a new one there, put it in its \
                         file, and write its day in the app's configuration"
                    ))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Says once a day what the operator is to be told, until the server stops.
    pub async fn watch(&self, mut stopping: watch::Receiver<bool>) {
        loop {
            for line in self.warnings(now()) {
                note(&line);
            }
            tokio::select! {
                () = tokio::time::sleep(LOOKED_AT_EVERY) => {}
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
        }
    }

    fn provider(&self, name: &str) -> Option<&Provider> {
        self.providers.iter().find(|of| of.kind.name() == name)
    }

    fn redirect(&self, provider: &Provider) -> String {
        format!("{}/app/signed-in/{}", self.address, provider.kind.name())
    }

    /// Says in the log why a provider vouched for nobody, and to whoever signs in what they can do.
    fn failed(&self, provider: &Provider, refused: Refused) -> Error {
        let title = provider.kind.title();
        let (why, said) = match refused {
            Refused::Account(said) => return Error::conflict(said, "account_not_taken"),
            Refused::Secret => (
                "it does not take the server's client secret".to_owned(),
                format!(
                    "{title} does not take this server's own secret any more, so nobody can sign in with {title} until \
                     whoever runs the server makes a new one."
                ),
            ),
            Refused::Failed(why) => (
                why,
                format!(
                    "{title} did not confirm who you are. Try again, and if it goes on, tell whoever runs the server."
                ),
            ),
        };
        if let Some(line) = self
            .refusals
            .refused(&format!("a sign-in with {title} failed: {why}"), now())
        {
            note(&line);
        }
        Error::unavailable(&said)
    }

    /// Answers one request under `/app`.
    pub async fn answer(&self, engine: &Client, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let path = request.uri().path().to_owned();
        let mut answer = if let Some(name) = path.strip_prefix("/app/api/") {
            self.asked(engine, name, request).await
        } else if !matches!(*request.method(), Method::GET | Method::HEAD) {
            sorry(405, "This address is a page.")
        } else if let Some(provider) = path.strip_prefix("/app/signed-in/") {
            let query = request.uri().query().unwrap_or_default().to_owned();
            self.signed_in(engine, provider, &query, request.headers()).await
        } else {
            match path.as_str() {
                "/app" => sent_to("/app/"),
                "/app/" => file(200, HTML, include_str!("pages/home.html").to_owned()),
                "/app/join" => file(200, HTML, include_str!("pages/join.html").to_owned()),
                "/app/home.js" => file(200, SCRIPT, include_str!("pages/home.js").to_owned()),
                "/app/join.js" => file(200, SCRIPT, include_str!("pages/join.js").to_owned()),
                "/app/app.js" => file(200, SCRIPT, include_str!("pages/app.js").to_owned()),
                "/app/app.css" => file(
                    200,
                    "text/css; charset=utf-8",
                    include_str!("pages/app.css").to_owned(),
                ),
                _ => sorry(404, "There is no such page."),
            }
        };
        // `same-origin` and not `no-referrer`, with which some browsers send no Origin that says anything.
        head(&mut answer, REFERRER_POLICY, "same-origin");
        head(&mut answer, CACHE_CONTROL, "no-store");
        head(&mut answer, CONTENT_SECURITY_POLICY, POLICY);
        head(&mut answer, X_CONTENT_TYPE_OPTIONS, "nosniff");
        if self.address.starts_with("https://") {
            head(&mut answer, STRICT_TRANSPORT_SECURITY, "max-age=31536000");
        }
        answer
    }

    /// Answers one request of the app's own.
    async fn asked(&self, engine: &Client, name: &str, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let headers = request.headers().clone();
        let known = matches!(
            name,
            "providers"
                | "link"
                | "refuse-link"
                | "sign-in"
                | "me"
                | "invite"
                | "withdraw"
                | "remove"
                | "sign-out"
        );
        if !known {
            return respond(Err(Error::no_such_endpoint()));
        }
        if request.method() != Method::POST {
            return respond(Err(Error::not_a_post()));
        }
        // Another site's page can have a browser send a request here, with its cookie. It cannot say that it is this
        // site's, and it cannot add a header without asking first, which nothing here grants.
        if headers.get(ORIGIN).and_then(|origin| origin.to_str().ok()) != Some(self.address.as_str()) {
            return respond(Err(Error::refused_value(
                "the page's address",
                &format!("the server's own, {}", self.address),
            )));
        }
        if headers.get(APP_HEADER).is_none_or(|value| value != "1") {
            return respond(Err(Error::refused_value("the header Brigade-App", "1")));
        }
        let asked = match body_of(request, MAX_BODY_BYTES).await {
            Ok(body) => Document::parse(&body).map(Asked),
            Err(error) => Err(error),
        };
        let mut kept = None;
        let answered = match asked {
            Ok(asked) => self.carried(engine, name, &asked, &headers, &mut kept).await,
            Err(error) => Err(error),
        };
        let signed_out = name == "sign-out" && answered.is_ok();
        let mut answer = respond(answered);
        if let Some(pending) = kept {
            keep(&mut answer, PENDING_COOKIE, &pending, PENDING_SECONDS);
        }
        if signed_out {
            keep(&mut answer, BROWSER_COOKIE, "", 0);
        }
        answer
    }

    /// Does what a request of the app's asks. `kept` is what the browser keeps while it is at the provider.
    async fn carried(
        &self,
        engine: &Client,
        name: &str,
        asked: &Asked,
        headers: &HeaderMap,
        kept: &mut Option<String>,
    ) -> Result<Value, Error> {
        let act = match name {
            "providers" => {
                let provider = |of: &Provider| json!({"name": of.kind.name(), "title": of.kind.title()});
                let providers: Vec<Value> = self.providers.iter().map(provider).collect();
                return Ok(json!({"providers": providers}));
            }
            "link" | "refuse-link" => {
                let link = asked.link()?.ok_or_else(|| Error::required("link"))?;
                let ask = if name == "link" {
                    AppAsk::Look(link)
                } else {
                    AppAsk::Refuse(link)
                };
                return engine.app(ask).await;
            }
            "sign-in" => {
                let (url, pending) = self.begun(engine, asked, headers).await?;
                *kept = Some(pending);
                return Ok(json!({"url": url}));
            }
            "me" => Act::Me,
            "invite" => Act::Invite(asked.must("team_ref")?, Invitation::read(&asked.0)?),
            "withdraw" => Act::Withdraw(asked.must("team_ref")?, asked.must("invitation_id")?),
            "remove" => Act::Remove(asked.must("team_ref")?, asked.must("person_id")?),
            "sign-out" => Act::SignOut {
                everywhere: asked.says("everywhere")?,
            },
            _ => return Err(Error::no_such_endpoint()),
        };
        engine
            .app(AppAsk::Act {
                browser: browser(headers),
                act,
            })
            .await
    }

    /// Begins a sign-in: where the browser goes, and the cookie it takes there.
    async fn begun(
        &self,
        engine: &Client,
        asked: &Asked,
        headers: &HeaderMap,
    ) -> Result<(String, String), Error> {
        let name = asked.must("provider")?;
        let provider = self
            .provider(&name)
            .ok_or_else(|| Error::refused_value("provider", "one that this server has"))?;
        let link = asked.link()?;
        if let Some(link) = &link {
            let looked = engine.app(AppAsk::Look(link.clone())).await?;
            // An installation's own link says who its member is, so they said that it is theirs.
            if looked.get("installation").is_some() && !asked.says("mine")? {
                return Err(Error::refused_value("mine", "true for a member's own link"));
            }
        }
        let added_to = if asked.says("add")? {
            let browser = browser(headers);
            let act = Act::Me;
            engine
                .app(AppAsk::Act {
                    browser: browser.clone(),
                    act,
                })
                .await?;
            browser
        } else {
            None
        };
        let pending = Pending {
            provider: name,
            state: unguessable()?,
            nonce: unguessable()?,
            verifier: unguessable()?,
            link,
            added_to,
            ends_at: now().plus_seconds(PENDING_SECONDS),
        };
        let secrets = (
            pending.state.as_str(),
            pending.nonce.as_str(),
            pending.verifier.as_str(),
        );
        let _place = self.place().await?;
        let url = provider
            .address(&self.outbound, &self.redirect(provider), secrets)
            .await
            .map_err(|refused| self.failed(provider, refused))?;
        let sealed = serde_json::to_vec(&pending)
            .ok()
            .and_then(|pending| self.sealer.seal(&pending).ok())
            .ok_or_else(|| Error::unavailable("the server could not begin a sign-in"))?;
        Ok((url, URL_SAFE_NO_PAD.encode(sealed)))
    }

    async fn place(&self) -> Result<tokio::sync::SemaphorePermit<'_>, Error> {
        match tokio::time::timeout(PLACE_TIMEOUT, self.places.acquire()).await {
            Ok(Ok(place)) => Ok(place),
            _ => Err(Error::unavailable(
                "Many people are signing in at once. Try again in a minute.",
            )),
        }
    }

    /// Answers the browser that a provider sent back: signed in and on its way to the app, or told why not.
    async fn signed_in(
        &self,
        engine: &Client,
        name: &str,
        query: &str,
        headers: &HeaderMap,
    ) -> Response<Full<Bytes>> {
        let mut answer = match self.completed(engine, name, query, headers).await {
            Ok((result, browser)) => {
                let mut sent = sent_to(if result["already_in"] == true {
                    "/app/#already-in"
                } else if result["added"] == true {
                    "/app/#added"
                } else {
                    "/app/"
                });
                if let Some(browser) = browser {
                    keep(&mut sent, BROWSER_COOKIE, &browser, BROWSER_SECONDS);
                }
                sent
            }
            Err(error) => sorry(error.code.http_status(), &sentence(&error.message)),
        };
        // It has served, whatever came of it.
        keep(&mut answer, PENDING_COOKIE, "", 0);
        answer
    }

    /// Completes a sign-in, and hands back the cookie of a browser that is signed in by it.
    async fn completed(
        &self,
        engine: &Client,
        name: &str,
        query: &str,
        headers: &HeaderMap,
    ) -> Result<(Value, Option<String>), Error> {
        let begin_again = || {
            Error::conflict(
                "This sign-in was not begun in this browser, or it took too long. Begin again.",
                "begin_again",
            )
        };
        let pending: Pending = cookie(headers, PENDING_COOKIE)
            .and_then(|sealed| URL_SAFE_NO_PAD.decode(sealed).ok())
            .and_then(|sealed| self.sealer.open(&sealed).ok())
            .and_then(|pending| serde_json::from_slice(&pending).ok())
            .ok_or_else(begin_again)?;
        if !pending.is_answered(asked_for(query, "state").as_deref(), name, now()) {
            return Err(begin_again());
        }
        let provider = self.provider(name).ok_or_else(begin_again)?;
        let Some(code) = asked_for(query, "code").filter(|code| !code.is_empty()) else {
            let title = provider.kind.title();
            return Err(Error::conflict(
                &format!("{title} signed nobody in. If you stopped it, begin again."),
                "stopped",
            ));
        };
        let place = self.place().await?;
        let identity = provider
            .identity(
                &self.outbound,
                &self.redirect(provider),
                (&code, &pending.nonce, &pending.verifier),
                now(),
            )
            .await
            .map_err(|refused| self.failed(provider, refused))?;
        drop(place);
        let had = browser(headers);
        // Another account is for whoever is signed in here now, and not for who was when it was begun.
        if pending.added_to.is_some() && pending.added_to != had {
            return Err(begin_again());
        }
        let secret = unguessable()?;
        let adds = pending.added_to.is_some();
        let who = SignIn {
            identity,
            link: pending.link,
            added_to: pending.added_to,
            had,
            browser: sha256_hex(&secret),
        };
        let result = engine.app(AppAsk::SignIn(Box::new(who))).await?;
        Ok((result, (!adds).then_some(secret)))
    }
}

/// A sentence of the rules as a page shows it.
fn sentence(message: &str) -> String {
    let mut characters = message.chars();
    let first = characters.next().map(|first| first.to_uppercase().to_string());
    let mut said = first.unwrap_or_default() + characters.as_str();
    if !said.ends_with('.') {
        said.push('.');
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_of_a_query_is_read_as_it_was_written() {
        let query = "state=a%2Fb&code=4%2F0A+b&xcode=no&bad=%zz";
        assert_eq!(asked_for(query, "state").as_deref(), Some("a/b"));
        assert_eq!(asked_for(query, "code").as_deref(), Some("4/0A b"));
        assert_eq!(asked_for(query, "bad"), None);
        assert_eq!(asked_for(query, "de"), None);
        assert_eq!(asked_for("code=%", "code").as_deref(), Some("%"));
    }

    /// The cookie's own end is the browser's to keep, so the server holds the end it wrote in it.
    #[test]
    fn a_sign_in_is_answered_by_its_provider_with_its_state_and_in_time() {
        let pending = Pending {
            provider: "google".into(),
            state: "s".into(),
            nonce: "n".into(),
            verifier: "v".into(),
            link: None,
            added_to: None,
            ends_at: Timestamp(100),
        };
        assert!(pending.is_answered(Some("s"), "google", Timestamp(99)));
        assert!(!pending.is_answered(Some("s"), "google", Timestamp(100)));
        assert!(!pending.is_answered(Some("s"), "microsoft", Timestamp(99)));
        assert!(!pending.is_answered(Some("t"), "google", Timestamp(99)));
        assert!(!pending.is_answered(None, "google", Timestamp(99)));
    }

    #[test]
    fn a_cookie_is_found_by_its_whole_name() {
        let mut headers = HeaderMap::new();
        headers.append(
            COOKIE,
            HeaderValue::from_static("__Host-brigade-signing-in=p; x__Host-brigade=no"),
        );
        assert_eq!(cookie(&headers, BROWSER_COOKIE), None);
        headers.append(COOKIE, HeaderValue::from_static("a=b; __Host-brigade=yes"));
        assert_eq!(cookie(&headers, BROWSER_COOKIE), Some("yes"));
        assert_eq!(cookie(&headers, PENDING_COOKIE), Some("p"));
    }

    #[test]
    fn a_sentence_of_the_rules_is_shown_as_one() {
        assert_eq!(sentence("this link has ended"), "This link has ended.");
        assert_eq!(escaped("<a href=\"x\">&"), "&lt;a href=&quot;x&quot;&gt;&amp;");
    }

    #[test]
    fn the_operator_is_told_of_a_secret_that_ends() {
        const DAY: i64 = 24 * 60 * 60 * 1_000_000_000;
        let ends = Timestamp(100 * DAY);
        let provider = Provider::new(
            provider::Kind::Microsoft,
            "us".into(),
            crate::gateway::config::Secret::of("s"),
            Some(ends),
            None,
            false,
            None,
        );
        let config = Config {
            address: "https://b.example".into(),
            providers: vec![provider],
        };
        let app = App::new(config).unwrap();
        assert!(app.warnings(Timestamp(69 * DAY)).is_empty());
        assert!(app.warnings(Timestamp(70 * DAY))[0].contains("Microsoft ends on 1970-04-11"));
        assert!(app.warnings(Timestamp(100 * DAY))[0].contains("Microsoft ended on 1970-04-11"));
    }
}
