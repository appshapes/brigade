//! A bucket of S3, reached with the pass of the machine's role: what the store of the files wants of one and no more.
//!
//! No key is ever set: the machine is asked for its role's pass, which AWS renews. The calls are for a thread that may wait, and not
//! for one that serves requests: they have a small runtime of their own, on which a file is also read as it is sent.

mod sign;
#[cfg(test)]
pub mod standin;

use std::fs::File;
use std::os::unix::fs::FileExt as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant;
use brigade_core::hash::sha256_hex;
use brigade_gateway::HttpRequest;
use hyper::body::Bytes;
use serde::Deserialize;
use tokio::runtime::Runtime;

use self::sign::{Pass, Signed};
use crate::note::now;
use crate::outbound::{Answer, Lost, OF_THE_MACHINE, Outbound, Sent, Takes};

/// How long a call may take that brings no file, and the slowest that a file may go at, in bytes a second.
const CALL_TIMEOUT: Duration = Duration::from_secs(20);
const SLOWEST: u64 = 500_000;

/// How often a call is made that S3 had no answer for, and how long is waited before the second time; twice that before the third.
const TRIES: u32 = 3;
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 400 });

/// For how long nothing is asked of S3 once it had no answer for a call: whoever opens a page full of pictures waits once then, and not
/// for each.
const AWAY: Duration = Duration::from_secs(10);

/// How long a start waits for an answer that it can do without.
const SOON: Duration = Duration::from_secs(5);

/// How long before its end a pass is asked for anew: AWS has the next one at least five minutes before.
const RENEWED_BEFORE_MS: i64 = 4 * 60 * 1000;

/// The most of an answer that is no file: a listing of 1,000 names is far below it.
const MOST_OF_AN_ANSWER: usize = 4 << 20;

/// The header that says which version an answer is about.
const VERSION: &str = "x-amz-version-id";

/// Where the files are kept: a bucket, and what the names there begin with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub bucket: String,
    /// With no `/` at its end; empty for the bucket itself.
    pub prefix: String,
}

impl std::fmt::Display for Address {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let slash = if self.prefix.is_empty() { "" } else { "/" };
        write!(to, "s3://{}{slash}{}", self.bucket, self.prefix)
    }
}

impl Address {
    /// An address as an operator writes it, `s3://<bucket>/<prefix>`.
    ///
    /// # Errors
    /// What is wrong with it.
    pub fn read(text: &str) -> Result<Self, String> {
        let (bucket, prefix) = text
            .strip_prefix("s3://")
            .map(|rest| rest.split_once('/').unwrap_or((rest, "")))
            .ok_or("an S3 bucket is written s3://<bucket>/<prefix>")?;
        // With a dot in it, no certificate of S3's is for its name.
        let named = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if !(3..=63).contains(&bucket.len()) || !bucket.chars().all(named) {
            return Err(format!(
                "{bucket:?} is not a bucket this server can use: its name has 3 to 63 small letters, digits and hyphens"
            ));
        }
        let prefix = prefix.strip_suffix('/').unwrap_or(prefix);
        let said = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        let is_part = |part: &str| !matches!(part, "" | "." | "..") && part.chars().all(said);
        if prefix.len() > 200 || (!prefix.is_empty() && !prefix.split('/').all(is_part)) {
            return Err(format!(
                "{prefix:?} is not a prefix this server can use: it has letters, digits, hyphens, underscores and dots, in parts \
                 with one / between them"
            ));
        }
        Ok(Self {
            bucket: bucket.to_owned(),
            prefix: prefix.to_owned(),
        })
    }

    fn key(&self, name: &str) -> String {
        if self.prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.prefix)
        }
    }
}

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// There is nothing of that name.
    NotThere,
    /// Something of that name is there already.
    IsThere,
    /// S3 does not let the role do it.
    NotAllowed(String),
    /// Everything else, in a sentence for the log or the operator. It has the bucket's name and nothing of a file's.
    Other(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotThere => to.write_str("S3 has nothing of that name"),
            Self::IsThere => to.write_str("S3 has something of that name already"),
            Self::NotAllowed(why) | Self::Other(why) => to.write_str(why),
        }
    }
}

/// What a listing says of one thing in the bucket: its name without the prefix, and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub size: u64,
}

/// Where S3 and the machine are asked: other places in a test.
#[derive(Clone, Debug)]
struct Places {
    /// The bucket's own address, `https://<host>`.
    bucket: String,
    machine: String,
}

