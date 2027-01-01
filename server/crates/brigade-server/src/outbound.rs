//! The server's way out: one HTTPS request to Slack, to a mail provider, to whom people sign in with or to Trello, and its
//! answer.
//!
//! Whoever asks builds the request and reads the answer; this is the one place a connection is made. A request gets a connection of its own, as the Edge Functions' `fetch` gave each one, so there is no
//! pool to go stale between two ticks. The server is checked against Mozilla's list of authorities, which is
//! data in the binary, so the gateways need nothing of the host's.
//!
//! Plain HTTP is spoken to the server's own machine and to nothing else: that is how a test puts a stand-in
//! for Slack beside the server, and no token ever crosses a network in clear.

use std::fs::File;
use std::os::unix::fs::FileExt as _;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_gateway::HttpRequest;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use hyper::header::{CONNECTION, CONTENT_LENGTH, HOST, USER_AGENT};
use hyper::{Request, Response, Uri};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

/// How long a request may take from its first byte to its answer's last: the budget a tick's call had.
// In a test longer, for a machine that is held for some seconds, and shorter than the job that would end a hang without its name.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 120 } else { 20 });

/// How long a connection may take to open.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 10 });

/// How long the next bytes of a file may take to come, and the slowest that a whole one may come at, in bytes a second.
const NEXT_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 20 });
const SLOWEST: u64 = 50_000;

/// How many bytes of a file that is sent are read at once.
const SENT_AT_ONCE: usize = 128 << 10;

/// The address at which a machine at AWS is told what it is, and the pass of its role.
pub const OF_THE_MACHINE: &str = "169.254.169.254";

/// The most of an answer that is read where nobody says another number. A page of a workspace's users is the largest answer a
/// gateway asks for, and it is far below this.
const MAX_ANSWER_BYTES: usize = 8 << 20;

/// How much is read of an answer that is not the file that was asked for, in bytes.
const MOST_WORDS: usize = 4 << 10;

/// An answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The HTTP status.
    pub status: u16,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body as text: UTF-8, read leniently, without a byte order mark.
    pub body: String,
}

impl Reply {
    /// The value of a header, its name in any case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The time that an answer says it is there, as HTTP writes it: `Wed, 30 Dec 2026 10:00:00 GMT`.
    pub fn date(&self) -> Option<Moment> {
        const MONTHS: &str = "JanFebMarAprMayJunJulAugSepOctNovDec";
        let words: Vec<&str> = self.header("date")?.split(' ').collect();
        let [_, day, month, year, time, "GMT"] = words[..] else {
            return None;
        };
        let month = MONTHS.find(month).filter(|at| month.len() == 3 && at % 3 == 0)? / 3 + 1;
        Moment::parse(&format!("{year}-{month:02}-{day}T{time}Z"))
    }
}

/// What became of a request that got no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// Nobody was there, or nobody who could be trusted, or the answer broke off.
    Broken,
    /// The answer did not come in time.
    Late,
    /// The answer is longer than was to be read.
    TooLong,
}

/// Why a request got no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoAnswer {
    /// A sentence that says what failed and never what the request carried: no header, no body and no more of the URL
    /// than its host.
    pub why: String,
    /// Whether nothing of the request had left when it failed, so that it can be made again and arrive once.
    pub unsent: bool,
    pub lost: Lost,
}

/// An answer as it came, whatever its bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
}

impl Answer {
    /// The value of a header, its name in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut all = self.headers.iter();
        all.find(|(header, _)| header == name)
            .map(|(_, value)| value.as_str())
    }
}

/// A file as the body of a request: what it has of its first `size` bytes, read as they go.
pub struct Sent {
    pub file: Arc<File>,
    pub size: u64,
    at: u64,
}

impl Sent {
    #[must_use]
    pub fn new(file: Arc<File>, size: u64) -> Self {
        Self { file, size, at: 0 }
    }
}

impl Body for Sent {
    type Data = Bytes;
    type Error = std::io::Error;

