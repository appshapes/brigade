//! A stand-in for S3 and for the machine that has a role, for tests: a bucket that keeps versions.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use brigade_core::hash::sha256_hex_of;

use super::{Address, Bucket, Places, runtime};
use crate::outbound::Outbound;

/// A version of a name: its number, which is 0 for one from before the bucket kept versions, and its bytes, or none for a mark that says it is deleted.
type Version = (u32, Option<Vec<u8>>);

#[derive(Default)]
struct Has {
    names: BTreeMap<String, Vec<Version>>,
    next: u32,
    /// How many passes the machine's role had, and how many were given out.
    pass: u32,
    given: u32,
    has_no_role: bool,
    /// What the role may not do, as `<method> <what the query has>`, or `<method> object` for the files alone.
    forbidden: Vec<String>,
    /// How many of the next calls get no good answer.
    stumbles: u32,
    /// How many calls get a good one before those.
    before: u32,
    /// Whether the next file that is written gets no answer, though it is taken.
    is_lost: bool,
    /// After how many more files none is taken.
    takes: Option<u32>,
    /// Whether it keeps no versions, not yet or not any more.
    keeps_one: bool,
    /// Whether the role may list every name of the bucket, and not those under its prefix alone, as the operator's page has it.
    lists_all: bool,
    /// How many of the next files break off in the middle.
    breaks: u32,
}

/// How a version is called.
fn called(number: u32) -> String {
    if number == 0 {
        "null".to_owned()
    } else {
        format!("v{number}")
    }
}

pub struct StandIn {
    has: Arc<Mutex<Has>>,
    at: String,
}

