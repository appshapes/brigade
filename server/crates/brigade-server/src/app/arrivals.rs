//! What the server does by itself for the boards of another tool that teams follow: it brings one here, or lets it go.
//!
//! The engine's state says which boards those are and how far each is, so a server that ended goes on with them when it is
//! started again. What is on the board already says itself which card it is from, so nothing comes twice, wherever the server
//! stopped.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::elsewhere::LET_GO;
use brigade_board::item::Item;
use brigade_board::write::Refused;
use brigade_connect::arrive::{CardComes, Why};
use brigade_connect::back::{Back, Went as Sent};
use brigade_connect::copies::Same;
use brigade_connect::made::let_go_of_made;
use brigade_connect::past::{Of as Past, archived_here, archived_there, past, room_for_archived};
use brigade_connect::source::{Source, SourceCard, Tool};
#[cfg(test)]
use brigade_connect::trello::TRELLO as THERE;
use brigade_connect::whose::one_each;
use brigade_connect::{Answers, Arrival, Awaited, Shown, arrive_among, let_go};
use brigade_core::connections::{Cut, Found, Stage};
use brigade_core::error::{Code, Error};
use brigade_core::people::instant;
use serde::Serialize;
use tokio::sync::{Notify, Semaphore, SemaphorePermit, watch};
use tokio::time::Instant;

use super::board::{Carrying, Coming, Folds, Looking, Went};
use super::follower::makes::Settles;
use super::kept::{Disk, on_disk};
use crate::engine::{AtWork, Client, ConnectionAsk};
use crate::note::note;
use crate::tool::{Alone, There};
use crate::trello::archive::AT_ONCE as CARDS_AT_ONCE;
use crate::trello::{KEPT, Reading, Trouble};

/// How often the server looks whether there is something to do that nobody pressed for, which is what a stop left and what did
/// not go before.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How many boards are worked on at once.
pub const AT_ONCE: usize = 4;

/// How long the server leaves a board after it could not go on with it, twice as long each time.
const LEFT_FIRST: Duration = Duration::from_secs(60);
const LEFT_AT_MOST: Duration = Duration::from_secs(60 * 60);

/// How long a board waits at most before it is looked at again whether its connection may write.
const WAITS_AT_MOST: Duration = Duration::from_secs(60);

/// How often a board is written on until it is all here, before the server leaves it for a while.
const PASSES: usize = 1000;

/// After how many times that somebody else's change came between the team's own acts wait for one step of it.
const POLITE: usize = 3;

/// A board there, by its team and its id.
pub type Of = (String, String);

/// How far a board is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Far {
    /// Of how many cards how many are here.
    pub cards: usize,
    pub of: usize,
}

/// Why the server does not go on with a board now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// The server has no account at Trello any more.
    NoAccount,
    /// Trello did not answer with the board.
    By(Trouble),
    /// The account was taken off the board and added again. That can have been for another team, so this one's owner is asked.
    Again,
    /// A list here that some of it was to go to is gone, or the lists made for it have no room, and none of it is here yet. It
    /// comes as its owner was shown it or not at all.
    Lists,
    /// The board is closed there.
    Closed,
    /// What is still to come of it does not fit.
    NoRoom,
    /// The connection has written its bytes of the hour.
    Hour,
    Fault,
}

impl Held {
    /// What the app calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NoAccount => "no_account",
            Self::By(Trouble::Gone) => "gone",
            Self::By(trouble) => trouble.name(),
            Self::Again => "added_again",
            Self::Lists => "lists_changed",
            Self::Closed => "closed",
            Self::NoRoom => "no_room",
            Self::Hour => "hour",
            Self::Fault => "fault",
        }
    }
}

/// How a board that is worked on stands, as far as the server knows since it was started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stands {
    pub far: Option<Far>,
    pub held: Option<Held>,
}

/// A board that the server could not go on with.
struct Left {
    held: Held,
    times: u32,
    /// When it is tried again.
    until: Instant,
}

/// Why something of a board was not done: the server goes on with it later, unless it is not followed any more.
pub enum Stopped {
    NotFollowed,
    Held(Held),
}

impl From<Error> for Stopped {
    fn from(error: Error) -> Self {
        match error.code {
            Code::NotFound => Self::NotFollowed,
            _ => Self::Held(Held::Fault),
        }
    }
}

/// What the page that brought a board had: it is as it was shown there then, whatever is so by now.
struct Given {
    reading: Arc<Reading>,
    at: Instant,
}

/// What the server is doing for the boards of other tools.
pub struct Arrivals {
    given: Mutex<HashMap<Of, Given>>,
    far: Mutex<HashMap<Of, Far>>,
    /// The boards that somebody works on now or waits to, with what is done for each.
    busy: Mutex<HashMap<Of, Stage>>,
    /// Those that could not go on, each for the stage it was in.
    left: Mutex<HashMap<(Of, Stage), Left>>,
    places: Semaphore,
    wake: Notify,
    /// Who waits until the server is through with a board, by the keys of the tools.
    came: Mutex<HashMap<&'static str, Arc<Notify>>>,
    /// What says for which work items cards were made, by the keys of the tools at which the server has an account or had one.
    disks: Mutex<HashMap<&'static str, Arc<Disk>>>,
}

impl Default for Arrivals {
    fn default() -> Self {
        Self {
            given: Mutex::default(),
            far: Mutex::default(),
            busy: Mutex::default(),
            left: Mutex::default(),
            places: Semaphore::new(AT_ONCE),
            wake: Notify::new(),
            came: Mutex::default(),
            disks: Mutex::default(),
        }
    }
}

/// What a lock holds. Nothing here is half done when its holder ends.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The board that is worked on, until this ends.
struct Busy<'a>(&'a Arrivals, Of);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        held(&self.0.busy).remove(&self.1);
    }
}

/// Reads a board there for a team that follows it.
pub trait Reads: Send + Sync {
    /// Waits until a board that is read whole may be, where no two may at once.
    fn alone(&self, _: &AtWork) -> impl Future<Output = Option<Alone<'_>>> + Send {
        std::future::ready(None)
    }

    /// The board. `copied` has the keys of its cards that can have a copy here. Whoever asks has the [turn](Self::alone).
    ///
    /// # Errors
    /// Why it cannot be read now.
    fn read(
        &self,
        of: &AtWork,
        copied: BTreeSet<String>,
    ) -> impl Future<Output = Result<Arc<Reading>, Held>> + Send;

    /// The board with every archived card of it in part, or, where `cards` names some, with those alone and whole.
    ///
    /// # Errors
    /// Why it cannot be read now.
    fn archive(
        &self,
        of: &AtWork,
        cards: Option<&[String]>,
    ) -> impl Future<Output = Result<Source, Held>> + Send;

    /// The cards that were made there and that their work items do not know yet.
    fn asked(&self, _: &AtWork) -> impl Future<Output = Result<Unsettled, Held>> + Send {
        std::future::ready(Ok(Unsettled::default()))
    }

    /// A board cannot be opened. Whether that is written down and its owner is waited for, because its tool would not say that it was opened again
    /// for somebody else.
    fn is_shut(&self, _: &Client, _: &AtWork) -> impl Future<Output = bool> + Send {
        std::future::ready(false)
    }

    /// The cards that can be those of work items that are here, and do not come before that is settled.
    fn awaited(&self, _: &Client, _: &AtWork) -> impl Future<Output = Result<Awaited, Stopped>> + Send {
        std::future::ready(Ok(Awaited::default()))
    }
}

