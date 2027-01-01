//! What stayed at Jira of a space that is here, for the page Jira. It is read once, after the space came and after a start.
//!
//! shortcut: what changes in the space does not come here, until Jira has a follower (work item 835), which takes the place of this.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_connect::jira::JIRA;
use brigade_connect::jira::differs::differs;
use brigade_connect::{Answers, Shown, arrive_among};
use brigade_core::Timestamp;
use tokio::sync::watch;

use super::arrivals::{Arrivals, Held, Of, Stopped};
use super::board::{Coming, Folds};
use super::follower::Standing;
use crate::engine::{AtWork, Client};
use crate::jira::Jira;

/// How often the server looks for a space that it did not read yet.
const LOOK_EVERY: Duration = Duration::from_secs(60);

pub struct With {
    pub folds: Arc<Folds>,
    pub engine: Client,
    pub arrivals: Arc<Arrivals>,
    pub jira: Arc<Jira>,
}

/// How each space stands, beside when it was brought.
#[derive(Default)]
pub struct Spaces(Mutex<HashMap<Of, (Timestamp, Standing)>>);

fn of(work: &AtWork) -> Of {
    (work.team_ref.clone(), work.board.clone())
}

impl Spaces {
    fn its(&self) -> MutexGuard<'_, HashMap<Of, (Timestamp, Standing)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How the spaces of a team stand that are here, by their ids there.
    pub fn stand(&self, team_ref: &str) -> HashMap<String, Standing> {
        let all = self.its();
        let its = all.iter().filter(|((team, _), _)| team == team_ref);
        its.map(|((_, space), (_, stands))| (space.clone(), stands.clone()))
            .collect()
    }

    /// Reads each space that is here and was not read, until the server stops.
    pub async fn run(self: Arc<Self>, with: With, mut stopping: watch::Receiver<bool>) {
        let mut every = tokio::time::interval(LOOK_EVERY);
        loop {
            tokio::select! {
                _ = every.tick() => {}
                () = with.arrivals.came(JIRA) => {}
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
            let Ok(mut all) = with.engine.here().await else {
                return;
            };
            all.retain(|work| work.tool == JIRA);
            let is_here = |it: &Of, since: Timestamp| {
                let mut all = all.iter();
                all.any(|work| of(work) == *it && work.followed.since == since)
            };
            self.its().retain(|it, (since, _)| is_here(it, *since));
            for work in all {
                let is_read = |its: &Spaces| {
                    let all = its.its();
                    all.get(&of(&work)).is_some_and(|(_, its)| its.read.is_some())
                };
                if is_read(&self) || !work.is_on || work.followed.paused.is_some() {
                    continue;
                }
                let stands = tokio::select! {
                    stands = read(&with, &work) => stands,
                    _ = stopping.wait_for(|stopping| *stopping) => return,
                };
                let stands = match stands {
                    Ok(stands) => stands,
                    Err(Stopped::Held(held)) => Standing {
                        held: Some(held),
                        ..Standing::default()
                    },
                    Err(Stopped::NotFollowed) => continue,
                };
                self.its().insert(of(&work), (work.followed.since, stands));
            }
        }
    }
}

/// Reads a space, and holds it against the team's board: what does not come of it is what the board has not.
async fn read(with: &With, work: &AtWork) -> Result<Standing, Stopped> {
    let held = |trouble| Stopped::Held(Held::By(trouble));
    let place = with.arrivals.place().await;
    let reading = with.jira.read_on(work).await.map_err(held)?;
    let past = with.jira.archive(work, None).await.map_err(held)?;
    let differs = { reading.source.boards.first() }.map(differs).unwrap_or_default();
    let read_at = reading.read_at;
    let left = Arc::new(Mutex::new((Vec::new(), Vec::new())));
    let says = Arc::clone(&left);
    let (connection, numbers) = (work.connection.clone(), work.numbers());
    let answers = Answers {
        boards: Some([work.board.clone()].into()),
        shown: Some(Shown {
            goes: work.followed.goes.clone(),
            ..Shown::default()
        }),
        ..Answers::default()
    };
    // Nothing is written by this: it asks the board as it stands.
    let looked = with
        .arrivals
        .write(&with.folds, &with.engine, (work, place), move |here, _| {
            let people = here.people();
            let here = here.here(&people, &connection, read_at, numbers);
            let arrival = arrive_among(&reading.source, &here, &answers);
            *says.lock().unwrap_or_else(PoisonError::into_inner) =
                (arrival.copies.stay().collect(), arrival.left);
            Ok(Coming::default())
        });
    looked.await?;
    let (copies, left) = std::mem::take(&mut *left.lock().unwrap_or_else(PoisonError::into_inner));
    let finished = { past.boards.into_iter() }.flat_map(|space| space.cards);
    Ok(Standing {
        read: Some(read_at),
        left,
        copies: Arc::new(copies),
        archived: Arc::new(finished.map(|issue| issue.id).collect()),
        // No label has a colour there.
        colours: Some(std::collections::BTreeMap::new()),
        closed: Some((differs.for_some, differs.hidden)),
        ..Standing::default()
    })
}
