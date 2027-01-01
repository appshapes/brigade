//! The files on work items, as the app adds and opens them.
//!
//! A file comes up in pieces, each a request of its own that can be sent again, and is on a work item only once an act of the
//! app's names it. It goes out to whoever may read the board, for as long as some work item has it.
//!
//! What a file is given out as is decided by its bytes and never by its name or by what the board says of it. Every answer to a
//! request for one goes through [`answered`], the refusals too: no address lacks what another has.

use std::collections::BTreeSet;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use brigade_board::act::Act;
use brigade_board::files::{MAX_FILES_IN_CHANGE, said_gone_for_good};
use brigade_core::board::{FILE_MISSING_PATH, FILE_PUSH_PATH, NOT_YOURS};
use brigade_core::json::Document;
use brigade_core::trials::FILES;
use brigade_core::{Code, Error, Timestamp};
use http_body_util::{Either, Full};
use hyper::Response;
use hyper::body::{Body, Bytes, Frame, SizeHint};
use hyper::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, HeaderMap, HeaderName,
    REFERRER_POLICY, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS,
};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::time::Instant;

use super::board::Question;
use super::{App, Asked, asked_for, browser, file, head, is_uuid, words};
use crate::engine::{BoardAsk, Client, MemberAsk};
use crate::note::{note, now};
use crate::store::{Came, MAX_PIECE, Marked, Opened, Piece, Sender, Store};

/// What an answer of the server's has in it: a text or a page, or a file that is read as it goes out.
pub type Answered = Either<Full<Bytes>, Going>;

/// The policy of a file that is opened by its address alone: it may load nothing and run nothing.
const ALONE: &str = "default-src 'none'; sandbox";

const RESOURCE_POLICY: HeaderName = HeaderName::from_static("cross-origin-resource-policy");

/// How many bytes are read at once, and how many such pieces wait for the browser.
const READ_BYTES: usize = 128 << 10;
const WAITING: usize = 2;

/// The slowest that a whole file goes out at, in bytes a second. A connection that is slower is dropped.
const SLOWEST: u64 = 50_000;

/// How often it is looked whether a night has gone.
const NIGHT_LOOKED_AT_EVERY: Duration = Duration::from_secs(60 * 60);

/// A file on its way out.
pub struct Going {
    pieces: mpsc::Receiver<std::io::Result<Bytes>>,
    left: u64,
    held: Option<Held>,
}

/// Until when the connection has its place, and how that moves.
struct Held {
    until: watch::Sender<Instant>,
    each: Duration,
    last: Instant,
}

impl Going {
    /// Reads the file as fast as it is taken, on threads that answer no other request.
    pub fn of(file: Arc<File>, size: u64) -> Self {
        let (to, pieces) = mpsc::channel(WAITING);
        tokio::spawn(async move {
            let mut at = 0;
            while at < size {
                let file = Arc::clone(&file);
                let read = tokio::task::spawn_blocking(move || {
                    let mut bytes = vec![0; READ_BYTES];
                    let read = file.read_at(&mut bytes, at)?;
                    bytes.truncate(read);
                    Ok(Bytes::from(bytes))
                });
                let piece = read
                    .await
                    .unwrap_or_else(|error| Err(std::io::Error::other(error)));
                let read = piece.as_ref().map_or(0, Bytes::len);
                at += read as u64;
                if to.send(piece).await.is_err() || read == 0 {
                    return;
                }
            }
        });
        Self::from_pieces(pieces, size)
    }

    /// One of `size` bytes, of what comes in these pieces.
    pub fn from_pieces(pieces: mpsc::Receiver<std::io::Result<Bytes>>, size: u64) -> Self {
        Self {
            pieces,
            left: size,
            held: None,
        }
    }

    /// Holds the connection's place for as long as the file is taken: `each` for each piece, and never longer than the slowest
    /// takes for all of it. A browser that takes nothing more would keep the place from others.
    pub fn holds(&mut self, until: watch::Sender<Instant>, each: Duration) {
        let last = Instant::now() + each + Duration::from_secs(self.left / SLOWEST);
        self.held = Some(Held { until, each, last });
    }
}

