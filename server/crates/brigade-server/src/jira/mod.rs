//! Jira, as this server reads it: with an account of its own.
//!
//! - [`calls`] signs in and asks, and says in one word what became of a question that was not answered.
//! - [`reading`] reads one space whole, in as many answers as it takes.
//! - [`check`] tells the operator what is right and what is not.
//!
//! This module holds the way in: what each team was given to show that a space is theirs. It is in memory and gone with a restart.
//!
//! **Whose space it is.** The server's account can open every space that is open to the whole company, so that it can open one says nothing.
//! Somebody of the team names a space by its key and is given a code. Whoever looks after that space puts the code into its description, and
//! then the space is that team's. Until that, nothing of the space is named, counted or read, and it is not said why there is no code.

mod calls;
pub mod check;
#[cfg_attr(not(test), expect(dead_code, reason = "no page reads a space yet"))]
mod reading;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_connect::jira::asks;
use brigade_connect::jira::way::{self, Own, Shown};
use brigade_core::Error;
use serde_json::{Value, json};
use tokio::time::Instant;

use self::calls::Calls;
use crate::gateway::config::Secret;
use crate::gateway::refusals::Refusals;
use crate::note::{note, now};
use crate::trello::{Trouble, new_word};

/// How long a code is good for, and how long a space is a team's to look at once its code was found.
const LASTS: Duration = Duration::from_secs(60 * 60);

/// How often Jira is asked for a team's space while somebody looks, and while it does not take the id or the secret.
const ASKED_EVERY: Duration = Duration::from_secs(5);
const ASKED_EVERY_WHEN_REFUSED: Duration = Duration::from_secs(60);

/// How long a page waits for Jira before it is told what was known before.
const PAGE_WAITS: Duration = Duration::from_secs(3);

/// What the operator set up.
pub struct Setting {
    /// Where people open it, such as `strait-ferries.atlassian.net`.
    pub site: String,
    pub client_id: String,
    pub client_secret: Secret,
    /// Where a stand-in for all of it answers, on this machine: for a test.
    pub at: Option<String>,
}

/// A space whose code was found.
#[derive(Clone)]
struct Found {
    space: Shown,
    /// Whether everybody who uses this Jira can change every space: then the code says no more than that one of them put it there.
    is_everybodys: bool,
}

/// What a team was given, and what was seen of it.
struct Way {
    code: String,
    ends: Instant,
    /// The space that somebody named by its key, and when.
    named: Option<(String, Instant)>,
    asked: Option<Instant>,
    /// When Jira last answered.
    seen: Option<Instant>,
    trouble: Option<Trouble>,
    found: Option<Found>,
}

impl Way {
    fn new(team_name: &str) -> Result<Self, Error> {
        Ok(Self {
            code: new_word(team_name)?,
            ends: Instant::now() + LASTS,
            named: None,
            asked: None,
            seen: None,
            trouble: None,
            found: None,
        })
    }

    fn is_due(&self, now: Instant) -> bool {
        let every = match self.trouble {
            Some(Trouble::Refused) => ASKED_EVERY_WHEN_REFUSED,
            _ => ASKED_EVERY,
        };
        self.found.is_none() && self.asked.is_none_or(|at| now >= at + every)
    }
}

#[derive(Default)]
struct State {
    /// The server's own account, once Jira said which it is.
    own: Option<Own>,
    /// By the team.
    ways: BTreeMap<String, Way>,
}

/// Jira, on a server whose operator set it up.
pub struct Jira {
    site: String,
    calls: Calls,
    state: Mutex<State>,
    /// Keeps the log from filling with one line.
    refusals: Refusals,
}

