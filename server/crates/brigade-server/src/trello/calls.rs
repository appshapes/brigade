//! One question to Trello and its answer.

use std::collections::VecDeque;
use std::sync::PoisonError;
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::source::Smaller;
use brigade_connect::source::Tool;
use brigade_connect::tells::Write;
use brigade_connect::trello::asks;
use brigade_core::Error;
use brigade_gateway::HttpRequest;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::gateway::config::Secret;
use crate::outbound::{Between, Lost, Outbound, Reply, Takes};

/// The stretch in which Trello counts, and how many questions the server asks in one. Trello allows a hundred for a token.
const STRETCH: Duration = Duration::from_secs(10);
const IN_A_STRETCH: usize = 80;

/// The longest that Trello is waited for when it says that this was too much.
const MOST_HELD: Duration = Duration::from_secs(60);

/// How often a question is asked again after such an answer.
pub const TRIES: usize = 3;

/// The most of one answer that is read, in bytes.
const MOST_BYTES: usize = 24 << 20;

/// What the operator set up.
pub struct Setting {
    /// The address that a person adds to their board at Trello.
    pub mail_address: String,
    pub key: Secret,
    pub token: Secret,
    /// Where Trello answers: a stand-in on this machine, for a test.
    pub at: String,
    /// What Trello signs its calls with, where the operator gave it: it calls when something changes then.
    pub secret: Option<Secret>,
    /// The server's own address, under which it is called.
    pub address: String,
}

/// What became of a question that has no answer to go on with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Trello does not take the key or the token.
    Refused,
    /// It was asked too often.
    Busy,
    /// It did not answer in time.
    Late,
    /// It is not there, or says that it cannot.
    Down,
    /// It has nothing of that name for this account.
    Gone,
    /// It answered what is none of its answers.
    Unread,
    /// The board is larger than the server reads.
    TooLarge,
    /// It did not do what it was told to: this one thing, and the next may go.
    NotTaken,
}

impl Trouble {
    /// Whether the next question would meet it too, whatever it asks for.
    pub fn is_of_all(self) -> bool {
        matches!(self, Self::Refused | Self::Busy)
    }

    /// What the app calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Busy => "busy",
            Self::Late => "late",
            Self::Down | Self::Unread | Self::Gone | Self::NotTaken => "down",
            Self::TooLarge => "too_large",
        }
    }

    /// The sentence for whoever asked for something that it kept from being done.
    pub fn message(self, Tool { name, .. }: Tool) -> String {
        match self {
            Self::Refused => {
                format!("{name} does not let Brigade in at the moment. Whoever runs this server can see why.")
            }
            Self::Busy => format!("{name} asks Brigade to wait a moment. Try it again in a minute."),
            _ => format!("{name} does not answer at the moment. Try it again in a minute."),
        }
    }

    /// The sentence for the server's log, where there is something that its operator can do or has to know.
    pub fn for_the_operator(self) -> Option<&'static str> {
        match self {
            Self::Refused => Some(
                "Trello does not take the server's key or its account's token: brigade-server --check-trello says more",
            ),
            Self::Unread => Some("Trello answered something that this server cannot read"),
            Self::Busy => Some("Trello was asked more often than it allows"),
            Self::Late | Self::Down => Some("Trello does not answer"),
            Self::Gone | Self::TooLarge | Self::NotTaken => None,
        }
    }

    /// What a person is told who wanted to see their board.
    pub fn error(self, Tool { key, name, .. }: Tool) -> Error {
        let said = match self {
            Self::Refused => {
                return Error::conflict(
                    &format!(
                        "{name} does not let Brigade in at the moment. Whoever runs this server can see why."
                    ),
                    &format!("{key}_refused"),
                );
            }
            Self::TooLarge => {
                return Error::conflict(
                    "This board is larger than Brigade can read in one go. Archived cards count too.",
                    "too_large",
                );
            }
            Self::Busy => format!("{name} asks Brigade to wait a moment. Try again in a minute."),
            Self::Late => format!("{name} takes too long to answer. Try again in a moment."),
            Self::Down | Self::Gone | Self::NotTaken => {
                format!("{name} does not answer at the moment. Try again in a moment.")
            }
            Self::Unread => {
                format!("{name} answered something that Brigade cannot read. Try again in a moment.")
            }
        };
        Error::unavailable(&said)
    }
}

