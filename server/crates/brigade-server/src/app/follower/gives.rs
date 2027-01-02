//! Puts the files that somebody adds to a work item here on its card there, one after the other, and takes off it there what was put
//! there from here and is removed here. What somebody there takes off of these goes here too.
//!
//! It goes on beside the looks and beside the files that come, and holds none of them up. Which file is which there stands on the team's
//! board itself, so a server that is started anew sends none twice: before one goes, its card is read, and one that hangs there already,
//! because an answer was lost, does not go again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use brigade_board::Board;
use brigade_board::elsewhere::{ARCHIVED, STANDS_OPEN};
use brigade_board::time::Instant as Moment;
use brigade_connect::attached::{
    By, Gives as ToGive, Goes, Hangs, gives, hung, items, on_their_way, removed_here, to_go_off, went,
};
use brigade_connect::back::Went;
use brigade_connect::follow::is_for_others;
use brigade_connect::source::{Attached, Kept, SourcePerson, Tool};
use brigade_core::Code;
use brigade_core::connections::{Since, Stage};
use brigade_core::people::instant;
use brigade_core::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use super::super::arrivals::{Of, Stopped};
use super::super::filed::{Going, aside};
use super::files::{Named, is_read, or_full, with_board, writes};
use super::{
    FAILS_IN_A_ROW, FAILS_UNTIL_SAID, Follower, LEFT_AT_MOST, LEFT_FIRST, WHOLE_EVERY, With, held, of,
    times_of,
};
use crate::engine::AtWork;
use crate::note::now;
use crate::store::Store;
use crate::tool::There;
use crate::trello::{TRIES, Trouble};

/// How far ahead a date may lie for a text to wait for its file: a clock that is a little wrong.
const AHEAD_AT_MOST: Duration = Duration::from_secs(5 * 60);

/// For how long nothing is tried again of a file that the tool did not take.
const REFUSED_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// How the files stand that were added here, for the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    /// The largest file that the tool takes on this board, where it said that one was too large.
    pub limit: Option<u64>,
    /// By the numbers of the work items.
    pub items: BTreeMap<i64, AtItem>,
    /// The numbers of those that take all their files along and whose cards were read: what goes of them is said with the others.
    pub along: BTreeSet<i64>,
    /// When the board was read that it is said of.
    pub at: Timestamp,
}

/// What there is to say of the files of one work item and its card.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AtItem {
    /// How many are on their way there.
    #[serde(skip_serializing_if = "is_none")]
    pub going: usize,
    /// Those that are too large there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub large: Vec<Named>,
    /// How many were removed here and hang there still.
    #[serde(skip_serializing_if = "is_none")]
    pub still: usize,
    /// The ids here of those that are here and hang there no more.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

impl Given {
    /// How the files that were added here stand, for the app. `since` is from when they go there, by whom.
    pub fn told(&self, since: Option<&Since<String>>) -> Value {
        let mut all = json!({"at": self.at.rfc3339()});
        if let Some(since) = since {
            all["by"] = json!(since.is);
            all["since"] = json!(since.since.rfc3339());
        }
        if let Some(limit) = self.limit {
            all["limit"] = json!(limit);
        }
        if !self.items.is_empty() {
            let items = self.items.iter().map(|(number, item)| {
                let mut one = json!(item);
                one["number"] = json!(number);
                one
            });
            all["items"] = items.collect();
        }
        all
    }
}

/// Where the team's board stood, and since when its files and its changes go there.
type Stood = (Option<u64>, [Option<Timestamp>; 2]);

/// What is known of the files that go to a board there.
#[derive(Default)]
pub struct Gives {
    is_at_work: bool,
    /// A look saw something since.
    pub(super) is_new: bool,
    /// How it stood when it was last gone through.
    stood: Option<Stood>,
    /// Since when files went there when the texts were last gone through: with another word those that wait may go, or have to.
    had: Option<Option<Timestamp>>,
    /// The ids there of the files that were known to go off a card when it was last gone through.
    going_off: BTreeSet<String>,
    /// When there is something to be done next though nothing changed.
    next: Option<Instant>,
    /// What had no answer, by the file's id here or the card's there: how often in a row, and until when it is left alone.
    failing: BTreeMap<String, (u32, Instant)>,
    /// The files that the tool did not take, by their ids here, and until when they are not tried again.
    refused: BTreeMap<String, Instant>,
    /// The smallest file that was too large there, and until when that is believed.
    too_large: Option<(u64, Instant)>,
    /// The ids there of files that were removed here and that are not this account's to take off.
    not_ours: BTreeSet<String>,
    /// When this began, by both clocks. A server that was stopped right before can have left a file on its way there.
    began: Option<(Moment, Instant)>,
}

