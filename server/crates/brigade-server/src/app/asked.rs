//! The one card that the server asks Trello for, and those that it had an answer for (work item 762, ADR 0132).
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
use brigade_connect::made::Making;
use brigade_connect::trello::made_at;
use serde::{Deserialize, Serialize};
use tokio::sync::OwnedMutexGuard;
use tokio::time::Instant;

use super::kept::{whole, write};
use crate::note::note;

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
    /// The name of the board that was asked, and when, by Trello's clock: whoever has a card made says which request that is over.
    pub on: String,
    pub there: Moment,
}

/// The work item that a card was made for, until it knows that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Whose {
    pub team_ref: String,
    pub item: String,
    pub on: String,
}

/// What came of a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    /// There is no card.
    None,
    /// This one, by its id.
    Is(String),
    /// Nobody can say it.
    Unclear,
}

/// What is written down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub open: Option<Open>,
    /// The cards that an answer was had for, or that were there when another was settled, by their ids: each with its work item while that does
    /// not know it, so that this is not forgotten with the file of its board.
    pub known: BTreeMap<String, Option<Whose>>,
    pub unclear: Vec<Unclear>,
}

impl Asked {
    /// Whether a work item gets no card until somebody says so.
    pub fn is_unclear(&self, team_ref: &str, item: &str) -> Option<&Unclear> {
        let mut unclear = self.unclear.iter();
        unclear.find(|one| one.team_ref == team_ref && one.item == item)
    }

    /// The card that was made for a work item which does not know it yet.
    pub fn made_for(&self, team_ref: &str, item: &str) -> Option<&String> {
        let is_its = |whose: &Whose| whose.team_ref == team_ref && whose.item == item;
        let mut known = self.known.iter();
        known.find_map(|(card, whose)| whose.as_ref().is_some_and(is_its).then_some(card))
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
            Then::Is(card) => {
                let whose = Whose {
                    team_ref: open.team_ref,
                    item: open.item,
                    on: open.name,
                };
                self.known.insert(card, Some(whose));
            }
            Then::Unclear => self.unclear.push(Unclear {
                team_ref: open.team_ref,
                item: open.item,
                on: open.name,
                there: open.there,
            }),
        }
    }

    /// The card of a work item is not its own after all: the file of its board was lost before it was told, or another work item has it.
    pub fn is_forgotten(&mut self, card: &str) {
        let Some(whose) = self.known.get_mut(card).and_then(Option::take) else {
            return;
        };
        self.unclear.push(Unclear {
            team_ref: whose.team_ref,
            item: whose.item,
            on: whose.on,
            there: made_at(card).unwrap_or_default(),
        });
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
    /// The file is there and cannot be read, so nobody knows what is in it: for this reason.
    unread: Option<String>,
}

impl State {
    /// As after a start: whatever is open, no answer comes for it any more, and whatever comes of it can still be on its way.
    /// `said`: the reason that the log has already why the file cannot be read.
    fn start(path: &Path, said: Option<&String>) -> Self {
        let read = whole(path);
        let unread = read.as_ref().err().map(ToString::to_string);
        if let Some(error) = unread.as_ref().filter(|error| Some(*error) != said) {
            note(&format!(
                "the server cannot read what it wrote down of the cards that it asked Trello for, and makes none until it can: {FILE}: {error}"
            ));
        }
        Self {
            unread,
            asked: read.unwrap_or_default().unwrap_or_default(),
            is_lost: true,
            lost_at: Some(Instant::now()),
            ..Self::default()
        }
    }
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
        state.is_lost && (state.asked.open.is_some() || state.unread.is_some())
    }

    /// Whether nobody knows what was asked for, because the file cannot be read. It is tried again.
    pub fn is_unread(&self) -> bool {
        let mut state = self.state();
        if state.unread.is_some() {
            *state = State::start(&self.path, state.unread.as_ref());
        }
        state.unread.is_some()
    }

    /// What a board says nothing of: the cards that can be what is asked for.
    pub fn awaited(&self, cards: BTreeSet<String>) -> Awaited {
        let state = self.state();
        let open = state.asked.open.as_ref().map(|open| open.there);
        Awaited {
            // Where it is not known what is open, it can be any.
            since: state.unread.is_some().then(Moment::default).or(open),
            known: state.asked.known_cards(),
            cards,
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
        let mut then = state.asked.clone();
        let since = open.there.seconds - REMEMBERED;
        then.known
            .retain(|card, whose| whose.is_some() || made_at(card).is_some_and(|at| at.seconds >= since));
        then.open = Some(open);
        write(&self.path, &then)?;
        *state = State {
            asked: then,
            ..State::default()
        };
        Ok(())
    }

    /// Changes what is known, and writes it down. It is so here, too, where it cannot be written: after a stop the file has something open
    /// that is settled again.
    ///
    /// # Errors
    /// A sentence without a word of the board.
    pub fn changes(&self, does: impl FnOnce(&mut Asked)) -> Result<(), String> {
        let mut state = self.state();
        if state.unread.is_some() {
            return Err(UNREAD.to_owned());
        }
        let had = state.asked.clone();
        does(&mut state.asked);
        if state.asked == had {
            return Ok(());
        }
        write(&self.path, &state.asked)
    }

    /// So many seconds pass here.
    #[cfg(test)]
    pub fn time_goes_by(&self, time: Duration) {
        let mut state = self.state();
        state.lost_at = state.lost_at.and_then(|at| at.checked_sub(time));
        state.unsaid_at = state.unsaid_at.and_then(|at| at.checked_sub(time));
    }

    /// So many seconds pass for what is asked for.
    #[cfg(test)]
    pub fn goes_by(&self, seconds: i64) {
        let mut state = self.state();
        if let Some(open) = &mut state.asked.open {
            open.there.seconds -= seconds;
            open.making.at.seconds -= seconds;
        }
        let time = Duration::from_secs(u64::try_from(seconds).unwrap_or(0));
        state.lost_at = state.lost_at.and_then(|at| at.checked_sub(time));
    }
}
