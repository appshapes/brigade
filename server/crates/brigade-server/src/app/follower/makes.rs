//! Has work that was made here get its card there: which work items those are and what a card says is `brigade_connect::made`'s.
//!
//! The whole server asks for one card at a time (`super::super::asked`): what it asks for is written down before, and which card came of it after.
//! Where no answer came, its account's own acts say which card that is, and nobody asks for another one before. What cannot be told is nobody's:
//! that work item gets a card once somebody says so.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use brigade_board::act::Act;
use brigade_connect::Awaited;
use brigade_connect::back::{Back, Stayed, Stays, Went};
use brigade_connect::made::{
    CLOCKS, LOOKED_BACK, MADE_WITHIN, Making, New, Settled, due_new, is_full, is_still_due, known_by_now,
    new_card, on_unread, settled,
};
use brigade_connect::source::{Label, Source};
use brigade_connect::trello::{TRELLO, made_at, writes};
use brigade_core::people::instant;
use tokio::sync::OwnedMutexGuard;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::super::arrivals::{Far, Held, Stopped, Unsettled};
use super::super::asked::{Asked, Asking, Open, Then, Whose};
use super::super::board::{Coming, Looking};
use super::{
    AT_ONCE, Busy, Disk, FAILS_UNTIL_SAID, Follower, Its, LEFT_AT_MOST, LEFT_FIRST, Moment, Trello, With,
    held, is_its_turn, may_go, of, on_disk, reads,
};
use crate::engine::{AtWork, Client};
use crate::note::now;
use crate::trello::looks::What;
use crate::trello::{TRIES, Trouble};

/// The board there with its lists and people as they are now, and all its labels with their ids.
type There = (Arc<Source>, Arc<Vec<(String, Label)>>);

/// What came of asking for one card.
enum Came {
    /// It is there, and this is its id.
    Made(String),
    Stays(Stayed),
    /// The work item is to have none by now.
    NotDue,
    /// Whether it is there is not known.
    Unknown,
    /// It may not go any more.
    Stopped,
    /// It has one on another board of the team that it does not know of yet, or nobody can say whether it has one.
    Elsewhere,
    /// What was asked for before is not settled.
    Waits,
}

/// So often is Trello asked in vain what came of a request, while it answers other questions: a minute each.
const UNSAID_AT_MOST: u32 = 10;

/// How long a board that is let go of waits for what came of the last request there.
const LEAVES_WITHIN: Duration = Duration::from_secs(10);

/// After how many seconds a card is there or never comes, and whatever was made meanwhile is older than what is asked for next.
const OVER_AFTER: i64 = MADE_WITHIN + CLOCKS;

/// What became of the card that is asked for and not answered for, and the cards that the account had made by then. That there is none is believed
/// only when nothing could hide it: what cannot be asked is not known, and then it is unclear. That is so, too, once nobody will say it: the key is
/// good for nothing any more, the server has another account by now, or one question goes wrong for good. Everybody waits for this, so the
/// only trouble that is one is a Trello that does not answer at all.
async fn judged(
    trello: &Trello,
    asking: &Asking,
    open: &Open,
    known: &BTreeSet<String>,
) -> Result<(Settled, BTreeSet<String>), Trouble> {
    // By the time there from before the questions: what comes after that can still be on its way.
    let is_over = trello
        .time_there()
        .is_some_and(|now| now.seconds > open.there.seconds + OVER_AFTER)
        && !asking.is_lost_since(Duration::from_secs(OVER_AFTER.unsigned_abs()));
    let all = async {
        if trello.own_id().await? != open.by {
            return Ok(None);
        }
        let all = trello.own_cards(back_by(open.there, LOOKED_BACK)).await?;
        let asked = (open.board.as_str(), open.making.list.as_str(), open.there);
        let mut is = settled(&all, known, asked, is_over);
        // It tells of none that was taken to a board that the account is not on. That it was, the board itself says.
        if is == Settled::NotMade {
            let left = trello.left(&open.board, back_by(open.there, LOOKED_BACK)).await?;
            let can_be = |card: &String| {
                !known.contains(card)
                    && made_at(card).is_none_or(|at| at.seconds >= open.there.seconds - CLOCKS)
            };
            if left.iter().any(can_be) {
                is = Settled::Unclear;
            }
        }
        Ok(Some((is, all.into_iter().map(|told| told.card.id).collect())))
    };
    let is_never_said = match all.await {
        Ok(Some(said)) => return Ok(said),
        // What another account made says nothing of it.
        Ok(None) => None,
        Err(trouble) => Some(trouble),
    };
    // Asking again says the same.
    let is_for_good = is_never_said.is_none_or(|trouble| {
        matches!(
            trouble,
            Trouble::TooLarge | Trouble::Unread | Trouble::Gone | Trouble::Refused
        )
    });
    let is_unsaid = is_never_said.is_some() && asking.is_unsaid(trello.answered()) >= UNSAID_AT_MOST;
    match is_never_said {
        _ if is_over && (is_for_good || is_unsaid) => Ok((Settled::Unclear, BTreeSet::new())),
        Some(trouble) => Err(trouble),
        None => Ok((Settled::NotYet, BTreeSet::new())),
    }
}

