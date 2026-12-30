//! Keeps the boards of other tools that are here in step: what changes there changes on the team's board.
//!
//! Once a minute one question says which of all boards changed. A call from there says it sooner, and which card: it is believed no
//! further than to look. Once an hour, after a start and after a longer time without an answer, a board is read whole. Whatever had it look,
//! what is there is held against what was there last (`brigade_connect::follow`), so that a call that never came is no loss
//! and one that came twice changes nothing.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::people::PersonElsewhere;
use brigade_board::time::Instant as Moment;
use brigade_connect::arrive::{Left, board_name};
use brigade_connect::source::Source;
use brigade_connect::{Answers, Following, arrive_among, follow, settled};
use brigade_core::connections::{Cut, Found};
use brigade_core::people::{Known, instant};
use tokio::sync::{Notify, SemaphorePermit, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::arrivals::{Arrivals, Far, Held, Of, Stopped};
use super::board::{Coming, Folds, Looking};
use super::kept::{Disk, Kept};
use crate::engine::{AtWork, Client, ConnectionAsk};
use crate::note::{note, now};
use crate::trello::looks::{Look, Pulse, Rows, What};
use crate::trello::{Trello, Trouble};

/// How often all boards are asked after.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How often a board is read whole, for what moves no time there: the name of a label, and who is on the board.
const WHOLE_EVERY: Duration = Duration::from_secs(60 * 60);

/// How long a call from there waits for others: one act of somebody's can make several.
const SETTLES: Duration = Duration::from_millis(400);

/// After how many seconds without an answer a board is read whole, and after how many it was behind.
const BREAK: i64 = 10 * 60;
const BEHIND: i64 = 3 * 60;

/// How much earlier than the last look the history is asked for: the clocks there and here are not one.
const OVERLAP: i64 = 10 * 60;

/// How long a board is left after something that the next minute will not mend, twice as long each time.
const LEFT_FIRST: Duration = Duration::from_secs(60);
const LEFT_AT_MOST: Duration = Duration::from_secs(60 * 60);

/// How often a look asks for cards that it had no word of.
const ROUNDS: usize = 3;

/// How a board that is here stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Standing {
    /// When it was last in step, and when a change came last.
    pub read: Option<Moment>,
    pub changed: Option<Moment>,
    /// Why it was not read the last time.
    pub held: Option<Held>,
    /// After it was behind: when it was in step again, and how many cards had changed.
    pub came: Option<(Moment, usize)>,
    /// What did not come of it, or not whole.
    pub left: Vec<Left>,
}

/// What is known of one board since the server was started.
#[derive(Default)]
struct Its {
    kept: Kept,
    stands: Standing,
    rows: Option<Rows>,
    /// How the board was there when it was looked at last.
    as_it_is: String,
    whole: Option<Instant>,
    /// Who was made known on the team's board.
    met: BTreeSet<(String, String)>,
    /// Until when it is left alone, and how often it was.
    until: Option<Instant>,
    times: u32,
}

/// What a look goes on with, and what the last one of it came to.
struct Came {
    changes: brigade_connect::Changes,
    beside: (String, u64),
    left: Option<Vec<Left>>,
}

/// What the follower works with.
#[derive(Clone)]
pub struct With {
    pub folds: Arc<Folds>,
    pub engine: Client,
    pub trello: Arc<Trello>,
    pub arrivals: Arc<Arrivals>,
    pub disk: Arc<Disk>,
}

#[derive(Default)]
pub struct Follower {
    its: Mutex<HashMap<Of, Its>>,
    /// The cards that calls from there named, by their boards there. None named is that something else of the board changed.
    heard: Mutex<BTreeMap<String, BTreeSet<String>>>,
    busy: Mutex<HashSet<Of>>,
    /// For which boards the tool was told to call, and when.
    called: Mutex<Option<(BTreeSet<String>, Instant)>>,
    wake: Notify,
}

/// What a lock holds. Nothing here is half done when its holder ends.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The board that is looked at, until this ends.
struct Busy(Arc<Follower>, Of);

impl Drop for Busy {
    fn drop(&mut self) {
        held(&self.0.busy).remove(&self.1);
        // A call that came meanwhile has waited for this.
        if !held(&self.0.heard).is_empty() {
            self.0.wake.notify_one();
        }
    }
}

fn of(work: &AtWork) -> Of {
    (work.team_ref.clone(), work.board.clone())
}

fn seconds_since(at: Moment) -> i64 {
    instant(now()).seconds - at.seconds
}

