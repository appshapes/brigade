//! Has work that was made here get its card there: which work items those are and what a card says is `brigade_connect::made`'s.
//!
//! A card that was asked for and not answered for can be there. So what is being made is kept before it is asked for, and looked for before it
//! is asked for again.

use std::collections::BTreeSet;
use std::sync::Arc;

use brigade_connect::back::{Stayed, Stays};
use brigade_connect::made::{MADE_WITHIN, Making, due_new, new_card};
use brigade_connect::source::{Label, Source};
use brigade_connect::trello::writes;
use brigade_core::people::instant;
use tokio::time::Instant;

use super::super::arrivals::{Held, Stopped};
use super::{
    AT_ONCE, FAILS_UNTIL_SAID, Follower, Its, LEFT_AT_MOST, LEFT_FIRST, Moment, With, is_its_turn, may_go,
    reads,
};
use crate::engine::AtWork;
use crate::note::now;
use crate::trello::looks::What;
use crate::trello::{TRIES, Trouble};

/// A work item that is to have a card there.
pub(super) struct New {
    id: String,
    number: i64,
    /// What tells its words from others.
    words: u64,
}

impl New {
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn number(&self) -> i64 {
        self.number
    }
}

/// The board there with its lists and people as they are now, and all its labels with their ids.
type There = (Arc<Source>, Arc<Vec<(String, Label)>>);

/// What came of asking for one card.
enum Came {
    /// It is there, and this is its id where Trello said it.
    Made(Option<String>),
    Stays(Stayed),
    /// The work item is to have none by now.
    NotDue,
    /// Whether it is there is not known.
    Unknown,
    /// It may not go any more.
    Stopped,
}

/// Since when what is made here goes there too.
fn new_work(work: &AtWork) -> Option<Moment> {
    work.followed.new_work.as_ref().map(|new| instant(new.since))
}

impl Follower {
    /// The work items that are to have a card there, the lowest number first; none that was refused one as it is.
    pub(super) async fn news(&self, with: &With, work: &AtWork) -> Result<Vec<New>, Stopped> {
        if work.followed.writes.is_none() {
            return Ok(Vec::new());
        }
        let went = self.at(with, work, |its| its.kept.went.clone());
        let since = new_work(work);
        let read = reads(with, work, went, move |board, back| {
            let making = back.went.making.keys();
            let has_one = |id: &&String| board.item(id).is_some_and(|item| item.elsewhere.is_some());
            let known: BTreeSet<String> = making.filter(has_one).cloned().collect();
            (due_new(board, back, since), known)
        });
        let (all, known) = read.await?;
        // As after a stop between what the board says and what is kept beside it.
        if !known.is_empty() {
            self.remembers(with, work, |went| went.making.retain(|id, _| !known.contains(id)))
                .await;
        }
        let all = all
            .into_iter()
            .map(|(id, number, words)| New { id, number, words });
        Ok(all.collect())
    }

    /// Has them get their cards, some at a time. False when something is left for the next time.
    pub(super) async fn makes(&self, with: &With, work: &AtWork, new: Vec<New>) -> Result<bool, Stopped> {
        let (is_left, is_alone, barred) = self.at(with, work, |its| {
            let is_alone = its.until.is_some_and(|until| Instant::now() < until);
            (!its.kept.went.making.is_empty(), is_alone, its.barred)
        });
        if new.is_empty() && !is_left {
            return Ok(true);
        }
        if is_alone || !is_its_turn(work) {
            return Ok(false);
        }
        if let Some((until, _)) = barred
            && (Instant::now() < until || self.is_barred(with, work).await)
        {
            return Ok(false);
        }
        let new = match is_left {
            true if !self.finds(with, work).await? => return Ok(false),
            // One that is known not to be there by now can be asked for again.
            true => self.news(with, work).await?,
            false => new,
        };
        let all = new.len();
        let new: Vec<New> = self.at(with, work, |its| {
            let is_due = |new: &New| {
                its.failing
                    .get(&new.id)
                    .is_none_or(|(_, until)| *until <= Instant::now())
                    && its.unmade.get(&new.id) != Some(&new.words)
            };
            new.into_iter().filter(is_due).collect()
        });
        // What was refused as it is waits for nothing but a change of it.
        let refused = self.at(with, work, |its| its.unmade.len());
        let mut is_all = new.len() + refused >= all;
        for some in new.chunks(AT_ONCE) {
            match self.makes_some(with, work, some).await? {
                None => return Ok(false),
                Some(is_whole) => is_all &= is_whole,
            }
        }
        Ok(is_all)
    }