    // It reads the disk where it is polled, so it is for a runtime that does nothing but send files.
    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> {
        let left = self.size - self.at;
        if left == 0 {
            return Poll::Ready(None);
        }
        let mut bytes = vec![0; usize::try_from(left).unwrap_or(usize::MAX).min(SENT_AT_ONCE)];
        if let Err(error) = self.file.read_exact_at(&mut bytes, self.at) {
            return Poll::Ready(Some(Err(error)));
        }
        self.at += bytes.len() as u64;
        Poll::Ready(Some(Ok(Frame::data(Bytes::from(bytes)))))
    }

    fn is_end_stream(&self) -> bool {
        self.at == self.size
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.size - self.at)
    }
}

/// Where the bytes of a file go as they come.
pub trait Takes: Send {
    /// Why no more is wanted.
    type Refused: Send;

    fn takes(&mut self, bytes: Bytes) -> impl Future<Output = Result<(), Self::Refused>> + Send;
}

/// The body of a request as it goes out.
type Goes = UnsyncBoxBody<Bytes, std::io::Error>;

/// The bytes of a file that is read as it goes, with what stands before them and behind them.
pub struct Between<F> {
    pub before: Bytes,
    pub file: F,
    pub after: Bytes,
}

impl<F: Body<Data = Bytes, Error = std::io::Error> + Unpin> Body for Between<F> {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<std::io::Result<Frame<Bytes>>>> {
        let whole = |bytes: &mut Bytes| Poll::Ready(Some(Ok(Frame::data(std::mem::take(bytes)))));
        if !self.before.is_empty() {
            return whole(&mut self.before);
        }
        if !self.file.is_end_stream()
            && let Some(piece) = ready!(Pin::new(&mut self.file).poll_frame(context))
        {
            return Poll::Ready(Some(piece));
        }
        match self.after.is_empty() {
            true => Poll::Ready(None),
            false => whole(&mut self.after),
        }
    }

    fn is_end_stream(&self) -> bool {
        self.before.is_empty() && self.file.is_end_stream() && self.after.is_empty()
    }

    fn size_hint(&self) -> SizeHint {
        let file = self.file.size_hint().exact().unwrap_or_default();
        SizeHint::with_exact(self.before.len() as u64 + file + self.after.len() as u64)
    }
}

/// What makes the gateways' requests.
#[derive(Clone)]
pub struct Outbound {
    tls: TlsConnector,
    asks_the_machine: bool,
}

impl Outbound {
    /// A client that trusts the public authorities.
    #[must_use]
    pub fn new() -> Self {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Self::trusting(roots)
    }

    /// A client that trusts `roots` and nothing else.
    #[must_use]
    pub fn trusting(roots: RootCertStore) -> Self {
        let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("ring's provider supports the default protocol versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self {
            tls: TlsConnector::from(Arc::new(config)),
            asks_the_machine: false,
        }
    }

    /// The same client, which speaks plain HTTP to [`OF_THE_MACHINE`] too. No other may: whoever could have a request sent there
    /// could have the pass.
    #[must_use]
    pub fn asking_the_machine(self) -> Self {
        Self {
            asks_the_machine: true,
            ..self
        }
    }

    /// Makes one request and reads its answer.
    ///
    /// # Errors
    /// [`NoAnswer`]'s sentence.
    pub async fn request(&self, request: &HttpRequest) -> Result<Reply, String> {
        self.request_or(request).await.map_err(|none| none.why)
    }

    /// [`Outbound::request`], for a caller that has to know whether a request that failed had left.
    ///
    /// # Errors
    /// [`NoAnswer`], as it says.
    pub async fn request_or(&self, request: &HttpRequest) -> Result<Reply, NoAnswer> {
        self.request_up_to(request, MAX_ANSWER_BYTES).await
    }

    /// [`Outbound::request_or`], with the most bytes that the answer may have.
    ///
    /// # Errors
    /// [`NoAnswer`], as it says.
    pub async fn request_up_to(&self, request: &HttpRequest, most: usize) -> Result<Reply, NoAnswer> {
        let connected = std::sync::atomic::AtomicBool::new(false);
        let made = self.made(request, &connected, most).await;
        made.map_err(|(lost, why)| NoAnswer {
            why,
            unsent: !connected.into_inner(),
            lost,
        })
    }