impl Gives {
    /// So much time goes by.
    #[cfg(test)]
    pub fn goes_by(&mut self, time: Duration) {
        let back = |at: &mut Instant| *at = at.checked_sub(time).unwrap();
        self.next.iter_mut().for_each(back);
        self.failing.values_mut().for_each(|(_, at)| back(at));
        self.refused.values_mut().for_each(back);
        self.too_large.iter_mut().for_each(|(_, at)| back(at));
        self.began.iter_mut().for_each(|(_, at)| back(at));
    }

    fn is_due(&self, stood: Stood) -> bool {
        let is_time = self.next.is_none_or(|next| next <= Instant::now());
        !self.is_at_work && (self.is_new || is_time || self.stood != Some(stood))
    }

    fn is_too_large(&self, size: u64) -> bool {
        self.too_large.is_some_and(|(smallest, _)| size >= smallest)
    }

    /// Whether a file is not going, however long it is waited for.
    pub(super) fn stays(&self, id: &str, size: u64) -> bool {
        self.refused.contains_key(id) || self.is_too_large(size)
    }

    fn is_left_alone(&self, id: &str) -> bool {
        let failed = self.failing.get(id);
        self.not_ours.contains(id) || failed.is_some_and(|(_, until)| *until > Instant::now())
    }

    /// Whether it had no answer so often that it is said.
    fn is_slow(&self, id: &str) -> bool {
        let failed = self.failing.get(id);
        failed.is_some_and(|(times, _)| *times >= FAILS_UNTIL_SAID)
    }

    /// Leaves alone for a moment what was to go before this began, because it can be on its way there still, and what was added by a clock
    /// that is ahead of this one until this one is there: what hangs on a card is known by when it was put there. For one that is far ahead
    /// no text waits. None goes of those that were here `before` an owner had files go, whatever their dates say, but for
    /// those that go along with a new card. Whether there is a new one for which none waits is the answer.
    pub(super) fn lets_arrive(&mut self, all: &[SinceWhen], before: &BTreeSet<String>) -> bool {
        let mut is_new = false;
        let here = instant(now()).seconds;
        for (id, at, is_of_all) in all {
            let ahead = Duration::from_secs(u64::try_from(at.seconds - here).unwrap_or_default());
            let is_before = !is_of_all && before.contains(id);
            if ahead > AHEAD_AT_MOST || is_before {
                let wait = if is_before {
                    REFUSED_FOR
                } else {
                    ahead.min(REFUSED_FOR)
                };
                let until = Instant::now() + wait;
                is_new |= self.refused.insert(id.clone(), until).is_none();
            } else if !ahead.is_zero() {
                self.failing
                    .entry(id.clone())
                    .or_insert((0, Instant::now() + ahead));
            }
        }
        let Some((began, at)) = self.began else {
            return is_new;
        };
        let until = at + LEFT_FIRST;
        if until > Instant::now() {
            for (id, ..) in all.iter().filter(|(_, at, _)| *at <= began) {
                self.failing.entry(id.clone()).or_insert((0, until));
            }
        }
        is_new
    }

    /// Something had no answer. How often in a row that is.
    fn fails(&mut self, id: &str) -> u32 {
        let had = self.failing.get(id).map_or(0, |(times, _)| *times);
        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(had));
        let until = Instant::now() + wait.min(LEFT_AT_MOST);
        self.failing.insert(id.to_owned(), (had + 1, until));
        // What there is to do was worked out before, with no word of this.
        self.next = Some(self.next.map_or(until, |next| next.min(until)));
        had + 1
    }

    /// Forgets what is over by now.
    pub(super) fn forgets(&mut self) {
        let now = Instant::now();
        self.refused.retain(|_, until| *until > now);
        self.too_large = self.too_large.filter(|(_, until)| *until > now);
    }
}

/// The files for which a text waits that shows them, as it is known without asking.
#[derive(Default)]
pub(super) struct Waits {
    since: Option<Moment>,
    /// The open cards there that can be read.
    open: BTreeSet<String>,
    /// Those that do not go, or not soon.
    not: BTreeSet<String>,
    /// Whatever is as large as this does not.
    too_large: Option<u64>,
}

impl Waits {
    /// The ids here of the files that are on their way.
    pub fn on(&self, board: &Board, of: (Tool, &str), went: &Went) -> BTreeSet<String> {
        let Some(since) = self.since else {
            return BTreeSet::new();
        };
        let mut all = on_their_way(board, of, &self.open, (since, &went.along));
        all.retain(|id| !self.not.contains(id));
        if let Some(most) = self.too_large {
            let files = board.items().flat_map(|item| &item.files);
            for file in files.filter(|file| file.size.unsigned_abs() >= most) {
                all.remove(&file.id);
            }
        }
        all
    }
}

