//! What was read of another tool's boards for a page. It is kept while somebody looks at it, so that what was shown is what comes, and it
//! is in memory alone.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::{Semaphore, watch};
use tokio::task::AbortHandle;
use tokio::time::Instant;

use crate::trello::{KEPT, Looked, Reading, Trouble};

/// How long a reading that came while nobody waited for it is given to whoever asks for that board next.
const FRESH: Duration = Duration::from_secs(60);

/// How many readings are kept, and how many of one team. A team has as many at once that are still being read.
const MOST_KEPT: usize = 8;
const MOST_OF_A_TEAM: usize = 2;

/// How many boards are read at once.
const READ_AT_ONCE: usize = 2;

/// A team, and what it asked for: the id of a board there, with what the owner said of it.
pub type Of = (String, String);

struct Kept {
    of: Of,
    reading: Arc<Reading>,
    /// When it was looked at last.
    touched: Instant,
    /// Whether anybody has it already.
    is_given: bool,
}

/// A board that is being read.
#[derive(Clone)]
struct Coming {
    /// How many cards there are of it already.
    cards: Arc<AtomicUsize>,
    done: watch::Receiver<Option<Result<Arc<Reading>, Trouble>>>,
    since: Instant,
    stops: AbortHandle,
}

#[derive(Default)]
struct State {
    kept: Vec<Kept>,
    coming: BTreeMap<Of, Coming>,
    /// Held by a team while a board is read for it: one at a time, so that no team has all the places.
    turns: BTreeMap<String, Arc<tokio::sync::Mutex<()>>>,
}

impl State {
    fn forget(&mut self, now: Instant) {
        self.kept.retain(|one| now < one.touched + KEPT);
        self.turns.retain(|_, turn| Arc::strong_count(turn) > 1);
    }

    fn keep(&mut self, of: &Of, reading: &Arc<Reading>, now: Instant) {
        self.forget(now);
        self.kept.push(Kept {
            of: of.clone(),
            reading: Arc::clone(reading),
            touched: now,
            is_given: false,
        });
        self.kept.sort_by_key(|one| std::cmp::Reverse(one.touched));
        let mut of_team = 0;
        self.kept.retain(|one| {
            let is_theirs = one.of.0 == of.0;
            of_team += usize::from(is_theirs);
            !is_theirs || of_team <= MOST_OF_A_TEAM
        });
        self.kept.truncate(MOST_KEPT);
    }
}

/// The readings of one tool. Whether a team may have one is for its caller to know.
pub struct Readings {
    state: Mutex<State>,
    places: Semaphore,
}

impl Default for Readings {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            places: Semaphore::new(READ_AT_ONCE),
        }
    }
}

impl Readings {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has a board read, or goes on with what is being read of it already. After `most` it says how far it is, and reads on. `read` counts the
    /// cards that have come.
    ///
    /// # Errors
    /// What `read` ended with.
    pub async fn look<F>(
        self: &Arc<Self>,
        of: Of,
        most: Duration,
        read: impl FnOnce(Arc<AtomicUsize>) -> F,
    ) -> Result<Looked<Arc<Reading>>, Trouble>
    where
        F: Future<Output = Result<Arc<Reading>, Trouble>> + Send + 'static,
    {
        if let Some(reading) = self.waiting(&of) {
            return Ok(Looked::Read(reading));
        }
        let mut coming = self.coming(of, read);
        let _ = tokio::time::timeout(most, coming.done.wait_for(Option::is_some)).await;
        let done = coming.done.borrow().clone();
        match done {
            None => Ok(Looked::Still(coming.cards.load(Ordering::Relaxed))),
            Some(Ok(reading)) => {
                let mut state = self.state();
                let kept = state.kept.iter_mut().find(|one| one.reading.id == reading.id);
                kept.into_iter().for_each(|one| one.is_given = true);
                Ok(Looked::Read(reading))
            }
            Some(Err(trouble)) => Err(trouble),
        }
    }