impl Body for Going {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<std::io::Result<Frame<Bytes>>>> {
        if self.left == 0 {
            return Poll::Ready(None);
        }
        self.pieces.poll_recv(context).map(|piece| match piece {
            Some(Ok(bytes)) if !bytes.is_empty() => {
                self.left = self.left.saturating_sub(bytes.len() as u64);
                if let Some(Held { until, each, last }) = &self.held {
                    let _ = until.send((Instant::now() + *each).min(*last));
                }
                Some(Ok(Frame::data(bytes)))
            }
            Some(Err(error)) => Some(Err(error)),
            // It is shorter than it was: the browser must not take what it has for all of it.
            _ => Some(Err(std::io::ErrorKind::UnexpectedEof.into())),
        })
    }

    fn is_end_stream(&self) -> bool {
        self.left == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.left)
    }
}

/// A file's name as a header has it: in plain letters for what reads no other, and in full beside that.
fn disposition(is_shown: bool, name: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || " ._-()".contains(c);
    let plain: String = name.chars().map(|c| if is_plain(c) { c } else { '_' }).collect();
    let mut full = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"._-".contains(&byte) {
            full.push(char::from(byte));
        } else {
            full.push_str(&format!("%{byte:02X}"));
        }
    }
    let how = if is_shown { "inline" } else { "attachment" };
    format!("{how}; filename=\"{plain}\"; filename*=UTF-8''{full}")
}

/// The one answer to a request for a file: the file under its name, or why it is not given.
fn answered(outcome: Result<(Opened, String), Error>, is_https: bool) -> Response<Answered> {
    let mut answer = match outcome {
        Ok((opened, name)) => {
            let mut answer = file(
                200,
                opened.shown.unwrap_or("application/octet-stream"),
                Bytes::new(),
            );
            head(
                &mut answer,
                CONTENT_DISPOSITION,
                &disposition(opened.shown.is_some(), &name),
            );
            head(&mut answer, CONTENT_LENGTH, &opened.size.to_string());
            answer.map(|_| Either::Right(Going::of(opened.file, opened.size)))
        }
        Err(error) => {
            let error = words::said(error);
            let said = format!("{}\n", error.message);
            let answer = file(error.code.http_status(), "text/plain; charset=utf-8", said);
            answer.map(Either::Left)
        }
    };
    for (name, value) in [
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (RESOURCE_POLICY, "same-origin"),
        (CONTENT_SECURITY_POLICY, ALONE),
        (REFERRER_POLICY, "same-origin"),
        (CACHE_CONTROL, "no-store"),
    ] {
        head(&mut answer, name, value);
    }
    if is_https {
        head(&mut answer, STRICT_TRANSPORT_SECURITY, "max-age=31536000");
    }
    answer
}

/// What the store says of the files that an act adds, and whether it has those that the act puts back. The act keeps the first;
/// what comes back is why it cannot be done, which counts only when it was not done before.
///
/// # Errors
/// `not_on` for an act on files where the server keeps none.
pub(super) async fn say_files(
    act: &mut Act,
    team_ref: &str,
    store: Option<&Arc<Store>>,
) -> Result<Option<Error>, Error> {
    let own = |ids: Vec<&str>| ids.into_iter().map(str::to_owned).collect::<Vec<_>>();
    let (new, back) = act.files_needed();
    let (new, back) = (own(new), own(back));
    // Of more than an act may name none is read: the act itself is refused.
    if (new.is_empty() && back.is_empty()) || new.len() + back.len() > MAX_FILES_IN_CHANGE {
        return Ok(None);
    }
    let store = store.ok_or_else(keeps_none)?;
    let team_ref = team_ref.to_owned();
    let found = aside(store, team_ref, move |store, team_ref| {
        let missing = back.iter().try_for_each(|id| store.holds(team_ref, id)).err();
        Ok((store.new_ones(team_ref, &new)?, missing))
    });
    let (all, missing) = found.await?;
    act.say_files(&all);
    Ok(missing)
}

fn keeps_none() -> Error {
    Error::act_refused(Code::NotFound, "This server keeps no files.", "not_on", "file")
}

/// How much is done with files at once. The boards of all teams are folded on the same threads, and wait for none of this.
static AT_ONCE: Semaphore = Semaphore::const_new(8);

/// How much of that one team can have: with files that come slowly from S3, it does not hold up the others.
pub const OF_A_TEAM: usize = 4;

