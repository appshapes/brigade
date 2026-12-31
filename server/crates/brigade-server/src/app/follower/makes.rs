//! Has work that was made here get its card there: which work items those are and what a card says is `brigade_connect::made`'s.
//!
//! A card that was asked for and not answered for can be there. So what is being made is kept before it is asked for, and looked for before it
//! is asked for again. Only one board of a team makes the card of one work item at a time, and the work item is read after that is settled.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use brigade_connect::back::{Back, Stayed, Stays, Went};
use brigade_connect::is_for_others;
use brigade_connect::made::{
    APART, MADE_WITHIN, Making, Own, due_new, is_full, is_still_due, known_by_now, lost, new_card, on_unread,
};
use brigade_connect::source::{Label, Source};
use brigade_connect::trello::{TRELLO, writes};
use brigade_core::connections::Cut;
use brigade_core::people::instant;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::super::arrivals::{Far, Held, Stopped, Unsettled};
use super::super::board::{Coming, Looking};
use super::{
    AT_ONCE, Busy, Client, Disk, FAILS_UNTIL_SAID, Follower, Its, LEFT_AT_MOST, LEFT_FIRST, LOOK_EVERY,
    Moment, Of, Trello, With, held, is_its_turn, may_go, of, reads, reads_since,
};
use crate::engine::AtWork;
use crate::note::now;
use crate::trello::looks::{Look, What};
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

/// The word that the app has for it.
fn name_of(cut: Cut) -> &'static str {
    match cut {
        Cut::TakenOff | Cut::AddedAgain => "taken_off",
        Cut::MovedAway | Cut::MovedBack => "moved_away",
        Cut::Closed => "closed",
    }
}

/// Whether a card that was asked for and not answered for would be there by now.
fn is_over(one: &Making, now: Moment) -> bool {
    one.card.is_none() && one.at.seconds + MADE_WITHIN < now.seconds
}

/// Since when the first of the cards can have been made that were asked for and not answered for.
fn asked_since(went: &Went) -> Option<Moment> {
    let asked = went.making.values().filter(|one| one.card.is_none());
    let seconds = asked.map(|one| one.at.seconds).min()? - APART;
    Some(Moment { seconds, nanos: 0 })
}

/// The cards that the server's account made. Trello can say of one that was moved where it was made, or where it is by now, so one
/// elsewhere counts too, but for the boards of other teams, and for what another board of this team makes.
async fn own_cards(
    (trello, engine, disk): (&Trello, &Client, &Disk),
    work: &AtWork,
    since: Moment,
    went_from_here: impl Fn(&str) -> bool,
) -> Result<Result<Own, Trouble>, Stopped> {
    let all = match trello.own_cards(since).await {
        Ok(all) => all,
        Err(trouble) => return Ok(Err(trouble)),
    };
    let for_others = work.for_others.iter();
    let for_others: Vec<_> = for_others
        .map(|(since, until)| (instant(*since), until.map(instant)))
        .collect();
    let followed = engine.followed().await?;
    let of_others = followed.iter().filter(|other| other.team_ref != work.team_ref);
    let of_others: BTreeSet<&str> = of_others.map(|other| other.board.as_str()).collect();
    // Read after what Trello said: a board writes down what it is about to ask for before it asks.
    let others = { followed.iter() }.filter(|other| other.team_ref == work.team_ref && of(other) != of(work));
    let others = others.map(|other| {
        let making = disk.kept(&other.connection, &other.board).went.making;
        (other.board.as_str(), making)
    });
    let others: Vec<_> = others.collect();
    let mut own = Own::default();
    for (board, told) in all {
        // By when it was, as everything that the account does on a board that several teams have: nothing was asked for on it then for this
        // one, wherever the card is by now.
        if is_for_others(told.at, &for_others) {
            continue;
        }
        if board == work.board || went_from_here(&told.card.id) {
            own.sure.push(told);
            continue;
        }
        let is_its = |(other, making): &(&str, BTreeMap<String, Making>)| {
            *other == board && making.values().any(|one| one.is_rather(&told, &disk.key))
        };
        if !of_others.contains(board.as_str()) && !others.iter().any(is_its) {
            own.left.push(told);
        }
    }
    let taken = others.into_iter().flat_map(|(_, making)| making.into_values());
    own.taken = taken.filter_map(|one| Some(one.card?.id)).collect();
    Ok(Ok(own))
}

