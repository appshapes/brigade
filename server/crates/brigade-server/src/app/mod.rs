//! The board's app in a browser: who is let in, and how they sign in.
//!
//! Everything is under `/app/`: pages, and requests of the app's own under `/app/api/`, which are outside the
//! contract because the app and its server are always the same release. A request is a `POST` with a JSON body, from
//! the app's own page (its `Origin`) and with the app's own header, and is answered with the contract's envelope.
//!
//! What a sign-in needs until the provider sends the browser back is in a cookie that this process sealed, and
//! nowhere here: strangers begin as many as they like and fill nothing. Who is let in is `brigade_core::access`'s to
//! say, and this module only carries it. No line of the log has an account, an address, a link or a cookie.

mod arrivals;
mod asked;
mod board;
pub mod config;
pub mod filed;
mod files;
mod follower;
mod kept;
pub mod provider;
mod right;
mod words;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use brigade_board::time::Instant as Moment;
use brigade_connect::copies::Same;
use brigade_connect::jira::way::Named;
use brigade_connect::jira::{JIRA as AT_JIRA, Settled};
use brigade_connect::source::{Source, Tool};
use brigade_connect::trello::TRELLO as AT_TRELLO;
use brigade_connect::{Answers, Awaited};
use brigade_core::access::{Act, BROWSER_SECONDS, Invitation, Pictures, SignIn};
use brigade_core::connections::{EndsGoTo, FilesSay, MOST_BOARDS};
use brigade_core::error::PROTOCOL_VERSION;
use brigade_core::hash::sha256_hex;
use brigade_core::json::Document;
use brigade_core::owners;
use brigade_core::people::{Confirmation, Naming, Parted};
use brigade_core::picture::Picture;
use brigade_core::trials::{FILES, For, JIRA, TRELLO, Trial, leave_out};
use brigade_core::{Code, Error, Timestamp, envelope_error};
use brigade_log::{KEY_BYTES, Sealer};
use flate2::Compression;
use http_body_util::{Either, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    ACCEPT, ACCEPT_ENCODING, CACHE_CONTROL, CONNECTION, CONTENT_ENCODING, CONTENT_SECURITY_POLICY,
    CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue, LOCATION, ORIGIN, REFERRER_POLICY, SET_COOKIE,
    STRICT_TRANSPORT_SECURITY, VARY, X_CONTENT_TYPE_OPTIONS,
};
use hyper::{Method, Request, Response};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};

use self::arrivals::{Arrivals, Held, Reads, Stopped, Unsettled};
use self::board::{FilesThere, Folds, Question};
use self::config::Config;
use self::filed::Answered;
use self::files::Files;
use self::follower::{Follower, Standing, With};
use self::kept::Disk;
use self::provider::{Provider, Refused};
use self::right::Rights;
use crate::engine::{self, AppAsk, AtWork, Client, ConnectionAsk};
use crate::gateway::refusals::Refusals;
use crate::http::{body_of, response};
use crate::jira::{Here, Jira};
use crate::note::{note, now};
use crate::outbound::Outbound;
use crate::store::Store;
use crate::tool::{self, Alone, There};
use crate::trello::hooks;
use crate::trello::{Asking, Follows, Looked, Reading, Together, Trello, Trouble, not_seen};

/// The cookie of a browser that is signed in.
const BROWSER_COOKIE: &str = "__Host-brigade";

/// The cookie of a browser that is at the provider.
const PENDING_COOKIE: &str = "__Host-brigade-signing-in";

/// How long a browser may be at the provider, in seconds.
const PENDING_SECONDS: i64 = 10 * 60;

/// The header that every request of the app's has, and no form of another page can.
const APP_HEADER: &str = "brigade-app";
/// The account that a page of the app is of, as `me` told it.
const ACCOUNT_HEADER: &str = "brigade-account";

/// The longest body of a request of the app's, in bytes.
const MAX_BODY_BYTES: usize = 64 << 10;

/// The longest body of an act, which has a text and the one it was written over, and of a piece of a file, in bytes.
const MAX_ACT_BYTES: usize = 1 << 20;

/// How many sign-ins are at a provider for the server at once.
const PLACES: usize = 32;

/// How long one waits for a place.
const PLACE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long before the server's secret at a provider ends its log says so, in nanoseconds.
const WARNED_AHEAD: i64 = 30 * 24 * 60 * 60 * 1_000_000_000;

/// How often that is looked at.
const LOOKED_AT_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// How often the boards that nobody asked for lately are looked for.
const LET_GO_EVERY: Duration = Duration::from_secs(5 * 60);

/// The longest a request waits for a board that is being read at Trello. Then it says how far that is, and is made again. Before
/// that it can wait as long once more, for which boards there are.
const READING_WAITS: Duration = Duration::from_secs(20);

/// The longest a request waits for a change of a board, in seconds.
const MOST_WAIT_SECONDS: i64 = 30;

/// The longest day of somebody's own, the one on which their clocks go back, and an hour more.
const LONGEST_DAY_SECONDS: i64 = 26 * 3600;

/// The longest address of the app's that somebody comes back to after a sign-in, in bytes.
const MOST_BACK_BYTES: usize = 512;

/// An answer that is shorter goes as it is: compressed it is no shorter on the way.
const PACKED_FROM_BYTES: usize = 1024;

/// What a page may load and do: its own files, the icon that its own style has in it, and nothing of anybody else's. The
/// marks of the providers are files of this server too, so a provider hears of nobody before they press its button.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
                      img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const HTML: &str = "text/html; charset=utf-8";

/// The app's requests that a browser may make twice, when its connection ended under one, and nothing is done twice:
/// their connection is kept. Every other one closes it with its answer.
fn may_be_repeated(name: &str) -> bool {
    matches!(
        name,
        "providers"
            | "me"
            | "people"
            | "star"
            | "put-away"
            | "note-away"
            | "owner"
            | "owners-seen"
            | "trials"
            | "trial"
            | "from-trello"
            | "from-jira"
    ) || of_a_board(name)
}

/// The requests about what a board says, and the one that changes it: an act that is sent again is done once. Nothing secret is in their answers, so these are compressed, and no other
/// one: an answer with a link in it that is compressed tells of the link by its length.
fn of_a_board(name: &str) -> bool {
    matches!(
        name,
        "board"
            | "item"
            | "project"
            | "project-since"
            | "requirement"
            | "release"
            | "changes"
            | "search"
            | "texts"
            | "written"
            | "look"
            | "followed"
            | "bring"
            | "bring-archived"
            | "follow-copies"
            | "let-go"
            | "leave-there"
            | "pause"
            | "take-back"
            | "write-back"
            | "may-write"
            | "new-work-there"
            | "new-work"
            | "files-come"
            | "who-is"
            | "act"
            | "file"
    )
}

/// The spaces of Jira that a team follows, and how many it can, as [`App::way_in`] has them.
fn spaces_here(of: &Value) -> (Vec<Here>, usize) {
    let here = Vec::deserialize(&of["here"]).unwrap_or_default();
    (
        here,
        of["most"]
            .as_u64()
            .map_or(0, |most| usize::try_from(most).unwrap_or(0)),
    )
}

/// What was written in a stretch of time, which is a day of the reader's own: a longer one is refused.
fn stretch(from: &str, until: &str) -> Result<Question, Error> {
    let at = |field, text| {
        Moment::parse(text).ok_or_else(|| Error::refused_value(field, "a time, as 2026-12-24T23:00:00Z"))
    };
    let (from, until) = (at("from", from)?, at("until", until)?);
    if until <= from || until.seconds - from.seconds > LONGEST_DAY_SECONDS {
        return Err(Error::refused_value(
            "until",
            "after from, and at most a day after it",
        ));
    }
    Ok(Question::Written(from, until))
}

/// Whether a text has a UUID's form.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// Whether a browser takes gzip.
fn takes_gzip(headers: &HeaderMap) -> bool {
    let mut offered = headers
        .get_all(ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','));
    offered.any(|one| {
        let mut parts = one.split(';').map(str::trim);
        parts.next() == Some("gzip")
            && !parts.any(|part| matches!(part, "q=0" | "q=0.0" | "q=0.00" | "q=0.000"))
    })
}

/// The address of the app's that somebody comes back to after they signed in: a path below `/app/` and its query, and
/// nothing that a browser could read as another place.
fn way_back(address: &str) -> Option<&str> {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/-_.~?&=%+,@!*".contains(&byte);
    let path = address.split('?').next().unwrap_or_default().to_ascii_lowercase();
    let fits = address.len() <= MOST_BACK_BYTES
        && address.starts_with("/app/")
        && address.bytes().all(plain)
        && !address.contains("//")
        // What leads up and out of `/app/`, also as `%2e`; and a `/` that is written another way.
        && !["/.", "%2e", "%2f", "%5c"].iter().any(|part| path.contains(part))
        && !["/app/api/", "/app/signed-in/", "/app/heard/", "/app/file/"].iter().any(|not| path.starts_with(not));
    fits.then_some(address)
}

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
    /// Whose pages stopped that the log says, and when.
    faults: std::sync::Mutex<Vec<(String, Timestamp)>>,
    files: Files,
    /// The boards that somebody asked for lately.
    folds: Arc<Folds>,
    /// What the server does for the boards of other tools that teams follow.
    arrivals: Arc<Arrivals>,
    /// What keeps those that are here in step.
    follower: Arc<Follower>,
    /// The same for the spaces of Jira.
    follows_jira: Arc<Follower>,
    /// What is remembered of Trello's boards over a stop, and of Jira's spaces.
    disk: OnceLock<Arc<Disk>>,
    jiras_disk: OnceLock<Arc<Disk>>,
    /// What puts cards right after the owner said that somebody there is somebody else.
    rights: Arc<Rights>,
    /// The server's account at Trello, where its operator set one up.
    trello: Option<Arc<Trello>>,
    /// And the one at Jira.
    jira: Option<Arc<Jira>>,
    /// The files on the work items, where the server keeps any.
    store: Option<Arc<Store>>,
}

impl App {
    /// The server's account at Trello, where a board is from there.
    fn trello_for(&self, of: &AtWork) -> Option<&Arc<Trello>> {
        self.trello.as_ref().filter(|_| of.tool == Trello::TOOL)
    }

