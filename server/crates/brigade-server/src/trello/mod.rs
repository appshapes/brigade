//! Trello, as this server reads it: with an account of its own, and only what somebody added that account to.
//!
//! - [`calls`] makes the requests, at a pace that Trello allows for the whole server together, and says in one word what became
//!   of one that was not answered.
//! - [`reading`] reads one board whole, in as many answers as it takes.
//! - [`check`] tells the operator what is right and what is not.
//!
//! This module holds what was seen: which boards there are, whose each of them is, and what was read lately. All of it is in
//! memory and gone with a restart. Nothing here writes, at Trello or on a board of ours, and no text of a card, no key and no
//! token is ever in an error or in a line of the log.
//!
//! **Whose board it is.** Every team's boards are on the server's one account. On a server with one team, each board that
//! somebody added the account to is offered to it. With more teams each is given a word, and somebody who looks after a board
//! makes a list there with that word as its name: the board is that team's then. Until that, nothing is said to a team of any
//! board. Which it is changes with every question: a second team takes from the first what nobody showed to be its own.

pub mod archive;
mod calls;
pub mod check;
pub mod hooks;
pub mod looks;
mod reading;
#[cfg(test)]
pub mod slate;
mod there;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::source::Source;
use brigade_connect::trello::way::{self, Added, Own, Seen};
use brigade_connect::trello::{TRELLO, asks};
use brigade_core::Error;
use brigade_core::people::instant;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::time::Instant;

use self::calls::Calls;
pub use self::calls::{Setting, TRIES, Trouble};
use self::looks::Pulse;
use crate::gateway::refusals::Refusals;
use crate::note::{note, now};

/// How often Trello is asked which boards there are, while somebody looks: it answers that a hundred times in fifteen minutes, and
/// fifteen of those are for the look at all boards each minute.
const ASKED_EVERY: Duration = Duration::from_secs(11);

/// The same while it does not take the key or the token: only the operator mends that.
const ASKED_EVERY_WHEN_REFUSED: Duration = Duration::from_secs(60);

/// How long a page waits for Trello before it is told what was known before.
const PAGE_WAITS: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 3 });

/// How long a word is good for.
const WORD_LASTS: Duration = Duration::from_secs(60 * 60);

/// How old what is known of a board may be when it is read, and how old who added the account to it.
const FRESH: Duration = Duration::from_secs(60);

/// How many boards' histories, and how many lists with a word, are looked at in one go.
const LOOKED_AT_ONCE: usize = 10;

/// How many lists with one team's word are looked at in one go: anybody on a board there can make as many as they like.
const LOOKED_AT_OF_A_WORD: usize = 2;

/// How long a reading is kept after it was last looked at.
pub const KEPT: Duration = Duration::from_secs(15 * 60);

/// How many readings are kept, and how many of one team.
const MOST_KEPT: usize = 8;
const MOST_OF_A_TEAM: usize = 2;

/// How many boards are read at once.
const READ_AT_ONCE: usize = 2;

/// A word that was given to a team, to be the name of a list at Trello.
struct Word {
    word: String,
    ends: Instant,
    /// Whether a list has it that somebody made who does not look after its board, or nobody can say who.
    is_strangers: bool,
    /// The lists that have it and were looked at, and when: those that were not come first.
    looked: BTreeMap<String, Instant>,
}

/// A board that was shown to be a team's.
struct Shown {
    team_ref: String,
    /// How the account stood on that board then: taken off and added again, the board is to be shown anew.
    added: Added,
    /// The lists that had the word, and the words that they had.
    lists: BTreeSet<String>,
    words: BTreeSet<String>,
}

/// A reading that is kept.
struct Kept {
    reading: Arc<Reading>,
    /// When it was looked at last.
    touched: Instant,
    /// Whether anybody has it already. One that came while nobody waited is for whoever asks next.
    is_given: bool,
}

/// How the account came onto a board, and when that was asked.
struct Known {
    added: Added,
    at: Instant,
}

