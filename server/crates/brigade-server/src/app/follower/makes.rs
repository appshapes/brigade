//! Has work that was made here get its card there: which work items those are and what a card says is `brigade_connect::made`'s.
//!
//! A card that was asked for and not answered for can be there. So what is being made is kept before it is asked for, and looked for before it
//! is asked for again. Only one board of a team makes the card of one work item at a time, and the work item is read after that is settled.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use brigade_connect::back::{Stayed, Stays, Went};
use brigade_connect::made::{MADE_WITHIN, Making, due_new, is_full, is_still_due, known_by_now, new_card};
use brigade_connect::source::{Label, Source};
use brigade_connect::trello::writes;
use brigade_core::people::instant;
use tokio::time::Instant;

use super::super::arrivals::{Held, Stopped};
use super::{
    AT_ONCE, FAILS_UNTIL_SAID, Follower, Its, LEFT_AT_MOST, LEFT_FIRST, Moment, Of, With, held, is_its_turn,
    may_go, of, reads,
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
    /// Another board of the team is making one for it: once that is settled, the work item says whether it still wants this one.
    Elsewhere,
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
            let full = making.filter(|id| board.item(id).is_some_and(is_full));
            let full = full.cloned().collect();
            (due_new(board, back, since), known_by_now(board, back), full)
        });
        let (all, (known, stay), full) = read.await?;
        self.at(with, work, |its| its.full = full);
        // As after a stop between what the board says and what is kept beside it.
        if !known.is_empty() {
            self.remembers(with, work, |went| {
                went.making.retain(|id, _| !known.contains(id));
                went.notes.extend(&stay);
            })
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
            (its.waits_for_a_card(), is_alone, its.barred)
        });
        if new.is_empty() && !is_left {
            return Ok(true);
        }
        if is_alone || !is_its_turn(work) {
            return Ok(false);
        }
        // Before anything else, because another board can wait for what came of it.
        let is_found = !is_left || self.finds(with, work).await?;
        if let Some((until, _)) = barred
            && (Instant::now() < until || self.is_barred(with, work).await)
        {
            return Ok(false);
        }
        let new = match is_left {
            true if !is_found => return Ok(false),
            // One that is known not to be there by now can be asked for again.
            true => self.news(with, work).await?,
            false => new,
        };
        let (new, others) = self.are_free(with, work, new).await?;
        let (new, later): (Vec<New>, Vec<New>) = self.at(with, work, |its| {
            // What was refused as it is waits for nothing but a change of it.
            let new = { new.into_iter() }.filter(|new| its.unmade.get(&new.id) != Some(&new.words));
            new.partition(|new| {
                let failing = its.failing.get(&new.id);
                failing.is_none_or(|(_, until)| *until <= Instant::now())
            })
        });
        let mut is_all = later.is_empty() && !others;
        for some in new.chunks(AT_ONCE) {
            match self.makes_some(with, work, some).await? {
                None => return Ok(false),
                Some(is_whole) => is_all &= is_whole,
            }
        }
        Ok(is_all)
    }

    /// Where nothing may go now, what came of the cards that were asked for before is looked for all the same: that only reads there.
    pub(super) async fn finds_asked(&self, with: &With, work: &AtWork) -> Result<(), Stopped> {
        let is_to = self.at(with, work, |its| {
            its.waits_for_a_card() && its.until.is_none_or(|until| until <= Instant::now())
        });
        if is_to && is_its_turn(work) {
            self.finds(with, work).await?;
        }
        Ok(())
    }

    /// Looks for the cards that were asked for and that no work item knows of. Whether each was found, or is known not to be there.
    async fn finds(&self, with: &With, work: &AtWork) -> Result<bool, Stopped> {
        let begun = instant(now());
        let making = |its: &mut Its| its.kept.went.making.clone();
        // What was not answered for comes first: the history can say which card it is, and that one is asked for by itself then.
        for is_named in [false, true] {
            let making = self.at(with, work, making);
            let named = making.values().filter_map(|one| one.card.as_ref());
            let named: BTreeSet<String> = named.map(|made| made.id.clone()).collect();
            let is_there = if is_named {
                !named.is_empty()
            } else {
                making.values().any(|one| one.card.is_none())
            };
            if !is_there {
                continue;
            }
            let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
                return Ok(false);
            };
            let what = if is_named {
                What::Cards(named, rows)
            } else {
                What::Changed(rows)
            };
            if self.looks(with, work, what, (None, true)).await?.is_none() {
                return Ok(false);
            }
        }
        // One that is not there so long after it was asked for does not come any more.
        let is_over = |one: &Making| one.card.is_none() && one.at.seconds + MADE_WITHIN < begun.seconds;
        self.remembers(with, work, |went| went.making.retain(|_, one| !is_over(one)))
            .await;
        Ok(!self.at(with, work, |its| its.waits_for_a_card()))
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
                Came::Elsewhere => then = Ok(Some(false)),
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
            Came::Stays(Stayed::new(number, why, field))
        };
        for tries in 1.. {
            with.trello.turn().await;
            let Some(work) = may_go(with, work).await? else {
                return Ok(Came::Stopped);
            };
            let (at, since, its_board) = (instant(now()), new_work(&work), of(&work));
            let went = self.at(with, &work, |its| its.kept.went.clone());
            // Before the work item is read: a card that another board made for it is known then.
            if !self.begins(with, &work, &new.id, at).await? {
                return Ok(Came::Elsewhere);
            }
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
            let not_made = |went: &mut Went| drop(went.making.remove(&new.id));
            let read = match read.await {
                Ok(read) => read,
                Err(why) => {
                    self.remembers(with, &work, not_made).await;
                    return Err(why);
                }
            };
            let write = match &read {
                Some(Ok((card, _))) => writes::makes(card),
                _ => None,
            };
            let (Some(Ok((card, making))), Some(write)) = (&read, write) else {
                self.remembers(with, &work, not_made).await;
                return Ok(match read {
                    None => Came::NotDue,
                    Some(Err((why, field))) => stays(why, field),
                    Some(Ok(_)) => stays(Stays::Refused, None),
                });
            };
            let making = Making { at, ..making.clone() };
            let is_kept = self.remembers(with, &work, |went| {
                went.making.insert(new.id.clone(), making.clone());
            });
            if !is_kept.await {
                // After a stop nobody would know that it was asked for.
                self.remembers(with, &work, not_made).await;
                return Err(Stopped::Held(Held::Fault));
            }
            // It can have been taken back while all of that was read and written down. From here on whoever lets go of the board waits.
            let asks = with.arrivals.asks(&its_board).await;
            let (id, went) = (new.id.clone(), self.at(with, &work, |its| its.kept.went.clone()));
            let is_so = async {
                let is_so = may_go(with, &work).await?;
                if is_so.is_none_or(|now| new_work(&now) != since) {
                    return Ok(Some(Came::Stopped));
                }
                let is_due = reads(with, &work, went, move |board, back| {
                    is_still_due(board, back, since, &id)
                });
                Ok(if is_due.await? { None } else { Some(Came::NotDue) })
            };
            match is_so.await {
                Ok(None) => {}
                is_not => {
                    self.remembers(with, &work, not_made).await;
                    return is_not.map(|came| came.unwrap_or(Came::Stopped));
                }
            }
            let answer = with.trello.makes(&write).await;
            let trouble = match answer {
                Ok(made) => {
                    let id = made.as_ref().map(|made| made.id.clone());
                    let card_there = Making { card: made, ..making };
                    let is_kept = self.remembers(with, &work, |went| {
                        went.making.insert(new.id.clone(), card_there);
                    });
                    if !is_kept.await {
                        // Whoever lets go of the board reads it there.
                        self.remembers(with, &work, |_| {}).await;
                    }
                    drop(asks);
                    placed.push((new.id.clone(), card.list.clone(), card.place));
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
            self.remembers(with, &work, not_made).await;
            drop(asks);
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

    /// Those of which no other board of the team was asked for a card that can be there, and whether there are others. They say so until that is
    /// settled, and nothing is asked of the tool for them.
    async fn are_free(&self, with: &With, work: &AtWork, new: Vec<New>) -> Result<(Vec<New>, bool), Stopped> {
        if new.is_empty() {
            return Ok((new, false));
        }
        // One that is let go of has its card told to its work item yet.
        let all = with.engine.followed().await?;
        let mut elsewhere = BTreeMap::new();
        for other in all
            .iter()
            .filter(|other| other.team_ref == work.team_ref && of(other) != of(work))
        {
            let making = held(&self.its)
                .get(&of(other))
                .map(|its| its.kept.went.making.clone());
            let making =
                making.unwrap_or_else(|| with.disk.kept(&other.connection, &other.board).went.making);
            let (name, is_paused) = (&other.followed.name, other.followed.paused.is_some());
            elsewhere.extend(making.into_keys().map(|id| (id, (name.clone(), is_paused))));
        }
        let (others, new): (Vec<New>, Vec<New>) =
            new.into_iter().partition(|new| elsewhere.contains_key(&new.id));
        self.at(with, work, |its| {
            let is_free = |stays: &Stayed| new.iter().any(|new| new.number == stays.number);
            let all = &mut its.stands.stays;
            all.retain(|one| !(one.why == Stays::OnAnother && is_free(one)));
            for new in &others {
                let (on, is_paused) = elsewhere.get(&new.id).cloned().unzip();
                its.stays_here(Stayed {
                    on,
                    is_paused: is_paused.unwrap_or_default(),
                    ..Stayed::new(new.number, Stays::OnAnother, None)
                });
            }
        });
        Ok((new, !others.is_empty()))
    }

    /// Takes the making of a work item's card for one board. False where another board of the team has it.
    async fn begins(&self, with: &With, work: &AtWork, id: &str, at: Moment) -> Result<bool, Stopped> {
        let all = with.engine.followed().await?;
        let others = all
            .iter()
            .filter(|other| other.team_ref == work.team_ref && of(other) != of(work));
        let others: Vec<(Of, Option<bool>)> = {
            let its = held(&self.its);
            let has = |of: &Of| its.get(of).map(|its| its.kept.went.making.contains_key(id));
            others.map(|other| (of(other), has(&of(other)))).collect()
        };
        // One that was not looked at since the start has it in its file.
        for other in all.iter().filter(|other| others.contains(&(of(other), None))) {
            let kept = with.disk.kept(&other.connection, &other.board);
            if kept.went.making.contains_key(id) {
                return Ok(false);
            }
        }
        let mut its = held(&self.its);
        let has = |(of, _): &(Of, _)| {
            its.get(of)
                .is_some_and(|its| its.kept.went.making.contains_key(id))
        };
        if others.iter().any(has) {
            return Ok(false);
        }
        if let Some(own) = its.get_mut(&of(work)) {
            let making = Making {
                at,
                ..Making::default()
            };
            own.kept.went.making.insert(id.to_owned(), making);
        }
        Ok(true)
    }
}

impl Its {
    /// Whether a card was asked for that no work item knows of yet, but for one whose work item can say nothing any more.
    fn waits_for_a_card(&self) -> bool {
        self.kept.went.making.keys().any(|id| !self.full.contains(id))
    }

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
            self.stays_here(Stayed::new(number, why, field));
        }
    }
}
