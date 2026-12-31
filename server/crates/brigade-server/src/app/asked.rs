//! The one card that the server asks Trello for, and those that it had an answer for (work item 762, ADR 0134).
//!
//! Trello takes no name of ours for a request, so after an answer that was lost only its own account's acts say which card came of it. That is
//! told by one thing: it is the only card that the account made and that no answer was had for. So one card is asked for at a time, over all
//! teams and boards, and none before the one before it is settled. What is asked for is written down before it is asked, with all that its
//! work item has to know of its card, and so is each card that an answer came for.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::Awaited;
use brigade_connect::made::{Making, New};
use brigade_connect::trello::made_at;
use brigade_core::people::instant;
use serde::{Deserialize, Serialize};
use tokio::sync::OwnedMutexGuard;
use tokio::time::Instant;

use super::kept::{whole, write};
use crate::note::{note, now};

/// The file. No board's has such a name.
const FILE: &str = "asked.json";

const UNREAD: &str = "what was asked for cannot be read, so nothing is written over it";

/// How long before a request the cards of answers are still remembered, in seconds: nobody asks for what was made earlier.
const REMEMBERED: i64 = 60 * 60;

/// A card that is asked for, and is there or not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Open {
    pub team_ref: String,
    pub connection: String,
    pub board: String,
    /// The name of that board.
    pub name: String,
    /// The id of its work item.
    pub item: String,
    /// The id of the account there that asked: only its own acts say what came of it.
    pub by: String,
    /// When it was asked for, by Trello's clock.
    pub there: Moment,
    /// Its board was let go of since: its work item is told nothing of the card any more.
    #[serde(default)]
    pub is_let_go: bool,
    /// What the card says of the work item. It has no card of its own yet.
    pub making: Making,
}

/// A work item of which nobody can say whether it has a card. It gets none before somebody says so who was told that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unclear {
    pub team_ref: String,
    pub item: String,
    /// The board that was asked, by its id and its name, and when, by Trello's clock: whoever has a card made says which request that is over.
    pub board: String,
    pub on: String,
    pub there: Moment,
}

/// The work item that a card was made for, until it knows that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Whose {
    pub team_ref: String,
    pub item: String,
    /// The board that it was made on: what is remembered of that has it too, where that is not lost.
    pub connection: String,
    pub board: String,
    pub on: String,
    /// Since when the server knows that, by its own clock.
    pub since: Moment,
    pub making: Making,
}

/// What came of a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    /// There is no card.
    None,
    /// This one.
    Is(Box<Making>),
    /// Nobody can say it.
    Unclear,
}

/// Who ever asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ever {
    /// When this file began, by the server's clock, where there had been one before and it was lost: anybody can have asked by then.
    pub lost: Option<Moment>,
    /// The accounts there, by their ids: a card of an earlier one is ours, too.
    pub accounts: BTreeSet<String>,
    pub teams: BTreeSet<String>,
}

/// What was asked for before this file began, of which nobody knows anything any more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Before {
    /// When this file began, by the server's clock.
    pub at: Moment,
    /// The teams that had asked by then, and until when any can have, because that was lost as well.
    pub teams: BTreeSet<String>,
    pub any_until: Option<Moment>,
    /// By the teams that can have asked, the work items that were there already at the first look after that and yet say that they were made later:
    /// the clock of the machine that made them is ahead, or the server's was set back.
    pub older: BTreeMap<String, BTreeSet<String>>,
    /// What was asked for then is there by now, or never comes. Nothing is asked for before.
    pub is_over: bool,
    /// The work items from before of which somebody said since that they get a card, by their teams.
    pub cleared: BTreeSet<(String, String)>,
}

/// What is written down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub before: Before,
    pub open: Option<Open>,
    /// The cards that an answer was had for, or that were there when another was settled, by their ids: each with its work item while that does
    /// not know it, so that this is not forgotten with the file of its board.
    pub known: BTreeMap<String, Option<Whose>>,
    pub unclear: Vec<Unclear>,
    /// The cards that were made for a work item of which somebody read later that it has none and that nobody knows why, and had another one made:
    /// they are nobody's, also when what is remembered of a board says another thing.
    pub given_up: BTreeSet<String>,
}