    /// How the boards of a team stand that are here, by their ids there.
    fn stand(&self, team_ref: &str) -> HashMap<String, Standing> {
        let [trello, jira] = [&self.disk, &self.jiras_disk].map(|disk| disk.get().map(|disk| &disk.asking));
        let mut all = self.follower.stand(team_ref, trello);
        all.extend(self.follows_jira.stand(team_ref, jira));
        all
    }

    /// What is remembered over a stop of what a team follows in that tool.
    fn disk_for(&self, of: &AtWork) -> Option<&Arc<Disk>> {
        let all = [&self.disk, &self.jiras_disk];
        all.into_iter()
            .find_map(|disk| disk.get().filter(|disk| disk.tool == of.tool))
    }

    /// Has every board that is here be looked at now.
    fn look(&self) {
        self.follower.look();
        self.follows_jira.look();
    }

    /// The server's account at Jira, where a space is from there.
    fn jira_for(&self, of: &AtWork) -> Option<&Arc<Jira>> {
        self.jira.as_ref().filter(|_| of.tool == AT_JIRA)
    }
}

/// A board that a team follows is read with nobody at a page: that it is the team's was shown when it was brought.
impl Reads for App {
    async fn alone(&self, of: &AtWork) -> Option<Alone<'_>> {
        Some(self.jira_for(of)?.alone().await)
    }

    async fn read(&self, of: &AtWork, copied: BTreeSet<String>) -> Result<Arc<Reading>, Held> {
        if let Some(jira) = self.jira_for(of) {
            return jira.read_on(of, copied).await.map_err(Held::By);
        }
        let trello = self.trello_for(of).ok_or(Held::NoAccount)?;
        let (words, added) = (of.followed.words.clone(), of.followed.added.clone());
        let of = (of.team_ref.clone(), of.board.clone());
        let read = trello.read_on(&of, words, &added).await;
        read.map_err(Held::By)?.ok_or(Held::Again)
    }

    async fn archive(&self, of: &AtWork, cards: Option<&[String]>) -> Result<Source, Held> {
        if let Some(jira) = self.jira_for(of) {
            return jira.archive(of, cards).await.map_err(Held::By);
        }
        let trello = self.trello_for(of).ok_or(Held::NoAccount)?;
        let (board, added) = (of.board.as_str(), of.followed.added.as_str());
        let read = match cards {
            Some(cards) => trello.archived(board, added, cards).await,
            None => trello.archive(board, added).await,
        };
        read.map_err(Held::By)?.ok_or(Held::Again)
    }

    async fn asked(&self, of: &AtWork) -> Result<Unsettled, Held> {
        match self.disk_for(of) {
            None => Ok(Unsettled::default()),
            Some(disk) if of.tool == Jira::TOOL => {
                follower::makes::asked(disk, self.jira_for(of).map(|jira| &**jira), of).await
            }
            Some(disk) => follower::makes::asked(disk, self.trello_for(of).map(|trello| &**trello), of).await,
        }
    }

    /// Jira does not say that the account was let in anew, which whoever closed the space can have meant for somebody else.
    async fn is_shut(&self, engine: &Client, of: &AtWork) -> bool {
        let Some(jira) = self.jira_for(of) else {
            return false;
        };
        arrivals::is_cut(&**jira, engine, of).await
    }

    async fn awaited(&self, engine: &Client, of: &AtWork) -> Result<Awaited, Stopped> {
        match self.disk_for(of) {
            Some(disk) => follower::makes::awaited(disk, engine, of).await,
            None => Ok(Awaited::default()),
        }
    }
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
    /// The address of the app's that the browser goes to then.
    #[serde(default)]
    back: Option<String>,
    /// Whether whoever opened a member's own link said that it is theirs.
    #[serde(default)]
    is_said: bool,
    ends_at: Timestamp,
}

impl Pending {
    /// Whether what a provider sent back is the answer to this sign-in, in time.
    fn is_answered(&self, state: Option<&str>, provider: &str, now: Timestamp) -> bool {
        !self.state.is_empty()
            && state == Some(self.state.as_str())
            && self.provider == provider
            && self.ends_at > now
    }

    /// What it is, where that is neither a plain sign-in nor an invitation. Both are of the person who began it alone, and
    /// the next one at that browser may be another: neither can be tried again without being asked for anew.
    fn is_of_one(&self) -> Option<&'static str> {
        if self.added_to.is_some() {
            Some("add")
        } else {
            self.is_said.then_some("own")
        }
    }

    /// The same once it came to nothing: what it was for, until it would have ended, and nothing that a provider could
    /// answer.
    fn for_another_try(self) -> Self {
        Self {
            provider: String::new(),
            state: String::new(),
            nonce: String::new(),
            verifier: String::new(),
            ..self
        }
    }
}

/// Why a sign-in came to nothing, for the page that says it.
struct SentBack {
    error: Error,
    /// The address of the account it was with, where the provider said one.
    who: Box<str>,
    /// What it was for, where it can be tried again.
    again: Option<Box<Pending>>,
    /// What it was, where it cannot: [`Pending::is_of_one`].
    was: Option<&'static str>,
    /// Whether the browser's own sign-in goes on: this was the answer to another one.
    goes_on: bool,
}

impl From<Error> for SentBack {
    fn from(error: Error) -> Self {
        Self {
            error,
            who: Box::default(),
            again: None,
            was: None,
            goes_on: false,
        }
    }
}

/// How many pages that stopped the log says in a minute, and how many of one account.
const FAULTS_A_MINUTE: usize = 30;
const FAULTS_OF_ONE_A_MINUTE: usize = 3;

/// The kinds of error that a browser has. A page says one of these, or the log says none.
const KINDS: [&str; 16] = [
    "Error",
    "TypeError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "URIError",
    "EvalError",
    "AggregateError",
    "InternalError",
    "AbortError",
    "DataCloneError",
    "InvalidStateError",
    "NotAllowedError",
    "NotFoundError",
    "QuotaExceededError",
    "SecurityError",
];

/// The letters and digits of a reference: none that is read as another.
const REFERENCE: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A reference made by chance, for a line of the log and for whoever met what that says. Without randomness the log
/// still says what it was.
fn reference() -> Option<String> {
    let mut bytes = [0_u8; 8];
    SystemRandom::new().fill(&mut bytes).ok()?;
    let letters: String = bytes
        .iter()
        .map(|byte| char::from(REFERENCE[usize::from(byte % 32)]))
        .collect();
    Some(format!("{}-{}", &letters[..4], &letters[4..]))
}

/// Gives a fault of the server's own a reference, and writes it in the log with what went wrong: whoever met it says it to
/// whoever runs the server. Neither has a word of the person's or of the board's. Every other refusal stays as it is.
fn referred(mut error: Error, asked: &str) -> Error {
    if error.code != Code::Internal {
        return error;
    }
    // Many pages can meet one fault, and each asks again: in a minute it has one line, and one reference.
    static LAST: std::sync::Mutex<Vec<(String, String, Timestamp)>> = std::sync::Mutex::new(Vec::new());
    let what = format!("{asked}: {}", error.message);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = now();
    last.retain(|(_, _, at)| (0..60).contains(&at.seconds_until(now)));
    if let Some((_, reference, _)) = last.iter().find(|(had, _, _)| *had == what) {
        error.details.extend([("reference", reference.clone())]);
        return error;
    }
    let made = reference();
    last.extend(made.clone().map(|reference| (what, reference, now)));
    note(&format!(
        "the board's app failed at {asked}, reference {}: {}",
        made.as_deref().unwrap_or("none"),
        error.message
    ));
    error
        .details
        .extend(made.map(|reference| ("reference", reference)));
    error
}

/// Where the app stopped in a browser, as its page says it: the kind of the error and its place in the script, and never
/// its words, which can have somebody's text in them. What is no such thing is left out.
fn stopped_at(kind: &str, place: &str, build: &str) -> String {
    let is_kind = KINDS.contains(&kind);
    let is_place = place.len() <= 20
        && place.split_once(':').is_some_and(|(line, column)| {
            [line, column]
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        });
    let is_build = build
        .strip_prefix("app-")
        .or_else(|| build.strip_prefix("door-"))
        .is_some_and(|hash| hash.len() == 8 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let or = |is: bool, text: &str, other: &str| if is { text.to_owned() } else { other.to_owned() };
    format!(
        "{} at {} of {}",
        or(is_kind, kind, "an error"),
        or(is_place, place, "no place"),
        or(is_build, build, "no build")
    )
}

/// Text that nobody can guess.
fn unguessable() -> Result<String, Error> {
    let mut bytes = [0_u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::unavailable("the server has no randomness to give"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Nothing is left of a sign-in that is to be tried once more.
fn waited_too_long() -> Error {
    Error::conflict(
        "This page has waited too long. Begin again, by the link when you came by one.",
        "begin_again",
    )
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

fn head<Body>(response: &mut Response<Body>, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, value);
    }
}

/// One page or file of the app's.
fn file(status: u16, kind: &str, body: impl Into<Bytes>) -> Response<Full<Bytes>> {
    let mut file = response(status, body);
    head(&mut file, CONTENT_TYPE, kind);
    file
}

/// What a person reads who opens a server on which nobody can sign in (work item 722). It stands by itself, because such
/// a server has none of the app's files.
const NOT_SET_UP: &str = include_str!("not_set_up.html");

/// The answer to a browser that asks such a server for a page. A program goes on getting the refusal it knows.
#[must_use]
pub fn not_set_up<Body>(request: &Request<Body>) -> Option<Response<Full<Bytes>>> {
    if !asks_for_a_page(request) || request.uri().path().starts_with("/v1/") {
        return None;
    }
    let mut answer = file(404, HTML, NOT_SET_UP);
    head(&mut answer, REFERRER_POLICY, "same-origin");
    head(&mut answer, CACHE_CONTROL, "no-store");
    head(
        &mut answer,
        CONTENT_SECURITY_POLICY,
        "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
    );
    head(&mut answer, X_CONTENT_TYPE_OPTIONS, "nosniff");
    Some(answer)
}

/// Whether a browser asks for a page: a request that names one as what it takes.
fn asks_for_a_page<Body>(request: &Request<Body>) -> bool {
    let accept = request
        .headers()
        .get(ACCEPT)
        .and_then(|accept| accept.to_str().ok());
    matches!(*request.method(), Method::GET | Method::HEAD)
        && accept.is_some_and(|accept| accept.contains("text/html"))
}

/// Sends the browser on.
fn sent_to(address: &str) -> Response<Full<Bytes>> {
    let mut sent = file(303, HTML, String::new());
    head(&mut sent, LOCATION, address);
    sent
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

    /// The tool that it is about. Trello is not named, because it was the only one.
    fn tool(&self) -> Result<Tool, Error> {
        match self.text("tool")? {
            None => Ok(AT_TRELLO),
            Some(key) => {
                tool::named(&key).ok_or_else(|| Error::refused_value("tool", "one that boards come from"))
            }
        }
    }

    /// Ids, where there are any.
    fn many(&self, name: &str) -> Result<Option<Vec<String>>, Error> {
        let has = self.0.present(name);
        has.then(|| self.0.required_shape(name, "a list of ids"))
            .transpose()
    }

    /// What was said of the lists and the people of a look.
    fn answers(&self) -> Result<Answers, Error> {
        match self.0.present("answers") {
            true => self
                .0
                .required_shape("answers", "what was said of the lists and the people"),
            false => Ok(Answers::default()),
        }
    }

    /// What the server keeps of the link whose secret the request has.
    fn link(&self) -> Result<Option<String>, Error> {
        Ok(self.text("link")?.map(|secret| sha256_hex(&secret)))
    }
}

/// For a page that was left open until what was read for it was let go.
fn read_again() -> Error {
    Error::conflict(
        "Brigade does not have what it read of that board any more. Look at it again.",
        "read_again",
    )
}

/// A team whose owner brings a board from Trello, as the engine knows it now.
struct WayIn<'a> {
    trello: &'a Arc<Trello>,
    team_ref: String,
    team_name: String,
    is_alone: bool,
    /// Whether files are on for the team.
    has_files: bool,
    /// The boards that it follows, and where it is a whole workspace, that one and since when the account is in it.
    boards: BTreeSet<String>,
    whole: Option<(String, String)>,
}

impl WayIn<'_> {
    fn asking(&self) -> Asking<'_> {
        Asking {
            team_ref: &self.team_ref,
            team_name: &self.team_name,
            is_alone: self.is_alone,
            follows: Some(Follows {
                boards: &self.boards,
                whole: { self.whole.as_ref() }.map(|(of, added)| (of.as_str(), added.as_str())),
            }),
        }
    }
}