impl Its {
    fn start(work: &AtWork, disk: &Disk) -> Self {
        let kept = disk.kept(&work.connection, &work.board);
        let stands = Standing {
            read: disk.read_at(&work.connection, &work.board),
            changed: kept.changed,
            ..Standing::default()
        };
        Self {
            kept,
            stands,
            ..Self::default()
        }
    }

    fn is_behind(&self, by: i64) -> bool {
        self.stands.read.is_some_and(|read| seconds_since(read) >= by)
    }

    /// What there is to look at: nothing when the board is as it was, or is left alone for a while.
    fn what(&mut self, pulse: Option<&Pulse>, heard: Option<&BTreeSet<String>>) -> Option<What> {
        if self.until.is_some_and(|until| Instant::now() < until) {
            return None;
        }
        let is_due = self.whole.is_none_or(|at| Instant::now() >= at + WHOLE_EVERY);
        let Some(rows) = self.rows.as_ref().filter(|_| !is_due && !self.is_behind(BREAK)) else {
            return Some(What::Whole);
        };
        let is_other = pulse.is_some_and(|pulse| pulse.as_it_is != self.as_it_is);
        match heard {
            _ if is_other => Some(What::Changed(rows.clone())),
            Some(cards) if cards.is_empty() => Some(What::Changed(rows.clone())),
            Some(cards) => Some(What::Cards(cards.clone(), rows.clone())),
            None => {
                if pulse.is_some() {
                    self.in_step(0);
                }
                None
            }
        }
    }

    /// It is in step now, with so many cards that changed.
    fn in_step(&mut self, cards: usize) {
        let now = instant(now());
        if self.is_behind(BEHIND) {
            self.stands.came = Some((now, cards));
        }
        self.stands.read = Some(now);
        self.stands.held = None;
        if cards > 0 {
            self.stands.changed = Some(now);
        }
        (self.until, self.times) = (None, 0);
    }

    fn stopped(&mut self, why: Held) {
        if self.stands.held != Some(why) {
            note(&format!(
                "a board of another tool is not read now: {}",
                why.name()
            ));
        }
        self.stands.held = Some(why);
        // Where the tool does not answer the next minute asks again. Else it is a board's own trouble.
        if !matches!(
            why,
            Held::By(Trouble::Busy | Trouble::Late | Trouble::Down | Trouble::Refused)
        ) {
            let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(self.times));
            self.until = Some(Instant::now() + wait.min(LEFT_AT_MOST));
            self.times += 1;
        }
    }
}

impl Follower {
    /// How the boards of a team stand that are here, by their ids there.
    pub fn stand(&self, team_ref: &str) -> HashMap<String, Standing> {
        let its = held(&self.its);
        let its = its.iter().filter(|((team, _), _)| team == team_ref);
        its.map(|((_, board), its)| (board.clone(), its.stands.clone()))
            .collect()
    }

    /// Somebody there changed something: a card, or the board.
    pub fn heard(&self, board: &str, card: Option<&str>) {
        let mut heard = held(&self.heard);
        let cards = heard.entry(board.to_owned()).or_default();
        cards.extend(card.map(str::to_owned));
        self.wake.notify_one();
    }

    /// A board is to be looked at now, as after its owner had it go on.
    pub fn look(&self) {
        self.wake.notify_one();
    }

    /// Keeps the boards in step until the server stops.
    pub async fn run(self: Arc<Self>, with: With, mut stopping: watch::Receiver<bool>) {
        let mut every = tokio::time::interval(LOOK_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let is_minute = tokio::select! {
                _ = every.tick() => true,
                () = with.arrivals.came() => false,
                () = self.wake.notified() => false,
                _ = stopping.wait_for(|stopping| *stopping) => return,
            };
            if !is_minute {
                tokio::time::sleep(SETTLES).await;
            }
            // One board that takes its time keeps none of the others waiting.
            self.pass(&with, is_minute, &stopping).await;
        }
    }