impl Default for Asked {
    fn default() -> Self {
        Self {
            before: Before {
                at: instant(now()),
                teams: BTreeSet::new(),
                any_until: None,
                older: BTreeMap::new(),
                is_over: false,
                cleared: BTreeSet::new(),
            },
            open: None,
            known: BTreeMap::new(),
            unclear: Vec::new(),
            given_up: BTreeSet::new(),
        }
    }
}

impl Asked {
    /// Whether a card can have been asked for of a work item before this file began, whatever became of the work item or was said of it since.
    pub fn is_from_before(&self, team_ref: &str, new: &New) -> bool {
        let before = &self.before;
        let is_older = { before.older.get(team_ref) }.is_some_and(|older| older.contains(&new.id));
        let is_unknown = || {
            before
                .any_until
                .is_some_and(|until| new.made <= until || is_older)
        };
        let has_asked = before.teams.contains(team_ref) || is_unknown();
        let is_cleared = || before.cleared.contains(&(team_ref.to_owned(), new.id.clone()));
        has_asked && (new.made <= before.at || is_older) && !is_cleared()
    }

    /// Whether a work item gets no card until somebody says so.
    pub fn is_unclear(&self, team_ref: &str, item: &str) -> Option<&Unclear> {
        let mut unclear = self.unclear.iter();
        unclear.find(|one| one.team_ref == team_ref && one.item == item)
    }

    /// Those of a team for which that is so, by their ids, each with the board that was asked.
    pub fn unclear_of(&self, team_ref: &str) -> BTreeMap<String, String> {
        let its = self.unclear.iter().filter(|one| one.team_ref == team_ref);
        its.map(|one| (one.item.clone(), one.board.clone())).collect()
    }

    /// The card that was made for a work item which does not know it yet.
    pub fn made_for(&self, team_ref: &str, item: &str) -> Option<&String> {
        let is_its = |whose: &Whose| whose.team_ref == team_ref && whose.item == item;
        let mut known = self.known.iter();
        known.find_map(|(card, whose)| whose.as_ref().is_some_and(is_its).then_some(card))
    }

    /// The work items of a team whose card is asked for now, or is known for less than so many seconds: they are to know it in a moment.
    pub fn on_their_way(&self, team_ref: &str, seconds: i64) -> BTreeSet<String> {
        let now = instant(now());
        let open = self.open.iter().filter(|open| open.team_ref == team_ref);
        let is_new =
            |whose: &&Whose| whose.team_ref == team_ref && now.seconds - whose.since.seconds < seconds;
        let made = self.known.values().flatten().filter(is_new);
        { open.map(|open| &open.item) }
            .chain(made.map(|whose| &whose.item))
            .cloned()
            .collect()
    }

    pub fn known_cards(&self) -> BTreeSet<String> {
        self.known.keys().cloned().collect()
    }

    /// What was asked for is settled. `seen` are the cards that were there then.
    pub fn is_settled(&mut self, seen: BTreeSet<String>, then: Then) {
        for card in seen {
            self.known.entry(card).or_default();
        }
        let Some(open) = self.open.take() else { return };
        match then {
            Then::None => {}
            Then::Is(making) => {
                let card = making.card.id.clone();
                let whose = Whose {
                    team_ref: open.team_ref,
                    item: open.item,
                    connection: open.connection,
                    board: open.board,
                    on: open.name,
                    since: instant(now()),
                    making: *making,
                };
                self.known.insert(card, Some(whose));
            }
            Then::Unclear => self.unclear.push(Unclear {
                team_ref: open.team_ref,
                item: open.item,
                board: open.board,
                on: open.name,
                there: open.there,
            }),
        }
    }

    /// Nobody can say of a work item whether it has a card.
    pub fn is_not_known(&mut self, unclear: Unclear) {
        if self.is_unclear(&unclear.team_ref, &unclear.item).is_none() {
            self.unclear.push(unclear);
        }
    }