/// Writes down that a board on its way, or one whose archived cards are, cannot be read any more: its owner has to do something.
pub async fn is_cut<T: There>(there: &T, engine: &Client, of: &AtWork) -> bool {
    let found = Found {
        cut: Some(Some(Cut::TakenOff)),
        ..Found::default()
    };
    let (team_ref, board) = (of.team_ref.clone(), of.board.clone());
    let ask = ConnectionAsk::Found(team_ref, of.connection.clone(), board, found);
    let Ok(said) = engine.connection(ask).await else {
        return false;
    };
    if said["is_cut_now"] == true {
        there.is_shut(&of.team_ref, &of.board);
    }
    true
}

/// A board as it was read, but for the cards that can be those of work items that are here. The first looks at it bring them, as they bring
/// one that somebody made meanwhile.
fn without(source: &Arc<Source>, awaited: &Awaited) -> Arc<Source> {
    let waits = |card: &SourceCard| awaited.has(&card.id, card.made_at, card.made_by.as_ref());
    if !source.boards.iter().any(|board| board.cards.iter().any(waits)) {
        return Arc::clone(source);
    }
    let mut source = Source::clone(source);
    for board in &mut source.boards {
        board.cards.retain(|card| !waits(card));
    }
    Arc::new(source)
}

/// What went to a board that is let go of, and what is to be written down once its work items know their cards.
#[derive(Default)]
pub struct Unsettled {
    pub went: Sent,
    pub key: [u8; 32],
    pub settles: Option<Settles>,
}

/// The archived cards of a board as [`Reads::archive`] has them, of one that is still open there and where it was.
async fn archive(reads: &impl Reads, work: &AtWork, cards: Option<&[String]>) -> Result<Source, Stopped> {
    let source = reads.archive(work, cards).await.map_err(Stopped::Held)?;
    match source.boards.first() {
        Some(board) if board.is_closed => Err(Stopped::Held(Held::Closed)),
        Some(board) if board.workspace != work.workspace => Err(Stopped::Held(Held::By(Trouble::Gone))),
        _ => Ok(source),
    }
}

impl Arrivals {
    /// Brings boards with what their page had. That is here before anybody can go to work on them, and is kept only for those that are on
    /// their way then, as `brings` says.
    ///
    /// # Errors
    /// Those of `brings`.
    pub async fn bring(
        &self,
        readings: &[Arc<Reading>],
        brings: impl Future<Output = Result<bool, Error>>,
    ) -> Result<(), Error> {
        let at = Instant::now();
        let of = |reading: &Reading| (reading.team_ref.clone(), reading.board.clone());
        let given = |reading: &Arc<Reading>| Given {
            reading: Arc::clone(reading),
            at,
        };
        let before: Vec<(Of, Option<Given>)> = {
            let mut all = held(&self.given);
            let put = |one: &Arc<Reading>| (of(one), all.insert(of(one), given(one)));
            readings.iter().map(put).collect()
        };
        let brought = brings.await;
        if !matches!(brought, Ok(true)) {
            let mut all = held(&self.given);
            for (of, before) in before {
                match before {
                    Some(before) => all.insert(of, before),
                    None => all.remove(&of),
                };
            }
        }
        self.wake.notify_one();
        brought.map(drop)
    }

    /// Goes to work on what the engine says that there is to do.
    pub fn look(&self) {
        self.wake.notify_one();
    }

    fn through_with(&self, tool: Tool) -> Arc<Notify> {
        Arc::clone(held(&self.came).entry(tool.key).or_default())
    }

    /// Waits until the server is through with a board of that tool. One waits for each tool.
    pub async fn came(&self, tool: Tool) {
        self.through_with(tool).notified().await;
    }

    /// How the boards of a team stand that are on their way, by their ids there.
    pub fn stand(&self, team_ref: &str) -> HashMap<String, Stands> {
        let mut all: HashMap<String, Stands> = HashMap::new();
        for ((_, board), far) in held(&self.far).iter().filter(|((team, _), _)| team == team_ref) {
            all.entry(board.clone()).or_default().far = Some(*far);
        }
        let left = held(&self.left);
        let arriving = left
            .iter()
            .filter(|(((team, _), is), _)| team == team_ref && *is != Stage::Leaving);
        for (((_, board), _), left) in arriving {
            all.entry(board.clone()).or_default().held = Some(left.held);
        }
        all
    }

    /// Forgets what is of no use any more: of boards that nobody waits for, and what a page had and nobody took.
    fn forget(&self, all: &[AtWork], now: Instant) {
        let is_waited_for = |of: &Of, is: Stage| {
            let mut all = all.iter();
            all.any(|work| work.followed.is == is && work.team_ref == of.0 && work.board == of.1)
        };
        held(&self.left).retain(|(of, is), _| is_waited_for(of, *is));
        held(&self.far).retain(|of, _| is_waited_for(of, Stage::Arriving) || is_waited_for(of, Stage::Here));
        held(&self.given).retain(|_, given| now < given.at + KEPT);
    }

    fn is_left(&self, of: &Of, is: Stage, now: Instant) -> bool {
        let left = held(&self.left);
        left.get(&(of.clone(), is)).is_some_and(|left| now < left.until)
    }

