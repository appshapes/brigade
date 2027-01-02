//! Keeps the boards of other tools that are here in step: what changes there changes on the team's board.
//!
//! Once a minute one question says which of all boards changed. A call from there says it sooner, and which card: it is believed no
//! further than to look. Once an hour, after a start and after a longer time without an answer, a board is read whole. Whatever had it look,
//! what is there is held against what was there last (`brigade_connect::follow`), so that a call that never came is no loss
//! and one that came twice changes nothing.

mod files;
mod gives;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::Board;
use brigade_board::elsewhere::Elsewhere;
use brigade_board::people::PersonElsewhere;
use brigade_board::time::Instant as Moment;
use brigade_connect::arrive::{Left, board_name, labels_of, words_there};
use brigade_connect::back::{
    Back, Between, Field, Goes, Marks, Stayed, Stays, Way, Went, due, marks, way as way_back,
};
use brigade_connect::copies::{Issue, Those};
use brigade_connect::jira::{JIRA, went_since};
use brigade_connect::made::{New, QUIET_AT_MOST};
use brigade_connect::numbers::settle;
use brigade_connect::releases::ReleasesHere;
use brigade_connect::source::{Behind, End, GoneFiles, Label, Source, SourceBoard, SourceTag};
use brigade_connect::tells::{Ask, Requests, Write};
use brigade_connect::withheld::looked_through;
use brigade_connect::{Answers, Following, Shown, arrive_among, follow};
use brigade_core::connections::{BETWEEN_TWO, Cut, Found, Stage};
use brigade_core::people::{Known, instant};
use brigade_core::time::Timestamp;
use tokio::sync::{Notify, SemaphorePermit, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use self::files::Files;
pub use self::files::{Stand, Tried};
use self::gives::{Given, Gives, Waits};
use super::arrivals::{Arrivals, Far, Held, Of, Stopped};
use super::asked::Asking;
use super::board::{Coming, Folds, Looking};
use super::kept::{Disk, Kept, on_disk};
use crate::engine::{AtWork, Client, ConnectionAsk};
use crate::note::{note, now};
use crate::store::Store;
use crate::tool::{NotDone, There};
use crate::trello::looks::{Bar, Look, Pulse, Rows, What};
use crate::trello::{TRIES, Trello, Trouble};

mod hidden;
pub mod makes;

/// How often all boards are asked after.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How often the tool is told again for which boards to call, and how often the files of a board are gone through.
const WHOLE_EVERY: Duration = Duration::from_secs(60 * 60);

/// After how long the tool is told again to call, when it was not told before.
const TOLD_AGAIN: Duration = Duration::from_secs(10 * 60);

/// How long a call from there waits for others: one act of somebody's can make several.
const SETTLES: Duration = Duration::from_millis(400);

/// After how many seconds without an answer a board is read whole, and after how many it was behind.
const BREAK: i64 = 10 * 60;
const BEHIND: i64 = 3 * 60;

/// How long a board is left after something that the next minute will not mend, twice as long each time.
const LEFT_FIRST: Duration = Duration::from_secs(60);
const LEFT_AT_MOST: Duration = Duration::from_secs(60 * 60);

/// How many cards what is changed here goes to before they are read again.
const AT_ONCE: usize = 20;

/// Within which time all that was not answered is one silence.
const SILENT_AS_ONE: Duration = Duration::from_secs(30);

/// The longest where the tool alone is silent about it.
const SILENT_AT_MOST: Duration = Duration::from_secs(10 * 60);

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
    /// The cards that are archived there, by their ids, as it was read whole last; whether they are here is another thing.
    pub archived: Arc<Vec<String>>,
    /// The colours that its labels have there, by the tags that they are here; none before it was read whole.
    pub colours: Option<BTreeMap<String, String>>,
    /// What was changed here and does not go there.
    pub stays: Vec<Stayed>,
    /// What keeps all of it from going there.
    pub bar: Option<Bar>,
    /// The work items of the team whose card is on its way, by their ids.
    pub on_their_way: BTreeSet<String>,
    /// Since when it is looked at, when this was asked, and when a card was made there last.
    pub looks: Option<Moment>,
    pub asked: Option<Moment>,
    pub made: Option<Moment>,
    /// Its lists there that are not archived, in their order: each by its id and its name.
    pub lists: Vec<(String, String)>,
    /// The id of the work item that a card was asked for there and that the tool has not said of yet whether it has one.
    pub waits_for: Option<String>,
    /// How the files on its cards stand; none where the team has files off, and before it was read whole.
    pub files: Option<Stand>,
    /// How those stand that were added here; none where the team has files off, and before it was read whole.
    pub given: Option<Given>,
    /// By the card that was made for a work item while files went there, since when they did: all its files go.
    pub along: BTreeMap<String, Moment>,
    /// Of a space of Jira that was read: how many issues only some may read, and up to how many more Jira does not show.
    pub closed: Option<(usize, usize)>,
    /// What ends work there, where each has a name of its own, as the board was read last.
    pub ends: Vec<End>,
    /// What new work becomes there, where a board has several types: its id, and its name as the board was read last.
    pub new_as: Option<(String, String)>,
    /// The issues of such a space that stay there because their copies here are not clear.
    pub copies: Arc<Vec<Issue>>,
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
    /// The labels that its cards had when it was read whole, and those that were read since, with the tool's own words for them.
    labels: (Vec<Label>, Vec<SourceTag>),
    /// Who was made known on the team's board, by their ids there, and as what: the name that they are shown by, and the one that
    /// they sign in with.
    met: BTreeMap<String, (String, String)>,
    /// Until when it is left alone, how often it was, and when it first was not answered for.
    until: Option<Instant>,
    times: u32,
    silent: Option<Instant>,
    /// Where the team's board stood when the numbers on it were last looked through.
    settled: Option<u64>,
    /// What could not go is to be tried again since.
    is_anew: bool,
    /// Until when nothing is tried because of what bars it, and the yes that this was found under.
    barred: Option<(Instant, Timestamp)>,
    /// What was to go to a card and could not, by the card. It is not tried again before something else is to go there, somebody else
    /// changed the card, or the board was read whole.
    tried: BTreeMap<String, NotTaken>,
    /// By which choice of its owner that was.
    ends_go_to: (Option<String>, Option<String>),
    /// The cards that something could not go to because no answer came: how often in a row, and until when each is left alone. That the
    /// board can be read does not end it.
    /// A work item that a card could not be made for goes by its own id.
    failing: BTreeMap<String, (u32, Instant)>,
    /// The work items that the tool gives no card as they are, by their ids, each with what told its words from others then.
    unmade: BTreeMap<String, u64>,
    /// The work items whose cards are being made and that take no more changes, by their ids: nothing waits for them.
    full: BTreeSet<String>,
    /// The numbers of those of which nobody knows whether they have a card.
    unclear: BTreeSet<i64>,
    /// The work items of which that was so when the settled numbers were looked through, by their ids, with the boards that
    /// were asked: one that is found out later is said then.
    told_of: BTreeMap<String, String>,
    /// How often the server's own file could be read again by then: whatever was made here is in it.
    mended: u32,
    /// By which words of the team's owner the settled numbers were looked through: what goes there, and what is made here.
    yes: [Option<Timestamp>; 2],
    files: Files,
    gives: Gives,
}

/// What could not go to a card.
struct NotTaken {
    marks: Marks,
    /// When the card was changed last, as the tool wrote it after all that this server did there: with another time somebody else changed
    /// it. None where the server did something there since, and the card was not read after that.
    active: Option<String>,
}

/// How often in a row something fails for a card before its work item says so, and for how many cards one after the other before
/// nothing more is tried now.
const FAILS_UNTIL_SAID: u32 = 3;
const FAILS_IN_A_ROW: usize = 2;

/// How long nothing is tried after the tool said that the server may only read there.
const BARRED_FOR: Duration = Duration::from_secs(60 * 60);

/// What became of one thing that was to go there.
enum One {
    Taken,
    /// With the tool's own words for why.
    NotTaken(Option<String>),
    Failed(Held),
    /// It may go no more, or not now.
    Stopped,
}

/// What went to some cards.
#[derive(Default)]
struct Told {
    /// What was not taken: for each work item the one thing that it says.
    not_taken: Vec<Stayed>,
    /// The cards that took something of it.
    changed: BTreeSet<String>,
    /// The cards that no answer came for.
    failed: BTreeSet<String>,
    /// Its owner stopped it on the way, so that some of it was not tried.
    is_stopped: bool,
    /// The tool does not answer any more, so that the rest was not tried.
    why: Option<Held>,
}

/// What did not come, the colours of the labels, and the numbers here of the cards that were read and were here already.
type More = (Vec<Left>, BTreeMap<String, String>, BTreeSet<i64>);

/// What a look goes on with, and what the last one of it came to.
struct Came {
    changes: brigade_connect::Changes,
    more: Option<More>,
    /// Which cards have copies here.
    copied: Those,
}

/// What the follower works with.
pub struct With<T = Trello> {
    pub folds: Arc<Folds>,
    pub engine: Client,
    pub trello: Arc<T>,
    pub arrivals: Arc<Arrivals>,
    pub disk: Arc<Disk>,
    /// Where the files are, on a server that keeps any.
    pub store: Option<Arc<Store>>,
}

impl<T> Clone for With<T> {
    fn clone(&self) -> Self {
        Self {
            folds: Arc::clone(&self.folds),
            engine: self.engine.clone(),
            trello: Arc::clone(&self.trello),
            arrivals: Arc::clone(&self.arrivals),
            disk: Arc::clone(&self.disk),
            store: self.store.clone(),
        }
    }
}

impl<T: There> With<T> {
    /// The boards of this tool that are here, of every team. Where the operator lets nothing go there, each owner's yes ends: what is changed
    /// here meanwhile would go once they let it again, and the page says that it stays here.
    async fn here(&self) -> Result<Vec<AtWork>, brigade_core::Error> {
        let mut all = self.engine.here().await?;
        all.retain(|work| work.tool == T::TOOL);
        if !self.trello.writes_back() {
            for work in all.iter_mut().filter(|work| work.followed.writes.is_some()) {
                let found = Found {
                    lets_none_go: true,
                    ..Found::default()
                };
                let (team, connection, board) =
                    (work.team_ref.clone(), work.connection.clone(), work.board.clone());
                self.engine
                    .connection(ConnectionAsk::Found(team, connection, board, found))
                    .await?;
                work.followed.writes = None;
            }
        }
        Ok(all)
    }

    /// Those that teams follow, whatever becomes of them now and whether the tool is on.
    async fn followed(&self) -> Result<Vec<AtWork>, brigade_core::Error> {
        let mut all = self.engine.followed().await?;
        all.retain(|work| work.tool == T::TOOL);
        Ok(all)
    }
}

/// For which boards the tool was told to call, and until when that is good.
#[derive(Default)]
struct Called {
    boards: BTreeSet<String>,
    until: Option<Instant>,
    is_failed: bool,
    /// It is being told now.
    is_asked: bool,
}

#[derive(Default)]
pub struct Follower {
    its: Mutex<HashMap<Of, Its>>,
    /// The cards that calls from there named, by their boards there. None named is that something else of the board changed.
    heard: Mutex<BTreeMap<String, BTreeSet<String>>>,
    busy: Mutex<HashSet<Of>>,
    /// What is remembered of a board is written down by whoever has this, from what is so then: a look, the files of a board and what
    /// was asked for of it go on side by side.
    keeping: tokio::sync::Mutex<()>,
    /// Those of them at which more was changed here meanwhile, or can have been.
    again: Mutex<HashSet<Of>>,
    called: Mutex<Called>,
    /// Somebody waits for a look, as after a pause.
    is_waited_for: AtomicBool,
    /// What is changed here goes to a board somewhere, so what the teams write is of interest.
    writes: AtomicBool,
    wake: Notify,
    /// It goes as a server from before new work had cards: a test starts one on the same directory.
    #[cfg(test)]
    is_older: AtomicBool,
}

impl Follower {
    #[cfg(test)]
    fn is_older(&self) -> bool {
        self.is_older.load(Ordering::Relaxed)
    }

    #[cfg(not(test))]
    #[expect(clippy::unused_self, reason = "only a test has one")]
    const fn is_older(&self) -> bool {
        false
    }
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
        // A call that came meanwhile has waited for this, and so has what was changed here.
        let is_again = held(&self.0.again).remove(&self.1);
        if is_again || !held(&self.0.heard).is_empty() {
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
            looks: Some(instant(now())),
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
    fn what<T: There>(&mut self, pulse: Option<&Pulse>, heard: Option<&BTreeSet<String>>) -> Option<What> {
        if self.until.is_some_and(|until| Instant::now() < until) {
            return None;
        }
        let every = T::whole_every(self.rows.as_ref().map_or(0, BTreeMap::len));
        let is_due = self.whole.is_none_or(|at| Instant::now() >= at + every);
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
        (self.until, self.times, self.silent) = (None, 0, None);
    }

    /// Nothing could be asked, of no board.
    fn stopped(&mut self, why: Held) {
        if self.stands.held != Some(why) {
            note(&format!(
                "a board of another tool is not read now: {}",
                why.name()
            ));
        }
        self.stands.held = Some(why);
    }

    /// A card is left alone for a while, twice as long each time. How often in a row it was.
    fn waits_for(&mut self, card: &str) -> u32 {
        let had = self.failing.get(card).map_or(0, |(times, _)| *times);
        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(had));
        let until = Instant::now() + wait.min(LEFT_AT_MOST);
        self.failing.insert(card.to_owned(), (had + 1, until));
        had + 1
    }

    /// This board could not be looked at, though the tool answered for all of them. It is left alone, twice as long each time.
    fn fails(&mut self, why: Held) {
        self.stopped(why);
        let is_silent = matches!(
            why,
            Held::By(Trouble::Busy | Trouble::Late | Trouble::Down | Trouble::Refused)
        );
        // Two that calls had it ask one right after the other are one.
        let now = Instant::now();
        if is_silent && self.times == 1 && self.silent.is_some_and(|at| now < at + SILENT_AS_ONE) {
            return;
        }
        self.silent = Some(now);
        // One question that was not answered can be the network's: the next minute asks again, and only then it is the board's own.
        let (nth, most) = match is_silent {
            true => (self.times.checked_sub(1), SILENT_AT_MOST),
            false => (Some(self.times), LEFT_AT_MOST),
        };
        self.until = nth.map(|nth| {
            let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(nth));
            now + wait.min(most)
        });
        self.times += 1;
    }
}

impl Follower {
    /// How the boards of a team stand that are here, by their ids there.
    pub fn stand(&self, team_ref: &str, asking: Option<&Asking>) -> HashMap<String, Standing> {
        let all = held(&self.its);
        let its = all.iter().filter(|((team, _), _)| team == team_ref);
        let on_their_way = asking.map(|asking| asking.now().on_their_way(team_ref, QUIET_AT_MOST));
        let on_their_way = on_their_way.unwrap_or_default();
        its.map(|(of, its)| {
            let mut stands = its.stands.clone();
            stands.on_their_way.clone_from(&on_their_way);
            stands.asked = Some(instant(now()));
            let went = &its.kept.went;
            let made = went.making.values();
            stands.along = made
                .filter_map(|making| Some((making.card.id.clone(), making.files?)))
                .chain(went.along.iter().map(|(card, along)| (card.clone(), along.since)))
                .collect();
            stands.waits_for = asking.and_then(|asking| asking.is_waited_for(team_ref, &of.1));
            if let Some(files) = &mut stands.files {
                files.wanted = files::wanted_by_others(&all, of);
            }
            (of.1.clone(), stands)
        })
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
        self.is_waited_for.store(true, Ordering::Release);
        self.wake.notify_one();
    }