#[derive(Default)]
struct State {
    own: Option<Own>,
    boards: Vec<Seen>,
    /// The same boards and those that are closed, by their ids.
    pulses: BTreeMap<String, Pulse>,
    /// When the boards were last asked for with an answer, and when at all.
    seen: Option<Instant>,
    asked: Option<Instant>,
    trouble: Option<Trouble>,
    known: BTreeMap<String, Known>,
    /// When it was last asked who added the account to a board, with an answer or without one.
    tried: BTreeMap<String, Instant>,
    /// By the team.
    words: BTreeMap<String, Word>,
    /// By the board.
    shown: BTreeMap<String, Vec<Shown>>,
    readings: Vec<Kept>,
    /// What is being read now, by the team and the board.
    coming: BTreeMap<(String, String), Coming>,
    /// Held by a team while a board is read for it: one at a time, so that no team has all the places.
    turns: BTreeMap<String, Arc<tokio::sync::Mutex<()>>>,
}

/// A board that is being read.
#[derive(Clone)]
struct Coming {
    /// How many cards there are of it already.
    cards: Arc<AtomicUsize>,
    done: watch::Receiver<Option<Result<Arc<Reading>, Trouble>>>,
}

/// A board as it was read for a team. What is done with it later is done with this, so that what was shown is what comes.
pub struct Reading {
    pub id: String,
    pub team_ref: String,
    pub board: String,
    pub source: Arc<Source>,
    pub read_at: Moment,
    /// When the account was added to the board, empty where Trello does not say.
    pub added: String,
    /// The lists that had a word of ours. An empty one is left out of the source.
    pub words: BTreeSet<String>,
}

/// The team that asks.
#[derive(Clone, Copy)]
pub struct Asking<'a> {
    pub team_ref: &'a str,
    pub team_name: &'a str,
    /// Whether every board that somebody added the account to is offered to it: there is no other whose it could be.
    pub is_alone: bool,
}

/// What became of the wish to look at a board.
pub enum Looked {
    Read(Arc<Reading>),
    /// It takes longer: so many cards are read.
    Still(usize),
}

/// Trello, on a server whose operator set it up.
pub struct Trello {
    calls: Calls,
    mail_address: String,
    state: Mutex<State>,
    /// Held by whoever asks which boards there are: one at a time.
    asking: tokio::sync::Mutex<()>,
    /// When the next archived card may be asked for, whichever team's.
    next_archived: tokio::sync::Mutex<Instant>,
    reading: tokio::sync::Semaphore,
    refusals: Refusals,
}

/// When the account was added to a board, empty where Trello does not say.
fn since(added: &Added) -> String {
    match added {
        Added::By(_, at) => at.rfc3339(),
        Added::Itself | Added::Unknown => String::new(),
    }
}

impl State {
    /// The board of that id, where this team may know of it.
    fn board(&self, id: &str, of: Asking<'_>) -> Option<&Seen> {
        let board = self.boards.iter().find(|board| board.id == id)?;
        self.may_see(board, of).then_some(board)
    }

    fn may_see(&self, board: &Seen, of: Asking<'_>) -> bool {
        let is_added = matches!(
            self.known.get(&board.id),
            Some(Known {
                added: Added::By(..) | Added::Unknown,
                ..
            })
        );
        let is_theirs = || self.is_shown(&board.id, of.team_ref);
        // One that another team showed to be its own is not this one's, also when that team was taken off the server.
        let is_nobodys = || self.shown.get(&board.id).is_none_or(Vec::is_empty);
        !board.is_own && is_added && (is_theirs() || of.is_alone && is_nobodys())
    }

    fn is_shown(&self, board: &str, team_ref: &str) -> bool {
        let shown = self.shown.get(board);
        shown.is_some_and(|all| all.iter().any(|one| one.team_ref == team_ref))
    }

    /// Whether the boards are to be asked for again.
    fn is_due(&self, now: Instant) -> bool {
        let every = match self.trouble {
            Some(Trouble::Refused) => ASKED_EVERY_WHEN_REFUSED,
            _ => ASKED_EVERY,
        };
        self.asked.is_none_or(|at| now >= at + every)
    }

    /// Takes in how the account came onto a board. Whoever showed the board while the account stood otherwise on it shows it
    /// again: it may have been taken from them on purpose, and added for another.
    fn learn(&mut self, board: &str, added: Added, at: Instant) {
        if let Some(shown) = self.shown.get_mut(board) {
            shown.retain(|one| one.added.is_same(&added));
        }
        self.known.insert(board.to_owned(), Known { added, at });
    }

    fn forget(&mut self, now: Instant) {
        self.words.retain(|_, word| word.ends > now);
        self.readings.retain(|one| now < one.touched + KEPT);
        self.turns.retain(|_, turn| Arc::strong_count(turn) > 1);
    }