    /// Leaves a board for a while, longer each time, and says so in the log the first time.
    fn leave(&self, of: Of, is: Stage, why: Held) {
        let mut left = held(&self.left);
        let had = left.get(&(of.clone(), is));
        let times = had.map_or(0, |had| had.times + 1);
        if had.is_none_or(|had| had.held != why) {
            note(&format!(
                "a board of another tool waits and is tried again: {}",
                why.name()
            ));
        }
        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(times));
        let until = Instant::now() + wait.min(LEFT_AT_MOST);
        left.insert(
            (of, is),
            Left {
                held: why,
                times,
                until,
            },
        );
    }

    /// Does what there is to do, until the server stops.
    pub async fn run(
        self: Arc<Self>,
        folds: Arc<Folds>,
        engine: Client,
        reads: Arc<impl Reads + 'static>,
        mut stopping: watch::Receiver<bool>,
    ) {
        let mut every = tokio::time::interval(LOOK_EVERY);
        loop {
            tokio::select! {
                _ = every.tick() => {}
                () = self.wake.notified() => {}
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
            let Ok(all) = engine.at_work().await else { return };
            let now = Instant::now();
            self.forget(&all, now);
            for work in all {
                let (of, is) = ((work.team_ref.clone(), work.board.clone()), work.followed.is);
                if self.is_left(&of, is, now) || !self.begins(&of, is) {
                    continue;
                }
                let (this, folds) = (Arc::clone(&self), Arc::clone(&folds));
                let (engine, reads, mut stopping) = (engine.clone(), Arc::clone(&reads), stopping.clone());
                tokio::spawn(async move {
                    let busy = Busy(&this, of.clone());
                    let done = tokio::select! {
                        done = this.work(&folds, &engine, reads.as_ref(), &work) => done,
                        _ = stopping.wait_for(|stopping| *stopping) => return,
                    };
                    let is_gone = matches!(done, Err(Stopped::Held(Held::By(Trouble::Gone))));
                    let done = match is_gone && reads.is_shut(&engine, &work).await {
                        true => Ok(()),
                        false => done,
                    };
                    match done {
                        Err(Stopped::Held(why)) => this.leave(of, is, why),
                        // One that was let go of meanwhile, or turned off, is no trouble. What there is to do then is looked for.
                        Ok(()) | Err(Stopped::NotFollowed) => {
                            held(&this.given).remove(&of);
                            held(&this.far).remove(&of);
                            held(&this.left).remove(&(of, is));
                        }
                    }
                    // It is free before it is looked for what there is to do now: that can be this board again, or the team's next.
                    drop(busy);
                    this.wake.notify_one();
                    this.through_with(work.tool).notify_one();
                });
            }
        }
    }

    /// Whether somebody may go to work on a board now. Of a team's boards that arrive one does at a time, and of those whose archived cards
    /// do: they are read one after another, and those that wait take no place from another team. No board waits for archived cards.
    fn begins(&self, of: &Of, is: Stage) -> bool {
        let mut busy = held(&self.busy);
        let of_team = |(other, does): (&Of, &Stage)| other.0 == of.0 && *does == is;
        if busy.contains_key(of) || is != Stage::Leaving && busy.iter().any(of_team) {
            return false;
        }
        busy.insert(of.clone(), is);
        true
    }

    /// As after a start.
    #[cfg(test)]
    pub fn forgets_what_was_given(&self) {
        held(&self.given).clear();
    }

    /// One of the places at which boards are worked on, whoever has waited longest first.
    pub async fn place(&self) -> Option<SemaphorePermit<'_>> {
        self.places.acquire().await.ok()
    }

    /// Does what one board waits for, to its end.
    async fn work(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        work: &AtWork,
    ) -> Result<(), Stopped> {
        // It is one place from the reading to the end. Whoever waits for the hour gives it back and keeps the reading. Held are,
        // beside those that are worked on, that one of each team, and what its owner looked at last and pressed for (`given`).
        if work.followed.is == Stage::Here {
            return self.past(folds, engine, reads, work).await;
        }
        let given = held(&self.given).remove(&(work.team_ref.clone(), work.board.clone()));
        let is_read = work.followed.is == Stage::Arriving && given.is_none();
        let alone = if is_read { reads.alone(work).await } else { None };
        let place = self.place().await;
        let goes = match work.followed.is {
            Stage::Here => return Ok(()),
            Stage::Leaving => {
                let (tool, connection, board) = (work.tool, work.connection.clone(), work.board.clone());
                let mut asked = reads.asked(work).await.map_err(Stopped::Held)?;
                let settles = asked.settles.take();
                let (name, goes_there) = (work.followed.name.clone(), work.followed.goes.clone());
                let goes = self.write(folds, engine, (work, place), move |here, at| {
                    let mut files = let_go(&here.board, (tool, &connection, &board), at)?;
                    let back = Back {
                        waits: &BTreeSet::new(),
                        tool,
                        connection: &connection,
                        board: &board,
                        goes: &goes_there,
                        since: at,
                        files: None,
                        went: &asked.went,
                        known: Some(here.known()),
                        key: &asked.key,
                    };
                    files.extend(let_go_of_made(&here.board, &back, &name)?);
                    let is_its = |item: &&Item| {
                        let from = item.elsewhere.as_ref();
                        from.is_some_and(|from| from.tool == tool.key && from.board_id == board)
                    };
                    Ok(Coming {
                        files,
                        items: here.board.items().filter(is_its).count(),
                        goes: BTreeMap::new(),
                        is: Far::default(),
                        goes_on: false,
                        is_ours: false,
                        is_past: false,
                    })
                });
                let goes = goes.await?;
                if let Some(settles) = settles {
                    settles.settled().await;
                }
                goes
            }
            Stage::Arriving => {
                self.arrives(folds, engine, reads, (work, place, given, alone))
                    .await?
            }
        };
        let done = ConnectionAsk::Done(
            work.team_ref.clone(),
            work.connection.clone(),
            work.board.clone(),
            work.followed.is,
            goes,
        );
        engine.connection(done).await?;
        Ok(())
    }

    /// Has the archived cards of a board that is here come too, so many as its owner asked for, a few at a time. What is on the
    /// board says how many of them have come, so a server that ended goes on where it was.
    async fn past(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        work: &AtWork,
    ) -> Result<(), Stopped> {
        let Some(asked) = work.followed.past_that_comes().cloned() else {
            return Ok(());
        };
        let of = (work.team_ref.clone(), work.board.clone());
        let all = Arc::new(archive(reads, work, None).await?);
        let all = without(&all, &reads.awaited(engine, work).await?);
        let since = instant(work.followed.since);
        // Those that were asked for. One that is gone there, or open by now, does not come, and is asked for once.
        let mut tried: BTreeSet<String> = BTreeSet::new();
        let (mut at_once, mut unread) = (CARDS_AT_ONCE, 0);
        let items = loop {
            let next = Arc::new(Mutex::new((Vec::new(), 0)));
            let (says, all, had) = (Arc::clone(&next), Arc::clone(&all), tried.clone());
            let (tool, board, wanted) = (work.tool, work.board.clone(), asked.had + asked.of);
            // Nothing is written by this: it asks the board as it stands.
            let looked = self.write(folds, engine, (work, None), move |here, _| {
                let its = Past {
                    tool,
                    board: &board,
                    since,
                };
                let is_here = archived_here(&here.board, its);
                let left = wanted
                    .saturating_sub(is_here)
                    .min(room_for_archived(&here.board, is_here));
                let there = all.boards.first();
                let there = there.map(|there| archived_there(there, tool, &here.board));
                let mut next: Vec<String> = there.unwrap_or_default();
                next.retain(|card| !had.contains(card));
                next.truncate(left.min(at_once));
                *held(&says) = (next, is_here);
                Ok(Coming::default())
            });
            looked.await?;
            let (next, is_here) = std::mem::take(&mut *held(&next));
            let cards = is_here.saturating_sub(asked.had);
            let far = Far { cards, of: asked.of };
            held(&self.far).insert(of.clone(), far);
            if next.is_empty() {
                break cards;
            }
            // Nothing of a board that was paused or let go of meanwhile is asked for any more.
            let is_it = |one: &AtWork| one.team_ref == work.team_ref && one.board == work.board;
            let goes_on = |one: &AtWork| is_it(one) && one.followed.past_that_comes().is_some();
            if !engine.at_work().await?.iter().any(goes_on) {
                return Err(Stopped::NotFollowed);
            }
            let cards = match archive(reads, work, Some(&next)).await {
                // One that cannot be read holds up none of the others.
                Err(Stopped::Held(Held::By(Trouble::TooLarge | Trouble::Unread))) => {
                    if next.len() == 1 {
                        // It can be the board itself that is not to be read now, and then no card is at fault.
                        archive(reads, work, Some(&[])).await?;
                        note("an archived card of another tool could not be read, and stays there");
                        tried.extend(next);
                        unread += 1;
                    }
                    at_once = (at_once / 2).max(1);
                    continue;
                }
                cards => cards?,
            };
            tried.extend(next);
            at_once = (at_once * 2).min(CARDS_AT_ONCE);
            let (connection, goes) = (work.connection.clone(), work.followed.goes.clone());
            let numbers = work.numbers();
            let place = self.place().await;
            let written = self.write(folds, engine, (work, place), move |here, at| {
                let people = here.people();
                let files = past(
                    &cards,
                    &here.here(&people, &connection, at, numbers),
                    &goes,
                    since,
                )?;
                Ok(Coming {
                    files,
                    is_past: true,
                    ..Coming::default()
                })
            });
            written.await?;
            // What held it before does not any more.
            held(&self.left).remove(&(of.clone(), Stage::Here));
        };
        let came = ConnectionAsk::PastCame(of.0, work.connection.clone(), of.1, (items, unread));
        engine.connection(came).await?;
        Ok(())
    }

    /// Has those of `waited` come that are clear by now: the cards of a board that is here which did not come with it, because their copies
    /// here were not clear. Of `same` the owner says that the copy is theirs. Says how many follow that board since, or nothing while
    /// somebody is at work on it.
    pub async fn again(
        &self,
        folds: &Folds,
        engine: &Client,
        work: &AtWork,
        (reading, waited, same): (Arc<Reading>, BTreeSet<String>, Same),
    ) -> Result<Option<usize>, Stopped> {
        let of = (work.team_ref.clone(), work.board.clone());
        if !self.begins(&of, Stage::Here) {
            return Ok(None);
        }
        let _busy = Busy(self, of);
        let (connection, board, goes) = (
            work.connection.clone(),
            work.board.clone(),
            work.followed.goes.clone(),
        );
        let (by, numbers) = (work.followed.by.clone(), work.numbers());
        let come = Arc::new(Mutex::new(BTreeSet::new()));
        let says = Arc::clone(&come);
        let place = self.place().await;
        let written = self.write(folds, engine, (work, place), move |here, _| {
            // Nothing else of that board is this one's to bring, nor a list that none of them is on.
            let mut source = Source::clone(&reading.source);
            for there in &mut source.boards {
                there.cards.retain(|card| waited.contains(&card.id));
                there.aside.retain(|card| waited.contains(&card.id));
                let its = there.cards.iter().map(|card| card.list.as_str());
                let its: BTreeSet<&str> = its
                    .chain(there.aside.iter().map(|card| card.list.as_str()))
                    .collect();
                there.lists.retain(|list| its.contains(list.id.as_str()));
            }
            let answers = Answers {
                boards: Some([board.clone()].into()),
                shown: Some(Shown {
                    goes: goes.clone(),
                    ..Shown::default()
                }),
                same: same.clone(),
                ..Answers::default()
            };
            let people = here.people();
            let here_now = here.here(&people, &connection, reading.read_at, numbers);
            let arrival = arrive_among(&source, &here_now, &answers);
            // One that came by a press before this one waits in the list until the next look.
            let is_new = |card: &&CardComes| card.item.is_none() || card.is_copy;
            let cards = { arrival.cards.iter() }.filter(is_new);
            let cards = cards.map(|card| card.elsewhere.id.clone());
            held(&says).extend(cards.chain(arrival.ended.iter().map(|one| one.elsewhere.id.clone())));
            let by = here.board.people.now(&by);
            let by = by.map_or(("", ""), |person| (person.name.as_str(), person.id.as_str()));
            let files = match by.0.is_empty() {
                true => arrival.files(&here.board),
                false => arrival.files_by(&here.board, by),
            }?;
            Ok(Coming {
                files,
                ..Coming::default()
            })
        });
        written.await?;
        self.through_with(work.tool).notify_one();
        let come = held(&come).len();
        Ok(Some(come))
    }

    async fn arrives(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        (work, place, given, alone): (
            &AtWork,
            Option<SemaphorePermit<'_>>,
            Option<Given>,
            Option<Alone<'_>>,
        ),
    ) -> Result<Went, Stopped> {
        let reading = match given {
            Some(given) => given.reading,
            None => {
                let copied = folds.copied(engine, &work.team_ref, work.tool).await?;
                reads.read(work, copied).await.map_err(Stopped::Held)?
            }
        };
        drop(alone);
        if reading.added != work.followed.added {
            return Err(Stopped::Held(Held::Again));
        }
        let source = without(&reading.source, &reads.awaited(engine, work).await?);
        let stopped = Arc::new(Mutex::new(None));
        let says = Arc::clone(&stopped);
        let (tool, connection, board, followed) = (
            work.tool,
            work.connection.clone(),
            work.board.clone(),
            work.followed.clone(),
        );
        // Where each list goes: as its owner was shown it, and then as the pass before this one had it.
        let went = Arc::new(Mutex::new(Shown {
            goes: followed.goes.clone(),
            made: followed.made.clone(),
            instead: followed.instead,
            empty: followed.empty.clone(),
        }));
        // They were held against the board when it was brought.
        let same = followed.space.iter().flat_map(|space| space.same.iter().cloned());
        let same: Same = same.map(|issue| (issue, None)).collect();
        let numbers = work.numbers();
        let written = self.write(folds, engine, (work, place), move |here, _| {
            let mut went = held(&went);
            let answers = Answers {
                boards: Some([board.clone()].into()),
                shown: Some(went.clone()),
                same: same.clone(),
                ..Answers::default()
            };
            let people = here.people();
            let arrival: Arrival = arrive_among(
                &source,
                &here.here(&people, &connection, reading.read_at, numbers),
                &answers,
            );
            // It comes whole or not at all, and is judged anew with each step: what is here stays, and nothing ends as if all of it
            // had come.
            if !arrival.boards.iter().any(|board| board.comes) {
                let is_closed = arrival.left.iter().any(|left| left.why == Why::ClosedBoard);
                *held(&says) = Some(if is_closed { Held::Closed } else { Held::NoRoom });
                return Err(Refused::Full);
            }
            let is_followed = |item: &&Item| {
                let from = item.elsewhere.as_ref();
                from.is_some_and(|from| {
                    from.tool == tool.key && from.board_id == board && from.stands != LET_GO
                })
            };
            let new = arrival.cards.iter().filter(|card| card.item.is_none()).count();
            let of = arrival.cards.len();
            // Once some of it is here, the rest comes too: a list that is gone comes back for it. What is here from before the team
            // let go of it is no part of that.
            if !arrival.is_as_shown && !here.board.items().any(|item| is_followed(&item)) {
                *held(&says) = Some(Held::Lists);
                return Err(Refused::Full);
            }
            *went = arrival.shown();
            // Beside its cards that are open there, those that came before and ended there since.
            let comes: BTreeSet<&str> = arrival
                .cards
                .iter()
                .filter_map(|card| card.item.as_deref())
                .collect();
            let is_beside = |item: &&Item| is_followed(item) && !comes.contains(item.id.as_str());
            let beside = here.board.items().filter(is_beside).count();
            let by = here.board.people.now(&followed.by);
            let by = by.map_or(("", ""), |person| (person.name.as_str(), person.id.as_str()));
            let files = if by.0.is_empty() {
                arrival.files(&here.board)
            } else {
                arrival.files_by(&here.board, by)
            }?;
            Ok(Coming {
                files,
                goes: went.goes.clone(),
                items: of + beside,
                is: Far { cards: of - new, of },
                goes_on: false,
                is_ours: false,
                is_past: false,
            })
        });
        let written = written.await;
        let why = *held(&stopped);
        written.map_err(|stopped| why.map_or(stopped, Stopped::Held))
    }

    /// Has it be known for which work items cards were made.
    pub fn knows(&self, disk: &Arc<Disk>) {
        held(&self.disks).insert(disk.tool.key, Arc::clone(disk));
    }

    /// Writes what `made` makes of the team's board as it stands, a step at a time, and makes it anew each time that the
    /// board went on under it. What was written is not made again. Everything that the server writes of another tool's boards goes through
    /// here, and nothing that would give a card a second work item is written ([`one_each`]).
    pub async fn write(
        &self,
        folds: &Folds,
        engine: &Client,
        (work, mut place): (&AtWork, Option<SemaphorePermit<'_>>),
        made: impl Fn(&Looking, brigade_board::time::Instant) -> Result<Coming, Refused> + Send + Sync + 'static,
    ) -> Result<Went, Stopped> {
        let of = (work.team_ref.clone(), work.board.clone());
        let tool = work.tool;
        let disk = held(&self.disks).get(tool.key).cloned();
        let (is_two, have) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::default()));
        let made = {
            let (is_two, have, disk, team) =
                (Arc::clone(&is_two), Arc::clone(&have), disk.clone(), of.0.clone());
            Arc::new(move |here: &Looking, at: brigade_board::time::Instant| {
                let coming = made(here, at)?;
                let (cards, waiting) = { disk.as_ref() }
                    .map(|disk| disk.asking.waits(&team))
                    .unwrap_or_default();
                let Ok(has_one) = one_each(&here.board, tool, &coming.files, &cards, &waiting) else {
                    is_two.store(true, Ordering::Release);
                    return Ok(Coming::default());
                };
                *held(&have) = has_one;
                Ok(coming)
            })
        };
        let mut between = 0;
        for _ in 0..PASSES {
            let made = Arc::clone(&made);
            let carrying = Carrying {
                of: work,
                is_alone: between >= POLITE,
                far: &|far| {
                    if work.followed.is == Stage::Arriving {
                        held(&self.far).insert(of.clone(), far);
                    }
                },
            };
            match folds
                .carry(engine, carrying, move |here, at| made(here, at))
                .await
            {
                Ok(_) if is_two.load(Ordering::Acquire) => {
                    note(
                        "a card would have had two work items, so nothing of that was written, and it is tried again",
                    );
                    return Err(Stopped::Held(Held::Fault));
                }
                Ok((Some(goes), _)) => {
                    let have: BTreeSet<String> = std::mem::take(&mut *held(&have));
                    if let Some(disk) = disk.filter(|_| !have.is_empty()) {
                        on_disk(move || disk.asking.changes(|asked| asked.have_one(&of.0, &have))).await;
                    }
                    return Ok(goes);
                }
                Ok((None, wrote)) => {
                    held(&self.left).remove(&(of.clone(), work.followed.is));
                    between = if wrote { 0 } else { between + 1 };
                }
                Err(error) => match error.retry_after_ms {
                    // The place is another board's meanwhile, and whether this one is still followed is asked again soon.
                    Some(wait) => {
                        drop(place.take());
                        self.leave(of.clone(), work.followed.is, Held::Hour);
                        tokio::time::sleep(Duration::from_millis(wait).min(WAITS_AT_MOST)).await;
                        place = self.place().await;
                    }
                    None => return Err(error.into()),
                },
            }
        }
        Err(Stopped::Held(Held::Fault))
    }
}