    /// Somebody read at a time that a work item has no card and that nobody knows why, and has one made: what was made for it before is nobody's.
    /// `held` are the cards that its boards hold for it.
    pub fn gives_up(&mut self, team_ref: &str, item: &str, at: Moment, held: &BTreeSet<String>) {
        let is_open = { self.open.as_ref() }.is_some_and(|open| open.item == item);
        // One that is asked about, or is on its way: this was no answer to that.
        if is_open || self.is_unclear(team_ref, item).is_some() {
            return;
        }
        let is_its = |whose: &Whose| whose.team_ref == team_ref && whose.item == item;
        // Whoever pressed read nothing of a card that the server knows since then. All of it is told by the server's own clock, because Trello's is
        // another. What a board holds and this file does not know is from before the file.
        let is_before = |card: &String| match self.known.get(card) {
            Some(Some(whose)) => is_its(whose) && whose.since < at,
            _ => held.contains(card) && self.before.at < at,
        };
        let cards = { held.iter().chain(self.known.keys()) }.filter(|card| is_before(card));
        for card in cards.cloned().collect::<Vec<String>>() {
            self.known.insert(card.clone(), None);
            self.given_up.insert(card);
        }
        if self.before.at < at {
            self.before.cleared.insert((team_ref.to_owned(), item.to_owned()));
        }
    }

    /// The card that was made for a work item cannot be told to it any more: another one has it, or its board is followed no more. Nobody knows
    /// of the work item then whether it has a card.
    pub fn gives_back(&mut self, card: &str) {
        if let Some(whose) = self.known.get_mut(card).and_then(Option::take) {
            self.is_not_known(whose.unclear(card));
        }
    }

    /// These work items of a team have a card, so there is nothing left to say or to remember of them.
    pub fn have_one(&mut self, team_ref: &str, items: &BTreeSet<String>) {
        self.unclear
            .retain(|one| one.team_ref != team_ref || !items.contains(&one.item));
        for whose in self.known.values_mut() {
            if { whose.as_ref() }.is_some_and(|one| one.team_ref == team_ref && items.contains(&one.item)) {
                *whose = None;
            }
        }
    }
}

impl Whose {
    /// The same, where nobody can say that its work item has it.
    pub fn unclear(&self, card: &str) -> Unclear {
        Unclear {
            team_ref: self.team_ref.clone(),
            item: self.item.clone(),
            board: self.board.clone(),
            on: self.on.clone(),
            there: made_at(card).unwrap_or_default(),
        }
    }
}

#[derive(Default)]
struct State {
    asked: Asked,
    /// The answer to what is open was lost, or the server was started since.
    is_lost: bool,
    /// When it was lost, by this machine's steady clock.
    lost_at: Option<Instant>,
    /// When Trello was last asked in vain what came of it, and how often it answered something else in between.
    unsaid_at: Option<Instant>,
    unsaid: u32,
    /// One of the two files is there and cannot be read, so nobody knows what is in it: for this reason.
    unread: Option<String>,
    /// It is the first one, so that anything can be open.
    is_open_unread: bool,
    /// How often it could be read again while the server ran.
    mended: u32,
    /// Nothing where that cannot be read.
    ever: Option<Ever>,
}