    /// Asks after all boards, or after those that were heard of, and goes to look at those that changed.
    async fn pass(
        self: &Arc<Self>,
        with: &With,
        is_minute: bool,
        stopping: &watch::Receiver<bool>,
    ) -> Vec<JoinHandle<()>> {
        let Ok(all) = with.engine.here().await else {
            return Vec::new();
        };
        let mut heard = std::mem::take(&mut *held(&self.heard));
        self.forget(with, &all, is_minute).await;
        let all = all
            .into_iter()
            .filter(|work| work.is_on && work.followed.paused.is_none());
        let all: Vec<AtWork> = all.collect();
        if is_minute {
            self.is_called_for(with, &all).await;
        }
        if all.is_empty() {
            return Vec::new();
        }
        let is_new = |work: &AtWork| !held(&self.its).contains_key(&of(work));
        // One that has just come, or goes on again, is asked after at once.
        let asks = is_minute || all.iter().any(|work| is_new(work) && work.followed.cut.is_none());
        let pulses = match asks {
            false => None,
            true => match with.trello.pulses().await {
                Ok(pulses) => Some(pulses),
                Err(trouble) => {
                    for work in all.iter().filter(|work| work.followed.cut.is_none()) {
                        self.at(with, work, |its| its.stopped(Held::By(trouble)));
                    }
                    held(&self.heard).append(&mut heard);
                    return Vec::new();
                }
            },
        };
        let mut looks = Vec::new();
        for work in all {
            let pulse = pulses.as_ref().and_then(|all| all.get(&work.board));
            let is_read = match &pulses {
                Some(_) => self.may_be_read(with, &work, pulse).await,
                None => work.followed.cut.is_none(),
            };
            if !is_read {
                continue;
            }
            let its = heard.get(&work.board);
            if !held(&self.busy).insert(of(&work)) {
                if let Some(cards) = its {
                    let mut heard = held(&self.heard);
                    heard
                        .entry(work.board.clone())
                        .or_default()
                        .extend(cards.iter().cloned());
                }
                continue;
            }
            let busy = Busy(Arc::clone(self), of(&work));
            let Some(what) = self.at(with, &work, |one| one.what(pulse, its)) else {
                continue;
            };
            let (this, with, mut stopping) = (Arc::clone(self), with.clone(), stopping.clone());
            let as_it_is = pulse.map(|pulse| pulse.as_it_is.clone());
            looks.push(tokio::spawn(async move {
                let _busy = busy;
                let looked = tokio::select! {
                    looked = this.looks(&with, &work, what, as_it_is) => looked,
                    _ = stopping.wait_for(|stopping| *stopping) => return,
                };
                match looked {
                    Ok(()) => {}
                    Err(Stopped::Held(why)) => this.at(&with, &work, |its| its.stopped(why)),
                    // One that was let go of meanwhile, or turned off, is no trouble.
                    Err(Stopped::NotFollowed) => drop(held(&this.its).remove(&of(&work))),
                }
            }));
        }
        looks
    }

    /// Has the tool call for the boards that are read, when they are others than they were, and once an hour whatever it was told: it
    /// forgets by itself.
    async fn is_called_for(&self, with: &With, all: &[AtWork]) {
        let boards = all.iter().filter(|work| work.followed.cut.is_none());
        let boards: BTreeSet<String> = boards.map(|work| work.board.clone()).collect();
        {
            let mut called = held(&self.called);
            let is_so = match &*called {
                Some((had, at)) => *had == boards && Instant::now() < *at + WHOLE_EVERY,
                None => boards.is_empty(),
            };
            if is_so {
                return;
            }
            *called = Some((boards.clone(), Instant::now()));
        }
        let trello = Arc::clone(&with.trello);
        let calls = async move { trello.is_called_for(&boards).await };
        if let Err(trouble) = calls.await {
            note(&format!(
                "Trello was not told to call for each board: {}",
                trouble.name()
            ));
        }
    }

    /// Does something with what is known of a board, which is read from the disk the first time.
    fn at<T>(&self, with: &With, work: &AtWork, does: impl FnOnce(&mut Its) -> T) -> T {
        let mut its = held(&self.its);
        let one = its
            .entry(of(work))
            .or_insert_with(|| Its::start(work, &with.disk));
        does(one)
    }

    /// Forgets the boards that are followed no more, and once a minute keeps when the others were in step.
    async fn forget(&self, with: &With, all: &[AtWork], is_minute: bool) {
        let followed: HashSet<Of> = all.iter().map(of).collect();
        let read = {
            let mut its = held(&self.its);
            its.retain(|of, _| followed.contains(of));
            let read = all.iter().filter_map(|work| {
                let read = its.get(&of(work))?.stands.read?;
                Some(((work.connection.clone(), work.board.clone()), read))
            });
            read.collect::<BTreeMap<_, _>>()
        };
        if !is_minute {
            return;
        }
        let disk = Arc::clone(&with.disk);
        let all = all
            .iter()
            .map(|work| (work.connection.clone(), work.board.clone()));
        let all: BTreeSet<(String, String)> = all.collect();
        on_disk(move || disk.read_now(&read, &all)).await;
    }

