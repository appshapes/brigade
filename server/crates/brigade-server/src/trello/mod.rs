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
pub mod workspaces;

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
use brigade_core::connections::MOST_BOARDS;
use brigade_core::people::instant;
use ring::rand::{SecureRandom, SystemRandom};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::time::Instant;

use self::calls::Calls;
pub use self::calls::{Setting, TRIES, Trouble};
use self::looks::Pulse;
use self::workspaces::Place;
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

/// How many readings are kept, and how many of one team; and more of them as long as they have no more cards than this together.
const MOST_KEPT: usize = 8;
const MOST_OF_A_TEAM: usize = 2;
const MOST_CARDS_KEPT: usize = 60_000;
const MOST_CARDS_OF_A_TEAM: usize = 24_000;

/// So many at most, however few cards they have.
const MOST_KEPT_OF_ALL: usize = 10 * MOST_BOARDS;
const MOST_KEPT_OF_A_TEAM: usize = 2 * MOST_BOARDS;

/// How many cards are read of boards that are looked at together, before the next of them is read no more. Fewer than that come.
const MOST_LOOKED_AT: usize = 12_000;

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

/// A board, or a whole workspace, that was shown to be a team's.
struct Shown {
    team_ref: String,
    /// Who showed it, by their id there.
    who: String,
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
    /// What the account is on, and the workspaces that it is in, by their ids.
    is_on: Vec<Seen>,
    workspaces: BTreeMap<String, Place>,
    /// The open boards that it sees.
    boards: Vec<Seen>,
    /// The same boards and those that are closed, by their ids.
    pulses: BTreeMap<String, Pulse>,
    /// When the boards were last asked for with an answer, and when at all.
    seen: Option<Instant>,
    asked: Option<Instant>,
    trouble: Option<Trouble>,
    /// The boards that teams follow, which the workspaces are asked for first.
    followed: BTreeSet<String>,
    /// By the board or the workspace.
    known: BTreeMap<String, Known>,
    /// When it was last asked who added the account to a board, with an answer or without one.
    tried: BTreeMap<String, Instant>,
    /// By the team.
    words: BTreeMap<String, Word>,
    /// By the board or the workspace.
    shown: BTreeMap<String, Vec<Shown>>,
    readings: Vec<Kept>,
    /// What is being read now, by the team and the board.
    coming: BTreeMap<(String, String), Coming>,
    /// Why a board was not read, until whoever asked for it with others is told of all of them: it is not read again before that.
    failed: BTreeMap<(String, String), (Trouble, Instant)>,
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

impl Reading {
    fn cards(&self) -> usize {
        self.source.boards.iter().map(|board| board.cards.len()).sum()
    }
}

/// A board that was to be looked at with others and was not read.
#[derive(Clone, Serialize)]
pub struct Unread {
    pub id: String,
    pub name: String,
    pub why: WhyUnread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyUnread {
    /// Those that were read before it have too many cards already.
    NoRoom,
    /// As many boards were read before it as the team can follow.
    TooMany,
    /// It has more cards by itself than can be here.
    TooLarge,
    /// Trello answered something that cannot be read.
    Unreadable,
}

/// Boards that are looked at together, each as it was read.
#[derive(Clone)]
pub struct Together {
    pub source: Arc<Source>,
    /// In the order in which the boards were made there, which is the order in which they come.
    pub readings: Vec<Arc<Reading>>,
    /// Those that were not read.
    pub unread: Vec<Unread>,
    /// Those on which the account can change nothing, by their ids there.
    pub only_reads: Vec<String>,
    /// What is said of the workspace, where it was asked for as a whole.
    pub workspace: Option<Value>,
}

impl Together {
    /// None of no board at all.
    #[must_use]
    pub fn of(mut readings: Vec<Arc<Reading>>, unread: Vec<Unread>) -> Option<Self> {
        readings.sort_by(|a, b| a.board.cmp(&b.board));
        readings.dedup_by(|a, b| a.board == b.board);
        let source = match &readings[..] {
            [] => return None,
            [one] => Arc::clone(&one.source),
            [first, ..] => Arc::new(Source {
                tool: first.source.tool,
                boards: { readings.iter() }
                    .flat_map(|one| one.source.boards.iter().cloned())
                    .collect(),
            }),
        };
        Some(Self {
            source,
            readings,
            unread,
            only_reads: Vec::new(),
            workspace: None,
        })
    }