    /// Looks for the cards that were asked for and that no work item knows of. Whether each was found, or is known not to be there.
    async fn finds(&self, with: &With, work: &AtWork) -> Result<bool, Stopped> {
        let begun = instant(now());
        let making = self.at(with, work, |its| its.kept.went.making.clone());
        let named = making.values().filter_map(|one| one.card.as_ref());
        let named: BTreeSet<String> = named.map(|made| made.id.clone()).collect();
        let is_unknown = making.values().any(|one| one.card.is_none());
        let kinds = [(!named.is_empty(), Some(named)), (is_unknown, None)];
        for (_, cards) in kinds.into_iter().filter(|(is, _)| *is) {
            let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
                return Ok(false);
            };
            let what = match cards {
                Some(cards) => What::Cards(cards, rows),
                None => What::Changed(rows),
            };
            if self.looks(with, work, what, (None, true)).await?.is_none() {
                return Ok(false);
            }
        }
        // One that is not there so long after it was asked for does not come any more.
        let is_over = |one: &Making| one.card.is_none() && one.at.seconds + MADE_WITHIN < begun.seconds;
        self.remembers(with, work, |went| went.making.retain(|_, one| !is_over(one)))
            .await;
        Ok(self.at(with, work, |its| its.kept.went.making.is_empty()))
    }

    /// Makes the cards of some, and has the board know them. Whether all of them are there or need nothing; none when nothing more may go
    /// now.
    async fn makes_some(&self, with: &With, work: &AtWork, some: &[New]) -> Result<Option<bool>, Stopped> {
        let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
            return Ok(None);
        };
        // For the lists, the labels and the people as they are now.
        let what = What::Cards(BTreeSet::new(), rows);
        let Some(look) = self.looks(with, work, what, (None, false)).await? else {
            return Ok(None);
        };
        let there = (Arc::clone(&look.source), Arc::new(look.labels()));
        let (mut placed, mut made) = (Vec::new(), BTreeSet::new());
        let mut then = Ok(Some(true));
        for new in some {
            let came = match self.makes_one(with, work, new, &there, &mut placed).await {
                Ok(came) => came,
                Err(why) => {
                    then = Err(why);
                    break;
                }
            };
            match came {
                Came::Made(card) => {
                    if card.is_none() {
                        then = Ok(Some(false));
                    }
                    made.extend(card);
                    self.at(with, work, |its| {
                        its.failing.remove(&new.id);
                        its.stands.stays.retain(|one| one.number != new.number);
                    });
                }
                Came::NotDue => {}
                Came::Stays(stays) => self.at(with, work, |its| {
                    its.unmade.insert(new.id.clone(), new.words);
                    its.stays_here(stays);
                }),
                Came::Stopped => {
                    then = Ok(None);
                    break;
                }
                // The next minute looks for it, and the others come before it is asked for again.
                Came::Unknown => {
                    self.at(with, work, |its| its.fails_for(new));
                    then = Ok(None);
                    break;
                }
            }
        }
        if !made.is_empty()
            && let Some(rows) = self.at(with, work, |its| its.rows.clone())
        {
            let looked = self
                .looks(with, work, What::Cards(made, rows), (None, true))
                .await;
            // What stopped it before is the reason of both.
            if then.is_ok() {
                looked?;
            }
        }
        then
    }

    /// Asks for one card, at its turn. That it may be, and what it says, is read right before, and again when Trello wanted a pause.
    async fn makes_one(
        &self,
        with: &With,
        work: &AtWork,
        new: &New,
        (source, labels): &There,
        placed: &mut Vec<(String, String, f64)>,
    ) -> Result<Came, Stopped> {
        let stays = |why, field| {
            let number = new.number;
            Came::Stays(Stayed { number, why, field })
        };
        for tries in 1.. {
            with.trello.turn().await;
            let Some(work) = may_go(with, work).await? else {
                return Ok(Came::Stopped);
            };
            let (at, since) = (instant(now()), new_work(&work));
            let went = self.at(with, &work, |its| its.kept.went.clone());
            let of = (
                new.id.clone(),
                Arc::clone(source),
                Arc::clone(labels),
                placed.clone(),
            );
            let read = reads(with, &work, went, move |board, back| {
                let (id, source, labels, placed) = &of;
                let there = source.boards.first()?;
                new_card(board, (back, since), (there, labels), id, placed)
            });
            let (card, making) = match read.await? {
                None => return Ok(Came::NotDue),
                Some(Err((why, field))) => return Ok(stays(why, field)),
                Some(Ok(card)) => card,
            };
            let Some(write) = writes::makes(&card) else {
                return Ok(stays(Stays::Refused, None));
            };
            let making = Making { at, ..making };
            self.remembers(with, &work, |went| {
                went.making.insert(new.id.clone(), making.clone());
            })
            .await;
            let trouble = match with.trello.makes(&write).await {
                Ok(made) => {
                    let id = made.as_ref().map(|made| made.id.clone());
                    let card_there = Making { card: made, ..making };
                    self.remembers(with, &work, |went| {
                        went.making.insert(new.id.clone(), card_there);
                    })
                    .await;
                    placed.push((new.id.clone(), card.list, card.place));
                    return Ok(Came::Made(id));
                }
                Err(trouble) => trouble,
            };
            if !matches!(
                trouble,
                Trouble::Busy | Trouble::NotTaken | Trouble::Gone | Trouble::Refused
            ) {
                return Ok(Came::Unknown);
            }
            // It said that it did not make it.
            self.remembers(with, &work, |went| drop(went.making.remove(&new.id)))
                .await;
            match trouble {
                Trouble::Busy if tries < TRIES => {}
                Trouble::Busy => return Err(Stopped::Held(Held::By(trouble))),
                _ if self.is_barred(with, &work).await => return Ok(Came::Stopped),
                Trouble::Refused => return Err(Stopped::Held(Held::By(trouble))),
                _ => return Ok(stays(Stays::Refused, None)),
            }
        }
        Ok(Came::Stopped)
    }
}

impl Its {
    /// Says of a work item why it gets no card.
    fn stays_here(&mut self, stays: Stayed) {
        let all = &mut self.stands.stays;
        all.retain(|one| one.number != stays.number);
        all.push(stays);
        all.sort();
    }

    /// No answer came for a card. It is left alone for longer each time, and its work item says so once that is no chance any more.
    fn fails_for(&mut self, new: &New) {
        let had = self.failing.get(&new.id).map_or(0, |(times, _)| *times);
        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(had));
        let until = Instant::now() + wait.min(LEFT_AT_MOST);
        self.failing.insert(new.id.clone(), (had + 1, until));
        if had + 1 >= FAILS_UNTIL_SAID {
            let (number, why, field) = (new.number, Stays::Refused, None);
            self.stays_here(Stayed { number, why, field });
        }
    }
}