impl State {
    /// As after a start: whatever is open, no answer comes for it any more, and whatever comes of it can still be on its way.
    /// `said`: the reason that the log has already why the file cannot be read.
    fn start(path: &Path, said: Option<&String>) -> Self {
        let (read, of_ever) = (whole::<Asked>(path), whole::<Ever>(&beside(path)));
        let named = |file: &str, error: &dyn std::fmt::Display| format!("{file}: {error}");
        let unread = { read.as_ref().err().map(|error| named(FILE, error)) }.or_else(|| {
            of_ever
                .as_ref()
                .err()
                .map(|error| named("the file beside its folder", error))
        });
        let begins = |kept: Result<(), String>| {
            if let Err(why) = kept {
                note(&why);
            }
        };
        // Both are there from now on, so that a later one is seen to be another. This one first, because the other says since when it knows.
        let ever = of_ever.ok().map(|ever| {
            ever.unwrap_or_else(|| {
                let ever = Ever {
                    lost: (!matches!(read, Ok(None))).then(|| instant(now())),
                    accounts: BTreeSet::new(),
                    teams: BTreeSet::new(),
                };
                begins(write(&beside(path), &ever));
                ever
            })
        });
        let read = read.map(|read| {
            read.unwrap_or_else(|| {
                let mut asked = Asked::default();
                // Where the other one is there and cannot be read, any team can have asked. It is written down now: that one can be taken away next.
                (asked.before.teams, asked.before.any_until) = match &ever {
                    Some(its) => (its.teams.clone(), its.lost),
                    None => (BTreeSet::new(), Some(instant(now()))),
                };
                begins(write(path, &asked));
                asked
            })
        });
        if let Some(error) = unread.as_ref().filter(|error| Some(*error) != said) {
            note(&format!(
                "the server cannot read what it wrote down of the cards that it asked Trello for, and makes none until it can: {error}"
            ));
        }
        Self {
            unread,
            is_open_unread: read.is_err(),
            ever,
            asked: read.unwrap_or_default(),
            is_lost: true,
            lost_at: Some(Instant::now()),
            ..Self::default()
        }
    }
}

/// The second file: who ever asked for a card, for when the first one is lost or cannot be read, so it is no part of that. It is written before anything
/// is asked for, and is beside the directory of the others and not in it: by it a server that lost all of them is told from one that never asked.
fn beside(path: &Path) -> PathBuf {
    path.parent().unwrap_or(path).with_extension("asked")
}

/// Has one card be asked for at a time.
pub struct Asking {
    path: PathBuf,
    state: Mutex<State>,
    turn: Arc<tokio::sync::Mutex<()>>,
}

