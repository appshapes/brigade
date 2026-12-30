//! What the server does by itself for the boards of another tool that teams follow: it brings one here, or lets it go.
//!
//! The engine's state says which boards those are and how far each is, so a server that ended goes on with them when it is
//! started again. What is on the board already says itself which card it is from, so nothing comes twice, wherever the server
//! stopped.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::write::Refused;
use brigade_connect::trello::TRELLO as THERE;
use brigade_connect::{Answers, Arrival, arrive_among, let_go, settled};
use brigade_core::connections::Stage;
use brigade_core::error::{Code, Error};
use serde::Serialize;
use tokio::sync::{Notify, watch};

use super::board::{Carrying, Coming, Folds, Looking};
use crate::engine::{AtWork, Client, ConnectionAsk};
use crate::note::note;
use crate::trello::Reading;

/// How often the server looks whether there is something to do that nobody pressed for, which is what a stop left and what did
/// not go before.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How many boards are worked on at once.
const AT_ONCE: usize = 4;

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

/// What the page that brought a board had: it is as it was shown there then, whatever is so by now.
struct Given {
    reading: Arc<Reading>,
    answers: Answers,
}

/// What the server is doing for the boards of other tools.
#[derive(Default)]
pub struct Arrivals {
    given: Mutex<HashMap<Of, Given>>,
    far: Mutex<HashMap<Of, Far>>,
    /// The boards that are worked on now.
    busy: Mutex<HashSet<Of>>,
    wake: Notify,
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
    /// The board, or none where it cannot be read now.
    fn read(&self, of: &AtWork) -> impl Future<Output = Option<Arc<Reading>>> + Send;
}

impl Arrivals {
    /// Takes what a page had for a board that is on its way from now on, and begins with it.
    pub fn begin(&self, of: Of, reading: Arc<Reading>, answers: Answers) {
        held(&self.given).insert(of, Given { reading, answers });
        self.wake.notify_one();
    }

    /// Goes to work on what the engine says that there is to do.
    pub fn look(&self) {
        self.wake.notify_one();
    }