    /// Keeps the boards in step until the server stops.
    pub async fn run<T: There>(self: Arc<Self>, with: With<T>, mut stopping: watch::Receiver<bool>) {
        let mut every = tokio::time::interval(LOOK_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut changes = with.engine.changes();
        loop {
            let is_minute = tokio::select! {
                _ = every.tick() => true,
                () = with.arrivals.came(T::TOOL) => false,
                () = self.wake.notified() => false,
                Ok(()) = changes.changed(), if self.writes.load(Ordering::Acquire) => false,
                _ = stopping.wait_for(|stopping| *stopping) => return,
            };
            if !is_minute {
                tokio::time::sleep(SETTLES).await;
            }
            // One board that takes its time keeps none of the others waiting.
            let is_waited_for = self.is_waited_for.swap(false, Ordering::AcqRel);
            self.pass(&with, is_minute || is_waited_for, &stopping).await;
        }
    }

    /// Tells of the boards that a workspace has now where a team follows the whole of it. Nothing of them but their names is read.
    async fn sees_later_boards<T: There>(&self, with: &With<T>, all: &[&AtWork]) {
        let mut seen = BTreeSet::new();
        for work in all {
            let of = (work.team_ref.clone(), work.connection.clone());
            let Some(added) = work.whole.as_ref().filter(|_| seen.insert(of.clone())) else {
                continue;
            };
            if let Ok(Some(boards)) = with.trello.later(&work.workspace, added).await {
                // Said each minute, because what the team's own record has of them changes too. Where it is so already nothing is written.
                let _ = with
                    .engine
                    .connection(ConnectionAsk::Sees(of.0, of.1, boards))
                    .await;
            }
        }
    }

    /// Writes down which of the boards that are paused cannot be read, or can again: else they would go on as if nothing had been.
    async fn sees_breaks<T: There>(
        &self,
        with: &With<T>,
        paused: &[AtWork],
        pulses: &BTreeMap<String, Pulse>,
    ) {
        for work in paused.iter().filter(|_| T::TELLS_NO_BREAK) {
            self.may_be_read(with, work, pulses.get(&work.board)).await;
        }
    }

    /// Asks after all boards, or after those that were heard of, and goes to look at those that changed.
    async fn pass<T: There>(
        self: &Arc<Self>,
        with: &With<T>,
        is_minute: bool,
        stopping: &watch::Receiver<bool>,
    ) -> Vec<JoinHandle<()>> {
        if is_minute && let Ok(teams) = with.engine.teams_with(T::TOOL).await {
            with.trello.sees_shown(&teams).await;
        }
        let Ok(all) = with.here().await else {
            return Vec::new();
        };
        let mut heard = std::mem::take(&mut *held(&self.heard));
        self.forget(with, &all, is_minute).await;
        if !self.is_older() {
            self.knows_what_is_older(with, &all).await;
            self.knows_what_was_made(with, &all);
        }
        if is_minute && !self.is_older() {
            // Whatever became of its board since: everybody waits for it.
            self.settles_asked(with).await;
        }
        let (all, paused): (Vec<AtWork>, Vec<AtWork>) = { all.into_iter() }
            .filter(|work| work.is_on)
            .partition(|work| work.followed.paused.is_none());
        let writes = all.iter().any(|work| work.followed.writes.is_some());
        self.writes.store(writes, Ordering::Release);
        // It keeps no board waiting: where nothing calls, all of them are looked at all the same.
        let mut looks: Vec<JoinHandle<()>> = Vec::from_iter(self.is_called_for(with, &all, stopping));
        if is_minute {
            looks.extend(paused.iter().filter_map(|work| self.settles_unread(with, work)));
        }
        if all.is_empty() {
            // A pause is of the boards that are read: what else there is in their workspace is told of all the same.
            if is_minute && { paused.iter() }.any(|work| T::TELLS_NO_BREAK || work.whole.is_some()) {
                let boards = paused.iter().map(|work| work.board.clone()).collect();
                if let Ok(pulses) = with.trello.pulses(&boards).await {
                    self.sees_breaks(with, &paused, &pulses).await;
                    self.sees_later_boards(with, &Vec::from_iter(&paused)).await;
                }
            }
            return looks;
        }
        let is_new = |work: &AtWork| !held(&self.its).contains_key(&of(work));
        // One that has just come, or goes on again, is asked after at once.
        let asks = is_minute || all.iter().any(|work| is_new(work) && work.followed.cut.is_none());
        let also = { paused.iter() }.filter(|_| T::TELLS_NO_BREAK);
        let followed = all.iter().chain(also).map(|work| work.board.clone()).collect();
        let pulses = match asks {
            false => None,
            true => match with.trello.pulses(&followed).await {
                Ok(pulses) => {
                    self.sees_breaks(with, &paused, &pulses).await;
                    if is_minute {
                        self.sees_later_boards(with, &Vec::from_iter(all.iter().chain(&paused)))
                            .await;
                    }
                    Some(pulses)
                }
                Err(trouble) => {
                    for work in all.iter().filter(|work| work.followed.cut.is_none()) {
                        self.at(with, work, |its| its.stopped(Held::By(trouble)));
                    }
                    held(&self.heard).append(&mut heard);
                    return looks;
                }
            },
        };
        for work in all {
            if work.followed.cut.is_none() {
                let cards = self.is_known_by_now(with, &work).await;
                if !cards.is_empty() {
                    heard.entry(work.board.clone()).or_default().extend(cards);
                }
            }
            let pulse = pulses.as_ref().and_then(|all| all.get(&work.board));
            let is_read = match &pulses {
                Some(_) => self.may_be_read(with, &work, pulse).await,
                None => work.followed.cut.is_none(),
            };
            if !is_read {
                if work.followed.cut.is_some() && asks {
                    looks.extend(self.settles_unread(with, &work));
                }
                continue;
            }
            let its = heard.get(&work.board);
            if !held(&self.busy).insert(of(&work)) {
                if work.followed.writes.is_some() {
                    held(&self.again).insert(of(&work));
                }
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
            self.sees_yes(with, &work);
            let yes = [&work.followed.writes, &work.followed.new_work];
            let yes = yes.map(|word| word.as_ref().map(|word| word.since));
            let unclear = with.disk.asking.now().unclear_of(&work.team_ref);
            let (what, settled) = self.at(with, &work, |one| {
                if one.yes != yes {
                    (one.settled, one.yes) = (None, yes);
                }
                if one.told_of != unclear {
                    one.settled = None;
                }
                let ends_go_to = ends_go_to(&work);
                if one.ends_go_to != ends_go_to {
                    (one.settled, one.ends_go_to) = (None, ends_go_to);
                    one.tried.clear();
                }
                (one.what::<T>(pulse, its), one.settled)
            });
            // The numbers can wait for the minute, and what goes there does not.
            let is_asked = asks || work.followed.writes.is_some();
            let is_settled = settled == work.stands_at || !is_asked;
            let has_files_due = self.has_files_due(with, &work) | self.has_gives_due(with, &work);
            if what.is_none() && is_settled && !has_files_due {
                continue;
            }
            let (this, with, mut stopping) = (Arc::clone(self), with.clone(), stopping.clone());
            let as_it_is = pulse.map(|pulse| pulse.as_it_is.clone());
            looks.push(tokio::spawn(async move {
                let does = async {
                    // First, so that a card which comes now meets no number that is another's only until then.
                    let (mut goes, mut new) = (BTreeMap::new(), Vec::new());
                    if !is_settled {
                        (goes, new) = this.settles(&with, &work).await?;
                    }
                    if let Some(what) = what {
                        this.looks(&with, &work, what, (as_it_is, false)).await?;
                    }
                    let Some(has_gone) = this.goes_back(&with, &work, goes).await? else {
                        this.finds_asked(&with, &work).await?;
                        return Ok(());
                    };
                    // A card that is left alone for a while keeps no other from being made.
                    if !(is_settled || this.makes(&with, &work, new).await?) || !has_gone {
                        return Ok(());
                    }
                    if !is_settled {
                        this.at(&with, &work, |its| {
                            its.settled = work.stands_at.filter(|_| !its.is_anew);
                        });
                    }
                    Ok(())
                };
                let looked = tokio::select! {
                    looked = does => looked,
                    _ = stopping.wait_for(|stopping| *stopping) => return,
                };
                match looked {
                    Ok(()) => {}
                    Err(Stopped::Held(why)) => this.at(&with, &work, |its| its.fails(why)),
                    // One that was let go of meanwhile, or turned off, is no trouble.
                    Err(Stopped::NotFollowed) => drop(held(&this.its).remove(&of(&work))),
                }
                // The next look waits for no file.
                drop(busy);
                let both =
                    async { tokio::join!(this.sees_to_files(&with, &work), this.gives_files(&with, &work)) };
                let (come, go) = tokio::select! {
                    both = both => both,
                    _ = stopping.wait_for(|stopping| *stopping) => return,
                };
                for (seen_to, what) in [(come, "come"), (go, "go there")] {
                    if let Err(Stopped::Held(why)) = seen_to {
                        note(&format!(
                            "the files of a board of another tool do not {what} now: {}",
                            why.name()
                        ));
                    }
                }
            }));
        }
        looks
    }

    /// Has the tool call for the boards that are read, when they are others than they were, and once an hour whatever it was told: it
    /// forgets by itself.
    fn is_called_for<T: There>(
        self: &Arc<Self>,
        with: &With<T>,
        all: &[AtWork],
        stopping: &watch::Receiver<bool>,
    ) -> Option<JoinHandle<()>> {
        let boards = all.iter().filter(|work| work.followed.cut.is_none());
        let boards: BTreeSet<String> = boards.map(|work| work.board.clone()).collect();
        {
            let mut had = held(&self.called);
            let is_good = had
                .until
                .map_or(boards.is_empty(), |until| Instant::now() < until);
            if had.is_asked || had.boards == boards && is_good {
                return None;
            }
            had.is_asked = true;
        }
        let (this, trello, mut stopping) = (Arc::clone(self), Arc::clone(&with.trello), stopping.clone());
        Some(tokio::spawn(async move {
            let told = tokio::select! {
                told = trello.is_called_for(&boards) => told,
                _ = stopping.wait_for(|stopping| *stopping) => return,
            };
            let mut called = held(&this.called);
            if let Err(trouble) = told
                && !called.is_failed
            {
                let why = trouble.name();
                note(&format!(
                    "{} was not told to call for every board, which are read each minute all the same: {why}",
                    T::TOOL.name
                ));
            }
            let wait = if told.is_err() { TOLD_AGAIN } else { WHOLE_EVERY };
            *called = Called {
                boards,
                until: Some(Instant::now() + wait),
                is_failed: told.is_err(),
                is_asked: false,
            };
        }))
    }

    /// Does something with what is known of a board, which is read from the disk the first time.
    fn at<T: There, R>(&self, with: &With<T>, work: &AtWork, does: impl FnOnce(&mut Its) -> R) -> R {
        let mut its = held(&self.its);
        let one = its
            .entry(of(work))
            .or_insert_with(|| Its::start(work, &with.disk));
        does(one)
    }

    /// Forgets the boards that are followed no more, and once a minute keeps when the others were in step.
    async fn forget<T: There>(&self, with: &With<T>, all: &[AtWork], is_minute: bool) {
        let followed: HashSet<Of> = all.iter().map(of).collect();
        let read = {
            let mut its = held(&self.its);
            its.retain(|of, _| followed.contains(of));
            for work in all {
                if let Some(its) = its.get_mut(&of(work)) {
                    its.files.is_at_rest = !files::brings_any(work);
                }
            }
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
        // One that is being let go of is read for that yet, also when the tool is turned off meanwhile.
        let Ok(all) = with.followed().await else {
            return;
        };
        let all = all.into_iter().map(|work| (work.connection, work.board));
        let all: BTreeSet<(String, String)> = all.collect();
        on_disk(move || disk.read_now(&read, &all)).await;
    }

    /// Whether the server may read a board, by what the question for all boards said of it, which is written down where it changed.
    async fn may_be_read<T: There>(&self, with: &With<T>, work: &AtWork, pulse: Option<&Pulse>) -> bool {
        if work.followed.has_lost_its_way(T::TOOL.key) {
            return false;
        }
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
            Some(_) if matches!(had, Some(Cut::TakenOff | Cut::AddedAgain)) => Some(Cut::AddedAgain),
            Some(pulse) => match T::cut(&work.workspace, (&pulse.workspace, pulse.is_closed)) {
                Some(Cut::MovedAway) => Some(Cut::MovedAway),
                _ if matches!(had, Some(Cut::MovedAway | Cut::MovedBack)) => Some(Cut::MovedBack),
                cut => cut,
            },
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

    /// Has the numbers be right, and says what was changed here and is to go there, by the cards, and what is to have a card there.
    async fn settles<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
    ) -> Result<(BTreeMap<String, Marks>, Vec<New>), Stopped> {
        if !work.followed.anew {
            settles(with, work).await?;
        }
        self.at(with, work, |its| {
            its.is_anew = false;
            let yes = work.followed.writes.as_ref().map(|writes| writes.since);
            if its.barred.is_some_and(|(_, of)| Some(of) != yes) {
                (its.barred, its.stands.bar) = (None, None);
            }
        });
        // First, because it says of comments that they stay here.
        let new = self.news(with, work).await?;
        let mut goes = self.dues(with, work, false).await?;
        self.at(with, work, |its| {
            its.tried.retain(|card, _| goes.contains_key(card));
            its.unmade.retain(|id, _| new.iter().any(|new| new.id == *id));
            let is_new =
                |id: &String| new.iter().any(|new| new.id == *id) || its.kept.went.making.contains_key(id);
            its.failing
                .retain(|card, _| goes.contains_key(card) || is_new(card));
            let still = goes.values().map(|marks| marks.number);
            let still: BTreeSet<i64> = still.chain(new.iter().map(|new| new.number)).collect();
            let is_said = |number: &i64| still.contains(number) || its.unclear.contains(number);
            its.stands.stays.retain(|one| is_said(&one.number));
            goes.retain(|card, marks| its.tried.get(card).is_none_or(|tried| tried.marks != *marks));
            // What became of these is not known, as after a stop in the middle: they are read.
            if work.followed.writes.is_some() {
                let went = &its.kept.went;
                for card in went.tags.keys().chain(went.steps.keys()).chain(&went.texts) {
                    goes.entry(card.clone()).or_default();
                }
            }
        });
        Ok((goes, new))
    }

    /// What of the work here is another than there, by the cards: all of it, or what did not go yet.
    async fn dues<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        is_all: bool,
    ) -> Result<BTreeMap<String, Marks>, Stopped> {
        if work.followed.writes.is_none() {
            return Ok(BTreeMap::new());
        }
        // What waits for a file is still to go: what is known of it is forgotten only once it is so on both sides.
        let (went, waits) = match is_all {
            true => (
                self.at(with, work, |its| its.kept.went.unsent()),
                Waits::default(),
            ),
            false => {
                let went = self.at(with, work, |its| its.kept.went.clone());
                (went, self.waits(with, work))
            }
        };
        reads(with, work, (went, waits), |board, back| marks(&due(board, back))).await
    }

    /// Has what was changed here be so there, some cards at a time: each is read before, because what was changed there meanwhile comes
    /// first, and after, so that the team's board says what is so. False when something is left for the next time, and none when nothing more
    /// may go now.
    async fn goes_back<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        goes: BTreeMap<String, Marks>,
    ) -> Result<Option<bool>, Stopped> {
        let is_left_alone = |its: &mut Its| its.until.is_some_and(|until| Instant::now() < until);
        // Whether it still may not write there is asked also when nothing is left to go, because the board says that it may not.
        let barred = self.at(with, work, |its| its.barred);
        if goes.is_empty() && barred.is_none() {
            return Ok(Some(true));
        }
        if self.at(with, work, is_left_alone) || !is_its_turn(work) {
            return Ok(None);
        }
        if let Some((until, _)) = barred
            && (Instant::now() < until || self.is_barred(with, work).await)
        {
            return Ok(None);
        }
        let all: Vec<String> = goes.into_keys().collect();
        let cards: Vec<String> = self.at(with, work, |its| {
            let now = Instant::now();
            let is_due = |card: &&String| its.failing.get(*card).is_none_or(|(_, until)| *until <= now);
            all.iter().filter(is_due).cloned().collect()
        });
        let mut is_all = cards.len() == all.len();
        for some in cards.chunks(AT_ONCE) {
            let some: BTreeSet<String> = some.iter().cloned().collect();
            let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
                return Ok(None);
            };
            let look = self
                .looks(with, work, What::Cards(some.clone(), rows), (None, false))
                .await?;
            // Where its lists go can be another than it was.
            let (Some(look), Some(work)) = (look, may_go(with, work).await?) else {
                return Ok(None);
            };
            let ways = self.ways(with, &work, &look).await?.of(&some);
            // A tool gives no way either where the account may move nothing. That is the board's, and no card's.
            let has_no_way = ways.stays.iter().any(|one| one.why == Stays::NoWay);
            if has_no_way {
                let is_barred = self.bars(with, &work).await;
                if is_barred.map_err(|trouble| Stopped::Held(Held::By(trouble)))? {
                    return Ok(None);
                }
            }
            let mut told = {
                let mut asks = with.trello.requests(&look, &ways.goes);
                self.tells(with, &work, &ways, &mut asks).await?
            };
            // They are asked for again in a while, and not only once something is another.
            for card in &ways.untold {
                self.at(with, &work, |its| its.waits_for(card));
                told.failed.insert(card.clone());
            }
            let Some(rows) = self.at(with, &work, |its| its.rows.clone()) else {
                return Ok(None);
            };
            let after = if ways.goes.is_empty() {
                None
            } else {
                let what = What::Cards(some.clone(), rows);
                self.looks(with, &work, what, (None, true)).await?
            };
            // A card that took nothing is as it was before: when somebody changed it since, that is no change of ours.
            let mut when = active(&look.source);
            when.retain(|card, _| !told.changed.contains(card));
            let after = after.map(|after| active(&after.source)).unwrap_or_default();
            when.extend(after.into_iter().filter(|(card, _)| told.changed.contains(card)));
            let (is_stopped, why) = (told.is_stopped, told.why);
            is_all &= told.failed.is_empty();
            self.went(with, &work, (&some, when), (ways, told)).await?;
            match why {
                Some(why) => return Err(Stopped::Held(why)),
                None if is_stopped => return Ok(None),
                None => {}
            }
        }
        Ok(Some(is_all))
    }

    /// What goes to the cards that were read.
    async fn ways<T: There>(&self, with: &With<T>, work: &AtWork, look: &Look) -> Result<Way, Stopped> {
        let (source, labels) = (Arc::clone(&look.source), T::labels(look));
        let went = self.at(with, work, |its| its.kept.went.clone());
        let waits = self.waits(with, work);
        let ways = reads(with, work, (went, waits), move |board, back| {
            let there = source.boards.first();
            there.map_or_else(Way::default, |there| way_back(board, back, there, &labels))
        });
        ways.await
    }