impl App {
    /// The app as the operator set it up.
    ///
    /// # Errors
    /// A sentence, when the system gives no randomness.
    pub fn new(config: Config, store: Option<Arc<Store>>) -> Result<Self, String> {
        let mut key = [0_u8; KEY_BYTES];
        SystemRandom::new()
            .fill(&mut key)
            .map_err(|_| "the system gives no randomness".to_owned())?;
        let files = Files::new();
        Ok(Self {
            address: config.address,
            providers: config.providers,
            outbound: Outbound::new(),
            sealer: Sealer::new(&key).map_err(|error| error.to_string())?,
            places: Semaphore::new(PLACES),
            refusals: Refusals::default(),
            faults: std::sync::Mutex::default(),
            folds: Arc::new(Folds::new(&files.build)),
            arrivals: Arc::default(),
            follower: Arc::default(),
            follows_jira: Arc::default(),
            disk: OnceLock::new(),
            jiras_disk: OnceLock::new(),
            rights: Arc::default(),
            files,
            trello: config.trello.map(|setting| Arc::new(Trello::new(setting))),
            jira: config.jira.map(|setting| Arc::new(Jira::new(setting))),
            store,
        })
    }

    /// Whether one more page that stopped is written in the log: a person could fill it otherwise.
    fn may_say_a_fault(&self, account: &str, now: Timestamp) -> bool {
        let mut said = self
            .faults
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        said.retain(|(_, at)| (0..60).contains(&at.seconds_until(now)));
        let of_one = said.iter().filter(|(whose, _)| whose == account).count();
        let may = said.len() < FAULTS_A_MINUTE && of_one < FAULTS_OF_ONE_A_MINUTE;
        if may {
            said.push((account.to_owned(), now));
        }
        may
    }