    /// Whether the server may read a board, by what the question for all boards said of it, which is written down where it changed.
    async fn may_be_read(&self, with: &With, work: &AtWork, pulse: Option<&Pulse>) -> bool {
        let had = work.followed.cut.as_ref().map(|cut| cut.is);
        let is = match pulse {
            None if had == Some(Cut::TakenOff) => had,
            // It is on no list of the account's: whether it was taken off, the board itself says.
            None => match with.trello.is_on(&work.board).await {
                Ok(false) => Some(Cut::TakenOff),
                Err(trouble) => {
                    self.at(with, work, |its| its.stopped(Held::By(trouble)));
                    return false;
                }
                Ok(true) => return false,
            },
            Some(_) if had.is_some_and(Cut::is_for_the_owner) => Some(Cut::AddedAgain),
            Some(pulse) if pulse.is_closed => Some(Cut::Closed),
            Some(pulse) if pulse.workspace != work.workspace => Some(Cut::MovedAway),
            Some(_) => None,
        };
        if is != had {
            let found = Found {
                cut: Some(is),
                ..Found::default()
            };
            if tells(with, work, found).await.is_err() {
                return false;
            }
        }
        is.is_none()
    }

    /// Looks at a board, and writes what changed.
    async fn looks(
        &self,
        with: &With,
        work: &AtWork,
        what: What,
        as_it_is: Option<String>,
    ) -> Result<(), Stopped> {
        let place = with.arrivals.place().await;
        let begun = instant(now());
        let mut kept = self.at(with, work, |its| its.kept.clone());
        let since = kept.looked.unwrap_or_else(|| instant(work.followed.since));
        let since = Moment {
            seconds: since.seconds - OVERLAP,
            nanos: 0,
        };
        let added = (since, &work.followed.words, work.followed.added.as_str());
        let asked = with.trello.look_again(&work.board, added, what).await;
        // Taken off and added again it can be another team's by now, so nothing of it is read.
        let Some(mut look) = asked.map_err(|trouble| Stopped::Held(Held::By(trouble)))? else {
            let found = Found {
                cut: Some(Some(Cut::AddedAgain)),
                ..Found::default()
            };
            return tells(with, work, found).await;
        };
        self.meets(with, work, &look.source).await?;

        let (mut place, mut cards, mut left) = (Some(place), 0, None);
        for round in 1..=ROUNDS {
            let came = write(with, work, (&look, begun), &kept, place.take().flatten()).await?;
            let Came {
                changes,
                beside,
                left: more,
            } = came;
            cards += changes.cards;
            left = left.or(more);
            take(&mut kept, &changes, beside);
            if changes.goes != work.followed.goes {
                let found = Found {
                    goes: Some(changes.goes),
                    ..Found::default()
                };
                tells(with, work, found).await?;
            }
            if changes.unsure.is_empty() || round == ROUNDS {
                break;
            }
            let asked = with
                .trello
                .look_for_cards(&work.board, &mut look, &changes.unsure)
                .await;
            asked.map_err(|trouble| Stopped::Held(Held::By(trouble)))?;
        }
        let name = look
            .source
            .boards
            .first()
            .map(|board| board_name(board, look.source.tool));
        if let Some(name) = name.filter(|name| *name != work.followed.name) {
            let found = Found {
                name: Some(name),
                ..Found::default()
            };
            tells(with, work, found).await?;
        }

        kept.looked = Some(begun);
        if cards > 0 {
            kept.changed = Some(instant(now()));
        }
        let (disk, connection, board) = (
            Arc::clone(&with.disk),
            work.connection.clone(),
            work.board.clone(),
        );
        let keeps = kept.clone();
        on_disk(move || disk.keep(&connection, &board, &keeps)).await;
        self.at(with, work, |its| {
            its.kept = kept;
            its.rows = Some(look.rows);
            if look.is_whole {
                its.whole = Some(Instant::now());
            }
            if let Some(as_it_is) = as_it_is {
                its.as_it_is = as_it_is;
            }
            its.in_step(cards);
            its.takes_left(look.is_whole, left.unwrap_or_default());
        });
        Ok(())
    }