    /// Makes one request, with a file as its body if there is one, and gives its answer as it came.
    ///
    /// # Errors
    /// [`NoAnswer`], as it says: `Late` for one that is not whole `within` that time.
    pub async fn bytes(
        &self,
        request: &HttpRequest,
        file: Option<Sent>,
        most: usize,
        within: Duration,
    ) -> Result<Answer, NoAnswer> {
        let connected = std::sync::atomic::AtomicBool::new(false);
        let host = request.url.parse::<Uri>().ok();
        let host = host.as_ref().and_then(Uri::host).unwrap_or_default();
        let whole = async {
            let body = file.map_or_else(|| whole_of(request), Sent::boxed_unsync);
            let (answer, _driving) = self.answered(request, body, &connected).await?;
            Ok(Answer {
                status: answer.status().as_u16(),
                headers: headers_of(&answer),
                body: read_bytes(answer, host, most).await?,
            })
        };
        let whole = tokio::time::timeout(within, whole).await;
        whole
            .unwrap_or_else(|_| Err((Lost::Late, format!("{host} did not answer in time"))))
            .map_err(|(lost, why)| NoAnswer {
                why,
                unsent: !connected.into_inner(),
                lost,
            })
    }

    /// Makes one request, and hands the bytes of its answer on as they come, when its status is 200. Of every other answer the first
    /// words are read, which can say why.
    ///
    /// # Errors
    /// [`NoAnswer`], as it says: `TooLong` for one of more than `most` bytes. What was handed on until then is no whole file.
    pub async fn fetch<T: Takes>(
        &self,
        request: &HttpRequest,
        most: u64,
        to: &mut T,
    ) -> Result<Result<Reply, T::Refused>, NoAnswer> {
        let connected = std::sync::atomic::AtomicBool::new(false);
        let host = request.url.parse::<Uri>().ok();
        let host = host.as_ref().and_then(Uri::host).unwrap_or_default();
        let late = |_| (Lost::Late, format!("{host} did not answer in time"));
        let whole = NEXT_TIMEOUT + Duration::from_secs(most / SLOWEST);
        let fetched = async {
            let (answer, _driving) = tokio::time::timeout(
                REQUEST_TIMEOUT,
                self.answered(request, whole_of(request), &connected),
            )
            .await
            .map_err(late)??;
            let mut reply = Reply {
                status: answer.status().as_u16(),
                headers: headers_of(&answer),
                body: String::new(),
            };
            let mut body = answer.into_body();
            if reply.status != 200 {
                let mut words = Vec::new();
                while words.len() < MOST_WORDS {
                    // What does not come of them is not said, and the status is.
                    let next = tokio::time::timeout(NEXT_TIMEOUT, body.frame()).await;
                    let Ok(Some(Ok(next))) = next else { break };
                    words.extend_from_slice(next.data_ref().map_or(&[][..], |bytes| &bytes[..]));
                }
                words.truncate(MOST_WORDS);
                reply.body = String::from_utf8_lossy(&words).into_owned();
                return Ok(Ok(reply));
            }
            let mut had = 0;
            loop {
                let next = tokio::time::timeout(NEXT_TIMEOUT, body.frame())
                    .await
                    .map_err(late)?;
                let Some(next) = next else { break };
                let broken = |_| (Lost::Broken, format!("the answer of {host} broke off"));
                let Ok(bytes) = next.map_err(broken)?.into_data() else {
                    continue;
                };
                had += bytes.len() as u64;
                if had > most {
                    return Err((
                        Lost::TooLong,
                        format!("the answer of {host} is longer than it said"),
                    ));
                }
                if let Err(refused) = to.takes(bytes).await {
                    return Ok(Err(refused));
                }
            }
            Ok(Ok(reply))
        };
        let fetched = tokio::time::timeout(whole + REQUEST_TIMEOUT, fetched).await;
        fetched
            .map_err(late)
            .and_then(|fetched| fetched)
            .map_err(|(lost, why)| NoAnswer {
                why,
                unsent: !connected.into_inner(),
                lost,
            })
    }

