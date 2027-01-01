//! A stand-in for Slack or for a mail provider: a server on loopback that keeps every request it is asked
//! and answers what the test tells it to.
//!
//! The gateways speak plain HTTP to this machine and to nothing else, which is what lets a test put one of
//! these where the configuration's `api` points. The tests beside the code and the tests of the running
//! server share this one file.
//!
//! The tests beside the code reach it with [`reached`], over a pair of sockets and not over TCP. They make thousands of requests in
//! a minute, each on a connection of its own, and a TCP connection that was closed holds its port for half a minute: a Mac has some
//! 16,000 of them, and with none left every other test on it that wants one fails (work item 842).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// One request a stand-in was asked.
#[derive(Clone, Debug)]
pub struct Asked {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: String,
    bytes: Vec<u8>,
}

impl Asked {
    /// The method and the path, as `POST /api/chat.postMessage`.
    pub fn named(&self) -> String {
        let path = self.target.split('?').next().unwrap_or_default();
        format!("{} {path}", self.method)
    }

    /// The request's target: its path and its query.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The value of a header, its name in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The bytes of the body, for one that is no text.
    #[allow(dead_code, reason = "a file that is put on a card alone is such")]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The body as it came.
    #[allow(
        dead_code,
        reason = "the gateways are asked in JSON, and the app's providers in a form"
    )]
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The body, as JSON; `null` when it is not JSON.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

/// What a stand-in answers.
pub struct Said {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Said {
    /// An answer whose body is JSON.
    pub fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.to_string().into_bytes(),
        }
    }

    /// An answer that is no JSON.
    #[allow(dead_code, reason = "Trello's refusals alone are such")]
    pub fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }

    /// An answer that is a file.
    #[allow(dead_code, reason = "Trello's stand-in alone gives any")]
    pub fn bytes(body: &[u8]) -> Self {
        Self {
            body: body.to_vec(),
            ..Self::text(200, "")
        }
    }

    /// No answer: the connection ends without one.
    #[allow(dead_code, reason = "Trello's stand-in alone loses one")]
    pub fn lost() -> Self {
        Self::text(0, "")
    }

    /// The same answer with one more header.
    pub fn with(mut self, name: &'static str, value: &str) -> Self {
        self.headers.push((name, value.to_owned()));
        self
    }
}

/// Answers the one request of a connection.
type Serves = Arc<dyn Fn(&mut dyn Both) + Send + Sync>;

/// What a stand-in reads from and writes to.
pub trait Both: Read + Write {}

impl<Io: Read + Write> Both for Io {}

/// The stand-ins of this process, by their ports. None leaves: a stand-in is asked until the process ends.
static HERE: Mutex<BTreeMap<u16, Serves>> = Mutex::new(BTreeMap::new());

/// Listens at a port of its own, answers each connection with `serves`, and says where: `http://127.0.0.1:<port>`.
pub fn listens(serves: impl Fn(&mut dyn Both) + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let serves: Serves = Arc::new(serves);
    HERE.lock().unwrap().insert(at.port(), Arc::clone(&serves));
    // The thread ends with the test's process: a stand-in is asked until then.
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let serves = Arc::clone(&serves);
            std::thread::spawn(move || serves(&mut stream));
        }
    });
    format!("http://{at}")
}

/// A connection to the stand-in of this process at that address, if there is one.
#[allow(dead_code, reason = "the tests of the running server are another process")]
pub fn reached(address: &str, port: u16) -> Option<UnixStream> {
    if address != "127.0.0.1" {
        return None;
    }
    let serves = Arc::clone(HERE.lock().unwrap().get(&port)?);
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    std::thread::spawn(move || serves(&mut theirs));
    Some(ours)
}