    /// The one board that was looked at.
    #[cfg(test)]
    pub fn only(&self) -> Arc<Reading> {
        let [one] = &self.readings[..] else {
            panic!("{} boards", self.readings.len())
        };
        Arc::clone(one)
    }

    /// When the last of them was read.
    #[must_use]
    pub fn read_at(&self) -> Moment {
        let all = self.readings.iter().map(|one| one.read_at);
        all.max_by_key(|at| (at.seconds, at.nanos)).unwrap_or_default()
    }
}

/// The team that asks.
#[derive(Clone, Copy)]
pub struct Asking<'a> {
    pub team_ref: &'a str,
    pub team_name: &'a str,
    /// Whether every board that somebody added the account to is offered to it: there is no other whose it could be.
    pub is_alone: bool,
    /// What it follows already: that it is the team's was shown when an owner brought it.
    pub follows: Option<Follows<'a>>,
}

#[derive(Clone, Copy)]
pub struct Follows<'a> {
    pub boards: &'a BTreeSet<String>,
    /// The workspace, where it is the whole of it, and since when the account was in it then.
    pub whole: Option<(&'a str, &'a str)>,
}

/// What became of the wish to look at a board.
pub enum Looked<R = Together> {
    Read(R),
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
        self.failed.retain(|_, (_, at)| now < *at + FRESH);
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
        let (mut of_team, mut of_all) = ((0, 0), (0, 0));
        self.readings.retain(|one| {
            let is_theirs = one.reading.team_ref == reading.team_ref;
            let counts = |(count, cards): &mut (usize, usize),
                          (few, most, most_cards): (usize, usize, usize)| {
                (*count, *cards) = (*count + 1, *cards + one.reading.cards());
                *count <= few || *count <= most && *cards <= most_cards
            };
            (!is_theirs
                || counts(
                    &mut of_team,
                    (MOST_OF_A_TEAM, MOST_KEPT_OF_A_TEAM, MOST_CARDS_OF_A_TEAM),
                ))
                && counts(&mut of_all, (MOST_KEPT, MOST_KEPT_OF_ALL, MOST_CARDS_KEPT))
        });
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

/// What whoever looks at a board is told of why it did not come.
fn told(trouble: Trouble) -> Error {
    match trouble {
        Trouble::Gone => not_seen(),
        trouble => trouble.error(TRELLO),
    }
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
        let _ = tokio::time::timeout(PAGE_WAITS, self.knows_whole(of)).await;
        Ok(())
    }