fn back_by(at: Moment, seconds: i64) -> Moment {
    Moment {
        seconds: at.seconds - seconds,
        nanos: 0,
    }
}

/// What is to be written down of what was asked for on a board that is let go of, once its work item knows its card.
pub struct Settles {
    disk: Arc<Disk>,
    then: Then,
    seen: BTreeSet<String>,
    _turn: OwnedMutexGuard<()>,
}

impl Settles {
    pub async fn settled(self) {
        let Self {
            disk,
            then,
            seen,
            _turn,
        } = self;
        on_disk(move || disk.asking.changes(|asked| asked.is_settled(seen, then))).await;
    }
}

/// The cards that were made on a board that is let go of. What came of a request there that was not answered is asked once. Where Trello does not
/// say it now, the board goes all the same: the request stays open for everybody else, and its work item is told nothing of the card.
pub async fn asked(disk: &Arc<Disk>, trello: &Trello, work: &AtWork) -> Result<Unsettled, Held> {
    let disk_key = disk.key;
    // Nothing more is asked for there by now, but for one card that can be on its way.
    let turn = disk.asking.turn().await;
    let mut went = disk.kept(&work.connection, &work.board).went;
    let asked = disk.asking.now();
    let is_its = |open: &Open| open.connection == work.connection && open.board == work.board;
    let mut settles = None;
    let known = asked.known_cards();
    if let Some(open) = asked.open.filter(is_its) {
        let (mut then, mut seen) = (Then::None, BTreeSet::new());
        if let Some(making) = went.making.get(&open.item) {
            then = Then::Is(making.card.id.clone());
        } else {
            let judged = judged(trello, &disk.asking, &open, &known);
            let said = tokio::time::timeout(LEAVES_WITHIN, judged).await;
            let is;
            (is, seen) = said
                .ok()
                .and_then(Result::ok)
                .unwrap_or((Settled::NotYet, BTreeSet::new()));
            match is {
                Settled::NotYet => {
                    let disk = Arc::clone(disk);
                    let lets_go = |asked: &mut Asked| {
                        if let Some(open) = &mut asked.open {
                            open.is_let_go = true;
                        }
                    };
                    // Where that cannot be written, a server that ends now would tell a board that is gone of the card.
                    if !on_disk(move || disk.asking.changes(lets_go)).await {
                        return Err(Held::Fault);
                    }
                    let key = disk_key;
                    return Ok(Unsettled { went, key, settles });
                }
                Settled::NotMade => {}
                Settled::Is(card) => {
                    then = Then::Is(card.id.clone());
                    went.making.insert(open.item, Making { card, ..open.making });
                }
                Settled::Unclear => then = Then::Unclear,
            }
        }
        settles = Some(Settles {
            disk: Arc::clone(disk),
            then,
            seen,
            _turn: turn,
        });
    }
    let key = disk_key;
    Ok(Unsettled { went, key, settles })
}

