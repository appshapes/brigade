//! The sign-in at Atlassian, and one question to Jira with its answer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::jira::asks::{Ask, Id};
use brigade_connect::jira::way::{self, Own, Pass, READS_PEOPLE, READS_WORK, WRITES_WORK, Wrong};
use brigade_connect::jira::writes;
use brigade_connect::tells::Write;
use brigade_gateway::HttpRequest;
use tokio::sync::Mutex;
use tokio::time::Instant;

use super::Setting;
use crate::app::provider::form;
use crate::gateway::refusals::Refusals;
use crate::note::{note, now};
use crate::outbound::{Lost, Outbound, Reply, Takes};
use crate::tool::NotDone;
use crate::trello::Trouble;

/// The most of one answer that is read, in bytes.
const MOST_BYTES: usize = 24 << 20;

/// How often a question is asked again after "too often".
const TRIES: usize = 3;

/// How long nothing is asked after that, where Jira does not say it, and the longest that a question waits for it. Jira counts by the hour
/// too, and can want more.
const HELD: Duration = Duration::from_secs(10);
const MOST_HELD: Duration = Duration::from_secs(60);

/// How long there is between two things that Jira is told. It takes some twenty of one issue in two seconds, and then says "too often" with no
/// word of when it is enough.
const TOLD_EVERY: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 500 });

/// How long before its end a pass is not used any more.
const SPARE: Duration = Duration::from_secs(60);
/// The longest time that an answer can name, in seconds: a clock takes no number that is large enough.
const MOST_SAID: u64 = 24 * 60 * 60;

