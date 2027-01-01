//! The contract's section 1: one `POST` per command, one result envelope per answer.
//!
//! This layer is thin on purpose. It reads the path, the credential and the body, hands the command to the
//! engine and writes the envelope back with the status the contract pairs with it. The one thing it does of
//! its own is hold a receive that asked to wait (the contract's section 4).
//!
//! The board's app is on the same listener, under `/app/`, where the operator set it up (`app`).
//!
//! The gateways' endpoints are on the same listener and outside the contract: a request under `/gateway/`
//! that a configured gateway takes is handed to it, and answered with the status and the JSON it gives.

use std::convert::Infallible;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use brigade_core::hash::{same, sha256_hex};
use brigade_core::limits::MAX_REQUEST_BYTES;
use brigade_core::{Code, Command, Error, board, capabilities, envelope_error, envelope_ok};
use brigade_gateway::Answer;
use http_body_util::{BodyExt, Either, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{AUTHORIZATION, CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, HeaderMap};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, SemaphorePermit, watch};
use tokio::time::Instant;
use tokio_rustls::TlsAcceptor;

use crate::app::filed::{Answered, with_marks};
use crate::app::{self, App};
use crate::engine::Client;
use crate::gateway::Gateways;
use crate::gateway::endpoint::{self, Received, Route};
use crate::note::note;
use crate::said;

/// The header that carries the creation token, on a request that creates a team and on one that takes a
/// team in (the contract's sections 3 and 3b).
const CREATE_TOKEN_HEADER: &str = "brigade-create-token";

/// The path of a receive, which this layer may hold (the contract's section 4), as it may a read of a board's
/// changes (section 3d).
const RECEIVE_PATH: &str = "/v1/message/receive";

/// The path that says what the server is. It needs no credential and says nothing about any team.
const INFO_PATH: &str = "/v1/info";

/// How long a client has to send the head of a connection's first request, and then a request's body.
const READ_TIMEOUT: Duration = Duration::from_secs(15);

/// How many times the most a reader takes is read of a body that is too long, before the request is refused.
const DRAINED_TIMES: usize = 4;

/// How long a TLS handshake may take.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a connection has for each thing it may be doing. One that takes longer is dropped.
#[derive(Clone, Copy)]
pub struct Times {
    /// To send the head of its first request.
    pub first: Duration,
    /// For one request at most: its body read, a receive that waits its thirty seconds, and its answer written,
    /// with room to spare.
    pub request: Duration,
    /// To send the next request, where it is kept.
    pub idle: Duration,
}

impl Times {
    /// The server's.
    pub const SERVED: Self = Self {
        first: READ_TIMEOUT,
        request: Duration::from_secs(90),
        idle: Duration::from_secs(60),
    };
}

/// How many bodies longer than the contract's megabyte are read and answered at once: a push may have eight of
/// them, and what a thousand connections could send at once would be more than the server's memory.
pub const LONG_BODIES: usize = 8;

/// How many connections are served at once. A team is tens of sessions, each with one receive that waits.
const CONNECTIONS: usize = 1024;

/// What every request handler shares.
pub struct Shared {
    /// The way to the engine.
    pub engine: Client,
    /// The token `/v1/team/create` and `/v1/team/take-in` require, when the operator set one.
    pub create_token: Option<String>,
    /// Becomes true when the server is told to stop.
    pub stopping: watch::Receiver<bool>,
    /// How long a connection has.
    pub times: Times,
    /// The places for a body over the contract's megabyte.
    pub long_bodies: Semaphore,
    /// The Slack and mail gateways, when the operator configured any.
    pub gateways: Option<Arc<Gateways>>,
    /// The board's app, when the operator set up who signs in to it.
    pub app: Option<Arc<App>>,
    /// Whether the server keeps files, or did before its operator turned that off.
    pub had_files: bool,
}

/// The result of `/v1/info`. `capabilities` names what the server carries beyond the contract's required
/// surface. The adapter asks for each here before it sends a command of that kind.
fn info(app: Option<&App>) -> Value {
    let address = app.map(|app| app.address.as_str());
    json!({
        "contract_version": "1",
        "server": {"name": env!("CARGO_PKG_NAME"), "version": crate::VERSION},
        "capabilities": capabilities(address, app.is_some_and(App::keeps_files)),
    })
}