impl Asking {
    pub fn open(directory: &Path) -> Self {
        let path = directory.join(FILE);
        let state = State::start(&path, None);
        Self {
            path,
            state: Mutex::new(state),
            turn: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whoever asks for a card, or settles what was asked for, holds this until all of it is written down.
    pub async fn turn(&self) -> OwnedMutexGuard<()> {
        Arc::clone(&self.turn).lock_owned().await
    }

    /// The same, where nobody else has it.
    pub fn free_turn(&self) -> Option<OwnedMutexGuard<()>> {
        Arc::clone(&self.turn).try_lock_owned().ok()
    }

    pub fn now(&self) -> Asked {
        self.state().asked.clone()
    }

    /// Whether everybody waits for what became of a card.
    pub fn is_lost(&self) -> bool {
        let state = self.state();
        state.is_lost && (state.asked.open.is_some() || state.unread.is_some()) || !state.asked.before.is_over
    }

    /// Whether what was asked for before the file began can still be on its way, though it had its time.
    pub fn is_before_over(&self, time: Duration) -> bool {
        !self.now().before.is_over && !self.is_unread() && !self.is_lost_since(time)
    }

    /// Whether nobody knows what was asked for, because the file cannot be read. It is tried again.
    pub fn is_unread(&self) -> bool {
        let mut state = self.state();
        if state.unread.is_some() {
            let mended = state.mended;
            *state = State::start(&self.path, state.unread.as_ref());
            state.mended = mended + u32::from(state.unread.is_none());
        }
        state.unread.is_some()
    }

    /// The cards that were made for work items of a team which do not know them yet, each with its work item, and all of its work items that
    /// something is written down of until they have a card.
    pub fn waits(&self, team_ref: &str) -> (BTreeMap<String, String>, BTreeSet<String>) {
        let state = self.state();
        let made = { state.asked.known.iter() }.filter_map(|(card, whose)| Some((card, whose.as_ref()?)));
        let made = made.filter(|(_, whose)| whose.team_ref == team_ref);
        let made: BTreeMap<String, String> = made
            .map(|(card, whose)| (card.clone(), whose.item.clone()))
            .collect();
        let unclear = state.asked.unclear.iter().filter(|one| one.team_ref == team_ref);
        let all = made.values().chain(unclear.map(|one| &one.item));
        let all = all.cloned().collect();
        (made, all)
    }

    /// How often what is written down could be read again while the server ran: whoever holds something of it looks again.
    pub fn mended(&self) -> u32 {
        self.state().mended
    }

    /// The cards that were made on a board for work items which do not know them yet, by those.
    pub fn made_on(&self, connection: &str, board: &str) -> Vec<(String, Making)> {
        let state = self.state();
        let made = state.asked.known.values().flatten();
        let made = made.filter(|whose| whose.connection == connection && whose.board == board);
        made.map(|whose| (whose.item.clone(), whose.making.clone()))
            .collect()
    }

    /// What a board says nothing of: the cards that can be what is asked for, and those that were made for work items which do not know them
    /// yet, `cards` among them.
    pub fn awaited(&self, mut cards: BTreeSet<String>) -> Awaited {
        let state = self.state();
        let open = state.asked.open.as_ref();
        let accounts = match open {
            Some(open) => Some([open.by.clone()].into()),
            None => { state.ever.as_ref() }
                .filter(|ever| ever.lost.is_none())
                .map(|ever| ever.accounts.clone()),
        };
        let made = state.asked.known.iter().filter(|(_, whose)| whose.is_some());
        cards.extend(made.map(|(card, _)| card.clone()));
        Awaited {
            // Where it is not known what is open, it can be any.
            since: state
                .is_open_unread
                .then(Moment::default)
                .or(open.map(|open| open.there)),
            known: state.asked.known_cards(),
            cards,
            accounts,
        }
    }

    /// No answer came for what is open.
    pub fn loses(&self) {
        let mut state = self.state();
        (state.is_lost, state.lost_at) = (true, Some(Instant::now()));
    }

    /// Whether an answer was lost less than so long ago: what Trello's time was thought to be then can be old, where this machine slept.
    pub fn is_lost_since(&self, time: Duration) -> bool {
        self.state().lost_at.is_some_and(|at| at.elapsed() < time)
    }

    /// The work item that everybody waits for, where it is of that board.
    pub fn is_waited_for(&self, team_ref: &str, board: &str) -> Option<String> {
        let state = self.state();
        let open = state.asked.open.as_ref().filter(|_| state.is_lost)?;
        let is_its = open.team_ref == team_ref && open.board == board && !open.is_let_go;
        is_its.then(|| open.item.clone())
    }

    /// Trello did not say what came of what is open. How often that was so though it answered something else since the time before: `answered`
    /// is when it did last.
    pub fn is_unsaid(&self, answered: Option<Instant>) -> u32 {
        let mut state = self.state();
        if { state.unsaid_at.zip(answered) }.is_some_and(|(before, answered)| answered > before) {
            state.unsaid += 1;
        }
        state.unsaid_at = Some(Instant::now());
        state.unsaid
    }

    /// Writes down what is about to be asked for. Where that cannot be written, nothing may be asked.
    ///
    /// # Errors
    /// A sentence without a word of the board.
    pub fn begins(&self, open: Open) -> Result<(), String> {
        let mut state = self.state();
        if state.unread.is_some() {
            return Err(UNREAD.to_owned());
        }
        let Some(mut ever) = state.ever.clone() else {
            return Err(UNREAD.to_owned());
        };
        let is_new = ever.accounts.insert(open.by.clone());
        if ever.teams.insert(open.team_ref.clone()) || is_new {
            write(&beside(&self.path), &ever)?;
        }
        let mut then = state.asked.clone();
        let since = open.there.seconds - REMEMBERED;
        then.known
            .retain(|card, whose| whose.is_some() || made_at(card).is_some_and(|at| at.seconds >= since));
        then.open = Some(open);
        write(&self.path, &then)?;
        *state = State {
            asked: then,
            ever: Some(ever),
            mended: state.mended,
            ..State::default()
        };
        Ok(())
    }

    /// Changes what is known, and writes it down. It is so here, too, where it cannot be written: after a stop the file has something open
    /// that is settled again. The second file is not needed for that, so a board can be let go of without it.
    ///
    /// # Errors
    /// A sentence without a word of the board.
    pub fn changes(&self, does: impl FnOnce(&mut Asked)) -> Result<(), String> {
        let mut state = self.state();
        if state.is_open_unread {
            return Err(UNREAD.to_owned());
        }
        let had = state.asked.clone();
        does(&mut state.asked);
        if state.asked == had {
            return Ok(());
        }
        write(&self.path, &state.asked)
    }

    /// The server was started long ago.
    #[cfg(test)]
    pub fn is_old(&self) {
        self.changes(|asked| asked.before.is_over = true).unwrap();
    }

    /// So many seconds pass here.
    #[cfg(test)]
    pub fn time_goes_by(&self, time: Duration) {
        let mut state = self.state();
        state.lost_at = state.lost_at.and_then(|at| at.checked_sub(time));
        state.unsaid_at = state.unsaid_at.and_then(|at| at.checked_sub(time));
    }

    /// The card that is asked for was asked for so many seconds before, by the server's clock.
    #[cfg(test)]
    pub fn asked_before(&self, seconds: i64) {
        if let Some(open) = &mut self.state().asked.open {
            open.making.at.seconds -= seconds;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn directory(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("brigade-asked-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        let _ = std::fs::remove_file(at.with_extension("asked"));
        std::fs::create_dir_all(&at).unwrap();
        at
    }

    fn open(team: &str, item: &str) -> Open {
        Open {
            team_ref: team.to_owned(),
            connection: "c".to_owned(),
            board: "b".to_owned(),
            name: "Ferry app".to_owned(),
            item: item.to_owned(),
            by: "the account".to_owned(),
            there: instant(now()),
            is_let_go: false,
            making: Making::default(),
        }
    }

    /// Whether a work item of a team can have been asked for before the file began, which was made `ago` seconds ago.
    fn is_from_before(asking: &Asking, team: &str, ago: i64) -> bool {
        let mut made = instant(now());
        made.seconds -= ago;
        let new = New {
            made,
            ..New::default()
        };
        asking.now().is_from_before(team, &new)
    }

    /// Whatever was asked for can still be on its way when the server starts, however long ago Trello's clock says that it was.
    #[test]
    fn a_start_begins_the_time_again() {
        let at = directory("start");
        let asking = Asking::open(&at);
        asking.is_old();
        asking.begins(open("t", "i")).unwrap();
        assert!(!asking.is_lost(), "its answer can come");
        let again = Asking::open(&at);
        assert!(again.is_lost() && again.is_lost_since(70 * SECOND));
        again.time_goes_by(70 * SECOND);
        assert!(!again.is_lost_since(70 * SECOND));
        // With a new file nothing is asked for in that time, though nothing is open in it.
        std::fs::remove_file(at.join(FILE)).unwrap();
        let new = Asking::open(&at);
        assert!(new.is_lost() && !new.is_before_over(70 * SECOND));
        new.time_goes_by(70 * SECOND);
        assert!(new.is_before_over(70 * SECOND));
    }

    /// A card that was made for a work item is nobody else's until that knows it, also where its board's own file is lost.
    #[test]
    fn a_card_of_ours_waits_for_its_work_item() {
        let asking = Asking::open(&directory("waits"));
        asking.begins(open("t", "i")).unwrap();
        let mut making = Making::default();
        making.card.id = "card".to_owned();
        asking
            .changes(|asked| asked.is_settled(BTreeSet::new(), Then::Is(Box::new(making))))
            .unwrap();
        assert!(asking.awaited(BTreeSet::new()).cards.contains("card"));
        asking
            .changes(|asked| asked.have_one("t", &["i".to_owned()].into()))
            .unwrap();
        assert!(asking.awaited(BTreeSet::new()).cards.is_empty());
    }

    /// The press for a work item of which nobody knows why it has no card gives up what was made for it before that was read, and nothing else.
    #[test]
    fn what_was_made_before_is_given_up() {
        let at = |ago: i64| {
            let mut at = instant(now());
            at.seconds -= ago;
            at
        };
        let whose = |item: &str, ago: i64| {
            Some(Whose {
                team_ref: "t".to_owned(),
                connection: "c".to_owned(),
                board: "b".to_owned(),
                on: "Ferry app".to_owned(),
                item: item.to_owned(),
                since: at(ago),
                making: Making::default(),
            })
        };
        // The one that is known since then can be older than the press by Trello's clock.
        let known = [
            ("old", whose("i", 100)),
            ("new", whose("i", 5)),
            ("others", whose("other", 100)),
        ];
        let known = known.map(|(card, whose)| (card.to_owned(), whose));
        let mut asked = Asked {
            known: known.clone().into(),
            open: Some(open("t", "i")),
            ..Asked::default()
        };
        asked.before.at = at(1000);
        let held = BTreeSet::from(["new".to_owned(), "held".to_owned()]);
        // It is on its way.
        asked.gives_up("t", "i", at(50), &held);
        assert_eq!((asked.known.clone(), asked.given_up.len()), (known.into(), 0));
        assert_eq!(asked.on_their_way("t", 0), ["i".to_owned()].into());
        asked.open = None;
        assert_eq!(asked.on_their_way("t", 10), ["i".to_owned()].into());
        asked.gives_up("t", "i", at(50), &held);
        assert_eq!(asked.given_up, ["held".to_owned(), "old".to_owned()].into());
        assert!(asked.known["new"].is_some() && asked.known["others"].is_some());
    }

    /// Either file can be lost, both, or one after the other: a team that asked is known, or any can have.
    #[test]
    fn whoever_asked_is_known_after_a_loss() {
        let at = directory("loss");
        let (file, ever) = (at.join(FILE), beside(&at.join(FILE)));
        let starts = |lost: &[&PathBuf]| {
            for file in lost {
                std::fs::remove_file(file).unwrap();
            }
            Asking::open(&at)
        };
        // The first of all: nobody ever asked, however old a work item is.
        assert!(!is_from_before(&Asking::open(&at), "t", 5));
        let first = starts(&[&file, &ever]);
        assert!(!is_from_before(&first, "t", 5));
        first.begins(open("t", "i")).unwrap();
        // The whole directory goes, and the other one is beside it.
        std::fs::remove_dir_all(&at).unwrap();
        std::fs::create_dir_all(&at).unwrap();
        let second = starts(&[]);
        assert!(is_from_before(&second, "t", 5) && !is_from_before(&second, "t", -5));
        assert!(!is_from_before(&second, "other", 5));

        // The other one goes, somebody else asks, and then the first goes too: that one alone is in it.
        let third = starts(&[&ever]);
        assert_eq!(third.awaited(BTreeSet::new()).accounts, None);
        third.begins(open("other", "i")).unwrap();
        let fourth = starts(&[&file]);
        assert!(is_from_before(&fourth, "other", 5) && is_from_before(&fourth, "t", 5));
        assert!(!is_from_before(&fourth, "t", -5));
        // With both gone it is a server that never asked.
        assert!(!is_from_before(&starts(&[&file, &ever]), "t", 5));
    }

    /// The second file is like the first: while it cannot be read, nothing is asked for and nothing is written over it.
    #[test]
    fn the_second_file_cannot_be_read() {
        let at = directory("second");
        Asking::open(&at).begins(open("t", "i")).unwrap();
        let had = std::fs::read(beside(&at.join(FILE))).unwrap();
        std::fs::write(beside(&at.join(FILE)), "{").unwrap();
        let asking = Asking::open(&at);
        assert!(asking.is_unread());
        asking.begins(open("t", "j")).unwrap_err();
        let since = asking.awaited(BTreeSet::new()).since;
        assert_eq!(
            since,
            Some(asking.now().open.unwrap().there),
            "what is open is known"
        );
        assert_eq!(std::fs::read(beside(&at.join(FILE))).unwrap(), b"{");
        std::fs::write(beside(&at.join(FILE)), had).unwrap();
        assert!(!asking.is_unread());
        assert_eq!(asking.now().open.unwrap().item, "i");
        // The boards hear that it was mended, also when another card is asked for before they look.
        asking.changes(|asked| asked.open = None).unwrap();
        asking.begins(open("t", "k")).unwrap();
        assert_eq!(asking.mended(), 1);
    }
}