/// Since when what is added to a board here goes there: not at all where the team has files off, or the server keeps none.
pub(super) fn gives_since<T: There>(with: &With<T>, work: &AtWork) -> Option<Timestamp> {
    let may = with.store.is_some() && work.is_on && work.has_files && work.followed.may_give();
    work.followed
        .gives
        .as_ref()
        .filter(|_| may)
        .map(|gives| gives.since)
}

/// Since when what is changed here goes there. That a file is removed which was put there from here is such a change, also where the team
/// has its files off by now, or this board's.
fn changes_since(work: &AtWork) -> Option<Timestamp> {
    let may = work.is_on && work.followed.is == Stage::Here;
    work.followed
        .writes
        .as_ref()
        .filter(|_| may)
        .map(|writes| writes.since)
}

fn goes<T: There>(with: &With<T>, work: &AtWork) -> Goes {
    Goes {
        files: gives_since(with, work).map(instant),
        changes: changes_since(work).map(instant),
        along: None,
    }
}

/// Whether files still go there, by the same act of its owner.
async fn may_give<T: There>(with: &With<T>, work: &AtWork) -> Result<bool, Stopped> {
    let now = is_read(with, work).await?;
    let since = now.and_then(|now| gives_since(with, &now));
    Ok(since.is_some() && since == gives_since(with, work))
}

/// The files that go to a board there now, until this ends.
struct AtGives(Arc<Follower>, Of);

impl Drop for AtGives {
    fn drop(&mut self) {
        if let Some(its) = held(&self.0.its).get_mut(&self.1) {
            its.gives.is_at_work = false;
        }
    }
}

/// A card with something to do.
struct Due {
    card: String,
    /// Something is to be taken off it, which comes before all that is to be put anywhere.
    takes_off: bool,
    /// Whether it is open there: on any other nothing new is put.
    is_open: bool,
    /// The files that the last look did not find there any more, by their ids here.
    off: BTreeSet<String>,
}

/// The id here of a file that is to go, since when it is here, and whether it goes whenever that was: its card was made for its work item.
pub(super) type SinceWhen = (String, Moment, bool);

/// What became of a card or of one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum One {
    Done,
    /// Nothing came of it now, and it is not tried again before something is another.
    Not,
    /// No answer came.
    Failed,
    /// It may go no more, or nothing can be asked now.
    Stopped,
}

/// Whether a file is still to be put on its card, right before that is done.
enum Puts {
    Yes,
    /// It is not here any more, or its card is another board's by now.
    No,
    /// Something was removed here meanwhile, which goes off its card first.
    Later,
}

impl Follower {
    /// Has the texts gone through again when files go there since another word than before, or no more.
    pub(super) fn sees_yes<T: There>(&self, with: &With<T>, work: &AtWork) {
        let since = gives_since(with, work);
        self.at(with, work, |its| {
            if its.gives.had.replace(since).is_some_and(|had| had != since) {
                (its.settled, its.is_anew) = (None, true);
            }
        });
    }

    /// Whether there is something to be seen to of the files that go to a board there.
    pub(super) fn has_gives_due<T: There>(&self, with: &With<T>, work: &AtWork) -> bool {
        let is_for_files = with.store.is_some() && work.has_files;
        let since = [gives_since(with, work), changes_since(work)];
        self.at(with, work, |its| {
            if !is_for_files {
                its.stands.given = None;
            }
            let is_ready = its.files.cards.is_some() || !is_for_files && since[1].is_some();
            is_ready && its.gives.is_due((work.stands_at, since))
        })
    }

    /// For which files a text of the board waits.
    pub(super) fn waits<T: There>(&self, with: &With<T>, work: &AtWork) -> Waits {
        self.at(with, work, |its| {
            let gives = &its.gives;
            let slow: BTreeSet<&String> = gives.failing.keys().filter(|id| gives.is_slow(id)).collect();
            Waits {
                since: gives_since(with, work).map(instant),
                open: { its.files.cards.iter() }
                    .flat_map(|cards| cards.keys())
                    // A card that cannot be read takes none of its files either.
                    .filter(|card| !slow.contains(card))
                    .cloned()
                    .collect(),
                not: { gives.refused.keys().chain(slow.iter().copied()) }
                    .cloned()
                    .collect(),
                too_large: gives.too_large.map(|(smallest, _)| smallest),
            }
        })
    }

    /// A text that waited for a file goes without it, or the next time.
    fn waits_no_more<T: There>(&self, with: &With<T>, work: &AtWork) {
        self.at(with, work, |its| (its.settled, its.is_anew) = (None, true));
        self.look();
    }