/// The SHA-256 of the credential a request presents, when it presents one of the contract's shape
/// (section 1): sixteen to 512 characters of its alphabet. Anything else is no credential.
fn caller(headers: &HeaderMap) -> Option<String> {
    let credential = headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?;
    let fits = (16..=512).contains(&credential.len())
        && credential
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._~+/=-".contains(&byte));
    fits.then(|| sha256_hex(credential))
}

/// Why a request's body was not read.
enum Unread {
    /// The connection broke, or what came is not a body.
    Broken,
    /// The body did not arrive in time.
    Late,
    /// The body is longer than its reader takes.
    TooLong,
}

/// Reads a request's body, up to `most` bytes.
///
/// A body that is too long is read on and thrown away, up to four times as much, before it is refused: a
/// server that answers and closes while its client is still sending has its answer lost with the
/// connection, and the client never learns why.
async fn body_within(request: Request<Incoming>, most: usize) -> Result<Bytes, Unread> {
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<usize>().ok());
    let mut too_long = declared.is_some_and(|length| length > most);
    let drained = most.saturating_mul(DRAINED_TIMES);
    let deadline = Instant::now() + READ_TIMEOUT;
    let mut incoming = request.into_body();
    let (mut body, mut read) = (Vec::new(), 0_usize);
    loop {
        let frame = match tokio::time::timeout_at(deadline, incoming.frame()).await {
            Ok(Some(Ok(frame))) => frame,
            Ok(Some(Err(_))) => return Err(Unread::Broken),
            Ok(None) => break,
            Err(_) => return Err(Unread::Late),
        };
        let Ok(data) = frame.into_data() else { continue };
        read += data.len();
        if read > drained {
            return Err(Unread::TooLong);
        }
        if !too_long && read > most {
            too_long = true;
            body = Vec::new();
        }
        if !too_long {
            body.extend_from_slice(&data);
        }
    }
    if too_long {
        Err(Unread::TooLong)
    } else {
        Ok(Bytes::from(body))
    }
}

/// Reads a request's body, up to `most` bytes: the contract's megabyte, and more on one path (section 3d).
pub async fn body_of(request: Request<Incoming>, most: usize) -> Result<Bytes, Error> {
    body_within(request, most).await.map_err(|unread| match unread {
        Unread::Broken => Error::malformed_json(),
        Unread::Late => Error::unavailable("the request's body did not arrive in time"),
        Unread::TooLong => Error::body_over(most),
    })
}

/// Whether an answer says nothing its caller does not know: a receive's with no message and a board that has not
/// moved, and a read of a board's changes with none, whose cursor was the board's own.
fn empty(result: &Value) -> bool {
    ["messages", "changes"]
        .iter()
        .all(|list| result[*list].as_array().is_none_or(Vec::is_empty))
        && result["board_moved"] != true
        && result["reset"] != true
}

/// Whether a connection is kept after its answer on this path.
///
/// A connection the server closes while a client is about to use it again is a request that fails for no reason
/// the client can see. The client can only send it again, so on a kept connection it sends nothing that does harm
/// when it is made twice (the contract's section 1). These are the requests that a client makes one after another
/// and may repeat: a receive, which changes nothing, a board's two, of which a push made twice is known, and the two
/// of its files, of which a piece that is here is passed over. Every
/// other path of the contract closes its connection with its answer. The app says for itself which of its paths do.
fn keeps_the_connection(path: &str) -> bool {
    path == RECEIVE_PATH || board::known_path(path) || board::is_of_files(path)
}

/// Waits for one of the places for a long body, for a caller the server knows: a stranger could take them all
/// with bodies that never come.
async fn long_place<'a>(
    shared: &'a Shared,
    caller: Option<&String>,
    path: &str,
) -> Result<SemaphorePermit<'a>, Error> {
    // The engine looks at the credential before it misses anything in an empty request.
    let nothing = Bytes::from_static(b"{}");
    let known = shared.engine.ask(caller.cloned(), false, false, path, nothing);
    match known.await {
        Err(error) if error.code != Code::InvalidInput => return Err(error),
        _ => {}
    }
    match tokio::time::timeout(READ_TIMEOUT, shared.long_bodies.acquire()).await {
        Ok(Ok(place)) => Ok(place),
        _ => Err(Error::unavailable(
            "the server is reading as many long requests as it can",
        )),
    }
}