struct Asked {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

type Answered = (u16, Vec<(&'static str, String)>, Vec<u8>);

fn plain(text: &str) -> String {
    let (mut out, mut rest) = (Vec::new(), text.as_bytes());
    while let Some((first, after)) = rest.split_first() {
        let digits = after.get(..2).filter(|_| *first == b'%');
        let byte = digits.and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok());
        out.push(byte.unwrap_or(*first));
        rest = if byte.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(out).unwrap()
}

fn read(stream: &mut TcpStream) -> Option<Asked> {
    let (mut head, mut byte) = (Vec::new(), [0]);
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let headers: BTreeMap<_, _> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let long = headers
        .get("content-length")
        .map_or(0, |long| long.parse().unwrap());
    let mut body = vec![0; long];
    stream.read_exact(&mut body).ok()?;
    let query = query.split('&').filter(|one| !one.is_empty());
    Some(Asked {
        method,
        path: plain(path),
        query: query
            .map(|one| one.split_once('=').unwrap_or((one, "")))
            .map(|(name, value)| (plain(name), plain(value)))
            .collect(),
        headers,
        body,
    })
}

fn error(status: u16, code: &str) -> Answered {
    let text = format!("<?xml version=\"1.0\"?>\n<Error><Code>{code}</Code><Message>no</Message></Error>");
    (status, Vec::new(), text.into_bytes())
}

impl Has {
    fn breaks_off(&mut self) -> bool {
        let breaks = self.breaks > 0;
        self.breaks = self.breaks.saturating_sub(1);
        breaks
    }

    fn is(&self, name: &str) -> Option<&(u32, Option<Vec<u8>>)> {
        self.names.get(name)?.last().filter(|(_, bytes)| bytes.is_some())
    }

    fn machine(&mut self, asked: &Asked) -> Answered {
        let good = |text: String| (200, Vec::new(), text.into_bytes());
        if asked.path == "/latest/api/token" {
            assert_eq!(asked.method, "PUT");
            return good("the-token".to_owned());
        }
        assert_eq!(asked.headers["x-aws-ec2-metadata-token"], "the-token");
        if self.has_no_role {
            return (404, Vec::new(), Vec::new());
        }
        if asked.path.ends_with("/security-credentials/") {
            return good("the-role\n".to_owned());
        }
        assert!(asked.path.ends_with("/security-credentials/the-role"));
        self.given += 1;
        let ends = crate::note::now().plus_seconds(6 * 3600).rfc3339();
        good(format!(
            r#"{{"Code":"Success","Type":"AWS-HMAC","AccessKeyId":"key-{0}","SecretAccessKey":"secret","Token":"token-{0}","Expiration":"{ends}"}}"#,
            self.pass
        ))
    }

    fn list(&self, asked: &Asked) -> Answered {
        let prefix = &asked.query["prefix"];
        if !self.lists_all && !prefix.contains('/') {
            return error(403, "AccessDenied");
        }
        let after = asked.query.get("continuation-token").cloned().unwrap_or_default();
        let mut parts: Vec<(String, String)> = Vec::new();
        for name in self.names.keys().filter(|name| name.starts_with(prefix.as_str())) {
            let Some((_, Some(bytes))) = self.is(name) else {
                continue;
            };
            let rest = &name[prefix.len()..];
            let part = rest.find('/').filter(|_| asked.query.contains_key("delimiter"));
            let one = match part {
                Some(at) => {
                    let part = &name[..=prefix.len() + at];
                    (
                        part.to_owned(),
                        format!("<CommonPrefixes><Prefix>{part}</Prefix></CommonPrefixes>"),
                    )
                }
                None => (
                    name.clone(),
                    format!(
                        "<Contents><Key>{name}</Key><ETag>&quot;e&quot;</ETag><Size>{}</Size></Contents>",
                        bytes.len()
                    ),
                ),
            };
            if one.0 > after && parts.last() != Some(&one) {
                parts.push(one);
            }
        }
        let more = parts.len() > 2;
        parts.truncate(2);
        let mut text =
            format!("<ListBucketResult><Prefix>{prefix}</Prefix><IsTruncated>{more}</IsTruncated>");
        if more {
            text += &format!("<NextContinuationToken>{}</NextContinuationToken>", parts[1].0);
        }
        text.extend(parts.into_iter().map(|(_, part)| part));
        (200, Vec::new(), (text + "</ListBucketResult>").into_bytes())
    }

    fn answer(&mut self, asked: &Asked) -> Answered {
        if asked.path.starts_with("/latest/") {
            return self.machine(asked);
        }
        if self.before > 0 {
            self.before -= 1;
        } else if self.stumbles > 0 {
            self.stumbles -= 1;
            return error(503, "SlowDown");
        }
        if asked.headers["x-amz-security-token"] != format!("token-{}", self.pass) {
            return error(400, "ExpiredToken");
        }
        let is_forbidden = |what: &String| {
            let (method, query) = what.split_once(' ').unwrap_or((what, ""));
            // Who may not read a thing may not ask for its head either, which is the same right.
            let is_it = method == asked.method || (what == "GET" && asked.method == "HEAD");
            let is_object = query == "object" && asked.path != "/";
            is_it && (query.is_empty() || is_object || asked.query.contains_key(query))
        };
        if self.forbidden.iter().any(is_forbidden) {
            return error(403, "AccessDenied");
        }
        if asked.headers["x-amz-content-sha256"] != sha256_hex_of(&asked.body) {
            return error(400, "XAmzContentSHA256Mismatch");
        }
        let name = asked.path[1..].to_owned();
        match asked.method.as_str() {
            "GET" if name.is_empty() => self.list(asked),
            "GET" | "HEAD" => match self.is(&name) {
                Some((version, Some(bytes))) => {
                    let version = vec![("x-amz-version-id", called(*version))];
                    (200, version, bytes.clone())
                }
                // The harder one of two answers. S3 gave 404 to a role that may list a part of the names alone, and is reported to give this.
                _ if !self.lists_all => error(403, "AccessDenied"),
                _ => error(404, "NoSuchKey"),
            },
            "PUT" if !asked.headers.contains_key("content-length") => error(411, "MissingContentLength"),
            "PUT" => {
                if asked.headers.contains_key("if-none-match") && self.is(&name).is_some() {
                    return error(412, "PreconditionFailed");
                }
                let is_file = asked.headers.contains_key("if-none-match");
                if let Some(takes) = self.takes.as_mut().filter(|_| is_file) {
                    if *takes == 0 {
                        return error(403, "AccessDenied");
                    }
                    *takes -= 1;
                }
                self.next += 1;
                let number = if self.keeps_one { 0 } else { self.next };
                let version = (number, Some(asked.body.clone()));
                let versions = self.names.entry(name).or_default();
                versions.retain(|(one, _)| *one != 0 || number != 0);
                versions.push(version);
                if is_file && std::mem::take(&mut self.is_lost) {
                    return error(500, "InternalError");
                }
                // It does not say so of one that is no version.
                let version = (number != 0).then(|| ("x-amz-version-id", called(number)));
                (200, version.into_iter().collect(), Vec::new())
            }
            "DELETE" => {
                let versions = self.names.entry(name.clone()).or_default();
                if let Some(version) = asked.query.get("versionId") {
                    versions.retain(|(number, _)| called(*number) != *version);
                } else {
                    self.next += 1;
                    versions.push((self.next, None));
                }
                if versions.is_empty() {
                    self.names.remove(&name);
                }
                (204, Vec::new(), Vec::new())
            }
            _ => error(405, "MethodNotAllowed"),
        }
    }
}

impl StandIn {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let has = Arc::new(Mutex::new(Has::default()));
        let of_all = Arc::clone(&has);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let has = Arc::clone(&of_all);
                std::thread::spawn(move || {
                    let Some(asked) = read(&mut stream) else { return };
                    let (status, headers, body) = has.lock().unwrap().answer(&asked);
                    let is_broken =
                        asked.method == "GET" && body.len() > 1000 && has.lock().unwrap().breaks_off();
                    let headers: String = headers
                        .iter()
                        .map(|(name, value)| format!("{name}: {value}\r\n"))
                        .collect();
                    let long = body.len();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} So\r\ncontent-length: {long}\r\n{headers}\r\n"
                    );
                    if asked.method != "HEAD" {
                        let sent = if is_broken { body.len() / 2 } else { body.len() };
                        let _ = stream.write_all(&body[..sent]);
                    }
                });
            }
        });
        Self { has, at }
    }

    /// The bucket, for a server that keeps its files under this prefix.
    pub fn bucket(&self, prefix: &str) -> Bucket {
        Bucket {
            address: Address {
                bucket: "stand-in".to_owned(),
                prefix: prefix.to_owned(),
            },
            region: "us-east-1".to_owned(),
            places: Places {
                bucket: self.at.clone(),
                machine: self.at.clone(),
            },
            out: Outbound::new(),
            pass: Mutex::default(),
            away: Mutex::default(),
            // The next call of a test asks again.
            away_for: Duration::ZERO,
            is_hurried: AtomicBool::new(false),
            runtime: Some(runtime().unwrap()),
        }
    }

    fn has(&self) -> MutexGuard<'_, Has> {
        self.has.lock().unwrap()
    }

    pub fn versions(&self, name: &str) -> usize {
        let has = self.has();
        let versions = has.names.get(name).into_iter().flatten();
        versions.filter(|(_, bytes)| bytes.is_some()).count()
    }

    pub fn forbid(&self, what: &str) {
        self.has().forbidden.push(what.to_owned());
    }

    /// Lets the role do everything again.
    pub fn allow(&self) {
        let mut has = self.has();
        (has.forbidden, has.takes) = (Vec::new(), None);
    }

    /// Takes the next file, and answers as if it had not.
    pub fn lose_the_next(&self) {
        self.has().is_lost = true;
    }

    /// Takes so many files, and no more.
    pub fn lose_after(&self, takes: u32) {
        self.has().takes = Some(takes);
    }

    /// Every name that something has.
    pub fn names(&self) -> Vec<String> {
        let has = self.has();
        let names = has.names.keys().filter(|name| has.is(name).is_some());
        names.cloned().collect()
    }

    /// Whether it writes over what is there, as a bucket does before it is told to keep versions.
    pub fn keep_one(&self, keeps_one: bool) {
        self.has().keeps_one = keeps_one;
    }

    pub fn end_the_pass(&self) {
        self.has().pass += 1;
    }

    /// How often the pass was given out.
    pub fn passes(&self) -> u32 {
        self.has().given
    }

    pub fn break_off(&self, times: u32) {
        self.has().breaks = times;
    }

    pub fn list_all(&self) {
        self.has().lists_all = true;
    }

    pub fn stumble(&self, times: u32) {
        let mut has = self.has();
        (has.stumbles, has.before) = (times, 0);
    }

    /// Answers so many calls, and then none.
    pub fn stumble_after(&self, calls: u32) {
        let mut has = self.has();
        (has.stumbles, has.before) = (u32::MAX, calls);
    }

    pub fn take_the_role(&self) {
        self.has().has_no_role = true;
    }
}