/// The pace of the whole server's questions.
#[derive(Default)]
struct Pace {
    asked: VecDeque<Instant>,
    /// Until when nothing is asked, because Trello said that it was too much.
    held: Option<Instant>,
}

impl Pace {
    /// From when on the next question may go, which then counts as asked.
    fn next(&mut self, now: Instant) -> Instant {
        while self.asked.front().is_some_and(|at| now >= *at + STRETCH) {
            self.asked.pop_front();
        }
        let free = match self.asked.len().checked_sub(IN_A_STRETCH) {
            // Those that wait already have their time, which can lie ahead.
            Some(over) => self.asked[over] + STRETCH,
            None => now,
        };
        let at = free.max(self.held.unwrap_or(now)).max(now);
        self.asked.push_back(at);
        at
    }
}

/// How long Trello asks to be left alone.
fn held_for(reply: &Reply) -> Duration {
    let said = reply
        .header("retry-after")
        .and_then(|text| text.trim().parse().ok());
    said.map_or(STRETCH, Duration::from_secs)
        .clamp(Duration::from_secs(1), MOST_HELD)
}

/// The time that an answer says it is there, as HTTP writes it: `Wed, 30 Dec 2026 10:00:00 GMT`.
fn date_of(reply: &Reply) -> Option<Moment> {
    const MONTHS: &str = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let words: Vec<&str> = reply.header("date")?.split(' ').collect();
    let [_, day, month, year, time, "GMT"] = words[..] else {
        return None;
    };
    let month = MONTHS.find(month).filter(|at| month.len() == 3 && at % 3 == 0)? / 3 + 1;
    Moment::parse(&format!("{year}-{month:02}-{day}T{time}Z"))
}

/// What an answer is, by its status and by the few words that Trello says with one that is none.
fn judged(reply: Reply) -> Result<String, Trouble> {
    match reply.status {
        200 => Ok(reply.body),
        // What is said of a board that is not public, to an account that is not on it.
        401 if reply.body.contains("permission requested") => Err(Trouble::Gone),
        // "invalid key" and "invalid token": Trello has more than one status for them.
        401 => Err(Trouble::Refused),
        400 if reply.body.trim() == "invalid token" => Err(Trouble::Refused),
        403 | 404 => Err(Trouble::Gone),
        429 => Err(Trouble::Busy),
        _ => Err(Trouble::Down),
    }
}

/// The same of an answer to what changes something: that it was not understood is of that one thing.
fn judged_of_a_change(reply: Reply) -> Result<String, Trouble> {
    let is_of_it = matches!(reply.status, 400 | 409 | 413 | 422);
    let judged = judged(reply);
    if is_of_it && judged != Err(Trouble::Refused) {
        return Err(Trouble::NotTaken);
    }
    judged
}

/// What asks Trello.
pub struct Calls {
    outbound: Outbound,
    setting: Setting,
    pace: Mutex<Pace>,
    /// What time it was there by the last answer that said so, and when that came.
    there: std::sync::Mutex<Option<(Moment, Instant)>>,
    /// When it last answered what it was asked.
    answered: std::sync::Mutex<Option<Instant>>,
}

impl Calls {
    pub fn new(setting: Setting) -> Self {
        Self {
            outbound: Outbound::new(),
            setting,
            pace: Mutex::default(),
            there: std::sync::Mutex::default(),
            answered: std::sync::Mutex::default(),
        }
    }