/// Reads a body to its end and keeps none of it, up to `most` bytes and for no longer than a body has.
async fn drained(mut incoming: Incoming, most: usize) {
    let reading = async {
        let mut read = 0;
        while let Some(Ok(frame)) = incoming.frame().await {
            read += frame.data_ref().map_or(0, Bytes::len);
            if read > most {
                return;
            }
        }
    };
    let _ = tokio::time::timeout(READ_TIMEOUT, reading).await;
}

/// Answers one request with the `result` of its envelope, or the failure.
///
/// The body goes to the engine as it arrived. The engine looks at the credential before it reads anything
/// of the body beyond its members' names, so this layer reads nothing of it either.
async fn answer(shared: &Shared, request: Request<Incoming>) -> Result<Value, Error> {
    let path = request.uri().path().to_owned();
    let files = shared.app.as_deref().filter(|app| app.keeps_files());
    let files = files.filter(|_| board::is_of_files(&path));
    if path != INFO_PATH && !Command::known_path(&path) && !board::known_path(&path) && files.is_none() {
        return Err(Error::no_such_endpoint());
    }
    if request.method() != Method::POST {
        return Err(Error::not_a_post());
    }
    let caller = caller(request.headers());
    let token = request
        .headers()
        .get(CREATE_TOKEN_HEADER)
        .and_then(|token| token.to_str().ok());
    let may_create = match &shared.create_token {
        None => true,
        Some(required) => token.is_some_and(|presented| same(presented, required)),
    };
    let most = board::longest_body(&path);
    // A body that is longer than the others take, or does not say how long it is, waits for one of the few
    // places there are for such, and holds it until its answer.
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<usize>().ok());
    let long = most > MAX_REQUEST_BYTES && declared.is_none_or(|length| length > MAX_REQUEST_BYTES);
    let _place = if long {
        match long_place(shared, caller.as_ref(), &path).await {
            Ok(place) => Some(place),
            Err(refused) => {
                // Read and thrown away, so that the client is there for the answer.
                drained(request.into_body(), most).await;
                return Err(refused);
            }
        }
    } else {
        None
    };
    let body = body_of(request, most).await?;
    if path == INFO_PATH {
        return Ok(info(shared.app.as_deref()));
    }
    if let Some(app) = files {
        return app.of_a_member(&shared.engine, caller, &path, &body).await;
    }
    // A request that comes over HTTP is a member's own, and may make it the owner of a team: by a join of
    // one the operator took in, which has none yet, or by taking one in itself. A gateway joins inside
    // the server and never passes here.
    let ask = || {
        shared
            .engine
            .ask(caller.clone(), may_create, true, &path, body.clone())
    };
    let mut changes = shared.engine.changes();
    // What has changed up to here is seen by the question below; only a later change is waited for.
    changes.borrow_and_update();
    let mut result = ask().await?;
    if path == board::PUSH_PATH {
        let files = (shared.app.as_deref(), shared.had_files);
        return Ok(with_marks(files, &shared.engine, caller, &body, result).await);
    }
    if !(path == RECEIVE_PATH || path == board::CHANGES_PATH) || !empty(&result) {
        return Ok(result);
    }
    // A receive that asked to wait is held while its answer would be empty. It is asked again every time
    // the state changes, so it answers at once when a message is accepted for its session, and at once
    // with the refusal when its caller's membership ends, by its own leave or by the owner's revocation,
    // or its credential is revoked. The engine answered it once already, so the body reads as a receive.
    // A read of a board's changes is held in the same way.
    let wait = match Command::parse(&path, &body) {
        _ if path == board::CHANGES_PATH => board::wait_seconds(&body),
        Ok(Command::MessageReceive(receive)) => receive.wait_seconds.unsigned_abs(),
        _ => 0,
    };
    let deadline = Instant::now() + Duration::from_secs(wait);
    let mut stopping = shared.stopping.clone();
    loop {
        // A server that is stopping answers what it has: the caller asks again of the one that starts.
        if !empty(&result) || Instant::now() >= deadline || *stopping.borrow() {
            return Ok(result);
        }
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return Err(Error::unavailable("the server is stopping"));
                }
            }
            () = tokio::time::sleep_until(deadline) => {}
            _ = stopping.changed() => {}
        }
        changes.borrow_and_update();
        result = ask().await?;
    }
}

