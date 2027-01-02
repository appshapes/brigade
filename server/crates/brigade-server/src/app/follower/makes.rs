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
use brigade_connect::back::{Back, InList, Stayed, Stays, Went};
use brigade_connect::made::{
    Learned, Making, New, OVER_AFTER, Settled, due_new, is_full, is_still_due, known_by_now, made_after,
    new_card, not_known, on_unread,
};
use brigade_connect::source::{Label, Source};
use brigade_connect::tells::Requests;
use brigade_core::people::instant;
use tokio::sync::OwnedMutexGuard;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::super::arrivals::{Far, Held, Stopped, Unsettled};
use super::super::asked::{Asked, Asking, Open, Then, Unclear, Whose};
use super::super::board::{Coming, Looking};
use super::gives::Waits;
use super::hidden::{Hidden, Request, Where, hides};
use super::{
    AT_ONCE, Busy, Disk, FAILS_UNTIL_SAID, Follower, Its, LEFT_AT_MOST, LEFT_FIRST, Moment, With, held,
    is_its_turn, may_go, of, on_disk, reads,
};
use crate::engine::{AtWork, Client};
use crate::note::now;
use crate::tool::{NotDone, There};
use crate::trello::looks::What;
use crate::trello::{TRIES, Trouble};

/// The board there with its lists and people as they are now, and all its labels with their ids.
type AsRead = (Arc<Source>, Arc<Vec<(String, Label)>>);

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

/// How long a board that is let go of waits for what came of the last request there: 10 s in what ships. A test's machine can be busy, so there
/// it is 30 s.
const LEAVES_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 30 } else { 10 });