/// The cards that were made on the other boards of the team, by their work items, which do not know them yet. `now`: what is remembered of a
/// board that is looked at.
async fn made_on_others(
    disk: &Disk,
    engine: &Client,
    work: &AtWork,
    now: impl Fn(&super::Of) -> Option<BTreeMap<String, Making>>,
) -> Result<BTreeMap<String, String>, Stopped> {
    // One that is let go of has its card told to its work item yet.
    let all = engine.followed().await?;
    let is_other = |other: &&AtWork| other.team_ref == work.team_ref && of(other) != of(work);
    let mut cards = BTreeMap::new();
    for other in all.iter().filter(is_other) {
        let making = now(&of(other));
        let making = making.unwrap_or_else(|| disk.kept(&other.connection, &other.board).went.making);
        cards.extend(making.into_iter().map(|(item, making)| (item, making.card.id)));
    }
    Ok(cards)
}

/// The cards that do not come with a board that is brought now, because they can be those of work items that are here: once that is settled, they
/// come as they are.
pub async fn awaited(disk: &Disk, engine: &Client, work: &AtWork) -> Result<Awaited, Stopped> {
    // In this order, as in [`Follower::awaited`].
    let awaited = disk.asking.awaited(BTreeSet::new());
    let cards = made_on_others(disk, engine, work, |_| None).await?;
    let cards = cards.into_values().collect();
    Ok(Awaited { cards, ..awaited })
}

/// The work item that an act has a card made for all the same, and when the one was asked for that this is over.
pub fn word_over(act: &Act) -> Option<(String, String)> {
    match act {
        Act::Onto {
            id,
            board: Some(_),
            unclear: Some(asked_at),
        } => Some((id.clone(), asked_at.clone())),
        _ => None,
    }
}

/// Somebody who was told that nobody knows whether a work item has a card, of the request of that time, has one made all the same.
pub async fn is_made_anew(disk: Arc<Disk>, team_ref: String, item: String, asked_at: String) {
    on_disk(move || {
        disk.asking.changes(|asked| {
            asked.unclear.retain(|one| {
                (&one.team_ref, &one.item) != (&team_ref, &item) || one.there.rfc3339() != asked_at
            });
        })
    })
    .await;
}

/// Since when what is made here goes there too.
fn new_work(work: &AtWork) -> Option<Moment> {
    work.followed.new_work.as_ref().map(|new| instant(new.since))
}

impl Follower {
    /// The work items that are to have a card there, the lowest number first; none that was refused one as it is.
    pub(super) async fn news(&self, with: &With, work: &AtWork) -> Result<Vec<New>, Stopped> {
        if work.followed.writes.is_none() || self.is_older() {
            return Ok(Vec::new());
        }
        let went = self.at(with, work, |its| its.kept.went.clone());
        let since = new_work(work);
        let read = reads(with, work, went, move |board, back| {
            let making = back.went.making.keys();
            let full = making.filter(|id| board.item(id).is_some_and(is_full));
            let full = full.cloned().collect();
            let has_one = { board.items() }.filter(|item| item.elsewhere.is_some());
            let has_one: BTreeSet<String> = has_one.map(|item| item.id.clone()).collect();
            (
                due_new(board, back, since),
                known_by_now(board, back),
                full,
                has_one,
            )
        });
        let (all, (known, stay, anothers), full, has_one) = read.await?;
        self.at(with, work, |its| its.full = full);
        // As after a stop between what the board says and what is kept beside it.
        if !known.is_empty() {
            self.remembers(with, work, |went| {
                went.making.retain(|id, _| !known.contains(id));
                went.notes.extend(&stay);
            })
            .await;
        }
        self.gives_up(with, work, anothers).await;
        let asked = with.disk.asking.now();
        if !asked.unclear.is_empty() || asked.known.values().any(Option::is_some) {
            let team = work.team_ref.clone();
            self.writes_down(with, move |asked| asked.have_one(&team, &has_one))
                .await;
        }
        Ok(all)
    }