/// Does something with a team's files on a thread that answers no other request.
pub(super) async fn aside<T: Send + 'static>(
    store: &Arc<Store>,
    team_ref: String,
    work: impl FnOnce(&Store, &str) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let store = Arc::clone(store);
    // Nobody closes either. A team's own first: whoever waits for it has none of the others'.
    let own = store.turns_of(&team_ref).acquire_owned().await;
    let turn = AT_ONCE.acquire().await;
    let working = tokio::task::spawn_blocking(move || {
        // Kept until it is done, also when whoever asked is gone meanwhile.
        let _turns = (own, turn);
        work(&store, &team_ref)
    });
    let broken = |_| Err(Error::internal("the server could not keep or read a file"));
    working.await.unwrap_or_else(broken)
}

/// The most ids in one answer about what is not here.
const MOST_MISSING: usize = 1000;

fn file_id(id: String) -> Result<String, Error> {
    if brigade_board::change::valid_id(&id) {
        Ok(id)
    } else {
        Err(Error::refused_value("file_id", "sixteen hexadecimal digits"))
    }
}

/// For how long the server looks for the files that a push says are gone for good. A plugin waits twice as long for its answer.
const LOOKED_FOR: Duration = Duration::from_secs(10);

/// The answer to a member's push, after the changes that say that a file is gone for good (ADR 0158). The server says so of a file when it
/// deletes it. One that the server has still was marked by hand, and that change stays refused. One that is not here was marked by the server
/// that the team came from, and its change is taken. Where nobody can tell so far, the change is in none of the lists, and the member pushes
/// it again. The rest of the push is on the board by then, so nothing that goes wrong here is the push's answer.
///
/// `had_files` is whether the server keeps files, or did.
pub async fn with_marks(
    (app, had_files): (Option<&App>, bool),
    engine: &Client,
    caller: Option<String>,
    body: &[u8],
    mut answer: Value,
) -> Value {
    let is_mark = |one: &Value| one["reason"] == NOT_YOURS;
    let refused = answer["refused"].as_array_mut();
    let Some(refused) = refused.filter(|refused| refused.iter().any(is_mark)) else {
        return answer;
    };
    let marks: Vec<Value> = refused.extract_if(.., |one| is_mark(one)).collect();
    let taken = answer["accepted"].as_array().into_iter().flatten();
    let taken: BTreeSet<&str> = taken.filter_map(Value::as_str).collect();
    let paths = marks.iter().filter_map(|one| one["path"].as_str());
    let paths: BTreeSet<&str> = paths.filter(|path| !taken.contains(path)).collect();
    let store = app.and_then(|app| app.store.as_ref());
    if let Some(more) = of_marks((store, had_files), engine, caller, body, &paths).await {
        for list in ["accepted", "known", "differs", "refused"] {
            if let (Some(all), Some(more)) = (answer[list].as_array_mut(), more[list].as_array()) {
                all.extend(more.iter().cloned());
            }
        }
    }
    answer
}

/// What becomes of the changes under these paths; none when that cannot be told of any.
async fn of_marks(
    (store, had_files): (Option<&Arc<Store>>, bool),
    engine: &Client,
    caller: Option<String>,
    body: &[u8],
    paths: &BTreeSet<&str>,
) -> Option<Value> {
    let mut asked: Value = serde_json::from_slice(body).ok()?;
    let said = |change: &Value| {
        let of = |name: &str| change[name].as_str().unwrap_or_default();
        said_gone_for_good(of("path"), of("content"))
    };
    let changes = std::mem::take(asked["changes"].as_array_mut()?);
    let mut changes: Vec<(Vec<String>, Value)> = { changes.into_iter() }
        .filter(|change| change["path"].as_str().is_some_and(|path| paths.contains(path)))
        .map(|change| (said(&change), change))
        .collect();
    let team_ref = asked["team_ref"].as_str()?.to_owned();
    let ask = MemberAsk {
        credential: caller.clone(),
        team_ref: team_ref.clone(),
        folded: None,
    };
    let owns = engine.owns(ask).await.ok()?;
    let ids: BTreeSet<String> = changes.iter().flat_map(|(said, _)| said.clone()).collect();
    let is = match store {
        Some(store) => {
            let look = aside(store, team_ref.clone(), move |store, team_ref| {
                store.marked(team_ref, ids, owns)
            });
            tokio::time::timeout(LOOKED_FOR, look).await.ok()?.ok()?
        }
        // Its files are where they were, and nobody looks.
        None if had_files => return None,
        None => Marked {
            not_here: ids,
            waits: BTreeSet::new(),
        },
    };
    changes.retain(|(said, _)| !said.iter().any(|id| is.waits.contains(id)));
    if changes.is_empty() {
        return None;
    }
    let changes: Vec<Value> = changes.into_iter().map(|(_, change)| change).collect();
    let again = json!({"team_ref": team_ref, "changes": changes}).to_string();
    engine.push_with(caller, again.into(), is.not_here).await.ok()
}