    /// Sees to the files that go to a board there until there is nothing more to be done now. Only one does at a time.
    pub(super) async fn gives_files<T: There>(
        self: &Arc<Self>,
        with: &With<T>,
        work: &AtWork,
    ) -> Result<(), Stopped> {
        if !self.has_gives_due(with, work) {
            return Ok(());
        }
        self.at(with, work, |its| its.gives.is_at_work = true);
        let _at_gives = AtGives(Arc::clone(self), of(work));
        let given = self.gives_all(with, work).await;
        if given.is_err() {
            self.at(with, work, |its| {
                its.gives.next = Some(Instant::now() + LEFT_FIRST);
            });
        }
        given
    }

    async fn gives_all<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<(), Stopped> {
        let mut in_a_row = 0;
        while let Some(work) = is_read(with, work).await? {
            let due = self.judges(with, &work).await?;
            if due.is_empty() {
                return Ok(());
            }
            let is_free = self.at(with, &work, |its| {
                let is_free = its.until.is_none_or(|until| until <= Instant::now());
                is_free && its.barred.is_none()
            });
            let mut is_over = !is_free || !super::is_its_turn(&work);
            let mut did = false;
            for due in &due {
                if is_over {
                    break;
                }
                match self.sees_to_card(with, &work, due).await? {
                    One::Done => (did, in_a_row) = (true, 0),
                    One::Not => in_a_row = 0,
                    One::Failed => in_a_row += 1,
                    One::Stopped => is_over = true,
                }
                is_over |= in_a_row == FAILS_IN_A_ROW;
                // What was changed here or there meanwhile comes first.
                if self.at(with, &work, |its| its.gives.is_new) {
                    break;
                }
            }
            if is_over {
                self.at(with, &work, |its| {
                    its.gives.next = Some(Instant::now() + LEFT_FIRST)
                });
                return Ok(());
            }
            if !did && !self.at(with, &work, |its| its.gives.is_new) {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Which cards have something to do, by what the last look saw and the team's board as it stands, and how it stands with them.
    async fn judges<T: There>(&self, with: &With<T>, work: &AtWork) -> Result<Vec<Due>, Stopped> {
        let since = goes(with, work);
        let stood = (work.stands_at, [gives_since(with, work), changes_since(work)]);
        let is_for_files = with.store.is_some() && work.has_files;
        let (cards, along) = self.at(with, work, |its| {
            its.gives.is_new = false;
            its.gives.began.get_or_insert((instant(now()), Instant::now()));
            its.gives.stood = Some(stood);
            its.gives.forgets();
            let cards = its.files.cards.clone().filter(|_| is_for_files);
            (cards.unwrap_or_default(), its.kept.went.along.clone())
        });
        let (connection, of, at) = (work.connection.clone(), work.board.clone(), now());
        let judged = with_board(with, work, move |here| {
            let all = items(&here.board, (T::TOOL, &connection));
            let all = all.into_iter().filter(|(_, item)| {
                let from = item.elsewhere.as_ref();
                from.is_some_and(|from| {
                    from.board_id == of && [STANDS_OPEN, ARCHIVED].contains(&from.stands.as_str())
                })
            });
            let all = all.map(|(card, item)| {
                let going_off: Vec<String> = to_go_off(item, since.changes)
                    .map(|file| file.went.clone())
                    .collect();
                let mut judged = match cards.get(card) {
                    // Of one of which only the number of its files is known, they are asked for where something may have to be done.
                    Some(hangs) if hangs.all.is_empty() && hangs.count > 0 => {
                        let open = BTreeSet::from([card.to_owned()]);
                        let goes = since.files.map(|since| {
                            on_their_way(&here.board, (T::TOOL, &connection), &open, (since, &along))
                        });
                        Judged {
                            unread: goes.is_some_and(|goes| !goes.is_empty()),
                            ..Judged::default()
                        }
                    }
                    Some(hangs) => Judged::of(&gives(hangs, item, T::TOOL, since.to(card, &along))),
                    // What hangs on an archived one is not looked at with the board. Where something is to be taken off, it is read then.
                    None => {
                        let (_, still) = removed_here(item, since.changes);
                        Judged {
                            unseen: true,
                            still,
                            ..Judged::default()
                        }
                    }
                };
                judged.going_off = going_off;
                (card.to_owned(), item.number, judged)
            });
            all.filter(|(.., its)| !its.is_nothing()).collect::<Vec<_>>()
        });
        let judged = judged.await?;
        let since: Vec<_> = judged.iter().flat_map(|(.., one)| one.since.clone()).collect();
        if self.at(with, work, |its| {
            its.gives.lets_arrive(&since, &work.followed.before)
        }) {
            self.waits_no_more(with, work);
        }
        Ok(self.at(with, work, |its| {
            let is_barred = its.barred.is_some();
            let gives = &its.gives;
            let mut given = Given {
                at,
                ..Given::default()
            };
            let (mut due, mut going_off) = (Vec::new(), BTreeSet::new());
            for (card, number, its) in judged {
                if its.is_along {
                    given.along.insert(number);
                }
                let takes_off = its.going_off.iter().any(|id| !gives.is_left_alone(id));
                // Whoever removed it means that nobody shall see it, so it is said where it does not go off.
                let is_stuck = |id: &&String| {
                    is_barred || gives.not_ours.contains(*id) || gives.is_slow(id) || gives.is_slow(&card)
                };
                let stuck = its.going_off.iter().filter(is_stuck).count();
                going_off.extend(its.going_off);
                let mut at = AtItem {
                    still: its.still + stuck,
                    off: its.not_there,
                    ..AtItem::default()
                };
                let mut is_due =
                    takes_off || its.unread || its.others.iter().any(|id| !gives.is_left_alone(id));
                for (id, name, size) in its.go {
                    if gives.is_too_large(size) {
                        at.large.push(Named { name, size });
                    } else if !gives.refused.contains_key(&id) {
                        at.going += 1;
                        is_due |= !gives.is_left_alone(&id);
                    }
                }
                if is_due && !gives.is_left_alone(&card) {
                    due.push(Due {
                        card,
                        takes_off,
                        is_open: !its.unseen,
                        off: its.off,
                    });
                }
                if at != AtItem::default() {
                    given.items.insert(number, at);
                }
            }
            let is_large = given.items.values().any(|item| !item.large.is_empty());
            let smallest = gives.too_large.filter(|_| is_large).map(|(smallest, _)| smallest);
            given.limit =
                smallest.and_then(|size| T::LARGEST.iter().rev().copied().find(|most| *most < size));
            its.stands.given = is_for_files.then_some(given);
            its.gives.not_ours.retain(|id| going_off.contains(id));
            its.gives.going_off = going_off;
            due.sort_by_key(|due: &Due| !due.takes_off);
            let waits = its.gives.failing.values().map(|(_, until)| *until);
            let waits = waits.chain(its.gives.refused.values().copied());
            let waits = waits.chain(its.gives.too_large.map(|(_, until)| until));
            let now = Instant::now();
            let next = waits.filter(|until| *until > now).min();
            its.gives.next = Some(next.unwrap_or(now + WHOLE_EVERY).min(now + WHOLE_EVERY));
            due
        }))
    }

    /// Sees to one card, which is read before: what hangs there now is what counts.
    async fn sees_to_card<T: There>(&self, with: &With<T>, work: &AtWork, due: &Due) -> Result<One, Stopped> {
        let card = &due.card;
        let (there, account) = match with.trello.attachments(work, card).await {
            Ok(all) => all,
            Err(trouble) => return Ok(self.fails(with, work, card, trouble)),
        };
        // The next look says where it went. Nobody said yes to what is there.
        if there.board != work.board {
            return Ok(One::Not);
        }
        let times = times_of(work);
        let all: Vec<Attached> = { there.all.into_iter() }
            .filter(|one| matches!(one.is, Kept::There { .. }))
            .map(|one| Attached {
                is_own: one.is_own && !is_for_others(one.at, &times),
                ..one
            })
            .collect();
        let hangs = Hangs {
            count: all.len() + there.told.len(),
            all,
            told: there.told,
            ..Hangs::default()
        };
        let mut since = self.at(with, work, |its| goes(with, work).to(card, &its.kept.went.along));
        since.files = since.files.filter(|_| due.is_open && there.is_open);
        let (of, connection, its) = (card.clone(), work.connection.clone(), hangs.clone());
        let judged = with_board(with, work, move |here| {
            let item = items(&here.board, (T::TOOL, &connection)).remove(of.as_str());
            item.map(|item| Does::of(&gives(&its, item, T::TOOL, since)))
        });
        let Some(does) = judged.await? else {
            return Ok(One::Not);
        };
        self.at(with, work, |its| its.gives.failing.remove(card));
        // What the last look has of it is older. One of which it had only the number of its files is known from now on.
        self.at(with, work, |its| {
            let had = its.files.cards.as_mut().and_then(|cards| cards.get_mut(card));
            if let Some(had) = had {
                (had.all, had.count) = (hangs.all.clone(), hangs.count);
            }
        });
        let is_ours = |id: &str| hangs.all.iter().any(|one| one.is_own && one.id == id);

        let mut is = One::Not;
        for (file, id) in &does.are_there {
            is = self.is_there(with, work, card, (file, id)).await?.or(is);
        }
        for (file, _) in does.off_here.iter().filter(|(file, _)| due.off.contains(file)) {
            is = self
                .takes_off_here(with, work, card, (file, &account))
                .await?
                .or(is);
        }
        for file in &does.gone {
            is = self.is_there(with, work, card, (file, "")).await?.or(is);
        }
        for (file, id) in &does.off_there {
            if self.at(with, work, |its| its.gives.is_left_alone(id)) {
                continue;
            }
            // Whatever the board says: what somebody there attached is not ours to take off, nor what another account of ours did.
            if !is_ours(id) {
                self.at(with, work, |its| {
                    its.gives.not_ours.insert(id.clone());
                    its.gives.is_new = true;
                });
                continue;
            }
            match self.takes_off_there(with, work, card, (file, id)).await? {
                One::Done => is = One::Done,
                One::Not => {}
                stopped => return Ok(stopped),
            }
        }
        let Some(store) = &with.store else { return Ok(is) };
        if self.at(with, work, |its| {
            its.gives.lets_arrive(&does.since, &work.followed.before)
        }) {
            self.waits_no_more(with, work);
        }
        for (file, name, size, kind) in &does.go {
            let is_kept =
                |its: &mut super::Its| its.gives.stays(file, *size) || its.gives.is_left_alone(file);
            if self.at(with, work, is_kept) {
                continue;
            }
            // What was changed here or there meanwhile comes first.
            if self.at(with, work, |its| its.gives.is_new) {
                return Ok(is);
            }
            match self
                .puts_there(with, work, store, card, (file, name, kind))
                .await?
            {
                One::Done => is = One::Done,
                One::Not => {}
                stopped => return Ok(stopped),
            }
        }
        Ok(is)
    }

    /// What a trouble with one thing means for the rest: it alone is left for a while, or nothing goes now.
    fn fails<T: There>(&self, with: &With<T>, work: &AtWork, id: &str, trouble: Trouble) -> One {
        if trouble.is_of_all() {
            return One::Stopped;
        }
        if self.at(with, work, |its| its.gives.fails(id)) == FAILS_UNTIL_SAID {
            self.waits_no_more(with, work);
        }
        One::Failed
    }

    /// Remembers that a file of ours hangs on a card, which the last look does not know.
    fn hangs<T: There>(&self, with: &With<T>, work: &AtWork, card: &str, one: &Attached) {
        self.at(with, work, |its| {
            let hangs = its.files.cards.as_mut().and_then(|cards| cards.get_mut(card));
            if let Some(hangs) = hangs.filter(|hangs| hangs.all.iter().all(|had| had.id != one.id)) {
                hangs.all.push(one.clone());
                hangs.count = hangs.count.max(hangs.all.len());
            }
        });
    }

    /// Writes down here under which id a file hangs on its card, or, with none, that it does no more. It can have been removed here
    /// meanwhile.
    async fn is_there<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        card: &str,
        (file, id): (&str, &str),
    ) -> Result<One, Stopped> {
        let (card, connection) = (card.to_owned(), work.connection.clone());
        let (file, id) = (file.to_owned(), id.to_owned());
        let written = writes(with, work, move |here, at| {
            let Some(item) = items(&here.board, (T::TOOL, &connection)).remove(card.as_str()) else {
                return Ok(None);
            };
            let mut all = item.files.iter().chain(&item.files_gone);
            let Some(file) = all.find(|one| one.id == file && one.went != id) else {
                return Ok(None);
            };
            or_full(hung(item, (T::TOOL, &connection), file, (&id, at)))
        });
        Ok(if written.await? { One::Done } else { One::Not })
    }

    /// Takes a file of ours off its work item, because somebody took it off its card.
    async fn takes_off_here<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        card: &str,
        (file, account): (&str, &str),
    ) -> Result<One, Stopped> {
        let off = self.at(with, work, |its| its.files.off.clone());
        let since = goes(with, work).files;
        let (card, connection) = (card.to_owned(), work.connection.clone());
        let (file, account) = (file.to_owned(), account.to_owned());
        let written = writes(with, work, move |here, at| {
            let item = items(&here.board, (T::TOOL, &connection)).remove(card.as_str());
            let file = item.and_then(|item| Some((item, item.files.iter().find(|one| one.id == file)?)));
            let Some((item, file)) = file else {
                return Ok(None);
            };
            let (person, when) = match off.get(&file.went) {
                // We did, before somebody here put it back.
                Some((person, _)) if person.id == account => {
                    return or_full(hung(item, (T::TOOL, &connection), file, ("", at)));
                }
                // Files were off then, and what was on each side stays.
                Some((_, when)) if since.is_none_or(|since| *when < since) => {
                    return or_full(hung(item, (T::TOOL, &connection), file, ("", at)));
                }
                Some((person, when)) => (person.clone(), *when),
                None => (SourcePerson::default(), at),
            };
            let by = By {
                name: &person.name,
                id: &person.id,
                at: when,
                is_old: false,
            };
            or_full(went(item, (T::TOOL, &connection), file, by))
        });
        Ok(if written.await? { One::Done } else { One::Not })
    }

    /// Takes a file of ours off its card, because somebody removed it here.
    async fn takes_off_there<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        card: &str,
        (file, id): (&str, &str),
    ) -> Result<One, Stopped> {
        let Some(write) = T::takes_off(card, id) else {
            return self.is_there(with, work, card, (file, "")).await;
        };
        // That changes still go there is asked right before.
        let told = self.tells_one(with, work, &write).await?;
        if matches!(told, super::One::Taken | super::One::Failed(_)) {
            self.at(with, work, |its| its.did_itself(card));
        }
        match told {
            super::One::Taken => {}
            super::One::Stopped => return Ok(One::Stopped),
            super::One::NotTaken(_) if self.is_barred(with, work).await => return Ok(One::Stopped),
            // Where somebody there was faster, the card says so the next time.
            super::One::NotTaken(_) | super::One::Failed(_) => {
                return Ok(self.fails(with, work, id, Trouble::Down));
            }
        }
        self.at(with, work, |its| {
            its.gives.failing.remove(id);
            let hangs = its.files.cards.as_mut().and_then(|cards| cards.get_mut(card));
            if let Some(hangs) = hangs {
                hangs.all.retain(|one| one.id != id);
                hangs.count = hangs.all.len();
            }
        });
        self.is_there(with, work, card, (file, "")).await?;
        Ok(One::Done)
    }

