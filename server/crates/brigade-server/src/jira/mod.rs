//! Jira, as this server reads it: with an account of its own.
//!
//! - [`calls`] signs in and asks, and says in one word what became of a question that was not answered.
//! - [`reading`] reads one space whole, in as many answers as it takes.
//! - [`check`] tells the operator what is right and what is not.
//!
//! This module holds the way in: what each team was given to show that a space is theirs. It is in memory and gone with a restart.
//!
//! **Whose space it is.** The server's account can open every space that is open to the whole company, so that it can open one says nothing.
//! Somebody of the team names a space by its key and is given a code. Whoever looks after that space puts the code into its description or
//! behind its name, and then the space is that team's. Until that, nothing of the space is named, counted or read, and it is not said why there is no code.

mod calls;
pub mod check;
mod reading;
#[cfg(test)]
pub mod tests;
mod there;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_connect::jira::asks::{self, Ask, Id};
use brigade_connect::jira::differs::differs;
use brigade_connect::jira::way::{self, May, Named, Own, Shown};
use brigade_connect::jira::{JIRA, Settled};
use brigade_connect::source::{ReleasesAre, Source, SourceBoard};
use brigade_connect::withheld::looked_through;
use brigade_core::Error;
use brigade_core::people::instant;
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use self::calls::Calls;
use crate::engine::AtWork;
use crate::gateway::config::Secret;
use crate::note::now;
use crate::readings::Readings;
use crate::tool::Alone;
use crate::trello::looks::Bar;
use crate::trello::{Looked, Reading, Together, Trouble, new_word};

/// How long a code is good for, and how long a space is a team's to look at once its code was found.
const LASTS: Duration = Duration::from_secs(60 * 60);

/// How often Jira is asked for a team's space while somebody looks, and while it does not take the id or the secret.
const ASKED_EVERY: Duration = Duration::from_secs(5);
const ASKED_EVERY_WHEN_REFUSED: Duration = Duration::from_secs(60);

/// How long a page waits for Jira before it is told what was known before.
const PAGE_WAITS: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 3 });

/// What the operator set up.
pub struct Setting {
    /// Whether an owner can let what is changed here go there.
    pub writes_back: bool,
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
    /// Whether our account has the rights of an admin in it. Nobody is asked to give it those. So everybody there has them, as on a Free site, and
    /// then the code says no more than that one of them put it there. Or somebody gave them to it: Jira does not tell it which.
    administers: bool,
    /// Whether nothing can be changed in that space, by what the account may do there or by what the server's id may.
    only_reads: bool,
}

/// A space that the team follows already.
#[derive(Deserialize)]
pub struct Here {
    id: String,
    name: String,
    link: String,
}

impl Here {
    fn is(&self, space: Id) -> bool {
        self.id == space.to_string()
    }

    /// Whether that was its key when it came.
    pub fn has_key(&self, key: &str) -> bool {
        self.link.rsplit_once('/').is_some_and(|(_, its)| its == key)
    }
}

/// What a team was given, and what was seen of it.
struct Way {
    code: String,
    ends: Instant,
    /// The space that somebody named, and when.
    named: Option<(Named, Instant)>,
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
    /// What kept the server from changing anything in a space when that was asked for its owner last.
    bars: BTreeMap<Id, (Instant, Option<Bar>)>,
    /// What the account may do in a space, as Jira said last.
    may: BTreeMap<Id, BTreeSet<May>>,
}

/// Jira, on a server whose operator set it up.
pub struct Jira {
    site: String,
    writes_back: bool,
    calls: Calls,
    state: Mutex<State>,
    readings: Arc<Readings>,
    /// What is known of the spaces that are followed.
    spaces: Mutex<there::Spaces>,
    /// Held while a followed space is read whole and taken apart, so that no two are in memory at once, of whatever teams ([`Self::alone`]).
    /// Nobody waits at a page for that: what is read for one has [`Readings`]' own places.
    whole: tokio::sync::Mutex<()>,
}

/// How a team's owner settled a space that the team follows.
fn settled(of: &AtWork, past: Option<BTreeSet<String>>) -> Settled {
    let its = of.followed.space.clone().unwrap_or_default();
    Settled {
        out: Some(match its.versions {
            true => ReleasesAre::Versions,
            false => ReleasesAre::Epics,
        }),
        dropped: Some(its.dropped),
        to_done: its.done_to,
        to_dropped: its.dropped_to,
        makes: its.new_as,
        past,
        here: of.releases.clone(),
        ..Settled::default()
    }
}