/// The endpoint of a configured gateway that a request is for, when it is for one.
fn gateway_route(shared: &Shared, request: &Request<Incoming>) -> Option<(Arc<Gateways>, Route)> {
    let gateways = shared.gateways.as_ref()?;
    let route = Route::of(gateways, request.uri().path())?;
    Some((Arc::clone(gateways), route))
}

/// Answers one request to a gateway's endpoint with the status and the JSON the gateway gives.
///
/// The body is read only when what came before it does not already decide the answer, and then up to what
/// the endpoint takes: anyone can send a request here.
///
/// The gateway answers in a task of its own. Slack gives a request three seconds and then closes the
/// connection, and a request dropped with its connection would be carried half way and begun again at
/// Slack's next delivery. In its own task the first delivery is carried to its end, whoever is still
/// listening for the answer.
///
/// Such a task outlives its connection, so the connections' places do not bound them. The gateways have
/// places of their own: a request that finds none is told at once to come again, which Slack and a mail
/// provider do.
///
/// Each request leaves one line: which gateway, whether it took the request, and the status. Anyone can send
/// a request here, so the line carries nothing of it.
async fn gateway_answer(
    gateways: Arc<Gateways>,
    route: Route,
    request: Request<Incoming>,
) -> Response<Full<Bytes>> {
    let answer = gateway_reply(gateways, route, request).await;
    note(&said::of_gateway(route.name(), answer.status));
    response(answer.status, answer.body)
}

/// What a gateway answers one request with.
async fn gateway_reply(gateways: Arc<Gateways>, route: Route, request: Request<Incoming>) -> Answer {
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    // Each byte of a header's value is one character, as the Fetch standard reads a header.
    let headers = request
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                value.as_bytes().iter().copied().map(char::from).collect(),
            )
        })
        .collect();
    let mut received = Received {
        method,
        path,
        headers,
        body: String::new(),
    };
    // What came before the body may already decide the answer, and then none of the body is read: a
    // request anyone can send is not kept in memory before it is known whose it is.
    if let Some(answer) = endpoint::before_body(&gateways, route, &received) {
        return answer;
    }
    // With every place taken there is nothing to read the body for.
    if gateways.full() {
        return endpoint::answer_busy();
    }
    received.body = match body_within(request, route.most(&gateways)).await {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()
        }
        Err(unread) => {
            return match unread {
                Unread::Broken => endpoint::answer_broken(),
                Unread::Late => endpoint::answer_late(),
                Unread::TooLong => endpoint::answer_too_long(),
            };
        }
    };
    // The place is taken once the body is read, and not before: a caller that sends its body slowly holds
    // a connection's place, and none of the gateways'.
    let Some(place) = gateways.place() else {
        return endpoint::answer_busy();
    };
    let answering = tokio::spawn(async move {
        let _place = place;
        endpoint::answer(&gateways, route, &received).await
    });
    answering.await.unwrap_or_else(|_| {
        note("a gateway's endpoint ended before it answered");
        endpoint::answer_failed()
    })
}

/// Writes an envelope with the status the contract's section 1 pairs with it.
fn respond(outcome: Result<Value, Error>) -> Response<Full<Bytes>> {
    let (status, envelope) = match outcome {
        Ok(result) => (200, envelope_ok(result)),
        Err(error) => (error.code.http_status(), envelope_error(&error)),
    };
    let mut body = envelope.to_string();
    body.push('\n');
    response(status, body)
}

/// One answer: a status and a JSON body, on a connection that closes after it.
pub fn response(status: u16, body: impl Into<Bytes>) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(body.into()));
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    response.headers_mut().insert(
        CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    // One request per connection, but on the paths of `keeps_the_connection` and those the app keeps.
    response
        .headers_mut()
        .insert(CONNECTION, hyper::header::HeaderValue::from_static("close"));
    response
}