impl App {
    /// Where the files are, on a server that keeps any.
    pub(super) fn store(&self) -> Result<&Arc<Store>, Error> {
        self.store.as_ref().ok_or_else(keeps_none)
    }

    /// Whether the server keeps files.
    pub fn keeps_files(&self) -> bool {
        self.store.is_some()
    }

    /// Answers a member's request about a file (the contract's section 3g): a piece of one that is given, or of one that is asked
    /// for, or which are not here.
    pub async fn of_a_member(
        &self,
        engine: &Client,
        credential: Option<String>,
        path: &str,
        body: &[u8],
    ) -> Result<Value, Error> {
        let asked = Asked(Document::parse(body)?);
        let ask = MemberAsk {
            credential,
            // Whose request it is comes before what is wrong with it.
            team_ref: asked.text("team_ref").ok().flatten().unwrap_or_default(),
            folded: None,
        };
        let team_ref = ask.team_ref.clone();
        if path == FILE_PUSH_PATH {
            let board = engine.board_for_member(ask.clone()).await?;
            let named = asked.text("file_id")?.map(file_id).transpose()?;
            if let Some(id) = &named {
                // Whoever brings a file that the board names already brings the one that it describes, or none.
                let print = self.folds.file_of(engine, ask, id.clone()).await?;
                if print != asked.must("print")? || asked.says("small")? {
                    return Err(Error::conflict(
                        "The board has another file under this name.",
                        "another_file",
                    ));
                }
            }
            let named = named.map(|id| (id, board.owns.0));
            return self.take_of(team_ref, board.reader.account, named, &asked).await;
        }
        let store = self.store()?;
        let board = engine.board_for_member(ask.clone()).await?;
        if path == FILE_MISSING_PATH {
            let after = asked.text("after")?.unwrap_or_default();
            let given_up = asked.0.named_texts("cannot_come")?;
            let named = self.folds.files_of(engine, ask).await?;
            let (is_owner, is_moving) = board.owns;
            let (mut lacks, exempt) = aside(store, team_ref, move |store, team_ref| {
                let lacks = store.lacks(team_ref, named)?;
                let exempt = is_owner
                    .then(|| store.exempt(team_ref, &lacks, &given_up, is_moving))
                    .transpose()?;
                Ok((lacks, exempt.flatten()))
            })
            .await?;
            lacks.retain(|id| *id > after);
            let more = lacks.len() > MOST_MISSING;
            lacks.truncate(MOST_MISSING);
            let mut answer = json!({"file_ids": lacks, "more": more});
            if let Some(exempt) = exempt {
                answer["exempt"] = json!(exempt);
            }
            return Ok(answer);
        }
        let id = file_id(asked.must("file_id")?)?;
        let at = asked.0.named_integer("at", 0, 0, i64::MAX)?.unsigned_abs();
        self.folds.file_of(engine, ask, id.clone()).await?;
        let read = aside(store, team_ref, move |store, team_ref| {
            store.piece(team_ref, &id, at)
        });
        let (file, bytes) = read.await?;
        Ok(json!({"file": file, "at": at, "bytes": STANDARD.encode(bytes)}))
    }

    /// Takes a piece of a file for somebody who may read the team's board: how far it is, or what it is once all of it is here.
    pub(super) async fn take_piece(
        &self,
        engine: &Client,
        asked: &Asked,
        headers: &HeaderMap,
    ) -> Result<Value, Error> {
        self.store()?;
        let team_ref = asked.must("team_ref")?;
        let ask = BoardAsk {
            browser: browser(headers),
            team_ref: team_ref.clone(),
            after: None,
            folded: None,
            trials: vec![&FILES],
        };
        let board = engine.board(ask).await?;
        if board.stand.is_none() {
            return Err(Error::no_board());
        }
        self.take_of(team_ref, board.reader.account, None, asked).await
    }