/// What was asked for on a board that is let go of. Where Trello does not say what the account made, only the cards that it had answered with
/// are known.
pub async fn asked(disk: &Disk, trello: &Trello, engine: &Client, work: &AtWork) -> Unsettled {
    let went = disk.kept(&work.connection, &work.board).went;
    let own = match asked_since(&went) {
        None => Own::default(),
        Some(since) => match own_cards((trello, engine, disk), work, since, |_| false).await {
            Ok(Ok(own)) => own,
            _ => Own::default(),
        },
    };
    let key = disk.key;
    Unsettled { went, own, key }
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
            // Whatever changes here in the meantime, it is asked at each minute's look and not at every one. Half of it, because it is asked
            // some time after that look begins.
            let is_soon = |its: &mut Its| {
                let is_soon = its.sought.is_some_and(|at| Instant::now() < at + LOOK_EVERY / 2);
                its.sought = its.sought.filter(|_| is_soon).or_else(|| Some(Instant::now()));
                is_soon
            };
            if !is_named && self.at(with, work, is_soon) {
                return Ok(false);
            }
            let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
                return Ok(false);
            };
            let what = if is_named {
                What::Cards(named, rows)
            } else {
                What::Changed(rows)
            };
            let Some(look) = self.looks(with, work, what, (None, true)).await? else {
                return Ok(false);
            };
            if !is_named && !self.finds_anywhere(with, work, &look).await? {
                return Ok(false);
            }
        }
        // One that is not there so long after it was asked for does not come any more.
        self.remembers(with, work, |went| {
            went.making.retain(|_, one| !is_over(one, begun));
        })
        .await;
        Ok(!self.at(with, work, |its| its.waits_for_a_card()))
    }

    /// Looks among all cards that the server's account made for those that the board there does not tell of, as one that somebody took to another
    /// board before it was read. False where that cannot be said now.
    async fn finds_anywhere(&self, with: &With, work: &AtWork, look: &Look) -> Result<bool, Stopped> {
        let went = self.at(with, work, |its| its.kept.went.clone());
        let Some(since) = asked_since(&went) else {
            return Ok(true);
        };
        let Some(board) = look.source.boards.first() else {
            return Ok(false);
        };
        let went_from_here = |card: &str| board.gone.iter().any(|gone| gone.card == card);
        let from = (&*with.trello, &with.engine, &*with.disk);
        let own = own_cards(from, work, since, went_from_here).await?;
        let mut own = own.map_err(|trouble| Stopped::Held(Held::By(trouble)))?;
        own.left.extend(board.left.iter().cloned());
        // Also where nothing goes there any more: another board can wait for this.
        let any_time = instant(work.followed.since);
        let lost = reads_since(with, work, (went, any_time), move |board, back| {
            lost(board, back, &own)
        });
        let lost = lost.await?;
        if !lost.is_empty() {
            let is_kept = self.remembers(with, work, |went| {
                for (item, made) in lost {
                    if let Some(making) = went.making.get_mut(&item) {
                        making.card = Some(made);
                    }
                }
            });
            is_kept.await;
        }
        Ok(true)
    }

    /// Settles what was asked for on a board that was closed there, or that the server may not read any more: a work item whose card is there
    /// says so, and of one whose card nobody can find nothing is kept, so that another board can make it.
    pub(super) fn settles_cut(self: &Arc<Self>, with: &With, work: &AtWork) -> Option<JoinHandle<()>> {
        let is_to = self.at(with, work, |its| !its.kept.went.making.is_empty());
        if !is_to || !held(&self.busy).insert(of(work)) {
            return None;
        }
        let busy = Busy(Arc::clone(self), of(work));
        let (this, with, work) = (Arc::clone(self), with.clone(), work.clone());
        Some(tokio::spawn(async move {
            let _busy = busy;
            // What goes wrong is tried again with the next minute.
            drop(this.settles_unread(&with, &work).await);
        }))
    }

    async fn settles_unread(&self, with: &With, work: &AtWork) -> Result<(), Stopped> {
        let _asks = with.arrivals.asks(&of(work)).await;
        let begun = instant(now());
        let went = self.at(with, work, |its| its.kept.went.clone());
        let own = match asked_since(&went) {
            None => Own::default(),
            Some(since) => {
                let own = own_cards((&with.trello, &with.engine, &with.disk), work, since, |_| false).await?;
                own.map_err(|trouble| Stopped::Held(Held::By(trouble)))?
            }
        };
        let lists = self.at(with, work, |its| its.stands.lists.iter().cloned().collect());
        let (of, key) = (work.clone(), with.disk.key);
        let its_went = went.clone();
        let done = Arc::new(Mutex::new(None));
        let says = Arc::clone(&done);
        let made = move |here: &Looking, _: Moment| {
            let back = Back {
                tool: TRELLO,
                connection: &of.connection,
                board: &of.board,
                goes: &of.followed.goes,
                since: instant(of.followed.since),
                went: &its_went,
                known: Some(here.known()),
                key: &key,
            };
            let mut unread = on_unread(&here.board, &back, (&of.followed.name, &lists), &own)?;
            let files = std::mem::take(&mut unread.files);
            // Once they are written, there is nothing left to say, and this is asked again for that.
            let mut says = held(&says);
            let (known, stay): &mut (BTreeSet<String>, BTreeSet<u64>) = says.get_or_insert_default();
            known.append(&mut unread.known);
            stay.append(&mut unread.stay);
            Ok(Coming {
                files,
                goes: BTreeMap::new(),
                items: 0,
                is: Far::default(),
                goes_on: false,
                is_ours: true,
                is_past: false,
            })
        };
        with.arrivals
            .write(&with.folds, &with.engine, (work, None), made)
            .await?;
        let (known, stay) = held(&done).take().unwrap_or_default();
        self.remembers(with, work, |went| {
            went.making
                .retain(|id, one| !known.contains(id) && !is_over(one, begun));
            went.notes.extend(&stay);
        })
        .await;
        Ok(())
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
                    Some(Ok(_)) => stays(Stays::NoCard, None),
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
        let mut elsewhere = BTreeMap::new();
        for (other, making) in self.others(with, work).await? {
            let (name, is_paused) = (&other.followed.name, other.followed.paused.is_some());
            let cut = other.followed.cut.as_ref().map(|cut| name_of(cut.is));
            elsewhere.extend(making.into_keys().map(|id| (id, (name.clone(), is_paused, cut))));
        }
        let (others, new): (Vec<New>, Vec<New>) =
            new.into_iter().partition(|new| elsewhere.contains_key(&new.id));
        self.at(with, work, |its| {
            let is_free = |stays: &Stayed| new.iter().any(|new| new.number == stays.number);
            let all = &mut its.stands.stays;
            all.retain(|one| !(one.why == Stays::OnAnother && is_free(one)));
            for new in &others {
                let Some((on, is_paused, cut)) = elsewhere.get(&new.id).cloned() else {
                    continue;
                };
                its.stays_here(Stayed {
                    on: Some(on),
                    is_paused,
                    cut,
                    ..Stayed::new(new.number, Stays::OnAnother, None)
                });
            }
        });
        Ok((new, !others.is_empty()))
    }

    /// The other boards of the team, each with the cards that are being made on it.
    pub(super) async fn others(
        &self,
        with: &With,
        work: &AtWork,
    ) -> Result<Vec<(AtWork, BTreeMap<String, Making>)>, Stopped> {
        // One that is let go of has its card told to its work item yet.
        let all = with.engine.followed().await?;
        let others =
            { all.into_iter() }.filter(|other| other.team_ref == work.team_ref && of(other) != of(work));
        let with_theirs = others.map(|other| {
            let making = held(&self.its)
                .get(&of(&other))
                .map(|its| its.kept.went.making.clone());
            let making =
                making.unwrap_or_else(|| with.disk.kept(&other.connection, &other.board).went.making);
            (other, making)
        });
        Ok(with_theirs.collect())
    }

    /// The work items whose cards the other boards of the team are making.
    pub(super) async fn is_making(&self, with: &With, work: &AtWork) -> Option<BTreeSet<String>> {
        let others = self.others(with, work).await.ok()?;
        Some(
            { others.into_iter() }
                .flat_map(|(_, making)| making.into_keys())
                .collect(),
        )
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