#[cfg(test)]
pub mod tests {
    use crate::trello::Together;
    use brigade_board::Board;
    use brigade_board::change::Fields;
    use brigade_board::write::{Author, File};
    use brigade_connect::arrive::{Goes, Numbered};
    use brigade_connect::source::{Is, Source, SourceBoard, SourceCard, SourceList, Stands};
    use brigade_core::access::{Act, Identity, SignIn};
    use brigade_core::connections::Whole;
    use brigade_core::hash::sha256_hex;
    use brigade_core::trials::{For, TRELLO};
    use brigade_scratch::Scratch;
    use hyper::body::Bytes;
    use ring::rand::{SecureRandom, SystemRandom};
    use serde_json::{Value, json};

    use super::*;
    use crate::engine::{self, AppAsk, Settings};
    use crate::options::LogKind;

    const ADDED: &str = "2026-12-30T08:00:00Z";
    pub const DANA: &str = "dana";

    fn source(board: &str, cards: usize) -> Source {
        let at = brigade_board::time::Instant::parse(ADDED).unwrap();
        let card = |nth: usize| SourceCard {
            id: format!("{board}-{nth}"),
            number: i64::try_from(nth).unwrap() + 1,
            link: String::new(),
            is: Is::Work,
            title: format!("Card {nth}"),
            text: String::new(),
            list: format!("{board}-list"),
            order: 0,
            stands: Stands::Open,
            is_in_part: false,
            active: String::new(),
            people: Vec::new(),
            labels: Vec::new(),
            unknown_labels: 0,
            checklists: Vec::new(),
            due: None,
            says_done: false,
            files: 0,
            attached: Vec::new(),
            comments: 0,
            made_at: at,
            made_by: None,
            is_own: false,
            ..SourceCard::default()
        };
        let of = SourceBoard {
            id: board.to_owned(),
            name: format!("Board {board}"),
            workspace: "w1".to_owned(),
            lists: vec![SourceList {
                id: format!("{board}-list"),
                name: "Ideas".to_owned(),
                is_archived: false,
                ..SourceList::default()
            }],
            cards: (0..cards).map(card).collect(),
            ..SourceBoard::default()
        };
        Source {
            tool: THERE,
            boards: vec![of],
        }
    }