    /// Puts one file on its card, at its turn. The owner can have it stop while many are on their way: it is asked right before each, and
    /// again when the tool wanted a pause, and so is where the card is.
    async fn puts_there<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        store: &Arc<Store>,
        card: &str,
        (file, name, kind): (&str, &str, &str),
    ) -> Result<One, Stopped> {
        // It can be long in coming from where it is kept, so it is at hand before anybody is asked whether it goes.
        let (team_ref, id) = (work.team_ref.clone(), file.to_owned());
        let opened = aside(store, team_ref, move |store, team_ref| {
            store.give(team_ref, &id, false)
        })
        .await;
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) if error.code == Code::NotFound => {
                // It is not here, whatever the board says.
                self.stays_here(with, work, file);
                return Ok(One::Not);
            }
            // Where it is kept does not answer: another time.
            Err(_) => return Ok(self.fails(with, work, file, Trouble::Down)),
        };
        let mut tries = 0;
        loop {
            tries += 1;
            // Somebody there can have moved or archived the card since it was read. Nobody said yes to another board.
            match with.trello.attachments(work, card).await {
                Ok((there, _)) if there.board == work.board && there.is_open => {}
                Ok(_) => {
                    self.at(with, work, |its| its.gives.is_new = true);
                    return Ok(One::Not);
                }
                Err(trouble) => return Ok(self.fails(with, work, file, trouble)),
            }
            with.trello.turn().await;
            if !may_give(with, work).await? {
                return Ok(One::Stopped);
            }
            match self.is_to_be_put(with, work, card, file).await? {
                Puts::Yes => {}
                Puts::No => return Ok(One::Not),
                Puts::Later => {
                    self.at(with, work, |its| its.gives.is_new = true);
                    return Ok(One::Not);
                }
            }
            let going = Going::of(Arc::clone(&opened.file), opened.size);
            let trouble = match with.trello.gives(card, (name, kind), going).await {
                Ok(one) => {
                    self.at(with, work, |its| {
                        its.did_itself(card);
                        its.gives.failing.remove(file);
                    });
                    self.hangs(with, work, card, &one);
                    self.is_there(with, work, card, (file, &one.id)).await?;
                    return Ok(One::Done);
                }
                Err(trouble) => trouble,
            };
            return Ok(match trouble {
                Trouble::Busy if tries < TRIES => continue,
                Trouble::TooLarge => {
                    self.at(with, work, |its| {
                        let had = its.gives.too_large.map_or(u64::MAX, |(smallest, _)| smallest);
                        let until = Instant::now() + REFUSED_FOR;
                        its.gives.too_large = Some((had.min(opened.size), until));
                        // Also where the board says of it that it is smaller.
                        its.gives.refused.insert(file.to_owned(), until);
                    });
                    self.waits_no_more(with, work);
                    One::Done
                }
                Trouble::NotTaken | Trouble::Gone | Trouble::Refused if self.is_barred(with, work).await => {
                    One::Stopped
                }
                Trouble::NotTaken | Trouble::Gone => {
                    self.stays_here(with, work, file);
                    One::Not
                }
                trouble => {
                    // It can be there all the same.
                    self.at(with, work, |its| its.did_itself(card));
                    self.fails(with, work, file, trouble)
                }
            });
        }
    }

    /// Whether a file is still to be put on its card, as the team's board says now.
    async fn is_to_be_put<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        card: &str,
        file: &str,
    ) -> Result<Puts, Stopped> {
        let known = self.at(with, work, |its| its.gives.going_off.clone());
        let (card, file) = (card.to_owned(), file.to_owned());
        let (connection, of, changes) = (
            work.connection.clone(),
            work.board.clone(),
            goes(with, work).changes,
        );
        with_board(with, work, move |here| {
            let mut is_here = false;
            for (its, item) in items(&here.board, (T::TOOL, &connection)) {
                let from = item.elsewhere.as_ref().filter(|from| from.board_id == of);
                let Some(from) = from.filter(|from| [STANDS_OPEN, ARCHIVED].contains(&from.stands.as_str()))
                else {
                    continue;
                };
                if to_go_off(item, changes).any(|file| !known.contains(&file.went)) {
                    return Puts::Later;
                }
                let has = || item.files.iter().any(|one| one.id == file && one.went.is_empty());
                is_here |= its == card && from.stands == STANDS_OPEN && has();
            }
            if is_here { Puts::Yes } else { Puts::No }
        })
        .await
    }

    /// A file is not tried again for a while, and no text waits for it.
    fn stays_here<T: There>(&self, with: &With<T>, work: &AtWork, file: &str) {
        self.at(with, work, |its| {
            let until = Instant::now() + REFUSED_FOR;
            its.gives.refused.insert(file.to_owned(), until);
            // It is said of it at once that it is here alone.
            its.gives.is_new = true;
        });
        self.waits_no_more(with, work);
    }
}