    /// Tells the tool, one card after the other, and remembers what went as soon as it did. `asks` has the requests of them all.
    async fn tells<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        ways: &Way,
        asks: &mut T::Requests<'_>,
    ) -> Result<Told, Stopped> {
        self.remembers(with, work, |went| went.notes.extend(&ways.are_there))
            .await;
        let (mut told, mut in_a_row) = (Told::default(), 0);
        for goes in &ways.goes {
            match self.tells_card(with, work, goes, asks).await? {
                Card::Taken => drop(told.changed.insert(goes.card.clone())),
                Card::NotTaken(has_taken, stayed) => {
                    if has_taken {
                        told.changed.insert(goes.card.clone());
                    }
                    // Whether it is this one's, or nothing at all is taken there, is asked at the first of them.
                    if told.not_taken.is_empty() && self.is_barred(with, work).await {
                        told.is_stopped = true;
                        return Ok(told);
                    }
                    told.not_taken.push(*stayed);
                }
                Card::Stopped => {
                    told.is_stopped = true;
                    return Ok(told);
                }
                Card::Failed(why) => {
                    in_a_row += 1;
                    told.failed.insert(goes.card.clone());
                    let times = self.at(with, work, |its| its.waits_for(&goes.card));
                    if times >= FAILS_UNTIL_SAID {
                        let between = goes.set.between.as_ref();
                        let field = between.map(|_| &Field::List).or(goes.fields.keys().next());
                        told.not_taken.push(refused(goes, (field, between), None));
                    }
                    // One card can be the trouble by itself, and two one after the other are the tool's.
                    if in_a_row == FAILS_IN_A_ROW {
                        told.why = Some(why);
                        return Ok(told);
                    }
                    continue;
                }
            }
            in_a_row = 0;
            self.at(with, work, |its| its.failing.remove(&goes.card));
        }
        Ok(told)
    }

    /// Whether the server may only read at that board, as the tool says now. Nothing is known where it says nothing.
    async fn is_barred<T: There>(&self, with: &With<T>, work: &AtWork) -> bool {
        self.bars(with, work).await.unwrap_or(false)
    }

    /// The same for whoever has to know it, or else why the tool did not say.
    async fn bars<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<bool, Trouble> {
        let bar = with.trello.bars(&work.board).await?;
        let yes = work.followed.writes.as_ref().map(|writes| writes.since);
        self.at(with, work, |its| {
            its.stands.bar = bar;
            its.barred = bar.and(yes).map(|yes| (Instant::now() + BARRED_FOR, yes));
        });
        Ok(bar.is_some())
    }

    /// Has one thing be done there, at its turn. The owner can take the yes back, or have it wait, while many are on their way: it is
    /// asked right before, and again when the tool wanted a pause.
    async fn tells_one<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        write: &Write,
    ) -> Result<One, Stopped> {
        for tries in 1.. {
            with.trello.turn().await;
            if may_go(with, work).await?.is_none() {
                return Ok(One::Stopped);
            }
            return match with.trello.writes(write).await {
                Ok(()) => Ok(One::Taken),
                Err(NotDone { why, says, .. }) => match why {
                    Trouble::Busy if tries < TRIES => continue,
                    Trouble::NotTaken | Trouble::Gone => Ok(One::NotTaken(says)),
                    // A key that may only read is told so in more than one way.
                    Trouble::Refused if self.is_barred(with, work).await => Ok(One::Stopped),
                    trouble if trouble.is_of_all() => Err(Stopped::Held(Held::By(trouble))),
                    trouble => Ok(One::Failed(Held::By(trouble))),
                },
            };
        }
        Ok(One::Stopped)
    }

    /// Tells the tool what goes to one card, and remembers each field of which all has gone, whatever became of the rest.
    async fn tells_card<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        goes: &Goes,
        asks: &mut T::Requests<'_>,
    ) -> Result<Card, Stopped> {
        let all = asks.card(goes);
        let is_put = |ask: &Ask| ask.of.contains(&Field::List) || ask.of.contains(&Field::Place);
        let is_text = |ask: &Ask| ask.of.contains(&Field::Title) || ask.of.contains(&Field::Text);

        let step = { goes.step.as_ref() }.filter(|_| all.iter().any(is_put));
        self.remembers(with, work, |went| {
            if !goes.tags.is_empty() {
                went.tags.entry(goes.card.clone()).or_default().extend(&goes.tags);
            }
            if let Some(step) = step {
                went.steps.insert(goes.card.clone(), step.clone());
            }
            if all.iter().any(is_text) {
                went.texts.insert(goes.card.clone());
            }
            // Once the move went, nothing else says that its place is still to go.
            if all.iter().any(|ask| ask.needs.is_some()) {
                went.owes
                    .entry(goes.card.clone())
                    .or_default()
                    .insert(Field::Place);
            }
            if let Some(off) = &goes.off {
                went.off.insert(goes.card.clone(), off.clone());
            }
        })
        .await;
        let (mut stayed, mut has_taken) = (None, false);
        let (mut fields, may_not) = (goes.fields.clone(), asks.may_not());
        fields.retain(|field, _| !may_not.contains(field));
        let mut over = None;
        let mut taken = vec![false; all.len()];
        for (nth, Ask { of, write, needs }) in all.iter().enumerate() {
            if over.is_none() && needs.is_none_or(|first| taken[first]) {
                match self.tells_one(with, work, write).await {
                    Ok(One::Taken) => {
                        (taken[nth], has_taken) = (true, true);
                        continue;
                    }
                    Ok(One::NotTaken(says)) => {
                        let between = goes.set.between.as_ref().filter(|_| of.contains(&Field::List));
                        stayed = Some(refused(goes, (of.first(), between), says));
                    }
                    Ok(One::Failed(why)) => over = Some(Ok(Card::Failed(why))),
                    Ok(One::Stopped) => over = Some(Ok(Card::Stopped)),
                    Err(why) => over = Some(Err(why)),
                }
            }
            fields.retain(|field, _| !of.contains(field));
            if of.contains(&Field::Place) {
                asks.did_not_move(&goes.card);
            }
        }
        let has_place =
            { all.iter().zip(&taken) }.any(|(ask, taken)| *taken && ask.of.contains(&Field::Place));
        if !fields.is_empty() || has_place {
            self.remembers(with, work, |went| {
                let had = went.fields.entry(goes.card.clone()).or_default();
                had.extend(&fields);
                if let Some(owes) = went.owes.get_mut(&goes.card).filter(|_| has_place) {
                    owes.remove(&Field::Place);
                }
            })
            .await;
        }
        if let Some(over) = over {
            return over;
        }
        for (text, mark) in &goes.notes {
            let Some(write) = asks.comment(&goes.card, text) else {
                continue;
            };
            match self.tells_one(with, work, &write).await? {
                One::Taken => {
                    has_taken = true;
                    self.remembers(with, work, |went| went.notes.extend([*mark]))
                        .await;
                }
                // Where it did not go either, that is what is said.
                One::NotTaken(says) => {
                    stayed.get_or_insert_with(|| refused(goes, (None, None), says));
                }
                One::Failed(why) => return Ok(Card::Failed(why)),
                One::Stopped => return Ok(Card::Stopped),
            }
        }
        Ok(stayed.map_or(Card::Taken, |stayed| Card::NotTaken(has_taken, Box::new(stayed))))
    }

    /// Remembers something of what goes. Whether that is written down.
    async fn remembers<T: There>(&self, with: &With<T>, work: &AtWork, does: impl FnOnce(&mut Went)) -> bool {
        let _keeping = self.keeping.lock().await;
        let kept = self.at(with, work, |its| {
            let had = its.kept.went.clone();
            does(&mut its.kept.went);
            (its.kept.went != had).then(|| its.kept.clone())
        });
        match kept {
            Some(kept) => keeps(with, work, kept).await,
            None => true,
        }
    }

    /// After cards were written to: forgets what is so on both sides by now, and says what stays here.
    async fn went<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        (cards, mut active): (&BTreeSet<String>, BTreeMap<String, String>),
        (ways, told): (Way, Told),
    ) -> Result<(), Stopped> {
        let still = self.dues(with, work, true).await?;
        let (is_through, failed) = (!told.is_stopped && told.why.is_none(), told.failed);
        let is_tried = |card: &String| is_through && !failed.contains(card);
        self.remembers(with, work, |went| {
            went.settle(&still);
            // They were read with their labels, whatever became of that here.
            went.tags
                .retain(|card, _| !cards.contains(card) || !is_tried(card));
        })
        .await;
        let left = self.dues(with, work, false).await?;
        // Somebody there can have done the same in that moment.
        let still = |number: &i64| left.values().any(|marks| marks.number == *number);
        let refused = told.not_taken.into_iter().filter(|stayed| still(&stayed.number));
        let stays: Vec<Stayed> = ways.stays.into_iter().chain(refused).collect();
        self.at(with, work, |its| {
            for card in cards {
                // What was written while the others went is for the next time.
                let is_judged =
                    |left: &&Marks| ways.judged.get(card).is_some_and(|judged| left.is_in(judged));
                match left.get(card).filter(|_| is_tried(card)).filter(is_judged) {
                    Some(marks) => {
                        let (marks, active) = (marks.clone(), active.remove(card));
                        its.tried.insert(card.clone(), NotTaken { marks, active })
                    }
                    None => its.tried.remove(card),
                };
            }
            let all = &mut its.stands.stays;
            all.retain(|one| !ways.read.contains(&one.number));
            all.extend(stays);
            all.sort();
        });
        Ok(())
    }

    /// Looks at a board, and writes what changed. What it saw, where it could be read. `is_ours`: only what this server wrote there is
    /// looked for, which is no change of anybody's there.
    async fn looks<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        what: What,
        (as_it_is, is_ours): (Option<String>, bool),
    ) -> Result<Option<Look>, Stopped> {
        let work = &AtWork {
            releases: releases_here(with, work).await?,
            texts: self.at(with, work, |its| its.kept.went.texts.clone()),
            ..work.clone()
        };
        let alone = with.trello.alone(work, &what).await;
        let place = with.arrivals.place().await;
        let begun = instant(now());
        let mut kept = self.at(with, work, |its| its.kept.clone());
        let since = kept.looked.unwrap_or_else(|| instant(work.followed.since));
        let since = Moment {
            seconds: since.seconds - T::OVERLAP,
            nanos: 0,
        };
        let of_these = match &what {
            What::Cards(cards, _) => cards.clone(),
            _ => BTreeSet::new(),
        };
        let is_for_all = what == What::Whole;
        let asked = with.trello.look_again(work, since, what).await;
        drop(alone);
        let cut = match &asked {
            // Taken off and added again it can be another team's by now, so nothing of it is read.
            Ok(None) => Some(Cut::AddedAgain),
            Err(Trouble::Gone) if with.trello.is_on(&work.board).await == Ok(false) => Some(Cut::TakenOff),
            // A call can come before the minute's question for all boards has said so.
            Ok(Some(look)) => { look.source.boards.first() }
                .and_then(|board| T::cut(&work.workspace, (&board.workspace, board.is_closed))),
            Err(_) => None,
        };
        if cut.is_some() {
            let found = Found {
                cut: Some(cut),
                ..Found::default()
            };
            tells(with, work, found).await?;
            return Ok(None);
        }
        let Some(mut look) = asked.map_err(|trouble| Stopped::Held(Held::By(trouble)))? else {
            return Ok(None);
        };
        if !look.is_whole {
            look.has_labels(self.at(with, work, |its| its.labels.clone()));
        }
        self.meets(with, work, &look.source).await?;

        let (mut place, mut cards, mut told, mut unsure) = (Some(place), 0, None, 0);
        let (mut left_alone, mut copied) = (Vec::new(), Those::default());
        for round in 1..=ROUNDS {
            // In each of them, because one that is on no list any more comes only once it was asked for by itself.
            if !kept.went.steps.is_empty()
                && let Some(board) = Arc::make_mut(&mut look.source).boards.first_mut()
            {
                kept.went.says_whose(board);
            }
            let came = write(self, with, work, (&look, begun), &kept, place.take().flatten()).await?;
            let Came {
                changes,
                more,
                copied: now,
            } = came;
            copied = now;
            cards += if is_ours { 0 } else { changes.cards };
            // The last round has every card that was asked for.
            told = more.or(told);
            take(&mut kept, &changes);
            // What else of this look goes wrong takes nothing back of what the board says by now.
            if !(changes.bound.is_empty() && changes.stay.is_empty()) {
                let _keeping = self.keeping.lock().await;
                self.at(with, work, |its| its.kept.went = kept.went.clone());
                let its = self.at(with, work, |its| its.kept.clone());
                keeps(with, work, its).await;
            }
            unsure = changes.unsure.len();
            left_alone = changes.left_alone;
            for (board, card) in &changes.went {
                self.heard(board, Some(card));
            }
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
            let asked = with.trello.look_for_cards(work, &mut look, &changes.unsure).await;
            asked.map_err(|trouble| Stopped::Held(Held::By(trouble)))?;
        }
        let copies = with.trello.copied(work, &copied).await;
        let copies = copies.map_err(|trouble| Stopped::Held(Held::By(trouble)))?;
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

        // It is in step all the same, and hears of those that were left alone once it is known whose they are.
        let read = { look.source.boards.iter() }.flat_map(|board| &board.cards);
        let read: BTreeSet<&str> = { read.map(|card| card.id.as_str()) }
            .chain(of_these.iter().map(String::as_str))
            .collect();
        // One that this look had nothing of waits as before.
        kept.left_alone
            .retain(|card| !look.is_whole && !read.contains(card.as_str()));
        kept.left_alone.extend(left_alone);
        // shortcut: of an ended one the first reading after a start has no history, so a text that ours replaced there stays unseen; read it if that is ever met.
        kept.went.texts.retain(|card| !read.contains(card.as_str()));
        // Where more cards went than one look asks for, the next minute goes on, and it is not in step before.
        let is_all = unsure == 0;
        if is_all {
            // What the tool had everything up to once, it has still: each look asks from a little before that, and would go back further each time.
            kept.looked = look
                .until
                .map_or(Some(begun), |until| kept.looked.max(Some(until)));
        }
        if cards > 0 {
            kept.changed = Some(instant(now()));
        }
        let closed = closed(with, work, &look.source).await;
        let keeping = self.keeping.lock().await;
        kept.tried = self.at(with, work, |its| its.kept.tried.clone());
        keeps(with, work, kept.clone()).await;
        self.at(with, work, |its| {
            its.kept = Kept {
                tried: std::mem::take(&mut its.kept.tried),
                ..kept
            };
            its.files
                .sees(&look, T::TOOL.gone_files == GoneFiles::ForGood, &times_of(work));
            its.gives.is_new = true;
            its.rows = Some(look.rows.clone());
            if its.hears_of(&look.source, is_ours) {
                (its.settled, its.is_anew) = (None, true);
                // What was not taken is tried again at once.
                self.wake.notify_one();
            }
            // A tool that knows the rest already can answer with what was changed alone.
            if look.is_whole || is_for_all {
                its.whole = Some(Instant::now());
            }
            if look.are_all {
                // Somebody can have made there what something waited for.
                if !its.tried.is_empty() {
                    its.tried.clear();
                    (its.settled, its.is_anew) = (None, true);
                }
                if !its.unmade.is_empty() {
                    its.unmade.clear();
                    (its.settled, its.is_anew) = (None, true);
                }
            }
            its.labels = { look.source.boards.first() }
                .map(|board| (labels_of(board), words_there(board)))
                .unwrap_or_default();
            let lists = look.source.boards.first().map(|board| &board.lists);
            let open = lists.into_iter().flatten().filter(|list| !list.is_archived);
            its.stands.lists = open.map(|list| (list.id.clone(), list.name.clone())).collect();
            its.stands.ends = look.source.boards.first().map(ends_of).unwrap_or_default();
            its.stands.new_as = { look.source.boards.first() }.and_then(|board| board.makes.clone());
            if is_all {
                // Its lists can have been changed since that was asked, or by what a call told of, and no time says so: then the
                // next minute looks again.
                let mut as_it_is = as_it_is.unwrap_or_else(|| std::mem::take(&mut its.as_it_is));
                if !T::has_lists_of(&look, &as_it_is) {
                    as_it_is.clear();
                }
                its.as_it_is = as_it_is;
                its.in_step(cards);
            } else {
                its.as_it_is.clear();
            }
            let (left, colours, read) = told.unwrap_or_default();
            its.takes_left(look.is_whole, &read, left);
            if let Some(mut archived) = look.archived.take() {
                // One that has a copy is tied to it, and comes no second time.
                let copied: BTreeSet<&str> = copies.iter().map(|issue| issue.id.as_str()).collect();
                archived.retain(|card| !copied.contains(card.as_str()));
                its.stands.archived = Arc::new(archived);
            }
            its.stands.copies = Arc::new(copies);
            its.stands.closed = Some(closed);
            match &mut its.stands.colours {
                Some(had) if !look.is_whole => had.extend(colours),
                had => *had = Some(colours),
            }
        });
        drop(keeping);
        Ok(Some(look))
    }

    /// Has whoever is new on the board there be known on the team's board, before their cards come.
    async fn meets<T: There>(&self, with: &With<T>, work: &AtWork, source: &Source) -> Result<(), Stopped> {
        let people = source.boards.iter().flat_map(|board| &board.people);
        let known = people.map(|person| Known {
            elsewhere: PersonElsewhere {
                tool: source.tool.key.to_owned(),
                id: person.id.clone(),
                name: person.username.clone(),
                shown: person.name.clone(),
            },
            name: person.name.clone(),
            is: None,
        });
        let is = |known: &Known| {
            let there = &known.elsewhere;
            (there.id.clone(), (known.name.clone(), there.name.clone()))
        };
        let known: Vec<Known> = self.at(with, work, |its| {
            let is_met = |(id, is): (String, _)| its.met.get(&id) == Some(&is);
            known.filter(|known| !is_met(is(known))).collect()
        });
        if known.is_empty() {
            return Ok(());
        }
        let met: Vec<_> = known.iter().map(is).collect();
        let (team, connection, board) = (work.team_ref.clone(), work.connection.clone(), work.board.clone());
        let meet = ConnectionAsk::Meet(team, connection, board, known);
        with.engine.connection(meet).await?;
        self.at(with, work, |its| its.met.extend(met));
        Ok(())
    }
}

/// When the cards that were read whole were changed last, as the tool writes it.
fn active(source: &Source) -> BTreeMap<String, String> {
    let all = source.boards.iter().flat_map(|board| &board.cards);
    let all = all.filter(|card| !card.is_in_part && !card.active.is_empty());
    all.map(|card| (card.id.clone(), card.active.clone())).collect()
}

impl Its {
    /// Forgets what a card did not take once somebody else changed the card: that can be what it waited for. Whether there was any such.
    /// `is_ours`: the cards were read for what this server did there.
    fn hears_of(&mut self, source: &Source, is_ours: bool) -> bool {
        if self.tried.is_empty() {
            return false;
        }
        let had = self.tried.len();
        for (card, active) in active(source) {
            match self.tried.get_mut(&card) {
                Some(tried) if is_ours || tried.active.is_none() => tried.active = Some(active),
                Some(tried) if tried.active != Some(active) => drop(self.tried.remove(&card)),
                _ => {}
            }
        }
        self.tried.len() < had
    }

    /// The server itself changed a card other than by what is tried here, or can have: that is no change of somebody else's.
    fn did_itself(&mut self, card: &str) {
        if let Some(tried) = self.tried.get_mut(card) {
            tried.active = None;
        }
    }

    /// Takes in what does not come, or not whole: of a whole board all of it, else that of the cards that were read, by their
    /// numbers here. What is said of the board as a whole stands until it is read whole.
    fn takes_left(&mut self, is_whole: bool, read: &BTreeSet<i64>, left: Vec<Left>) {
        if is_whole {
            self.stands.left = left;
            return;
        }
        let more = left.into_iter().filter(|one| one.card.is_some());
        let is_read = |one: &Left| one.card.is_some_and(|card| read.contains(&card));
        self.stands.left.retain(|one| !is_read(one));
        self.stands.left.extend(more);
        self.stands.left.sort();
    }
}

/// What came of a space's releases on the team's board by now. Nothing is written by this.
async fn releases_here<T: There>(with: &With<T>, work: &AtWork) -> Result<ReleasesHere, Stopped> {
    // A board of a tool that has no releases is not asked about.
    if work.followed.space.is_none() {
        return Ok(ReleasesHere::default());
    }
    let here = Arc::new(Mutex::default());
    let (says, connection) = (Arc::clone(&here), work.connection.clone());
    let made = move |here: &Looking, _| {
        *held(&says) = ReleasesHere::of(&here.board, &connection);
        Ok(Coming::default())
    };
    let looked = with.arrivals.write(&with.folds, &with.engine, (work, None), made);
    looked.await?;
    let here = std::mem::take(&mut *held(&here));
    Ok(here)
}

/// How many cards are for some people there, and how many more there seem to be that the account is not shown, once the team's board has what
/// the look found.
async fn closed<T: There>(with: &With<T>, work: &AtWork, source: &Source) -> (usize, usize) {
    let (mut for_some, mut hidden, mut counted) = (0, 0, None);
    for board in &source.boards {
        counted = board.counted.or(counted);
        for behind in &board.behind {
            match behind {
                Behind::ForSome(count) => for_some = *count,
                Behind::Hidden(count) => hidden = *count,
                _ => {}
            }
        }
    }
    if let (1.., Some(counted)) = (hidden, counted) {
        let went = Arc::new(Mutex::new(0));
        let (says, space) = (Arc::clone(&went), work.board.clone());
        let made = move |here: &Looking, _| {
            *held(&says) = went_since(&here.board, &space, counted);
            Ok(Coming::default())
        };
        // Where the board cannot be asked now, the number is an "up to" all the same, and nothing else waits for it.
        let _ = with
            .arrivals
            .write(&with.folds, &with.engine, (work, None), made)
            .await;
        hidden -= hidden.min(*held(&went));
    }
    (for_some, hidden)
}

/// What the tool did not take of a card, with its own words: the way that it was to go, or else something of it.
fn refused(goes: &Goes, (field, way): (Option<&Field>, Option<&Between>), says: Option<String>) -> Stayed {
    Stayed {
        way: way.cloned(),
        says,
        ..Stayed::new(goes.number, Stays::Refused, field.copied())
    }
}

/// Tells the engine what was found out about a board.
async fn tells<T: There>(with: &With<T>, work: &AtWork, found: Found) -> Result<(), Stopped> {
    let (team, connection, board) = (work.team_ref.clone(), work.connection.clone(), work.board.clone());
    let ask = ConnectionAsk::Found(team, connection, board, found);
    if with.engine.connection(ask).await?["is_cut_now"] == true {
        with.trello.is_shut(&work.team_ref, &work.board);
    }
    Ok(())
}

/// What came of what one card was told.
enum Card {
    Taken,
    /// Some of it is a thing that the tool does not take. Whether it took the rest, or some of that, and what the work item says.
    NotTaken(bool, Box<Stayed>),
    /// No answer came, or none that says so.
    Failed(Held),
    /// It may not go any more.
    Stopped,
}

/// Where work that ends here goes there, as done and as dropped, where the board's owner says it.
fn ends_go_to(work: &AtWork) -> (Option<String>, Option<String>) {
    let space = work.followed.space.clone().unwrap_or_default();
    (space.done_to, space.dropped_to)
}

/// Whether enough time has gone since another team wrote to a board there: what the server's account did for the one is told from what it
/// does for the other by when it was.
fn is_its_turn(work: &AtWork) -> bool {
    let now = now();
    let until = work.for_others.iter().filter_map(|(_, until)| *until);
    until
        .max()
        .is_none_or(|until| until.plus_seconds(BETWEEN_TWO) <= now)
}

/// What ends the work of a board's cards, in names that the page can show.
fn ends_of(board: &SourceBoard) -> Vec<End> {
    let source = Source {
        boards: vec![SourceBoard {
            ends: board.ends.clone(),
            ..SourceBoard::default()
        }],
        tool: JIRA,
    };
    let source = looked_through(&source).unwrap_or(source);
    let ends = source.boards.into_iter().flat_map(|board| board.ends);
    ends.filter(|end| end.lacks.is_some()).collect()
}

/// The board as it stands now, where what is changed here may still go to it by the same yes.
async fn may_go<T: There>(with: &With<T>, work: &AtWork) -> Result<Option<AtWork>, Stopped> {
    let all = with.here().await?;
    let mut all = all.into_iter();
    let now = all.find(|one| one.connection == work.connection && one.board == work.board);
    let since = |work: &AtWork| work.followed.writes.as_ref().map(|writes| writes.since);
    Ok(now.filter(|now| {
        let is_read = now.is_on && now.followed.paused.is_none() && now.followed.cut.is_none();
        is_read && since(now).is_some() && since(now) == since(work)
    }))
}

/// Reads the team's board as it stands for what goes back.
/// When the server's account wrote to a board for other teams.
fn times_of(work: &AtWork) -> Vec<(Moment, Option<Moment>)> {
    { work.for_others.iter() }
        .map(|(since, until)| (instant(*since), until.map(instant)))
        .collect()
}

async fn reads<T: There, R: Send + 'static>(
    with: &With<T>,
    work: &AtWork,
    (went, waits): (Went, Waits),
    does: impl Fn(&Board, &Back<'_>) -> R + Send + Sync + 'static,
) -> Result<R, Stopped> {
    // Where nothing goes there, nothing of this does; what is there already is known all the same.
    let since = instant(
        work.followed
            .writes
            .as_ref()
            .map_or(work.followed.since, |writes| writes.since),
    );
    let key = with.disk.key;
    let (connection, board) = (work.connection.clone(), work.board.clone());
    let goes = work.followed.goes.clone();
    let read = Arc::new(Mutex::new(None));
    let says = Arc::clone(&read);
    let files = gives::gives_since(with, work).map(instant);
    let made = move |here: &Looking, _: Moment| {
        let waits = waits.on(&here.board, (T::TOOL, &connection), &went);
        let back = Back {
            waits: &waits,
            tool: T::TOOL,
            connection: &connection,
            board: &board,
            goes: &goes,
            since,
            files,
            went: &went,
            known: Some(here.known()),
            key: &key,
        };
        *held(&says) = Some(does(&here.board, &back));
        Ok(Coming {
            files: Vec::new(),
            goes: BTreeMap::new(),
            items: 0,
            is: Far::default(),
            goes_on: false,
            is_ours: false,
            is_past: false,
        })
    };
    with.arrivals
        .write(&with.folds, &with.engine, (work, None), made)
        .await?;
    let read = held(&read).take();
    read.ok_or(Stopped::Held(Held::Fault))
}

/// Writes down what is remembered of a board. Whether it is there then.
async fn keeps<T: There>(with: &With<T>, work: &AtWork, kept: Kept) -> bool {
    let disk = Arc::clone(&with.disk);
    let (connection, board) = (work.connection.clone(), work.board.clone());
    on_disk(move || disk.keep(&connection, &board, &kept)).await
}

/// Takes over the prints of a look whose changes are written.
fn take(kept: &mut Kept, changes: &brigade_connect::Changes) {
    for (card, print) in &changes.prints {
        match print {
            Some(print) => kept.prints.insert(card.clone(), *print),
            None => kept.prints.remove(card),
        };
    }
    kept.went.sees(changes);
    kept.went.notes.extend(&changes.stay);
}

/// Gives work that has a number of the cards' its right one, as after a machine that was offline while the board came.
async fn settles<T: There>(with: &With<T>, work: &AtWork) -> Result<(), Stopped> {
    let (connection, board, above) = (work.connection.clone(), work.board.clone(), work.followed.above);
    let made = move |here: &Looking, at: Moment| {
        Ok(Coming {
            files: settle(&here.board, (T::TOOL, &connection, &board), above, at)?,
            goes: BTreeMap::new(),
            items: 0,
            is: Far::default(),
            goes_on: false,
            is_ours: false,
            is_past: false,
        })
    };
    let written = with.arrivals.write(&with.folds, &with.engine, (work, None), made);
    written.await.map(drop)
}