    fn reading(team_ref: &str, source: Source, added: &str) -> Arc<Reading> {
        Arc::new(Reading {
            id: "1".to_owned(),
            team_ref: team_ref.to_owned(),
            board: source.boards[0].id.clone(),
            source: Arc::new(source),
            read_at: brigade_board::time::Instant::parse(ADDED).unwrap(),
            added: added.to_owned(),
            words: std::collections::BTreeSet::new(),
        })
    }

    /// What is there of each board, by its id. Of any other the account was taken off.
    #[derive(Default)]
    struct There(HashMap<String, Arc<Reading>>);

    impl Reads for There {
        async fn read(&self, of: &AtWork, _: BTreeSet<String>) -> Result<Arc<Reading>, Held> {
            let there = self.0.get(&of.board).map(Arc::clone);
            there.ok_or(Held::By(Trouble::Gone))
        }

        async fn archive(&self, _: &AtWork, _: Option<&[String]>) -> Result<Source, Held> {
            Err(Held::By(Trouble::Gone))
        }
    }

    /// A change that the member makes.
    fn by_dana(make: impl FnOnce(&mut Author<'_>) -> File) -> File {
        let mut random = |out: &mut [u8]| SystemRandom::new().fill(out).unwrap();
        make(&mut Author {
            member: DANA,
            person: "",
            session: "",
            at: brigade_board::time::Instant::parse(ADDED).unwrap(),
            random: &mut random,
        })
    }

    fn pushed(team_ref: &str, file: &File) -> Value {
        let content = std::str::from_utf8(&file.bytes).unwrap();
        json!({"team_ref": team_ref, "changes": [{"path": file.path, "content": content}]})
    }

    /// A team with a board, whose owner is signed in and has Trello on.
    pub struct Rig {
        pub engine: Client,
        pub folds: Arc<Folds>,
        pub arrivals: Arc<Arrivals>,
        pub team_ref: String,
        /// Whoever pushes for a member, and what they pushed.
        owner: String,
        board: Board,
        /// The server's directory.
        pub data: Scratch,
    }

    fn started(data: &std::path::Path) -> Client {
        // The tests' own key, which stands here for everybody to read: a directory that a test leaves can be kept.
        let key = data.join("record.key");
        if !key.exists() {
            let tests = b"brigade-stored-form-test-key-385";
            let tests: String = tests.iter().map(|byte| format!("{byte:02x}")).collect();
            std::fs::write(&key, tests + "\n").unwrap();
            let alone = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o600);
            std::fs::set_permissions(&key, alone).unwrap();
        }
        let settings = Settings {
            data: data.to_path_buf(),
            log: LogKind::File,
            feed_control: String::new(),
            feed_self: String::new(),
            driver_dir: None,
            snapshot_every: 2000,
            feed_roll_bytes: 16 << 20,
            app: Some("https://board.example.com".to_owned()),
            keeps_files: false,
        };
        engine::start(settings).unwrap().client
    }