async fn serve_connection<Io>(io: Io, shared: Arc<Shared>)
where
    Io: AsyncRead + AsyncWrite + Unpin,
{
    // When the connection is dropped, whatever it is doing: a client that sends its request slowly, or never
    // reads its answer, would hold a place for as long as it liked. Each request has its own time.
    let times = shared.times;
    let (until, mut deadline) = watch::channel(Instant::now() + times.first);
    let mut stopping = shared.stopping.clone();
    let service = service_fn(move |request| {
        let shared = Arc::clone(&shared);
        let until = until.clone();
        let _ = until.send(Instant::now() + times.request);
        async move {
            let mut response: Response<Answered> = match gateway_route(&shared, &request) {
                Some((gateways, route)) => gateway_answer(gateways, route, request).await.map(Either::Left),
                None if shared.app.is_some() && App::takes(&request) => match &shared.app {
                    Some(app) => app.answer(&shared.engine, &shared.stopping, request).await,
                    None => respond(Err(Error::no_such_endpoint())).map(Either::Left),
                },
                None => match app::not_set_up(&request) {
                    Some(page) => page.map(Either::Left),
                    None => {
                        let kept = keeps_the_connection(request.uri().path());
                        let mut response = respond(answer(&shared, request).await);
                        if kept {
                            response.headers_mut().remove(CONNECTION);
                        }
                        response.map(Either::Left)
                    }
                },
            };
            if let Either::Right(going) = response.body_mut() {
                going.holds(until, times.idle);
            }
            Ok::<_, Infallible>(response)
        }
    });
    let mut serving = pin!(
        http1::Builder::new()
            .timer(TokioTimer::new())
            // The same clock runs while a kept connection waits for its next request. The first request has
            // less, by the deadline above.
            .header_read_timeout(times.idle)
            .serve_connection(TokioIo::new(io), service)
    );
    let mut told = false;
    loop {
        let end = *deadline.borrow_and_update();
        tokio::select! {
            // A connection that ends badly is the client's affair: a request that was answered was answered.
            _ = serving.as_mut() => return,
            () = tokio::time::sleep_until(end) => {
                if Instant::now() >= *deadline.borrow() {
                    return;
                }
            }
            changed = deadline.changed() => {
                if changed.is_err() {
                    return;
                }
            }
            // A connection with no request under way ends at a stop, and one with a request after its answer.
            _ = stopping.wait_for(|stopping| *stopping), if !told => {
                told = true;
                serving.as_mut().graceful_shutdown();
            }
        }
    }
}