    fn keep(&mut self, reading: &Arc<Reading>, now: Instant) {
        self.forget(now);
        self.readings.push(Kept {
            reading: Arc::clone(reading),
            touched: now,
            is_given: false,
        });
        self.readings.sort_by_key(|one| std::cmp::Reverse(one.touched));
        let mut of_team = 0;
        self.readings.retain(|one| {
            let is_theirs = one.reading.team_ref == reading.team_ref;
            of_team += usize::from(is_theirs);
            !is_theirs || of_team <= MOST_OF_A_TEAM
        });
        self.readings.truncate(MOST_KEPT);
    }
}

/// A word for a team: of its name, so that whoever reads it at Trello knows it, and four signs by chance, in the form by which
/// it is known on a board also when it is good no more ([`way::has_our_form`]).
pub fn new_word(team_name: &str) -> Result<String, Error> {
    let mut name = String::new();
    for letter in team_name.chars() {
        if letter.is_ascii_alphanumeric() {
            name.push(letter.to_ascii_lowercase());
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
        if name.len() == 16 {
            break;
        }
    }
    let name = name.trim_end_matches('-');
    let name = if name.is_empty() { "brigade" } else { name };
    let mut bytes = [0_u8; 4];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Error::unavailable("the server has no randomness to give"))?;
    Ok(way::word(name, bytes))
}

fn seconds(since: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(since).as_secs()
}

/// What a team is told when a board is not there for it, whether there is one or not.
pub fn not_seen() -> Error {
    Error::conflict(
        "Brigade does not see that board any more. Look for it again. If it does not show up, add Brigade to it on Trello once more.",
        "not_seen",
    )
}