    impl Rig {
        /// With a first work item, so that the board has its own lists.
        pub async fn new(name: &str) -> Self {
            let mut rig = Self::empty(name).await;
            rig.adds(900, "todo").await;
            rig
        }

        /// A server that is started on a directory which one of these left, with the team there. Nobody pushes for a member. The owner signs
        /// in anew, because how they were signed in then ends one day.
        pub async fn on(data: Scratch, team_ref: String) -> Self {
            let engine = started(&data);
            let who = SignIn {
                identity: Identity::new("google", DANA, DANA, "dana@example.com"),
                browser: DANA.to_owned(),
                ..SignIn::default()
            };
            engine.app(AppAsk::SignIn(Box::new(who))).await.unwrap();
            Self {
                engine,
                folds: Arc::new(Folds::new("app")),
                arrivals: Arc::default(),
                team_ref,
                owner: String::new(),
                board: Board::default(),
                data,
            }
        }

        async fn empty(name: &str) -> Self {
            let data = Scratch::new(&format!("arrivals-{name}"));
            let engine = started(&data);
            let ask = async |owner: Option<String>, path: &str, body: Value| {
                let body = Bytes::from(body.to_string());
                engine.ask(owner, true, true, path, body).await.unwrap()
            };
            let made = ask(
                None,
                "/v1/team/create",
                json!({"team_name": "ops", "human_label": DANA}),
            )
            .await;
            let team_ref = made["team_ref"].as_str().unwrap().to_owned();
            let owner = sha256_hex(made["credential"].as_str().unwrap());
            // The board is there from its first change on: this one says the lists that it begins with.
            let mut board = Board::default();
            let lists = board.lists.current.clone();
            let first = by_dana(|who| who.set_lists(&board, &lists).unwrap());
            ask(Some(owner.clone()), "/v1/board/push", pushed(&team_ref, &first)).await;
            board.put([(first.path.as_str(), first.bytes.as_slice())]);
            let open = ask(
                Some(owner.clone()),
                "/v1/board/open",
                json!({"team_ref": team_ref}),
            )
            .await;
            let secret = open["link"].as_str().unwrap().split_once('#').unwrap().1;
            let who = SignIn {
                identity: Identity::new("google", DANA, DANA, "dana@example.com"),
                link: Some(sha256_hex(secret)),
                browser: DANA.to_owned(),
                ..SignIn::default()
            };
            engine.app(AppAsk::SignIn(Box::new(who))).await.unwrap();
            let act = Act::Trial(
                team_ref.clone(),
                TRELLO.name.to_owned(),
                Some(For::Everybody),
                BTreeSet::new(),
            );
            let browser = Some(DANA.to_owned());
            engine.app(AppAsk::Act { browser, act }).await.unwrap();
            Self {
                engine,
                folds: Arc::new(Folds::new("app")),
                arrivals: Arc::default(),
                team_ref,
                owner,
                board,
                data,
            }
        }