    /// What was read a moment ago, after the page was told that it takes longer and before it asked again.
    fn waiting(&self, of: &Of) -> Option<Arc<Reading>> {
        let (mut state, now) = (self.state(), Instant::now());
        let kept = { state.kept.iter_mut() }
            .find(|one| one.of == *of && !one.is_given && now < one.touched + FRESH)?;
        kept.is_given = true;
        Some(Arc::clone(&kept.reading))
    }

    /// The reading of a board that goes on, or a new one. One too many stops the one that the team asked for first: with each thing that an
    /// owner says of a board it is read anew, and nobody waits for the one before.
    fn coming<F>(self: &Arc<Self>, of: Of, read: impl FnOnce(Arc<AtomicUsize>) -> F) -> Coming
    where
        F: Future<Output = Result<Arc<Reading>, Trouble>> + Send + 'static,
    {
        let mut state = self.state();
        if let Some(coming) = state.coming.get(&of) {
            return coming.clone();
        }
        let theirs = state.coming.iter().filter(|(one, _)| one.0 == of.0);
        if theirs.clone().count() >= MOST_OF_A_TEAM {
            let first = theirs
                .min_by_key(|(_, one)| one.since)
                .map(|(one, _)| one.clone());
            let stopped = first.and_then(|first| state.coming.remove(&first));
            stopped.into_iter().for_each(|one| one.stops.abort());
        }
        let cards: Arc<AtomicUsize> = Arc::default();
        let turn = Arc::clone(state.turns.entry(of.0.clone()).or_default());
        let (this, read) = (Arc::clone(self), read(Arc::clone(&cards)));
        // In a task of its own, so that one that stops in the middle is not in the way for ever.
        let reading = tokio::spawn(async move {
            let _turn = turn.lock().await;
            let _place = this.places.acquire().await.map_err(|_| Trouble::Down)?;
            read.await
        });
        let (says, done) = watch::channel(None);
        let coming = Coming {
            cards: Arc::clone(&cards),
            done,
            since: Instant::now(),
            stops: reading.abort_handle(),
        };
        state.coming.insert(of.clone(), coming.clone());
        drop(state);
        let this = Arc::clone(self);
        tokio::spawn(async move {
            let read = reading.await.unwrap_or(Err(Trouble::Unread));
            {
                let mut state = this.state();
                if let Ok(reading) = &read {
                    state.keep(&of, reading, Instant::now());
                }
                // One that was stopped can have been asked for again meanwhile.
                state
                    .coming
                    .retain(|one, coming| *one != of || !Arc::ptr_eq(&coming.cards, &cards));
            }
            let id = read.as_ref().ok().map(|reading| reading.id.clone());
            let _ = says.send(Some(read));
            drop(says);
            if let Some(id) = id {
                this.let_go(&id).await;
            }
        });
        coming
    }

    /// Waits until nobody has looked at a reading for as long as it is kept, and forgets it then: nobody may ask again.
    async fn let_go(&self, id: &str) {
        loop {
            let ends = {
                let mut state = self.state();
                state.forget(Instant::now());
                let kept = state.kept.iter().find(|one| one.reading.id == id);
                kept.map(|one| one.touched + KEPT)
            };
            let Some(ends) = ends else { return };
            tokio::time::sleep_until(ends).await;
        }
    }