    /// Makes one request whose body has a file in it, once, and reads its answer: longer than other requests may take, by how much there
    /// is to send. An answer that comes before all of it has gone, as one that refuses it, is read all the same.
    ///
    /// # Errors
    /// [`NoAnswer`], as it says.
    pub async fn sends<F>(&self, request: &HttpRequest, body: Between<F>) -> Result<Reply, NoAnswer>
    where
        F: Body<Data = Bytes, Error = std::io::Error> + Send + Unpin + 'static,
    {
        let connected = std::sync::atomic::AtomicBool::new(false);
        let host = request.url.parse::<Uri>().ok();
        let host = host.as_ref().and_then(Uri::host).unwrap_or_default();
        let size = body.size_hint().exact().unwrap_or_default();
        let whole = async {
            let (answer, _driving) = self.answered(request, body.boxed_unsync(), &connected).await?;
            read(answer, host, MAX_ANSWER_BYTES).await
        };
        let within = REQUEST_TIMEOUT + Duration::from_secs(size / SLOWEST);
        let late = |_| (Lost::Late, format!("{host} did not answer in time"));
        let sent = tokio::time::timeout(within, whole).await;
        let sent = sent.map_err(late).and_then(|sent| sent);
        sent.map_err(|(lost, why)| NoAnswer {
            why,
            unsent: !connected.into_inner(),
            lost,
        })
    }

    async fn made(
        &self,
        request: &HttpRequest,
        connected: &std::sync::atomic::AtomicBool,
        most: usize,
    ) -> Result<Reply, (Lost, String)> {
        let host = request.url.parse::<Uri>().ok();
        let host = host.as_ref().and_then(Uri::host).unwrap_or_default();
        let whole = async {
            let (answer, _driving) = self.answered(request, whole_of(request), connected).await?;
            read(answer, host, most).await
        };
        tokio::time::timeout(REQUEST_TIMEOUT, whole)
            .await
            .map_err(|_| (Lost::Late, format!("{host} did not answer in time")))?
    }

    /// Makes the request, up to where the body of its answer begins. It says in `connected` that a connection is open and trusted,
    /// which is before the first byte of the request leaves.
    async fn answered(
        &self,
        request: &HttpRequest,
        body: Goes,
        connected: &std::sync::atomic::AtomicBool,
    ) -> Result<(Response<Incoming>, Driving), (Lost, String)> {
        let broken = |why: String| (Lost::Broken, why);
        let open = || connected.store(true, std::sync::atomic::Ordering::SeqCst);
        let uri: Uri = request
            .url
            .parse()
            .map_err(|_| broken("a request has a URL that does not read".to_owned()))?;
        let host = uri
            .host()
            .ok_or_else(|| broken("a request has a URL with no host".to_owned()))?
            .to_owned();
        let secure = match uri.scheme_str() {
            Some("https") => true,
            Some("http") if is_loopback(&host) || self.asks_the_machine && host == OF_THE_MACHINE => false,
            _ => return Err(broken(format!("a request to {host} is not HTTPS"))),
        };
        // An IPv6 address is written between brackets in a URL and without them everywhere else: the
        // brackets are the URL's, and neither a connection nor a certificate's name takes them.
        let address = host
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(&host)
            .to_owned();
        let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
        // A stand-in of this process is asked over a pair of sockets, not over TCP: its file says why.
        #[cfg(test)]
        if !secure && let Some(stream) = crate::gateway::standin::reached(&address, port) {
            stream.set_nonblocking(true).unwrap();
            open();
            let stream = tokio::net::UnixStream::from_std(stream).unwrap();
            return send(stream, &uri, &host, (request, body)).await;
        }
        let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((address.as_str(), port)))
            .await
            .map_err(|_| (Lost::Late, format!("{host} did not answer a connection in time")))?
            .map_err(|error| broken(format!("{host} could not be connected to: {error}")))?;
        if secure {
            let name = ServerName::try_from(address.clone())
                .map_err(|_| broken(format!("{host} is not a name a certificate can be checked for")))?;
            let stream = self
                .tls
                .connect(name, stream)
                .await
                .map_err(|error| broken(format!("{host} could not be trusted: {error}")))?;
            open();
            send(stream, &uri, &host, (request, body)).await
        } else {
            open();
            send(stream, &uri, &host, (request, body)).await
        }
    }
}

/// The body of a request that has all of it.
fn whole_of(request: &HttpRequest) -> Goes {
    let body = Full::new(Bytes::from(request.body.clone().unwrap_or_default()));
    body.map_err(|never| match never {}).boxed_unsync()
}