/// A running stand-in.
pub struct StandIn {
    /// Where it listens: `http://127.0.0.1:<port>`.
    pub url: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl StandIn {
    /// Starts a stand-in that answers every request with what `answer` says for it.
    pub fn start(answer: impl Fn(&Asked) -> Said + Send + Sync + 'static) -> Self {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&asked);
        let url = listens(move |stream| {
            let Some(request) = read(stream) else { return };
            // Kept before it is answered: a test may look for a request that is still waiting.
            kept.lock().unwrap().push(request.clone());
            write(stream, &answer(&request));
        });
        Self { url, asked }
    }

    /// Every request asked so far, in the order they came.
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

/// What Slack answers when all is well, in a workspace with one person, `U0PERSON01` (`pat`, shown as
/// `Pat`), one channel, `C0GENERAL1` (`general`), and the bot `U0BOT00001`, whose token hears a channel's
/// threads. A post is answered with the channel it named and the timestamp `1700000000.000100`.
pub fn slack(asked: &Asked) -> Said {
    let ok = |body: Value| Said::json(200, &body);
    match asked.named().as_str() {
        "POST /api/auth.test" => ok(json!({
            "ok": true, "user_id": "U0BOT00001", "bot_id": "B0BOT00001", "team": "Example",
            "url": "https://example.slack.com/",
        }))
        .with("X-OAuth-Scopes", "chat:write,channels:history,users:read"),
        "GET /api/users.list" => ok(json!({"ok": true, "members": [
            {"id": "U0BOT00001", "name": "brigade", "is_bot": true},
            {"id": "U0PERSON01", "name": "pat",
             "profile": {"display_name": "Pat", "real_name": "Pat Example"}},
        ]})),
        "GET /api/users.info" | "GET /api/users.lookupByEmail" => ok(json!({"ok": true, "user": {
            "id": "U0PERSON01", "name": "pat", "profile": {"display_name": "Pat", "email": "pat@example.com"},
        }})),
        "GET /api/conversations.list" => ok(json!({"ok": true, "channels": [
            {"id": "C0GENERAL1", "name": "general"},
        ]})),
        "GET /api/conversations.info" => {
            ok(json!({"ok": true, "channel": {"id": "C0GENERAL1", "name": "general"}}))
        }
        "POST /api/conversations.open" => ok(json!({"ok": true, "channel": {"id": "D0PERSON01"}})),
        "POST /api/chat.postMessage" => ok(json!({
            "ok": true, "ts": "1700000000.000100", "channel": asked.json()["channel"],
        })),
        "GET /api/chat.getPermalink" => ok(json!({
            "ok": true, "permalink": "https://example.slack.com/archives/C0GENERAL1/p1700000001000200",
        })),
        "POST /api/chat.postEphemeral" | "POST /api/reactions.add" | "POST /api/conversations.join" => {
            ok(json!({"ok": true}))
        }
        _ => ok(json!({"ok": false, "error": "unknown_method"})),
    }
}

/// How many mails the stand-in providers have been asked to send, for the ids they answer.
static SENT: AtomicU32 = AtomicU32::new(0);

/// What Postmark answers when all is well: every send is taken.
pub fn postmark(asked: &Asked) -> Said {
    match asked.named().as_str() {
        "POST /email" => Said::json(
            200,
            &json!({
                "ErrorCode": 0, "Message": "OK",
                "MessageID": format!("pm-out-{}", SENT.fetch_add(1, Ordering::Relaxed)),
            }),
        ),
        _ => Said::json(404, &json!({"ErrorCode": 701, "Message": "no such endpoint"})),
    }
}

/// What Resend answers when all is well: every send is taken, and it holds no received mail.
pub fn resend(asked: &Asked) -> Said {
    match asked.named().as_str() {
        "POST /emails" => Said::json(
            200,
            &json!({"id": format!("re-out-{}", SENT.fetch_add(1, Ordering::Relaxed))}),
        ),
        _ => Said::json(404, &json!({"name": "not_found", "message": "Email not found"})),
    }
}

/// Reads one request: its head, then as many bytes of body as its `Content-Length` says.
fn read(stream: &mut dyn Both) -> Option<Asked> {
    let mut seen = Vec::new();
    let mut buffer = [0_u8; 4096];
    let head_end = loop {
        if let Some(at) = seen.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        match stream.read(&mut buffer) {
            Ok(read) if read > 0 => seen.extend_from_slice(&buffer[..read]),
            _ => return None,
        }
    };
    let head = String::from_utf8_lossy(&seen[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = seen[head_end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut buffer) {
            Ok(read) if read > 0 => body.extend_from_slice(&buffer[..read]),
            _ => return None,
        }
    }
    Some(Asked {
        method,
        target,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
        bytes: body,
    })
}

fn write(stream: &mut dyn Both, said: &Said) {
    if said.status == 0 {
        return;
    }
    let mut head = format!(
        "HTTP/1.1 {} Said\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        said.status,
        said.body.len()
    );
    for (name, value) in &said.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&said.body);
    let _ = stream.flush();
}