    /// Has whoever is new on the board there be known on the team's board, before their cards come.
    async fn meets(&self, with: &With, work: &AtWork, source: &Source) -> Result<(), Stopped> {
        let people = source.boards.iter().flat_map(|board| &board.people);
        let known = people.map(|person| Known {
            elsewhere: PersonElsewhere {
                tool: source.tool.key.to_owned(),
                id: person.id.clone(),
                name: person.username.clone(),
            },
            name: person.name.clone(),
            is: None,
        });
        let is = |known: &Known| (known.elsewhere.id.clone(), known.name.clone());
        let known: Vec<Known> = self.at(with, work, |its| {
            known.filter(|known| !its.met.contains(&is(known))).collect()
        });
        if known.is_empty() {
            return Ok(());
        }
        let met: Vec<(String, String)> = known.iter().map(is).collect();
        let (team, connection, board) = (work.team_ref.clone(), work.connection.clone(), work.board.clone());
        let meet = ConnectionAsk::Meet(team, connection, board, known);
        with.engine.connection(meet).await?;
        self.at(with, work, |its| its.met.extend(met));
        Ok(())
    }
}

impl Its {
    /// Takes in what does not come, or not whole: of a whole board all of it, else that of the cards that were read.
    fn takes_left(&mut self, is_whole: bool, left: Vec<Left>) {
        if is_whole {
            self.stands.left = left;
            return;
        }
        let of: BTreeSet<Option<i64>> = left.iter().map(|one| one.card).collect();
        let more = left.into_iter().filter(|one| one.card.is_some());
        self.stands.left.retain(|one| !of.contains(&one.card));
        self.stands.left.extend(more);
        self.stands.left.sort();
    }
}

/// Tells the engine what was found out about a board.
async fn tells(with: &With, work: &AtWork, found: Found) -> Result<(), Stopped> {
    let (team, connection, board) = (work.team_ref.clone(), work.connection.clone(), work.board.clone());
    let ask = ConnectionAsk::Found(team, connection, board, found);
    with.engine.connection(ask).await?;
    Ok(())
}

/// Does something with a file beside the requests. That it could not be done is said in the log, and is no trouble for the board.
async fn on_disk(does: impl FnOnce() -> Result<(), String> + Send + 'static) {
    if let Ok(Err(why)) = tokio::task::spawn_blocking(does).await {
        note(&why);
    }
}

/// Takes over the prints of a look whose changes are written.
fn take(kept: &mut Kept, changes: &brigade_connect::Changes, beside: (String, u64)) {
    if kept.prints_beside(&beside.0, beside.1).is_none() {
        kept.prints.clear();
    }
    kept.beside = beside;
    for (card, print) in &changes.prints {
        match print {
            Some(print) => kept.prints.insert(card.clone(), *print),
            None => kept.prints.remove(card),
        };
    }
}

/// Writes what a look comes to on the team's board as it stands.
async fn write(
    with: &With,
    work: &AtWork,
    (look, read_at): (&Look, Moment),
    kept: &Kept,
    place: Option<SemaphorePermit<'_>>,
) -> Result<Came, Stopped> {
    let all = with.engine.here().await?;
    let followed = all.into_iter().filter(|one| one.connection == work.connection);
    let followed: BTreeSet<String> = followed.map(|one| one.board).collect();
    let came = Arc::new(Mutex::new(None));
    let says = Arc::clone(&came);
    let (source, kept) = (Arc::clone(&look.source), kept.clone());
    let (connection, goes) = (work.connection.clone(), work.followed.goes.clone());
    let (since, key) = (instant(work.followed.since), with.disk.key);
    let made = move |here: &Looking, _: Moment| {
        let people = here.people();
        let its = here.here(&people, &connection, read_at);
        let (board, position) = here.stands();
        let none = BTreeMap::new();
        let following = Following {
            goes: &goes,
            since,
            prints: kept.prints_beside(board, position).unwrap_or(&none),
            key: &key,
            followed: &followed,
        };
        let mut changes = follow(&source, &its, &following)?;
        let answers = Answers {
            lists: settled(&changes.goes, its.board),
            ..Answers::default()
        };
        let coming = Coming {
            files: std::mem::take(&mut changes.files),
            goes: changes.goes.clone(),
            is: Far::default(),
        };
        let mut says = held(&says);
        let left = says.as_ref().and_then(|had: &Came| had.left.clone());
        // When the board went on under it, it is made anew, and what was written already is not counted again.
        let cards = says
            .as_ref()
            .map_or(0, |had| had.changes.cards)
            .max(changes.cards);
        changes.cards = cards;
        *says = Some(Came {
            left: left.or_else(|| Some(arrive_among(&source, &its, &answers).left)),
            changes,
            beside: (board.to_owned(), position),
        });
        Ok(coming)
    };
    with.arrivals
        .write(&with.folds, &with.engine, (work, place), made)
        .await?;
    let came = held(&came).take();
    came.ok_or(Stopped::Held(Held::Fault))
}