/// What the look says of a space alone: what is different here of it, what ends its work, what work each person has, which tells two of one
/// name apart, and whether Brigade has the rights of an admin there and whether it may only read.
pub fn there(space: &SourceBoard, site: &str, (administers, only_reads): (bool, bool)) -> Value {
    let ends = { space.ends.iter() }
        .map(|end| json!({"id": end.id, "name": end.name, "is_dropped": end.is_dropped}));
    let mut has: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    for card in &space.cards {
        for person in &card.people {
            has.entry(person).or_insert((&card.key, 0)).1 += 1;
        }
    }
    let has = { has.iter() }
        .map(|(person, (key, cards))| ((*person).to_owned(), json!({"key": key, "cards": cards})));
    let mut there = json!(differs(space, &BTreeSet::new()));
    there["has"] = Value::Object(has.collect());
    there["site"] = json!(site);
    there["ends"] = ends.collect();
    there["administers"] = json!(administers);
    there["only_reads"] = json!(only_reads);
    there
}

/// What a page is told of the spaces here beside what the team's own record says.
#[derive(Clone, Default)]
pub struct SpacesNow {
    /// Whether an owner can let what is changed here go there.
    pub writes_back: bool,
    /// Whether the server's id may only read, as far as Jira said.
    pub only_reads: bool,
    /// Within how many hours what Jira did not take is tried again, though nobody changed it there.
    pub again_hours: u64,
    /// By the space, what the account may not do there beside what has nothing go there at all, as far as Jira said.
    pub lacks: BTreeMap<String, Vec<&'static str>>,
}

/// What a team is told when a space is not there for it, whether there is one or not.
pub fn not_seen() -> Error {
    Error::conflict(
        "Brigade does not see that space any more. Look for it again.",
        "not_seen",
    )
}