        /// A member pushes a change that they make of the board as they have it.
        pub async fn pushes(&mut self, make: impl FnOnce(&mut Author<'_>, &Board) -> File) {
            let file = by_dana(|who| make(who, &self.board));
            let push = pushed(&self.team_ref, &file);
            let owner = Some(self.owner.clone());
            let asked = self
                .engine
                .ask(owner, true, true, "/v1/board/push", Bytes::from(push.to_string()));
            asked.await.unwrap();
            self.board.put([(file.path.as_str(), file.bytes.as_slice())]);
        }

        async fn adds(&mut self, number: i64, list: &str) {
            let fields = Fields {
                title: Some("Paint the boathouse".to_owned()),
                list: Some(list.to_owned()),
                ..Fields::default()
            };
            self.pushes(|who, board| who.add_numbered(board, number, fields).unwrap())
                .await;
        }

        async fn has_lists(&mut self, names: &[&str]) {
            self.pushes(|who, board| who.set_lists(board, &board.lists.named(names).unwrap()).unwrap())
                .await;
        }

        /// The board's lists by their names, each with how many work items are in it.
        async fn lists(&self) -> Vec<(String, usize)> {
            let question = super::super::board::Question::Board;
            let answer = self
                .folds
                .answer(&self.engine, Some(DANA.to_owned()), &self.team_ref, question);
            let board: Value = serde_json::from_str(&answer.await.unwrap()).unwrap();
            let items = board["items"].as_array().unwrap();
            let lists = board["lists"].as_array().unwrap().iter().map(|list| {
                let of = items.iter().filter(|item| item["list"] == list["key"]);
                (list["name"].as_str().unwrap().to_owned(), of.count())
            });
            lists.collect()
        }

        fn of(&self, board: &str) -> Of {
            (self.team_ref.clone(), board.to_owned())
        }

        /// The owner presses for a board of so many cards.
        async fn brings(&self, board: &str, cards: usize) {
            self.brings_as(source(board, cards), Answers::default())
                .await
                .unwrap();
        }

        /// The owner presses for a board as it was read.
        pub async fn brings_it(&self, reading: Arc<Reading>) {
            self.brings_read(reading, Answers::default()).await.unwrap();
        }

        async fn brings_as(&self, source: Source, answers: Answers) -> Result<(), Error> {
            self.brings_read(reading(&self.team_ref, source, ADDED), answers)
                .await
        }

        async fn brings_read(&self, reading: Arc<Reading>, answers: Answers) -> Result<(), Error> {
            self.brings_of(reading, answers, None).await
        }

        /// `whole`: the workspace that they press for, and not for the board alone.
        pub async fn brings_of(
            &self,
            reading: Arc<Reading>,
            answers: Answers,
            whole: Option<Whole>,
        ) -> Result<(), Error> {
            let readings = [Arc::clone(&reading)];
            let together = Together::of(vec![reading], Vec::new()).unwrap();
            let brought = (together, answers, whole);
            let brings = self
                .folds
                .bring(&self.engine, Some(DANA.to_owned()), &self.team_ref, brought);
            self.arrivals.bring(&readings, brings).await
        }

        /// The server was started again: what a page had is gone.
        fn starts_again(&mut self) {
            self.arrivals = Arc::default();
        }

        async fn at_work(&self, board: &str) -> Option<AtWork> {
            let all = self.engine.at_work().await.unwrap();
            all.into_iter().find(|work| work.board == board)
        }

        pub async fn works(&self, board: &str, there: &impl Reads) -> Option<Held> {
            let work = self.at_work(board).await.unwrap();
            let done = self.arrivals.work(&self.folds, &self.engine, there, &work).await;
            match done {
                Ok(()) => None,
                Err(Stopped::Held(why)) => Some(why),
                Err(Stopped::NotFollowed) => panic!("it is followed"),
            }
        }

        /// How many of the board's work items are from another tool.
        async fn cards(&self) -> usize {
            let question = super::super::board::Question::Followed(
                HashMap::new(),
                HashMap::new(),
                crate::trello::workspaces::ThereNow::default(),
                crate::jira::SpacesNow::default(),
            );
            let answer = self
                .folds
                .answer(&self.engine, Some(DANA.to_owned()), &self.team_ref, question);
            let answer: Value = serde_json::from_str(&answer.await.unwrap()).unwrap();
            let boards = answer["boards"].as_array().unwrap().iter();
            boards
                .map(|board| usize::try_from(board["cards"].as_u64().unwrap()).unwrap())
                .sum()
        }
    }

    /// A board that the server cannot go on with stays on its way, says why, and is all here once it can.
    #[tokio::test]
    async fn a_board_that_cannot_come_whole_is_never_said_to_be_here() {
        let mut rig = Rig::new("whole").await;
        rig.brings("b1", 3).await;
        rig.starts_again();
        let of = |source: Source, added: &str| {
            There(HashMap::from([(
                "b1".to_owned(),
                reading(&rig.team_ref, source, added),
            )]))
        };
        let mut closed = source("b1", 3);
        closed.boards[0].is_closed = true;
        let tries = [
            (There::default(), Held::By(Trouble::Gone)),
            (of(closed, ADDED), Held::Closed),
            (of(source("b1", 10_001), ADDED), Held::NoRoom),
            (of(source("b1", 3), "2026-12-30T09:00:00Z"), Held::Again),
        ];
        for (there, why) in tries {
            assert_eq!(rig.works("b1", &there).await, Some(why));
            assert_eq!(rig.cards().await, 0, "{why:?}");
        }
        let there = of(source("b1", 3), ADDED);
        assert_eq!(rig.works("b1", &there).await, None);
        assert!(rig.at_work("b1").await.is_none());
        assert_eq!(rig.cards().await, 3);
        // A press for a board that is here keeps nothing of what the page had.
        rig.brings("b1", 3).await;
        assert!(held(&rig.arrivals.given).is_empty());
    }

    /// What the owner was shown is what comes, whatever became of the board here since the press, and also after a stop.
    #[tokio::test]
    async fn a_board_comes_as_it_was_shown_when_the_first_work_item_is_before_it() {
        for stops in [false, true] {
            let mut rig = Rig::empty(if stops { "first-stop" } else { "first" }).await;
            rig.brings("b1", 3).await;
            rig.adds(900, "doing").await;
            let there = There(HashMap::from([(
                "b1".to_owned(),
                reading(&rig.team_ref, source("b1", 3), ADDED),
            )]));
            if stops {
                rig.starts_again();
            }
            assert_eq!(rig.works("b1", &there).await, None);
            let lists = [("Doing".to_owned(), 1), ("Ideas".to_owned(), 3)];
            assert_eq!(rig.lists().await, lists);
        }
    }

    /// One that cannot come as it was shown does not come, neither by the press nor by what the server does after it.
    #[tokio::test]
    async fn a_board_whose_list_here_is_gone_waits_with_nothing_written() {
        let mut rig = Rig::new("gone").await;
        let to_doing = || Answers {
            lists: BTreeMap::from([("b1-list".to_owned(), Goes::To("doing".to_owned()))]),
            ..Answers::default()
        };
        rig.brings_as(source("b1", 3), to_doing()).await.unwrap();
        rig.has_lists(&["Todo", "Done"]).await;
        let there = There(HashMap::from([(
            "b1".to_owned(),
            reading(&rig.team_ref, source("b1", 3), ADDED),
        )]));
        assert_eq!(rig.works("b1", &there).await, Some(Held::Lists));
        assert_eq!(rig.cards().await, 0);
        rig.has_lists(&["Todo", "Doing", "Done"]).await;
        assert_eq!(rig.works("b1", &there).await, None);
        let lists = [("Todo", 1), ("Doing", 3), ("Done", 0)];
        assert_eq!(
            rig.lists().await,
            lists.map(|(name, items)| (name.to_owned(), items))
        );

        // And by the press, for one that was looked at while the list was there.
        rig.has_lists(&["Todo", "Done"]).await;
        let shown = Shown {
            goes: BTreeMap::from([("b2-list".to_owned(), "none".to_owned())]),
            ..Shown::default()
        };
        let answers = Answers {
            shown: Some(shown),
            ..Answers::default()
        };
        let refused = rig.brings_as(source("b2", 3), answers).await.unwrap_err();
        assert!(format!("{refused:?}").contains("lists_changed"), "{refused:?}");
        assert!(rig.at_work("b2").await.is_none());
    }

    /// A board with these lists, whose cards are in one after the other.
    fn in_lists(board: &str, cards: usize, lists: &[&str]) -> Source {
        let mut source = source(board, cards);
        let list = |name: &&str| SourceList {
            id: format!("{board}-{name}"),
            name: (*name).to_owned(),
            is_archived: false,
            ..SourceList::default()
        };
        let there = &mut source.boards[0];
        there.lists = lists.iter().map(list).collect();
        for (nth, card) in there.cards.iter_mut().enumerate() {
            card.list.clone_from(&there.lists[nth % lists.len()].id);
        }
        source
    }