/// Writes what a look comes to on the team's board as it stands.
async fn write<T: There>(
    follower: &Follower,
    with: &With<T>,
    work: &AtWork,
    (look, read_at): (&Look, Moment),
    kept: &Kept,
    place: Option<SemaphorePermit<'_>>,
) -> Result<Came, Stopped> {
    let all = with.here().await?;
    let followed = all.into_iter().filter(|one| one.connection == work.connection);
    let followed: BTreeSet<String> = followed.map(|one| one.board).collect();
    // What goes to one that is on its way goes on there as well, and that one says how once it is here.
    let coming = { with.engine.at_work().await?.into_iter() }
        .filter(|one| one.connection == work.connection && one.followed.is == Stage::Arriving);
    let goes_on_at: BTreeSet<String> = { followed.iter().cloned() }
        .chain(coming.map(|one| one.board))
        .collect();
    // Before the board is read: one whose card was found meanwhile is known there then.
    let awaited = follower.awaited(with, work).await?;
    let came = Arc::new(Mutex::new(None));
    let says = Arc::clone(&came);
    let (source, kept) = (Arc::clone(&look.source), kept.clone());
    let (connection, goes) = (work.connection.clone(), work.followed.goes.clone());
    let (since, key, numbers) = (instant(work.followed.since), with.disk.key, work.numbers());
    let for_others = times_of(work);
    let tool = look.source.tool;
    let copies = follower.at(with, work, |its| Arc::clone(&its.stands.copies));
    let made = move |here: &Looking, at: Moment| {
        // What the owner said of who somebody there is comes first: a card is judged by who was on it, and who that is here.
        // One can come from another board that is followed, so each of those is gone through.
        let mut files = Vec::new();
        for board in &followed {
            files.extend(here.put_right((tool, &connection, board), at)?);
        }
        if !files.is_empty() {
            return Ok(Coming {
                files,
                goes: goes.clone(),
                items: 0,
                is: Far::default(),
                goes_on: true,
                is_ours: true,
                is_past: false,
            });
        }
        let people = here.people();
        let its = here.here(&people, &connection, read_at, numbers);
        let following = Following {
            goes: &goes,
            since,
            prints: &kept.prints,
            key: &key,
            followed: &goes_on_at,
            went: &kept.went,
            awaited: &awaited,
            for_others: &for_others,
        };
        let mut changes = follow(&source, &its, &following)?;
        let answers = Answers {
            shown: Some(Shown {
                goes: changes.goes.clone(),
                ..Shown::default()
            }),
            ..Answers::default()
        };
        let coming = Coming {
            files: std::mem::take(&mut changes.files),
            goes: changes.goes.clone(),
            // How many are here is told of a board that comes or is let go of, and of none that is here.
            items: 0,
            is: Far::default(),
            goes_on: false,
            is_ours: false,
            is_past: false,
        };
        let mut says = held(&says);
        let more = says.as_ref().and_then(|had: &Came| had.more.clone());
        // When the board went on under it, it is made anew, and what was written already is not counted again.
        let cards = says
            .as_ref()
            .map_or(0, |had| had.changes.cards)
            .max(changes.cards);
        changes.cards = cards;
        *says = Some(Came {
            more: more.or_else(|| {
                let arrival = arrive_among(&source, &its, &answers);
                let boards = || source.boards.iter();
                let cards = boards().flat_map(|board| &board.cards).map(|card| &card.id);
                let gone = boards().flat_map(|board| &board.gone).map(|gone| &gone.card);
                let cards: BTreeSet<&str> = cards.chain(gone).map(String::as_str).collect();
                let is_read =
                    |from: &Elsewhere| from.tool == source.tool.key && cards.contains(from.id.as_str());
                let read = its.board.items();
                let read = read.filter(|item| item.elsewhere.as_ref().is_some_and(is_read));
                let read = read.map(|item| item.number).collect();
                Some((arrival.left, arrival.colours, read))
            }),
            copied: Those::on(its.board, tool, &copies),
            changes,
        });
        Ok(coming)
    };
    with.arrivals
        .write(&with.folds, &with.engine, (work, place), made)
        .await?;
    let came = held(&came).take();
    came.ok_or(Stopped::Held(Held::Fault))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU64;

    use brigade_board::change::Fields;
    use brigade_board::write::Author;
    use serde_json::{Value, json};

    use super::super::arrivals::Reads;
    use super::super::arrivals::tests::{DANA, Rig};
    use super::super::board::Question;
    use brigade_core::error::Error;

    use super::*;
    use crate::app::right::{self, Rights};
    use crate::engine::Client;
    use crate::gateway::trello::{DANA as THEIR_DANA, KIM, SECRET, There, Trello as StandIn};
    use crate::tool::There as Followed;
    use crate::trello::archive::AT_ONCE as CARDS_AT_ONCE;
    use crate::trello::slate::Slate;
    use crate::trello::tests::{goes_by, just_asked, setting};
    use crate::trello::{Asking, Looked, Reading};

    mod files;
    mod gives;

    /// Nothing is read for a board whose owner has just pressed: the server has it.
    struct Nothing;

    impl Reads for Nothing {
        async fn read(&self, _: &AtWork, _: BTreeSet<String>) -> Result<Arc<Reading>, Held> {
            Err(Held::Fault)
        }

        async fn archive(&self, _: &AtWork, _: Option<&[String]>) -> Result<Source, Held> {
            Err(Held::Fault)
        }
    }

    /// The archived cards are read as the server reads them. With `most` it ends, as when the server is stopped, once it was asked so
    /// often for cards. One card can be too much to read, with whatever is asked for beside it.
    struct Archive(Arc<Trello>, std::sync::atomic::AtomicUsize, Option<String>);

    impl Archive {
        fn of(site: &Site, most: usize) -> Self {
            Self(Arc::clone(&site.with.trello), most.into(), None)
        }
    }

    impl Reads for Archive {
        async fn read(&self, _: &AtWork, _: BTreeSet<String>) -> Result<Arc<Reading>, Held> {
            Err(Held::Fault)
        }

        async fn archive(&self, of: &AtWork, cards: Option<&[String]>) -> Result<Source, Held> {
            let (board, added) = (of.board.as_str(), of.followed.added.as_str());
            let read = match cards {
                None => self.0.archive(board, added).await,
                Some(_) if self.1.load(Ordering::Relaxed) == 0 => return Err(Held::Fault),
                Some(cards) if self.2.as_ref().is_some_and(|large| cards.contains(large)) => {
                    return Err(Held::By(crate::trello::Trouble::TooLarge));
                }
                Some(cards) => {
                    self.1.fetch_sub(1, Ordering::Relaxed);
                    self.0.archived(board, added, cards).await
                }
            };
            read.map_err(Held::By)?.ok_or(Held::Again)
        }
    }

    mod jira;
    mod later;
    mod makes;
    mod slate;

    /// A team whose board from Trello is here, and the server that follows it. No time goes by but where a test says so.
    struct Site<T = Trello> {
        rig: Rig,
        at: StandIn,
        with: With<T>,
        follower: Arc<Follower>,
        board: String,
        stopping: watch::Sender<bool>,
    }

    /// So much time goes by for what a follower has in its memory.
    fn time_passes(follower: &Follower, time: Duration) {
        let back = |at: &mut Instant| *at = at.checked_sub(time).unwrap();
        for its in held(&follower.its).values_mut() {
            its.whole.iter_mut().for_each(back);
            its.until.iter_mut().for_each(back);
            its.silent.iter_mut().for_each(back);
            its.failing.values_mut().for_each(|(_, until)| back(until));
            its.barred.iter_mut().for_each(|(until, _)| back(until));
            its.files.goes_by(time);
            its.gives.goes_by(time);
            let read = its.stands.read.iter_mut();
            read.for_each(|at| at.seconds -= i64::try_from(time.as_secs()).unwrap());
        }
        held(&follower.called).until.iter_mut().for_each(back);
    }

    /// A tool that the tests are run with.
    trait AtTool: Followed {
        /// How many requests it takes to have a card go to another list.
        const MOVES: usize;
        /// What it is asked when the answer for a card was lost.
        const ASKS_FOR_IT: &'static str;

        fn start(at: &StandIn) -> Arc<Self>;

        /// What asks the stand-in, under whatever it says itself.
        fn trello(of: &Arc<Self>) -> &Arc<Trello>;

        fn told(&self, source: Source) -> Source;

        /// A board as it is shown to whoever presses for it.
        async fn reading(of: &Arc<Self>, team_ref: &str, board: &str) -> Arc<Reading> {
            let asking = Asking {
                team_ref,
                team_name: "ops",
                is_alone: true,
                follows: None,
            };
            let trello = Self::trello(of);
            trello.look_for(asking, false, "").await.unwrap();
            let looked = trello
                .look(asking, &[board.to_owned()], Duration::from_secs(60))
                .await;
            let Looked::Read(together) = looked.unwrap() else {
                panic!("it is still being read")
            };
            let reading = together.only();
            Arc::new(Reading {
                id: reading.id.clone(),
                team_ref: reading.team_ref.clone(),
                board: reading.board.clone(),
                source: Arc::new(of.told(Source::clone(&reading.source))),
                read_at: reading.read_at,
                added: reading.added.clone(),
                words: reading.words.clone(),
            })
        }
    }

    impl AtTool for Trello {
        const MOVES: usize = 1;
        const ASKS_FOR_IT: &'static str = "members/me/actions";

        fn start(at: &StandIn) -> Arc<Self> {
            Arc::new(Self::new(setting(at)))
        }

        fn trello(of: &Arc<Self>) -> &Arc<Trello> {
            of
        }

        fn told(&self, source: Source) -> Source {
            source
        }
    }

    impl AtTool for Slate {
        /// Into the list, and to its place in that.
        const MOVES: usize = 2;
        const ASKS_FOR_IT: &'static str = "/marked/";

        fn start(at: &StandIn) -> Arc<Self> {
            Arc::new(Self::new(Trello::start(at)))
        }

        fn trello(of: &Arc<Self>) -> &Arc<Trello> {
            &of.trello
        }

        fn told(&self, source: Source) -> Source {
            Self::told(self, source)
        }
    }

    /// Runs each of these at Trello, and at the made-up tool beside it.
    macro_rules! at_both {
        ($($test:ident),+ $(,)?) => { $(
            mod $test {
                #[tokio::test]
                async fn trello() {
                    super::$test::<crate::trello::Trello>().await;
                }

                #[tokio::test]
                async fn slate() {
                    super::$test::<crate::trello::slate::Slate>().await;
                }
            }
        )+ };
    }
    use at_both;

    impl Site {
        async fn new(name: &str) -> Self {
            Self::at(name).await
        }

        async fn with_board(name: &str, board: impl FnOnce(&mut There) -> String) -> Self {
            Self::on(name, board).await
        }
    }

    impl<T: AtTool> Site<T> {
        async fn at(name: &str) -> Self {
            Self::on(name, |there| there.add("ferry-app", "Ferry app", KIM)).await
        }

        async fn on(name: &str, board: impl FnOnce(&mut There) -> String) -> Self {
            Self::with_rig(name, board, async |rig, trello, board| {
                rig.brings_it(T::reading(trello, &rig.team_ref, board).await)
                    .await;
            })
            .await
        }

        /// The same where an owner presses in a way of its own.
        async fn with_rig(
            name: &str,
            board: impl FnOnce(&mut There) -> String,
            brings: impl AsyncFnOnce(&Rig, &Arc<T>, &str),
        ) -> Self {
            let name = format!("{name}-{}", T::TOOL.key);
            let (rig, at) = (Rig::new(&name).await, StandIn::start());
            let board = at.with(board);
            let trello = T::start(&at);
            brings(&rig, &trello, &board).await;
            assert_eq!(rig.works(&board, &Nothing).await, None);
            let with = With {
                folds: Arc::clone(&rig.folds),
                engine: rig.engine.clone(),
                trello,
                arrivals: Arc::clone(&rig.arrivals),
                disk: {
                    let disk = Disk::of::<T>(&rig.data, [7; 32]).unwrap();
                    disk.asking.is_old();
                    Arc::new(disk)
                },
                store: None,
            };
            with.arrivals.knows(&with.disk);
            Self {
                rig,
                at,
                with,
                follower: Arc::default(),
                board,
                stopping: watch::Sender::new(false),
            }
        }

        fn engine(&self) -> &Client {
            &self.rig.engine
        }

        fn puts_right(&self) -> right::With {
            right::With {
                folds: Arc::clone(&self.with.folds),
                engine: self.engine().clone(),
                arrivals: Arc::clone(&self.with.arrivals),
            }
        }

        /// The server looks, as each minute or after a call, and is through with it.
        async fn looks(&self, is_minute: bool) {
            let stopping = self.stopping.subscribe();
            for look in self.follower.pass(&self.with, is_minute, &stopping).await {
                look.await.unwrap();
            }
        }

        /// So many minutes go by, at whose end it looks once.
        async fn after(&self, minutes: u64) {
            let time = Duration::from_secs(minutes * 60);
            goes_by(T::trello(&self.with.trello), time);
            self.goes_by(time);
            self.looks(true).await;
        }

        /// So much time goes by for what the server has in its memory of the boards.
        fn goes_by(&self, time: Duration) {
            time_passes(&self.follower, time);
        }

        /// The server is started again on the same directory.
        fn starts_again(&mut self) {
            self.follower = Arc::default();
            self.with.disk = Arc::new(Disk::of::<T>(&self.rig.data, [7; 32]).unwrap());
            self.with.arrivals.knows(&self.with.disk);
        }

        async fn asks(&self, question: Question) -> Value {
            let browser = Some(DANA.to_owned());
            let answer = self
                .rig
                .folds
                .answer(self.engine(), browser, &self.rig.team_ref, question);
            serde_json::from_str(&answer.await.unwrap()).unwrap()
        }

        /// Where the team's board stands: the same as long as nothing is written on it.
        async fn cursor(&self) -> Value {
            self.asks(Question::Board).await["cursor"].clone()
        }

        async fn item(&self, number: i64) -> Value {
            let board = self.asks(Question::Board).await;
            let items = board["items"].as_array().unwrap();
            let row = items.iter().find(|item| item["number"] == number);
            let Some(row) = row else { return Value::Null };
            let id = row["id"].as_str().unwrap().to_owned();
            self.asks(Question::Item(id)).await["item"].clone()
        }

        /// What the app is told of the boards that are followed.
        async fn followed(&self) -> Value {
            let stands = self
                .follower
                .stand(&self.rig.team_ref, Some(&self.with.disk.asking));
            self.asks(Question::Followed(
                HashMap::new(),
                stands,
                crate::trello::workspaces::ThereNow::default(),
                crate::jira::SpacesNow::default(),
            ))
            .await
        }

        /// How the board stands, as the page has it.
        async fn stands(&self) -> Value {
            self.followed().await["boards"][0].clone()
        }

        fn there<D>(&self, does: impl FnOnce(&mut There, &str) -> D) -> D {
            self.at.with(|there| does(there, &self.board))
        }

        /// Dana does something on the board here.
        async fn acts(&self, act: Value) {
            self.may_act(act).await.unwrap();
        }

        /// The same where it can be refused.
        async fn may_act(&self, act: Value) -> Result<(), Error> {
            let act = serde_json::from_value(act).unwrap();
            let over = super::makes::word_over(&act);
            let act = (act, None);
            // Each is one of its own: the same id again would be the same act, sent twice.
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let id = format!(
                "6f1d2c3b-4a59-4687-9786-{:012x}",
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let of = (self.rig.team_ref.as_str(), id.as_str());
            let folds = &self.rig.folds;
            folds.act(self.engine(), Some(DANA.to_owned()), of, act).await?;
            if let Some((item, asked_at)) = over {
                let disk = Arc::clone(&self.with.disk);
                super::makes::is_made_anew(disk, self.rig.team_ref.clone(), item, asked_at).await;
            }
            Ok(())
        }

        async fn owner(
            &self,
            ask: impl FnOnce(Option<String>, String, &'static str, String) -> ConnectionAsk,
        ) {
            let ask = ask(
                Some(DANA.to_owned()),
                self.rig.team_ref.clone(),
                T::TOOL.key,
                self.board.clone(),
            );
            self.engine().connection(ask).await.unwrap();
        }
    }

    at_both!(
        what_changes_there_changes_here_within_a_minute,
        after_a_break_nothing_is_missed_and_nothing_comes_twice,
        a_board_that_it_was_taken_off_waits_for_the_owner_when_it_is_added_again,
        a_call_from_a_board_that_was_moved_away_brings_nothing,
        a_hundred_cards_that_are_archived_at_once_end_soon,
        a_look_that_breaks_off_undoes_nothing_that_was_changed_here_since,
        what_changes_here_changes_there,
        what_waits_goes_once_and_in_order,
        what_trello_refuses_is_said_and_keeps_nothing_else,
        who_and_what_is_on_a_card_changes_there,
        a_yes_that_is_taken_back_stops_what_is_on_its_way,
        what_is_written_while_something_is_on_its_way_goes_next,
        where_it_may_only_read_the_board_says_so_and_nothing_is_lost,
        a_card_that_is_never_answered_for_holds_up_no_other,
        a_board_that_was_moved_away_or_closed_keeps_what_came,
        the_last_word_on_a_card_comes_before_it_ends,
    );

    /// The texts of a work item's comments, the oldest first.
    /// Nobody is told how a label looks before all is read, and that none has a colour is told too.
    #[tokio::test]
    async fn the_colours_of_labels_are_told_once_they_are_read() {
        let mut site = Site::new("colours").await;
        assert_eq!(site.followed().await.get("colours"), None);
        site.looks(true).await;
        assert!(site.followed().await["colours"].is_object());
        site.starts_again();
        assert_eq!(site.followed().await.get("colours"), None);
    }

    fn said(item: &Value) -> Vec<&str> {
        let all = item["comments"].as_array().into_iter().flatten();
        all.map(|note| note["text"].as_str().unwrap()).collect()
    }

    /// What is done to a card there is so here at the next look, under the name of whoever did it, and a look at a board that nobody
    /// touched is one question and writes nothing.
    async fn what_changes_there_changes_here_within_a_minute<T: AtTool>() {
        let site = Site::<T>::at("follow").await;
        let before = site.cursor().await;
        site.looks(true).await;
        assert_eq!(site.cursor().await, before, "it came as it is there");
        assert_eq!(site.stands().await["held"], Value::Null);

        let [moved, named, written, done, gone] =
            site.there(|there, board| [41, 12, 45, 38, 44].map(|number| there.numbered(board, number)));
        let made = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            there.set(board, &moved, THEIR_DANA, "idList", json!(list));
            there.set(board, &named, KIM, "name", json!("Show the menu"));
            there.comment(board, &written, KIM, "It is painted.");
            there.set(board, &done, KIM, "closed", json!(true));
            there.delete(board, &gone, KIM);
            there.make(board, &list, KIM, "Count the lifebelts")
        });
        site.after(1).await;
        let item = site.item(41).await;
        assert_eq!(item["elsewhere"]["list"], "Next up");
        assert_eq!(item["list"], "todo", "{item}");
        let last = item["history"].as_array().unwrap().last().unwrap();
        assert_eq!(
            (&last["what"], &last["theirs"]),
            (
                &json!("moved to Todo"),
                &json!({"by": THEIR_DANA, "tool": T::TOOL.key})
            ),
        );
        assert_eq!(site.item(12).await["title"], "Show the menu");
        assert_eq!(said(&site.item(45).await).last(), Some(&"It is painted."));
        let number = site.there(|there, board| there.card(board, &made)["idShort"].as_i64().unwrap());
        assert_eq!(site.item(number).await["title"], "Count the lifebelts");
        let stands = site.stands().await;
        assert!(
            stands["read"].is_string() && stands["changed"].is_string(),
            "{stands}"
        );
        assert_eq!((&stands["held"], &stands["cut"]), (&Value::Null, &Value::Null));

        // An hour's look finds nothing that the minute's left out, and one of a board at rest asks for nothing of it.
        let after = site.cursor().await;
        let asked = site.at.stand_in.asked().len();
        site.after(1).await;
        assert_eq!(
            (site.cursor().await, site.at.stand_in.asked().len()),
            (after.clone(), asked + 1)
        );
        site.after(61).await;
        assert_eq!(site.cursor().await, after);
    }

    /// Somebody's machine was offline while the board came, and gave its work the numbers of cards. The server puts each right by
    /// itself, though nothing changed at Trello, and looks through the board once for each time that it went on.
    #[tokio::test]
    async fn work_with_a_number_of_the_cards_gets_another() {
        let mut site = Site::new("numbers").await;
        site.looks(true).await;
        assert_eq!(site.followed().await["numbers_from"], json!([10_001]));
        let adds = |who: &mut Author<'_>, board: &Board, title: &str| {
            let set = Fields {
                title: Some(title.to_owned()),
                list: Some("todo".to_owned()),
                ..Fields::default()
            };
            who.add(board, set).unwrap()
        };
        // The rig has the board as it was before the other came.
        for nth in 1..=6 {
            site.rig
                .pushes(|who, board| adds(who, board, &format!("Offline {nth}")))
                .await;
        }
        // The work of before ends at 900.
        assert_eq!(site.item(901).await["title"], "Offline 1");
        site.after(1).await;
        for nth in 1..=6 {
            let item = site.item(10_000 + nth).await;
            assert_eq!(item["title"], format!("Offline {nth}"));
            assert_eq!(item["former_numbers"], json!([900 + nth]));
            let last = item["history"].as_array().unwrap().last().unwrap();
            assert_eq!(
                last["what"],
                format!("renumbered from {} to {}", 900 + nth, 10_000 + nth)
            );
            assert!(last["by"].is_null() && last["theirs"].is_null(), "{last}");
        }
        assert_eq!(site.item(901).await, Value::Null);
        assert_eq!(site.item(900).await["former_numbers"], Value::Null);
        let after = site.cursor().await;
        site.after(1).await;
        site.after(61).await;
        assert_eq!(site.cursor().await, after);
    }

    /// A call says which card, and only that one is read. One that never came is no loss, and one that comes twice, late or of a card
    /// that nobody touched changes nothing.
    #[tokio::test]
    async fn a_call_has_it_look_and_is_believed_no_further() {
        let site = Site::new("calls").await;
        site.looks(true).await;
        let [moved, other] = site.there(|there, board| [41, 45].map(|number| there.numbered(board, number)));
        site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            there.set(board, &moved, KIM, "idList", json!(list));
            there.set(board, &other, KIM, "name", json!("Another title"));
        });
        let whole = |site: &Site| site.at.count("cards/visible");
        let before = whole(&site);
        site.follower.heard(&site.board, Some(&moved));
        site.looks(false).await;
        assert_eq!(site.item(41).await["list"], "todo");
        assert_eq!(
            (whole(&site), site.at.count(&format!("cards/{moved}"))),
            (before, 1)
        );
        assert_ne!(site.item(45).await["title"], "Another title");
        // The call for the other was lost, and the minute finds it.
        site.after(1).await;
        assert_eq!(site.item(45).await["title"], "Another title");

        let after = site.cursor().await;
        for card in [
            Some(moved.as_str()),
            Some(other.as_str()),
            None,
            Some("6b3444be92b17fd20739d7ff"),
        ] {
            site.follower.heard(&site.board, card);
            site.follower.heard(&site.board, card);
            site.looks(false).await;
            assert_eq!(site.cursor().await, after, "{card:?}");
        }
        // One of a board that nobody follows is asked for by nobody.
        let asked = site.at.stand_in.asked().len();
        site.follower.heard("6b3444be92b17fd20739d7ff", None);
        site.looks(false).await;
        assert_eq!(site.at.stand_in.asked().len(), asked);
    }

    /// Two of one name there are told apart by what they sign in with, whichever of them comes later and whatever is read again.
    /// Once there is one of the name, that one has it alone.
    #[tokio::test]
    async fn two_of_one_name_there_are_told_apart_for_good() {
        async fn kims(site: &Site) -> Vec<String> {
            let board = site.asks(Question::Board).await;
            let people = board["people"].as_array().unwrap().iter();
            let names = people.map(|one| one["name"].as_str().unwrap().to_owned());
            let kims: BTreeSet<String> = names.filter(|name| name.to_lowercase().contains("kim")).collect();
            kims.into_iter().collect()
        }
        let becomes = |site: &Site, was: &str, name: &str, username: &str| {
            site.there(|there, board| {
                let all = there.boards.get_mut(board).unwrap()["members"]
                    .as_array_mut()
                    .unwrap();
                let one = all.iter_mut().find(|one| one["username"] == was).unwrap();
                (one["fullName"], one["username"]) = (json!(name), json!(username));
            });
        };
        let both = ["Kim Ortiz (kim-ortiz)", "Kim Ortiz (sam.okafor)"];
        // They are there when the board is brought.
        let mut site = Site::with_board("alike", |there| {
            let board = there.add("ferry-app", "Ferry app", KIM);
            let all = there.boards.get_mut(&board).unwrap()["members"]
                .as_array_mut()
                .unwrap();
            let sam = all
                .iter_mut()
                .find(|one| one["username"] == "sam.okafor")
                .unwrap();
            sam["fullName"] = json!("Kim Ortiz");
            board
        })
        .await;
        assert_eq!(kims(&site).await, both);
        site.looks(true).await;
        assert_eq!(kims(&site).await, both);
        let cursor = site.cursor().await;
        site.after(60).await;
        assert_eq!(kims(&site).await, both);
        site.starts_again();
        site.looks(true).await;
        assert_eq!(kims(&site).await, both);
        assert_eq!(site.cursor().await, cursor, "nothing was written over it again");
        // Whichever of them somebody picks here is on the card there.
        site.writes_back().await;
        let card = site.there(|there, board| there.numbered(board, 41));
        for (name, username) in both.iter().zip(["kim-ortiz", "sam.okafor"]) {
            let people = site.asks(Question::Board).await["people"].clone();
            let mut all = people.as_array().unwrap().iter();
            let person = all.find(|one| one["name"] == *name).unwrap()["id"].clone();
            let item = site.item(41).await["id"].clone();
            site.acts(json!({"do": "assign", "id": item, "to": {"person_id": person}}))
                .await;
            site.looks(false).await;
            assert_eq!(site.item(41).await["assignee"], *name);
            let member = site.there(|there, board| {
                let mut all = there.boards[board]["members"].as_array().unwrap().iter();
                all.find(|one| one["username"] == username).unwrap()["id"].clone()
            });
            assert_eq!(site.card(&card)["idMembers"], json!([member]), "{name}");
        }
        // The username alone changes there.
        becomes(&site, "sam.okafor", "Kim Ortiz", "samnew");
        site.after(60).await;
        assert_eq!(kims(&site).await, ["Kim Ortiz (kim-ortiz)", "Kim Ortiz (samnew)"]);
        // And back again.
        becomes(&site, "samnew", "Kim Ortiz", "sam.okafor");
        site.after(60).await;
        assert_eq!(kims(&site).await, both);
        becomes(&site, "sam.okafor", "Sam Okafor", "samnew");
        site.after(60).await;
        assert_eq!(kims(&site).await, ["Kim Ortiz"]);

        // The second one of the name comes later.
        let site = Site::new("alike-later").await;
        site.looks(true).await;
        assert_eq!(kims(&site).await, ["Kim Ortiz"]);
        becomes(&site, "sam.okafor", "KIM ORTIZ", "sam.okafor");
        site.after(60).await;
        assert_eq!(
            kims(&site).await,
            ["KIM ORTIZ (sam.okafor)", "Kim Ortiz (kim-ortiz)"]
        );
    }

    /// What moves no time there is so here within the hour.
    #[tokio::test]
    async fn a_label_that_was_renamed_comes_with_the_hour() {
        let site = Site::new("hour").await;
        site.looks(true).await;
        site.there(|there, board| {
            let labels = there.boards.get_mut(board).unwrap()["labels"]
                .as_array_mut()
                .unwrap();
            let label = labels.iter_mut().find(|label| label["name"] == "App").unwrap();
            label["name"] = json!("Program");
        });
        site.after(1).await;
        assert_eq!(site.item(41).await["tags"], json!(["App", "Bug"]));
        site.after(60).await;
        assert_eq!(site.item(41).await["tags"], json!(["Bug", "Program"]));
    }

    /// While Trello does not answer the board says so, since when, and goes on by itself with all that changed, once.
    async fn after_a_break_nothing_is_missed_and_nothing_comes_twice<T: AtTool>() {
        let mut site = Site::<T>::at("break").await;
        site.looks(true).await;
        let read = site.stands().await["read"].clone();
        site.there(|there, _| there.mood.is_down = true);
        site.after(1).await;
        let stands = site.stands().await;
        assert_eq!(stands["held"], "down");
        assert!(
            stands["read"].as_str().unwrap() < read.as_str().unwrap(),
            "it was in step a minute ago"
        );
        let [moved, written] =
            site.there(|there, board| [41, 45].map(|number| there.numbered(board, number)));
        let note = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            there.set(board, &moved, KIM, "idList", json!(list));
            there.comment(board, &written, KIM, "It is painted.")
        });
        // Also a server that was started again knows since when.
        site.starts_again();
        site.looks(true).await;
        assert_eq!(site.stands().await["held"], "down");
        site.after(30).await;
        site.there(|there, _| there.mood.is_down = false);
        site.after(1).await;
        let stands = site.stands().await;
        assert_eq!(
            (&stands["held"], &stands["back"]["cards"]),
            (&Value::Null, &json!(2))
        );
        assert_eq!(site.item(41).await["list"], "todo");
        assert_eq!(said(&site.item(45).await), ["It is painted."]);

        let after = site.cursor().await;
        site.starts_again();
        site.looks(true).await;
        assert_eq!(site.cursor().await, after);
        // A comment that is changed is the same one, and one that is deleted leaves its name.
        site.there(|there, board| there.comment_again(board, &written, &note, Some("It is painted twice.")));
        site.after(1).await;
        assert_eq!(said(&site.item(45).await), ["It is painted twice."]);
        site.there(|there, board| there.comment_again(board, &written, &note, None));
        site.after(1).await;
        let item = site.item(45).await;
        assert_eq!(item["comments"][0]["theirs"]["deleted"], true, "{item}");
        assert_eq!(said(&item), [""]);
    }

    /// Taken off, the server reads nothing more of the board, and added again it waits for the owner: the board can be another
    /// team's by then.
    async fn a_board_that_it_was_taken_off_waits_for_the_owner_when_it_is_added_again<T: AtTool>() {
        let site = Site::<T>::at("off").await;
        site.looks(true).await;
        let before = site.cursor().await;
        let cut = async || site.stands().await["cut"]["is"].clone();
        let whole = site.there(There::take_off);
        site.after(1).await;
        assert_eq!(cut().await, "taken_off");
        site.at
            .with(|there| there.boards.insert(site.board.clone(), whole));
        let moved = site.there(|there, board| {
            there.add_again(board, KIM);
            let (card, list) = (there.numbered(board, 41), there.list_named(board, "Next up"));
            there.set(board, &card, KIM, "idList", json!(list));
            card
        });
        let asked = site.at.count("/cards");
        site.after(1).await;
        assert_eq!(cut().await, "added_again");
        site.follower.heard(&site.board, Some(&moved));
        site.looks(false).await;
        site.after(61).await;
        assert_eq!(
            (cut().await, site.at.count("/cards")),
            (json!("added_again"), asked)
        );
        assert_eq!(site.cursor().await, before);

        let of = |is_alone| Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone,
            follows: None,
        };
        let work = site.rig.engine.here().await.unwrap().remove(0);
        let had = (work.workspace.as_str(), work.followed.added.as_str());
        let trello = T::trello(&site.with.trello);
        // On a server with more teams it is to be shown first whose it is now.
        let refused = trello.taken_back(of(false), &site.board, had).await.unwrap_err();
        assert_eq!(refused.details["reason"], "not_shown");
        let added = trello.taken_back(of(true), &site.board, had).await.unwrap();
        site.owner(|browser, team, tool, board| {
            ConnectionAsk::TakeAgain(browser, team, tool, board, (added, None))
        })
        .await;
        site.after(1).await;
        assert_eq!(
            (cut().await, site.item(41).await["list"].clone()),
            (Value::Null, json!("todo"))
        );
    }

    /// The call comes before the minute's question for all boards has said that it is in another workspace.
    async fn a_call_from_a_board_that_was_moved_away_brings_nothing<T: AtTool>() {
        let site = Site::<T>::at("called-away").await;
        site.looks(true).await;
        let before = site.cursor().await;
        let card = site.there(|there, board| {
            there.boards.get_mut(board).unwrap()["idOrganization"] = json!("6b3444be92b17fd20739d7ff");
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("Of another workspace"));
            card
        });
        site.follower.heard(&site.board, Some(&card));
        site.looks(false).await;
        assert_eq!(site.stands().await["cut"]["is"], "moved_away");
        assert_eq!(site.cursor().await, before);
    }

    /// A whole list is archived: every card of it ends within two looks, and it is not called in step before.
    async fn a_hundred_cards_that_are_archived_at_once_end_soon<T: AtTool>() {
        let site = Site::<T>::at("hundred").await;
        site.looks(true).await;
        let made: Vec<String> = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            let made = (0..200).map(|nth| there.make(board, &list, KIM, &format!("Made {nth}")));
            made.collect()
        });
        site.after(1).await;
        let open = async || {
            let board = site.asks(Question::Board).await;
            let items = board["items"].as_array().unwrap().iter();
            let made = items.filter(|one| one["title"].as_str().unwrap().starts_with("Made "));
            made.filter(|one| one.get("state").is_none_or(|state| state == "open"))
                .count()
        };
        assert_eq!(open().await, 200);
        site.there(|there, board| {
            for card in &made {
                there.delete(board, card, KIM);
            }
        });
        site.after(1).await;
        site.after(1).await;
        assert_eq!(open().await, 0);
    }

    /// One question of a look is not answered after some of it was written.
    async fn a_look_that_breaks_off_undoes_nothing_that_was_changed_here_since<T: AtTool>() {
        let site = Site::<T>::at("broken").await;
        site.looks(true).await;
        let gone = site.there(|there, board| {
            let (card, gone) = (there.numbered(board, 41), there.numbered(board, 44));
            let list = there.list_named(board, "Next up");
            there.set(board, &card, KIM, "idList", json!(list));
            there.set(board, &gone, KIM, "closed", json!(true));
            gone
        });
        site.there(|there, _| there.mood.fails = Some(format!("cards/{gone}")));
        site.after(1).await;
        let item = site.item(41).await;
        assert_eq!(
            (&item["list"], &site.stands().await["held"]),
            (&json!("todo"), &json!("down"))
        );
        site.acts(json!({"do": "move", "id": item["id"], "list": "done"}))
            .await;
        site.there(|there, _| there.mood.fails = None);
        site.after(1).await;
        assert_eq!(site.item(41).await["list"], "done");
        assert_eq!(site.item(44).await["elsewhere"]["stands"], "archived");
    }

    /// Ends once the clock is in its next second: a board tells its times to the second.
    async fn in_the_next_second() {
        let of_this_one = u64::try_from(now().0.rem_euclid(1_000_000_000)).unwrap();
        tokio::time::sleep(Duration::from_nanos(1_020_000_000 - of_this_one)).await;
    }

    /// Runs a test's cases beside each other, each on a server and a board of its own: they mostly wait.
    async fn each_at_once<C>(cases: impl IntoIterator<Item = C>, runs: impl AsyncFn(C)) {
        let mut all: Vec<_> = { cases.into_iter() }.map(|case| Box::pin(runs(case))).collect();
        std::future::poll_fn(|cx| {
            all.retain_mut(|one| one.as_mut().poll(cx).is_pending());
            match all.is_empty() {
                true => std::task::Poll::Ready(()),
                false => std::task::Poll::Pending,
            }
        })
        .await;
    }

    /// Waits for what comes by itself. The minute ends a hang and proves nothing.
    async fn until(is: impl Fn() -> bool) {
        let comes = async {
            while !is() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(60), comes)
            .await
            .expect("it comes");
    }

    /// What somebody does in the pause that the tool wants. A pause is real time, so on a slow machine that can come too late: such a round
    /// shows nothing, says so, and is made again with a longer pause. The round measures that itself, before it looks at what came of it: a
    /// fault of the server is never taken for a round that was too late.
    async fn in_a_pause(round: impl AsyncFn(u64) -> bool) {
        for seconds in [2, 8, 30] {
            if round(seconds).await {
                return;
            }
            crate::note::note(&format!(
                "a round with a pause of {seconds} s was too late and shows nothing"
            ));
        }
        panic!("never was it done before the pause was over, so this shows nothing");
    }

    impl<T: AtTool> Site<T> {
        /// It looks, and once `is_asked` holds of what it has asked there, which has no answer before that, this is done.
        async fn looks_while<D>(&self, is_asked: impl Fn() -> bool, does: impl Future<Output = D>) -> D {
            let holds = |is| self.there(|there, _| there.mood.holds_writes = is);
            holds(true);
            let does = async {
                until(is_asked).await;
                let done = does.await;
                holds(false);
                done
            };
            tokio::join!(self.looks(false), does).1
        }

        /// Its owner has what is changed here go there too. A board tells its times to the second, and what was changed in the very second
        /// of the yes does not go, so this ends in the next.
        async fn writes_back(&self) {
            self.there(|there, _| there.writes = true);
            self.owner(|browser, team, tool, board| {
                ConnectionAsk::WriteBack(browser, team, tool, board, (true, false), None)
            })
            .await;
            in_the_next_second().await;
        }

        /// What was written there, as its requests: the method and the path, and the body.
        fn written(&self) -> Vec<(String, Value)> {
            let asked = self.at.stand_in.asked();
            let asked = asked.iter().filter(|asked| asked.named().contains(" /1/cards/"));
            let writes = asked.filter(|asked| !asked.named().starts_with("GET "));
            writes.map(|asked| (asked.named(), asked.json())).collect()
        }

        fn card(&self, card: &str) -> Value {
            self.there(|there, board| there.card(board, card).clone())
        }

        fn own_notes(&self, card: &str) -> Vec<String> {
            let all = self.there(|there, board| there.history[board].clone());
            let ours = all.iter().filter(|entry| {
                entry["idMemberCreator"] == crate::gateway::trello::ACCOUNT
                    && entry["type"] == "commentCard"
                    && entry["data"]["card"]["id"] == card
            });
            let mut texts: Vec<String> = ours
                .map(|entry| entry["data"]["text"].as_str().unwrap().to_owned())
                .collect();
            texts.reverse();
            texts
        }
    }

    /// What is changed here is so there at once, in one request for a card, and neither it nor what is read of it is news here.
    async fn what_changes_here_changes_there<T: AtTool>() {
        let site = Site::<T>::at("back").await;
        site.looks(true).await;
        let item = site.item(41).await;
        let card = site.there(|there, board| there.numbered(board, 41));
        site.acts(json!({"do": "comment", "id": item["id"], "text": "From before."}))
            .await;
        site.looks(true).await;
        assert_eq!(site.written(), []);

        site.writes_back().await;
        site.looks(false).await;
        assert_eq!(site.written(), [], "what was written before the yes stays here");
        assert!(site.stands().await["writes"]["since"].is_string());
        site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
            .await;
        site.acts(json!({"do": "comment", "id": item["id"], "text": "The first."}))
            .await;
        site.acts(json!({"do": "comment", "id": item["id"], "text": "The second."}))
            .await;
        let told = site.item(41).await["history"].clone();
        site.looks(false).await;
        let list = site.there(|there, board| there.list_named(board, "Next up"));
        assert_eq!(site.card(&card)["idList"], json!(list));
        let who = "dana";
        assert_eq!(
            site.own_notes(&card),
            [format!("{who}:\n\nThe first."), format!("{who}:\n\nThe second.")]
        );
        assert_eq!(site.written().len(), T::MOVES + 2);
        let then = site.item(41).await;
        assert_eq!(then["history"], told);
        assert_eq!(
            (&then["list"], &then["elsewhere"]["list"]),
            (&json!("todo"), &json!("Next up"))
        );
        assert_eq!(
            said(&then)
                .iter()
                .filter(|text| text.contains("The first."))
                .count(),
            1
        );
        assert_eq!(site.followed().await["boards"][0]["apart"], Value::Null);

        // It ends here, and there it is put away as complete. Then nothing goes round.
        site.acts(json!({"do": "state", "id": item["id"], "is": "done"}))
            .await;
        site.looks(false).await;
        assert_eq!(
            (&site.card(&card)["closed"], &site.card(&card)["dueComplete"]),
            (&json!(true), &json!(true))
        );
        site.acts(json!({"do": "state", "id": item["id"], "is": "open"}))
            .await;
        site.looks(false).await;
        assert_eq!(
            (&site.card(&card)["closed"], &site.card(&card)["dueComplete"]),
            (&json!(false), &json!(false))
        );
        let (written, stands) = (site.written().len(), site.cursor().await);
        // Opened again it goes to its place as well.
        assert_eq!(written, 2 * T::MOVES + 3);
        site.after(1).await;
        site.after(61).await;
        assert_eq!((site.written().len(), site.cursor().await), (written, stands));
    }

    /// While Trello does not answer, what was changed here waits, and goes once and in its order, also where the server was started again
    /// and remembers nothing.
    async fn what_waits_goes_once_and_in_order<T: AtTool>() {
        let mut site = Site::<T>::at("back-waits").await;
        site.looks(true).await;
        site.writes_back().await;
        let [first, second] = [site.item(41).await, site.item(45).await];
        let [one, two] = site.there(|there, board| [41, 45].map(|number| there.numbered(board, number)));
        site.there(|there, _| there.mood.is_down = true);
        for text in ["One.", "Two.", "Two."] {
            site.acts(json!({"do": "comment", "id": first["id"], "text": text}))
                .await;
        }
        site.acts(json!({"do": "comment", "id": second["id"], "text": "Three."}))
            .await;
        site.after(1).await;
        assert_eq!(site.stands().await["held"], "down");
        site.starts_again();
        site.after(1).await;
        // It answers again, but breaks off at the second card.
        site.there(|there, _| {
            there.mood.is_down = false;
            there.mood.fails = Some(format!("cards/{two}/actions"));
        });
        site.after(1).await;
        assert_eq!((site.own_notes(&one).len(), site.own_notes(&two).len()), (3, 0));
        // The server ends, and what it had written down is lost with it.
        site.starts_again();
        std::fs::remove_dir_all(site.rig.data.join(T::TOOL.key)).unwrap();
        site.with.disk = Arc::new(Disk::of::<T>(&site.rig.data, [7; 32]).unwrap());
        site.there(|there, _| there.mood.fails = None);
        site.after(1).await;
        site.after(1).await;
        let texts = site.own_notes(&one);
        let texts: Vec<&str> = texts
            .iter()
            .map(|text| text.rsplit("\n\n").next().unwrap())
            .collect();
        assert_eq!(texts, ["One.", "Two.", "Two."]);
        assert_eq!(site.own_notes(&two).len(), 1);
        assert_eq!(site.stands().await["held"], Value::Null);
    }

    /// A card that Trello does not let Brigade change keeps nothing else from going, is not asked for each minute, and its work item says so.
    /// It is tried again once somebody else changed the card, and with the hour's look.
    async fn what_trello_refuses_is_said_and_keeps_nothing_else<T: AtTool>() {
        let site = Site::<T>::at("back-refused").await;
        site.looks(true).await;
        site.writes_back().await;
        let [locked, open] = site.there(|there, board| [41, 45].map(|number| there.numbered(board, number)));
        site.there(|there, _| there.mood.locked.push(locked.clone()));
        for number in [41, 45] {
            let item = site.item(number).await;
            site.acts(json!({"do": "comment", "id": item["id"], "text": "Look at it."}))
                .await;
        }
        site.looks(false).await;
        assert_eq!(
            (site.own_notes(&locked).len(), site.own_notes(&open).len()),
            (0, 1)
        );
        let refused = json!([{"number": 41, "why": "refused"}]);
        let stands = site.stands().await;
        assert_eq!((&stands["stays"], &stands["held"]), (&refused, &Value::Null));
        let tried = site.written().len();
        site.after(1).await;
        let item = site.item(45).await;
        site.acts(json!({"do": "comment", "id": item["id"], "text": "And again."}))
            .await;
        site.looks(false).await;
        assert_eq!(site.written().len(), tried + 1);
        assert_eq!(site.stands().await["stays"], refused);
        // The hour's look tries it once, and so does one that finds the card changed.
        site.after(61).await;
        for more in [2, 3] {
            for _ in 0..2 {
                site.after(1).await;
            }
            assert_eq!(site.written().len(), tried + more);
            let due = json!(format!("2027-01-0{more}T12:00:00.000Z"));
            site.there(|there, board| there.set(board, &locked, KIM, "due", due));
        }
        site.after(1).await;
        site.looks(false).await;
        assert_eq!(site.written().len(), tried + 4);
        assert_eq!(site.stands().await["stays"], refused);
        // Somebody lets it: with the hour's look it goes.
        site.there(|there, _| there.mood.locked.clear());
        site.after(61).await;
        site.after(1).await;
        assert_eq!(site.own_notes(&locked).len(), 1);
        assert_eq!(site.stands().await["stays"], Value::Null);
    }

    /// Whom it is given to and its labels go one by one, and none of it is news here.
    async fn who_and_what_is_on_a_card_changes_there<T: AtTool>() {
        let site = Site::<T>::at("back-people").await;
        site.looks(true).await;
        site.writes_back().await;
        let item = site.item(41).await;
        let card = site.there(|there, board| there.numbered(board, 41));
        let people = site.asks(Question::Board).await["people"].clone();
        let person = |name: &str| {
            let mut all = people.as_array().unwrap().iter();
            all.find(|one| one["name"] == name).unwrap()["id"].clone()
        };
        let gives = async |name: &str| {
            site.acts(json!({"do": "assign", "id": item["id"], "to": {"person_id": person(name)}}))
                .await;
            site.looks(false).await;
        };
        let has = |tag: &str| {
            let labels = site.there(|there, board| there.boards[board]["labels"].clone());
            let mut all = labels.as_array().unwrap().iter();
            all.find(|one| one["name"] == tag).unwrap()["id"].clone()
        };
        gives("Mira Lund").await;
        gives("Sam Okafor").await;
        assert_eq!(site.card(&card)["idMembers"], json!(["aaaaaaaaaaaaaaaaaaaaaa04"]));
        site.acts(json!({"do": "tag", "id": item["id"], "add": ["mail"], "remove": ["Bug"]}))
            .await;
        site.looks(false).await;
        assert_eq!(site.card(&card)["idLabels"], json!([has("App"), has("Mail")]));
        let asked: Vec<String> = site.written().into_iter().map(|(asked, _)| asked).collect();
        let kinds = |of: &str| asked.iter().filter(|asked| asked.contains(of)).count();
        assert_eq!(
            (kinds("/idMembers"), kinds("/idLabels"), asked.len()),
            (3, 2, 5),
            "{asked:?}"
        );
        // Then somebody there gives it to another.
        site.there(|there, board| {
            let sam = "aaaaaaaaaaaaaaaaaaaaaa04";
            assert!(there.turns((board, &card), KIM, ("idMembers", THEIR_DANA), true));
            assert!(there.turns((board, &card), KIM, ("idMembers", sam), false));
        });
        site.after(1).await;
        let then = site.item(41).await;
        assert_eq!(then["assignee"], "Dana Whitfield");
        assert_eq!(then["tags"], json!(["App", "mail"]));
        let (written, stands) = (site.written().len(), site.cursor().await);
        site.after(1).await;
        assert_eq!((site.written().len(), site.cursor().await), (written, stands));
    }

    /// Its owner takes the yes back while some of it is on its way: what is being asked ends, and nothing more goes.
    async fn a_yes_that_is_taken_back_stops_what_is_on_its_way<T: AtTool>() {
        let site = Site::<T>::at("back-stops").await;
        site.looks(true).await;
        site.writes_back().await;
        let items = site.asks(Question::Board).await["items"]
            .as_array()
            .unwrap()
            .clone();
        for item in items.iter().filter(|item| item["state"] == "open").take(8) {
            site.acts(json!({"do": "comment", "id": item["id"], "text": "Look at it."}))
                .await;
        }
        let stops = site.owner(|browser, team, tool, board| {
            ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
        });
        site.looks_while(|| !site.written().is_empty(), stops).await;
        let written = site.written().len();
        assert_eq!(written, 1, "the one that was on its way");
        site.after(1).await;
        assert_eq!(site.written().len(), written);
        // With a new yes none of them goes: they are from before it.
        site.writes_back().await;
        site.after(1).await;
        assert_eq!(site.written().len(), written);
    }

    /// Trello wants a pause of the first thing that goes, and its owner takes the yes back meanwhile: it is not sent again.
    #[tokio::test]
    async fn what_trello_had_wait_does_not_go_once_the_yes_is_taken_back() {
        in_a_pause(async |seconds| {
            let site = Site::new(&format!("back-waits-{seconds}")).await;
            site.looks(true).await;
            site.writes_back().await;
            let item = site.item(41).await;
            site.acts(json!({"do": "comment", "id": item["id"], "text": "Look at it."}))
                .await;
            site.there(|there, _| there.mood.busy_writes = (1, seconds));
            // From before the pause, so that whatever is done by so much later is done in it. What came of it is not asked before that.
            let from = Instant::now();
            let stops = async {
                until(|| !site.written().is_empty()).await;
                site.owner(|browser, team, tool, board| {
                    ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
                })
                .await;
                from.elapsed() < Duration::from_secs(seconds)
            };
            let ((), is_in_time) = tokio::join!(site.looks(false), stops);
            if is_in_time {
                assert_eq!(site.written().len(), 1);
                let card = site.there(|there, board| there.numbered(board, 41));
                assert_eq!(site.own_notes(&card), [""; 0]);
            }
            is_in_time
        })
        .await;
    }

    /// The board waits while some of it is on its way. The rest goes once it goes on, though nothing more was changed here.
    #[tokio::test]
    async fn what_a_pause_held_up_goes_when_the_board_goes_on() {
        let site = Site::new("back-pause").await;
        site.looks(true).await;
        site.writes_back().await;
        let items = site.asks(Question::Board).await["items"].clone();
        for item in items.as_array().unwrap().iter().take(8) {
            site.acts(json!({"do": "comment", "id": item["id"], "text": "Look at it."}))
                .await;
        }
        let pauses = async |is: bool| {
            site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is))
                .await;
        };
        site.looks_while(|| !site.written().is_empty(), pauses(true))
            .await;
        site.after(1).await;
        assert_eq!(site.written().len(), 1, "the one that was on its way");
        pauses(false).await;
        site.looks(true).await;
        site.after(1).await;
        assert_eq!(site.written().len(), 8);
    }

    /// A session often writes and then moves, and Trello takes its time: what is written while something is on its way to the same card
    /// goes at the next look, and not only when the board is read whole.
    async fn what_is_written_while_something_is_on_its_way_goes_next<T: AtTool>() {
        let site = Site::<T>::at("back-meanwhile").await;
        site.looks(true).await;
        site.writes_back().await;
        let item = site.item(41).await;
        site.acts(json!({"do": "comment", "id": item["id"], "text": "The first."}))
            .await;
        let more = async {
            site.acts(json!({"do": "comment", "id": item["id"], "text": "The second."}))
                .await;
            site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
                .await;
            // The board is asked for again while it is busy.
            site.looks(false).await;
        };
        site.looks_while(|| !site.written().is_empty(), more).await;
        // The minute ends a hang: nothing else wakes it here.
        let woken = tokio::time::timeout(Duration::from_secs(60), site.follower.wake.notified());
        assert!(woken.await.is_ok(), "it is looked at again at once");
        site.looks(false).await;
        let card = site.there(|there, board| there.numbered(board, 41));
        assert_eq!(
            site.own_notes(&card),
            ["dana:\n\nThe first.", "dana:\n\nThe second."]
        );
        let list = site.there(|there, board| there.list_named(board, "Next up"));
        assert_eq!(site.card(&card)["idList"], json!(list));
        assert_eq!(site.written().len(), T::MOVES + 2);
    }

    /// Right after another team wrote to the board nothing goes for this one yet: the tool's clock may be behind.
    #[tokio::test]
    async fn after_another_team_wrote_there_it_waits_a_moment() {
        let site = Site::new("back-turn").await;
        let mut work = site.rig.engine.here().await.unwrap().remove(0);
        assert!(is_its_turn(&work));
        let ended = |seconds: i64| (now().plus_seconds(-900), Some(now().plus_seconds(-seconds)));
        // Judged before the five seconds are over, or judged again.
        let waits = loop {
            let from = Instant::now();
            work.for_others = vec![ended(600), ended(BETWEEN_TWO - 5)];
            let waits = !is_its_turn(&work);
            if from.elapsed() < Duration::from_secs(4) {
                break waits;
            }
        };
        assert!(waits);
        work.for_others = vec![ended(600), ended(BETWEEN_TWO)];
        assert!(is_its_turn(&work));
    }

    /// The operator gives the server a key that may only read, or it may only look at that board now. That is said of the board, and of no
    /// work item, and nothing is tried before an hour has gone. Then all of it goes.
    async fn where_it_may_only_read_the_board_says_so_and_nothing_is_lost<T: AtTool>() {
        let site = Site::<T>::at("back-bars").await;
        site.looks(true).await;
        site.writes_back().await;
        let items = [site.item(41).await, site.item(45).await];
        let ranks = |site: &Site<T>, is: &str| {
            site.there(|there, board| {
                let members = there.boards.get_mut(board).unwrap()["memberships"].as_array_mut();
                let mut members = members.unwrap().iter_mut();
                let own = members.find(|one| one["idMember"] == crate::gateway::trello::ACCOUNT);
                own.unwrap()["memberType"] = json!(is);
            });
        };
        let mut had = 0;
        for bar in ["key_only_reads", "board_only_reads"] {
            match bar {
                "key_only_reads" => site.there(|there, _| there.writes = false),
                _ => ranks(&site, "observer"),
            }
            for item in &items {
                site.acts(json!({"do": "comment", "id": item["id"], "text": bar}))
                    .await;
            }
            site.looks(false).await;
            let stands = site.stands().await;
            assert_eq!(stands["writes"]["bar"], bar);
            assert_eq!((&stands["stays"], &stands["held"]), (&Value::Null, &Value::Null));
            for _ in 0..10 {
                site.after(1).await;
            }
            assert_eq!(site.written().len(), had + 1, "it was tried once");
            assert_eq!(site.stands().await["writes"]["bar"], bar);
            site.there(|there, _| there.writes = true);
            ranks(&site, "normal");
            site.after(61).await;
            site.after(1).await;
            assert_eq!(site.stands().await["writes"]["bar"], Value::Null);
            had += 3;
            assert_eq!(site.written().len(), had);
        }
        // What was to go is taken back here meanwhile. That it may write again is found all the same.
        site.there(|there, _| there.writes = false);
        let item = site.item(41).await;
        let list = item["list"].clone();
        let lists = site.asks(Question::Board).await["lists"].clone();
        let other = { lists.as_array().unwrap().iter() }.find(|one| one["key"] != list);
        for to in [&other.unwrap()["key"], &list] {
            site.acts(json!({"do": "move", "id": item["id"], "list": to}))
                .await;
            site.looks(false).await;
        }
        let tried = site.written().len();
        assert_eq!(site.stands().await["writes"]["bar"], "key_only_reads");
        site.there(|there, _| there.writes = true);
        site.after(61).await;
        site.after(1).await;
        assert_eq!(site.stands().await["writes"]["bar"], Value::Null);
        assert_eq!(site.written().len(), tried);
    }

    /// One card that no answer comes for keeps the others from nothing, is tried less and less, and is said once it is no chance.
    async fn a_card_that_is_never_answered_for_holds_up_no_other<T: AtTool>() {
        let site = Site::<T>::at("back-fails").await;
        site.looks(true).await;
        site.writes_back().await;
        let [first, second] = [site.item(41).await, site.item(45).await];
        let [one, two] = site.there(|there, board| [41, 45].map(|number| there.numbered(board, number)));
        site.there(|there, _| there.mood.fails = Some(format!("cards/{one}/actions")));
        for item in [&first, &second] {
            site.acts(json!({"do": "comment", "id": item["id"], "text": "Look at it."}))
                .await;
        }
        site.looks(false).await;
        assert_eq!((site.own_notes(&one).len(), site.own_notes(&two).len()), (0, 1));
        assert_eq!(site.stands().await["stays"], Value::Null);
        let tried = || {
            let written = site.written();
            written.iter().filter(|(asked, _)| asked.contains(&one)).count()
        };
        for _ in 0..60 {
            site.after(1).await;
        }
        assert!((5..=8).contains(&tried()), "{}", tried());
        assert_eq!(
            site.stands().await["stays"],
            json!([{"number": 41, "why": "refused"}])
        );
        site.there(|there, _| there.mood.fails = None);
        site.after(61).await;
        site.after(1).await;
        assert_eq!(site.own_notes(&one).len(), 1);
        assert_eq!(site.stands().await["stays"], Value::Null);
    }

    /// Its owner takes the yes back, and from then on nothing goes. A new yes begins anew.
    #[tokio::test]
    async fn nothing_goes_after_the_owner_took_it_back() {
        let site = Site::new("back-off").await;
        site.looks(true).await;
        site.writes_back().await;
        site.owner(|browser, team, tool, board| {
            ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
        })
        .await;
        let item = site.item(41).await;
        site.acts(json!({"do": "comment", "id": item["id"], "text": "Only here."}))
            .await;
        site.after(1).await;
        site.writes_back().await;
        site.after(1).await;
        assert_eq!(site.written(), []);
    }

    /// Trello answers for all boards and not for this one: the next minute tries again, and then less and less.
    #[tokio::test]
    async fn a_board_that_alone_is_not_answered_is_asked_for_less_and_less() {
        let site = Site::new("alone").await;
        let before = site.at.count("cards/all");
        site.there(|there, _| there.mood.fails = Some("cards/all".to_owned()));
        for _ in 0..30 {
            site.after(1).await;
        }
        // After 1, 2, 3, 5, 9, 17 and 27 minutes.
        assert_eq!(site.at.count("cards/all") - before, 7);
        assert_eq!(site.stands().await["held"], "down");
        site.there(|there, _| there.mood.fails = None);
        site.after(10).await;
        assert_eq!(site.stands().await["held"], Value::Null);
    }

    /// However often somebody presses, Trello is asked for the boards as often as it allows.
    #[tokio::test]
    async fn whoever_presses_again_and_again_waits_for_the_next_question() {
        let site = Site::new("presses").await;
        site.looks(true).await;
        site.there(|there, board| drop(there.boards.remove(board)));
        goes_by(&site.with.trello, Duration::from_secs(11));
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: true,
            follows: None,
        };
        let work = site.rig.engine.here().await.unwrap().remove(0);
        let had = (work.workspace.as_str(), work.followed.added.as_str());
        let press = || site.with.trello.taken_back(of, &site.board, had);
        assert_eq!(press().await.unwrap_err().details["reason"], "not_there");
        let asked = site.at.count("boards=all");
        for _ in 0..20 {
            // However long the presses take here, each comes right after the question.
            just_asked(&site.with.trello);
            let soon = tokio::time::timeout(Duration::from_millis(1), press()).await;
            assert!(soon.is_err(), "it waits");
        }
        assert_eq!(site.at.count("boards=all"), asked);
    }

    /// What did not come of a card is listed as long as the card is there.
    #[tokio::test]
    async fn what_did_not_come_of_a_card_goes_with_it() {
        let site = Site::new("gone-left").await;
        let card = site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("word ".repeat(60)));
            card
        });
        site.looks(true).await;
        let is_listed = async || {
            let stands = site.stands().await;
            let left = stands["left"].as_array().unwrap();
            left.iter().any(|one| one["card"] == 41)
        };
        assert!(is_listed().await);
        site.there(|there, board| there.delete(board, &card, KIM));
        site.after(1).await;
        assert!(!is_listed().await);
    }

    /// The owner pauses it while it is looked at.
    #[tokio::test]
    async fn a_look_that_has_begun_writes_nothing_after_a_pause() {
        let site = Site::new("begun").await;
        site.looks(true).await;
        let work = site.rig.engine.here().await.unwrap().remove(0);
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("After the pause"));
        });
        let before = site.cursor().await;
        site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
            .await;
        let looked = site
            .follower
            .looks(&site.with, &work, What::Whole, (None, false))
            .await;
        assert!(matches!(looked, Err(Stopped::NotFollowed)));
        assert_eq!(site.cursor().await, before);
        // It goes on with a look at once, and was not behind while it was paused.
        site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, false))
            .await;
        assert!(site.stands().await["went_on"].is_string());
        site.after(1).await;
        assert_eq!(site.item(41).await["title"], "After the pause");
    }

    /// It was taken off and added again between two looks, and nothing on the way said so.
    #[tokio::test]
    async fn a_board_that_was_added_again_meanwhile_is_not_read() {
        let site = Site::new("again").await;
        site.looks(true).await;
        let before = site.cursor().await;
        let card = site.there(|there, board| {
            there.add_again(board, KIM);
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("Another team's"));
            card
        });
        site.follower.heard(&site.board, Some(&card));
        site.looks(false).await;
        assert_eq!(site.stands().await["cut"]["is"], "added_again");
        assert_eq!(
            (site.cursor().await, site.at.count(&format!("cards/{card}"))),
            (before, 0)
        );
    }

    /// Moved to another workspace it stops and waits for the owner when it is back; closed it goes on by itself once it is opened.
    async fn a_board_that_was_moved_away_or_closed_keeps_what_came<T: AtTool>() {
        let site = Site::<T>::at("away").await;
        site.looks(true).await;
        let cut = async || site.stands().await["cut"]["is"].clone();
        let sets = |field: &'static str, to: Value| {
            site.there(|there, board| std::mem::replace(&mut there.boards.get_mut(board).unwrap()[field], to))
        };
        let workspace = sets("idOrganization", json!("6b3444be92b17fd20739d7ff"));
        site.after(1).await;
        assert_eq!(cut().await, "moved_away");
        let work = site.rig.engine.here().await.unwrap().remove(0);
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: false,
            follows: None,
        };
        let had = (work.workspace.as_str(), work.followed.added.as_str());
        let trello = T::trello(&site.with.trello);
        let refused = trello.taken_back(of, &site.board, had).await.unwrap_err();
        assert_eq!(refused.details["reason"], "elsewhere");
        sets("idOrganization", workspace);
        site.after(1).await;
        assert_eq!(cut().await, "moved_back");
        // The account was on it all the while, so nothing is to be shown again.
        let added = trello.taken_back(of, &site.board, had).await.unwrap();
        site.owner(|browser, team, tool, board| {
            ConnectionAsk::TakeAgain(browser, team, tool, board, (added, None))
        })
        .await;
        site.after(1).await;
        assert_eq!(cut().await, Value::Null);

        sets("closed", json!(true));
        site.after(1).await;
        assert_eq!(cut().await, "closed");
        sets("closed", json!(false));
        site.after(1).await;
        assert_eq!(cut().await, Value::Null);
        assert_eq!(site.stands().await["cards"], 22);
    }

    /// While it is paused nothing is asked, and what changed meanwhile comes when it goes on.
    #[tokio::test]
    async fn a_board_that_is_paused_is_left_alone() {
        let site = Site::new("pause").await;
        site.looks(true).await;
        let pauses = async |is: bool| {
            site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is))
                .await;
        };
        pauses(true).await;
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("Another title"));
        });
        let asked = site.at.stand_in.asked().len();
        site.after(20).await;
        // Trello is told to call for it no more.
        let more = site.at.stand_in.asked().split_off(asked);
        assert!(more.iter().all(|one| one.target().contains("webhooks")));
        let stands = site.stands().await;
        assert!(
            stands["paused"]["by"].is_string() && stands["held"].is_null(),
            "{stands}"
        );
        pauses(false).await;
        site.after(1).await;
        assert_eq!(site.item(41).await["title"], "Another title");
        assert_eq!(site.stands().await["paused"], Value::Null);
    }

    impl Site {
        /// Dana has the archived cards come, so many as the page says.
        async fn brings_the_archived(&self, cards: usize) -> Result<(), Error> {
            let there = self.follower.stand(&self.rig.team_ref, None);
            let there = Arc::clone(&there[&self.board].archived);
            let (browser, of) = (Some(DANA.to_owned()), (Trello::TOOL, self.board.clone(), cards));
            let folds = &self.rig.folds;
            let brings = folds.bring_past(self.engine(), browser, &self.rig.team_ref, of, there);
            brings.await.map(drop)
        }
    }

    /// The cards that were archived before the board came stay there, and come once the owner says so, though the server stops between.
    #[tokio::test]
    async fn archived_cards_come_when_the_owner_says_so() {
        let site = Site::new("archived").await;
        // More than are read at once.
        let made = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            let made: Vec<String> = (0..CARDS_AT_ONCE)
                .map(|nth| {
                    let card = there.make(board, &list, KIM, &format!("An old card {nth}"));
                    there.card(board, &card)["closed"] = json!(true);
                    card
                })
                .collect();
            there.comment(board, &made[0], KIM, "It never came to that.");
            there.card(board, &made[1])["dueComplete"] = json!(true);
            made
        });
        site.looks(true).await;
        let its = site.stands().await["archived"].clone();
        let all = usize::try_from(its["there"].as_u64().unwrap()).unwrap();
        assert!(all > made.len(), "{its}");
        assert_eq!(its, json!({"here": 0, "there": all, "can_come": all}));
        let left = site.stands().await["left"].clone();
        assert!(!left.to_string().contains("archived_cards"), "{left}");
        let cards = site.stands().await["cards"].as_u64().unwrap();

        let refused = site.brings_the_archived(all - 1).await.unwrap_err();
        assert_eq!(refused.details["reason"], "other_number");
        assert_eq!(site.rig.engine.at_work().await.unwrap().len(), 0);

        site.brings_the_archived(all).await.unwrap();
        let held = site.rig.works(&site.board, &Archive::of(&site, 1)).await;
        assert_eq!(held, Some(Held::Fault));
        let its = site.stands().await["archived"].clone();
        assert_eq!(its["comes"], json!({"cards": CARDS_AT_ONCE, "of": all}));
        let by_now = cards + CARDS_AT_ONCE as u64;
        assert_eq!(
            site.stands().await["cards"],
            by_now,
            "all that is here at that moment"
        );
        // Pressed again while they come, it is one bringing, and nothing of a board that is paused comes.
        site.brings_the_archived(3).await.unwrap();
        site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
            .await;
        assert_eq!(site.rig.engine.at_work().await.unwrap().len(), 0);
        site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, false))
            .await;
        assert_eq!(site.rig.works(&site.board, &Archive::of(&site, 9)).await, None);

        let stands = site.stands().await;
        let its = &stands["archived"];
        assert_eq!(
            (&its["here"], &its["there"], &its["can_come"], &its["comes"]),
            (&json!(all), &json!(0), &json!(0), &Value::Null)
        );
        assert_eq!(its["came"]["items"], json!(all), "{its}");
        assert_eq!(stands["cards"].as_u64().unwrap(), cards + all as u64);
        assert_eq!(site.followed().await["came"], Value::Null, "none of it is news");
        let number = site.there(|there, board| there.card(board, &made[0])["idShort"].as_i64().unwrap());
        let item = site.item(number).await;
        assert_eq!(said(&item), ["It never came to that."]);
        assert_eq!(item["elsewhere"]["stands"], "archived");
        assert_eq!(item["state"], "ended");
        let marked = site.there(|there, board| there.card(board, &made[1])["idShort"].as_i64().unwrap());
        assert_eq!(
            site.item(marked).await["state"],
            "done",
            "it was marked complete there"
        );
        // The follower finds nothing to do with them, and one that is opened there goes on here.
        let before = site.cursor().await;
        site.after(61).await;
        assert_eq!(site.cursor().await, before);
        site.there(|there, board| there.set(board, &made[0], KIM, "closed", json!(false)));
        site.after(1).await;
        assert_eq!(site.item(number).await["elsewhere"]["stands"], "open");
    }

    /// One that cannot be read stays there and holds up none of the others; nothing comes of a board that was closed meanwhile; and
    /// whoever pressed for those that were on their way, when they are here by now, has no others come.
    #[tokio::test]
    async fn an_archived_card_that_cannot_be_read_holds_up_no_other() {
        let site = Site::new("archived-large").await;
        let large = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            let made = ["One", "Large", "Three"].map(|name| {
                let card = there.make(board, &list, KIM, name);
                there.card(board, &card)["closed"] = json!(true);
                card
            });
            made[1].clone()
        });
        site.looks(true).await;
        let can_come = site.stands().await["archived"]["can_come"].as_u64().unwrap();
        let all = usize::try_from(can_come).unwrap();
        site.brings_the_archived(all).await.unwrap();
        site.there(|there, board| there.boards.get_mut(board).unwrap()["closed"] = json!(true));
        let held = site.rig.works(&site.board, &Archive::of(&site, 99)).await;
        assert_eq!(held, Some(Held::Closed));
        assert_eq!(site.stands().await["archived"]["here"], 0);
        site.there(|there, board| there.boards.get_mut(board).unwrap()["closed"] = json!(false));
        let mut reads = Archive::of(&site, 99);
        reads.2 = Some(large);
        assert_eq!(site.rig.works(&site.board, &reads).await, None);
        let its = site.stands().await["archived"].clone();
        assert_eq!(
            (&its["here"], &its["there"], &its["came"]["items"]),
            (&json!(all - 1), &json!(1), &json!(all - 1))
        );
        assert_eq!(
            (&its["came"]["of"], &its["came"]["unread"]),
            (&json!(all), &json!(1))
        );
        let late = |browser, team, tool, board| ConnectionAsk::Past(browser, team, tool, board, (all - 1, 0));
        let ask = late(
            Some(DANA.to_owned()),
            site.rig.team_ref.clone(),
            "trello",
            site.board.clone(),
        );
        let refused = site.engine().connection(ask).await.unwrap_err();
        assert_eq!(refused.details["reason"], "other_number");
        assert_eq!(site.rig.engine.at_work().await.unwrap().len(), 0);
    }

    /// What was changed here and not there is said, until it is the same again.
    #[tokio::test]
    async fn what_was_changed_here_alone_is_listed() {
        let site = Site::new("apart").await;
        site.looks(true).await;
        assert_eq!(site.stands().await["apart"], Value::Null);
        let card = site.there(|there, board| there.numbered(board, 41));
        let id = site.item(41).await["id"].clone();
        let act = json!({"do": "move", "id": id, "list": "done"});
        let of = (site.rig.team_ref.as_str(), "6f1d2c3b-4a59-4687-9786-a5b4c3d2e1f0");
        let act = (serde_json::from_value(act).unwrap(), None);
        let done = site.rig.folds.act(site.engine(), Some(DANA.to_owned()), of, act);
        done.await.unwrap();
        let apart = site.stands().await["apart"].clone();
        assert_eq!(
            (
                &apart[0]["number"],
                &apart[0]["there"],
                &apart[0]["here"],
                &apart[0]["what"]
            ),
            (
                &json!(41),
                &json!("In progress"),
                &json!("Done"),
                &json!(["list"])
            )
        );
        // A change of something else there leaves it where it is here.
        site.there(|there, board| there.set(board, &card, KIM, "name", json!("Another title")));
        site.after(1).await;
        let item = site.item(41).await;
        assert_eq!(
            (&item["title"], &item["list"]),
            (&json!("Another title"), &json!("done"))
        );
        // It is moved there, and that is the newer word.
        site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            there.set(board, &card, KIM, "idList", json!(list));
        });
        site.after(1).await;
        assert_eq!(site.item(41).await["list"], "todo");
        assert_eq!(site.stands().await["apart"], Value::Null);
    }

    /// What did not come is said until it is mended there: a look at some cards says it of those anew, and of nothing else.
    #[tokio::test]
    async fn what_did_not_come_stands_until_it_is_mended() {
        let site = Site::new("left").await;
        let long = "word ".repeat(60);
        let card = site.there(|there, board| there.numbered(board, 41));
        // Its number is another here than there, as where the team had one with that number.
        site.there(|there, board| {
            there.set(board, &card, KIM, "name", json!(long));
            there.card(board, &card)["idShort"] = json!(941);
        });
        site.looks(true).await;
        let whys = |stands: Value| -> Vec<(Value, Value)> {
            let left = stands["left"].as_array().cloned().unwrap_or_default();
            left.iter()
                .map(|one| (one["why"].clone(), one["card"].clone()))
                .collect()
        };
        let whole = whys(site.stands().await);
        let its = (json!("long_title"), json!(41));
        assert!(whole.contains(&its), "{whole:?}");
        assert!(whole.iter().any(|(_, card)| card.is_null()), "{whole:?}");
        // Another card changes, of which nothing is left behind.
        let other = site.there(|there, board| there.numbered(board, 38));
        site.there(|there, board| there.set(board, &other, KIM, "name", json!("Another title")));
        site.after(1).await;
        assert_eq!(whys(site.stands().await), whole);
        site.there(|there, board| there.set(board, &card, KIM, "name", json!("Short")));
        site.after(1).await;
        let rest: Vec<_> = whole.into_iter().filter(|one| *one != its).collect();
        assert_eq!(whys(site.stands().await), rest);
    }

    /// Trello is told once for which boards to call, and what it calls with is taken only with its own signature.
    #[tokio::test]
    async fn trello_calls_for_the_boards_that_are_followed_and_nobody_else_can() {
        let site = Site::new("signed").await;
        site.looks(true).await;
        let calls = || site.at.with(|there| there.calls.clone());
        let [one] = &calls()[..] else {
            panic!("{:?}", calls())
        };
        assert_eq!(
            (one["idModel"].as_str(), one["callbackURL"].as_str()),
            (
                Some(site.board.as_str()),
                Some("https://board.example.com/app/heard/trello")
            )
        );
        site.after(1).await;
        assert_eq!(
            site.at.count("webhooks"),
            2,
            "it is told once an hour at the most"
        );
        // Trello forgot it, and another address of the same account is none of this server's.
        site.at.with(|there| {
            there.calls = vec![
                json!({"id": "6b3444be92b17fd20739d7fe", "idModel": site.board, "active": true,
                "callbackURL": "https://other.example.com/app/heard/trello"}),
            ];
        });
        site.after(61).await;
        assert_eq!(calls().len(), 2);

        let trello = &site.with.trello;
        let body = json!({"model": {"id": site.board}, "action": {"type": "updateCard", "data": {
            "card": {"id": "6b3451372c237030505668ce"}, "board": {"id": site.board}}}})
        .to_string();
        let signed = |secret: &str, address: &str| {
            let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.as_bytes());
            let all = format!("{body}{address}");
            base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                ring::hmac::sign(&key, all.as_bytes()),
            )
        };
        let at = "https://board.example.com/app/heard/trello";
        let heard = trello.heard(body.as_bytes(), &signed(SECRET, at)).unwrap();
        assert_eq!(
            (heard.board, heard.card.as_deref()),
            (site.board.clone(), Some("6b3451372c237030505668ce"))
        );
        for forged in [
            signed("another", at),
            signed(SECRET, "https://other.example.com/"),
            String::new(),
        ] {
            assert_eq!(trello.heard(body.as_bytes(), &forged), None);
        }
        let other = body.replace("updateCard", "deleteCard");
        assert_eq!(trello.heard(other.as_bytes(), &signed(SECRET, at)), None);

        site.owner(ConnectionAsk::LetGo).await;
        site.after(1).await;
        assert_eq!(calls().len(), 1);
    }

    /// One question of a look fails after some was written, and the card is put back there before the next.
    #[tokio::test]
    async fn put_back_after_a_look_that_broke_off() {
        let site = Site::new("f1").await;
        site.looks(true).await;
        let (card, gone, from) = site.there(|there, board| {
            let (card, gone) = (there.numbered(board, 41), there.numbered(board, 44));
            let from = there.card(board, &card)["idList"].clone();
            let list = there.list_named(board, "Next up");
            there.set(board, &card, KIM, "idList", json!(list));
            there.set(board, &gone, KIM, "closed", json!(true));
            (card, gone, from)
        });
        let before = "doing";
        site.there(|there, _| there.mood.fails = Some(format!("cards/{gone}")));
        site.after(1).await;
        assert_eq!(site.item(41).await["list"], "todo");
        site.there(|there, board| {
            there.mood.fails = None;
            there.set(board, &card, KIM, "idList", from.clone());
        });
        for _ in 0..3 {
            site.after(1).await;
        }
        site.after(61).await;
        let item = site.item(41).await;
        assert_eq!(site.stands().await["held"], Value::Null);
        assert_eq!(
            (&item["list"], &item["elsewhere"]["list"]),
            (&json!(before), &json!("In progress")),
            "{item}"
        );
    }

    /// On a server with several teams, taken off and added again between two questions, and pressed within 11 s.
    #[tokio::test]
    async fn added_again_for_another_team_is_shown_anew() {
        let site = Site::new("f2").await;
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: false,
            follows: None,
        };
        let trello = &site.with.trello;
        trello.look_for(of, true, "").await.unwrap();
        let word = trello.said(of)["word"].as_str().unwrap().to_owned();
        site.there(|there, board| there.list(board, &word, KIM));
        goes_by(trello, Duration::from_secs(11));
        trello.look_for(of, true, "").await.unwrap();
        assert_eq!(trello.said(of)["boards"].as_array().unwrap().len(), 1);
        site.after(1).await;
        assert_eq!(site.stands().await["cut"], Value::Null);
        // Somebody takes it off and adds it again: it can be for another team.
        site.there(|there, board| {
            there.add_again(board, KIM);
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("Another team's"));
        });
        site.after(2).await;
        assert_eq!(site.stands().await["cut"]["is"], "added_again");
        let work = site.rig.engine.here().await.unwrap().remove(0);
        let had = (work.workspace.as_str(), work.followed.added.as_str());
        let pressed = trello.taken_back(of, &site.board, had).await;
        assert_eq!(pressed.unwrap_err().details["reason"], "not_shown");
    }

    /// The same, pressed later than 11 s after the last question.
    #[tokio::test]
    async fn added_again_for_another_team_is_shown_anew_also_later() {
        let site = Site::new("f2b").await;
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: false,
            follows: None,
        };
        let trello = &site.with.trello;
        trello.look_for(of, true, "").await.unwrap();
        let word = trello.said(of)["word"].as_str().unwrap().to_owned();
        site.there(|there, board| there.list(board, &word, KIM));
        goes_by(trello, Duration::from_secs(11));
        trello.look_for(of, true, "").await.unwrap();
        site.after(1).await;
        site.there(|there, board| {
            there.add_again(board, KIM);
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("Another team's"));
        });
        site.after(2).await;
        assert_eq!(site.stands().await["cut"]["is"], "added_again");
        let work = site.rig.engine.here().await.unwrap().remove(0);
        let had = (work.workspace.as_str(), work.followed.added.as_str());
        goes_by(trello, Duration::from_secs(11));
        let pressed = trello.taken_back(of, &site.board, had).await;
        assert_eq!(pressed.unwrap_err().details["reason"], "not_shown");
    }

    /// The minute's question is on its way when the owner presses.
    #[tokio::test]
    async fn pressed_while_the_minutes_question_is_on_its_way() {
        let site = Site::new("f4").await;
        site.looks(true).await;
        let whole = site.there(There::take_off);
        site.after(1).await;
        site.at
            .with(|there| there.boards.insert(site.board.clone(), whole));
        site.there(|there, board| there.add_again(board, KIM));
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: true,
            follows: None,
        };
        let work = site.rig.engine.here().await.unwrap().remove(0);
        let had = (work.workspace.as_str(), work.followed.added.as_str());
        goes_by(&site.with.trello, Duration::from_secs(60));
        let question = "boards=all";
        let holds = |is: bool| site.there(|there, _| there.mood.holds = is.then(|| question.to_owned()));
        holds(true);
        let asked = site.at.count(question);
        let trello = Arc::clone(&site.with.trello);
        let minute = tokio::spawn(async move { trello.pulses().await.is_ok() });
        until(|| site.at.count(question) > asked).await;
        // The press waits before the answer goes: what is named first here runs first.
        let press = site.with.trello.taken_back(of, &site.board, had);
        let (pressed, ()) = tokio::join!(press, async { holds(false) });
        assert!(minute.await.unwrap());
        assert!(pressed.is_ok(), "{:?}", pressed.unwrap_err().details);
    }

    /// More than ninety cards went to a board that is followed and paused.
    #[tokio::test]
    async fn many_cards_that_went_to_a_paused_board() {
        let site = Site::new("f3").await;
        site.looks(true).await;
        let (other, list) = site.at.with(|there| {
            let other = there.add("ferry-app", "Other", KIM);
            let of = there.boards.get_mut(&other).unwrap();
            of["cards"] = json!([]);
            there
                .history
                .get_mut(&other)
                .unwrap()
                .retain(|one| one["type"] == "addMemberToBoard");
            for list in there.boards.get_mut(&other).unwrap()["lists"]
                .as_array_mut()
                .unwrap()
            {
                let id = list["id"].as_str().unwrap().to_owned();
                list["id"] = json!(format!("ffff{}", &id[4..]));
            }
            let list = there.list_named(&other, "Next up");
            (other, list)
        });
        goes_by(&site.with.trello, Duration::from_secs(60));
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: true,
            follows: None,
        };
        site.with.trello.look_for(of, false, "").await.unwrap();
        let looked = site
            .with
            .trello
            .look(of, std::slice::from_ref(&other), Duration::from_secs(60))
            .await
            .unwrap();
        let Looked::Read(together) = looked else {
            panic!("it is still being read")
        };
        let reading = together.only();
        site.rig.brings_it(reading).await;
        assert_eq!(site.rig.works(&other, &Nothing).await, None);
        let pause = ConnectionAsk::Pause(
            Some(DANA.to_owned()),
            site.rig.team_ref.clone(),
            "trello",
            other.clone(),
            true,
        );
        site.engine().connection(pause).await.unwrap();
        let made: Vec<String> = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            (0..95)
                .map(|nth| there.make(board, &list, KIM, &format!("Made {nth}")))
                .collect()
        });
        site.after(1).await;
        site.after(1).await;
        site.there(|there, board| {
            for card in &made {
                there.moves_to(board, card, (&other, &list), KIM);
            }
        });
        site.after(1).await;
        // The history of ten minutes ago is not read again.
        site.there(|there, board| {
            there
                .history
                .get_mut(board)
                .unwrap()
                .retain(|one| one["type"] != "moveCardFromBoard");
        });
        let mut asked = Vec::new();
        let mut reads = Vec::new();
        for nth in 0..15 {
            if nth == 0 {
                site.there(|there, board| {
                    let card = there.numbered(board, 41);
                    there.set(board, &card, KIM, "name", json!("One more change"));
                });
            }
            let had = site.at.stand_in.asked().len();
            site.after(1).await;
            asked.push(site.at.stand_in.asked().len() - had);
            let its = site.follower.stand(&site.rig.team_ref, None)[&site.board].clone();
            reads.push(its.read.map(seconds_since));
        }
        assert!(asked[14] < 5, "{asked:?} {reads:?}");
    }

    /// Another board of the team, empty, that is followed too. The answer is its id and that of a list there.
    async fn and_another(site: &Site) -> (String, String) {
        let (other, list) = site.at.with(|there| {
            let other = there.add("ferry-app", "Other", KIM);
            there.boards.get_mut(&other).unwrap()["cards"] = json!([]);
            let history = there.history.get_mut(&other).unwrap();
            history.retain(|one| one["type"] == "addMemberToBoard");
            for list in there.boards.get_mut(&other).unwrap()["lists"]
                .as_array_mut()
                .unwrap()
            {
                let id = list["id"].as_str().unwrap().to_owned();
                list["id"] = json!(format!("ffff{}", &id[4..]));
            }
            let list = there.list_named(&other, "Next up");
            (other, list)
        });
        goes_by(&site.with.trello, Duration::from_secs(60));
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: true,
            follows: None,
        };
        site.with.trello.look_for(of, false, "").await.unwrap();
        let looked = site
            .with
            .trello
            .look(of, std::slice::from_ref(&other), Duration::from_secs(60))
            .await
            .unwrap();
        let Looked::Read(together) = looked else {
            panic!("it is still being read")
        };
        let reading = together.only();
        site.rig.brings_it(reading).await;
        assert_eq!(site.rig.works(&other, &Nothing).await, None);
        site.after(1).await;
        site.after(1).await;
        (other, list)
    }

    fn tells_of(item: &Value) -> String {
        format!(
            "{} {} {} changes {}",
            item["state"],
            item["elsewhere"]["board"],
            item["elsewhere"]["stands"],
            item["history"].as_array().map_or(0, Vec::len)
        )
    }

    /// "41" cannot be a card of both, so those of a board that comes beside another get new numbers. The page says which board has any.
    #[tokio::test]
    async fn the_cards_of_a_second_board_get_new_numbers() {
        let site = Site::new("second").await;
        site.looks(true).await;
        let (other, list) = and_another(&site).await;
        site.at
            .with(|there| there.make(&other, &list, KIM, "Count the oars"));
        for _ in 0..2 {
            site.after(1).await;
        }
        let is = site.followed().await;
        let boards = is["boards"].as_array().unwrap();
        let [first, second] =
            [&site.board, &other].map(|id| boards.iter().find(|one| one["id"] == **id).unwrap());
        assert_eq!(
            (&first["anew"], &first["renumbered"]),
            (&Value::Null, &Value::Null)
        );
        assert_eq!((&second["anew"], &second["cards"]), (&json!(true), &json!(1)));
        assert_eq!(is["numbers_from"], json!([10_001]));
        let item = site.item(10_001).await;
        assert_eq!(
            (&item["title"], &item["elsewhere"]["board"]),
            (&json!("Count the oars"), &json!("Other"))
        );
    }

    /// To another board that is followed, back, and archived, between two looks.
    #[tokio::test]
    async fn to_another_board_and_back_and_archived() {
        let site = Site::new("v6").await;
        site.looks(true).await;
        let (other, list) = and_another(&site).await;
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            let was = there.card(board, &card)["idList"].as_str().unwrap().to_owned();
            there.moves_to(board, &card, (&other, &list), KIM);
            there.moves_to(&other, &card, (board, &was), KIM);
            there.set(board, &card, KIM, "closed", json!(true));
        });
        for _ in 0..4 {
            site.after(1).await;
        }
        let soon = site.item(41).await;
        for board in [site.board.clone(), other.clone()] {
            site.at.with(|there| {
                there
                    .history
                    .get_mut(&board)
                    .unwrap()
                    .retain(|one| !one["type"].as_str().unwrap().starts_with("moveCard"))
            });
        }
        for _ in 1..4 {
            site.after(61).await;
        }
        assert_ne!(soon["state"], "open", "{}", tells_of(&soon));
    }

    /// To another board that is followed, and archived there, between two looks.
    #[tokio::test]
    async fn to_another_board_and_archived_there() {
        let site = Site::new("v7").await;
        site.looks(true).await;
        let (other, list) = and_another(&site).await;
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.moves_to(board, &card, (&other, &list), KIM);
            there.set(&other, &card, KIM, "closed", json!(true));
        });
        for _ in 0..4 {
            site.after(1).await;
        }
        let soon = site.item(41).await;
        for _ in 1..4 {
            site.after(61).await;
        }
        assert_ne!(soon["state"], "open", "{}", tells_of(&soon));
    }

    /// A look writes a title and breaks off; before the next one a file is put on the card.
    #[tokio::test]
    async fn a_file_after_a_look_that_broke_off() {
        let site = Site::new("v9").await;
        site.looks(true).await;
        let (card, gone) = site.there(|there, board| {
            let (card, gone) = (there.numbered(board, 41), there.numbered(board, 44));
            there.set(board, &card, KIM, "name", json!("Another title"));
            there.set(board, &gone, KIM, "closed", json!(true));
            there.mood.fails = Some(format!("cards/{gone}"));
            (card, gone)
        });
        site.after(1).await;
        assert_eq!(site.item(41).await["title"], "Another title", "{gone}");
        site.there(|there, board| {
            there.mood.fails = None;
            let mut badges = there.card(board, &card)["badges"].clone();
            badges["attachments"] = json!(7);
            there.set(board, &card, KIM, "badges", badges);
        });
        for _ in 0..3 {
            site.after(1).await;
        }
        site.after(61).await;
        assert_eq!(site.stands().await["held"], Value::Null);
        assert_eq!(site.item(41).await["elsewhere"]["files"], 7);
    }

    /// The mark is read with whatever ends the card: with the card itself by the minute's question and by a call, and with its list.
    #[tokio::test]
    async fn a_card_that_is_marked_complete_and_archived_in_one_step_is_done() {
        let site = Site::new("marked").await;
        site.looks(true).await;
        let ends = |number: i64, is_marked: bool| {
            site.there(|there, board| {
                let card = there.numbered(board, number);
                there.set(board, &card, KIM, "dueComplete", json!(is_marked));
                there.set(board, &card, KIM, "closed", json!(true));
                card
            })
        };
        let state = async |number: i64| site.item(number).await["state"].clone();
        ends(41, true);
        ends(45, false);
        site.after(1).await;
        assert_eq!([state(41).await, state(45).await], ["done", "ended"]);
        let called = ends(44, true);
        site.follower.heard(&site.board, Some(&called));
        site.looks(false).await;
        assert_eq!(state(44).await, "done");

        let (marked, other) = site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            let made = ["Paint the bench", "Oil the hinge"].map(|name| there.make(board, &list, KIM, name));
            let [marked, other] = made.map(|card| there.card(board, &card)["idShort"].as_i64().unwrap());
            (marked, other)
        });
        site.after(1).await;
        assert_eq!([state(marked).await, state(other).await], ["open", "open"]);
        site.there(|there, board| {
            let card = there.numbered(board, marked);
            there.set(board, &card, KIM, "dueComplete", json!(true));
            let list = there.list_named(board, "Next up");
            let lists = there.boards.get_mut(board).unwrap()["lists"].as_array_mut();
            let one = lists.unwrap().iter_mut().find(|one| one["id"] == list);
            one.unwrap()["closed"] = json!(true);
        });
        site.after(61).await;
        assert_eq!([state(marked).await, state(other).await], ["done", "ended"]);
    }

    /// A list is archived and opened again between two of the minute's questions, which moves no time: only the look that a call
    /// started saw it. Both calls of a look can be one, of a card and of the list, and the call for the opening can be lost.
    #[tokio::test]
    async fn a_list_that_is_archived_and_soon_open_again_has_its_cards_back() {
        for (nth, is_card_too) in [false, true].into_iter().enumerate() {
            let site = Site::new(&format!("lists{nth}")).await;
            site.looks(true).await;
            let closed = |is: bool| {
                site.there(|there, board| {
                    let card = there.numbered(board, 41);
                    let list = there.card(board, &card)["idList"].clone();
                    let lists = there.boards.get_mut(board).unwrap()["lists"].as_array_mut();
                    let one = lists.unwrap().iter_mut().find(|one| one["id"] == list);
                    one.unwrap()["closed"] = json!(is);
                });
            };
            closed(true);
            if is_card_too {
                let other = site.there(|there, board| there.numbered(board, 45));
                site.follower.heard(&site.board, Some(&other));
            }
            site.follower.heard(&site.board, None);
            site.looks(false).await;
            assert_ne!(site.item(41).await["state"], "open", "{is_card_too}");
            closed(false);
            site.after(1).await;
            assert_eq!(site.item(41).await["state"], "open", "{is_card_too}");
            // And then nothing more is asked than whether something changed.
            let asked = site.at.stand_in.asked().len();
            site.after(1).await;
            assert_eq!(site.at.stand_in.asked().len(), asked + 1);
        }
    }

    /// Calls within a second have it ask again and again while the network is away for a moment. The next call is heard all the same.
    #[tokio::test]
    async fn two_questions_at_once_that_are_not_answered_are_one_silence() {
        let site = Site::new("blip").await;
        site.looks(true).await;
        let card = site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "name", json!("Another title"));
            there.mood.fails = Some(format!("cards/{card}"));
            card
        });
        for _ in 0..3 {
            // However long it takes here, no more than a moment goes by between them.
            for its in held(&site.follower.its).values_mut() {
                its.silent = its.silent.map(|_| Instant::now());
            }
            site.follower.heard(&site.board, Some(&card));
            site.looks(false).await;
        }
        assert_eq!(site.stands().await["held"], "down");
        site.there(|there, _| there.mood.fails = None);
        site.follower.heard(&site.board, Some(&card));
        site.looks(false).await;
        assert_eq!(site.item(41).await["title"], "Another title");
    }

    /// Somebody writes why, and archives the card or its whole list right after: with a call for either and without any, and also where
    /// the whole board is looked at next, which says little of an archived card.
    async fn the_last_word_on_a_card_comes_before_it_ends<T: AtTool>() {
        for by in ["a call", "the minute", "the hour", "a start", "many at once"] {
            let mut site = Site::<T>::at(&by.replace(' ', "-")).await;
            site.looks(true).await;
            let had = [site.item(41).await, site.item(45).await];
            let [one, other] = site.there(|there, board| {
                let [one, other] = [41, 45].map(|number| there.numbered(board, number));
                there.comment(board, &one, KIM, "Closed: the harbour agreed on Tuesday.");
                there.set(board, &one, KIM, "name", json!("Agreed"));
                there.set(board, &one, KIM, "closed", json!(true));
                there.comment(board, &other, KIM, "Not this year.");
                let list = there.card(board, &other)["idList"].clone();
                let lists = there.boards.get_mut(board).unwrap()["lists"].as_array_mut();
                let its = lists.unwrap().iter_mut().find(|its| its["id"] == list);
                its.unwrap()["closed"] = json!(true);
                if by == "many at once" {
                    let of = there.card(board, &one)["idList"].as_str().unwrap().to_owned();
                    for nth in 0..=30 {
                        there.make(board, &of, KIM, &format!("New {nth}"));
                    }
                }
                [one, other]
            });
            match by {
                "a call" => {
                    site.follower.heard(&site.board, Some(&one));
                    site.follower.heard(&site.board, Some(&other));
                    site.looks(false).await;
                }
                "the hour" => site.after(61).await,
                "a start" => {
                    site.starts_again();
                    site.looks(true).await;
                }
                _ => site.after(1).await,
            }
            let now = [site.item(41).await, site.item(45).await];
            let last = |item: &Value| item["comments"].as_array().unwrap().last().unwrap()["text"].clone();
            assert_eq!(last(&now[0]), "Closed: the harbour agreed on Tuesday.", "{by}");
            assert_eq!(last(&now[1]), "Not this year.", "{by}");
            assert_eq!(now[0]["title"], "Agreed", "{by}");
            for (had, now) in had.iter().zip(&now) {
                assert_ne!(now["state"], "open", "{by}");
                for same in ["description", "tags", "number", "assignee_id", "list"] {
                    assert_eq!(had[same], now[same], "{by}: {same}");
                }
                for same in ["link", "number", "added", "tags", "people", "files"] {
                    assert_eq!(had["elsewhere"][same], now["elsewhere"][same], "{by}: {same}");
                }
            }
            assert_eq!(had[1]["title"], now[1]["title"], "{by}");
            let after = site.cursor().await;
            site.after(1).await;
            site.after(61).await;
            assert_eq!(site.cursor().await, after, "{by}");
        }
    }

    /// The team lets go of the board, much happens there, and its owner brings it again: all of it comes with the next look, and nobody
    /// is said to have moved anything here.
    #[tokio::test]
    async fn what_happened_while_the_board_was_let_go_of_comes_once_it_is_brought_again() {
        let mut site = Site::new("let-go-between").await;
        site.looks(true).await;
        let had = site.item(41).await;
        assert_eq!(had["list"], "doing");
        site.owner(ConnectionAsk::LetGo).await;
        assert_eq!(site.rig.works(&site.board, &Nothing).await, None);
        site.after(1).await;
        site.there(|there, board| {
            let [one, other] = [41, 44].map(|number| there.numbered(board, number));
            let list = there.list_named(board, "Next up");
            there.set(board, &one, KIM, "idList", json!(list));
            there.set(board, &one, KIM, "idLabels", json!([]));
            there.set(board, &one, KIM, "idMembers", json!([THEIR_DANA]));
            there.set(board, &one, KIM, "name", json!("Agreed"));
            there.set(board, &other, KIM, "closed", json!(true));
        });
        let of = Asking {
            team_ref: &site.rig.team_ref,
            team_name: "ops",
            is_alone: true,
            follows: None,
        };
        goes_by(&site.with.trello, Duration::from_secs(60));
        site.with.trello.look_for(of, false, "").await.unwrap();
        let look = site
            .with
            .trello
            .look(of, std::slice::from_ref(&site.board), Duration::from_secs(60));
        let Looked::Read(together) = look.await.unwrap() else {
            panic!("it is still being read")
        };
        let reading = together.only();
        site.rig.brings_it(reading).await;
        assert_eq!(site.rig.works(&site.board, &Nothing).await, None);
        site.starts_again();
        site.looks(true).await;
        let (one, other) = (site.item(41).await, site.item(44).await);
        assert_eq!((&one["title"], &one["list"]), (&json!("Agreed"), &json!("todo")));
        assert_ne!(one["assignee_id"], had["assignee_id"]);
        assert!(
            one["tags"].as_array().is_none_or(Vec::is_empty),
            "{}",
            one["tags"]
        );
        assert_ne!(other["state"], "open");
        assert_eq!(site.stands().await.get("apart"), None);
        let after = site.cursor().await;
        site.after(61).await;
        assert_eq!(site.cursor().await, after);
    }

    /// Somebody makes a list and moves a card there while the board is read: the card is not taken for one that ended.
    #[tokio::test]
    async fn a_list_that_is_made_while_the_board_is_read_ends_no_card() {
        for is_whole in [false, true] {
            let site = Site::new("late-list").await;
            site.looks(true).await;
            let had = site.item(41).await["history"].as_array().unwrap().len();
            site.there(|there, board| {
                let card = there.numbered(board, 41);
                let lists = there.boards.get_mut(board).unwrap()["lists"]
                    .as_array_mut()
                    .unwrap();
                let mut late = lists[0].clone();
                (late["id"], late["name"]) = (json!("6b0000000000000000000abc"), json!("Parked"));
                lists.push(late);
                there.set(board, &card, KIM, "idList", json!("6b0000000000000000000abc"));
                there.mood.makes_late = Some("6b0000000000000000000abc".to_owned());
            });
            site.after(if is_whole { 61 } else { 1 }).await;
            assert_eq!(site.item(41).await["history"].as_array().unwrap().len(), had);
            site.there(|there, _| there.mood.makes_late = None);
            site.after(1).await;
            let item = site.item(41).await;
            assert_eq!(
                (&item["list_name"], &item["state"]),
                (&json!("Parked"), &json!("open"))
            );
            assert_eq!(item["history"].as_array().unwrap().len(), had + 1);
        }
    }

    /// The owner says who somebody there is after all: what the cards gave them goes along, what somebody here gave stays, and none of it
    /// is news. It can be said again.
    #[tokio::test]
    async fn a_wrong_match_is_put_right_after_the_board_came() {
        let site = Site::new("put-right").await;
        site.there(|there, board| {
            for number in [41, 12, 38] {
                let card = there.numbered(board, number);
                there.set(board, &card, KIM, "idMembers", json!([KIM]));
            }
            let card = there.numbered(board, 45);
            there.set(board, &card, KIM, "idMembers", json!([THEIR_DANA, KIM]));
        });
        site.after(1).await;
        let (rights, with) = (Arc::new(Rights::default()), site.puts_right());
        rights.pass(&with).await;
        let kim = site.item(41).await["assignee_id"].clone();
        let is = async |person: &str| {
            let of = (site.rig.team_ref.clone(), KIM.to_owned(), person.to_owned());
            let ask = ConnectionAsk::IsHere(Some(DANA.to_owned()), of.0.clone(), "trello", of.1, of.2);
            let is = site.engine().connection(ask).await.unwrap()["person_id"].clone();
            rights.look(&of.0);
            rights.pass(&with).await;
            is
        };
        let goes = async || {
            let (browser, member) = (Some(DANA.to_owned()), (Trello::TOOL, KIM.to_owned()));
            let folds = &site.rig.folds;
            let goes = folds.goes_with(site.engine(), browser, &site.rig.team_ref, member);
            serde_json::from_str::<Value>(&goes.await.unwrap()).unwrap()["goes"].clone()
        };

        // One that the cards gave to Kim is given to Dana here.
        let you = site.asks(Question::Board).await["you"].clone();
        let dana = you.as_str().unwrap().to_owned();
        let mine = site.item(12).await["id"].clone();
        site.acts(json!({"do": "assign", "id": mine, "to": {"person_id": dana}}))
            .await;
        // Kim was nobody of the team, so all that was Kim's is Dana's now.
        assert_eq!(is(&dana).await, json!(dana));
        assert_eq!(site.item(41).await["assignee_id"], json!(dana));

        let before = [site.item(41).await, site.item(45).await];
        let all = goes().await.as_u64().unwrap();
        let other = is("").await;
        assert_ne!(other, json!(dana));
        assert_ne!(other, kim);
        let then = [site.item(41).await, site.item(45).await];
        assert_eq!(then[0]["assignee_id"], other, "{}", then[0]);
        assert_eq!(then[0]["updated_at"], before[0]["updated_at"]);
        let last = then[0]["history"].as_array().unwrap().last().unwrap();
        let what = last["what"].as_str().unwrap();
        assert!(
            what.starts_with("an owner of the team said that Kim")
                && what.contains(" on Trello is not in the team; assigned to "),
            "{what}"
        );
        assert_eq!(
            then[1]["assignee_id"], before[1]["assignee_id"],
            "the first on a card has it"
        );
        assert_eq!(
            site.item(12).await["assignee_id"],
            json!(dana),
            "she took it herself"
        );
        assert_eq!(goes().await.as_u64().unwrap(), all, "as many went as go again");

        // Nothing is left to do, and what Trello says next finds the board as it is.
        let after = site.cursor().await;
        rights.look(&site.rig.team_ref);
        rights.pass(&with).await;
        site.after(61).await;
        assert_eq!(site.cursor().await, after);
        // What the card gives from now on is the right one's as well.
        site.there(|there, board| {
            let card = there.numbered(board, 44);
            there.set(board, &card, KIM, "idMembers", json!([KIM]));
        });
        site.after(1).await;
        assert_eq!(site.item(44).await["assignee_id"], other);
    }
    /// A card changes there after the owner's word and before its work item was put right: the word comes first, and is no news.
    #[tokio::test]
    async fn a_card_that_changes_meanwhile_is_put_right_first() {
        let site = Site::new("put-right-first").await;
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "idMembers", json!([KIM]));
        });
        site.after(1).await;
        let (before, you) = (
            site.item(41).await,
            site.asks(Question::Board).await["you"].clone(),
        );
        let (team, dana) = (site.rig.team_ref.clone(), you.as_str().unwrap().to_owned());
        let is = async |person: String| {
            let of = (team.clone(), KIM.to_owned());
            let ask = ConnectionAsk::IsHere(Some(DANA.to_owned()), of.0, "trello", of.1, person);
            site.engine().connection(ask).await.unwrap()["person_id"].clone()
        };
        is(dana.clone()).await;
        let other = is(String::new()).await;
        assert_ne!(other, before["assignee_id"]);
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.set(board, &card, KIM, "idMembers", json!([KIM, THEIR_DANA]));
        });
        site.after(1).await;
        let then = site.item(41).await;
        assert_eq!(then["assignee_id"], other);
        assert_eq!(then["updated_at"], before["updated_at"], "{then}");
        let last = then["history"].as_array().unwrap().last().unwrap();
        let what = last["what"].as_str().unwrap();
        assert!(what.starts_with("an owner of the team said that Kim"), "{what}");
        assert_eq!(last.get("by"), None, "{last}");
        // It was one change, and the pass that comes after finds nothing.
        let after = site.cursor().await;
        Arc::new(Rights::default()).pass(&site.puts_right()).await;
        site.after(61).await;
        assert_eq!(site.cursor().await, after);
        // While the board is paused nothing of Trello's comes, and what the owner says here goes on all the same.
        let of = (team.clone(), site.board.clone());
        let pause = ConnectionAsk::Pause(Some(DANA.to_owned()), of.0, "trello", of.1, true);
        site.engine().connection(pause).await.unwrap();
        is(dana.clone()).await;
        assert_ne!(is(String::new()).await, other);
        is(dana.clone()).await;
        Arc::new(Rights::default()).pass(&site.puts_right()).await;
        assert_eq!(site.item(41).await["assignee_id"], json!(dana));
    }
}