impl Jira {
    pub fn new(setting: Setting) -> Self {
        Self {
            site: setting.site.clone(),
            calls: Calls::new(setting),
            state: Mutex::default(),
            refusals: Refusals::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has the way in ready for [`Self::said`]: gives a code where one is needed, and looks for it in the space of that key when that was not
    /// done lately. It waits for the answer only a moment.
    ///
    /// `typed` is what somebody typed as the key, and none while nobody did: then the one from before stays. The code stays while the key is put right. Once it was found it is used up:
    /// then another key gets another code, as `is_another` does. Before that nobody gets one: whoever could ask for as many as they like
    /// would have, sooner or later, the one that stands in the space of somebody else.
    ///
    /// # Errors
    /// `unavailable` without randomness for a code.
    pub async fn look_for(
        self: &Arc<Self>,
        team_ref: &str,
        team_name: &str,
        typed: Option<&str>,
        is_another: bool,
    ) -> Result<(), Error> {
        let typed = typed.map(way::key);
        let ask = {
            let (mut state, now) = (self.state(), Instant::now());
            state.ways.retain(|_, way| way.ends > now);
            let is_over = |way: &Way| {
                let is_other = |found: &Found| matches!(&typed, Some(Some(key)) if *key != found.space.key);
                way.found
                    .as_ref()
                    .is_some_and(|found| is_another || is_other(found))
            };
            if state.ways.get(team_ref).is_none_or(is_over) {
                let mut way = Way::new(team_name)?;
                // Jira is asked no more often for that.
                way.asked = state.ways.get(team_ref).and_then(|had| had.asked);
                state.ways.insert(team_ref.to_owned(), way);
            }
            let Some(way) = state.ways.get_mut(team_ref) else {
                return Ok(());
            };
            if let Some(key) = typed
                && way.found.is_none()
                && way.named.as_ref().map(|(had, _)| had) != key.as_ref()
            {
                way.named = key.map(|key| (key, now));
                way.seen = None;
            }
            way.is_due(now).then(|| {
                way.asked = Some(now);
                (way.code.clone(), way.named.as_ref().map(|(key, _)| key.clone()))
            })
        };
        if let Some((code, key)) = ask {
            let (this, team_ref) = (Arc::clone(self), team_ref.to_owned());
            let looking = tokio::spawn(async move { this.look(&team_ref, &code, key).await });
            // It goes on beside whoever waited.
            let _ = tokio::time::timeout(PAGE_WAITS, looking).await;
        }
        Ok(())
    }

    /// Writes in the log what its operator can do something about or has to know.
    fn say(&self, trouble: Trouble) {
        let why = match trouble {
            Trouble::Refused => {
                "Jira does not take the server's id and secret: brigade-server --check-jira says more"
            }
            Trouble::Unread => "Jira answered something that this server cannot read",
            Trouble::Busy => "Jira was asked more often than it allows",
            Trouble::Late | Trouble::Down => "Jira does not answer",
            Trouble::Gone | Trouble::TooLarge | Trouble::NotTaken => return,
        };
        if let Some(line) = self.refusals.refused(why, now()) {
            note(&line);
        }
    }

    /// Looks for a team's code, and keeps what was seen where the team still waits for that.
    async fn look(&self, team_ref: &str, code: &str, key: Option<String>) {
        let found = self.found(code, key.as_deref()).await;
        if let Err(trouble) = &found {
            self.say(*trouble);
        }
        let mut state = self.state();
        let is_it =
            |way: &&mut Way| way.code == code && way.named.as_ref().map(|(had, _)| had) == key.as_ref();
        let Some(way) = state.ways.get_mut(team_ref).filter(is_it) else {
            return;
        };
        way.trouble = found.as_ref().err().copied();
        if let Ok(found) = found {
            way.seen = key.map(|_| Instant::now());
            if found.is_some() {
                way.ends = Instant::now() + LASTS;
            }
            way.found = found;
        }
    }

    /// The space of that key when its description has the code. Of no other space is anything asked.
    async fn found(&self, code: &str, key: Option<&str>) -> Result<Option<Found>, Trouble> {
        let own = self.calls.own().await?;
        self.state().own = Some(own);
        let Some(key) = key else { return Ok(None) };
        let with_code = |text: &str| way::with_code(text, key, code);
        let Some(space) = self.calls.of_typed(&asks::named(key), with_code).await? else {
            return Ok(None);
        };
        // A Jira that once was paid for keeps its roles on the free plan: then our account looks after no space that it was not given.
        let (plan, rights) = (asks::plan(), asks::rights(space.id));
        let is_everybodys = self.calls.read(&plan, way::is_free).await?.1
            && self.calls.read(&rights, way::administers).await?.1;
        Ok(Some(Found { space, is_everybodys }))
    }

    /// The way in, as the owner's page has it.
    #[must_use]
    pub fn said(&self, team_ref: &str) -> Value {
        let (state, now) = (self.state(), Instant::now());
        let seconds = |since: Instant| now.saturating_duration_since(since).as_secs();
        let mut said = json!({"site": self.site});
        if let Some(own) = &state.own {
            said["account"] = json!({"name": own.name, "address": own.address});
        }
        let Some(way) = state.ways.get(team_ref) else {
            return said;
        };
        if let Some(Found { space, is_everybodys }) = &way.found {
            said["space"] = json!({"id": space.id.to_string(), "key": space.key, "name": space.name});
            if *is_everybodys {
                said["is_everybodys"] = json!(true);
            }
            return said;
        }
        said["code"] = json!(way.code);
        if let Some((key, since)) = &way.named {
            said["key"] = json!(key);
            said["for_seconds"] = json!(seconds(*since));
        }
        if let Some(seen) = way.seen {
            said["seen_seconds"] = json!(seconds(seen));
        }
        if let Some(trouble) = way.trouble {
            said["trouble"] = json!(trouble.name());
        }
        said
    }
}