/// What a role's pass is told as.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Told {
    access_key_id: String,
    secret_access_key: String,
    token: String,
    expiration: String,
}

pub struct Bucket {
    pub address: Address,
    region: String,
    places: Places,
    out: Outbound,
    /// The machine's pass, and when it ends, in milliseconds.
    pass: Mutex<Option<(Pass, i64)>>,
    /// Until when S3 is taken for away, and why.
    away: Mutex<Option<(std::time::Instant, String)>>,
    away_for: Duration,
    /// None only while it is dropped.
    runtime: Option<Runtime>,
}

impl Drop for Bucket {
    fn drop(&mut self) {
        // One that waits for its end cannot be dropped where requests are served.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// What a call asks for.
#[derive(Default)]
struct Call<'a> {
    method: &'static str,
    /// The name, with the prefix; empty for the bucket itself.
    key: String,
    /// Encoded, its members in the order of their names.
    query: String,
    headers: Vec<(&'static str, String)>,
    /// A small body, or a file with its size; and the hash of either, in hexadecimal digits.
    text: Option<&'a str>,
    file: Option<(&'a Arc<File>, u64)>,
    hash: Option<&'a str>,
}

/// Writes what comes to a file. The runtime of a bucket does nothing but this, so it may wait for the disk.
struct Into<'a> {
    to: &'a File,
    came: u64,
}

impl Takes for Into<'_> {
    type Refused = std::io::Error;

    async fn takes(&mut self, bytes: Bytes) -> std::io::Result<()> {
        self.to.write_all_at(&bytes, self.came)?;
        self.came += bytes.len() as u64;
        Ok(())
    }
}

impl Bucket {
    /// The bucket at an address, in the region that is `known`, or in the one that S3 says. Whether the role may use it is not asked here.
    ///
    /// # Errors
    /// A sentence for the operator.
    pub fn at(address: Address, known: Option<String>) -> Result<Self, String> {
        let runtime = runtime()?;
        let out = Outbound::new().asking_the_machine();
        let region = match known {
            Some(region) => region,
            None => runtime.block_on(Self::asked_region(&address, &out))?,
        };
        let places = Places {
            bucket: format!("https://{}.s3.{region}.amazonaws.com", address.bucket),
            machine: format!("http://{OF_THE_MACHINE}"),
        };
        Ok(Self {
            address,
            region,
            places,
            out,
            pass: Mutex::default(),
            away: Mutex::default(),
            away_for: AWAY,
            runtime: Some(runtime),
        })
    }

    /// In which region a bucket is. S3 says it in every one, also of a bucket in another, and to whoever asks. The machine's own is asked
    /// where the machine says which that is: a machine whose way to S3 is a gateway endpoint reaches no other.
    async fn asked_region(address: &Address, out: &Outbound) -> Result<String, String> {
        let machine = format!("http://{OF_THE_MACHINE}");
        let near = of_the_machine(out, &machine, "/latest/meta-data/placement/region").await;
        let near = near.ok().filter(|region| is_region(region));
        let asked = HttpRequest {
            method: "HEAD",
            url: format!(
                "https://s3.{}.amazonaws.com/{}",
                near.as_deref().unwrap_or("us-east-1"),
                address.bucket
            ),
            headers: Vec::new(),
            body: None,
        };
        let told = async {
            let mut tries = 1;
            loop {
                match out.bytes(&asked, None, MOST_OF_AN_ANSWER, CALL_TIMEOUT).await {
                    Ok(answer) if answer.status < 500 => return Ok(answer),
                    Ok(answer) if tries >= TRIES => return Err(format!("it answered {}", answer.status)),
                    Err(none) if tries >= TRIES => return Err(none.why),
                    _ => tokio::time::sleep(WAIT * tries).await,
                }
                tries += 1;
            }
        };
        let answer = told
            .await
            .map_err(|why| format!("S3 could not be asked where the bucket is: {why}"))?;
        match (answer.status, answer.header("x-amz-bucket-region")) {
            (_, Some(region)) if is_region(region) => Ok(region.to_owned()),
            (404, _) => Err(format!("there is no bucket {} at S3", address.bucket)),
            (status, _) => Err(format!(
                "S3 did not say where the bucket is (it answered {status})"
            )),
        }
    }

    pub fn region(&self) -> &str {
        &self.region
    }

    fn wait<T>(&self, call: impl Future<Output = T>) -> T {
        let runtime = self
            .runtime
            .as_ref()
            .expect("a bucket has its runtime until it is dropped");
        runtime.block_on(call)
    }