/// What became of the card that is asked for and not answered for, and the cards that the account had made by then. This alone says that there is
/// none, and only when nothing can hide it ([`super::hidden`]): what is not known is unclear once the card would be there. Everybody waits for
/// this, so the only trouble that is one is a tool that does not answer at all.
async fn judged<T: There>(
    trello: &T,
    asking: &Asking,
    open: &Open,
    known: &BTreeSet<String>,
) -> Result<(Settled, BTreeSet<String>), Trouble> {
    // By the time there from before the questions: what comes after that can still be on its way.
    let is_over = trello
        .time_there()
        .is_some_and(|now| now.seconds > open.there.seconds + OVER_AFTER)
        && !asking.is_lost_since(Duration::from_secs(OVER_AFTER.unsigned_abs()));
    let request = Request { open, known, is_over };
    let (hidden, all) = hides(asking, Where::There(trello, &request)).await?;
    let is = match hidden {
        None => request.is(&all),
        Some(_) if is_over => Settled::Unclear,
        Some(_) => Settled::NotYet,
    };
    Ok((is, all.into_iter().map(|told| told.card.id).collect()))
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

/// The cards that were made on a board that is let go of. What came of a request there that was not answered is asked once. Where the tool does not
/// say it now, or the server has no account there any more, the board goes all the same: the request stays open for everybody else, and its work
/// item is told nothing of the card.
pub async fn asked<T: There>(disk: &Arc<Disk>, trello: Option<&T>, work: &AtWork) -> Result<Unsettled, Held> {
    let key = disk.key;
    // Nothing more is asked for there by now, but for one card that can be on its way: whoever asks for that has the turn.
    let until = Instant::now() + LEAVES_WITHIN;
    let turn = tokio::time::timeout_at(until, disk.asking.turn()).await.ok();
    let mut went = disk.kept(&work.connection, &work.board).went;
    let asked = disk.asking.now();
    let is_its = |open: &Open| open.connection == work.connection && open.board == work.board;
    let known = asked.known_cards();
    let Some(open) = asked.open.filter(is_its) else {
        return Ok(Unsettled {
            went,
            key,
            settles: None,
        });
    };
    let (mut is, mut seen) = (Settled::NotYet, BTreeSet::new());
    if let Some(making) = went.making.get(&open.item) {
        is = Settled::Is(making.card.clone());
    } else if let (Some(trello), Some(_)) = (trello, &turn) {
        let judged = judged(trello, &disk.asking, &open, &known);
        if let Ok(Ok(said)) = tokio::time::timeout_at(until, judged).await {
            (is, seen) = said;
        }
    }
    let then = match (is, &turn) {
        (Settled::NotYet, _) | (_, None) => None,
        (Settled::NotMade, _) => Some(Then::None),
        (Settled::Unclear, _) => Some(Then::Unclear),
        (Settled::Is(card), _) => {
            let making = Making { card, ..open.making };
            let making = went.making.entry(open.item).or_insert(making);
            Some(Then::Is(Box::new(making.clone())))
        }
    };
    let (Some(then), Some(turn)) = (then, turn) else {
        let lets_go = |asked: &mut Asked| {
            if let Some(open) = &mut asked.open {
                open.is_let_go = true;
            }
        };
        let disk = Arc::clone(disk);
        // Where that cannot be written, a server that ends now would tell a board that is gone of the card.
        if !on_disk(move || disk.asking.changes(lets_go)).await {
            return Err(Held::Fault);
        }
        return Ok(Unsettled {
            went,
            key,
            settles: None,
        });
    };
    let settles = Some(Settles {
        disk: Arc::clone(disk),
        then,
        seen,
        _turn: turn,
    });
    Ok(Unsettled { went, key, settles })
}

/// The cards that were made on the boards of a team, by their work items, which do not know them yet. `now`: what is remembered of a board that is
/// looked at.
async fn made_on_all(
    disk: &Disk,
    engine: &Client,
    of_these: impl Fn(&AtWork) -> bool,
    now: impl Fn(&super::Of) -> Option<BTreeMap<String, Making>>,
) -> Result<BTreeMap<String, String>, Stopped> {
    // One that is let go of has its card told to its work item yet.
    let all = engine.followed().await?;
    let mut cards = BTreeMap::new();
    for other in all.iter().filter(|other| of_these(other)) {
        let making = now(&of(other));
        let making = making.unwrap_or_else(|| disk.kept(&other.connection, &other.board).went.making);
        cards.extend(making.into_iter().map(|(item, making)| (item, making.card.id)));
    }
    Ok(cards)
}

/// The cards that do not come with a board that is brought now, nor with the archived ones of one, because they can be those of work items that are
/// here: once that is settled, they come as they are.
pub async fn awaited(disk: &Disk, engine: &Client, work: &AtWork) -> Result<Awaited, Stopped> {
    // In this order, as in [`Follower::awaited`].
    let awaited = disk.asking.awaited(BTreeSet::new());
    let of_team = |other: &AtWork| other.tool == work.tool && other.team_ref == work.team_ref;
    let mut cards = awaited.cards;
    cards.extend(made_on_all(disk, engine, of_team, |_| None).await?.into_values());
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
            let is_it = |one: &Unclear| {
                (&one.team_ref, &one.item) == (&team_ref, &item) && one.there.rfc3339() == asked_at
            };
            if !asked.unclear.iter().any(is_it) {
                // Nobody read anything later than now.
                if let Some(at) = Moment::parse(&asked_at) {
                    asked.gives_up(&team_ref, &item, at.min(instant(now())));
                }
                return;
            }
            // It has none of those that were made for it before.
            asked.have_one(&team_ref, &[item.clone()].into());
            asked.before.cleared.insert((team_ref, item));
        })
    })
    .await;
}

/// What is said of a work item of which nobody knows whether it has a card.
fn not_known_of(new: &New, unclear: &Unclear) -> Stayed {
    Stayed {
        on: Some(unclear.on.clone()),
        asked_at: Some(unclear.there.rfc3339()),
        goes_to_at: new.word.map(|at| at.rfc3339()),
        ..Stayed::new(new.number, Stays::Unclear, None)
    }
}

/// Since when what is made here goes there too.
fn new_work(work: &AtWork) -> Option<Moment> {
    work.followed.new_work.as_ref().map(|new| instant(new.since))
}