    /// The key and the token go in a header, and never in the address, where a machine between could write them down.
    fn request(&self, method: &'static str, asks: &str, body: Option<&str>) -> HttpRequest {
        let (key, token) = (self.setting.key.reveal(), self.setting.token.reveal());
        let mut headers = vec![
            (
                "Authorization",
                format!(r#"OAuth oauth_consumer_key="{key}", oauth_token="{token}""#),
            ),
            ("Accept", "application/json".to_owned()),
        ];
        let body = body.filter(|body| !body.is_empty());
        if body.is_some() {
            headers.push(("Content-Type", "application/json; charset=utf-8".to_owned()));
        }
        HttpRequest {
            method,
            url: format!("{}{asks}", self.setting.at),
            headers,
            body: body.map(str::to_owned),
        }
    }

    pub fn setting(&self) -> &Setting {
        &self.setting
    }

    /// Asks once, at its turn.
    async fn once(
        &self,
        method: &'static str,
        asks: &str,
        body: Option<&str>,
    ) -> Result<String, (Trouble, Option<Lost>)> {
        self.turn().await;
        self.sends(method, asks, body).await
    }

    /// Waits until something may go to Trello, by the pace that it allows.
    pub async fn turn(&self) {
        let at = self.pace.lock().await.next(Instant::now());
        tokio::time::sleep_until(at).await;
    }

    /// What time it is at Trello, whatever this machine's clock says; nothing before an answer has said it.
    pub fn time_there(&self) -> Option<Moment> {
        let said = *self.there.lock().unwrap_or_else(PoisonError::into_inner);
        said.map(|(at, came)| Moment {
            seconds: at.seconds + i64::try_from(came.elapsed().as_secs()).unwrap_or(0),
            ..at
        })
    }

    /// So many seconds pass there and here.
    #[cfg(test)]
    pub fn goes_by(&self, time: Duration) {
        let back = |at: &mut Instant| *at = at.checked_sub(time).unwrap();
        let mut there = self.there.lock().unwrap_or_else(PoisonError::into_inner);
        there.iter_mut().for_each(|(_, came)| back(came));
        let mut answered = self.answered.lock().unwrap_or_else(PoisonError::into_inner);
        answered.iter_mut().for_each(back);
        let mut pace = self.pace.try_lock().expect("nothing is asked meanwhile");
        pace.asked.iter_mut().for_each(back);
        pace.held.iter_mut().for_each(back);
    }

    pub fn answered(&self) -> Option<Instant> {
        *self.answered.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn sends(
        &self,
        method: &'static str,
        asks: &str,
        body: Option<&str>,
    ) -> Result<String, (Trouble, Option<Lost>)> {
        let reply = self
            .outbound
            .request_up_to(&self.request(method, asks, body), MOST_BYTES)
            .await;
        let reply = reply.map_err(|none| match none.lost {
            Lost::Late => (Trouble::Late, Some(none.lost)),
            Lost::Broken | Lost::TooLong => (Trouble::Down, Some(none.lost)),
        })?;
        if let Some(at) = date_of(&reply) {
            *self.there.lock().unwrap_or_else(PoisonError::into_inner) = Some((at, Instant::now()));
        }
        if reply.status == 429 {
            self.pace.lock().await.held = Some(Instant::now() + held_for(&reply));
        }
        let judged = if body.is_some() {
            judged_of_a_change(reply)
        } else {
            judged(reply)
        };
        if judged.is_ok() {
            *self.answered.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        }
        judged.map_err(|trouble| (trouble, None))
    }

    /// Asks, and asks again after the pause that Trello wants, or once more when the answer was lost on its way: a question
    /// changes nothing. None for an answer that is longer than the server reads.
    pub async fn text(&self, asks: &str) -> Result<Option<String>, Trouble> {
        let mut tries = 0;
        loop {
            tries += 1;
            match self.once("GET", asks, None).await {
                Ok(text) => return Ok(Some(text)),
                Err((_, Some(Lost::TooLong))) => return Ok(None),
                Err((Trouble::Busy, _)) if tries < TRIES => {}
                Err((_, Some(Lost::Broken))) if tries < 2 => {}
                Err((trouble, _)) => return Err(trouble),
            }
        }
    }

    /// Asks, and reads the answer apart: somebody else wrote it.
    pub async fn read<T>(&self, asks: &str, read: impl FnOnce(&str) -> Option<T>) -> Result<T, Trouble> {
        let text = self.text(asks).await?.ok_or(Trouble::TooLarge)?;
        apart(|| read(&text)).flatten().ok_or(Trouble::Unread)
    }

    /// Fetches the bytes of a file, or of a smaller version of it, and hands them on as they come: at most `most` of them. It is asked
    /// once, and never at another address than Trello's own, which alone is told the token.
    pub async fn fetch<T: Takes>(
        &self,
        asks: &str,
        most: u64,
        to: &mut T,
    ) -> Result<Result<(), T::Refused>, Trouble> {
        self.turn().await;
        let mut request = self.request("GET", asks, None);
        request.headers.retain(|(name, _)| *name != "Accept");
        let fetched = self.outbound.fetch(&request, most, to).await;
        let reply = match fetched {
            Ok(Ok(reply)) => reply,
            Ok(Err(refused)) => return Ok(Err(refused)),
            Err(none) if none.lost == Lost::Late => return Err(Trouble::Late),
            Err(_) => return Err(Trouble::Down),
        };
        if reply.status == 429 {
            self.pace.lock().await.held = Some(Instant::now() + held_for(&reply));
        }
        judged(reply).map(|_| Ok(()))
    }

    /// Changes something on a board, at once and once: whoever asks has waited for its [`Self::turn`], and has to see again whether it may
    /// still go before it goes a second time.
    pub async fn writes(&self, write: &Write) -> Result<(), Trouble> {
        let sent = self.sends(write.method, &write.path, Some(&write.body)).await;
        sent.map(drop).map_err(|(trouble, _)| trouble)
    }

    /// As [`Self::writes`], with what Trello answers.
    pub async fn makes(&self, write: &Write) -> Result<String, Trouble> {
        let sent = self.sends(write.method, &write.path, Some(&write.body)).await;
        sent.map_err(|(trouble, _)| trouble)
    }

    /// Has Trello do something, after the pause that it wants. It is not tried again when the answer was lost: it can have been done.
    pub async fn changes(&self, method: &'static str, asks: &str) -> Result<(), Trouble> {
        let mut tries = 0;
        loop {
            tries += 1;
            match self.once(method, asks, None).await {
                Ok(_) => return Ok(()),
                Err((Trouble::Busy, _)) if tries < TRIES => {}
                Err((trouble, _)) => return Err(trouble),
            }
        }
    }

    /// Puts a file on a card, at once and once, as [`Self::writes`] does: `body` is a form whose parts `boundary` stands between. What Trello
    /// says of it then is the answer; [`Trouble::TooLarge`] is that it takes none so large there.
    pub async fn gives<File>(
        &self,
        asks: &str,
        boundary: &str,
        body: Between<File>,
    ) -> Result<String, Trouble>
    where
        File: hyper::body::Body<Data = hyper::body::Bytes, Error = std::io::Error> + Send + Unpin + 'static,
    {
        let mut request = self.request("POST", asks, None);
        let kind = format!("multipart/form-data; boundary={boundary}");
        request.headers.push(("Content-Type", kind));
        let sent = self.outbound.sends(&request, body).await;
        let reply = sent.map_err(|none| match none.lost {
            Lost::Late => Trouble::Late,
            Lost::Broken | Lost::TooLong => Trouble::Down,
        })?;
        match reply.status {
            413 => return Err(Trouble::TooLarge),
            429 => self.pace.lock().await.held = Some(Instant::now() + held_for(&reply)),
            _ => {}
        }
        judged_of_a_change(reply)
    }

    /// The smaller versions of a picture on a card.
    pub async fn smaller(&self, card: &str, attachment: &str) -> Result<Vec<Smaller>, Trouble> {
        let asks = asks::smaller(card, attachment).ok_or(Trouble::Unread)?;
        self.read(&asks, brigade_connect::trello::smaller).await
    }

    /// Where Trello calls for this token.
    pub async fn webhooks(&self) -> Result<Vec<brigade_connect::trello::way::Calls>, Trouble> {
        let asks = asks::calls(self.setting.token.reveal());
        self.read(&asks, brigade_connect::trello::way::calls).await
    }

    /// What the token may do.
    pub async fn allowance(&self) -> Result<brigade_connect::trello::way::Allowance, Trouble> {
        let asks = asks::allowance(self.setting.token.reveal());
        self.read(&asks, brigade_connect::trello::way::allowance).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_says_what_time_it_is_there() {
        let at = |date: &str| {
            let headers = vec![("date".to_owned(), date.to_owned())];
            let (status, body) = (200, String::new());
            date_of(&Reply {
                status,
                headers,
                body,
            })
            .map(|at| at.rfc3339())
        };
        assert_eq!(
            at("Wed, 30 Dec 2026 10:00:07 GMT").as_deref(),
            Some("2026-12-30T10:00:07Z")
        );
        for not in [
            "",
            "Wed, 30 Dec 2026 10:00:07 CET",
            "Wed, 30 anF 2026 10:00:07 GMT",
            "30 Dec 2026",
        ] {
            assert_eq!(at(not), None, "{not}");
        }
    }

    #[test]
    fn a_hundred_questions_take_their_time() {
        let start = Instant::now();
        let mut pace = Pace::default();
        let times: Vec<Duration> = (0..170).map(|_| pace.next(start) - start).collect();
        assert!(times[..80].iter().all(Duration::is_zero));
        assert!(times[80..160].iter().all(|at| *at == STRETCH));
        assert!(times[160..].iter().all(|at| *at == STRETCH * 2));
        // In no stretch are there more, whenever one begins.
        let later = start + STRETCH + Duration::from_secs(1);
        assert_eq!(pace.next(later) - start, STRETCH * 2);
        pace.held = Some(later + Duration::from_secs(60));
        assert_eq!(pace.next(later), later + Duration::from_secs(60));
    }

    #[test]
    fn what_trello_says_when_it_does_not_answer_is_told_apart() {
        let reply = |status, body: &str, after: Option<&str>| Reply {
            status,
            headers: after
                .map(|after| ("retry-after".to_owned(), after.to_owned()))
                .into_iter()
                .collect(),
            body: body.to_owned(),
        };
        let of = |status, body: &str| judged(reply(status, body, None));
        assert_eq!(of(200, "[]"), Ok("[]".to_owned()));
        assert_eq!(of(401, "invalid key"), Err(Trouble::Refused));
        assert_eq!(of(400, "invalid token"), Err(Trouble::Refused));
        assert_eq!(of(400, "invalid value for limit"), Err(Trouble::Down));
        assert_eq!(of(404, "Board not found"), Err(Trouble::Gone));
        assert_eq!(of(401, "unauthorized permission requested"), Err(Trouble::Gone));
        assert_eq!(of(429, ""), Err(Trouble::Busy));
        assert_eq!(of(503, "<html>"), Err(Trouble::Down));
        let of_a_change = |status, body: &str| judged_of_a_change(reply(status, body, None));
        assert_eq!(
            of_a_change(400, "invalid value for idList"),
            Err(Trouble::NotTaken)
        );
        assert_eq!(of_a_change(400, "invalid token"), Err(Trouble::Refused));
        assert_eq!(
            of_a_change(401, "unauthorized card permission requested"),
            Err(Trouble::Gone)
        );
        assert_eq!(of_a_change(503, ""), Err(Trouble::Down));
        for (after, seconds) in [
            (None, 10),
            (Some("3"), 3),
            (Some("0"), 1),
            (Some("9999"), 60),
            (Some("soon"), 10),
        ] {
            assert_eq!(held_for(&reply(429, "", after)), Duration::from_secs(seconds));
        }
    }
}