    /// The pass to sign with: the one that is known until shortly before its end.
    async fn pass(&self, is_new_wanted: bool) -> Result<Pass, Failed> {
        let known = self.pass.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let now_ms = now().0 / 1_000_000;
        if let Some((pass, ends)) = &known
            && !is_new_wanted
            && now_ms < ends - RENEWED_BEFORE_MS
        {
            return Ok(pass.clone());
        }
        let asked = async {
            let path = "/latest/meta-data/iam/security-credentials/";
            let machine = &self.places.machine;
            let role = of_the_machine(&self.out, machine, path).await?;
            let role = role.lines().next().unwrap_or_default().to_owned();
            of_the_machine(&self.out, machine, &format!("{path}{role}")).await
        };
        let told = match (asked.await, known) {
            (Ok(told), _) => told,
            // The one that is known holds a while yet.
            (Err(_), Some((pass, ends))) if !is_new_wanted && now_ms < ends => return Ok(pass),
            (Err(error), _) => return Err(error),
        };
        let unread = || Failed::Other("the machine's answer has no pass of a role in it".to_owned());
        let told: Told = serde_json::from_str(&told).map_err(|_| unread())?;
        let ends = Instant::parse(&told.expiration).ok_or_else(unread)?.millis();
        let pass = Pass {
            key_id: told.access_key_id,
            secret: told.secret_access_key,
            token: Some(told.token),
        };
        *self.pass.lock().unwrap_or_else(PoisonError::into_inner) = Some((pass.clone(), ends));
        Ok(pass)
    }

    /// Refuses at once while S3 is taken for away.
    fn is_there(&self) -> Result<(), Failed> {
        let away = self.away.lock().unwrap_or_else(PoisonError::into_inner);
        match &*away {
            Some((until, why)) if std::time::Instant::now() < *until => Err(Failed::Other(why.clone())),
            _ => Ok(()),
        }
    }

    /// Notes that S3 had no answer for a call, or the machine none for its pass.
    fn had_none(&self, failed: Failed) -> Failed {
        if let Failed::Other(why) = &failed {
            let until = std::time::Instant::now() + self.away_for;
            *self.away.lock().unwrap_or_else(PoisonError::into_inner) = Some((until, why.clone()));
        }
        failed
    }

    /// The request of a call, signed.
    async fn signed(&self, call: &Call<'_>, is_new_wanted: bool) -> Result<HttpRequest, Failed> {
        let pass = self.pass(is_new_wanted).await?;
        let path = format!("/{}", sign::encoded(&call.key, true));
        let host = self.places.bucket.split_once("://").map_or("", |(_, host)| host);
        let nothing = sha256_hex(call.text.unwrap_or_default());
        let request = Signed {
            method: call.method,
            host,
            path: &path,
            query: &call.query,
            body: call.hash.unwrap_or(&nothing),
        };
        let headers = sign::headers(&request, call.headers.clone(), &self.region, &pass, now());
        let question = if call.query.is_empty() { "" } else { "?" };
        Ok(HttpRequest {
            method: call.method,
            url: format!("{}{path}{question}{}", self.places.bucket, call.query),
            headers,
            body: call.text.map(str::to_owned),
        })
    }

    /// Makes a call until it has an answer that stays: a pass that ended is asked for anew, and what S3 could not do just now is asked
    /// again. Every call here can be made twice.
    async fn made(&self, call: &Call<'_>) -> Result<Answer, Failed> {
        self.is_there()?;
        let (mut tries, mut is_new_wanted) = (0, false);
        let size = call.file.map_or(0, |(_, size)| size);
        let within = CALL_TIMEOUT + Duration::from_secs(size / SLOWEST);
        loop {
            tries += 1;
            let request = self.signed(call, is_new_wanted).await;
            let request = request.map_err(|failed| self.had_none(failed))?;
            let file = call.file.map(|(file, size)| Sent::new(Arc::clone(file), size));
            let answer = self.out.bytes(&request, file, MOST_OF_AN_ANSWER, within).await;
            let failed = match answer {
                Ok(answer) if answer.status < 300 => return Ok(answer),
                Ok(answer) => {
                    let failed = refused(&answer);
                    // The answer to a HEAD has no body that says so.
                    let is_ended =
                        is_code(&answer, "ExpiredToken") || (call.method, answer.status) == ("HEAD", 400);
                    // Two that want one name at once are told apart by S3 with a 409: the next try finds what is there.
                    let is_passing = answer.status >= 500 || matches!(answer.status, 409 | 429);
                    if is_ended && !is_new_wanted {
                        is_new_wanted = true;
                    } else if !is_passing {
                        return Err(failed);
                    }
                    failed
                }
                Err(none) => Failed::Other(none.why),
            };
            if tries >= TRIES {
                return Err(self.had_none(failed));
            }
            tokio::time::sleep(WAIT * tries).await;
        }
    }