/// Serves requests on `listener` until the server is told to stop, and then gives the requests that are
/// being answered `drain` to be answered: one whose entry is in the log should get its answer, and one a
/// gateway is carrying should be carried.
pub async fn serve(listener: TcpListener, tls: Option<TlsAcceptor>, shared: Arc<Shared>, drain: Duration) {
    let room = Arc::new(Semaphore::new(CONNECTIONS));
    let mut stop = shared.stopping.clone();
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            _ = stop.changed() => break,
        };
        let stream = match accepted {
            Ok((stream, _)) => stream,
            Err(error) => {
                note(&format!("a connection could not be accepted: {error}"));
                // Out of file descriptors, most likely: give the ones in use a moment to close.
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        // With every place taken the connection is dropped: the client sees a refused request and retries.
        let Ok(place) = Arc::clone(&room).try_acquire_owned() else {
            continue;
        };
        let (shared, tls) = (Arc::clone(&shared), tls.clone());
        tokio::spawn(async move {
            let _place = place;
            let _ = stream.set_nodelay(true);
            match tls {
                None => serve_connection(stream, shared).await,
                Some(tls) => {
                    let handshake = tokio::time::timeout(HANDSHAKE_TIMEOUT, tls.accept(stream)).await;
                    if let Ok(Ok(stream)) = handshake {
                        serve_connection(stream, shared).await;
                    }
                }
            }
        });
    }
    // Every connection holds a place while it is served: with all of them free again, every request that
    // was being answered has its answer. A receive that was waiting was answered at the stop.
    let deadline = Instant::now() + drain;
    let places = u32::try_from(CONNECTIONS).unwrap_or(u32::MAX);
    let _ = tokio::time::timeout_at(deadline, room.acquire_many(places)).await;
    // A gateway's request whose caller hung up is still being carried, and has the rest of the same time to
    // be. What a stop cuts short all the same is carried at the provider's next delivery: nothing says a
    // delivery came until the gateway is done with it.
    if let Some(gateways) = &shared.gateways {
        let _ = tokio::time::timeout_at(deadline, gateways.idle()).await;
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use brigade_scratch::Scratch;
    use hyper::header::{AUTHORIZATION, HeaderMap, HeaderValue};
    use serde_json::Value;
    use tokio::net::TcpListener;
    use tokio::sync::{Semaphore, watch};

    use super::{LONG_BODIES, Shared, Times, caller, serve};
    use crate::engine::{Settings, start};
    use crate::options::LogKind;

    /// A server on a directory of its own, and a team on it.
    struct Rig {
        address: std::net::SocketAddr,
        runtime: tokio::runtime::Runtime,
        serving: tokio::task::JoinHandle<()>,
        thread: std::thread::JoinHandle<()>,
        stop: watch::Sender<bool>,
        shared: Arc<Shared>,
        credential: String,
        team_ref: String,
        _data: Scratch,
    }

    impl Rig {
        fn new(name: &str, times: Times) -> Self {
            let data = Scratch::new(&format!("http-{name}"));
            let started = start(Settings {
                data: data.to_path_buf(),
                log: LogKind::File,
                feed_control: String::new(),
                feed_self: String::new(),
                driver_dir: None,
                snapshot_every: 1000,
                feed_roll_bytes: 0,
                app: None,
                keeps_files: false,
            })
            .unwrap();
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let (stop, stopping) = watch::channel(false);
            let shared = Arc::new(Shared {
                engine: started.client,
                create_token: None,
                stopping,
                times,
                long_bodies: Semaphore::new(LONG_BODIES),
                gateways: None,
                app: None,
                had_files: false,
            });
            let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
            let address = listener.local_addr().unwrap();
            let serving = runtime.spawn(serve(listener, None, Arc::clone(&shared), Duration::from_secs(5)));
            let mut rig = Self {
                address,
                runtime,
                serving,
                thread: started.thread,
                stop,
                shared,
                credential: String::new(),
                team_ref: String::new(),
                _data: data,
            };
            let made = rig.ask(&mut rig.connect(), "/v1/team/create", r#"{"team_name":"ops"}"#);
            let made: Value = serde_json::from_str(made.split_once("\r\n\r\n").unwrap().1).unwrap();
            made["result"]["credential"]
                .as_str()
                .unwrap()
                .clone_into(&mut rig.credential);
            made["result"]["team_ref"]
                .as_str()
                .unwrap()
                .clone_into(&mut rig.team_ref);
            rig
        }

        fn connect(&self) -> TcpStream {
            let stream = TcpStream::connect(self.address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
            stream
        }

        /// Sends the head of a request and as much of its body as `body` is.
        fn send(stream: &mut TcpStream, credential: &str, path: &str, length: usize, body: &str) {
            write!(
                stream,
                "POST {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {credential}\r\nContent-Length: {length}\r\n\r\n{body}"
            )
            .unwrap();
        }

        fn answer(stream: &mut TcpStream) -> String {
            let (mut answer, mut byte) = (Vec::new(), [0]);
            while !answer.ends_with(b"}\n") {
                stream.read_exact(&mut byte).unwrap();
                answer.push(byte[0]);
            }
            String::from_utf8(answer).unwrap()
        }

        fn ask(&self, stream: &mut TcpStream, path: &str, body: &str) -> String {
            Self::send(stream, &self.credential, path, body.len(), body);
            Self::answer(stream)
        }

        fn end(self) {
            self.stop.send(true).unwrap();
            self.runtime.block_on(self.serving).unwrap();
            drop(self.runtime);
            // The engine ends with the last way to it.
            drop(self.shared);
            self.thread.join().unwrap();
        }
    }

    /// Bodies of strangers, however many and however long they say they are, take none of the places a member's long
    /// push needs; and a stranger who does send such a body hears why it was not taken.
    #[test]
    fn a_stranger_takes_no_place_for_a_long_body() {
        let rig = Rig::new("strangers", Times::SERVED);
        let (push, unknown, long) = ("/v1/board/push", "0123456789abcdef", 8 << 20);
        let held: Vec<TcpStream> = (0..4 * LONG_BODIES)
            .map(|n| {
                let mut stream = rig.connect();
                Rig::send(
                    &mut stream,
                    if n % 2 == 0 { "" } else { unknown },
                    push,
                    long,
                    "{",
                );
                stream
            })
            .collect();
        let content = "\\\"".repeat(600_000);
        let push_of = |path: &str| {
            format!(
                r#"{{"team_ref":"{}","changes":[{{"path":"{path}","content":"\"{content}\""}}]}}"#,
                rig.team_ref
            )
        };
        let answer = rig.ask(
            &mut rig.connect(),
            push,
            &push_of("lists/000000001-1767225600000-0000000a.json"),
        );
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        // With every place taken, a stranger hears the same: one who asked for a place would hear that there is none.
        let all = rig
            .shared
            .long_bodies
            .acquire_many(u32::try_from(LONG_BODIES).unwrap());
        let all = rig.runtime.block_on(all).unwrap();
        for credential in ["", unknown] {
            let (mut stream, body) = (rig.connect(), push_of("x"));
            Rig::send(&mut stream, credential, push, body.len(), &body);
            let answer = Rig::answer(&mut stream);
            assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
        }
        drop(all);
        drop(held);
        rig.end();
    }

    /// A kept connection has its time for each request and not for all of them, and is closed when it is not used;
    /// one that never sends a request is closed sooner. The times are short here, and the server's in no other way
    /// different. Each request has seconds to spare, so a slow machine does not fail it.
    #[test]
    fn a_connection_has_its_time_for_each_request_and_ends_when_it_is_not_used() {
        let rig = Rig::new(
            "times",
            Times {
                first: Duration::from_secs(3),
                request: Duration::from_secs(5),
                idle: Duration::from_secs(3),
            },
        );
        let waits = format!(r#"{{"team_ref":"{}","wait_seconds":1}}"#, rig.team_ref);
        let mut stream = rig.connect();
        let from = Instant::now();
        while from.elapsed() < Duration::from_secs(6) {
            let answer = rig.ask(&mut stream, "/v1/board/changes", &waits);
            assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        }
        let from = Instant::now();
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
        assert!(from.elapsed() > Duration::from_secs(2), "{:?}", from.elapsed());
        let (mut silent, from) = (rig.connect(), Instant::now());
        assert_eq!(silent.read(&mut [0]).unwrap(), 0);
        assert!(
            from.elapsed() > Duration::from_millis(900),
            "{:?}",
            from.elapsed()
        );

        rig.end();
    }

    fn with(authorization: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_str(authorization).unwrap());
        headers
    }

    #[test]
    fn a_credential_is_a_bearer_token_of_the_contracts_shape() {
        let hash = caller(&with("Bearer 0123456789abcdef")).unwrap();
        assert_eq!(hash.len(), 64);
        assert_ne!(caller(&with("Bearer 0123456789abcdeg")).unwrap(), hash);
        assert!(caller(&with("Bearer A-Z_a.z~0+9/=-xyz")).is_some());
        for not_one in [
            "",
            "Bearer ",
            "Bearer short",
            "Basic 0123456789abcdef",
            "bearer 0123456789abcdef",
            "Bearer 0123456789 abcdef",
            "Bearer 0123456789abcde\u{e9}",
        ] {
            let Ok(value) = HeaderValue::from_str(not_one) else {
                continue;
            };
            let mut headers = HeaderMap::new();
            headers.insert(AUTHORIZATION, value);
            assert!(caller(&headers).is_none(), "{not_one:?}");
        }
        assert!(caller(&HeaderMap::new()).is_none());
        assert!(caller(&with(&format!("Bearer {}", "a".repeat(513)))).is_none());
        assert!(caller(&with(&format!("Bearer {}", "a".repeat(512)))).is_some());
    }
}