    /// The first work item stands in a list that the board goes to. It is moved on before the first card, and no list has changed.
    #[tokio::test]
    async fn a_board_comes_into_a_list_that_held_work_when_it_was_brought() {
        let mut rig = Rig::empty("moved-on").await;
        let there = in_lists("b1", 4, &["Ideas", "Doing"]);
        let connection = brigade_connect::connection_of(&rig.team_ref, THERE, "w1");
        let here = brigade_connect::arrive::Here {
            board: &rig.board,
            people: &[],
            known: None,
            connection: &connection,
            read_at: brigade_board::time::Instant::parse(ADDED).unwrap(),
            numbers: Numbered::Kept,
        };
        let shown = brigade_connect::arrive(&there, &here, &Answers::default()).shown();
        rig.adds(900, "doing").await;
        let answers = Answers {
            shown: Some(shown),
            ..Answers::default()
        };
        rig.brings_as(there.clone(), answers).await.unwrap();
        let first = rig.board.items().next().unwrap().id.clone();
        let done = Fields {
            list: Some("done".to_owned()),
            ..Fields::default()
        };
        rig.pushes(|who, board| who.change(board.item(&first).unwrap(), Some(done), "").unwrap())
            .await;
        let reads = There(HashMap::from([(
            "b1".to_owned(),
            reading(&rig.team_ref, there, ADDED),
        )]));
        assert_eq!(rig.works("b1", &reads).await, None);
        assert_eq!(rig.cards().await, 4);
        let lists = [("Ideas", 2), ("Doing", 2), ("Done", 1)];
        assert_eq!(
            rig.lists().await,
            lists.map(|(name, items)| (name.to_owned(), items))
        );
    }

    /// What is here from before the team let go of a board does not make its list come back without its owner's word.
    #[tokio::test]
    async fn a_board_that_is_brought_again_waits_as_well_when_its_list_is_gone() {
        let mut rig = Rig::new("again").await;
        let to_doing = || Answers {
            lists: BTreeMap::from([("b1-list".to_owned(), Goes::To("doing".to_owned()))]),
            ..Answers::default()
        };
        rig.brings_as(source("b1", 2), to_doing()).await.unwrap();
        let none = There::default();
        assert_eq!(rig.works("b1", &none).await, None);
        let of = (DANA.to_owned(), rig.team_ref.clone());
        let let_go = ConnectionAsk::LetGo(Some(of.0), of.1, THERE.key, "b1".to_owned());
        rig.engine.connection(let_go).await.unwrap();
        assert_eq!(rig.works("b1", &none).await, None);
        rig.brings_as(source("b1", 5), to_doing()).await.unwrap();
        rig.has_lists(&["Todo", "Done"]).await;
        assert_eq!(rig.works("b1", &none).await, Some(Held::Lists));
        assert!(rig.lists().await.iter().all(|(name, _)| name != "Doing"));
    }

    /// Boards that cannot go on hold up no other, however many they are, and are left alone for a while.
    #[tokio::test]
    async fn boards_that_cannot_go_on_hold_up_no_other() {
        let mut rig = Rig::new("others").await;
        let stuck: Vec<String> = (0..=AT_ONCE).map(|nth| format!("a{nth}")).collect();
        for board in &stuck {
            rig.brings(board, 1).await;
        }
        rig.brings("z", 2).await;
        rig.starts_again();
        let there = There(HashMap::from([(
            "z".to_owned(),
            reading(&rig.team_ref, source("z", 2), ADDED),
        )]));
        let (stop, stopping) = watch::channel(false);
        let run = tokio::spawn(Arc::clone(&rig.arrivals).run(
            Arc::clone(&rig.folds),
            rig.engine.clone(),
            Arc::new(there),
            stopping,
        ));
        let deadline = Instant::now() + Duration::from_secs(120);
        let is_left = |rig: &Rig| {
            let stand = rig.arrivals.stand(&rig.team_ref);
            let gone = Some(Held::By(Trouble::Gone));
            stuck
                .iter()
                .all(|board| stand.get(board).is_some_and(|one| one.held == gone))
        };
        while rig.at_work("z").await.is_some() || !is_left(&rig) {
            assert!(Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(rig.cards().await, 2);
        let now = Instant::now();
        assert!(rig.arrivals.is_left(&rig.of("a0"), Stage::Arriving, now));
        assert!(
            !rig.arrivals.is_left(&rig.of("a0"), Stage::Leaving, now),
            "letting go of it waits for nothing"
        );
        stop.send_replace(true);
        run.await.unwrap();
    }

    /// However many boards a team brings, another team's finds a place, and what a team lets go of waits for no arrival.
    #[test]
    fn one_board_of_a_team_arrives_at_a_time() {
        let arrivals = Arrivals::default();
        let of = |team: &str, board: &str| (team.to_owned(), board.to_owned());
        assert!(arrivals.begins(&of("a", "1"), Stage::Arriving));
        assert!(!arrivals.begins(&of("a", "2"), Stage::Arriving));
        // The archived cards of a board take long, and none waits for them but those of another.
        assert!(arrivals.begins(&of("a", "4"), Stage::Here));
        assert!(!arrivals.begins(&of("a", "5"), Stage::Here));
        assert!(!arrivals.begins(&of("a", "1"), Stage::Leaving), "one does it");
        assert!(arrivals.begins(&of("a", "3"), Stage::Leaving));
        assert!(arrivals.begins(&of("b", "1"), Stage::Arriving));
        drop(Busy(&arrivals, of("a", "1")));
        assert!(arrivals.begins(&of("a", "2"), Stage::Arriving));
    }

    #[test]
    fn the_app_has_a_name_for_each_reason() {
        let shapes = include_str!("../../../../app/src/shapes.ts");
        let of = shapes.split("export type Held = ").nth(1).unwrap();
        let mut theirs: Vec<&str> = of.split(';').next().unwrap().split(" | ").collect();
        let by = [
            Trouble::Gone,
            Trouble::Refused,
            Trouble::Busy,
            Trouble::Late,
            Trouble::Down,
            Trouble::TooLarge,
        ];
        let others = [
            Held::NoAccount,
            Held::Again,
            Held::Lists,
            Held::Closed,
            Held::NoRoom,
            Held::Hour,
            Held::Fault,
        ];
        let all = by.into_iter().map(Held::By).chain(others);
        let mut ours: Vec<String> = all.map(|why| format!("{:?}", why.name())).collect();
        theirs.sort_unstable();
        ours.sort_unstable();
        assert_eq!(theirs, ours);
    }

    #[test]
    fn a_board_is_left_longer_each_time_and_an_hour_at_most() {
        let arrivals = Arrivals::default();
        let of = ("t".to_owned(), "b".to_owned());
        for minutes in [1, 2, 4, 8, 16, 32, 60, 60] {
            let now = Instant::now();
            arrivals.leave(of.clone(), Stage::Arriving, Held::Fault);
            let wait = held(&arrivals.left)[&(of.clone(), Stage::Arriving)].until - now;
            assert_eq!((wait.as_secs() + 30) / 60, minutes);
        }
    }
}
