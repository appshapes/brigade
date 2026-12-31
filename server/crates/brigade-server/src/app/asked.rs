//! The one card that the server asks Trello for, and those that it had an answer for (work item 762, ADR 0132).
//!
//! Trello takes no name of ours for a request, so after an answer that was lost only its own account's acts say which card came of it. That is
//! told by one thing: it is the only card that the account made and that no answer was had for. So one card is asked for at a time, over all
//! teams and boards, and none before the one before it is settled. What is asked for is written down before it is asked, with all that its
//! work item has to know of its card, and so is each card that an answer came for.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::made::Making;
use brigade_connect::trello::made_at;
use serde::{Deserialize, Serialize};
use tokio::sync::OwnedMutexGuard;
use tokio::time::Instant;

use super::kept::{read, write};

/// The file. No board's has such a name.
const FILE: &str = "asked.json";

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
    /// When it was asked for, by Trello's clock.
    pub there: Moment,
    /// What the card says of the work item. It has no card of its own yet.
    pub making: Making,
}

/// A work item of which nobody can say whether it has a card. It gets none before somebody says so.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unclear {
    pub team_ref: String,
    pub item: String,
    /// The name of the board that was asked.
    pub on: String,
    /// Whether that was said, and what the last word of where the work item goes was then: another one is somebody's who knew.
    pub is_told: bool,
    pub word: Option<Moment>,
}

/// What is written down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub open: Option<Open>,
    /// The cards that an answer was had for, or that were there when another was settled, by their ids.
    pub known: BTreeSet<String>,
    pub unclear: Vec<Unclear>,
}

impl Asked {
    /// Whether a work item gets no card until somebody says so. `word`: the last of where it goes.
    pub fn is_unclear(&self, team_ref: &str, item: &str, word: Option<Moment>) -> Option<&Unclear> {
        let mut unclear = self.unclear.iter();
        let is_it = |one: &&Unclear| one.team_ref == team_ref && one.item == item;
        unclear.find(is_it).filter(|one| !one.is_told || one.word == word)
    }

    /// What was asked for is settled: these are the cards that were there then.
    pub fn is_settled(&mut self, seen: BTreeSet<String>, is_unclear: bool) {
        self.known.extend(seen);
        if let Some(open) = self.open.take().filter(|_| is_unclear) {
            self.unclear.push(Unclear {
                team_ref: open.team_ref,
                item: open.item,
                on: open.name,
                is_told: false,
                word: None,
            });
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
        let state = State {
            asked: read(&path).unwrap_or_default(),
            is_lost: true,
            lost_at: None,
        };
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
        state.is_lost && state.asked.open.is_some()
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

    /// Writes down what is about to be asked for. Where that cannot be written, nothing may be asked.
    ///
    /// # Errors
    /// A sentence without a word of the board.
    pub fn begins(&self, open: Open) -> Result<(), String> {
        let mut state = self.state();
        let mut then = state.asked.clone();
        let since = open.there.seconds - REMEMBERED;
        then.known
            .retain(|card| made_at(card).is_some_and(|at| at.seconds >= since));
        then.unclear
            .retain(|one| (&one.team_ref, &one.item) != (&open.team_ref, &open.item));
        then.open = Some(open);
        write(&self.path, &then)?;
        *state = State {
            asked: then,
            is_lost: false,
            lost_at: None,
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
        let had = state.asked.clone();
        does(&mut state.asked);
        if state.asked == had {
            return Ok(());
        }
        write(&self.path, &state.asked)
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