impl Follower {
    /// The work items that are to have a card there, the lowest number first; none that was refused one as it is.
    pub(super) async fn news<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<Vec<New>, Stopped> {
        if self.is_older() {
            return Ok(Vec::new());
        }
        self.knows_its_cards(with, work).await?;
        let of = with.disk.asking.now().unclear_of(&work.team_ref);
        self.at(with, work, |its| its.told_of.clone_from(&of));
        if work.followed.writes.is_none() {
            self.at(with, work, |its| its.unclear.clear());
            return Ok(Vec::new());
        }
        let since = new_work(work);
        let went = self.at(with, work, |its| its.kept.went.clone());
        let read = reads(with, work, (went, Waits::default()), move |board, back| {
            let making = back.went.making.keys();
            let full = making.filter(|id| board.item(id).is_some_and(is_full));
            let full = full.cloned().collect();
            let unclear = of
                .iter()
                .filter_map(|(id, asked)| not_known(board, back, id, asked));
            (due_new(board, back, since), unclear.collect::<Vec<New>>(), full)
        });
        let (all, mut unclear, full) = read.await?;
        self.says_from_before(with, work, &all, &mut unclear).await;
        self.at(with, work, |its| its.full = full);
        // Whatever nobody knows is said, also of one that is to have none by itself any more.
        let asked = with.disk.asking.now();
        self.at(with, work, |its| {
            its.unclear = unclear.iter().map(|new| new.number).collect();
            for new in unclear {
                if let Some(unclear) = asked.is_unclear(&work.team_ref, &new.id) {
                    its.stays_here(not_known_of(&new, unclear));
                }
            }
        });
        Ok(all)
    }