impl Jira {
    pub fn new(setting: Setting) -> Self {
        Self {
            site: setting.site.clone(),
            writes_back: setting.writes_back,
            calls: Calls::new(setting),
            state: Mutex::default(),
            readings: Arc::default(),
            spaces: Mutex::default(),
            whole: tokio::sync::Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has the way in ready for [`Self::said`]: gives a code where one is needed, and looks for it in the space of that key when that was not
    /// done lately. It waits for the answer only a moment.
    ///
    /// `typed` is what somebody typed as the key ([`Self::typed`]) or the space here that they bring back, and none while nobody did: then the one from before stays. The code stays while the key is put right. Once it was found it is used up:
    /// then another space gets another code, as `is_another` does, and as whoever comes back gets one once the space is `here`. Before that nobody gets one: whoever could ask for as many as they like
    /// would have, sooner or later, the one that stands in the space of somebody else.
    ///
    /// # Errors
    /// `unavailable` without randomness for a code.
    pub async fn look_for(
        self: &Arc<Self>,
        team_ref: &str,
        team_name: &str,
        typed: Option<Option<Named>>,
        (is_another, here): (bool, &[Here]),
    ) -> Result<(), Error> {
        let ask = {
            let (mut state, now) = (self.state(), Instant::now());
            state.ways.retain(|_, way| way.ends > now);
            let is_over = |way: &Way| {
                let is_other = |found: &Found| match &typed {
                    Some(Some(Named::Key(key))) => *key != found.space.key,
                    Some(Some(Named::Space(id))) => *id != found.space.id,
                    _ => false,
                };
                let is_here =
                    |found: &Found| typed.is_none() && here.iter().any(|one| one.is(found.space.id));
                { way.found.as_ref() }.is_some_and(|found| is_another || is_other(found) || is_here(found))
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
            if let Some(named) = typed
                && way.found.is_none()
                && way.named.as_ref().map(|(had, _)| had) != named.as_ref()
            {
                way.named = named.map(|named| (named, now));
                way.seen = None;
            }
            way.is_due(now).then(|| {
                way.asked = Some(now);
                let named = way.named.as_ref().map(|(named, _)| named.clone());
                (way.code.clone(), named)
            })
        };
        if let Some((code, named)) = ask {
            let (this, team_ref) = (Arc::clone(self), team_ref.to_owned());
            let looking = tokio::spawn(async move { this.look_for_code(&team_ref, &code, named).await });
            // It goes on beside whoever waited.
            let _ = tokio::time::timeout(PAGE_WAITS, looking).await;
        }
        Ok(())
    }

    /// Writes in the log what its operator can do something about or has to know. What Jira refuses is written where it is refused.
    fn say(&self, trouble: Trouble) {
        let why = match trouble {
            Trouble::Unread => "Jira answered something that this server cannot read",
            Trouble::Busy => "Jira was asked more often than it allows",
            Trouble::Late | Trouble::Down => "Jira does not answer",
            Trouble::Refused | Trouble::Gone | Trouble::TooLarge | Trouble::NotTaken => return,
        };
        self.calls.log(why);
    }

    /// Looks for a team's code, and keeps what was seen where the team still waits for that.
    async fn look_for_code(&self, team_ref: &str, code: &str, named: Option<Named>) {
        let found = self.found(code, named.as_ref()).await;
        if let Err(trouble) = &found {
            self.say(*trouble);
        }
        let mut state = self.state();
        // An older answer can come last, and the owner takes the code out as soon as it was found.
        let is_it = |way: &&mut Way| {
            way.found.is_none()
                && way.code == code
                && way.named.as_ref().map(|(had, _)| had) == named.as_ref()
        };
        let Some(way) = state.ways.get_mut(team_ref).filter(is_it) else {
            return;
        };
        way.trouble = found.as_ref().err().copied();
        if let Ok(found) = found {
            way.seen = named.map(|_| Instant::now());
            if found.is_some() {
                way.ends = Instant::now() + LASTS;
            }
            way.found = found;
        }
    }

    /// The space that was named when its description or its name has the code. Of no other space is anything asked.
    async fn found(&self, code: &str, named: Option<&Named>) -> Result<Option<Found>, Trouble> {
        let own = self.calls.own().await?;
        self.state().own = Some(own);
        let Some(named) = named else { return Ok(None) };
        let with_code = |text: &str| way::with_code(text, named, code);
        let Some(space) = self.calls.of_typed(&asks::named(named), with_code).await? else {
            return Ok(None);
        };
        let (may, bar) = self.rights(space.id).await?;
        Ok(Some(Found {
            space,
            administers: may.contains(&May::Administer),
            only_reads: bar.is_some(),
        }))
    }

    /// What the account may do in a space, and what keeps the server from changing anything there. Its id comes first:
    /// Jira says what the account may do whatever the id may, and the other way round.
    async fn rights(&self, space: Id) -> Result<(BTreeSet<May>, Option<Bar>), Trouble> {
        let may = self.calls.read(&asks::rights(space), way::rights).await?.1;
        self.state().may.insert(space, may.clone());
        let bar = match self.calls.writes().await? {
            false => Some(Bar::Key),
            true => (!may.contains(&May::Change)).then_some(Bar::Board),
        };
        Ok((may, bar))
    }

    /// The types that work from here can get in a space, each with its id and with what somebody would have to fill in on a new one, by
    /// Jira's names: those with any of that can only be made there.
    ///
    /// # Errors
    /// Why Jira did not say.
    pub async fn types(&self, space: Id) -> Result<Vec<(Id, String, Vec<String>)>, Trouble> {
        let all = self
            .pages(|from| asks::types(space, from), asks::of_types)
            .await?;
        let mut types = Vec::new();
        for (id, name) in all {
            types.push((id, name, self.wants(space, id).await?));
        }
        Ok(types)
    }

    /// The type that new work gets in a space until an owner says another: a task, where somebody from here can make one with nothing but what
    /// stands here. An owner chooses elsewhere.
    ///
    /// # Errors
    /// Why Jira did not say.
    pub async fn proposes(&self, space: &str) -> Result<Option<String>, Trouble> {
        let types = self.types(space.parse().map_err(|_| Trouble::Gone)?).await?;
        let task = { types.iter() }.find(|(_, name, wants)| wants.is_empty() && name == "Task");
        Ok(task.map(|(id, ..)| id.to_string()))
    }

    /// What new work can become in a space, for the page where an owner says it. What the account may do there is asked beside it, because an admin
    /// can have let it since.
    ///
    /// # Errors
    /// Why Jira did not say.
    pub async fn new_work(&self, space: &str) -> Result<Value, Trouble> {
        let space = space.parse().map_err(|_| Trouble::Gone)?;
        let (types, rights) = tokio::join!(self.types(space), self.rights(space));
        rights?;
        let types = types?;
        let types = { types.iter() }
            .map(|(id, name, wants)| json!({"id": id.to_string(), "name": name, "wants": wants}));
        Ok(json!({"types": types.collect::<Vec<_>>()}))
    }

    /// What somebody has to fill in on a new issue of a type that we have nothing for, by Jira's names.
    async fn wants(&self, space: Id, of: Id) -> Result<Vec<String>, Trouble> {
        self.pages(|from| asks::fields(space, of, from), asks::of_fields)
            .await
    }

    /// All of what comes in pages, each of which says how many it has and how many there are.
    async fn pages<T>(
        &self,
        ask: impl Fn(usize) -> Ask,
        read: fn(&str) -> Option<asks::OnPage<T>>,
    ) -> Result<Vec<T>, Trouble> {
        let (mut all, mut from) = (Vec::new(), 0);
        loop {
            let (_, (count, total, some)) = self.calls.read(&ask(from), read).await?;
            all.extend(some);
            from += count;
            if count == 0 || from >= total {
                return Ok(all);
            }
        }
    }

    /// What a page is told of the spaces here beside what the team's own record says.
    pub fn there_now(&self) -> SpacesNow {
        let lacks = |may: &BTreeSet<May>| {
            let all = [(May::Assign, "assign"), (May::Make, "make")];
            let lacks = all.into_iter().filter(|(what, _)| !may.contains(what));
            lacks.map(|(_, name)| name).collect::<Vec<_>>()
        };
        let may = self.state().may.clone();
        let lacks = { may.iter() }.map(|(space, may)| (space.to_string(), lacks(may)));
        let lacks = lacks.filter(|(_, lacks)| !lacks.is_empty()).collect();
        SpacesNow {
            lacks,
            writes_back: self.writes_back,
            only_reads: self.calls.only_reads(),
            again_hours: self.spaces().again_hours(),
        }
    }

    /// Whether an owner can let what is changed here go to a space by now, for the page that asks again and again: what keeps it from that, how
    /// many seconds ago Jira said so, and what the account is added by there. The space is one of that team's.
    ///
    /// # Errors
    /// Why Jira did not say.
    pub async fn may_write(&self, space: &str) -> Result<Value, Trouble> {
        let id: Id = space.parse().map_err(|_| Trouble::Gone)?;
        let had = self.state().bars.get(&id).copied();
        let (at, bar) = match had.filter(|(at, _)| at.elapsed() < ASKED_EVERY) {
            Some(had) => had,
            None => {
                let (_, bar) = self.rights(id).await?;
                let (mut state, now) = (self.state(), Instant::now());
                state.bars.retain(|_, (at, _)| at.elapsed() < ASKED_EVERY);
                state.bars.insert(id, (now, bar));
                (now, bar)
            }
        };
        let own = self.calls.own().await?;
        let mut said = json!({
            "account": {"name": own.name, "address": own.address}, "seen_seconds": at.elapsed().as_secs(),
        });
        if let Some(bar) = bar {
            said["bar"] = json!(bar.name());
        }
        Ok(said)
    }

    /// What a page is told of a team that follows spaces already: the one of that key, or the one that was found, where it is here, and how many
    /// it can follow when it follows as many.
    #[must_use]
    pub fn said_beside(&self, team_ref: &str, key: Option<&str>, (here, most): (&[Here], usize)) -> Value {
        let mut said = self.said(team_ref);
        let typed = key.and_then(way::key);
        let named = typed.and_then(|key| here.iter().find(|one| one.has_key(&key)));
        let found = || here.iter().find(|one| said["space"]["id"] == one.id);
        if let Some(one) = named.or_else(found) {
            let its = json!({"id": one.id, "name": one.name});
            said = json!({"site": said["site"], "here": its});
        }
        if here.len() >= most {
            said = json!({"site": said["site"], "most": most});
        }
        said
    }

    /// What somebody typed as the key of a space.
    #[must_use]
    pub fn typed(key: &str) -> Option<Named> {
        way::key(key).map(Named::Key)
    }

    /// Whether this team showed a space to be its own, since it could not be opened the last time.
    ///
    /// # Errors
    /// A space that is not this team's.
    pub fn is_shown(&self, team_ref: &str, space: &str) -> Result<(), Error> {
        self.theirs(team_ref, space).map(drop).ok_or_else(not_seen)
    }

    /// A space of a team cannot be opened any more, from now on. Whoever closed it can have meant that, so no code from before counts: one can stand
    /// there still.
    pub fn is_shut(&self, team_ref: &str, space: &str) {
        let is_other =
            |way: &Way| { way.found.as_ref() }.is_some_and(|found| found.space.id.to_string() != space);
        let mut state = self.state();
        if state.ways.get(team_ref).is_some_and(|way| !is_other(way)) {
            state.ways.remove(team_ref);
        }
    }

    /// Each space that one of these teams showed to be its own within the hour.
    fn shown(&self, teams: &BTreeSet<String>) -> Vec<(String, Id)> {
        let (state, now) = (self.state(), Instant::now());
        let ways = { state.ways.iter() }.filter(|(team, way)| way.ends > now && teams.contains(*team));
        ways.filter_map(|(team_ref, way)| Some((team_ref.clone(), way.found.as_ref()?.space.id)))
            .collect()
    }

    /// The space of that id, when this team showed it to be its own within the hour.
    fn theirs(&self, team_ref: &str, space: &str) -> Option<Found> {
        let (state, now) = (self.state(), Instant::now());
        let way = state.ways.get(team_ref).filter(|way| way.ends > now)?;
        { way.found.as_ref() }
            .filter(|found| found.space.id.to_string() == space)
            .cloned()
    }

    /// Reads a space for the team that showed it to be its own, or goes on with what is being read of it already. After `most` it says how
    /// far it is, and reads on. Each thing that the owner says of what ends work there has it read anew: other issues come then.
    ///
    /// # Errors
    /// A space that is not this team's, and what Jira did not answer.
    pub async fn look(
        self: &Arc<Self>,
        team_ref: &str,
        space: &str,
        settled: Settled,
        most: Duration,
    ) -> Result<Looked<Arc<Reading>>, Error> {
        let id = self.theirs(team_ref, space).ok_or_else(not_seen)?.space.id;
        let of = (team_ref.to_owned(), format!("{id} {settled:?}"));
        let (this, its) = (Arc::clone(self), team_ref.to_owned());
        let read = |cards: Arc<AtomicUsize>| async move {
            let read = this.read(its, id, settled, &cards).await;
            if let Err(trouble) = &read {
                this.say(*trouble);
            }
            read
        };
        match self.readings.look(of, most, read).await {
            Err(Trouble::Gone) => {
                self.is_shut(team_ref, space);
                Err(not_seen())
            }
            // What is finished counts with a row of each.
            Err(Trouble::TooLarge) => Err(Error::conflict(
                "This space is larger than Brigade can read in one go. Finished work counts too.",
                "too_large",
            )),
            looked => looked.map_err(|trouble| trouble.error(JIRA)),
        }
    }

    async fn read(
        &self,
        team_ref: String,
        id: Id,
        settled: Settled,
        cards: &AtomicUsize,
    ) -> Result<Arc<Reading>, Trouble> {
        let read_at = instant(now());
        let whole = reading::whole(
            &self.calls,
            id,
            (&settled, read_at),
            (&BTreeSet::new(), read_at),
            cards,
        )
        .await?;
        let space =
            tokio::task::spawn_blocking(move || whole.space(&settled, read_at).map(|(space, _)| space));
        let space = SourceBoard {
            workspace: self.calls.id_of_site().await?,
            workspace_name: self.site.clone(),
            ..space.await.map_err(|_| Trouble::Unread)??
        };
        let source = Source {
            tool: JIRA,
            boards: vec![space],
        };
        // The owner's page has names of the source itself, which no arrival looked through yet.
        let source = tokio::task::spawn_blocking(move || looked_through(&source).unwrap_or(source));
        let source = source.await.map_err(|_| Trouble::Unread)?;
        let mut name = [0_u8; 16];
        SystemRandom::new().fill(&mut name).map_err(|_| Trouble::Down)?;
        Ok(Arc::new(Reading {
            id: name.iter().map(|byte| format!("{byte:02x}")).collect(),
            team_ref,
            board: id.to_string(),
            source: Arc::new(source),
            read_at,
            added: String::new(),
            words: BTreeSet::new(),
        }))
    }

    /// Reads a space that a team follows already, as its owner settled it: that it is the team's was shown when it was brought. `copied` has the
    /// keys at the front of what is here. Whoever asks has the [turn](Self::alone).
    ///
    /// # Errors
    /// What Jira did not answer, and a space that is not there any more, or not on the site it was brought from.
    pub async fn read_on(&self, of: &AtWork, copied: BTreeSet<String>) -> Result<Arc<Reading>, Trouble> {
        self.read_as_settled(of, None, copied).await
    }

    /// Waits until no other followed space is read whole.
    pub async fn alone(&self) -> Alone<'_> {
        self.whole.lock().await
    }

    /// The same for an owner who waits for it at a page. After `most` it says that it is not read yet, and reads on.
    ///
    /// # Errors
    /// What stops it, in words for that owner.
    pub async fn look_on(
        self: &Arc<Self>,
        of: &AtWork,
        copied: BTreeSet<String>,
        most: Duration,
    ) -> Result<Looked<Arc<Reading>>, Error> {
        let name = format!("{} that is here {copied:?}", of.board);
        let (this, its) = (Arc::clone(self), of.clone());
        let read = |_| async move { this.read_as_settled(&its, None, copied).await };
        let of = (of.team_ref.clone(), name);
        let looked = self.readings.look(of, most, read).await;
        looked.map_err(|trouble| trouble.error(JIRA))
    }

    /// What was finished in such a space by now: all of it in part, or, where `issues` names some, those alone and whole. It waits for its
    /// [turn](Self::alone) itself, because whoever asks has no place meanwhile.
    ///
    /// shortcut: the rows of the space are read anew for each few of them. Keep them over the few once a large space is slow to come.
    ///
    /// # Errors
    /// As above.
    pub async fn archive(&self, of: &AtWork, issues: Option<&[String]>) -> Result<Source, Trouble> {
        let _alone = self.alone().await;
        let whole = issues.unwrap_or_default().iter().cloned().collect();
        let reading = self.read_as_settled(of, Some(whole), BTreeSet::new()).await?;
        let mut source = Source::clone(&reading.source);
        if issues.is_some() {
            { source.boards.iter_mut() }.for_each(|space| space.cards.retain(|card| !card.is_in_part));
        }
        Ok(source)
    }

    async fn read_as_settled(
        &self,
        of: &AtWork,
        past: Option<BTreeSet<String>>,
        copied: BTreeSet<String>,
    ) -> Result<Arc<Reading>, Trouble> {
        let id: Id = of.board.parse().map_err(|_| Trouble::Gone)?;
        let settled = Settled {
            copied,
            ..settled(of, past)
        };
        let read = match self.calls.id_of_site().await {
            Ok(site) if site != of.workspace => Err(Trouble::Gone),
            Ok(_) => {
                self.read(of.team_ref.clone(), id, settled, &AtomicUsize::new(0))
                    .await
            }
            Err(trouble) => Err(trouble),
        };
        read.inspect_err(|trouble| self.say(*trouble))
    }

    /// What was read for this team, as long as all of it is kept and the spaces are the team's.
    pub fn together(&self, team_ref: &str, ids: &[String]) -> Option<Together> {
        let readings = ids.iter().map(|id| {
            let reading = self.readings.reading(team_ref, id)?;
            self.theirs(team_ref, &reading.board)?;
            Some(reading)
        });
        Together::of(readings.collect::<Option<_>>()?, Vec::new())
    }

    /// What the look at a space says of it beside what it says of a board of any tool.
    pub fn there(&self, team_ref: &str, reading: &Reading) -> Option<Value> {
        let found = self.theirs(team_ref, &reading.board)?;
        let rights = (found.administers, found.only_reads);
        Some(there(reading.source.boards.first()?, &self.site, rights))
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
        if let Some(Found {
            space, administers, ..
        }) = &way.found
        {
            said["space"] = json!({"id": space.id.to_string(), "key": space.key, "name": space.name});
            if space.is_in_name {
                said["space"]["in_name"] = json!(true);
            }
            if *administers {
                said["administers"] = json!(true);
            }
            return said;
        }
        said["code"] = json!(way.code);
        if let Some((named, since)) = &way.named {
            if let Named::Key(key) = named {
                said["key"] = json!(key);
            }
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