    /// What was read for this team, as long as it is kept: each look at it keeps it for as long again.
    pub fn reading(&self, team_ref: &str, id: &str) -> Option<Arc<Reading>> {
        let (mut state, now) = (self.state(), Instant::now());
        state.forget(now);
        let kept = state
            .kept
            .iter_mut()
            .find(|one| one.reading.id == id && one.of.0 == team_ref)?;
        kept.touched = now;
        Some(Arc::clone(&kept.reading))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use brigade_board::time::Instant as Moment;
    use brigade_connect::jira::JIRA;
    use brigade_connect::source::Source;

    use super::*;

    fn read(team_ref: &str, board: &str, id: &str) -> Arc<Reading> {
        Arc::new(Reading {
            id: id.to_owned(),
            team_ref: team_ref.to_owned(),
            board: board.to_owned(),
            source: Arc::new(Source {
                tool: JIRA,
                boards: Vec::new(),
            }),
            read_at: Moment::parse("2027-01-02T09:00:00Z").unwrap(),
            added: String::new(),
            words: BTreeSet::new(),
        })
    }

    /// Looks at a board that takes so many seconds to read.
    async fn look(readings: &Arc<Readings>, team_ref: &str, id: &str, takes: u64) -> Option<String> {
        let (of, reading) = ((team_ref.to_owned(), "1".to_owned()), read(team_ref, "1", id));
        let look = readings.look(of, Duration::from_secs(5), move |cards| async move {
            cards.store(7, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(takes)).await;
            Ok(reading)
        });
        match look.await.unwrap() {
            Looked::Read(reading) => Some(reading.id.clone()),
            Looked::Still(cards) => {
                assert_eq!(cards, 7);
                None
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_reading_goes_on_beside_whoever_asked_and_is_kept_while_somebody_looks() {
        let readings = Arc::new(Readings::default());
        // The second look goes on with the first, and the third has what came meanwhile.
        assert_eq!(look(&readings, "ferry", "a", 8).await, None);
        assert_eq!(look(&readings, "ferry", "b", 8).await.as_deref(), Some("a"));
        assert_eq!(look(&readings, "ferry", "c", 8).await, None);
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(look(&readings, "ferry", "d", 0).await.as_deref(), Some("c"));
        assert_eq!(look(&readings, "ferry", "e", 0).await.as_deref(), Some("e"));

        // A team has two, and nobody has another's.
        let has = |team: &str, id: &str| readings.reading(team, id).is_some();
        assert_eq!(
            (has("ferry", "a"), has("ferry", "c"), has("ferry", "e")),
            (false, true, true)
        );
        assert!(!has("harbour", "e"));
        tokio::time::sleep(KEPT.checked_sub(Duration::from_secs(1)).unwrap()).await;
        assert!(has("ferry", "e"));
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(!has("ferry", "c") && has("ferry", "e"));
        // Nobody asks again, and it goes all the same.
        tokio::time::sleep(KEPT + Duration::from_secs(1)).await;
        assert!(readings.state().kept.is_empty());
    }

    /// Whoever could have one read after the other for each thing they say would have all of Jira's answers.
    #[tokio::test(start_paused = true)]
    async fn a_team_has_two_at_once_and_a_third_stops_the_first() {
        let readings = Arc::new(Readings::default());
        let ended = Arc::new(AtomicUsize::new(0));
        let ask = |team: &str, said: usize| {
            let (readings, ended) = (Arc::clone(&readings), Arc::clone(&ended));
            let (of, reading) = ((team.to_owned(), said.to_string()), read(team, "1", "a"));
            tokio::spawn(async move {
                let look = readings.look(of, Duration::from_secs(60), |_| async move {
                    tokio::time::sleep(Duration::from_secs(8)).await;
                    ended.fetch_add(1, Ordering::Relaxed);
                    Ok(reading)
                });
                look.await.is_ok()
            })
        };
        let harbour = ask("harbour", 0);
        let mut all = Vec::new();
        for said in 0..50 {
            all.push(ask("ferry", said));
            tokio::time::sleep(Duration::from_millis(10)).await;
            assert!(readings.state().coming.len() <= 1 + MOST_OF_A_TEAM);
        }
        let mut came = 0;
        for one in all {
            came += usize::from(one.await.unwrap());
        }
        assert!(harbour.await.unwrap(), "another team's goes on");
        assert_eq!((came, ended.load(Ordering::Relaxed)), (2, 3));
        assert!(readings.state().coming.is_empty());
    }

    #[tokio::test]
    async fn one_that_fails_or_stops_in_the_middle_is_not_in_the_way_of_the_next() {
        let readings = Arc::new(Readings::default());
        let of = || ("ferry".to_owned(), "1".to_owned());
        let wait = Duration::from_secs(5);
        let gone = readings.look(of(), wait, |_| async { Err(Trouble::Gone) }).await;
        assert!(matches!(gone, Err(Trouble::Gone)));
        let stopped = readings
            .look(of(), wait, |_| async { panic!("in the middle") })
            .await;
        assert!(matches!(stopped, Err(Trouble::Unread)));
        assert_eq!(look(&readings, "ferry", "a", 0).await.as_deref(), Some("a"));
    }
}