    /// Has those say that nobody knows whether they have a card that can have been asked for before the server's file began. One gets none before
    /// that is said of it, because the same is asked before each is made.
    async fn says_from_before<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        all: &[New],
        unclear: &mut Vec<New>,
    ) {
        let asked = with.disk.asking.now();
        // Whatever was asked for then can still come: whoever looked for it now would see none. Until then it waits, and says so.
        if !asked.before.is_over {
            return;
        }
        let mut these = Vec::new();
        for new in all {
            let is_said = asked.is_unclear(&work.team_ref, &new.id).is_some();
            if is_said || asked.made_for(&work.team_ref, &new.id).is_some() {
                continue;
            }
            let hidden = hides(&with.disk.asking, Where::<T>::Here(work, new)).await;
            if matches!(hidden, Ok((Some(Hidden::OwnFileNew), _))) {
                these.push(new.clone());
            }
        }
        if these.is_empty() {
            return;
        }
        unclear.extend(these.iter().cloned());
        let of = work.clone();
        self.writes_down(with, move |asked| {
            for new in these {
                asked.is_not_known(Unclear {
                    team_ref: of.team_ref.clone(),
                    item: new.id,
                    board: of.board.clone(),
                    on: of.followed.name.clone(),
                    there: asked.before.at,
                });
            }
        })
        .await;
    }

    /// Of the cards that were made there: forgets those that their work items know, as after a stop between what the board says and what is kept
    /// beside it, and has the work item of one that is another's by now say that nobody knows whether it has one.
    async fn knows_its_cards<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<(), Stopped> {
        let went = self.at(with, work, |its| its.kept.went.clone());
        if went.making.is_empty() {
            return Ok(());
        }
        let mut learned = reads(with, work, (went, Waits::default()), known_by_now).await?;
        let anothers = std::mem::take(&mut learned.anothers);
        if !learned.known.is_empty() {
            self.remembers(with, work, |went| learned.is_kept(went)).await;
        }
        self.gives_up(with, work, anothers).await;
        Ok(())
    }

    /// The card that was made for each of these is another work item's by now, so nobody knows whether it has one of its own, and it says so.
    async fn gives_up<T: There>(&self, with: &With<T>, work: &AtWork, anothers: BTreeMap<String, String>) {
        if anothers.is_empty() {
            return;
        }
        let ids: BTreeSet<String> = anothers.keys().cloned().collect();
        let of = work.clone();
        let is_written = self.writes_down(with, move |asked| {
            for (item, card) in anothers {
                asked.gives_back(&card, T::made_at(&card));
                asked.known.entry(card.clone()).or_default();
                asked.is_not_known(Unclear {
                    team_ref: of.team_ref.clone(),
                    item,
                    board: of.board.clone(),
                    on: of.followed.name.clone(),
                    there: T::made_at(&card).unwrap_or_else(|| instant(now())),
                });
            }
        });
        if is_written.await {
            self.remembers(with, work, |went| went.making.retain(|id, _| !ids.contains(id)))
                .await;
        }
    }

    /// Has them get their cards, some at a time. False when something is left for the next time.
    pub(super) async fn makes<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        new: Vec<New>,
    ) -> Result<bool, Stopped> {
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
    pub(super) async fn finds_asked<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<(), Stopped> {
        let is_to = self.at(with, work, |its| {
            its.waits_for_a_card() && its.until.is_none_or(|until| until <= Instant::now())
        });
        if is_to && is_its_turn(work) {
            self.finds(with, work).await?;
        }
        Ok(())
    }

    /// Reads the cards that were made and that no work item knows of. Whether all of them are known then.
    async fn finds<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<bool, Stopped> {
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
    async fn writes_down<T: There>(
        &self,
        with: &With<T>,
        does: impl FnOnce(&mut Asked) + Send + 'static,
    ) -> bool {
        let disk = Arc::clone(&with.disk);
        on_disk(move || disk.asking.changes(does)).await
    }

    /// After a lost file, notes once which work items of a team were there before it, whatever the clocks say.
    pub(super) async fn knows_what_is_older<T: There>(&self, with: &With<T>, all: &[AtWork]) {
        let before = with.disk.asking.now().before;
        if before.is_over {
            return;
        }
        let mut older = BTreeMap::new();
        for work in all {
            let team = &work.team_ref;
            let can_have_asked = before.teams.contains(team) || before.any_until.is_some();
            if !can_have_asked || before.older.contains_key(team) || older.contains_key(team) {
                continue;
            }
            let at = before.at;
            // What cannot be read now is read with the next look.
            if let Ok(its) = reads(
                with,
                work,
                (Went::default(), Waits::default()),
                move |board, _| made_after(board, at),
            )
            .await
            {
                older.insert(team.clone(), its);
            }
        }
        if !older.is_empty() {
            self.writes_down(with, |asked| asked.before.older.extend(older))
                .await;
        }
    }

    /// Once the server's file can be read again, each board knows from it which cards were made there, also one that is not read now.
    pub(super) fn knows_what_was_made<T: There>(&self, with: &With<T>, all: &[AtWork]) {
        let mended = with.disk.asking.mended();
        let mut its = held(&self.its);
        for work in all {
            // One that is not looked at yet reads it with its own file.
            if let Some(its) = its.get_mut(&of(work)).filter(|its| its.mended != mended) {
                let made = with.disk.asking.made_on(&work.connection, &work.board);
                its.kept.went.making.extend(made);
                (its.mended, its.settled) = (mended, None);
            }
        }
    }

    /// Finds out what became of the card that was asked for and not answered for, whatever became of its board since: one after the other, all
    /// wait for that.
    pub(super) async fn settles_asked<T: There>(self: &Arc<Self>, with: &With<T>) {
        let asking = &with.disk.asking;
        let Some(_turn) = asking.free_turn() else {
            return;
        };
        if asking.is_unread() {
            return;
        }
        if asking.is_before_over(Duration::from_secs(OVER_AFTER.unsigned_abs())) {
            self.writes_down(with, |asked| asked.before.is_over = true).await;
        }
        let asked = asking.now();
        if asked.open.is_none() && !asked.known.values().any(Option::is_some) {
            return;
        }
        let known = asked.known_cards();
        let Ok(followed) = with.followed().await else {
            return;
        };
        // A card whose board is followed no more, as after an older server let go of it, can be told to nobody.
        let is_followed = |whose: &Whose| {
            let mut all = followed.iter();
            all.any(|work| work.connection == whose.connection && work.board == whose.board)
        };
        let left = { asked.known.iter() }
            .filter(|(_, whose)| whose.as_ref().is_some_and(|whose| !is_followed(whose)));
        let left: Vec<String> = left.map(|(card, _)| card.clone()).collect();
        if !left.is_empty() {
            self.writes_down(with, move |asked| {
                left.iter()
                    .for_each(|card| asked.gives_back(card, T::made_at(card)))
            })
            .await;
        }
        let Some(open) = asked.open else { return };
        let is_its = |work: &AtWork| {
            work.team_ref == open.team_ref && work.connection == open.connection && work.board == open.board
        };
        if open.is_let_go || !followed.iter().any(is_its) {
            // Nobody tells its work item of the card, so whoever wants one for it is asked whether it has one.
            let Ok((is, seen)) = judged(&*with.trello, asking, &open, &known).await else {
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
        let had = had.map(|went| went.making.get(&open.item).cloned());
        let (then, seen) = match had {
            None => return,
            // The answer came, and then the server ended.
            Some(Some(making)) => (Then::Is(Box::new(making)), BTreeSet::new()),
            Some(None) => {
                // What goes wrong is asked again with the next minute.
                let Ok((is, seen)) = judged(&*with.trello, asking, &open, &known).await else {
                    return;
                };
                match is {
                    Settled::NotYet => return,
                    Settled::NotMade => (Then::None, seen),
                    Settled::Unclear => (Then::Unclear, seen),
                    Settled::Is(card) => {
                        let making = Making {
                            card,
                            ..open.making.clone()
                        };
                        let then = Then::Is(Box::new(making.clone()));
                        let its = |went: &mut Went| drop(went.making.insert(open.item.clone(), making));
                        if self.kept_of(with, &open, &its_board, its).await.is_none() {
                            return;
                        }
                        (then, seen)
                    }
                }
            }
        };
        self.writes_down(with, move |asked| asked.is_settled(seen, then))
            .await;
    }

    /// Changes what is remembered of a board, whether or not it is looked at now, and answers with it; none where it could not be written down.
    async fn kept_of<T: There>(
        &self,
        with: &With<T>,
        open: &Open,
        its_board: &super::Of,
        does: impl FnOnce(&mut Went),
    ) -> Option<Went> {
        let _keeping = self.keeping.lock().await;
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
    pub(super) fn settles_unread<T: There>(
        self: &Arc<Self>,
        with: &With<T>,
        work: &AtWork,
    ) -> Option<JoinHandle<()>> {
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

    async fn says_unread<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<(), Stopped> {
        let went = self.at(with, work, |its| its.kept.went.clone());
        let lists = self.at(with, work, |its| its.stands.lists.iter().cloned().collect());
        let (of, key) = (work.clone(), with.disk.key);
        let done = Arc::new(Mutex::new(None));
        let says = Arc::clone(&done);
        let made = move |here: &Looking, _: Moment| {
            let back = Back {
                waits: &BTreeSet::new(),
                tool: T::TOOL,
                connection: &of.connection,
                board: &of.board,
                goes: &of.followed.goes,
                since: instant(of.followed.since),
                files: None,
                went: &went,
                known: Some(here.known()),
                key: &key,
            };
            let (files, mut unread) = on_unread(&here.board, &back, (&of.followed.name, &lists))?;
            // Once they are written, there is nothing left to say, and this is asked again for that.
            let mut says = held(&says);
            let of: &mut Learned = says.get_or_insert_default();
            of.known.append(&mut unread.known);
            of.stay.append(&mut unread.stay);
            of.anothers.append(&mut unread.anothers);
            of.forms.append(&mut unread.forms);
            of.along.append(&mut unread.along);
            of.owes.append(&mut unread.owes);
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
        let mut said = held(&done).take().unwrap_or_default();
        self.gives_up(with, work, std::mem::take(&mut said.anothers))
            .await;
        self.remembers(with, work, |went| said.is_kept(went)).await;
        Ok(())
    }

    /// Makes the cards of some, and has the board know them. Whether all of them are there or need nothing; none when nothing more may go
    /// now.
    async fn makes_some<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        some: &[New],
    ) -> Result<Option<bool>, Stopped> {
        let Some(rows) = self.at(with, work, |its| its.rows.clone()) else {
            return Ok(None);
        };
        // For the lists, the labels and the people as they are now.
        let what = What::Cards(BTreeSet::new(), rows);
        let Some(look) = self.looks(with, work, what, (None, false)).await? else {
            return Ok(None);
        };
        let there = (Arc::clone(&look.source), Arc::new(T::labels(&look)));
        let mut asks = with.trello.requests(&look, &[]);
        let (mut placed, mut made) = (Vec::new(), BTreeSet::new());
        let mut then = Ok(Some(true));
        for new in some {
            let came = match self
                .makes_one(with, work, new, &there, (&mut asks, &mut placed))
                .await
            {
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
                        its.stands.made = Some(instant(now()));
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

    /// Asks for one card, once nobody else does. That it may be, and what it says, is read right before, and again when the tool wanted a pause.
    async fn makes_one<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        new: &New,
        (source, labels): &AsRead,
        (asks, placed): (&mut T::Requests<'_>, &mut Vec<(String, String, InList)>),
    ) -> Result<Came, Stopped> {
        let stays = |why, field| {
            let number = new.number;
            Came::Stays(Stayed::new(number, why, field))
        };
        let asking = &with.disk.asking;
        for tries in 1.. {
            // Until what came of it is written down.
            let turn = asking.turn().await;
            let hidden = hides(asking, Where::<T>::Here(work, new)).await;
            // After that, because a file that can be read by now has another request in it.
            let asked = asking.now();
            if asked.open.is_some() || !asked.before.is_over || !matches!(hidden, Ok((None, _))) {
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
            let read = reads(
                with,
                &work,
                (went.clone(), Waits::default()),
                move |board, back| {
                    let (source, labels, placed) = &of;
                    // One that takes no more changes has its card and cannot say so.
                    let is_made = asked.made_for(&team, &id).is_some() && !back.went.making.contains_key(&id);
                    if asked.is_unclear(&team, &id).is_some() || is_made {
                        return None;
                    }
                    new_card(
                        board,
                        (back, since),
                        (source.boards.first()?, labels),
                        &id,
                        placed,
                    )
                },
            );
            let (card, making) = match read.await? {
                None => return Ok(Came::NotDue),
                Some(Err((why, field))) => return Ok(stays(why, field)),
                Some(Ok(made)) => made,
            };
            let mark = with.trello.mark(&new.id);
            let Some(write) = asks.makes(&card, mark.as_deref()) else {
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
                mark,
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
                let is_due = reads(with, &work, (went, Waits::default()), move |board, back| {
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
            let NotDone {
                why: trouble,
                says,
                wants,
            } = match with.trello.makes(&write).await {
                Ok(Some(made)) => {
                    let id = made.id.clone();
                    let its = Making { card: made, ..making };
                    // First with its board: what is open there is settled by that after a stop.
                    let then = Then::Is(Box::new(its.clone()));
                    let is_kept = self.remembers(with, &work, |went| {
                        went.making.insert(new.id.clone(), its);
                    });
                    if is_kept.await {
                        self.writes_down(with, |asked| asked.is_settled(BTreeSet::new(), then))
                            .await;
                    } else {
                        asking.loses();
                    }
                    drop(turn);
                    asks.became(&new.id, &id);
                    placed.push((new.id.clone(), card.list.clone(), card.place.clone()));
                    return Ok(Came::Made(id));
                }
                // It says nothing that could be read of the card.
                Ok(None) => Trouble::Unread.into(),
                Err(not) => not,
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
                _ => {
                    let why = if wants.is_empty() {
                        Stays::Refused
                    } else {
                        Stays::Wants
                    };
                    let stays = self.at(with, &work, |its| its.gets_none(new.number, why));
                    return Ok(Came::Stays(Stayed {
                        asks: wants,
                        says,
                        ..stays
                    }));
                }
            }
        }
        Ok(Came::Stopped)
    }

    /// Those that a card can be asked for now, and whether others are to be tried again. Each of the rest says why it gets none now.
    async fn sorts<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        new: Vec<New>,
    ) -> Result<(Vec<New>, bool), Stopped> {
        if new.is_empty() {
            return Ok((new, false));
        }
        let asking = &with.disk.asking;
        // In this order: what is settled meanwhile is in both then.
        let (asked, is_waiting, is_unread) = (asking.now(), asking.is_lost(), asking.is_unread());
        let elsewhere = self.of_others(with, work).await?;
        let (mut free, mut is_left) = (Vec::new(), is_waiting);
        for new in new {
            // It is told to its work item, and then this board has none to make.
            let stays = |why| Stayed::new(new.number, why, None);
            if elsewhere.contains_key(&new.id) {
                // One that is full can never say that it has it, so it says that here. The board of another's card may not be read for long.
                let why = if new.is_full { Stays::Full } else { Stays::Waits };
                self.at(with, work, |its| its.stays_here(stays(why)));
                is_left |= !new.is_full;
                continue;
            }
            if let Some(unclear) = asked.is_unclear(&work.team_ref, &new.id) {
                self.at(with, work, |its| its.stays_here(not_known_of(&new, unclear)));
                continue;
            }
            self.at(with, work, |its| {
                let failed = its.failing.get(&new.id).map_or(0, |(times, _)| *times);
                if is_waiting {
                    let why = if is_unread { Stays::Unread } else { Stays::Waits };
                    its.stays_here(stays(why));
                } else if failed >= FAILS_UNTIL_SAID {
                    its.stays_here(its.gets_none(new.number, Stays::Refused));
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
    async fn of_others<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
    ) -> Result<BTreeMap<String, String>, Stopped> {
        let its = |of: &super::Of| {
            let its = held(&self.its);
            its.get(of).map(|its| its.kept.went.making.clone())
        };
        let is_other = |other: &AtWork| {
            other.tool == work.tool && other.team_ref == work.team_ref && of(other) != of(work)
        };
        made_on_all(&with.disk, &with.engine, is_other, its).await
    }

    /// The cards that nothing is said of yet on a board: any that can be the one that is asked for, and those of other boards' work items.
    pub(super) async fn awaited<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<Awaited, Stopped> {
        // What is asked for first: once it is not open any more, the boards have it.
        let awaited = with.disk.asking.awaited(BTreeSet::new());
        let mut cards = awaited.cards;
        cards.extend(self.of_others(with, work).await?.into_values());
        Ok(Awaited { cards, ..awaited })
    }

    /// Of the cards that were left alone on a board, those that something can be said of now.
    pub(super) async fn is_known_by_now<T: There>(&self, with: &With<T>, work: &AtWork) -> BTreeSet<String> {
        let mut cards = self.at(with, work, |its| its.kept.left_alone.clone());
        if !cards.is_empty() {
            match self.awaited(with, work).await {
                Ok(awaited) => {
                    // One of which it is not known can be as new as any.
                    let made_at = |card: &String| T::made_at(card).unwrap_or_else(|| instant(now()));
                    cards.retain(|card| !awaited.has(card, made_at(card), None));
                }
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

    /// That it was asked for and the tool made none. What it was to become there tells that from a comment of a card that is there.
    fn gets_none(&self, number: i64, why: Stays) -> Stayed {
        Stayed {
            kind: { self.stands.new_as.as_ref() }.map(|(_, name)| name.clone()),
            ..Stayed::new(number, why, None)
        }
    }

    /// No answer came for a card. It is left alone for longer each time, and its work item says so once that is no chance any more.
    fn fails_for(&mut self, new: &New) {
        let had = self.failing.get(&new.id).map_or(0, |(times, _)| *times);
        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(had));
        let until = Instant::now() + wait.min(LEFT_AT_MOST);
        self.failing.insert(new.id.clone(), (had + 1, until));
        if had + 1 >= FAILS_UNTIL_SAID {
            self.stays_here(self.gets_none(new.number, Stays::Refused));
        }
    }
}