    /// The card that was made for each of these is another work item's by now, so nobody knows whether it has one of its own, and it says so.
    async fn gives_up(&self, with: &With, work: &AtWork, anothers: BTreeMap<String, String>) {
        if anothers.is_empty() {
            return;
        }
        let ids: BTreeSet<String> = anothers.keys().cloned().collect();
        let (team, on) = (work.team_ref.clone(), work.followed.name.clone());
        let is_written = self.writes_down(with, move |asked| {
            for (item, card) in anothers {
                let whose = Whose {
                    team_ref: team.clone(),
                    item,
                    on: on.clone(),
                };
                asked.known.insert(card.clone(), Some(whose));
                asked.is_forgotten(&card);
            }
        });
        if is_written.await {
            self.remembers(with, work, |went| went.making.retain(|id, _| !ids.contains(id)))
                .await;
        }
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
        // Before anything else, because it can go to another board by now.
        let is_found = !is_left || self.finds(with, work).await?;
        if let Some((until, _)) = barred
            && (Instant::now() < until || self.is_barred(with, work).await)
        {
            return Ok(false);
        }
        let new = match is_left {
            true if !is_found => return Ok(false),
            true => self.news(with, work).await?,
            false => new,
        };
        let (new, is_left) = self.sorts(with, work, new).await?;
        let (new, later): (Vec<New>, Vec<New>) = self.at(with, work, |its| {
            // What was refused as it is waits for nothing but a change of it.
            let new = { new.into_iter() }.filter(|new| its.unmade.get(&new.id) != Some(&new.words));
            new.partition(|new| {
                let failing = its.failing.get(&new.id);
                failing.is_none_or(|(_, until)| *until <= Instant::now())
            })
        });
        let mut is_all = later.is_empty() && !is_left;
        for some in new.chunks(AT_ONCE) {
            match self.makes_some(with, work, some).await? {
                None => {
                    // The rest waits for the one that no answer came for, and says so.
                    if with.disk.asking.is_lost() {
                        let new = self.news(with, work).await?;
                        self.sorts(with, work, new).await?;
                    }
                    return Ok(false);
                }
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

    /// Reads the cards that were made and that no work item knows of. Whether all of them are known then.
    async fn finds(&self, with: &With, work: &AtWork) -> Result<bool, Stopped> {
        let making = self.at(with, work, |its| its.kept.went.making.clone());
        let named: BTreeSet<String> = making.into_values().map(|one| one.card.id).collect();
        let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
            return Ok(false);
        };
        let what = What::Cards(named, rows);
        if self.looks(with, work, what, (None, true)).await?.is_none() {
            return Ok(false);
        }
        Ok(!self.at(with, work, |its| its.waits_for_a_card()))
    }

    /// Writes something down of what is asked for.
    async fn writes_down(&self, with: &With, does: impl FnOnce(&mut Asked) + Send + 'static) -> bool {
        let disk = Arc::clone(&with.disk);
        on_disk(move || disk.asking.changes(does)).await
    }

    /// Finds out what became of the card that was asked for and not answered for, whatever became of its board since: one after the other, all
    /// wait for that.
    pub(super) async fn settles_asked(self: &Arc<Self>, with: &With) {
        let asking = &with.disk.asking;
        let Some(_turn) = asking.free_turn() else {
            return;
        };
        if asking.is_unread() {
            return;
        }
        let asked = asking.now();
        let known = asked.known_cards();
        let Some(open) = asked.open else { return };
        let Ok(followed) = with.engine.followed().await else {
            return;
        };
        let is_its = |work: &AtWork| {
            work.team_ref == open.team_ref && work.connection == open.connection && work.board == open.board
        };
        if open.is_let_go || !followed.iter().any(is_its) {
            // Nobody tells its work item of the card, so whoever wants one for it is asked whether it has one.
            let Ok((is, seen)) = judged(&with.trello, asking, &open, &known).await else {
                return;
            };
            let then = match is {
                Settled::NotYet => return,
                Settled::NotMade => Then::None,
                Settled::Is(_) | Settled::Unclear => Then::Unclear,
            };
            self.writes_down(with, move |asked| asked.is_settled(seen, then))
                .await;
            return;
        }
        // A look that goes on has in hand what is remembered of the board, and would write that over this.
        let its_board = (open.team_ref.clone(), open.board.clone());
        if !held(&self.busy).insert(its_board.clone()) {
            return;
        }
        let _busy = Busy(Arc::clone(self), its_board.clone());
        let had = self.kept_of(with, &open, &its_board, |_| {}).await;
        let had = had.map(|went| went.making.get(&open.item).map(|making| making.card.id.clone()));
        let (then, seen) = match had {
            None => return,
            // The answer came, and then the server ended.
            Some(Some(card)) => (Then::Is(card), BTreeSet::new()),
            Some(None) => {
                // What goes wrong is asked again with the next minute.
                let Ok((is, seen)) = judged(&with.trello, asking, &open, &known).await else {
                    return;
                };
                match is {
                    Settled::NotYet => return,
                    Settled::NotMade => (Then::None, seen),
                    Settled::Unclear => (Then::Unclear, seen),
                    Settled::Is(card) => {
                        let id = card.id.clone();
                        let making = Making {
                            card,
                            ..open.making.clone()
                        };
                        let its = |went: &mut Went| drop(went.making.insert(open.item.clone(), making));
                        if self.kept_of(with, &open, &its_board, its).await.is_none() {
                            return;
                        }
                        (Then::Is(id), seen)
                    }
                }
            }
        };
        self.writes_down(with, move |asked| asked.is_settled(seen, then))
            .await;
    }

    /// Changes what is remembered of a board, whether or not it is looked at now, and answers with it; none where it could not be written down.
    async fn kept_of(
        &self,
        with: &With,
        open: &Open,
        its_board: &super::Of,
        does: impl FnOnce(&mut Went),
    ) -> Option<Went> {
        let kept = {
            let mut its = held(&self.its);
            let mut on_disk = None;
            let kept = match its.get_mut(its_board) {
                Some(its) => &mut its.kept,
                None => on_disk.insert(with.disk.kept(&open.connection, &open.board)),
            };
            does(&mut kept.went);
            kept.clone()
        };
        let went = kept.went.clone();
        let (disk, connection, board) = (
            Arc::clone(&with.disk),
            open.connection.clone(),
            open.board.clone(),
        );
        let is_kept = on_disk(move || disk.keep(&connection, &board, &kept)).await;
        is_kept.then_some(went)
    }

    /// Has the work items know their cards on a board that is not read now, because it waits, was closed there, or the server may not read it any
    /// more: each says that it has one, as that was made.
    pub(super) fn settles_unread(self: &Arc<Self>, with: &With, work: &AtWork) -> Option<JoinHandle<()>> {
        let is_to = self.at(with, work, |its| !its.kept.went.making.is_empty());
        if !is_to || !held(&self.busy).insert(of(work)) {
            return None;
        }
        let busy = Busy(Arc::clone(self), of(work));
        let (this, with, work) = (Arc::clone(self), with.clone(), work.clone());
        Some(tokio::spawn(async move {
            let _busy = busy;
            // What goes wrong is tried again with the next minute.
            drop(this.says_unread(&with, &work).await);
        }))
    }

    async fn says_unread(&self, with: &With, work: &AtWork) -> Result<(), Stopped> {
        let went = self.at(with, work, |its| its.kept.went.clone());
        let lists = self.at(with, work, |its| its.stands.lists.iter().cloned().collect());
        let (of, key) = (work.clone(), with.disk.key);
        let done = Arc::new(Mutex::new(None));
        let says = Arc::clone(&done);
        let made = move |here: &Looking, _: Moment| {
            let back = Back {
                tool: TRELLO,
                connection: &of.connection,
                board: &of.board,
                goes: &of.followed.goes,
                since: instant(of.followed.since),
                went: &went,
                known: Some(here.known()),
                key: &key,
            };
            let mut unread = on_unread(&here.board, &back, (&of.followed.name, &lists))?;
            let files = std::mem::take(&mut unread.files);
            // Once they are written, there is nothing left to say, and this is asked again for that.
            let mut says = held(&says);
            let of: &mut (BTreeSet<String>, BTreeSet<u64>, BTreeMap<String, String>) =
                says.get_or_insert_default();
            of.0.append(&mut unread.known);
            of.1.append(&mut unread.stay);
            of.2.append(&mut unread.anothers);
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
        let (known, stay, anothers) = held(&done).take().unwrap_or_default();
        self.gives_up(with, work, anothers).await;
        self.remembers(with, work, |went| {
            went.making.retain(|id, _| !known.contains(id));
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
                    made.insert(card);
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
                Came::Stopped | Came::Waits => {
                    then = Ok(None);
                    break;
                }
                // The next minute looks for it, and nobody asks for another one before.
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

    /// Asks for one card, once nobody else does. That it may be, and what it says, is read right before, and again when Trello wanted a pause.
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
        let asking = &with.disk.asking;
        for tries in 1.. {
            // Until what came of it is written down.
            let turn = asking.turn().await;
            let asked = asking.now();
            if asked.open.is_some() || asking.is_unread() {
                return Ok(Came::Waits);
            }
            with.trello.turn().await;
            let Some(work) = may_go(with, work).await? else {
                return Ok(Came::Stopped);
            };
            // Before the work item is read: a card that another board made for it is known then.
            if self.of_others(with, &work).await?.contains_key(&new.id) {
                return Ok(Came::Elsewhere);
            }
            let (at, since) = (instant(now()), new_work(&work));
            let went = self.at(with, &work, |its| its.kept.went.clone());
            let (id, team) = (new.id.clone(), work.team_ref.clone());
            let of = (Arc::clone(source), Arc::clone(labels), placed.clone());
            let read = reads(with, &work, went.clone(), move |board, back| {
                let (source, labels, placed) = &of;
                if asked.is_unclear(&team, &id).is_some() || asked.made_for(&team, &id).is_some() {
                    return None;
                }
                new_card(
                    board,
                    (back, since),
                    (source.boards.first()?, labels),
                    &id,
                    placed,
                )
            });
            let (card, making) = match read.await? {
                None => return Ok(Came::NotDue),
                Some(Err((why, field))) => return Ok(stays(why, field)),
                Some(Ok(made)) => made,
            };
            let Some(write) = writes::makes(&card) else {
                return Ok(stays(Stays::NoCard, None));
            };
            // By this it is told later which cards were there before.
            let there = with.trello.time_there().ok_or(Stopped::Held(Held::Fault))?;
            let by = with.trello.own_id().await;
            let by = by.map_err(|trouble| Stopped::Held(Held::By(trouble)))?;
            let making = Making { at, ..making };
            let open = Open {
                team_ref: work.team_ref.clone(),
                connection: work.connection.clone(),
                board: work.board.clone(),
                name: work.followed.name.clone(),
                item: new.id.clone(),
                by,
                there,
                is_let_go: false,
                making: making.clone(),
            };
            let disk = Arc::clone(&with.disk);
            if !on_disk(move || disk.asking.begins(open)).await {
                // After a stop nobody would know that it was asked for.
                return Err(Stopped::Held(Held::Fault));
            }
            // It can have been taken back while all of that was read and written down.
            let id = new.id.clone();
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
            let not_made = |asked: &mut Asked| asked.open = None;
            match is_so.await {
                Ok(None) => {}
                is_not => {
                    self.writes_down(with, not_made).await;
                    return is_not.map(|came| came.unwrap_or(Came::Stopped));
                }
            }
            let trouble = match with.trello.makes(&write).await {
                Ok(Some(made)) => {
                    let id = made.id.clone();
                    let its = Making { card: made, ..making };
                    // First with its board: what is open there is settled by that after a stop.
                    let is_kept = self.remembers(with, &work, |went| {
                        went.making.insert(new.id.clone(), its);
                    });
                    if is_kept.await {
                        let card = id.clone();
                        self.writes_down(with, |asked| asked.is_settled(BTreeSet::new(), Then::Is(card)))
                            .await;
                    } else {
                        asking.loses();
                    }
                    drop(turn);
                    placed.push((new.id.clone(), card.list.clone(), card.place));
                    return Ok(Came::Made(id));
                }
                // It says nothing that could be read of the card.
                Ok(None) => Trouble::Unread,
                Err(trouble) => trouble,
            };
            if !matches!(
                trouble,
                Trouble::Busy | Trouble::NotTaken | Trouble::Gone | Trouble::Refused
            ) {
                asking.loses();
                return Ok(Came::Unknown);
            }
            // It said that it did not make it.
            self.writes_down(with, not_made).await;
            drop(turn);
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

    /// Those that a card can be asked for now, and whether others are to be tried again. Each of the rest says why it gets none now.
    async fn sorts(&self, with: &With, work: &AtWork, new: Vec<New>) -> Result<(Vec<New>, bool), Stopped> {
        if new.is_empty() {
            return Ok((new, false));
        }
        let asking = &with.disk.asking;
        // In this order: what is settled meanwhile is in both then.
        let asked = asking.now();
        let elsewhere = self.of_others(with, work).await?;
        // One that a card was made for, and no board remembers that: its file was lost.
        let is_lost = |new: &&New| !elsewhere.contains_key(&new.id);
        let lost = new.iter().filter(is_lost);
        let lost = lost.filter_map(|new| asked.made_for(&work.team_ref, &new.id).cloned());
        let lost: Vec<String> = lost.collect();
        if !lost.is_empty() {
            self.writes_down(with, move |asked| {
                lost.iter().for_each(|card| asked.is_forgotten(card))
            })
            .await;
        }
        let (asked, is_waiting, is_unread) = (asking.now(), asking.is_lost(), asking.is_unread());
        let (mut free, mut is_left) = (Vec::new(), is_waiting);
        for new in new {
            // It is told to its work item, and then this board has none to make.
            if elsewhere.contains_key(&new.id) {
                is_left = true;
                continue;
            }
            let stays = |why| Stayed::new(new.number, why, None);
            if let Some(unclear) = asked.is_unclear(&work.team_ref, &new.id) {
                let stays = Stayed {
                    on: Some(unclear.on.clone()),
                    asked_at: Some(unclear.there.rfc3339()),
                    goes_to_at: new.word.map(|at| at.rfc3339()),
                    ..stays(Stays::Unclear)
                };
                self.at(with, work, |its| its.stays_here(stays));
                continue;
            }
            self.at(with, work, |its| {
                let failed = its.failing.get(&new.id).map_or(0, |(times, _)| *times);
                if is_waiting {
                    let why = if is_unread { Stays::Unread } else { Stays::Waits };
                    its.stays_here(stays(why));
                } else if failed >= FAILS_UNTIL_SAID {
                    its.stays_here(stays(Stays::Refused));
                } else {
                    let is_over = |one: &Stayed| {
                        one.number == new.number
                            && matches!(one.why, Stays::Waits | Stays::Unread | Stays::Unclear)
                    };
                    its.stands.stays.retain(|one| !is_over(one));
                }
            });
            if !is_waiting {
                free.push(new);
            }
        }
        Ok((free, is_left))
    }

    /// The cards that were made on the other boards of the team, by their work items, which do not know them yet.
    async fn of_others(&self, with: &With, work: &AtWork) -> Result<BTreeMap<String, String>, Stopped> {
        let its = |of: &super::Of| {
            let its = held(&self.its);
            its.get(of).map(|its| its.kept.went.making.clone())
        };
        made_on_others(&with.disk, &with.engine, work, its).await
    }

    /// The cards that nothing is said of yet on a board: any that can be the one that is asked for, and those of other boards' work items.
    pub(super) async fn awaited(&self, with: &With, work: &AtWork) -> Result<Awaited, Stopped> {
        // What is asked for first: once it is not open any more, the boards have it.
        let awaited = with.disk.asking.awaited(BTreeSet::new());
        let cards = self.of_others(with, work).await?;
        let cards = cards.into_values().collect();
        Ok(Awaited { cards, ..awaited })
    }

    /// Of the cards that were left alone on a board, those that something can be said of now.
    pub(super) async fn is_known_by_now(&self, with: &With, work: &AtWork) -> BTreeSet<String> {
        let mut cards = self.at(with, work, |its| its.kept.left_alone.clone());
        if !cards.is_empty() {
            match self.awaited(with, work).await {
                Ok(awaited) => cards.retain(|card| !awaited.has(card, made_at(card).unwrap_or_default())),
                Err(_) => cards.clear(),
            }
        }
        cards
    }
}

impl Its {
    /// Whether a card was made that no work item knows of yet, but for one whose work item can say nothing any more.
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