    /// What a refusal to read a name means. To a role that may list the names under the prefix alone S3 does not say that it has nothing of
    /// a name: it refuses, as it does for a role that may not read. So the listing of that name is asked.
    async fn or_absent(
        &self,
        key: &str,
        failed: Failed,
        ask: impl AsyncFn(&Call<'_>) -> Result<Answer, Failed>,
    ) -> Failed {
        if !matches!(failed, Failed::NotAllowed(_)) {
            return failed;
        }
        let listing = Call {
            method: "GET",
            // The name itself comes before every longer one.
            query: format!("list-type=2&max-keys=1&prefix={}", sign::encoded(key, false)),
            ..Call::default()
        };
        match ask(&listing).await {
            Ok(answer) if first(&String::from_utf8_lossy(&answer.body), "Key") != Some(key) => {
                Failed::NotThere
            }
            _ => failed,
        }
    }

    /// Asks for what has a name.
    async fn asked(
        &self,
        method: &'static str,
        key: &str,
        ask: impl AsyncFn(&Call<'_>) -> Result<Answer, Failed>,
    ) -> Result<Answer, Failed> {
        let call = Call {
            method,
            key: key.to_owned(),
            ..Call::default()
        };
        match ask(&call).await {
            Ok(answer) => Ok(answer),
            Err(failed) => Err(self.or_absent(key, failed, ask).await),
        }
    }

    /// Everything whose name begins with `within`, or, with `is_by_part`, the parts up to the next `/` that names have there.
    ///
    /// # Errors
    /// [`Failed`].
    pub fn list(&self, within: &str, is_by_part: bool) -> Result<Vec<Listed>, Failed> {
        let prefix = self.address.key(within);
        let mut all = Vec::new();
        let mut next: Option<String> = None;
        loop {
            // In the order of their names.
            let mut query = String::new();
            if let Some(next) = &next {
                query += &format!("continuation-token={}&", sign::encoded(next, false));
            }
            if is_by_part {
                query += "delimiter=%2F&";
            }
            query += &format!("list-type=2&prefix={}", sign::encoded(&prefix, false));
            let call = Call {
                method: "GET",
                query,
                ..Call::default()
            };
            let answer = self.wait(self.made(&call))?;
            let text = String::from_utf8_lossy(&answer.body);
            let long = prefix.len() - within.len();
            let mut name = |key: Option<&str>, size: Option<&str>| {
                let name = key.and_then(|key| key.get(long..)).map(str::to_owned);
                if let Some(name) = name {
                    let size = size.and_then(|size| size.parse().ok()).unwrap_or_default();
                    all.push(Listed { name, size });
                }
            };
            for one in every(&text, "Contents") {
                name(first(one, "Key"), first(one, "Size"));
            }
            for one in every(&text, "CommonPrefixes") {
                name(first(one, "Prefix"), None);
            }
            next = first(&text, "NextContinuationToken").map(str::to_owned);
            if next.is_none() {
                return Ok(all);
            }
        }
    }

    /// Puts a file there that nothing has the name of yet. `hash` is the file's own, in hexadecimal digits: S3 takes nothing else.
    ///
    /// # Errors
    /// [`Failed`]; `IsThere` when something has the name.
    pub fn put(&self, name: &str, file: &Arc<File>, size: u64, hash: &str) -> Result<(), Failed> {
        let call = Call {
            method: "PUT",
            key: self.address.key(name),
            headers: vec![("if-none-match", "*".to_owned())],
            file: Some((file, size)),
            hash: Some(hash),
            ..Call::default()
        };
        self.wait(self.made(&call)).map(|_| ())
    }

    /// Writes a small text in the place of the one that is there. No version of that one is kept.
    ///
    /// # Errors
    /// [`Failed`].
    pub fn write(&self, name: &str, text: &str) -> Result<(), Failed> {
        let key = self.address.key(name);
        let before = self.version(&key)?;
        let answer = self.put_text(name, text)?;
        // A bucket that keeps versions no longer calls every new one `null`, or does not say what it calls it: that one is written over
        // the one before of that name.
        let is = answer.header(VERSION).unwrap_or("null");
        match before.flatten().filter(|before| before != is) {
            Some(before) => match self.delete_one(&key, Some(&before)) {
                Err(Failed::NotAllowed(_)) => Ok(()),
                deleted => deleted,
            },
            None => Ok(()),
        }
    }

    /// Puts a small text there, whatever was there before.
    ///
    /// # Errors
    /// [`Failed`].
    pub fn put_text(&self, name: &str, text: &str) -> Result<Answer, Failed> {
        let call = Call {
            method: "PUT",
            key: self.address.key(name),
            text: Some(text),
            ..Call::default()
        };
        self.wait(self.made(&call))
    }

    /// The version of what has a name, which only a bucket that keeps them says; or none when nothing has it.
    fn version(&self, key: &str) -> Result<Option<Option<String>>, Failed> {
        match self.wait(self.asked("HEAD", key, async |call| self.made(call).await)) {
            Ok(answer) => Ok(Some(answer.header(VERSION).map(str::to_owned))),
            Err(Failed::NotThere) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Deletes a version, or, with none, what is there now.
    fn delete_one(&self, key: &str, version: Option<&str>) -> Result<(), Failed> {
        let query = version.map(|version| format!("versionId={}", sign::encoded(version, false)));
        let call = Call {
            method: "DELETE",
            key: key.to_owned(),
            query: query.unwrap_or_default(),
            ..Call::default()
        };
        self.wait(self.made(&call)).map(|_| ())
    }

    /// A small text.
    ///
    /// # Errors
    /// [`Failed`].
    pub fn text(&self, name: &str) -> Result<String, Failed> {
        let key = self.address.key(name);
        let answer = self.wait(self.asked("GET", &key, async |call| self.made(call).await))?;
        Ok(String::from_utf8_lossy(&answer.body).into_owned())
    }

    /// [`Self::text`] for a start, which can do without: asked once, and waited for shortly.
    ///
    /// # Errors
    /// [`Failed`].
    pub fn text_soon(&self, name: &str) -> Result<String, Failed> {
        let once = async |call: &Call<'_>| {
            let request = self.signed(call, false).await?;
            let answer = self.out.bytes(&request, None, MOST_OF_AN_ANSWER, SOON).await;
            let answer = answer.map_err(|none| Failed::Other(none.why))?;
            if answer.status < 300 {
                Ok(answer)
            } else {
                Err(refused(&answer))
            }
        };
        let answer = self.wait(self.asked("GET", &self.address.key(name), once))?;
        Ok(String::from_utf8_lossy(&answer.body).into_owned())
    }

    /// Brings a file of at most `most` bytes into `to`, which has nothing else in it then. One that broke off is begun again.
    ///
    /// # Errors
    /// [`Failed`]; what is in `to` then is no whole file.
    pub fn fetch(&self, name: &str, most: u64, to: &File) -> Result<(), Failed> {
        let call = Call {
            method: "GET",
            key: self.address.key(name),
            ..Call::default()
        };
        let unwritten = |error| Failed::Other(format!("a file could not be written: {error}"));
        self.is_there()?;
        self.wait(async {
            let (mut tries, mut is_new_wanted) = (0, false);
            loop {
                tries += 1;
                let request = self.signed(&call, is_new_wanted).await;
                let request = request.map_err(|failed| self.had_none(failed))?;
                to.set_len(0).map_err(unwritten)?;
                let mut into = Into { to, came: 0 };
                let (failed, is_final) = match self.out.fetch(&request, most, &mut into).await {
                    Ok(Err(error)) => return Err(unwritten(error)),
                    // Whoever waited that long does not wait once more.
                    Err(none) => (Failed::Other(none.why), none.lost != Lost::Broken),
                    Ok(Ok(reply)) if reply.status == 200 => return Ok(()),
                    Ok(Ok(reply)) => {
                        // The body of such an answer is not read: a 400 is a pass that ended, or nothing that a new one mends.
                        is_new_wanted = reply.status == 400;
                        let failed = refused(&Answer {
                            status: reply.status,
                            headers: Vec::new(),
                            body: Bytes::new(),
                        });
                        if reply.status != 400 && reply.status < 500 {
                            return Err(self
                                .or_absent(&call.key, failed, async |call| self.made(call).await)
                                .await);
                        }
                        (failed, false)
                    }
                };
                if is_final || tries >= TRIES {
                    // An S3 that gave a part of the file, or that refuses the pass, is not away.
                    return Err(if into.came > 0 || is_new_wanted {
                        failed
                    } else {
                        self.had_none(failed)
                    });
                }
                tokio::time::sleep(WAIT * tries).await;
            }
        })
    }

    /// Deletes what has a name. In a bucket that keeps versions, those are its versions: without them the bytes would stay. Says whether they
    /// are gone: a role that may delete, and no version, only hides them.
    ///
    /// # Errors
    /// [`Failed`]; nothing of that name is none.
    pub fn delete(&self, name: &str) -> Result<bool, Failed> {
        let key = self.address.key(name);
        // The one before a version that is deleted is there again.
        while let Some(version) = self.version(&key)? {
            let Some(version) = version else {
                return self.delete_one(&key, None).map(|()| true);
            };
            match self.delete_one(&key, Some(&version)) {
                Err(Failed::NotAllowed(_)) => return self.delete_one(&key, None).map(|()| false),
                deleted => deleted?,
            }
        }
        Ok(true)
    }
}

/// Asks the machine something about itself: with a token first, which a request that somebody else had it make would not have.
async fn of_the_machine(out: &Outbound, machine: &str, path: &str) -> Result<String, Failed> {
    let ask = async |method, path: &str, header| {
        let request = HttpRequest {
            method,
            url: format!("{}{path}", machine),
            headers: vec![header],
            body: None,
        };
        out.bytes(&request, None, 64 << 10, Duration::from_secs(5)).await
    };
    let ttl = ("x-aws-ec2-metadata-token-ttl-seconds", "60".to_owned());
    let said = async {
        let token = ask("PUT", "/latest/api/token", ttl).await?;
        let token = String::from_utf8_lossy(&token.body).into_owned();
        ask("GET", path, ("x-aws-ec2-metadata-token", token)).await
    };
    match said.await {
        Ok(answer) if answer.status == 200 => Ok(String::from_utf8_lossy(&answer.body).trim().to_owned()),
        Ok(answer) if answer.status == 404 => Err(Failed::NotAllowed(
            "this machine has no role: give the instance one that may use the bucket".to_owned(),
        )),
        Ok(answer) => Err(Failed::Other(format!(
            "the machine did not give the pass of its role (it answered {})",
            answer.status
        ))),
        Err(_) => Err(Failed::Other(format!(
            "{OF_THE_MACHINE} did not answer, where a machine at AWS has the pass of its role. A server in a container needs the \
             instance's http-put-response-hop-limit at 2; a machine that is not at AWS cannot use a bucket"
        ))),
    }
}

fn runtime() -> Result<Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("files")
        .enable_all()
        .build()
        .map_err(|error| format!("a runtime for the bucket could not be started: {error}"))
}

/// A region's name goes into the host that is asked: `us-east-1`.
fn is_region(name: &str) -> bool {
    let named = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    (3..=32).contains(&name.len()) && name.chars().all(named)
}

fn is_code(answer: &Answer, code: &str) -> bool {
    first(&String::from_utf8_lossy(&answer.body), "Code") == Some(code)
}

/// What an answer says that is none of the good ones.
fn refused(answer: &Answer) -> Failed {
    let text = String::from_utf8_lossy(&answer.body);
    let code = first(&text, "Code").filter(|code| code.chars().all(|c| c.is_ascii_alphanumeric()));
    let code = code.map_or_else(
        || answer.status.to_string(),
        |code| format!("{}, {code}", answer.status),
    );
    match answer.status {
        404 => Failed::NotThere,
        412 => Failed::IsThere,
        403 if is_code(answer, "RequestTimeTooSkewed") => {
            Failed::Other("S3 refuses the server because the machine's clock is wrong".to_owned())
        }
        403 => Failed::NotAllowed(format!(
            "S3 does not let the machine's role do this in the bucket ({code})"
        )),
        _ => Failed::Other(format!("S3 answered {code}")),
    }
}

/// What stands between each `<tag>` and its end in an answer of S3's. Its answers are flat, and the names that this server gives have
/// no character that is written another way there.
fn every<'a>(text: &'a str, tag: &str) -> Vec<&'a str> {
    let (begin, end) = (format!("<{tag}>"), format!("</{tag}>"));
    let parts = text.split(begin.as_str()).skip(1);
    parts
        .filter_map(|part| part.split_once(end.as_str()))
        .map(|(inner, _)| inner)
        .collect()
}

fn first<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    every(text, tag).into_iter().next()
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::standin::StandIn;
    use super::*;