    /// Whether a request is the app's: one for its own addresses, and a browser's for a page at an address that is nobody's.
    /// The contract's paths are never the app's, and neither is a request that does not ask for a page by name, as no
    /// adapter does.
    #[must_use]
    pub fn takes<Body>(request: &Request<Body>) -> bool {
        let path = request.uri().path();
        path == "/app" || path.starts_with("/app/") || (!path.starts_with("/v1/") && asks_for_a_page(request))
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

    /// Says once a day what the operator is to be told, and lets go of the boards that nobody asked for lately, until
    /// the server stops.
    pub async fn watch(&self, mut stopping: watch::Receiver<bool>) {
        let (mut told, mut let_go) = (
            tokio::time::interval(LOOKED_AT_EVERY),
            tokio::time::interval(LET_GO_EVERY),
        );
        loop {
            tokio::select! {
                _ = told.tick() => {
                    for line in self.warnings(now()) {
                        note(&line);
                    }
                }
                _ = let_go.tick() => self.folds.let_go(Instant::now()),
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
        }
    }

    /// Does what teams' boards of other tools wait for, and keeps those that are here in step, until the server stops. `data` is the
    /// server's directory.
    pub async fn bring(self: Arc<Self>, engine: Client, data: PathBuf, stopping: watch::Receiver<bool>) {
        let (arrivals, folds) = (Arc::clone(&self.arrivals), Arc::clone(&self.folds));
        // What it knew while it had an account there is needed for a board that is let go of without one.
        let disk = { Some(()).filter(|()| self.trello.is_some() || Disk::is_there(&data)) }.and_then(|()| {
            let key = engine::key_for(&data, "prints of cards")?;
            let disk = Arc::new(Disk::open(&data, key).map_err(|why| note(&why)).ok()?);
            arrivals.knows(&disk);
            Some(Arc::clone(self.disk.get_or_init(|| disk)))
        });
        let follows = self.trello.as_ref().zip(disk).map(|(trello, disk)| {
            let with = With {
                folds: Arc::clone(&folds),
                engine: engine.clone(),
                trello: Arc::clone(trello),
                arrivals: Arc::clone(&arrivals),
                disk,
                store: self.store.clone(),
            };
            Arc::clone(&self.follower).run(with, stopping.clone())
        });
        let follows = async {
            if let Some(follows) = follows {
                follows.await;
            }
        };
        let spaces = self.jira.as_ref().and_then(|jira| {
            let key = engine::key_for(&data, "prints of cards")?;
            let disk = Arc::new(Disk::of::<Jira>(&data, key).map_err(|why| note(&why)).ok()?);
            arrivals.knows(&disk);
            let disk = Arc::clone(self.jiras_disk.get_or_init(|| disk));
            let with = With {
                folds: Arc::clone(&folds),
                engine: engine.clone(),
                trello: Arc::clone(jira),
                arrivals: Arc::clone(&arrivals),
                disk,
                store: self.store.clone(),
            };
            Some(Arc::clone(&self.follows_jira).run(with, stopping.clone()))
        });
        let spaces = async {
            if let Some(spaces) = spaces {
                spaces.await;
            }
        };
        let with = right::With {
            folds: Arc::clone(&folds),
            engine: engine.clone(),
            arrivals: Arc::clone(&arrivals),
        };
        let rights = Arc::clone(&self.rights).run(with, stopping.clone());
        tokio::join!(
            arrivals.run(folds, engine, self, stopping),
            follows,
            spaces,
            rights
        );
    }

    /// Answers Trello, which calls when something changed on a board, and once before it takes the address.
    async fn heard(&self, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let said = |status| file(status, "text/plain; charset=utf-8", Bytes::new());
        let Some(trello) = self.trello.as_ref().filter(|trello| trello.is_called()) else {
            return said(404);
        };
        match *request.method() {
            Method::HEAD | Method::GET => said(200),
            Method::POST => {
                let Some(signature) = request.headers().get("x-trello-webhook").cloned() else {
                    return said(401);
                };
                let Ok(body) = body_of(request, hooks::MOST_BYTES).await else {
                    return said(400);
                };
                match trello.heard(&body, signature.to_str().unwrap_or_default()) {
                    Some(heard) => {
                        self.follower.heard(&heard.board, heard.card.as_deref());
                        said(200)
                    }
                    None => said(401),
                }
            }
            _ => said(405),
        }
    }

    fn provider(&self, name: &str) -> Option<&Provider> {
        self.providers.iter().find(|of| of.kind.name() == name)
    }

    /// The page for an address that has none.
    fn not_there(&self, status: u16, why: &str) -> Response<Full<Bytes>> {
        file(status, HTML, self.files.door(&json!({"is": "not_there"}), why))
    }

    /// The page that says why nobody was signed in, and offers one more try.
    fn sent_back(&self, provider: &str, sent: &SentBack) -> Response<Full<Bytes>> {
        let reason = sent.error.details.get("reason").map(String::as_str);
        let error = words::said(referred(sent.error.clone(), "a sign-in"));
        let mut of = json!({
            "is": reason.unwrap_or(error.code.as_str()),
            "why": error.message,
            "waits": sent.again.as_ref().is_some_and(|again| again.link.is_some()),
        });
        if let Some(provider) = self.provider(provider) {
            of["title"] = json!(provider.kind.title());
        }
        if let Some(team) = error.details.get("team_name") {
            of["team"] = json!(team);
        }
        if let Some(reference) = error.details.get("reference") {
            of["reference"] = json!(reference);
        }
        if let Some(was) = sent.was {
            of["was"] = json!(was);
        }
        if !sent.who.is_empty() {
            of["who"] = json!(sent.who);
        }
        file(
            error.code.http_status(),
            HTML,
            self.files.door(&of, &error.message),
        )
    }

    /// What the browser's cookie says of its sign-in.
    fn pending(&self, headers: &HeaderMap) -> Option<Pending> {
        let sealed = URL_SAFE_NO_PAD.decode(cookie(headers, PENDING_COOKIE)?).ok()?;
        serde_json::from_slice(&self.sealer.open(&sealed).ok()?).ok()
    }

    /// The same for a sign-in that is to be tried once more. Whoever asks for that when nothing is left of it is told so:
    /// they would sign in without the invitation that they came by.
    fn tried(&self, asked: &Asked, headers: &HeaderMap) -> Result<Option<Pending>, Error> {
        if !asked.says("again")? {
            return Ok(None);
        }
        self.pending(headers)
            .filter(|pending| pending.ends_at > now() && pending.is_of_one().is_none())
            .map(Some)
            .ok_or_else(waited_too_long)
    }

    fn sealed(&self, pending: &Pending) -> Result<String, Error> {
        serde_json::to_vec(pending)
            .ok()
            .and_then(|pending| self.sealer.seal(&pending).ok())
            .map(|sealed| URL_SAFE_NO_PAD.encode(sealed))
            .ok_or_else(|| Error::unavailable("the server could not begin a sign-in"))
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
    pub async fn answer(
        &self,
        engine: &Client,
        stopping: &watch::Receiver<bool>,
        request: Request<Incoming>,
    ) -> Response<Answered> {
        let path = request.uri().path().to_owned();
        if let Some(address) = path.strip_prefix("/app/file/")
            && matches!(*request.method(), Method::GET | Method::HEAD)
        {
            let query = request.uri().query().unwrap_or_default();
            return self.give(engine, address, query, request.headers()).await;
        }
        let mut for_good = false;
        let mut answer = if let Some(name) = path.strip_prefix("/app/api/") {
            self.asked(engine, stopping, name, request).await
        } else if path == hooks::PATH {
            self.heard(request).await
        } else if !matches!(*request.method(), Method::GET | Method::HEAD) {
            self.not_there(405, "This address is a page.")
        } else if let Some(provider) = path.strip_prefix("/app/signed-in/") {
            let query = request.uri().query().unwrap_or_default().to_owned();
            self.signed_in(engine, provider, &query, request.headers()).await
        } else {
            let name = path.strip_prefix("/app/");
            match (name, name.and_then(|name| self.files.get(name))) {
                (None, _) if matches!(path.as_str(), "/" | "/app") => sent_to("/app/"),
                (None, _) | (_, None) => self.not_there(404, "There is no such page."),
                (_, Some(found)) => {
                    for_good = found.for_good;
                    let mut answer = if takes_gzip(request.headers()) {
                        let mut answer = file(200, found.kind, found.packed.clone());
                        head(&mut answer, CONTENT_ENCODING, "gzip");
                        answer
                    } else {
                        file(200, found.kind, found.bytes.clone())
                    };
                    head(&mut answer, VARY, "Accept-Encoding");
                    answer.headers_mut().remove(CONNECTION);
                    answer
                }
            }
        };
        // `same-origin` and not `no-referrer`, with which some browsers send no Origin that says anything.
        head(&mut answer, REFERRER_POLICY, "same-origin");
        // `no-store` also keeps a page from coming back as it was: WebKit would show whoever goes back in the
        // history the words of the person who signed out.
        let kept = if for_good {
            "public, max-age=31536000, immutable"
        } else {
            "no-store"
        };
        head(&mut answer, CACHE_CONTROL, kept);
        head(&mut answer, CONTENT_SECURITY_POLICY, POLICY);
        head(&mut answer, X_CONTENT_TYPE_OPTIONS, "nosniff");
        if self.address.starts_with("https://") {
            head(&mut answer, STRICT_TRANSPORT_SECURITY, "max-age=31536000");
        }
        answer.map(Either::Left)
    }

    /// Answers one request of the app's own.
    async fn asked(
        &self,
        engine: &Client,
        stopping: &watch::Receiver<bool>,
        name: &str,
        request: Request<Incoming>,
    ) -> Response<Full<Bytes>> {
        let headers = request.headers().clone();
        let refused = |error| enveloped(Err(error), false);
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
                | "people"
                | "star"
                | "picture"
                | "trials"
                | "trial"
                | "from-trello"
                | "from-jira"
                | "put-away"
                | "note-away"
                | "owner"
                | "owners-seen"
                | "name-person"
                | "describe-person"
                | "join-persons"
                | "part-installation"
                | "confirm-list"
                | "fault"
        ) || of_a_board(name);
        if !known {
            return refused(Error::no_such_endpoint());
        }
        if request.method() != Method::POST {
            return refused(Error::not_a_post());
        }
        // Another site's page can have a browser send a request here, with its cookie. It cannot say that it is this
        // site's, and it cannot add a header without asking first, which nothing here grants.
        if headers.get(ORIGIN).and_then(|origin| origin.to_str().ok()) != Some(self.address.as_str()) {
            return enveloped(
                Err(Error::invalid_value(
                    "origin",
                    &format!("the server's own address, {}", self.address),
                )),
                false,
            );
        }
        if headers.get(APP_HEADER).is_none_or(|value| value != "1") {
            return refused(Error::refused_value("the header Brigade-App", "1"));
        }
        if let Err(error) = self.is_of_its_account(engine, name, &headers).await {
            return refused(error);
        }
        let most = if matches!(name, "act" | "file") {
            MAX_ACT_BYTES
        } else {
            MAX_BODY_BYTES
        };
        let asked = match body_of(request, most).await {
            Ok(body) => Document::parse(&body).map(Asked),
            Err(error) => Err(error),
        };
        let read = asked.is_ok();
        let mut kept = None;
        let answered = match asked {
            Ok(asked) if of_a_board(name) => self.of_board(engine, stopping, name, &asked, &headers).await,
            Ok(asked) => {
                let mut carried = self.carried(engine, name, &asked, &headers, &mut kept).await;
                if matches!(name, "trials" | "trial")
                    && let Ok(switches) = &mut carried
                {
                    self.with_went(engine, browser(&headers), switches).await;
                }
                carried.map(|mut result| {
                    if self.trello.is_none() {
                        leave_out(&mut result, &TRELLO);
                    }
                    if self.jira.is_none() {
                        leave_out(&mut result, &JIRA);
                    }
                    match &self.store {
                        Some(store) if name == "me" => result["file_bytes"] = store.most.file.into(),
                        Some(_) => {}
                        None => leave_out(&mut result, &FILES),
                    }
                    result.to_string()
                })
            }
            Err(error) => Err(error),
        };
        // The name is one of the app's own, as was asked above.
        let answered = answered.map_err(|error| referred(error, name));
        let signed_out = name == "sign-out" && answered.is_ok();
        let mut answer = enveloped(answered, of_a_board(name) && takes_gzip(&headers));
        if read && may_be_repeated(name) {
            answer.headers_mut().remove(CONNECTION);
        }
        if let Some(pending) = kept {
            keep(&mut answer, PENDING_COOKIE, &pending, PENDING_SECONDS);
        }
        if signed_out {
            keep(&mut answer, BROWSER_COOKIE, "", 0);
        }
        answer
    }

    /// Whether the browser is still signed in with the account that the page is of. A cookie is the whole browser's: when
    /// somebody else signs in in another tab, what the first one wrote would go to the board as theirs, and an account that
    /// the first one adds would be the second one's. `me` is how a page learns its account.
    async fn is_of_its_account(&self, engine: &Client, name: &str, headers: &HeaderMap) -> Result<(), Error> {
        let Some(account) = headers.get(ACCOUNT_HEADER) else {
            return Ok(());
        };
        if matches!(name, "me" | "providers" | "link" | "refuse-link") {
            return Ok(());
        }
        let me = engine
            .app(AppAsk::Act {
                browser: browser(headers),
                act: Act::Me,
            })
            .await?;
        if me["account"]["id"].as_str().map(str::as_bytes) == Some(account.as_bytes()) {
            Ok(())
        } else {
            Err(Error {
                message: "Another account is signed in in this browser now.".to_owned(),
                ..Error::unknown_credential()
            })
        }
    }

    /// What the engine knows of a team that has a tool on, for its owner alone.
    async fn way_in(
        &self,
        engine: &Client,
        tool: &'static Trial,
        team_ref: &str,
        headers: &HeaderMap,
    ) -> Result<Value, Error> {
        let asks = AppAsk::Act {
            browser: browser(headers),
            act: Act::WayIn(tool, team_ref.to_owned()),
        };
        engine.app(asks).await
    }

    /// Trello, for the owner of a team that has it on: with the team's name, and whether every board that
    /// somebody added the server's account to is offered to it.
    async fn trello_of(
        &self,
        engine: &Client,
        team_ref: &str,
        headers: &HeaderMap,
    ) -> Result<WayIn<'_>, Error> {
        let trello = self.trello.as_ref().ok_or_else(Error::not_on)?;
        let of = self.way_in(engine, &TRELLO, team_ref, headers).await?;
        let team_name = of["team_name"].as_str().unwrap_or_default().to_owned();
        Ok(WayIn {
            trello,
            team_ref: team_ref.to_owned(),
            team_name,
            is_alone: of["is_only"] == true,
            has_files: of["has_files"] == true,
            boards: { of["boards"].as_array().into_iter() }
                .flatten()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect(),
            whole: of["whole"]["workspace"].as_str().map(|workspace| {
                let added = of["whole"]["added"].as_str().unwrap_or_default();
                (workspace.to_owned(), added.to_owned())
            }),
        })
    }

    /// Whether what is changed here can go to a space of Jira by now, which an open window asks again and again; or has it go there, with the
    /// statuses that an owner named for work that ends here.
    async fn changes_go_to_jira(
        &self,
        engine: &Client,
        name: &str,
        (team_ref, tool): (String, Tool),
        asked: &Asked,
        headers: &HeaderMap,
    ) -> Result<String, Error> {
        let jira = self.jira.as_ref().filter(|_| tool == AT_JIRA);

        let jira = jira.ok_or_else(Error::not_on)?;
        self.way_in(engine, &JIRA, &team_ref, headers).await?;
        let space = asked.must("board")?;
        // Nobody finds out what the account may do in a space that is not here.
        let all = engine.here().await?;
        let mut all = all.into_iter();
        let Some(work) =
            all.find(|work| work.team_ref == team_ref && work.tool == tool && work.board == space)
        else {
            return Err(Error::conflict(
                "This team does not follow that space any more. Bring it again.",
                "not_followed",
            ));
        };
        let trouble = |trouble: Trouble| Error::unavailable(&trouble.message(AT_JIRA));
        if name == "may-write" {
            return Ok(jira.may_write(&space).await.map_err(trouble)?.to_string());
        }
        if name == "new-work-there" {
            return Ok(jira.new_work(&space).await.map_err(trouble)?.to_string());
        }
        let browser = browser(headers);
        if name == "new-work" {
            let new_as = asked.0.named_text("new_as")?;
            // Whoever chooses a type alone says nothing of whether new work goes there: another owner can have stopped that meanwhile.
            let is_on = match new_as.is_some() && !asked.0.present("is_on") {
                true => None,
                false => Some(asked.0.required_shape("is_on", "true or false")?),
            };

            if let Some(new_as) = &new_as {
                let all = jira.new_work(&space).await.map_err(trouble)?;
                let mut types = all["types"].as_array().into_iter().flatten();
                // One that wants more than we have is none that anything from here can become.
                if !types.any(|one| one["id"] == **new_as && one["wants"] == json!([])) {
                    return Err(Error::refused_value(
                        "new_as",
                        "a type of work in this space that wants no more than a title and a description",
                    ));
                }
            }
            let of = ConnectionAsk::NewWork(browser, team_ref, tool.key, space, (is_on, new_as));
            let stands = engine.connection(of).await?;
            self.look();
            return Ok(stands.to_string());
        }
        let ends = EndsGoTo {
            done: asked.must("done_to")?,
            dropped: asked.0.named_text("dropped_to")?,
            // Where Jira does not say, as of an account that may make nothing there, the owner chooses later.
            new_as: jira.proposes(&space).await.unwrap_or_default(),
        };
        let its = self.stand(&team_ref).remove(&space).unwrap_or_default();
        // Both go together, and an owner who has to name both again does one after the other: the other one is as it was then, also when it is
        // gone there. Where nobody knows either any more, the one for dropped work is empty until it is named.
        let had = work.followed.space.filter(|_| work.followed.writes.is_some());
        let had = had.map(|had| match had.done_to {
            None => [None, Some(String::new())],
            done => [done, had.dropped_to],
        });
        let is_had = |id: &String| had.iter().flatten().flatten().any(|had| had == id);
        let is_there =
            |id: &String| its.ends.iter().any(|end| end.id == *id || end.also.contains(id)) || is_had(id);
        if !([&ends.done].into_iter().chain(&ends.dropped)).all(is_there) {
            return Err(Error::refused_value(
                "done_to",
                "a status that ends work in this space",
            ));
        }
        if let Some(bar) = There::bars(jira.as_ref(), &space).await.map_err(trouble)? {
            return Err(bar.error(AT_JIRA));
        }
        let of = ConnectionAsk::WriteBackTo(browser, team_ref, tool.key, space, ends);
        let stands = engine.connection(of).await?;
        self.look();
        Ok(stands.to_string())
    }

    /// How a space of Jira would look on the team's board. What ends work there is `dropped` where its owner says so, and until they do as the
    /// names say.
    async fn look_at_a_space(
        &self,
        engine: &Client,
        team_ref: String,
        asked: &Asked,
        headers: &HeaderMap,
    ) -> Result<String, Error> {
        let jira = self.jira.as_ref().ok_or_else(Error::not_on)?;
        let mut of = self.way_in(engine, &JIRA, &team_ref, headers).await?;
        let answers = asked.answers()?;
        let ids = match asked.many("readings")? {
            Some(ids) => ids,
            None => {
                let dropped = match asked.0.present("dropped") {
                    true => Some(
                        asked
                            .0
                            .required_shape("dropped", "a list of the ids of statuses")?,
                    ),
                    false => None,
                };
                let settled = Settled {
                    dropped,
                    copied: self.folds.copied(engine, &team_ref, AT_JIRA).await?,
                    ..Settled::default()
                };
                let spaces = asked.many("boards")?.unwrap_or_default();
                let [space] = &spaces[..] else {
                    return Err(Error::refused_value("boards", "one space"));
                };
                match jira.look(&team_ref, space, settled, READING_WAITS).await? {
                    Looked::Read(reading) => {
                        // As for a board of Trello.
                        of = self.way_in(engine, &JIRA, &team_ref, headers).await?;
                        vec![reading.id.clone()]
                    }
                    Looked::Still(cards) => return Ok(json!({"still_reading": {"cards": cards}}).to_string()),
                }
            }
        };
        let together = jira.together(&team_ref, &ids).ok_or_else(read_again)?;
        let there = { together.readings.iter() }.find_map(|reading| jira.there(&team_ref, reading));
        let its = (
            together,
            self.files_there(of["has_files"] == true, &team_ref).await?,
        );
        self.folds
            .look(engine, browser(headers), &team_ref, its, answers, (&JIRA, there))
            .await
    }

    /// Whether files can come to a team. On a server that keeps none nothing is said of them but that they stay there.
    async fn files_there(&self, has_files: bool, team_ref: &str) -> Result<FilesThere, Error> {
        let Some(store) = self.store.clone() else {
            return Ok(FilesThere::None);
        };
        if !has_files {
            return Ok(FilesThere::Off);
        }
        let team_ref = team_ref.to_owned();
        let room = move || Ok((store.room(&team_ref)?, store.most_of_a_file()));
        let room = tokio::task::spawn_blocking(room).await;
        let (room, most) = room.map_err(|_| Error::internal("the files of a team"))??;
        Ok(FilesThere::Come { room, most })
    }

    /// Has those issues of a space that is here come that did not with it, because their copies here were not clear: those that are by now, and
    /// those of which its owner says that the copy is theirs.
    async fn follow_copies(
        &self,
        engine: &Client,
        team_ref: String,
        asked: &Asked,
        headers: &HeaderMap,
    ) -> Result<String, Error> {
        let jira = self.jira.as_ref().ok_or_else(Error::not_on)?;
        let board = asked.must("board")?;
        let same: Same = asked.0.required_shape(
            "same",
            "the titles of copies here by the ids of their work items there",
        )?;
        self.way_in(engine, &JIRA, &team_ref, headers).await?;
        let mut all = engine.here().await?.into_iter();
        let is_it = |work: &AtWork| work.tool == AT_JIRA && work.team_ref == team_ref && work.board == board;
        let work = all.find(is_it).ok_or_else(|| {
            Error::conflict(
                "This team does not follow that space any more. Bring it again.",
                "not_followed",
            )
        })?;
        if !work.is_on || work.followed.paused.is_some() {
            return Err(Error::conflict(
                "That space is paused. Its copies can follow Jira once it goes on.",
                "not_read",
            ));
        }
        let busy = || Error::unavailable("Brigade is still at work on that space. Try again in a moment.");
        let stands = self.stand(&team_ref).remove(&board);
        let stands = stands.filter(|stands| stands.read.is_some()).ok_or_else(busy)?;
        let waited: BTreeSet<String> = stands.copies.iter().map(|issue| issue.id.clone()).collect();
        if waited.is_empty() {
            return Ok(json!({"follow": 0}).to_string());
        }
        let copied = self.folds.copied(engine, &team_ref, AT_JIRA).await?;
        let reading = match jira.look_on(&work, copied, READING_WAITS).await? {
            Looked::Read(reading) => reading,
            Looked::Still(cards) => return Ok(json!({"still_reading": {"cards": cards}}).to_string()),
        };
        // It can have taken a while: whether they may is asked once more.
        self.way_in(engine, &JIRA, &team_ref, headers).await?;
        let its = (reading, waited, same);
        match self.arrivals.again(&self.folds, engine, &work, its).await {
            Ok(Some(follow)) => Ok(json!({"follow": follow}).to_string()),
            Ok(None) => Err(busy()),
            Err(Stopped::NotFollowed) => Err(Error::not_on()),
            Err(Stopped::Held(Held::By(trouble))) => Err(trouble.error(AT_JIRA)),
            Err(Stopped::Held(_)) => Err(busy()),
        }
    }

    /// Says at the owner's switches of each board that what is changed here goes to, how many files hang there that were put there from here:
    /// whoever ends it while the tool is off reads that they stay. Where the team's board cannot be read, nothing is said of them.
    async fn with_went(&self, engine: &Client, browser: Option<String>, switches: &mut Value) {
        let Some(team_ref) = switches["team_ref"].as_str().map(str::to_owned) else {
            return;
        };
        let all = switches["trials"].as_array_mut().into_iter().flatten();
        let mut boards: Vec<&mut Value> = { all.filter_map(|one| one.get_mut("sends_to")?.as_array_mut()) }
            .flatten()
            .collect();
        if boards.is_empty() {
            return;
        }
        let question = Question::Went(self.stand(&team_ref));
        let said = self.folds.answer(engine, browser, &team_ref, question).await;
        let went: BTreeMap<String, usize> = { said.ok() }
            .and_then(|said| serde_json::from_str(&said).ok())
            .unwrap_or_default();
        for board in &mut boards {
            if let Some(went) = board["id"].as_str().and_then(|id| went.get(id)) {
                board["went"] = json!(went);
            }
        }
    }

    /// Answers a request about what a team's board says.
    async fn of_board(
        &self,
        engine: &Client,
        stopping: &watch::Receiver<bool>,
        name: &str,
        asked: &Asked,
        headers: &HeaderMap,
    ) -> Result<String, Error> {
        let (team_ref, browser) = (asked.must("team_ref")?, browser(headers));
        if name == "act" {
            let act_id = asked.must("act_id")?.to_ascii_lowercase();
            if !is_uuid(&act_id) {
                return Err(Error::refused_value("act_id", "a UUID"));
            }
            let act: brigade_board::act::Act = asked.0.required_shape("act", "an act of the app")?;
            let over = follower::makes::word_over(&act);
            let does = (act, self.store.as_ref());
            let done = self
                .folds
                .act(engine, browser, (&team_ref, &act_id), does)
                .await?;
            if let Some((item, asked_at)) = over {
                // Only the one that asked for it knows it.
                for disk in [&self.disk, &self.jiras_disk]
                    .into_iter()
                    .filter_map(OnceLock::get)
                {
                    let of = (team_ref.clone(), item.clone(), asked_at.clone());
                    follower::makes::is_made_anew(Arc::clone(disk), of.0, of.1, of.2).await;
                }
                self.look();
            }
            return Ok(done);
        }
        if name == "file" {
            return Ok(self.take_piece(engine, asked, headers).await?.to_string());
        }
        // Trello's is the one that is not named.
        let tool = asked.tool()?;
        let is_jira = tool == AT_JIRA;
        // No file goes there.
        let is_to_go = || matches!(asked.text("says").ok().flatten().as_deref(), Some("both" | "go"));
        if is_jira && (name == "leave-there" || name == "files-come" && is_to_go()) {
            return Err(Error::not_on());
        }
        // That no more goes there is said in one way for every tool, and also while it is off.
        let is_yes = || asked.0.required_shape::<bool>("is_on", "true or false");
        if matches!(name, "may-write" | "new-work-there")
            || (is_jira && (name == "new-work" || name == "write-back" && is_yes()?))
        {
            return self
                .changes_go_to_jira(engine, name, (team_ref, tool), asked, headers)
                .await;
        }
        if name == "look" && is_jira {
            return self.look_at_a_space(engine, team_ref, asked, headers).await;
        }
        if name == "follow-copies" {
            return self.follow_copies(engine, team_ref, asked, headers).await;
        }
        if let "look" | "bring" = name {
            let mut answers = asked.answers()?;
            let readings = asked.many("readings")?;
            if name == "bring" {
                // Where the lists go as the page shows it. One that is older than this says only what was chosen.
                if asked.0.present("shown") {
                    let shown = asked
                        .0
                        .required_shape("shown", "where the lists go, as `look` said")?;
                    answers.shown = Some(shown);
                }
                let readings = readings.ok_or_else(|| Error::required("readings"))?;
                let (had, whole) = if is_jira {
                    let jira = self.jira.as_ref().ok_or_else(Error::not_on)?;
                    self.way_in(engine, &JIRA, &team_ref, headers).await?;
                    (jira.together(&team_ref, &readings), None)
                } else {
                    let way_in = self.trello_of(engine, &team_ref, headers).await?;
                    let (trello, of) = (way_in.trello, way_in.asking());
                    let together = trello.together(of, &readings).ok_or_else(read_again)?;
                    // Of a whole workspace its other boards are left there.
                    let whole = asked.text("workspace")?.map(|id| {
                        let is_of_it = together.source.boards.iter().all(|board| board.workspace == id);
                        let mut whole = trello.followed_whole(&id, of).filter(|_| is_of_it);
                        // Only what the owner had in front of them is left by them. One that is there since waits for their word.
                        let seen = asked.many("seen")?.ok_or_else(|| Error::required("seen"))?;
                        if let Some(whole) = &mut whole {
                            whole.boards.retain(|board| seen.contains(&board.id));
                        }
                        whole.ok_or_else(not_seen)
                    });
                    (Some(together), whole.transpose()?)
                };
                let together = had.ok_or_else(read_again)?;
                let readings = together.readings.clone();
                let brought = (together, answers, whole);
                let brings = self.folds.bring(engine, browser, &team_ref, brought);
                self.arrivals.bring(&readings, brings).await?;
                // The owner can have said of somebody that they are somebody else than on the boards that are here already.
                self.rights.look(&team_ref);
                let boards: Vec<&str> = readings.iter().map(|one| one.board.as_str()).collect();
                return Ok(json!({"boards": boards}).to_string());
            }
            let way_in = self.trello_of(engine, &team_ref, headers).await?;
            let (trello, of) = (way_in.trello, way_in.asking());
            let together = match readings {
                Some(ids) => trello.together(of, &ids).ok_or_else(read_again)?,
                None => {
                    let (boards, workspace) = match asked.text("workspace")? {
                        Some(id) => {
                            let whole = trello.to_bring(&id, of, READING_WAITS).await;
                            let (boards, workspace) = whole.ok_or_else(not_seen)?;
                            (boards, Some(workspace))
                        }
                        None => (asked.many("boards")?.unwrap_or_default(), None),
                    };
                    // More of them than a team can follow are named, and not read.
                    if boards.is_empty() || workspace.is_none() && boards.len() > 10 * MOST_BOARDS {
                        return Err(Error::refused_value(
                            "boards",
                            "at least one board, and at most 1,000",
                        ));
                    }
                    match trello.look(of, &boards, READING_WAITS).await? {
                        // It can have taken a while: whether they may see them is asked once more.
                        Looked::Read(read) => {
                            let now = self.trello_of(engine, &team_ref, headers).await?;
                            let ids: Vec<String> = read.readings.iter().map(|one| one.id.clone()).collect();
                            let seen = trello.together(now.asking(), &ids).ok_or_else(not_seen)?;
                            Together {
                                unread: read.unread,
                                workspace,
                                ..seen
                            }
                        }
                        Looked::Still(cards) => {
                            return Ok(json!({"still_reading": {"cards": cards}}).to_string());
                        }
                    }
                }
            };
            let files = self.files_there(way_in.has_files, &team_ref).await?;
            return self
                .folds
                .look(
                    engine,
                    browser,
                    &team_ref,
                    (together, files),
                    answers,
                    (&TRELLO, None),
                )
                .await;
        }
        if name == "bring-archived" {
            let board = asked.must("board")?;
            let cards = asked
                .0
                .required_shape::<usize>("cards", "how many archived cards come")?;
            let its = self.stand(&team_ref).remove(&board);
            let there = its.map(|its| its.archived).unwrap_or_default();
            let brings = self
                .folds
                .bring_past(engine, browser, &team_ref, (tool, board, cards), there);
            let brought = brings.await?;
            self.arrivals.look();
            return Ok(brought);
        }
        if name == "let-go" {
            let of = ConnectionAsk::LetGo(browser, team_ref, tool.key, asked.must("board")?);
            let let_go = engine.connection(of).await?;
            self.arrivals.look();
            return Ok(let_go.to_string());
        }
        if name == "leave-there" {
            let boards: BTreeSet<String> = asked.0.required_shape("boards", "a list of the ids of boards")?;
            let of = ConnectionAsk::Leave(browser, team_ref, tool.key, boards);
            return Ok(engine.connection(of).await?.to_string());
        }
        if name == "pause" {
            let is_paused = asked.0.required_shape::<bool>("is_paused", "true or false")?;
            let of = ConnectionAsk::Pause(browser, team_ref, tool.key, asked.must("board")?, is_paused);
            let paused = engine.connection(of).await?;
            self.look();
            // Its archived cards can have been on their way.
            self.arrivals.look();
            return Ok(paused.to_string());
        }
        if name == "write-back" {
            let is_on = asked.0.required_shape::<bool>("is_on", "true or false")?;
            let board = asked.must("board")?;
            let mut stands = None;
            if is_on {
                let way_in = self.trello_of(engine, &team_ref, headers).await?;
                let trouble = |trouble: Trouble| Error::unavailable(&trouble.message(Trello::TOOL));
                if let Some(bar) = way_in.trello.bars(&board).await.map_err(trouble)? {
                    return Err(bar.error(Trello::TOOL));
                }
                let all = engine.here().await?;
                let had = { all.iter() }.find(|work| work.team_ref == team_ref && work.board == board);
                if let Some(had) = had {
                    let now = way_in.trello.stands(&board, &had.followed.added).await;
                    stands = now.map_err(trouble)?;
                }
            }
            // Whether the owner was told that a file which is added here goes there as well.
            let with_files = is_on && asked.says("with_files")?;
            if with_files {
                self.notes_ahead(engine, &team_ref, headers).await?;
            }
            let of =
                ConnectionAsk::WriteBack(browser, team_ref, tool.key, board, (is_on, with_files), stands);
            let stands = engine.connection(of).await?;
            self.look();
            return Ok(stands.to_string());
        }
        if name == "new-work" {
            let is_on = asked.0.required_shape::<bool>("is_on", "true or false")?;
            let is = (Some(is_on), None);
            let of = ConnectionAsk::NewWork(browser, team_ref, tool.key, asked.must("board")?, is);
            let stands = engine.connection(of).await?;
            self.look();
            return Ok(stands.to_string());
        }
        // That an owner had it in front of them that they will come, or what an owner said of it.
        if name == "files-come" {
            let says = match asked.must("says")?.as_str() {
                "seen" => FilesSay::Seen,
                "yes" => FilesSay::Come(true),
                "no" => FilesSay::Come(false),
                "both" => FilesSay::Both,
                "go" => FilesSay::Go,
                _ => return Err(Error::refused_value("says", "seen, yes, no, both or go")),
            };
            if matches!(says, FilesSay::Both | FilesSay::Go) {
                self.notes_ahead(engine, &team_ref, headers).await?;
            }
            let of = ConnectionAsk::Files(browser, team_ref, tool.key, asked.must("board")?, says);
            let said = engine.connection(of).await?;
            self.look();
            return Ok(said.to_string());
        }
        // Who somebody there is here. Without a person it says how many work items go with them, and changes nothing.
        if name == "who-is" {
            let member = asked.must("member")?;
            let Some(person_id) = asked.0.named_text("person_id")? else {
                return self
                    .folds
                    .goes_with(engine, browser, &team_ref, (tool, member))
                    .await;
            };
            let of = ConnectionAsk::IsHere(browser, team_ref.clone(), tool.key, member, person_id);
            let is = engine.connection(of).await?;
            self.rights.look(&team_ref);
            return Ok(is.to_string());
        }
        if name == "take-back" {
            let board = asked.must("board")?;
            if tool == AT_JIRA {
                // Whoever closed the space can have meant it. So its owner shows it to be theirs anew, as when it was brought.
                let jira = self.jira.as_ref().ok_or_else(Error::not_on)?;
                self.way_in(engine, &JIRA, &team_ref, headers).await?;
                jira.is_shown(&team_ref, &board)?;
                let of = ConnectionAsk::TakeAgain(browser, team_ref, tool.key, board, Default::default());
                let taken = engine.connection(of).await?;
                self.look();
                return Ok(taken.to_string());
            }
            let way_in = self.trello_of(engine, &team_ref, headers).await?;
            let all = engine.here().await?;
            let followed = all
                .into_iter()
                .find(|work| work.team_ref == team_ref && work.board == board);
            let followed = followed.ok_or_else(|| {
                Error::conflict(
                    "This team does not follow that board any more. Bring it again.",
                    "not_followed",
                )
            })?;
            let had = (followed.workspace.as_str(), followed.followed.added.as_str());
            let added = way_in.trello.taken_back(way_in.asking(), &board, had).await?;
            let whole = way_in.trello.whole_since(had.0, &board, way_in.asking()).await;
            let whole = whole.map_err(|trouble| Error::unavailable(&trouble.message(Trello::TOOL)))?;
            let of = ConnectionAsk::TakeAgain(browser, team_ref, tool.key, board, (added, whole));
            let taken = engine.connection(of).await?;
            self.look();
            return Ok(taken.to_string());
        }
        let question = match name {
            "item" => Question::Item(asked.must("id")?),
            "project" => Question::Project(asked.must("id")?),
            "requirement" => Question::Requirement(asked.must("id")?),
            "release" => Question::Release(asked.must("id")?),
            "project-since" => Question::Changed(asked.must("id")?, asked.must("since")?),
            "search" => Question::Search(asked.0.named_text("query")?.unwrap_or_default()),
            "texts" => Question::Texts {
                r#in: asked.must("in")?,
                field: asked.must("field")?,
                before: asked.0.named_text("before")?,
            },
            "followed" => Question::Followed(
                self.arrivals.stand(&team_ref),
                self.stand(&team_ref),
                { self.trello.as_ref() }
                    .map(|trello| trello.there_now())
                    .unwrap_or_default(),
                { self.jira.as_ref() }
                    .map(|jira| jira.there_now())
                    .unwrap_or_default(),
            ),
            "written" => stretch(&asked.must("from")?, &asked.must("until")?)?,
            "changes" => {
                let after = asked.must("after")?;
                let heard = asked.0.named_text("sessions")?;
                let wait = asked.0.named_integer("wait_seconds", 0, 0, MOST_WAIT_SECONDS)?;
                let wait = Duration::from_secs(wait.unsigned_abs());
                let mut stopping = stopping.clone();
                let of = (team_ref.as_str(), after.as_str(), heard.as_deref());
                self.folds
                    .moved(engine, browser.as_ref(), of, wait, &mut stopping)
                    .await?;
                Question::Changes(after, heard)
            }
            _ => Question::Board,
        };
        let is_item = matches!(question, Question::Item(_));
        let said = self.folds.answer(engine, browser, &team_ref, question).await?;
        Ok(if is_item {
            self.with_away(&team_ref, said).await
        } else {
            said
        })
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
                let provider = |of: &Provider| {
                    let mut line = json!({"name": of.kind.name(), "title": of.kind.title()});
                    if of.is_for_work_only() {
                        line["work_only"] = json!(true);
                    }
                    line
                };
                let providers: Vec<Value> = self.providers.iter().map(provider).collect();
                return Ok(json!({"providers": providers}));
            }
            "link" | "refuse-link" => {
                let tried = self.tried(asked, headers)?;
                // A sign-in that came with no link leaves none for whoever comes to the page of one.
                let none = if tried.is_some() {
                    waited_too_long()
                } else {
                    Error::required("link")
                };
                let link = asked.link()?.or(tried.and_then(|tried| tried.link)).ok_or(none)?;
                let ask = if name == "link" {
                    AppAsk::Look(link)
                } else {
                    AppAsk::Refuse(link)
                };
                return engine.app(ask).await;
            }
            // A page that stopped: whoever is signed in gets a reference for it, so many a minute.
            "fault" => {
                let (browser, act) = (browser(headers), Act::Me);
                let me = engine.app(AppAsk::Act { browser, act }).await?;
                let account = me["account"]["id"].as_str().unwrap_or_default();
                let said = |name| asked.text(name).ok().flatten().unwrap_or_default();
                let at = stopped_at(&said("kind"), &said("place"), &said("app"));
                let made = self.may_say_a_fault(account, now()).then(reference).flatten();
                if let Some(reference) = &made {
                    note(&format!(
                        "the board's app stopped in a browser, reference {reference}: {at}"
                    ));
                }
                return Ok(made.map_or_else(|| json!({}), |reference| json!({"reference": reference})));
            }
            "sign-in" => {
                let (url, pending) = self.begun(engine, asked, headers).await?;
                *kept = Some(pending);
                return Ok(json!({"url": url}));
            }
            // A page that shows no team's picture asks for none.
            "me" => match asked.0.present("pictures") {
                true => Act::MeWith(Pictures {
                    had: asked
                        .0
                        .required_shape("pictures", "a list of the hashes of those the page has")?,
                    of: asked.text("team_ref")?,
                }),
                false => Act::Me,
            },
            "picture" => {
                let picture = if asked.says("gone")? {
                    None
                } else {
                    let encoded = asked.must("picture")?;
                    let bytes = STANDARD.decode(&encoded);
                    let bytes =
                        bytes.map_err(|_| Error::invalid_value("picture", "a picture's bytes in base64"))?;
                    Some(Picture::of(&bytes, &encoded)?)
                };
                Act::Picture(asked.must("team_ref")?, picture)
            }
            "from-trello" => {
                let team_ref = asked.must("team_ref")?;
                let way_in = self.trello_of(engine, &team_ref, headers).await?;
                let (is_another, had) = (asked.says("another")?, asked.text("had")?.unwrap_or_default());
                way_in.trello.look_for(way_in.asking(), is_another, &had).await?;
                // It can have taken a while: whether they may see it is asked once more.
                let way_in = self.trello_of(engine, &team_ref, headers).await?;
                return Ok(way_in.trello.said(way_in.asking()));
            }
            "from-jira" => {
                let team_ref = asked.must("team_ref")?;
                let jira = self.jira.as_ref().ok_or_else(Error::not_on)?;
                let of = self.way_in(engine, &JIRA, &team_ref, headers).await?;
                let (key, is_another) = (asked.text("key")?, asked.says("another")?);
                // One that is here and is brought back is known by its id.
                let back = asked.text("space")?;
                let team_name = of["team_name"].as_str().unwrap_or_default();
                let (here, most) = spaces_here(&of);
                let is_here = |key: &str| {
                    Jira::typed(key).is_some_and(|named| {
                        here.iter()
                            .any(|one| matches!(&named, Named::Key(key) if one.has_key(key)))
                    })
                };
                let named = match &back {
                    Some(id) => Some(id.parse().ok().map(Named::Space)),
                    None => key.as_deref().map(Jira::typed),
                };
                let is_full = here.len() >= most;
                // Nothing is asked of Jira for one that cannot come.
                if back.is_some() || !is_full && !key.as_deref().is_some_and(is_here) {
                    let how = (is_another, &here[..]);
                    jira.look_for(&team_ref, team_name, named, how).await?;
                }
                // As above.
                let of = self.way_in(engine, &JIRA, &team_ref, headers).await?;
                if back.is_some() {
                    return Ok(jira.said(&team_ref));
                }
                let (here, most) = spaces_here(&of);
                return Ok(jira.said_beside(&team_ref, key.as_deref(), (&here, most)));
            }
            "trials" => Act::Trials(asked.must("team_ref")?),
            "trial" => {
                let is = match asked.must("is")?.as_str() {
                    "off" => None,
                    "everybody" => Some(For::Everybody),
                    "some" => Some(For::People(
                        asked
                            .0
                            .required_shape("people", "a list of the ids of people of the team")?,
                    )),
                    _ => return Err(Error::invalid_value("is", "off, some, everybody")),
                };
                let of = (asked.must("team_ref")?, asked.must("name")?);
                // The boards that the owner was told of where the files go that are added here.
                let goes_to = match asked.0.has_value("goes_to") {
                    true => asked.0.required_shape("goes_to", "a list of the ids of boards")?,
                    false => BTreeSet::new(),
                };
                if !goes_to.is_empty() {
                    self.notes_ahead(engine, &of.0, headers).await?;
                }
                Act::Trial(of.0, of.1, is, goes_to)
            }
            "invite" => Act::Invite(asked.must("team_ref")?, Invitation::read(&asked.0)?),
            "withdraw" => Act::Withdraw(asked.must("team_ref")?, asked.must("invitation_id")?),
            "remove" => Act::Remove(asked.must("team_ref")?, asked.must("person_id")?),
            "people" => Act::People(asked.must("team_ref")?),
            "put-away" => Act::PutAway(asked.must("team_ref")?, asked.must("what")?),
            "note-away" => Act::NoteAway(asked.must("team_ref")?, asked.must("note")?, asked.says("back")?),
            "owner" => Act::Owner(asked.must("team_ref")?, owners::Asked::read(&asked.0)?),
            "owners-seen" => {
                let nth = asked.0.named_integer("nth", 0, 0, i64::MAX)?;
                Act::OwnersSeen(asked.must("team_ref")?, u64::try_from(nth).unwrap_or(0))
            }
            "star" => {
                // Two who were joined can have more than one person may star, and a place behind the last is the last.
                let place = asked.0.named_integer("place", 0, 0, i64::from(u16::MAX))?;
                let gone = asked.says("gone")?;
                let place = usize::try_from(place).ok().filter(|_| !gone);
                Act::Star(asked.must("team_ref")?, asked.must("star")?, place)
            }
            "confirm-list" => Act::Confirm(asked.must("team_ref")?, Confirmation::read(&asked.0)?),
            "name-person" => Act::Name(asked.must("team_ref")?, Naming::read_name(&asked.0)?),
            "describe-person" => Act::Name(asked.must("team_ref")?, Naming::read(&asked.0)?),
            "join-persons" => Act::Join(
                asked.must("team_ref")?,
                asked.must("into")?,
                asked.must("person_id")?,
            ),
            "part-installation" => Act::Part(asked.must("team_ref")?, Parted::read(&asked.0)?),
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

    /// Right before an owner has the files go to a board at Trello that are added here: [`Folds::notes_ahead`], for nobody else.
    async fn notes_ahead(&self, engine: &Client, team_ref: &str, headers: &HeaderMap) -> Result<(), Error> {
        let act = Act::Trials(team_ref.to_owned());
        let browser = browser(headers);
        let is_owner = AppAsk::Act {
            browser: browser.clone(),
            act,
        };
        engine.app(is_owner).await?;
        self.folds
            .notes_ahead(engine, browser, (team_ref, TRELLO.name))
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
        let tried = self.tried(asked, headers)?;
        let link = asked
            .link()?
            .or_else(|| tried.as_ref().and_then(|tried| tried.link.clone()));
        // Whoever came with an address that is not the app's signs in all the same, and goes to the board.
        let back = asked
            .text("back")?
            .as_deref()
            .and_then(way_back)
            .map(str::to_owned)
            .or_else(|| tried.as_ref().and_then(|tried| tried.back.clone()));
        let mine = asked.says("mine")?;
        if let Some(link) = &link {
            let looked = engine.app(AppAsk::Look(link.clone())).await?;
            // An installation's own link says who its member is, so they said that it is theirs.
            if looked.get("installation").is_some() && !mine {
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
            back,
            is_said: mine,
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
        Ok((url, self.sealed(&pending)?))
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
        // What the browser keeps of it: nothing once it has served, and what it was for when it came to nothing.
        let mut again: Option<(String, i64)> = None;
        let mut answer = match self.completed(engine, name, query, headers).await {
            Ok((result, browser, back)) => {
                let to = if result["already_in"] == true {
                    "/app/sign-in#already-in".to_owned()
                } else if result["added"] == true {
                    "/app/sign-in#added".to_owned()
                } else if let Some(team_ref) = result["team_ref"].as_str() {
                    // Whom a link lets in goes to that team, and not to another one that was open in this browser.
                    format!("/app/{team_ref}/home")
                } else {
                    // It was held to the same when the sign-in was begun, and the cookie is sealed.
                    back.as_deref().and_then(way_back).unwrap_or("/app/").to_owned()
                };
                let mut sent = sent_to(&to);
                if let Some(browser) = browser {
                    keep(&mut sent, BROWSER_COOKIE, &browser, BROWSER_SECONDS);
                }
                sent
            }
            Err(sent) if sent.goes_on => return self.sent_back(name, &sent),
            Err(sent) => {
                let answer = self.sent_back(name, &sent);
                again = sent.again.and_then(|pending| {
                    let left = now().seconds_until(pending.ends_at);
                    Some((self.sealed(&pending.for_another_try()).ok()?, left))
                });
                answer
            }
        };
        match again {
            Some((pending, left)) => keep(&mut answer, PENDING_COOKIE, &pending, left.max(0)),
            None => keep(&mut answer, PENDING_COOKIE, "", 0),
        }
        answer
    }

    /// Completes a sign-in, and hands back the cookie of a browser that is signed in by it.
    async fn completed(
        &self,
        engine: &Client,
        name: &str,
        query: &str,
        headers: &HeaderMap,
    ) -> Result<(Value, Option<String>, Option<String>), SentBack> {
        let begin_again = || {
            Error::conflict(
                "This sign-in was not begun in this browser, or it took too long. Begin again.",
                "begin_again",
            )
        };
        let pending = self.pending(headers).ok_or_else(begin_again)?;
        // An answer that is not to this sign-in leaves the browser what it had: whoever sent it here did not begin it.
        if !pending.is_answered(asked_for(query, "state").as_deref(), name, now()) {
            let (goes_on, was) = (pending.ends_at > now(), pending.is_of_one());
            return Err(SentBack {
                again: (goes_on && was.is_none()).then(|| Box::new(pending)),
                was,
                goes_on,
                ..begin_again().into()
            });
        }
        let mut who = String::new();
        match self
            .vouched(engine, name, query, headers, &pending, &mut who)
            .await
        {
            Ok((result, browser)) => Ok((result, browser, pending.back)),
            Err(error) => Err(SentBack {
                error,
                who: who.into(),
                was: pending.is_of_one(),
                again: pending.is_of_one().is_none().then(|| Box::new(pending)),
                goes_on: false,
            }),
        }
    }

    /// Asks the provider whom it signed in, and signs them in here. `who` is their address there, once it is known.
    async fn vouched(
        &self,
        engine: &Client,
        name: &str,
        query: &str,
        headers: &HeaderMap,
        pending: &Pending,
        who: &mut String,
    ) -> Result<(Value, Option<String>), Error> {
        let begin_again = || {
            Error::conflict(
                "Somebody signed in or out in this browser meanwhile.",
                "begin_again",
            )
        };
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
        who.clone_from(&identity.address);
        let had = browser(headers);
        // Another account is for whoever is signed in here now, and not for who was when it was begun.
        if pending.added_to.is_some() && pending.added_to != had {
            return Err(begin_again());
        }
        let secret = unguessable()?;
        let adds = pending.added_to.is_some();
        let who = SignIn {
            identity,
            link: pending.link.clone(),
            added_to: pending.added_to.clone(),
            had,
            browser: sha256_hex(&secret),
        };
        let result = engine.app(AppAsk::SignIn(Box::new(who))).await?;
        Ok((result, (!adds).then_some(secret)))
    }
}

/// The envelope of an answer, whose result is written already, with a refusal in words for a person.
fn enveloped(answered: Result<String, Error>, pack: bool) -> Response<Full<Bytes>> {
    let (status, text) = match answered {
        Ok(result) => (
            200,
            format!("{{\"ok\":true,\"protocol_version\":\"{PROTOCOL_VERSION}\",\"result\":{result}}}\n"),
        ),
        Err(error) => {
            let error = words::said(error);
            (error.code.http_status(), format!("{}\n", envelope_error(&error)))
        }
    };
    let long = pack && text.len() >= PACKED_FROM_BYTES;
    match long
        .then(|| files::packed(text.as_bytes(), Compression::fast()))
        .flatten()
    {
        Some(packed) => {
            let mut answer = response(status, packed);
            head(&mut answer, CONTENT_ENCODING, "gzip");
            answer
        }
        None => response(status, text),
    }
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
            back: None,
            is_said: false,
            ends_at: Timestamp(100),
        };
        assert!(pending.is_answered(Some("s"), "google", Timestamp(99)));
        assert!(!pending.is_answered(Some("s"), "google", Timestamp(100)));
        assert!(!pending.is_answered(Some("s"), "microsoft", Timestamp(99)));
        assert!(!pending.is_answered(Some("t"), "google", Timestamp(99)));
        assert!(!pending.is_answered(None, "google", Timestamp(99)));
        // What is left of one that came to nothing is no sign-in that anything answers.
        let again = pending.for_another_try();
        assert!(!again.is_answered(Some(""), "", Timestamp(99)));
    }

    #[test]
    fn a_page_that_stopped_says_no_words() {
        let said = stopped_at("TypeError", "1:58231", "app-0a1b2c3d");
        assert_eq!(said, "TypeError at 1:58231 of app-0a1b2c3d");
        let bare = "an error at no place of no build";
        assert_eq!(stopped_at("", "", ""), bare);
        assert_eq!(stopped_at("Kim's text", "1:2\nx", "app-kim"), bare);
        assert_eq!(stopped_at("KimError", ":", "../app-1"), bare);
    }

    /// A browser may keep its cookie for longer than it was told, so the server holds to the ten minutes itself.
    #[test]
    fn a_sign_in_is_tried_again_in_its_ten_minutes_alone() {
        let config = Config {
            address: "https://b.example".into(),
            providers: Vec::new(),
            trello: None,
            jira: None,
        };
        let app = App::new(config, None).unwrap();
        let tried = |ends_at: Timestamp| {
            let pending = Pending {
                provider: "google".into(),
                state: "s".into(),
                nonce: "n".into(),
                verifier: "v".into(),
                link: Some("l".into()),
                added_to: None,
                back: None,
                is_said: false,
                ends_at,
            };
            let cookie = format!(
                "{PENDING_COOKIE}={}",
                app.sealed(&pending.for_another_try()).unwrap()
            );
            let mut headers = HeaderMap::new();
            headers.insert(COOKIE, HeaderValue::from_str(&cookie).unwrap());
            let asked = Asked(Document::parse(br#"{"again":true}"#).unwrap());
            app.tried(&asked, &headers)
        };
        assert_eq!(
            tried(now().plus_seconds(60)).unwrap().unwrap().link.as_deref(),
            Some("l")
        );
        let refused = tried(now().minus_seconds(1)).map(|_| ()).unwrap_err();
        assert_eq!(refused.details["reason"], "begin_again");
    }

    /// Whoever signs in goes back to where they were in the app, and to no other place that a link could name.
    #[test]
    fn the_way_back_is_an_address_of_the_app() {
        for good in [
            "/app/",
            "/app/t/7c1d1c1e/board?list=doing&tag=a%20b",
            "/app/t/7c1d1c1e/i/00000000000000b2",
        ] {
            assert_eq!(way_back(good), Some(good));
        }
        let long = format!("/app/{}", "x".repeat(MOST_BACK_BYTES));
        for bad in [
            "",
            "/",
            "/app",
            "/apparently",
            "//evil.example/app/",
            "https://evil.example/app/",
            "/app//evil.example",
            "/app/?next=//evil.example",
            "/app/\\evil.example",
            "/\\evil.example",
            "/app/../",
            "/app/..",
            "/app/%2e%2e/v1/info",
            "/app/%2E%2E/",
            "/app/a%2F..%2F",
            "/app/%5cevil",
            "/app/api/me",
            "/app/signed-in/google?code=x",
            "/app/\r\nSet-Cookie: a=b",
            "/app/ x",
            "/app/\u{e9}",
            "/app/#x",
            "javascript:alert(1)",
            long.as_str(),
        ] {
            assert_eq!(way_back(bad), None, "{bad}");
        }
    }

    #[test]
    fn gzip_is_for_a_browser_that_says_it_takes_it() {
        let takes = |offered: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(ACCEPT_ENCODING, HeaderValue::from_str(offered).unwrap());
            takes_gzip(&headers)
        };
        assert!(takes("gzip, deflate, br, zstd") && takes("br;q=1.0,gzip;q=0.8"));
        assert!(!takes("br") && !takes("gzip;q=0") && !takes("x-gzip") && !takes("identity"));
        assert!(!takes_gzip(&HeaderMap::new()));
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
            trello: None,
            jira: None,
        };
        let app = App::new(config, None).unwrap();
        assert!(app.warnings(Timestamp(69 * DAY)).is_empty());
        assert!(app.warnings(Timestamp(70 * DAY))[0].contains("Microsoft ends on 1970-04-11"));
        assert!(app.warnings(Timestamp(100 * DAY))[0].contains("Microsoft ended on 1970-04-11"));
    }
}