fn held<T>(of: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Why there is no pass that opens the site.
#[derive(Debug, PartialEq, Eq)]
pub enum NoWay {
    /// There is no Jira of that name.
    NoSite,
    Wrong(Wrong),
    /// The id has not both of the rights to read.
    Lacks {
        work: bool,
        people: bool,
    },
    /// The account may not use this Jira.
    Closed,
    /// That host does not answer.
    Down(String),
    /// It answered what nobody can read.
    Unread(String),
}

/// What opens the site.
pub struct Signed {
    /// The id of the site, which everything there is asked under.
    site: String,
    pub pass: Pass,
    pub own: Own,
    until: Instant,
}

fn at(setting: &Setting, host: &str, path: &str) -> String {
    match &setting.at {
        Some(stand_in) => format!("{stand_in}{path}"),
        None => format!("https://{host}{path}"),
    }
}

fn accepts() -> (&'static str, String) {
    ("Accept", "application/json".to_owned())
}

/// Asks one of the three hosts. That it cannot answer now is an error, and what it refuses is an answer.
async fn asked(outbound: &Outbound, request: HttpRequest, host: &str) -> Result<Reply, NoWay> {
    let reply = outbound
        .request(&request)
        .await
        .map_err(|_| NoWay::Down(host.to_owned()))?;
    match reply.status {
        429 | 500.. => Err(NoWay::Unread(host.to_owned())),
        _ => Ok(reply),
    }
}

/// Gets a pass for the site, and asks there whose it is. The secret goes to what gives the pass alone, and the pass to Jira alone.
pub async fn sign_in(outbound: &Outbound, setting: &Setting) -> Result<Signed, NoWay> {
    // The site's id, before the secret goes anywhere.
    let request = HttpRequest {
        method: "GET",
        url: at(setting, &setting.site, way::SITE),
        headers: vec![accepts()],
        body: None,
    };
    let reply = asked(outbound, request, &setting.site).await?;
    let site = way::site(&reply.body)
        .filter(|_| reply.status == 200)
        .ok_or(NoWay::NoSite)?;

    let request = HttpRequest {
        method: "POST",
        url: at(setting, way::PASSES_AT, way::PASS),
        headers: vec![
            ("Content-Type", "application/x-www-form-urlencoded".to_owned()),
            accepts(),
        ],
        body: Some(form(&[
            ("grant_type", "client_credentials"),
            ("client_id", &setting.client_id),
            ("client_secret", setting.client_secret.reveal()),
        ])),
    };
    let asked_at = Instant::now();
    let reply = asked(outbound, request, way::PASSES_AT).await?;
    if matches!(reply.status, 400 | 401 | 403) {
        return Err(NoWay::Wrong(way::wrong(&reply.body)));
    }
    let pass = way::pass(&reply.body)
        .filter(|_| reply.status == 200)
        .ok_or_else(|| NoWay::Unread(way::PASSES_AT.to_owned()))?;
    // Before the account: Jira refuses that to an id without the right to read people as it refuses a wrong pass.
    let (work, people) = (pass.may(READS_WORK), pass.may(READS_PEOPLE));
    if !(work && people) {
        return Err(NoWay::Lacks { work, people });
    }

    let path = format!("{}{}", way::at(&site), way::WHOSE);
    let request = HttpRequest {
        method: "GET",
        url: at(setting, way::AT, &path),
        headers: vec![accepts(), ("Authorization", format!("Bearer {}", pass.pass))],
        body: None,
    };
    let reply = asked(outbound, request, way::AT).await?;
    if matches!(reply.status, 401 | 403 | 404) {
        return Err(NoWay::Closed);
    }
    let own = way::account(&reply.body)
        .filter(|_| reply.status == 200)
        .ok_or_else(|| NoWay::Unread(way::AT.to_owned()))?;
    Ok(Signed {
        site,
        until: asked_at + Duration::from_secs(pass.lasts.min(MOST_SAID)).saturating_sub(SPARE),
        pass,
        own,
    })
}

/// The line of the log for what Jira did not take: which question, with no key and no id in it, and what it answered.
pub fn refusal(path: &str, status: u16) -> String {
    let path = path.split('?').next().unwrap_or_default();
    let path = path.trim_start_matches("/rest/api/");
    let parts = path
        .trim_start_matches(['2', '3'])
        .trim_start_matches('/')
        .split('/');
    let parts = parts.map(|part| if part.parse::<Id>().is_ok() { "…" } else { part });
    let question = parts.collect::<Vec<_>>().join("/");
    format!("Jira answers {status} when this server asks for {question}")
}

impl NoWay {
    fn trouble(&self) -> Trouble {
        match self {
            Self::NoSite | Self::Wrong(_) | Self::Lacks { .. } | Self::Closed => Trouble::Refused,
            Self::Down(_) => Trouble::Down,
            Self::Unread(_) => Trouble::Unread,
        }
    }
}

#[derive(Default)]
struct Signing {
    one: Option<Arc<Signed>>,
    /// When there was none to be had last, and why.
    failed: Option<(Instant, Trouble)>,
}

/// What asks Jira.
pub struct Calls {
    outbound: Outbound,
    setting: Setting,
    signed: Mutex<Signing>,
    /// Until when nothing is asked, because Jira said that it was too much.
    held: std::sync::Mutex<Option<Instant>>,
    /// From when on Jira may be told something again.
    tells: std::sync::Mutex<Option<Instant>>,
    /// What time it was there by the last answer that said so, and when that came.
    there: std::sync::Mutex<Option<(Moment, Instant)>>,
    /// The most of one answer that is read, in bytes.
    pub most: usize,
    /// Keeps the log from filling with one line.
    refusals: Refusals,
    /// Whether the last pass may only read.
    only_reads: AtomicBool,
}

impl Calls {
    pub fn new(setting: Setting) -> Self {
        Self {
            outbound: Outbound::new(),
            setting,
            signed: Mutex::default(),
            held: std::sync::Mutex::default(),
            tells: std::sync::Mutex::default(),
            there: std::sync::Mutex::default(),
            most: MOST_BYTES,
            refusals: Refusals::default(),
            only_reads: AtomicBool::default(),
        }
    }

    /// Writes a line in the log, and the same one once a minute at the most.
    pub fn log(&self, line: &str) {
        if let Some(line) = self.refusals.refused(line, now()) {
            note(&line);
        }
    }

    /// Where people open the site.
    pub fn site(&self) -> String {
        format!("https://{}", self.setting.site)
    }

    /// The id of the site, which stays when it gets another address.
    pub async fn id_of_site(&self) -> Result<String, Trouble> {
        Ok(self.signed(None).await?.site.clone())
    }

    /// What opens the site now. `but` was not taken: then another one, unless somebody got one meanwhile.
    async fn signed(&self, but: Option<&Arc<Signed>>) -> Result<Arc<Signed>, Trouble> {
        let since = Instant::now();
        let mut signed = self.signed.lock().await;
        let is_good =
            |one: &&Arc<Signed>| Instant::now() < one.until && !but.is_some_and(|but| Arc::ptr_eq(but, one));
        if let Some(one) = signed.one.as_ref().filter(is_good) {
            return Ok(Arc::clone(one));
        }
        // Whoever waited while there was none to be had has that answer too: one try after the other would keep the last of them for minutes.
        if let Some((_, trouble)) = signed.failed.filter(|(at, _)| *at > since) {
            return Err(trouble);
        }
        let new = sign_in(&self.outbound, &self.setting).await;
        let new = new.map_err(|none| none.trouble());
        if matches!(new, Err(Trouble::Refused)) {
            self.log("Jira does not take the server's id and secret: brigade-server --check-jira says more");
        }
        signed.failed = new.as_ref().err().map(|trouble| (Instant::now(), *trouble));
        let new = Arc::new(new?);
        self.only_reads
            .store(!new.pass.may(WRITES_WORK), Ordering::Release);
        signed.one = Some(Arc::clone(&new));
        Ok(new)
    }

    /// The server's own account there.
    pub async fn own(&self) -> Result<Own, Trouble> {
        Ok(self.signed(None).await?.own.clone())
    }

    /// As if time had gone by: a pass does not last for ever.
    #[cfg(test)]
    pub fn goes_by(&self, time: Duration) {
        let mut signed = self.signed.try_lock().unwrap();
        signed.one.take_if(|one| one.until < Instant::now() + time);
    }

    /// Whether the server's id may only read, as far as Jira said yet.
    pub fn only_reads(&self) -> bool {
        self.only_reads.load(Ordering::Acquire)
    }

    /// Whether the server's id has a right at all, whatever its account may do in a space.
    pub async fn may(&self, right: &str) -> Result<bool, Trouble> {
        Ok(self.signed(None).await?.pass.may(right))
    }

    fn held(&self) -> Option<Instant> {
        *held(&self.held)
    }

    /// What time it is there, once an answer said it.
    pub fn time_there(&self) -> Option<Moment> {
        let said = *self.there.lock().unwrap_or_else(PoisonError::into_inner);
        said.map(|(at, came)| Moment {
            seconds: at.seconds + i64::try_from(came.elapsed().as_secs()).unwrap_or(0),
            ..at
        })
    }

    /// When it last answered.
    pub fn answered(&self) -> Option<Instant> {
        let said = *self.there.lock().unwrap_or_else(PoisonError::into_inner);
        Some(said?.1)
    }

    /// Nothing is asked for as long as that answer wants.
    fn holds(&self, reply: &Reply) {
        let said = reply
            .header("retry-after")
            .and_then(|text| text.trim().parse().ok());
        let said = said.map_or(HELD, |said: u64| Duration::from_secs(said.min(MOST_SAID)));
        *held(&self.held) = Some(Instant::now() + said);
    }

    /// Waits for as long as Jira wants, but not for longer than somebody would.
    async fn turn(&self) -> Result<(), Trouble> {
        match self.held() {
            Some(until) if until > Instant::now() + MOST_HELD => Err(Trouble::Busy),
            Some(until) => {
                tokio::time::sleep_until(until).await;
                Ok(())
            }
            None => Ok(()),
        }
    }

    async fn sent(
        &self,
        (method, path, body): (&'static str, &str, Option<&String>),
        with: &Signed,
    ) -> Result<Reply, Lost> {
        let path = format!("{}{path}", way::at(&with.site));
        let mut headers = vec![accepts(), ("Authorization", format!("Bearer {}", with.pass.pass))];
        if body.is_some() {
            headers.push(("Content-Type", "application/json".to_owned()));
        }
        let request = HttpRequest {
            method,
            url: at(&self.setting, way::AT, &path),
            headers,
            body: body.cloned(),
        };
        let reply = self.outbound.request_up_to(&request, self.most).await;
        let reply = reply.map_err(|none| none.lost)?;
        if let Some(at) = reply.date() {
            *self.there.lock().unwrap_or_else(PoisonError::into_inner) = Some((at, Instant::now()));
        }
        Ok(reply)
    }

    /// Asks, and asks again after the pause that Jira wants, or once more when the answer was lost on its way or the pass was not taken: a
    /// question changes nothing. None for an answer that is longer than the server reads, and `NotTaken` where Jira refuses this question.
    async fn told(&self, ask: &Ask) -> Result<Option<String>, Trouble> {
        let (mut tries, mut is_lost) = (0, false);
        let mut signed = self.signed(None).await?;
        let mut is_new = false;
        let method = if ask.body.is_some() { "POST" } else { "GET" };
        loop {
            self.turn().await?;
            let reply = match self.sent((method, &ask.path, ask.body.as_ref()), &signed).await {
                Ok(reply) => reply,
                Err(Lost::TooLong) => return Ok(None),
                Err(Lost::Late) => return Err(Trouble::Late),
                Err(Lost::Broken) if is_lost => return Err(Trouble::Down),
                Err(Lost::Broken) => {
                    is_lost = true;
                    continue;
                }
            };
            match reply.status {
                200 => return Ok(Some(reply.body)),
                // Jira says it also of what this account may not ask for. So a second one is of this question, and of no other.
                401 if !is_new => {
                    signed = self.signed(Some(&signed)).await?;
                    is_new = true;
                }
                429 => {
                    self.holds(&reply);
                    tries += 1;
                    if tries == TRIES {
                        return Err(Trouble::Busy);
                    }
                }
                status @ 400..500 => {
                    self.log(&refusal(&ask.path, status));
                    return Err(Trouble::NotTaken);
                }
                _ => return Err(Trouble::Down),
            }
        }
    }

    /// Waits until Jira may be told something, by the pace that it takes that at and by the pause that it wants. One that is longer than
    /// somebody waits is not waited for: then [`Self::tells`] says so.
    pub async fn turn_to_tell(&self) {
        let at = {
            let (mut next, now) = (held(&self.tells), Instant::now());
            let at = next.unwrap_or(now).max(now);
            *next = Some(at + TOLD_EVERY);
            at
        };
        tokio::time::sleep_until(at).await;
        let _ = self.turn().await;
    }

    /// Tells Jira to do something, at once and once: whoever asks has waited for [`Self::turn_to_tell`]. It can have been done where the answer
    /// was lost, so it goes a second time only where the pass was not taken: then nothing was.
    ///
    /// # Errors
    /// `NotTaken` where Jira refuses this one thing, with its words.
    pub async fn tells(&self, write: &Write) -> Result<(), NotDone> {
        self.says_to(write).await.map(drop)
    }

    /// The same, with what Jira answers.
    pub async fn says_to(&self, write: &Write) -> Result<String, NotDone> {
        if self.held().is_some_and(|until| until > Instant::now()) {
            return Err(Trouble::Busy.into());
        }
        let mut signed = self.signed(None).await?;
        let mut is_new = false;
        loop {
            // Jira would refuse it, and no word of it is to leave the server then.
            if !signed.pass.may(WRITES_WORK) {
                return Err(Trouble::NotTaken.into());
            }
            let asked = (write.method, write.path.as_str(), Some(&write.body));
            let reply = self.sent(asked, &signed).await.map_err(|lost| match lost {
                Lost::Late => Trouble::Late,
                Lost::TooLong | Lost::Broken => Trouble::Down,
            })?;
            match reply.status {
                // Of several issues some got their rank, and one alone is named here.
                200..300 if reply.status != 207 => return Ok(reply.body),
                401 if !is_new => {
                    signed = self.signed(Some(&signed)).await?;
                    is_new = true;
                }
                429 => {
                    self.holds(&reply);
                    return Err(Trouble::Busy.into());
                }
                status @ (207 | 400..500) => {
                    self.log(&refusal(&write.path, status));
                    let says = apart(|| writes::says(&reply.body)).unwrap_or_default();
                    return Err(NotDone {
                        why: Trouble::NotTaken,
                        says: Some(says).filter(|says| !says.is_empty()),
                        wants: Vec::new(),
                    });
                }
                _ => return Err(Trouble::Down.into()),
            }
        }
    }

    /// Fetches the bytes of a file, and hands them on as they come: at most `most` of them. It is asked once, and never at an address that an
    /// answer names: whatever sends on is no file.
    pub async fn fetch<T: Takes>(
        &self,
        path: &str,
        most: u64,
        to: &mut T,
    ) -> Result<Result<(), T::Refused>, Trouble> {
        self.turn().await?;
        let mut signed = self.signed(None).await?;
        let mut is_new = false;
        loop {
            let request = HttpRequest {
                method: "GET",
                url: at(
                    &self.setting,
                    way::AT,
                    &format!("{}{path}", way::at(&signed.site)),
                ),
                headers: vec![("Authorization", format!("Bearer {}", signed.pass.pass))],
                body: None,
            };
            let reply = match self.outbound.fetch(&request, most, to).await {
                Ok(Ok(reply)) => reply,
                Ok(Err(refused)) => return Ok(Err(refused)),
                Err(none) if none.lost == Lost::Late => return Err(Trouble::Late),
                Err(_) => return Err(Trouble::Down),
            };
            match reply.status {
                200 => return Ok(Ok(())),
                // No byte of it was handed on.
                401 if !is_new => {
                    signed = self.signed(Some(&signed)).await?;
                    is_new = true;
                }
                429 => {
                    self.holds(&reply);
                    return Err(Trouble::Busy);
                }
                status @ 300..500 => {
                    self.log(&refusal(path, status));
                    return Err(Trouble::NotTaken);
                }
                _ => return Err(Trouble::Down),
            }
        }
    }

    /// As `told`. Jira answered and refuses this one question: that is for the operator, and no silence of Jira's. It says nothing of the space,
    /// also where Jira has no such thing: what was asked for can have gone a moment ago.
    pub async fn text(&self, ask: &Ask) -> Result<Option<String>, Trouble> {
        let told = self.told(ask).await;
        told.map_err(|trouble| match trouble {
            Trouble::NotTaken => Trouble::Refused,
            other => other,
        })
    }

    /// The answer to a question with somebody's own words in it, and none where Jira refuses it: that would tell them what is there.
    pub async fn of_typed<T>(
        &self,
        ask: &Ask,
        read: impl FnOnce(&str) -> Option<Option<T>>,
    ) -> Result<Option<T>, Trouble> {
        match self.told(ask).await {
            Err(Trouble::NotTaken) => Ok(None),
            told => {
                let text = told?.ok_or(Trouble::TooLarge)?;
                apart(|| read(&text)).flatten().ok_or(Trouble::Unread)
            }
        }
    }

    /// Asks, and reads the answer apart: somebody else wrote it.
    pub async fn read<T>(
        &self,
        ask: &Ask,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Result<(String, T), Trouble> {
        let text = self.text(ask).await?.ok_or(Trouble::TooLarge)?;
        let of = apart(|| read(&text)).flatten().ok_or(Trouble::Unread)?;
        Ok((text, of))
    }
}