impl Trello {
    #[must_use]
    pub fn new(setting: Setting) -> Self {
        Self {
            mail_address: setting.mail_address.clone(),
            calls: Calls::new(setting),
            state: Mutex::default(),
            asking: tokio::sync::Mutex::new(()),
            next_archived: tokio::sync::Mutex::new(Instant::now()),
            reading: tokio::sync::Semaphore::new(READ_AT_ONCE),
            refusals: Refusals::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says in the log what only the operator can mend, once a minute.
    fn say(&self, trouble: Trouble) {
        if let Some(why) = trouble.for_the_operator()
            && let Some(line) = self.refusals.refused(why, now())
        {
            note(&line);
        }
    }

    /// Has the way in ready for [`Self::said`]: gives a word where one is needed, and asks Trello when that was not done
    /// lately. It waits for the answer only a moment.
    ///
    /// `had` is the word that the page showed last, or empty: when it showed no board, there is another as soon as it ended.
    ///
    /// # Errors
    /// `unavailable` without randomness for a word.
    pub async fn look_for(
        self: &Arc<Self>,
        of: Asking<'_>,
        is_another: bool,
        had: &str,
    ) -> Result<(), Error> {
        {
            let (mut state, now) = (self.state(), Instant::now());
            state.forget(now);
            let shown = || {
                state
                    .shown
                    .values()
                    .flatten()
                    .filter(|one| one.team_ref == of.team_ref)
            };
            let has_one = shown().next().is_some();
            let is_open = !had.is_empty() && !shown().any(|one| one.words.contains(had));
            if of.is_alone {
                state.words.remove(of.team_ref);
            } else if !state.words.contains_key(of.team_ref) && (is_another || is_open || !has_one) {
                let word = Word {
                    word: new_word(of.team_name)?,
                    ends: now + WORD_LASTS,
                    is_strangers: false,
                    looked: BTreeMap::new(),
                };
                state.words.insert(of.team_ref.to_owned(), word);
            }
        }
        self.seen_lately(of.is_alone, PAGE_WAITS).await;
        Ok(())
    }

    /// The way in, as the owner's page has it: the account's address, the word that was given, and the boards that are there
    /// for this team.
    #[must_use]
    pub fn said(&self, of: Asking<'_>) -> Value {
        let (state, now) = (self.state(), Instant::now());
        let mut boards: Vec<(Option<Moment>, Value)> = state
            .boards
            .iter()
            .filter(|board| state.may_see(board, of))
            .map(|board| {
                let mut one = json!({"id": board.id, "name": board.name});
                if !board.workspace_name.is_empty() {
                    one["workspace"] = json!(board.workspace_name);
                }
                let mut when = None;
                if let Some(Added::By(who, at)) = state.known.get(&board.id).map(|known| &known.added) {
                    one["by"] = json!(who);
                    one["at"] = json!(at.rfc3339());
                    when = Some(*at);
                }
                (when, one)
            })
            .collect();
        // Whoever has just added one looks for that one.
        boards.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
        let boards: Vec<Value> = boards.into_iter().map(|(_, one)| one).collect();
        let mut way = json!({"mail_address": self.mail_address, "is_alone": of.is_alone, "boards": boards});
        if let Some(word) = state.words.get(of.team_ref) {
            way["word"] = json!(word.word);
            if word.is_strangers {
                way["is_strangers"] = json!(true);
            }
        }
        if let Some(seen) = state.seen {
            way["seen_seconds"] = json!(seconds(seen, now));
        }
        if let Some(trouble) = state.trouble {
            way["trouble"] = json!(trouble.name());
        }
        way
    }

    /// Asks which boards there are, when that is due, and waits for it no longer than `most`. It goes on beside whoever waited.
    async fn seen_lately(self: &Arc<Self>, is_alone: bool, most: Duration) {
        // What is being asked just now is waited for as well.
        if !self.state().is_due(Instant::now()) && self.asking.try_lock().is_ok() {
            return;
        }
        let this = Arc::clone(self);
        let looking = tokio::spawn(async move {
            let Ok(_asking) = this.asking.try_lock() else {
                // Somebody asks already: whoever waits here has that answer.
                let _asked = this.asking.lock().await;
                return;
            };
            if this.state().is_due(Instant::now()) {
                this.look_for_boards(is_alone).await;
            }
        });
        let _ = tokio::time::timeout(most, looking).await;
    }

    async fn look_for_boards(&self, is_alone: bool) {
        self.state().asked = Some(Instant::now());
        let looked = self.boards(is_alone).await;
        let mut state = self.state();
        state.trouble = looked.err();
        drop(state);
        if let Err(trouble) = looked {
            self.say(trouble);
        }
    }

    /// The server's own account, asked for once.
    async fn own(&self) -> Result<Own, Trouble> {
        let own = self.state().own.clone();
        if let Some(own) = own {
            return Ok(own);
        }
        let own = self.calls.read(&asks::account(), way::account).await?;
        self.state().own = Some(own.clone());
        Ok(own)
    }

    async fn boards(&self, is_alone: bool) -> Result<(), Trouble> {
        let own = self.own().await?;
        self.ask_for_boards().await?;
        self.learn_whose(&own.id, is_alone).await
    }

    /// Asks whose the boards are that there are.
    async fn learn_whose(&self, account: &str, is_alone: bool) -> Result<(), Trouble> {
        self.match_words(account).await?;
        self.learn_who_added(account, is_alone).await
    }

    async fn added(&self, board: &str, account: &str) -> Result<Added, Trouble> {
        let account = account.to_owned();
        self.calls
            .read(&asks::adding(board), move |text| way::added(text, &account))
            .await
    }

    /// Finds the lists that have a word of ours, and makes each such board that team's. One that Trello does not answer well
    /// for keeps none of the others from its team.
    async fn match_words(&self, account: &str) -> Result<(), Trouble> {
        let mut trouble = None;
        for (team_ref, word, board, list) in self.with_a_word() {
            match self.match_word(account, &team_ref, &word, &board, &list).await {
                Ok(()) => {}
                Err(of_all) if of_all.is_of_all() => return Err(of_all),
                Err(of_one) => trouble = self.trouble_of(of_one).or(trouble),
            }
        }
        trouble.map_or(Ok(()), Err)
    }

    /// The lists that have a word of ours and are looked at now: the team, the word, the board and the list of each.
    fn with_a_word(&self) -> Vec<(String, String, String, String)> {
        let mut state = self.state();
        let mut found: Vec<(Option<Instant>, String, String, String, String)> = Vec::new();
        for (team_ref, given) in &state.words {
            let boards = state.boards.iter().filter(|board| !board.is_own);
            let lists = boards.flat_map(|board| board.lists.iter().map(move |list| (board, list)));
            let mut of_word: Vec<_> = lists
                .filter(|(_, (_, name))| way::is_word(name, &given.word))
                .map(|(board, (list, _))| {
                    let (team_ref, word) = (team_ref.clone(), given.word.clone());
                    (
                        given.looked.get(list).copied(),
                        team_ref,
                        word,
                        board.id.clone(),
                        list.clone(),
                    )
                })
                .collect();
            of_word.sort();
            of_word.truncate(LOOKED_AT_OF_A_WORD);
            found.extend(of_word);
        }
        for (team_ref, word) in &mut state.words {
            word.is_strangers &= found.iter().any(|(_, of, ..)| of == team_ref);
        }
        // Those that nobody looked at come first, then those that were looked at longest ago.
        found.sort();
        found.truncate(LOOKED_AT_ONCE);
        for (_, team_ref, _, _, list) in &found {
            if let Some(given) = state.words.get_mut(team_ref) {
                given.looked.insert(list.clone(), Instant::now());
            }
        }
        let found = found.into_iter();
        found
            .map(|(_, team_ref, word, board, list)| (team_ref, word, board, list))
            .collect()
    }

    /// Looks at who named a list with a word of ours: the board is that team's when they look after it.
    async fn match_word(
        &self,
        account: &str,
        team_ref: &str,
        word: &str,
        board: &str,
        list: &str,
    ) -> Result<(), Trouble> {
        let of = (list.to_owned(), word.to_owned());
        let named = self
            .calls
            .read(&asks::naming(board), move |text| {
                Some(way::who_named(text, &of.0, &of.1))
            })
            .await;
        let by = match named {
            // The account was taken off between the two questions.
            Err(Trouble::Gone) => return Ok(()),
            by => by?,
        };
        let is_theirs = match by {
            None => false,
            Some(by) => {
                let looks_after = move |text: &str| Some(way::looks_after(text, &by));
                self.calls.read(&asks::members(board), looks_after).await?
            }
        };
        let added = match is_theirs {
            true => Some(self.added(board, account).await?),
            false => None,
        };
        let mut state = self.state();
        let Some(given) = state.words.get_mut(team_ref).filter(|given| given.word == word) else {
            return Ok(());
        };
        let Some(added) = added else {
            given.is_strangers = true;
            return Ok(());
        };
        state.words.remove(team_ref);
        state.learn(board, added.clone(), Instant::now());
        let shown = state.shown.entry(board.to_owned()).or_default();
        match shown.iter_mut().find(|one| one.team_ref == team_ref) {
            Some(had) => {
                had.lists.insert(list.to_owned());
                had.words.insert(word.to_owned());
            }
            None => shown.push(Shown {
                team_ref: team_ref.to_owned(),
                added,
                lists: BTreeSet::from([list.to_owned()]),
                words: BTreeSet::from([word.to_owned()]),
            }),
        }
        Ok(())
    }

    /// Asks who added the account to the boards that somebody is shown. Of the others nothing is asked.
    /// One that Trello does not answer well for keeps none of the others from being there.
    async fn learn_who_added(&self, account: &str, is_alone: bool) -> Result<(), Trouble> {
        let mut trouble = None;
        let ask: Vec<String> = {
            let (state, now) = (self.state(), Instant::now());
            let is_old = |id: &str| state.known.get(id).is_none_or(|known| now >= known.at + FRESH);
            let boards = state
                .boards
                .iter()
                .filter(|board| !board.is_own && (is_alone || state.shown.contains_key(&board.id)))
                .filter(|board| is_old(&board.id));
            let mut boards: Vec<&Seen> = boards.collect();
            // Those that were never asked for come first, then those that were longest ago.
            boards.sort_by_key(|board| state.tried.get(&board.id));
            boards
                .into_iter()
                .take(LOOKED_AT_ONCE)
                .map(|board| board.id.clone())
                .collect()
        };
        for board in ask {
            self.state().tried.insert(board.clone(), Instant::now());
            match self.added(&board, account).await {
                Ok(added) => self.state().learn(&board, added, Instant::now()),
                Err(Trouble::Gone) => {}
                Err(of_all) if of_all.is_of_all() => return Err(of_all),
                Err(of_one) => trouble = self.trouble_of(of_one).or(trouble),
            }
        }
        trouble.map_or(Ok(()), Err)
    }

    /// What a page is told of the trouble with one board: that Trello does not answer. An answer that cannot be read says nothing of
    /// Trello, so the log alone has it.
    fn trouble_of(&self, of_one: Trouble) -> Option<Trouble> {
        if matches!(of_one, Trouble::Late | Trouble::Down) {
            return Some(of_one);
        }
        self.say(of_one);
        None
    }

    /// Reads a board for the team that it is there for, or goes on with what is being read of it already. After `most` it says
    /// how far it is, and reads on.
    ///
    /// # Errors
    /// A board that this team does not see, and what Trello did not answer.
    pub async fn look(
        self: &Arc<Self>,
        of: Asking<'_>,
        board: &str,
        most: Duration,
    ) -> Result<Looked, Error> {
        // What is known of the board may be from before somebody took it away.
        let is_old = self
            .state()
            .seen
            .is_none_or(|seen| Instant::now() >= seen + FRESH);
        if is_old {
            self.seen_lately(of.is_alone, most).await;
        }
        if let Some(reading) = self.waiting(of, board) {
            return Ok(Looked::Read(reading));
        }
        let mut coming = self.coming(of, board)?;
        let _ = tokio::time::timeout(most, coming.done.wait_for(Option::is_some)).await;
        let done = coming.done.borrow().clone();
        match done {
            None => Ok(Looked::Still(coming.cards.load(Ordering::Relaxed))),
            Some(Ok(reading)) => {
                let mut state = self.state();
                let kept = state.readings.iter_mut().find(|one| one.reading.id == reading.id);
                kept.into_iter().for_each(|one| one.is_given = true);
                Ok(Looked::Read(reading))
            }
            Some(Err(Trouble::Gone)) => Err(not_seen()),
            Some(Err(trouble)) => Err(trouble.error(TRELLO)),
        }
    }

    /// What was read a moment ago, after the page was told that it takes longer and before it asked again.
    fn waiting(&self, of: Asking<'_>, board: &str) -> Option<Arc<Reading>> {
        let (mut state, now) = (self.state(), Instant::now());
        state.board(board, of)?;
        let kept = state.readings.iter_mut().find(|one| {
            let is_theirs = one.reading.team_ref == of.team_ref && one.reading.board == board;
            is_theirs && !one.is_given && now < one.touched + FRESH
        })?;
        kept.is_given = true;
        Some(Arc::clone(&kept.reading))
    }

    /// The reading of a board that goes on, or a new one.
    fn coming(self: &Arc<Self>, of: Asking<'_>, board: &str) -> Result<Coming, Error> {
        let mut state = self.state();
        if state.board(board, of).is_none() {
            return Err(match state.trouble {
                Some(trouble) if state.seen.is_none() => trouble.error(TRELLO),
                _ => not_seen(),
            });
        }
        let which = (of.team_ref.to_owned(), board.to_owned());
        if let Some(coming) = state.coming.get(&which) {
            return Ok(coming.clone());
        }
        let shown = state.shown.get(board).into_iter().flatten();
        let words: BTreeSet<String> = shown.flat_map(|one| one.lists.iter().cloned()).collect();
        let (says, done) = watch::channel(None);
        let coming = Coming {
            cards: Arc::default(),
            done,
        };
        state.coming.insert(which.clone(), coming.clone());
        drop(state);
        let (this, cards) = (Arc::clone(self), Arc::clone(&coming.cards));
        tokio::spawn(async move {
            let read = this.read(&which, words, &cards).await;
            {
                let mut state = this.state();
                if let Ok(reading) = &read {
                    state.keep(reading, Instant::now());
                }
                state.coming.remove(&which);
            }
            if let Err(trouble) = &read {
                this.say(*trouble);
            }
            let id = read.as_ref().ok().map(|reading| reading.id.clone());
            let _ = says.send(Some(read));
            drop(says);
            if let Some(id) = id {
                this.let_go(&id).await;
            }
        });
        Ok(coming)
    }

    /// Waits until nobody has looked at a reading for as long as it is kept, and forgets it then: nobody may ask again.
    async fn let_go(&self, id: &str) {
        loop {
            let ends = {
                let mut state = self.state();
                state.forget(Instant::now());
                let kept = state.readings.iter().find(|one| one.reading.id == id);
                kept.map(|one| one.touched + KEPT)
            };
            let Some(ends) = ends else { return };
            tokio::time::sleep_until(ends).await;
        }
    }

    /// Reads a board that somebody of the team looks at, at its turn. `words` are the lists there that had a word of ours, and
    /// `cards` is told how many have come.
    async fn read(
        &self,
        of: &(String, String),
        words: BTreeSet<String>,
        cards: &AtomicUsize,
    ) -> Result<Arc<Reading>, Trouble> {
        let turn = Arc::clone(self.state().turns.entry(of.0.clone()).or_default());
        let _turn = turn.lock().await;
        let _place = self.reading.acquire().await.map_err(|_| Trouble::Down)?;
        let account = self.own().await?.id;
        // Asked before the board: when it is added anew meanwhile, this is from before, and the next reading finds out.
        let added = self.added_at(&of.1, &account).await?;
        self.whole(of, words, (account, added), cards).await
    }

    /// Reads a board anew that the team follows, where the account is on it still since `added`. None, with nothing of the board
    /// read, when it was taken off and added again: that can have been for another team.
    ///
    /// # Errors
    /// What became of the question that was not answered, and [`Trouble::Gone`] when the account is not on the board, which
    /// Trello shows it all the same where anybody can read it.
    pub(crate) async fn read_on(
        &self,
        of: &(String, String),
        words: BTreeSet<String>,
        added: &str,
    ) -> Result<Option<Arc<Reading>>, Trouble> {
        let turn = Arc::clone(self.state().turns.entry(of.0.clone()).or_default());
        let _turn = turn.lock().await;
        let _place = self.reading.acquire().await.map_err(|_| Trouble::Down)?;
        let account = self.own().await?.id;
        if !self.is_on_since(&of.1, &account, added).await? {
            return Ok(None);
        }
        let (cards, added) = (AtomicUsize::new(0), added.to_owned());
        self.whole(of, words, (account, added), &cards).await.map(Some)
    }

    /// Whether the account is on a board still since `added`, and was not taken off and added again.
    ///
    /// # Errors
    /// [`Trouble::Gone`] when it is not on it, and what else became of the question.
    async fn is_on_since(&self, board: &str, account: &str, added: &str) -> Result<bool, Trouble> {
        let us = account.to_owned();
        let is_on = move |text: &str| way::is_on(text, &us);
        if !self.calls.read(&asks::members(board), is_on).await? {
            return Err(Trouble::Gone);
        }
        Ok(self.added_at(board, account).await? == added)
    }

    /// When the account was added to a board, empty where Trello does not say.
    async fn added_at(&self, board: &str, account: &str) -> Result<String, Trouble> {
        Ok(since(&self.added(board, account).await?))
    }

    async fn whole(
        &self,
        (team_ref, board): &(String, String),
        words: BTreeSet<String>,
        (account, added): (String, String),
        cards: &AtomicUsize,
    ) -> Result<Arc<Reading>, Trouble> {
        let whole = reading::whole(&self.calls, board, cards);
        let whole = tokio::time::timeout(reading::MOST_TIME, whole);
        let answers = whole.await.map_err(|_| Trouble::Late)??;
        let (of, left_out) = (account.clone(), words.clone());
        let source = tokio::task::spawn_blocking(move || apart(|| answers.source(&of, &left_out)));
        let source = source.await.ok().flatten().flatten().ok_or(Trouble::Unread)?;
        let mut id = [0_u8; 16];
        SystemRandom::new().fill(&mut id).map_err(|_| Trouble::Down)?;
        Ok(Arc::new(Reading {
            id: id.iter().map(|byte| format!("{byte:02x}")).collect(),
            team_ref: team_ref.clone(),
            board: board.clone(),
            source: Arc::new(source),
            read_at: instant(now()),
            added,
            words,
        }))
    }

    /// What was read for this team, as long as the server has it: each look at it keeps it for as long again. None for one that
    /// is another team's, and for a board that is not this team's any more.
    #[must_use]
    pub fn reading(&self, of: Asking<'_>, id: &str) -> Option<Arc<Reading>> {
        let (mut state, now) = (self.state(), Instant::now());
        state.forget(now);
        let nth = state
            .readings
            .iter()
            .position(|one| one.reading.id == id && one.reading.team_ref == of.team_ref)?;
        let reading = Arc::clone(&state.readings[nth].reading);
        state.board(&reading.board, of)?;
        state.readings[nth].touched = now;
        Some(reading)
    }
}

#[cfg(test)]
pub mod tests;