    /// The way in, as the owner's page has it: the account's address, the word that was given, and the boards that are there
    /// for this team.
    #[must_use]
    pub fn said(&self, of: Asking<'_>) -> Value {
        let (state, now) = (self.state(), Instant::now());
        let added = |id: &str, one: &mut Value| match state.known.get(id).map(|known| &known.added) {
            Some(Added::By(who, at)) => {
                one["by"] = json!(who);
                one["at"] = json!(at.rfc3339());
                Some(*at)
            }
            _ => None,
        };
        let mut places: BTreeMap<&str, &Place> = BTreeMap::new();
        let mut boards: Vec<(Option<Moment>, Value)> = state
            .boards
            .iter()
            .filter(|board| state.may_see(board, of))
            .map(|board| {
                let mut one = json!({"id": board.id, "name": board.name});
                if !board.workspace_name.is_empty() {
                    one["workspace"] = json!(board.workspace_name);
                }
                let whole = state.workspace_of(board, of);
                if let Some(place) = whole {
                    one["of"] = json!(place.is.id);
                    places.insert(&place.is.id, place);
                }
                let when = match (added(&board.id, &mut one), whole) {
                    (None, Some(place)) => added(&place.is.id, &mut one),
                    (when, _) => when,
                };
                (when, one)
            })
            .collect();
        let workspaces: Vec<Value> = places
            .values()
            .map(|place| {
                let mut one = state.says_of(place);
                added(&place.is.id, &mut one);
                one
            })
            .collect();
        // Whoever has just added one looks for that one.
        boards.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
        let boards: Vec<Value> = boards.into_iter().map(|(_, one)| one).collect();
        let mut way = json!({"mail_address": self.mail_address, "is_alone": of.is_alone, "boards": boards});
        if !workspaces.is_empty() {
            way["workspaces"] = json!(workspaces);
        }
        let here = state.here(of);
        if !here.is_empty() {
            way["here"] = json!(here);
        }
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
        let whose = match &by {
            None => None,
            // Whoever looks after the workspace shows all of it, and whoever looks after the board that one.
            Some(by) => match self.looked_after(board, &by.id) {
                Some(workspace) => Some(workspace),
                None => {
                    let who = by.id.clone();
                    let looks_after = move |text: &str| Some(way::looks_after(text, &who));
                    let looks_after = self.calls.read(&asks::members(board), looks_after).await?;
                    looks_after.then(|| board.to_owned())
                }
            },
        };
        let (Some(whose), Some(by)) = (whose, by) else {
            let mut state = self.state();
            let given = state.words.get_mut(team_ref).filter(|given| given.word == word);
            given.into_iter().for_each(|given| given.is_strangers = true);
            return Ok(());
        };
        let added = match whose == board {
            true => {
                let seen = self.sees(board, account).await?;
                self.came_to(&seen, account).await?
            }
            false => self.added_to(&whose, account).await?,
        };
        let mut state = self.state();
        if state.words.get(team_ref).is_none_or(|given| given.word != word) {
            return Ok(());
        }
        state.words.remove(team_ref);
        state.learn(&whose, added.clone(), Instant::now());
        let shown = state.shown.entry(whose).or_default();
        match shown.iter_mut().find(|one| one.team_ref == team_ref) {
            Some(had) => {
                had.who = by.id;
                had.lists.insert(list.to_owned());
                had.words.insert(word.to_owned());
            }
            None => shown.push(Shown {
                team_ref: team_ref.to_owned(),
                who: by.id,
                added,
                lists: BTreeSet::from([list.to_owned()]),
                words: BTreeSet::from([word.to_owned()]),
            }),
        }
        Ok(())
    }

    /// The workspace of a board, where this member looks after the whole of it and the account is in it.
    fn looked_after(&self, board: &str, who: &str) -> Option<String> {
        let state = self.state();
        let board = state.boards.iter().find(|one| one.id == board)?;
        let place = state.workspaces.get(&board.workspace)?;
        place.is.admins.contains(who).then(|| board.workspace.clone())
    }

    /// Asks who added the account to the boards and the workspaces that somebody is shown. Of the others nothing is asked.
    /// One that Trello does not answer well for keeps none of the others from being there.
    async fn learn_who_added(&self, account: &str, is_alone: bool) -> Result<(), Trouble> {
        let mut trouble = None;
        let ask: Vec<String> = {
            let (state, now) = (self.state(), Instant::now());
            let is_old = |id: &str| state.known.get(id).is_none_or(|known| now >= known.at + FRESH);
            let boards = state.boards.iter().filter(|board| !board.is_own);
            // One that it is not on is a whole workspace's, unless somebody showed that one alone.
            let boards = boards.filter(|board| board.is_on || state.shown.contains_key(&board.id));
            let all = state.workspaces.keys().chain(boards.map(|board| &board.id));
            let mut all: Vec<&String> = all
                .filter(|id| (is_alone || state.shown.contains_key(*id)) && is_old(id))
                .collect();
            // Those that were never asked for come first, then those that were longest ago.
            all.sort_by_key(|id| state.tried.get(*id));
            all.into_iter().take(LOOKED_AT_ONCE).cloned().collect()
        };
        for board in ask {
            self.state().tried.insert(board.clone(), Instant::now());
            match self.how_it_came(&board, account).await {
                Ok(added) => self.state().learn(&board, added, Instant::now()),
                Err(Trouble::Gone) => {}
                Err(of_all) if of_all.is_of_all() => return Err(of_all),
                Err(of_one) => trouble = self.trouble_of(of_one).or(trouble),
            }
        }
        trouble.map_or(Ok(()), Err)
    }

