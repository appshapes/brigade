//! Puts the cards of a board right after an owner of its team said that somebody there is somebody else here (work item 769).
//!
//! What is left to do is seen by comparing the cards with the team's people (`brigade_connect::right`), so nothing is kept of it: each
//! board is gone through once after the server started, once after it came, and again after each such word. The follower does the same
//! before it judges a card, so a change there that comes in between finds the card right.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_connect::trello::TRELLO as THERE;
use tokio::sync::{Notify, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::arrivals::{Arrivals, Far, Of, Stopped};
use super::board::{Coming, Folds};
use crate::engine::{AtWork, Client};

/// How often it is looked for a board that nobody pressed for.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How long a board is left that could not be put right, twice as long each time.
const LEFT_FIRST: Duration = Duration::from_secs(60);
const LEFT_AT_MOST: Duration = Duration::from_secs(60 * 60);

/// How a board stands.
#[derive(Clone, Copy)]
enum Went {
    /// It is gone through now, and whether it is to be once more after that.
    On {
        again: bool,
    },
    Through,
    /// It could not be, so many times, and is tried again then.
    Not(u32, Instant),
}

/// What is needed to go through a board.
#[derive(Clone)]
pub struct With {
    pub folds: Arc<Folds>,
    pub engine: Client,
    pub arrivals: Arc<Arrivals>,
}

#[derive(Default)]
pub struct Rights {
    went: Mutex<HashMap<Of, Went>>,
    wake: Notify,
}

impl Rights {
    fn went(&self) -> MutexGuard<'_, HashMap<Of, Went>> {
        self.went.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Goes through the boards of a team again.
    pub fn look(&self, team_ref: &str) {
        self.went().retain(|(team, _), went| {
            if team != team_ref {
                return true;
            }
            if let Went::On { again } = went {
                *again = true;
            }
            matches!(went, Went::On { .. })
        });
        self.wake.notify_one();
    }

    /// Puts the boards right until the server stops. One that has to wait, as at its hour's limit, holds up no other.
    pub async fn run(self: Arc<Self>, with: With, mut stopping: watch::Receiver<bool>) {
        let mut every = tokio::time::interval(LOOK_EVERY);
        let mut on = JoinSet::new();
        loop {
            tokio::select! {
                _ = every.tick() => {}
                () = self.wake.notified() => {}
                Some(_) = on.join_next() => continue,
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
            self.begin(&with, &mut on).await;
        }
    }

    /// Goes through the boards that were not gone through yet, and waits for it.
    #[cfg(test)]
    pub async fn pass(self: &Arc<Self>, with: &With) {
        let mut on = JoinSet::new();
        self.begin(with, &mut on).await;
        on.join_all().await;
    }

    /// Begins with the boards that were not gone through yet.
    async fn begin(self: &Arc<Self>, with: &With, on: &mut JoinSet<()>) {
        let Ok(all) = with.engine.here().await else { return };
        let of = |work: &AtWork| (work.team_ref.clone(), work.board.clone());
        let all: BTreeMap<Of, AtWork> = all
            .into_iter()
            .filter(|work| work.is_on)
            .map(|work| (of(&work), work))
            .collect();
        let mut went = self.went();
        went.retain(|of, went| all.contains_key(of) || matches!(went, Went::On { .. }));
        for (of, work) in all {
            let times = match went.get(&of) {
                Some(Went::On { .. } | Went::Through) => continue,
                Some(Went::Not(_, until)) if Instant::now() < *until => continue,
                Some(Went::Not(times, _)) => *times,
                None => 0,
            };
            went.insert(of.clone(), Went::On { again: false });
            let (this, with) = (Arc::clone(self), with.clone());
            on.spawn(async move {
                let written = goes_through(&with, &work).await;
                this.ended(of, times, matches!(written, Err(Stopped::Held(_))));
            });
        }
    }

    fn ended(&self, of: Of, times: u32, is_held: bool) {
        let mut went = self.went();
        if let Some(Went::On { again: true }) = went.get(&of) {
            went.remove(&of);
            self.wake.notify_one();
            return;
        }
        let then = if is_held {
            let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(times));
            Went::Not(times + 1, Instant::now() + wait.min(LEFT_AT_MOST))
        } else {
            Went::Through
        };
        went.insert(of, then);
    }
}

async fn goes_through(
    With {
        folds,
        engine,
        arrivals,
    }: &With,
    work: &AtWork,
) -> Result<(), Stopped> {
    let place = arrivals.place().await;
    let (connection, board) = (work.connection.clone(), work.board.clone());
    let written = arrivals.write(folds, engine, (work, place), move |here, at| {
        Ok(Coming {
            files: here.put_right((THERE, &connection, &board), at)?,
            items: 0,
            goes: BTreeMap::new(),
            is: Far::default(),
            goes_on: false,
            is_ours: true,
            is_past: false,
        })
    });
    written.await.map(drop)
}