/// What drives a connection beside its request, and ends with it.
struct Driving(tokio::task::JoinHandle<()>);

impl Drop for Driving {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn headers_of(answer: &Response<Incoming>) -> Vec<(String, String)> {
    let all = answer.headers().iter();
    all.map(|(name, value)| {
        (
            name.as_str().to_owned(),
            String::from_utf8_lossy(value.as_bytes()).into_owned(),
        )
    })
    .collect()
}

/// Whether `host` is this machine: the only host plain HTTP is spoken to.
pub fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// Sends `request` over an open connection, and waits for where its answer begins.
async fn send<Io>(
    io: Io,
    uri: &Uri,
    host: &str,
    (request, body): (&HttpRequest, Goes),
) -> Result<(Response<Incoming>, Driving), (Lost, String)>
where
    Io: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let failed =
        |error: &dyn std::fmt::Display| (Lost::Broken, format!("the request to {host} failed: {error}"));
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(io))
        .await
        .map_err(|error| failed(&error))?;
    let driving = Driving(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let target = uri.path_and_query().map_or("/", |target| target.as_str());
    let authority = uri.authority().map_or(host, |authority| authority.as_str());
    let mut builder = Request::builder()
        .method(request.method)
        .uri(target)
        .header(HOST, authority)
        .header(USER_AGENT, format!("brigade-server/{}", crate::VERSION))
        .header(CONNECTION, "close");
    for (name, value) in &request.headers {
        builder = builder.header(*name, value.as_str());
    }
    // Said for an empty one too, of which hyper says no size.
    if request.method == "PUT" {
        builder = builder.header(CONTENT_LENGTH, body.size_hint().exact().unwrap_or_default());
    }
    let outgoing = builder.body(body).map_err(|_| {
        (
            Lost::Broken,
            format!("a request to {host} has a header that does not read"),
        )
    })?;
    let answer = sender
        .send_request(outgoing)
        .await
        .map_err(|error| failed(&error))?;
    Ok((answer, driving))
}

async fn read_bytes(answer: Response<Incoming>, host: &str, most: usize) -> Result<Bytes, (Lost, String)> {
    let whole = Limited::new(answer.into_body(), most).collect().await;
    whole.map(http_body_util::Collected::to_bytes).map_err(|error| {
        let lost = if error.is::<LengthLimitError>() {
            Lost::TooLong
        } else {
            Lost::Broken
        };
        let why = format!("the answer of {host} could not be read, or is longer than the server reads");
        (lost, why)
    })
}