    /// How the account came to a board or into a workspace that was seen.
    async fn how_it_came(&self, id: &str, account: &str) -> Result<Added, Trouble> {
        let seen = {
            let state = self.state();
            if state.workspaces.contains_key(id) {
                None
            } else {
                let board = state.boards.iter().find(|board| board.id == id);
                Some(board.cloned().ok_or(Trouble::Gone)?)
            }
        };
        match seen {
            None => self.added_to(id, account).await,
            Some(seen) => self.came_to(&seen, account).await,
        }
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

    /// Asks anew which boards there are for a team: what is known may be from before somebody took one away.
    async fn knows_now(self: &Arc<Self>, of: Asking<'_>, most: Duration) {
        let ends = Instant::now() + most;
        let is_old = self
            .state()
            .seen
            .is_none_or(|seen| Instant::now() >= seen + FRESH);
        if is_old {
            self.seen_lately(of.is_alone, most).await;
        }
        let _ = tokio::time::timeout_at(ends, self.knows_whole(of)).await;
    }

    /// Reads boards for the team that they are there for, one after another, or goes on with what is being read of them already. After
    /// `most` it says how far it is, and reads on.
    ///
    /// # Errors
    /// A board that this team does not see, and what Trello did not answer. Of several, those that did not come are left out instead, as
    /// long as one did.
    pub async fn look(
        self: &Arc<Self>,
        of: Asking<'_>,
        boards: &[String],
        most: Duration,
    ) -> Result<Looked, Error> {
        let ends = Instant::now() + most;
        self.knows_now(of, most).await;
        // An id begins with the second in which its board was made.
        let boards: BTreeSet<&String> = boards.iter().collect();
        let (is_one, mut cards) = (boards.len() == 1, 0);
        let (mut read, mut unread, mut last) = (Vec::new(), Vec::new(), None);
        let room = MOST_BOARDS.saturating_sub(of.follows.map_or(0, |follows| follows.boards.len()));
        self.still_waits(of, &boards);
        for &board in &boards {
            let leave = |unread: &mut Vec<_>, why: WhyUnread| {
                let name = self.state().board(board, of).map(|board| board.name.clone());
                unread.push(Unread {
                    id: board.clone(),
                    name: name.unwrap_or_default(),
                    why,
                });
            };
            if cards >= MOST_LOOKED_AT {
                leave(&mut unread, WhyUnread::NoRoom);
                continue;
            }
            if read.len() >= room.max(1) {
                leave(&mut unread, WhyUnread::TooMany);
                continue;
            }
            let done = match (self.waiting(of, board), self.failure(of, board)) {
                (Some(reading), _) => Ok(reading),
                (None, Some(trouble)) => Err(trouble),
                (None, None) => {
                    let mut coming = self.coming(of, board)?;
                    let _ = tokio::time::timeout_at(ends, coming.done.wait_for(Option::is_some)).await;
                    let done = coming.done.borrow().clone();
                    match done {
                        None => return Ok(Looked::Still(cards + coming.cards.load(Ordering::Relaxed))),
                        Some(done) => done,
                    }
                }
            };
            let reading = match done {
                Ok(reading) => reading,
                // One that does not come keeps none of the others away, and the page names it.
                Err(trouble) if !is_one && !trouble.is_of_all() => {
                    let why = match trouble {
                        Trouble::TooLarge => WhyUnread::TooLarge,
                        _ => WhyUnread::Unreadable,
                    };
                    leave(&mut unread, why);
                    last = Some(trouble);
                    continue;
                }
                Err(trouble) => {
                    self.is_told(of, &boards);
                    return Err(told(trouble));
                }
            };
            cards += reading.cards();
            read.push(reading);
        }
        {
            let mut state = self.state();
            let is_it = |kept: &&mut Kept| read.iter().any(|one| one.id == kept.reading.id);
            state
                .readings
                .iter_mut()
                .filter(is_it)
                .for_each(|one| one.is_given = true);
        }
        self.is_told(of, &boards);
        let together = Together::of(read, unread);
        together
            .map(Looked::Read)
            .ok_or_else(|| told(last.unwrap_or(Trouble::TooLarge)))
    }

    /// The page asks for these still, so what is known of the later ones by now waits for it also while an earlier one takes its time.
    fn still_waits(&self, of: Asking<'_>, boards: &BTreeSet<&String>) {
        let (mut state, now) = (self.state(), Instant::now());
        state.forget(now);
        for one in &mut state.readings {
            let is_it = one.reading.team_ref == of.team_ref && boards.contains(&one.reading.board);
            if is_it && !one.is_given && now < one.touched + FRESH {
                one.touched = now;
            }
        }
        for ((team_ref, board), (_, at)) in &mut state.failed {
            if team_ref == of.team_ref && boards.contains(board) {
                *at = now;
            }
        }
    }

    /// Why a board was not read since the page began to ask for it.
    fn failure(&self, of: Asking<'_>, board: &str) -> Option<Trouble> {
        let which = (of.team_ref.to_owned(), board.to_owned());
        self.state().failed.get(&which).map(|(trouble, _)| *trouble)
    }

    /// The page has its answer: whoever asks again has those read anew that were not read.
    fn is_told(&self, of: Asking<'_>, boards: &BTreeSet<&String>) {
        let is_theirs =
            |(team_ref, board): &(String, String)| team_ref == of.team_ref && boards.contains(board);
        self.state().failed.retain(|which, _| !is_theirs(which));
    }

    /// What was read a moment ago, after the page was told that it takes longer and before it asked again: it waits for the page for as
    /// long as that asks.
    fn waiting(&self, of: Asking<'_>, board: &str) -> Option<Arc<Reading>> {
        let (mut state, now) = (self.state(), Instant::now());
        state.board(board, of)?;
        let kept = state.readings.iter_mut().find(|one| {
            let is_theirs = one.reading.team_ref == of.team_ref && one.reading.board == board;
            is_theirs && !one.is_given && now < one.touched + FRESH
        })?;
        kept.touched = now;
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
                let (mut state, now) = (this.state(), Instant::now());
                match &read {
                    Ok(reading) => state.keep(reading, now),
                    Err(trouble) if trouble.is_of_all() => {}
                    Err(trouble) => _ = state.failed.insert(which.clone(), (*trouble, now)),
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
        let seen = self.sees(&of.1, &account).await?;
        let added = since(&self.came_to(&seen, &account).await?);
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
    pub fn together(&self, of: Asking<'_>, ids: &[String]) -> Option<Together> {
        let all: Option<Vec<_>> = ids.iter().map(|id| self.reading(of, id)).collect();
        let mut all = Together::of(all?, Vec::new())?;
        let (state, its) = (self.state(), all.source.boards.iter());
        let only_reads =
            its.filter(|its| { state.boards.iter() }.any(|board| board.id == its.id && !board.can_change));
        all.only_reads = only_reads.map(|its| its.id.clone()).collect();
        drop(state);
        Some(all)
    }

    /// The same of one.
    fn reading(&self, of: Asking<'_>, id: &str) -> Option<Arc<Reading>> {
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