impl One {
    /// Something was done where one of two did.
    fn or(self, other: Self) -> Self {
        if self == Self::Done { self } else { other }
    }
}

/// What there is to do for one work item and its card, as [`ToGive`] says, for whoever does not hold the board.
#[derive(Debug, Default, PartialEq, Eq)]
struct Judged {
    /// The id, the name and the size of each that is to go.
    go: Vec<(String, String, u64)>,
    /// The ids of what else is to be done.
    others: Vec<String>,
    since: Vec<SinceWhen>,
    off: BTreeSet<String>,
    /// Its card was not looked at.
    unseen: bool,
    /// Its card is open, and what hangs there was not said.
    unread: bool,
    still: usize,
    /// Its card was read, and was made for it: all its files go along.
    is_along: bool,
    /// The ids here of those that hang there no more.
    not_there: Vec<String>,
    /// The ids there of those that are to be taken off.
    going_off: Vec<String>,
}

impl Judged {
    fn is_nothing(&self) -> bool {
        let is_unseen = Self {
            unseen: self.unseen,
            ..Self::default()
        };
        *self == is_unseen
    }

    fn of(its: &ToGive<'_>) -> Self {
        let ids = |all: &[&brigade_board::files::File]| -> Vec<String> {
            all.iter().map(|file| file.id.clone()).collect()
        };
        let there = its.off_there.iter().map(|file| file.went.clone());
        let known = its.are_there.iter().map(|(file, _)| file.id.clone());
        Self {
            go: { its.go.iter() }
                .map(|file| (file.id.clone(), file.name.clone(), file.size.unsigned_abs()))
                .collect(),
            others: { ids(&its.off_here).into_iter() }
                .chain(ids(&its.gone))
                .chain(there)
                .chain(known)
                .collect(),
            since: since_when(its),
            off: ids(&its.off_here).into_iter().collect(),
            still: its.still,
            is_along: its.all,
            not_there: ids(&its.not_there),
            ..Self::default()
        }
    }
}