    /// Takes a piece of a file for an account or an installation; `named` is the id that the board has for it already, and
    /// whether an owner of the team brings it.
    async fn take_of(
        &self,
        team_ref: String,
        account: String,
        named: Option<(String, bool)>,
        asked: &Asked,
    ) -> Result<Value, Error> {
        let store = self.store()?;
        let upload = asked.must("upload")?.to_ascii_lowercase();
        if !is_uuid(&upload) {
            return Err(Error::refused_value("upload", "a UUID"));
        }
        let number = |name| asked.0.named_integer(name, 0, 0, i64::MAX).map(i64::unsigned_abs);
        let (size, at) = (number("size")?, number("at")?);
        let (print, is_small) = (asked.must("print")?, asked.says("small")?);
        let bytes = STANDARD
            .decode(asked.text("bytes")?.unwrap_or_default())
            .map_err(|_| Error::refused_value("bytes", "base64"))?;
        if bytes.len() > MAX_PIECE {
            return Err(Error::too_long("bytes", MAX_PIECE, bytes.len(), "bytes"));
        }
        let came = aside(store, team_ref, move |store, team_ref| {
            let piece = Piece {
                team_ref,
                by: if matches!(named, Some((_, true))) {
                    Sender::Owner(&account, &print)
                } else {
                    Sender::Account(&account, &print)
                },
                upload: &upload,
                named: named.as_ref().map(|(id, _)| id.as_str()),
                is_small,
                size,
                at,
                bytes: &bytes,
            };
            store.take(&piece, now())
        });
        Ok(match came.await? {
            Came::Far(here) => json!({"here": here}),
            Came::Whole(file) => json!({"here": size, "file": file}),
        })
    }

    /// A work item as its reader sees it: of each file whose bytes this server does not have it says so, and a small version that is
    /// not here is none. `said` is the answer without that.
    pub(super) async fn with_away(&self, team_ref: &str, said: String) -> String {
        let (Some(store), true) = (&self.store, said.contains("\"files\":[{")) else {
            return said;
        };
        let Ok(mut answer) = serde_json::from_str::<Value>(&said) else {
            return said;
        };
        let ids = |answer: &Value| -> Vec<String> {
            let files = answer["item"]["files"].as_array().into_iter().flatten();
            files
                .map(|file| file["id"].as_str().unwrap_or_default().to_owned())
                .collect()
        };
        let (of, asked) = (team_ref.to_owned(), ids(&answer));
        // A server that cannot tell says nothing of it.
        let Ok(here) = aside(store, of, move |store, of| store.are_here(of, &asked)).await else {
            return said;
        };
        let files = answer["item"]["files"].as_array_mut().into_iter().flatten();
        for (file, (is_here, has_small)) in files.zip(here) {
            let Some(file) = file.as_object_mut() else {
                continue;
            };
            if !has_small {
                file.remove("small");
            }
            if !is_here {
                file.insert("is_away".to_owned(), Value::Bool(true));
            }
        }
        answer.to_string()
    }

    /// Gives a file to somebody who may read the board, if a work item has it: `address` is what follows `/app/file/`.
    pub(super) async fn give(
        &self,
        engine: &Client,
        address: &str,
        query: &str,
        headers: &HeaderMap,
    ) -> Response<Answered> {
        let given = async {
            let store = self.store()?;
            let id = address.to_owned();
            if !brigade_board::change::valid_id(&id) {
                return Err(Error::not_found());
            }
            let team_ref = asked_for(query, "team_ref").ok_or_else(|| Error::required("team_ref"))?;
            let is_small = asked_for(query, "small").as_deref() == Some("1");
            let question = Question::File(id.clone());
            let name = self
                .folds
                .answer(engine, browser(headers), &team_ref, question)
                .await?;
            let opened = aside(store, team_ref, move |store, team_ref| {
                store.give(team_ref, &id, is_small)
            })
            .await?;
            Ok((opened, name))
        };
        answered(given.await, self.address.starts_with("https://"))
    }