    fn read(file: &File) -> Vec<u8> {
        let mut bytes = vec![0; usize::try_from(file.metadata().unwrap().len()).unwrap()];
        file.read_exact_at(&mut bytes, 0).unwrap();
        bytes
    }

    fn file(bytes: &[u8]) -> (Arc<File>, u64, String) {
        let mut file = tempfile();
        file.write_all(bytes).unwrap();
        (
            Arc::new(file),
            bytes.len() as u64,
            brigade_core::hash::sha256_hex_of(bytes),
        )
    }

    /// A file with no name, which is gone with the test.
    fn tempfile() -> File {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("brigade-bucket-{}-{next}", std::process::id()));
        let options = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path);
        std::fs::remove_file(&path).unwrap();
        options.unwrap()
    }

    fn names(all: &[Listed]) -> Vec<(&str, u64)> {
        all.iter().map(|one| (one.name.as_str(), one.size)).collect()
    }

    #[test]
    fn an_address_is_a_bucket_and_a_prefix() {
        let read = |text: &str| Address::read(text).map(|address| (address.bucket, address.prefix));
        let of = |bucket: &str, prefix: &str| Ok((bucket.to_owned(), prefix.to_owned()));
        assert_eq!(read("s3://team-files"), of("team-files", ""));
        assert_eq!(read("s3://team-files/"), of("team-files", ""));
        assert_eq!(
            read("s3://team-files/brigade/files/"),
            of("team-files", "brigade/files")
        );
        for not in [
            "team-files",
            "s3://",
            "s3://ab",
            "s3://Team",
            "s3://team.files",
            "s3://team/a b",
            "s3://team/a//b",
            "s3://team/../b",
        ] {
            assert!(read(not).is_err(), "{not}");
        }
        assert_eq!(
            Address::read("s3://team-files/a/").unwrap().to_string(),
            "s3://team-files/a"
        );
        assert_eq!(
            Address::read("s3://team-files/").unwrap().to_string(),
            "s3://team-files"
        );
    }

    #[test]
    fn a_file_goes_and_comes_and_its_bytes_are_gone_with_it() {
        let s3 = StandIn::start();
        let bucket = s3.bucket("files");
        let bytes: Vec<u8> = (0..300_000_u32).map(|at| (at % 251) as u8).collect();
        let (is, size, hash) = file(&bytes);
        bucket.put("team/one", &is, size, &hash).unwrap();
        // Nothing is written over, and nothing that is not what it was said to be is taken.
        assert_eq!(bucket.put("team/one", &is, size, &hash), Err(Failed::IsThere));
        let wrong = bucket.put("team/two", &is, size, &sha256_hex("another"));
        assert_eq!(
            wrong,
            Err(Failed::Other(
                "S3 answered 400, XAmzContentSHA256Mismatch".to_owned()
            ))
        );

        let came = tempfile();
        bucket.fetch("team/one", size, &came).unwrap();
        assert_eq!(read(&came), bytes);
        // One that breaks off is begun again, and S3 is not taken for away when it does each time.
        s3.break_off(2);
        bucket.fetch("team/one", size, &came).unwrap();
        assert_eq!(read(&came), bytes);
        s3.break_off(3);
        assert!(matches!(
            bucket.fetch("team/one", size, &came),
            Err(Failed::Other(_))
        ));
        assert!(bucket.away.lock().unwrap().is_none());
        // S3 says that there is nothing only to a role that may list every name.
        assert_eq!(bucket.fetch("team/two", size, &came), Err(Failed::NotThere));
        s3.list_all();
        assert_eq!(bucket.fetch("team/two", size, &came), Err(Failed::NotThere));

        bucket.write("mark", "a").unwrap();
        bucket.write("mark", "b").unwrap();
        assert_eq!(bucket.text("mark").unwrap(), "b");
        assert_eq!(bucket.text("team/two"), Err(Failed::NotThere));

        assert_eq!(bucket.delete("team/one"), Ok(true));
        assert_eq!(bucket.delete("team/one"), Ok(true));
        assert_eq!(s3.versions("files/team/one"), 0);
        // So are those from before the bucket kept versions, and an empty one is a file as well.
        let (none, _, hash_of_none) = file(b"");
        s3.keep_one(true);
        bucket.put("team/empty", &none, 0, &hash_of_none).unwrap();
        bucket.write("text", "a").unwrap();
        bucket.write("text", "b").unwrap();
        assert_eq!(s3.versions("files/text"), 1);
        s3.keep_one(false);
        bucket.write("text", "c").unwrap();
        // It keeps none any more.
        s3.keep_one(true);
        bucket.write("text", "b").unwrap();
        bucket.write("text", "c").unwrap();
        assert_eq!(
            (s3.versions("files/text"), bucket.text("text").unwrap().as_str()),
            (1, "c")
        );
        assert_eq!(
            (bucket.delete("team/empty"), bucket.delete("text")),
            (Ok(true), Ok(true))
        );
        assert_eq!(s3.versions("files/team/empty") + s3.versions("files/text"), 0);
        // A role that may not delete a version hides the file, and it is said.
        bucket.put("team/one", &is, size, &hash).unwrap();
        s3.forbid("DELETE versionId");
        assert_eq!(bucket.delete("team/one"), Ok(false));
        assert_eq!(bucket.text("team/one"), Err(Failed::NotThere));
        assert_eq!(s3.versions("files/team/one"), 1);
    }

    #[test]
    fn a_listing_is_read_to_its_end_and_by_its_parts() {
        let s3 = StandIn::start();
        let bucket = s3.bucket("files");
        for name in ["mark", "a/1", "a/2", "a/3", "b/1", "a0/1"] {
            bucket.write(name, name).unwrap();
        }
        s3.bucket("files-of-another").write("a/9", "").unwrap();
        // The stand-in gives two at a time.
        let all = bucket.list("a/", false).unwrap();
        assert_eq!(names(&all), [("a/1", 3), ("a/2", 3), ("a/3", 3)]);
        let parts = bucket.list("", true).unwrap();
        let mut parts = names(&parts);
        parts.sort_unstable();
        assert_eq!(parts, [("a/", 0), ("a0/", 0), ("b/", 0), ("mark", 4)]);
        assert_eq!(bucket.list("c/", false), Ok(Vec::new()));
        assert_eq!(s3.bucket("").list("files/a/", false).unwrap().len(), 3);
    }

    #[test]
    fn a_pass_that_ended_is_asked_for_anew_and_a_stumble_is_passed_over() {
        let s3 = StandIn::start();
        let bucket = s3.bucket("files");
        bucket.write("a", "1").unwrap();
        bucket.write("b", "2").unwrap();
        assert_eq!(s3.passes(), 1);
        // The machine has another by now, and S3 takes the old one no more.
        s3.end_the_pass();
        assert_eq!(bucket.text("a").unwrap(), "1");
        s3.end_the_pass();
        let came = tempfile();
        bucket.fetch("b", 9, &came).unwrap();
        assert_eq!((read(&came).as_slice(), s3.passes()), (&b"2"[..], 3));

        s3.stumble(2);
        assert_eq!(bucket.text("a").unwrap(), "1");
        s3.stumble(3);
        assert_eq!(
            bucket.text("a"),
            Err(Failed::Other("S3 answered 503, SlowDown".to_owned()))
        );
        s3.forbid("GET");
        let Err(Failed::NotAllowed(why)) = bucket.text("a") else {
            panic!("allowed");
        };
        assert!(why.ends_with("(403, AccessDenied)"), "{why}");
    }

    /// While S3 is taken for away nothing waits for it, and what S3 refuses is not taken for that.
    #[test]
    fn one_call_waits_for_an_s3_that_is_away_and_the_next_ones_do_not() {
        let s3 = StandIn::start();
        let mut bucket = s3.bucket("files");
        bucket.away_for = Duration::from_secs(3600);
        bucket.write("a", "1").unwrap();
        assert_eq!(bucket.text("b"), Err(Failed::NotThere));
        s3.forbid("GET");
        assert!(matches!(bucket.text("a"), Err(Failed::NotAllowed(_))));
        s3.allow();
        assert_eq!(bucket.text("a").unwrap(), "1");
        s3.stumble(3);
        let none = Failed::Other("S3 answered 503, SlowDown".to_owned());
        assert_eq!(bucket.text("a"), Err(none.clone()));
        // S3 is well again, and is not asked yet.
        assert_eq!(bucket.text("a"), Err(none.clone()));
        assert_eq!(bucket.fetch("a", 9, &tempfile()), Err(none));
        *bucket.away.lock().unwrap() = None;
        assert_eq!(bucket.text("a").unwrap(), "1");
    }

    #[test]
    fn a_machine_with_no_role_is_told_what_to_do() {
        let s3 = StandIn::start();
        s3.take_the_role();
        let Err(Failed::NotAllowed(why)) = s3.bucket("files").text("a") else {
            panic!("allowed");
        };
        assert!(why.contains("this machine has no role"), "{why}");
    }
}