/// Reads a whole answer as text.
async fn read(answer: Response<Incoming>, host: &str, most: usize) -> Result<Reply, (Lost, String)> {
    let (status, headers) = (answer.status().as_u16(), headers_of(&answer));
    let bytes = read_bytes(answer, host, most).await?;
    let text = String::from_utf8_lossy(&bytes);
    let body = text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned();
    Ok(Reply {
        status,
        headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    fn post(url: String) -> HttpRequest {
        HttpRequest {
            method: "POST",
            url,
            headers: vec![
                ("Authorization", "Bearer token-MUST-NOT-LEAK".to_owned()),
                ("Content-Type", "application/json".to_owned()),
            ],
            body: Some(r#"{"channel":"C1"}"#.to_owned()),
        }
    }

    /// Reads one request from `stream` up to the end of a body of `Content-Length` bytes.
    fn read_request(stream: &mut impl Read) -> String {
        let mut seen = Vec::new();
        let mut buffer = [0_u8; 1024];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            seen.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&seen).into_owned();
            if let Some(head) = text.find("\r\n\r\n") {
                let length = text
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap_or(0);
                if text.len() >= head + 4 + length || read == 0 {
                    return text;
                }
            }
            if read == 0 {
                return text;
            }
        }
    }

    #[tokio::test]
    async fn a_request_goes_out_whole_and_its_answer_comes_back() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            let body = "\u{feff}{\"ok\":true}";
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-OAuth-Scopes: chat:write\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            request
        });
        let reply = Outbound::new()
            .request(&post(format!("http://127.0.0.1:{port}/api/chat.postMessage?x=1")))
            .await
            .unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, r#"{"ok":true}"#);
        assert_eq!(reply.header("x-oauth-scopes"), Some("chat:write"));
        let request = served.join().unwrap();
        assert!(
            request.starts_with("POST /api/chat.postMessage?x=1 HTTP/1.1\r\n"),
            "{request}"
        );
        let lower = request.to_ascii_lowercase();
        assert!(
            lower.contains(&format!("host: 127.0.0.1:{port}\r\n")),
            "{request}"
        );
        assert!(lower.contains("authorization: bearer token-must-not-leak\r\n"));
        assert!(lower.contains("content-length: 16\r\n"));
        assert!(request.ends_with(r#"{"channel":"C1"}"#));
    }

    /// A body in pieces, which ends short of what it said where one is missing.
    fn in_pieces(all: Vec<Bytes>, size: usize) -> crate::app::filed::Going {
        let (to, pieces) = tokio::sync::mpsc::channel(1);
        tokio::spawn(async move {
            for piece in all {
                if to.send(Ok(piece)).await.is_err() {
                    return;
                }
            }
        });
        crate::app::filed::Going::from_pieces(pieces, size as u64)
    }

    #[tokio::test]
    async fn a_file_goes_between_what_stands_around_it() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{{}}").unwrap();
            request
        });
        let asks = post(format!("http://127.0.0.1:{port}/a"));
        let body = Between {
            before: Bytes::from_static(b"<"),
            file: in_pieces(vec![Bytes::from_static(b"abc"), Bytes::from_static(b"de")], 5),
            after: Bytes::from_static(b">"),
        };
        let reply = Outbound::new().sends(&asks, body).await.unwrap();
        assert_eq!((reply.status, reply.body.as_str()), (200, "{}"));
        let request = served.join().unwrap();
        assert!(request.ends_with("\r\n\r\n<abcde>"), "{request}");
        assert!(
            request.to_ascii_lowercase().contains("content-length: 7\r\n"),
            "{request}"
        );
    }

    /// Who refuses a file for its size says so before it has all of it, and takes no more.
    #[tokio::test]
    async fn an_answer_that_comes_before_the_file_has_gone_is_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut some = [0; 4096];
            assert!(stream.read(&mut some).unwrap() > 0);
            write!(
                stream,
                "HTTP/1.1 413 No\r\nContent-Length: 14\r\n\r\nFile too large"
            )
            .unwrap();
            // It reads on for a while, as whoever closes with something unread ends the connection under its own answer.
            while stream.read(&mut some).is_ok_and(|read| read > 0) {}
        });
        let asks = post(format!("http://127.0.0.1:{port}/a"));
        let pieces = vec![Bytes::from(vec![b'a'; 128 << 10]); 200];
        let size = pieces.len() * (128 << 10);
        let body = Between {
            before: Bytes::new(),
            file: in_pieces(pieces, size),
            after: Bytes::new(),
        };
        let reply = Outbound::new().sends(&asks, body).await.unwrap();
        assert_eq!((reply.status, reply.body.as_str()), (413, "File too large"));
    }

    #[tokio::test]
    async fn a_file_that_is_shorter_than_it_said_is_not_sent_for_whole() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut all = Vec::new();
            let _ = stream.read_to_end(&mut all);
        });
        let body = Between {
            before: Bytes::from_static(b"<"),
            file: in_pieces(vec![Bytes::from_static(b"abc")], 5),
            after: Bytes::from_static(b">"),
        };
        let asks = post(format!("http://127.0.0.1:{port}/a"));
        let failed = Outbound::new().sends(&asks, body).await.unwrap_err();
        assert_eq!((failed.lost, failed.unsent), (Lost::Broken, false));
    }

    #[derive(Default)]
    struct Came {
        bytes: Vec<u8>,
        is_full: bool,
    }

    impl Takes for Came {
        type Refused = &'static str;

        async fn takes(&mut self, bytes: Bytes) -> Result<(), &'static str> {
            if self.is_full {
                return Err("no room");
            }
            self.bytes.extend_from_slice(&bytes);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_file_comes_in_its_bytes_and_no_longer_than_it_said() {
        let bytes: Vec<u8> = (0..300_000_u32).map(|at| (at % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let sent = bytes.clone();
        std::thread::spawn(move || {
            for status in ["200 OK", "200 OK", "302 Found", "200 OK"] {
                let (mut stream, _) = listener.accept().unwrap();
                read_request(&mut stream);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nLocation: https://files.example\r\nContent-Length: {}\r\n\r\n",
                    sent.len()
                );
                let _ = stream.write_all(&sent);
            }
        });
        let asks = HttpRequest {
            method: "GET",
            url: format!("http://127.0.0.1:{port}/a"),
            headers: Vec::new(),
            body: None,
        };
        let out = Outbound::new();
        let mut came = Came::default();
        let reply = out.fetch(&asks, 300_000, &mut came).await.unwrap().unwrap();
        assert_eq!((reply.status, &came.bytes), (200, &bytes));
        let lost = out.fetch(&asks, 299_999, &mut came).await.unwrap_err().lost;
        assert_eq!(lost, Lost::TooLong);
        // Of an answer that is no file nothing is taken.
        came.bytes.clear();
        let reply = out.fetch(&asks, 300_000, &mut came).await.unwrap().unwrap();
        assert_eq!(
            (reply.status, reply.header("location")),
            (302, Some("https://files.example"))
        );
        assert_eq!(came.bytes, [0_u8; 0]);
        // Whoever takes the bytes can end it.
        came.is_full = true;
        let ended = out.fetch(&asks, 300_000, &mut came).await.unwrap();
        assert_eq!(ended, Err("no room"));
    }

    #[tokio::test]
    async fn this_machine_is_reached_by_its_ipv6_address_too() {
        // Where the machine has no IPv6 loopback there is nothing to show.
        let Ok(listener) = TcpListener::bind("[::1]:0") else {
            return;
        };
        let port = listener.local_addr().unwrap().port();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{{}}").unwrap();
            request
        });
        let reply = Outbound::new()
            .request(&post(format!("http://[::1]:{port}/api/chat.postMessage")))
            .await
            .unwrap();
        assert_eq!((reply.status, reply.body.as_str()), (200, "{}"));
        // The brackets are where a URL has them, and so the Host header keeps them.
        let request = served.join().unwrap().to_ascii_lowercase();
        assert!(request.contains(&format!("host: [::1]:{port}\r\n")), "{request}");
    }

    #[tokio::test]
    async fn plain_http_is_spoken_to_this_machine_only_and_a_failure_says_nothing_of_the_request() {
        let refused = Outbound::new()
            .request(&post("http://slack.example.com/api/chat.postMessage".to_owned()))
            .await
            .unwrap_err();
        assert!(
            refused.contains("slack.example.com") && refused.contains("not HTTPS"),
            "{refused}"
        );
        // Nothing listens here: the failure names the host and never the token or the body.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let failed = Outbound::new()
            .request(&post(format!("http://127.0.0.1:{port}/api/x")))
            .await
            .unwrap_err();
        assert!(failed.contains("127.0.0.1"), "{failed}");
        assert!(
            !failed.contains("MUST-NOT-LEAK") && !failed.contains("C1"),
            "{failed}"
        );
    }

    #[tokio::test]
    async fn https_trusts_the_authorities_it_was_given_and_no_other() {
        let key = rcgen::KeyPair::generate().unwrap();
        let made = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let certificate = CertificateDer::from(made.der().to_vec());
        let config =
            rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![certificate.clone()],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
                )
                .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            // Two connections: one that is trusted and answered, one that is not.
            for _ in 0..2 {
                let (stream, _) = listener.accept().await.unwrap();
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let Ok(mut stream) = acceptor.accept(stream).await else {
                        return;
                    };
                    let mut buffer = [0_u8; 2048];
                    let _ = stream.read(&mut buffer).await;
                    let _ = stream
                        .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\n{}")
                        .await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        let url = format!("https://localhost:{port}/emails");
        let mut roots = RootCertStore::empty();
        roots.add(certificate).unwrap();
        let reply = Outbound::trusting(roots)
            .request(&post(url.clone()))
            .await
            .unwrap();
        assert_eq!((reply.status, reply.body.as_str()), (201, "{}"));
        let refused = Outbound::new().request(&post(url)).await.unwrap_err();
        assert!(refused.contains("could not be trusted"), "{refused}");
    }
}