    /// Lets the files go that no work item had for so many nights, until the server stops.
    pub async fn nights(self: Arc<Self>, engine: Client, mut stopping: watch::Receiver<bool>) {
        let Some(store) = &self.store else { return };
        let mut looked = tokio::time::interval(NIGHT_LOOKED_AT_EVERY);
        loop {
            tokio::select! {
                _ = looked.tick() => {}
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
            self.night(store, &engine, now()).await;
        }
    }

    /// One look. Nothing goes of a team whose board cannot be read now.
    async fn night(&self, store: &Arc<Store>, engine: &Client, now: Timestamp) {
        let teams = aside(store, String::new(), move |store, _| {
            Ok(if store.night(now)? {
                store.teams()
            } else {
                Vec::new()
            })
        });
        for team_ref in teams.await.unwrap_or_default() {
            let Ok(named) = self.folds.files_named(engine, &team_ref).await else {
                continue;
            };
            let gone = aside(store, team_ref, move |store, team_ref| {
                store.a_night(team_ref, &named)
            })
            .await;
            if let Ok(gone @ 1..) = gone {
                note(&format!(
                    "deleted {gone} {} that no work item has had for 30 days",
                    if gone == 1 { "file" } else { "files" }
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use brigade_scratch::Scratch;
    use http_body_util::BodyExt as _;
    use tokio::sync::watch;
    use tokio::time::Instant;

    use super::{Going, OF_A_TEAM, READ_BYTES, aside, disposition};
    use crate::store::{At, Most, Setting, Store};

    #[tokio::test]
    async fn a_connection_keeps_its_place_as_long_as_its_file_is_taken() {
        let folder = Scratch::new("going");
        let path = folder.join("file");
        std::fs::write(&path, vec![7; 3 * READ_BYTES]).unwrap();
        let file = Arc::new(std::fs::File::open(&path).unwrap());
        let hour = Duration::from_secs(60 * 60);
        // An hour for each piece, and the file's own time beside that: the end moves with each and stays before the last.
        let begun = Instant::now();
        let (until, mut end) = watch::channel(begun);
        let mut going = Going::of(file, 3 * READ_BYTES as u64);
        going.holds(until, hour);
        let last = Instant::now() + hour + Duration::from_secs(3 * READ_BYTES as u64 / super::SLOWEST);
        let mut before = begun;
        for _ in 0..3 {
            assert!(!end.has_changed().unwrap());
            going.frame().await.unwrap().unwrap();
            let now = *end.borrow_and_update();
            assert!(now >= begun + hour && now > before && now <= last);
            before = now;
        }
        assert!(going.frame().await.is_none());
    }

    /// A team whose files take long leaves places for the others.
    #[tokio::test]
    async fn one_team_does_not_take_every_place() {
        let data = Scratch::new("places");
        let setting = Setting {
            at: At::Data,
            most: Most::DEFAULT,
        };
        let store = Arc::new(Store::open(&data, &setting).unwrap());
        let (end, ends) = std::sync::mpsc::channel::<()>();
        let ends = Arc::new(std::sync::Mutex::new(ends));
        let slow: Vec<_> = (0..20)
            .map(|_| {
                let (store, ends) = (Arc::clone(&store), Arc::clone(&ends));
                tokio::spawn(async move {
                    aside(&store, "slow".to_owned(), move |_, _| {
                        let _ = ends.lock().unwrap().recv();
                        Ok(())
                    })
                    .await
                })
            })
            .collect();
        while store.turns_of("slow").available_permits() > 0 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            aside(&store, "another".to_owned(), |_, _| Ok(1)).await.unwrap(),
            1
        );
        drop(end);
        for one in slow {
            one.await.unwrap().unwrap();
        }
        assert_eq!(store.turns_of("slow").available_permits(), OF_A_TEAM);
        drop(store);
    }

    #[test]
    fn a_name_is_a_name_in_a_header_and_nothing_else() {
        assert_eq!(
            disposition(true, "a b.png"),
            "inline; filename=\"a b.png\"; filename*=UTF-8''a%20b.png"
        );
        assert_eq!(
            disposition(false, "ü\"; x=\\\r\n.html"),
            "attachment; filename=\"___ x____.html\"; filename*=UTF-8''%C3%BC%22%3B%20x%3D%5C%0D%0A.html"
        );
    }
}