/// Since when each is here that is to go.
fn since_when(its: &ToGive<'_>) -> Vec<SinceWhen> {
    let go = its.go.iter();
    go.map(|file| (file.id.clone(), file.at, its.all)).collect()
}

/// The same with all that it takes to do it: the ids here of the files, and what each has beside that.
#[derive(Debug, Default)]
struct Does {
    /// The name, the size and the kind.
    go: Vec<(String, String, u64, String)>,
    since: Vec<SinceWhen>,
    /// The ids there.
    are_there: Vec<(String, String)>,
    off_here: Vec<(String, String)>,
    off_there: Vec<(String, String)>,
    gone: Vec<String>,
}

impl Does {
    fn of(its: &ToGive<'_>) -> Self {
        let both = |all: &[&brigade_board::files::File]| -> Vec<(String, String)> {
            all.iter()
                .map(|file| (file.id.clone(), file.went.clone()))
                .collect()
        };
        let go = its.go.iter().map(|file| {
            let (id, name, kind) = (file.id.clone(), file.name.clone(), file.kind.clone());
            (id, name, file.size.unsigned_abs(), kind)
        });
        let are_there = its.are_there.iter();
        Self {
            go: go.collect(),
            since: since_when(its),
            are_there: are_there
                .map(|(file, id)| (file.id.clone(), id.clone()))
                .collect(),
            off_here: both(&its.off_here),
            off_there: both(&its.off_there),
            gone: its.gone.iter().map(|file| file.id.clone()).collect(),
        }
    }
}