    /// How far the boards of a team are that are on their way, by their ids there.
    pub fn far(&self, team_ref: &str) -> HashMap<String, Far> {
        let far = held(&self.far);
        let its = far.iter().filter(|((team, _), _)| team == team_ref);
        its.map(|((_, board), far)| (board.clone(), *far)).collect()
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
            for work in all {
                let of = (work.team_ref.clone(), work.board.clone());
                {
                    let mut busy = held(&self.busy);
                    if busy.len() >= AT_ONCE || !busy.insert(of.clone()) {
                        continue;
                    }
                }
                let (this, folds) = (Arc::clone(&self), Arc::clone(&folds));
                let (engine, reads, mut stopping) = (engine.clone(), Arc::clone(&reads), stopping.clone());
                tokio::spawn(async move {
                    let busy = Busy(&this, of.clone());
                    let done = tokio::select! {
                        done = this.work(&folds, &engine, reads.as_ref(), &work) => done,
                        _ = stopping.wait_for(|stopping| *stopping) => return,
                    };
                    held(&this.far).remove(&of);
                    drop(busy);
                    match done {
                        // One that was let go of meanwhile, or turned off, is no trouble. The server looks for that at the next
                        // turn, and for a board that waits because so many were worked on.
                        Err(error) if error.code != Code::NotFound => note(&format!(
                            "a board of another tool is not all here yet, and the server goes on with it: {}",
                            error.message
                        )),
                        _ => this.wake.notify_one(),
                    }
                });
            }
        }
    }

    /// Does what one board waits for, to its end.
    async fn work(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        work: &AtWork,
    ) -> Result<(), Error> {
        let goes = match work.followed.is {
            Stage::Here => return Ok(()),
            Stage::Leaving => {
                held(&self.given).remove(&(work.team_ref.clone(), work.board.clone()));
                let (connection, board) = (work.connection.clone(), work.board.clone());
                self.write(folds, engine, work, move |here, at| {
                    let files = let_go(&here.board, (THERE, &connection, &board), at)?;
                    Ok(Coming {
                        files,
                        goes: BTreeMap::new(),
                        is: Far::default(),
                    })
                })
                .await?
            }
            Stage::Arriving => self.arrives(folds, engine, reads, work).await?,
        };
        let done = ConnectionAsk::Done(
            work.team_ref.clone(),
            work.connection.clone(),
            work.board.clone(),
            work.followed.is,
            goes,
        );
        engine.connection(done).await.map(drop)
    }

    async fn arrives(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        work: &AtWork,
    ) -> Result<BTreeMap<String, String>, Error> {
        let of = (work.team_ref.clone(), work.board.clone());
        let given = held(&self.given).remove(&of);
        let (reading, answers) = match given {
            Some(Given { reading, answers }) => (reading, Some(answers)),
            None => {
                let reading = reads.read(work).await;
                let reading =
                    reading.ok_or_else(|| Error::unavailable("the board could not be read there"))?;
                (reading, None)
            }
        };
        let (connection, board, followed) =
            (work.connection.clone(), work.board.clone(), work.followed.clone());
        // Where each list went, by the pass that wrote the lists.
        let went = Arc::new(Mutex::new(followed.goes.clone()));
        self.write(folds, engine, work, move |here, _| {
            let mut went = held(&went);
            let mut lists = settled(&went, &here.board);
            // What the owner said is so until the lists are there, and from then on what is there.
            let is_there = went
                .values()
                .all(|key| here.board.lists.current.iter().any(|list| list.key == *key));
            if let Some(answers) = answers.as_ref().filter(|_| !is_there) {
                lists.clone_from(&answers.lists);
            }
            let answers = Answers {
                boards: Some([board.clone()].into()),
                lists,
                people: BTreeMap::new(),
            };
            let people = here.people();
            let arrival: Arrival = arrive_among(
                &reading.source,
                &here.here(&people, &connection, reading.read_at),
                &answers,
            );
            *went = arrival.goes();
            let by = here.board.people.now(&followed.by);
            let by = by.map_or(("", ""), |person| (person.name.as_str(), person.id.as_str()));
            let files = if by.0.is_empty() {
                arrival.files(&here.board)
            } else {
                arrival.files_by(&here.board, by)
            }?;
            let new = arrival.cards.iter().filter(|card| card.item.is_none()).count();
            let of = arrival.cards.len();
            Ok(Coming {
                files,
                goes: went.clone(),
                is: Far { cards: of - new, of },
            })
        })
        .await
    }

    /// Writes what `made` makes of the team's board as it stands, a step at a time, and makes it anew each time that the
    /// board went on under it. What was written is not made again.
    async fn write(
        &self,
        folds: &Folds,
        engine: &Client,
        work: &AtWork,
        made: impl Fn(&Looking, brigade_board::time::Instant) -> Result<Coming, Refused> + Send + Sync + 'static,
    ) -> Result<BTreeMap<String, String>, Error> {
        let of = (work.team_ref.clone(), work.board.clone());
        let made = Arc::new(made);
        let mut between = 0;
        for _ in 0..PASSES {
            let made = Arc::clone(&made);
            let carrying = Carrying {
                of: work,
                is_alone: between >= POLITE,
                far: &|far| {
                    held(&self.far).insert(of.clone(), far);
                },
            };
            match folds
                .carry(engine, carrying, move |here, at| made(here, at))
                .await
            {
                Ok((Some(goes), _)) => return Ok(goes),
                Ok((None, wrote)) => between = if wrote { 0 } else { between + 1 },
                Err(error) => match error.retry_after_ms {
                    Some(wait) => tokio::time::sleep(Duration::from_millis(wait)).await,
                    None => return Err(error),
                },
            }
        }
        Err(Error::unavailable("the board changed again and again"))
    }
}
