//! Brings the files that hang on the cards of a board, one after the other, once an owner of the team has said so or has seen that
//! they will come, and takes off here what is taken off there.
//!
//! It goes on beside the looks and holds none of them up. What it found out is in memory alone, but for how often the tool did not
//! give a file: the plan is made anew of what the last look saw and of the team's board as it stands.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use brigade_board::files::FileFields;
use brigade_board::time::Instant as Moment;
use brigade_board::write::{File as Written, Refused as NotMade};
use brigade_connect::arrive::person_name;
use brigade_connect::attached::{By, Hangs, Stays, ToDo, came, files, items, small, to_do, went};
use brigade_connect::follow::with_others;
use brigade_connect::source::{Attached, Gone, GoneFiles, How, SourceCard, SourcePerson};
use brigade_core::Error;
use brigade_core::connections::FilesCome;
use brigade_core::people::instant;
use hyper::body::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::super::arrivals::{Far, Of, Stopped};
use super::super::board::{Coming, Looking};
use super::super::filed::aside;
use super::{Follower, LEFT_AT_MOST, LEFT_FIRST, WHOLE_EVERY, With, held, of};
use crate::engine::AtWork;
use crate::note::now;
use crate::outbound::Takes;
use crate::store::{Came, MAX_PIECE, MAX_SMALL, Piece, Sender, Store};
use crate::tool::There;
use crate::trello::Trouble;
use crate::trello::looks::Look;

/// For how long a file is asked for that the tool does not give, in seconds.
const TRIED_FOR: i64 = 24 * 60 * 60;

/// How often it is asked for at least before that: the time also goes by while a board is paused or the server is stopped.
const TRIED_AT_LEAST: u32 = 12;

/// How many files in a row the tool does not give before nothing more is asked for now.
const NONE_IN_A_ROW: usize = 2;

/// How the files of a board stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    /// How many are here or are to come, their bytes, and on how many open cards they are. What stays there is in none of these.
    pub files: usize,
    pub bytes: u64,
    pub cards: usize,
    /// How many of them are here, and their bytes.
    pub here: (usize, u64),
    /// How many bytes there is room for, and how many the largest file has that the server takes.
    pub room: u64,
    pub most: u64,
    /// How many of these the files of the team's other boards there want that are still to come: together they can be too many where each
    /// board has room alone.
    pub wanted: u64,
    /// What has no more room for the others.
    pub full: Option<Full>,
    /// What there is to say at each work item, by its number.
    pub items: BTreeMap<i64, AtItem>,
}

/// What there is to say of the files of one card that are not here.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AtItem {
    /// How many are on their way.
    #[serde(skip_serializing_if = "is_none")]
    pub coming: usize,
    /// How many somebody attached who is not on the board there. They are named nowhere.
    #[serde(skip_serializing_if = "is_none")]
    pub strangers: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stay: Vec<Stay>,
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

/// Files that are not here for one reason. They are named where there are no more than [`MOST_NAMED`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stay {
    pub why: Why,
    pub count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Named>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Named {
    pub name: String,
    pub size: u64,
}

const MOST_NAMED: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    TooLarge,
    Harmful,
    TooMany,
    NoSize,
    NoChanges,
    TeamFull,
    DiskFull,
    /// The tool did not give it, and is asked again within the hour.
    NotGiven,
    /// It did not for a day, and is asked no more.
    NeverGiven,
    /// The tool says that it stays: no person with an active account attached it, or it shows it to some people alone.
    NoPerson,
    ForSome,
}

/// What a file has no room in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Full {
    Team,
    Disk,
}

/// A file that the tool did not give: when that was first, and how often since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    pub first: Moment,
    pub times: u32,
}

/// What is known of the files on a board.
#[derive(Default)]
pub struct Files {
    /// Those of its open cards, by the cards' ids; none before the board was read whole.
    pub(super) cards: Option<BTreeMap<String, Hangs>>,
    /// The names of whoever is on the board there, by their ids.
    people: BTreeMap<String, String>,
    /// Who took off what hung on a card, and when, by its id.
    pub(super) off: BTreeMap<String, (SourcePerson, Moment)>,
    /// Something is another than when the plan was made.
    is_new: bool,
    /// The plan that was made last, by what was said of the files and where the team's board stood.
    planned: Option<FilesCome>,
    /// When there is something to be done next though nothing changed.
    next: Option<Instant>,
    /// Those that are left alone for a while, by their ids there.
    until: BTreeMap<String, Instant>,
    /// Those that there was no room for, until the board is read whole again.
    full: BTreeMap<String, Full>,
    is_at_work: bool,
    /// None of them comes, however the board goes on: it is paused or cut off, or its files stay there.
    pub(super) is_at_rest: bool,
}

/// Whether files of a board can be on their way here.
pub(super) fn brings_any(work: &AtWork) -> bool {
    let is_read = work.is_on && work.followed.paused.is_none() && work.followed.cut.is_none();
    is_read && work.has_files && !matches!(work.followed.files, FilesCome::No(_))
}

impl Files {
    /// Takes in what a look saw.
    /// `for_others`: when the server's account wrote there for other teams, whose files are somebody else's. `is_for_good`: what is gone there
    /// is gone here for good.
    pub fn sees(&mut self, look: &Look, is_for_good: bool, for_others: &[(Moment, Option<Moment>)]) {
        let apart = with_others(&look.source, for_others);
        let Some(board) = apart.as_ref().unwrap_or(&look.source).boards.first() else {
            return;
        };
        let is_open = |card: &SourceCard| card.stands.is_open();
        let mut hangs = Hangs::on(board, is_open);
        // Work that nobody can read there any more, or only some, has no file there for us. What was moved has them still.
        let is_hidden = |gone: &&Gone| is_for_good && matches!(gone.how, How::ForSome | How::Unreadable);
        let hidden = board.gone.iter().filter(is_hidden);
        hangs.extend(hidden.map(|gone| (gone.card.clone(), Hangs::default())));
        if look.is_whole {
            self.cards = Some(hangs);
            self.people.clear();
            self.full.clear();
        } else if let Some(cards) = &mut self.cards {
            for card in board.cards.iter().filter(|card| !card.stands.is_open()) {
                cards.remove(&card.id);
            }
            for gone in &board.gone {
                cards.remove(&gone.card);
            }
            cards.extend(hangs);
        }
        let people = board.people.iter().chain(&board.former);
        self.people
            .extend(people.map(|person| (person.id.clone(), person.name.clone())));
        for deed in &board.deeds {
            if let Some(id) = &deed.off {
                self.off.insert(id.clone(), (deed.by.clone(), deed.at));
            }
        }
        self.is_new = true;
    }

    /// So much time goes by.
    #[cfg(test)]
    pub fn goes_by(&mut self, time: Duration) {
        let back = |at: &mut Instant| *at = at.checked_sub(time).unwrap();
        self.next.iter_mut().for_each(back);
        self.until.values_mut().for_each(back);
    }

    /// Whether there is something to be done, for a board of which that is said.
    pub fn is_due(&self, said: &FilesCome) -> bool {
        let is_time = self.next.is_none_or(|next| next <= Instant::now());
        self.cards.is_some()
            && !self.is_at_work
            && (self.is_new || is_time || self.planned.as_ref() != Some(said))
    }
}

/// The files of a board that are brought now, until this ends.
struct AtFiles(Arc<Follower>, Of);

impl Drop for AtFiles {
    fn drop(&mut self) {
        if let Some(its) = held(&self.0.its).get_mut(&self.1) {
            its.files.is_at_work = false;
        }
    }
}

/// What became of one file.
pub(super) enum One {
    Here,
    /// Its card or its work item is another by now: the next plan knows.
    Other,
    Full(Full),
    NotGiven,
    /// Nothing can be asked now, whatever for.
    Held,
}

/// Why the bytes of a file did not come.
enum None_ {
    Refused(Error),
    Stopped(Stopped),
    Not(Trouble),
}

impl Follower {
    /// Whether there are files of a board to be seen to.
    pub(super) fn has_files_due<T: There>(&self, with: &With<T>, work: &AtWork) -> bool {
        let is_for_files = with.store.is_some() && work.has_files;
        self.at(with, work, |its| {
            if !is_for_files {
                (its.stands.files, its.files.planned) = (None, None);
            }
            is_for_files && its.files.is_due(&work.followed.files)
        })
    }

    /// Sees to the files of a board until there is nothing more to be done now. Only one does at a time.
    pub(super) async fn sees_to_files<T: There>(
        self: &Arc<Self>,
        with: &With<T>,
        work: &AtWork,
    ) -> Result<(), Stopped> {
        let Some(store) = with.store.as_ref().filter(|_| work.has_files) else {
            return Ok(());
        };
        let begins = self.at(with, work, |its| {
            let begins = its.files.is_due(&work.followed.files);
            its.files.is_at_work |= begins;
            begins
        });
        if !begins {
            return Ok(());
        }
        let _at_files = AtFiles(Arc::clone(self), of(work));
        let mut in_a_row = 0;
        while let Some(work) = stands(with, work).await? {
            let Plan { to_do, most, comes } = self.plans(with, &work, store).await?;
            let Some(since) = begun(&work.followed.files) else {
                return Ok(());
            };
            // What was taken off there goes also while there is too little room for more.
            for (card, id) in &to_do.gone {
                self.takes_off(with, &work, store, (card, id), since).await?;
            }
            if !comes {
                return Ok(());
            }
            let come = self.at(with, &work, |its| {
                let now = Instant::now();
                its.files.until.retain(|_, until| *until > now);
                let is_free = |id: &String| {
                    !its.files.until.contains_key(id)
                        && !its.files.full.contains_key(id)
                        && !its.kept.tried.get(id).is_some_and(is_over)
                };
                let come = to_do.come.into_iter();
                let mut come: Vec<_> = come.filter(|(_, _, one)| is_free(&one.id)).collect();
                // One that was refused before keeps none waiting that was not asked for yet: two in a row end a round.
                come.sort_by_key(|(_, _, one)| its.kept.tried.get(&one.id).map_or(0, |tried| tried.times));
                come
            });
            if come.is_empty() {
                return Ok(());
            }
            for (card, number, one) in &come {
                let is_as_planned = |now: &AtWork| now.followed.files == work.followed.files;
                if !stands(with, &work).await?.is_some_and(|now| is_as_planned(&now))
                    || self.at(with, &work, |its| its.files.is_new)
                {
                    break;
                }
                let is = self
                    .brings(with, &work, store, (card, one), (since, most))
                    .await?;
                in_a_row = match is {
                    One::NotGiven => in_a_row + 1,
                    _ => 0,
                };
                if matches!(is, One::Here) {
                    // The room is the team's.
                    let mut its = held(&self.its);
                    let its = its.iter_mut().filter(|((team, _), _)| *team == work.team_ref);
                    for stand in its.filter_map(|(_, its)| its.stands.files.as_mut()) {
                        stand.room = stand.room.saturating_sub(one.size());
                    }
                }
                self.at(with, &work, |its| match is {
                    One::Here => {
                        its.kept.tried.remove(&one.id);
                        if let Some(stand) = &mut its.stands.files {
                            stand.came(*number, one);
                        }
                    }
                    One::Full(full) => {
                        its.files.full.insert(one.id.clone(), full);
                    }
                    One::NotGiven => {
                        let tried = its.kept.tried.entry(one.id.clone()).or_insert(Tried {
                            first: instant(now()),
                            times: 0,
                        });
                        tried.times += 1;
                        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(tried.times - 1));
                        let until = Instant::now() + wait.min(LEFT_AT_MOST);
                        its.files.until.insert(one.id.clone(), until);
                    }
                    One::Other => {
                        let until = Instant::now() + LEFT_FIRST;
                        its.files.until.insert(one.id.clone(), until);
                    }
                    One::Held => {}
                });
                if matches!(is, One::NotGiven) {
                    // A look writes the same down, so one does after the other.
                    let _keeping = self.keeping.lock().await;
                    let kept = self.at(with, &work, |its| its.kept.clone());
                    super::keeps(with, &work, kept).await;
                }
                if matches!(is, One::Held) || in_a_row == NONE_IN_A_ROW {
                    self.plans(with, &work, store).await?;
                    let soon = Instant::now() + LEFT_FIRST;
                    self.at(with, &work, |its| its.files.next = Some(soon));
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// What there is to do for the files of a board, of what the last look saw and the team's board as it stands, and how it stands
    /// with them.
    pub(super) async fn plans<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        store: &Arc<Store>,
    ) -> Result<Plan, Stopped> {
        let (cards, people) = self.at(with, work, |its| {
            its.files.is_new = false;
            its.files.planned = Some(work.followed.files.clone());
            let since = work.followed.files.since().map(instant);
            its.kept
                .tried
                .retain(|_, tried| since.is_some_and(|since| tried.first >= since));
            (
                its.files.cards.clone().unwrap_or_default(),
                its.files.people.clone(),
            )
        });
        let team_ref = work.team_ref.clone();
        let (room, most) = aside(store, team_ref, move |store, team_ref| {
            Ok((store.room(team_ref)?, store.most_of_a_file()))
        })
        .await?;
        let connection = work.connection.clone();
        let planned = with_board(with, work, move |here| {
            let people: BTreeSet<&str> = people.keys().map(String::as_str).collect();
            to_do(
                &cards,
                &here.board,
                (T::TOOL, &connection),
                (&people, most),
                false,
            )
        });
        let to_do = planned.await?;
        let all = with.here().await?;
        let mut others = all.iter().filter(|other| {
            other.team_ref == work.team_ref && other.board != work.board && brings_any(other)
        });
        // One that was not read yet since the server was started can want all the room there is.
        let (is_unknown, wanted) = {
            let its = held(&self.its);
            let is_unread = |its: &super::Its| its.stands.files.is_none() && its.stands.held.is_none();
            let is_unknown = others.any(|other| its.get(&of(other)).is_none_or(is_unread));
            (is_unknown, wanted_by_others(&its, &of(work)))
        };
        let is_asked_for = matches!(work.followed.files, FilesCome::Yes(_));
        let comes = self.at(with, work, |its| {
            let waits: Vec<Instant> = its.files.until.values().copied().collect();
            let begins = work
                .followed
                .files
                .since()
                .map(|since| instant(since).seconds - instant(now()).seconds);
            let begins = begins
                .and_then(|wait| u64::try_from(wait).ok())
                .filter(|wait| *wait > 0);
            let begins = begins.map(|wait| Instant::now() + Duration::from_secs(wait));
            let next = waits.into_iter().chain(begins).min();
            let whole = Instant::now() + WHOLE_EVERY;
            let (tried, full) = (&its.kept.tried, &its.files.full);
            let free = room.saturating_sub(wanted);
            let comes = come_now(&work.followed.files, &to_do, free, tried) && (is_asked_for || !is_unknown);
            // What another board wants can be here by then, or stay there.
            let is_waiting = begun(&work.followed.files).is_some() && !comes && !to_do.come.is_empty();
            let is_for_others = is_waiting && (is_unknown || wanted > 0);
            let soon = is_for_others.then(|| Instant::now() + LEFT_FIRST);
            let next = next.into_iter().chain(soon).min();
            its.files.next = Some(next.map_or(whole, |next| next.min(whole)));
            its.stands.files = Some(Stand::of(&to_do, (room, most), comes, (tried, full)));
            comes
        });
        Ok(Plan { to_do, most, comes })
    }

    /// Fetches one file and puts it on its work item.
    pub(super) async fn brings<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        store: &Arc<Store>,
        (card, one): (&str, &Attached),
        (since, most): (Moment, u64),
    ) -> Result<One, Stopped> {
        let id = match fetches(with, work, store, (card, one), None).await {
            Ok(id) => id,
            Err(None_::Refused(error)) => {
                return match error.details.get("reason").map(String::as_str) {
                    Some("team_full") => Ok(One::Full(Full::Team)),
                    Some("disk_full") => Ok(One::Full(Full::Disk)),
                    _ => Err(error.into()),
                };
            }
            Err(None_::Stopped(stopped)) => return Err(stopped),
            Err(None_::Not(trouble)) if trouble.is_of_all() => return Ok(One::Held),
            Err(None_::Not(_)) => return Ok(One::NotGiven),
        };
        let Some(mut is) = found(store, work, &id).await? else {
            return Ok(One::NotGiven);
        };
        if is.kind.starts_with("image/") && one.size() > MAX_SMALL && !is.small {
            // Without it the picture is shown by its name, and that is no reason to try again.
            let all = with.trello.smaller(card, &one.id).await.unwrap_or_default();
            if let Some(small) = small(&all, MAX_SMALL) {
                let _ = fetches(with, work, store, (card, one), Some((&small.id, small.size))).await;
                is = found(store, work, &id).await?.unwrap_or(is);
            }
        }
        // It can have taken minutes, and an owner can have said meanwhile that the files stay there.
        let is_wanted = |now: &AtWork| begun(&now.followed.files).is_some();
        if !stands(with, work).await?.is_some_and(|now| is_wanted(&now)) {
            forgets::<T>(with, work, store, (&id, None)).await?;
            return Ok(One::Other);
        }
        let (names, people, is_there) = self.at(with, work, |its| {
            // A look since can have seen that it is gone there, or that only some may see it now.
            let hangs = its.files.cards.as_ref().and_then(|cards| cards.get(card));
            let is_there = hangs.is_some_and(|hangs| hangs.all.iter().any(|had| had.id == one.id));
            let people: BTreeSet<String> = its.files.people.keys().cloned().collect();
            let name = its.files.people.get(&one.by).cloned();
            let nobody = || person_name(&SourcePerson::default(), T::TOOL);
            (name.unwrap_or_else(nobody), people, is_there)
        });
        if !is_there {
            forgets::<T>(with, work, store, (&id, None)).await?;
            return Ok(One::Other);
        }
        let (card, one, connection) = (card.to_owned(), one.clone(), work.connection.clone());
        let written = writes(with, work, move |here, _| {
            let item = items(&here.board, (T::TOOL, &connection)).remove(card.as_str());
            let hangs = Hangs {
                all: vec![one.clone()],
                count: 1,
                ..Hangs::default()
            };
            let people = people.iter().map(String::as_str).collect();
            let is_to_come = !files(&hangs, item, T::TOOL, &people, most).come.is_empty();
            let Some(item) = item.filter(|_| is_to_come) else {
                return Ok(None);
            };
            let by = By {
                name: &names,
                id: &one.by,
                at: one.at,
                is_old: one.at < since,
            };
            let is: FileFields = is.clone();
            or_full(came(item, (T::TOOL, &connection, &one.id), &one.name, is, by))
        });
        if written.await? {
            return Ok(One::Here);
        }
        forgets::<T>(with, work, store, (&id, None)).await?;
        Ok(One::Other)
    }

    /// Takes a file off its work item, because somebody took it off its card. Where that is for good, its bytes go first: what is only marked
    /// would be there still after a fault between the two.
    async fn takes_off<T: There>(
        &self,
        with: &With<T>,
        work: &AtWork,
        store: &Arc<Store>,
        (card, id): (&str, &str),
        since: Moment,
    ) -> Result<(), Stopped> {
        forgets::<T>(with, work, store, (id, Some(card))).await?;
        let off = self.at(with, work, |its| its.files.off.clone());
        let (card, id, connection) = (card.to_owned(), id.to_owned(), work.connection.clone());
        writes(with, work, move |here, at| {
            let item = items(&here.board, (T::TOOL, &connection)).remove(card.as_str());
            let file = item.and_then(|item| {
                // One that was removed here goes for good too.
                let removed = item.files_gone.iter().filter(|_| is_for_good::<T>());
                let mut all = item.files.iter().chain(removed.filter(|file| !file.for_good));
                Some((item, all.find(|file| file.id == id)?))
            });
            let Some((item, file)) = file else {
                return Ok(None);
            };
            let (person, when) = match off.get(&file.there) {
                Some((person, when)) => (person.clone(), *when),
                None => (SourcePerson::default(), at),
            };
            let by = By {
                name: &person.name,
                id: &person.id,
                at: when,
                is_old: when < since,
            };
            or_full(went(item, (T::TOOL, &connection), file, by))
        })
        .await?;
        Ok(())
    }
}

/// Whether a file that is gone at the tool is gone here for good.
fn is_for_good<T: There>() -> bool {
    T::TOOL.gone_files == GoneFiles::ForGood
}

/// Deletes the bytes of a file that is to be here no more, where what is gone at the tool is gone for good. `of` is its id and the card of the
/// work item that it is taken off, if it is on one. Nothing goes while another work item names it: anybody can write a file's id.
async fn forgets<T: There>(
    with: &With<T>,
    work: &AtWork,
    store: &Arc<Store>,
    (id, card): (&str, Option<&str>),
) -> Result<(), Stopped> {
    if !is_for_good::<T>() {
        return Ok(());
    }
    let connection = work.connection.clone();
    let (file, card) = (id.to_owned(), card.map(str::to_owned));
    let is_named = with_board(with, work, move |here| {
        let its = card.as_ref().and_then(|card| {
            let items = items(&here.board, (T::TOOL, &connection));
            Some(items.get(card.as_str())?.id.clone())
        });
        let mut others = here.board.items().filter(|item| Some(&item.id) != its.as_ref());
        others.any(|item| {
            item.files
                .iter()
                .chain(&item.files_gone)
                .any(|one| one.id == file)
        })
    });
    if is_named.await? {
        return Ok(());
    }
    let (team_ref, id) = (work.team_ref.clone(), id.to_owned());
    Ok(aside(store, team_ref, move |store, team_ref| {
        store.forget(team_ref, &id)
    })
    .await?)
}

/// What there is to do for the files of a board.
pub(super) struct Plan {
    to_do: ToDo,
    /// The largest file that the server takes.
    most: u64,
    /// Whether those that are to come do now.
    pub(super) comes: bool,
}

/// Since when the files of a board follow, where they do by now.
fn begun(said: &FilesCome) -> Option<Moment> {
    said.since().filter(|since| *since <= now()).map(instant)
}

/// How many bytes are to come for the other boards of a team, of which nobody said that they stay there.
pub fn wanted_by_others(all: &HashMap<Of, super::Its>, of: &Of) -> u64 {
    let others = all
        .iter()
        .filter(|((team, board), _)| *team == of.0 && *board != of.1);
    let wanted = others.filter_map(|(_, its)| {
        let stand = its.stands.files.as_ref()?;
        (!its.files.is_at_rest).then(|| stand.bytes.saturating_sub(stand.here.1))
    });
    wanted.sum()
}

/// Whether files come now. While there are more than there is room for, none does before an owner says so, also where some are here:
/// what was attached since can be too much.
pub fn come_now(said: &FilesCome, to_do: &ToDo, room: u64, tried: &BTreeMap<String, Tried>) -> bool {
    let is_asked = |one: &Attached| !tried.get(&one.id).is_some_and(is_over);
    let bytes = || {
        to_do
            .come
            .iter()
            .map(|(_, _, one)| one)
            .filter(|one| is_asked(one))
    };
    begun(said).is_some()
        && (matches!(said, FilesCome::Yes(_)) || bytes().map(Attached::size).sum::<u64>() <= room)
}

/// Whether a file is asked for no more.
fn is_over(tried: &Tried) -> bool {
    tried.times >= TRIED_AT_LEAST && instant(now()).seconds - tried.first.seconds >= TRIED_FOR
}

/// A change of a work item, or none where it takes no more: that holds up no other.
pub(super) fn or_full(made: Result<Written, NotMade>) -> Result<Option<Written>, NotMade> {
    match made {
        Ok(written) => Ok(Some(written)),
        Err(NotMade::Full) => Ok(None),
        Err(why) => Err(why),
    }
}

/// What the server read from the bytes of a file that is here.
async fn found(store: &Arc<Store>, work: &AtWork, id: &str) -> Result<Option<FileFields>, Stopped> {
    let (team_ref, id) = (work.team_ref.clone(), id.to_owned());
    let found = aside(store, team_ref, move |store, team_ref| {
        store.new_ones(team_ref, &[id])
    })
    .await?;
    Ok(found.into_iter().next())
}

impl Stand {
    /// How the files of a board stand, for the app: `said` is what was said of them.
    pub fn told(&self, said: &FilesCome) -> Value {
        let mut all = json!({
            "is": match said {
                FilesCome::Unsaid => "unsaid",
                FilesCome::Seen(_) => "seen",
                FilesCome::Yes(_) => "yes",
                FilesCome::No(_) => "no",
            },
            "files": self.files, "bytes": self.bytes, "cards": self.cards,
            "here": self.here.0, "here_bytes": self.here.1, "room": self.room, "most": self.most,
        });
        if self.wanted > 0 {
            all["wanted"] = json!(self.wanted);
        }
        match said {
            FilesCome::Yes(said) | FilesCome::No(said) => {
                all["by"] = json!(said.is);
                all["since"] = json!(said.since.rfc3339());
            }
            FilesCome::Seen(_) => all["begins"] = json!(said.since().map(|at| at.rfc3339())),
            FilesCome::Unsaid => {}
        }
        if let Some(full) = self.full {
            all["full"] = json!(full);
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

    fn of(
        to_do: &ToDo,
        (room, most): (u64, u64),
        is_begun: bool,
        (tried, full): (&BTreeMap<String, Tried>, &BTreeMap<String, Full>),
    ) -> Self {
        let mut items: BTreeMap<i64, AtItem> = BTreeMap::new();
        for (number, one, why) in &to_do.stay {
            let item = items.entry(*number).or_default();
            let why = match why {
                Stays::Stranger => {
                    item.strangers += 1;
                    continue;
                }
                Stays::TooLarge => Why::TooLarge,
                Stays::Harmful => Why::Harmful,
                Stays::TooMany => Why::TooMany,
                Stays::NoSize => Why::NoSize,
                Stays::NoChanges => Why::NoChanges,
                Stays::NoPerson => Why::NoPerson,
                Stays::ForSome => Why::ForSome,
            };
            item.stays(one, why);
        }
        for (number, why) in &to_do.told {
            let item = items.entry(*number).or_default();
            item.stays_unnamed(if *why == Stays::ForSome {
                Why::ForSome
            } else {
                Why::NoPerson
            });
        }
        let (mut never, mut never_bytes, mut no_room) = (0, 0, None);
        for (_, number, one) in to_do.come.iter().filter(|_| is_begun) {
            let item = items.entry(*number).or_default();
            match (full.get(&one.id), tried.get(&one.id)) {
                (Some(is), _) => {
                    no_room = no_room.max(Some(*is));
                    item.stays(
                        one,
                        if *is == Full::Team {
                            Why::TeamFull
                        } else {
                            Why::DiskFull
                        },
                    );
                }
                (None, Some(tried)) if is_over(tried) => {
                    (never, never_bytes) = (never + 1, never_bytes + one.size());
                    item.stays(one, Why::NeverGiven);
                }
                (None, Some(_)) => item.stays(one, Why::NotGiven),
                (None, None) => item.coming += 1,
            }
        }
        Self {
            files: to_do.here.0 + to_do.come.len() - never,
            bytes: to_do.here.1 + to_do.bytes() - never_bytes,
            cards: to_do.cards,
            here: to_do.here,
            room,
            most,
            wanted: 0,
            full: no_room,
            items,
        }
    }

    /// One of them is here now.
    fn came(&mut self, number: i64, one: &Attached) {
        self.here = (self.here.0 + 1, self.here.1 + one.size());
        if let Some(item) = self.items.get_mut(&number) {
            item.coming = item.coming.saturating_sub(1);
        }
        self.items.retain(|_, item| *item != AtItem::default());
    }
}

impl AtItem {
    /// One of which the tool says that it stays. It is named nowhere.
    fn stays_unnamed(&mut self, why: Why) {
        match self.stay.iter_mut().find(|stay| stay.why == why) {
            Some(stay) => stay.count += 1,
            None => self.stay.push(Stay {
                why,
                count: 1,
                files: Vec::new(),
            }),
        }
    }

    fn stays(&mut self, one: &Attached, why: Why) {
        let named = Named {
            name: one.shown(),
            size: one.size(),
        };
        match self.stay.iter_mut().find(|stay| stay.why == why) {
            Some(stay) => {
                stay.count += 1;
                if stay.count > MOST_NAMED {
                    stay.files.clear();
                } else {
                    stay.files.push(named);
                }
            }
            None => self.stay.push(Stay {
                why,
                count: 1,
                files: vec![named],
            }),
        }
    }
}

/// The board as it stands now, where its files are seen to.
async fn stands<T: There>(with: &With<T>, work: &AtWork) -> Result<Option<AtWork>, Stopped> {
    Ok(is_read(with, work).await?.filter(|now| now.has_files))
}

/// The same where it is read, whether the team has files on or not.
pub(super) async fn is_read<T: There>(with: &With<T>, work: &AtWork) -> Result<Option<AtWork>, Stopped> {
    let all = with.here().await?;
    let mut all = all.into_iter();
    let now = all.find(|one| one.connection == work.connection && one.board == work.board);
    Ok(now.filter(|now| {
        let is_read = now.followed.paused.is_none() && now.followed.cut.is_none();
        now.is_on && is_read
    }))
}

/// Has the bytes of a file here, or of its smaller version of that id and size, and says under which id they are.
async fn fetches<T: There>(
    with: &With<T>,
    work: &AtWork,
    store: &Arc<Store>,
    (card, one): (&str, &Attached),
    small: Option<(&str, Option<u64>)>,
) -> Result<String, None_> {
    // One that comes again after it was gone for good is another file here.
    let before = if is_for_good::<T>() {
        let (card, there, connection) = (card.to_owned(), one.id.clone(), work.connection.clone());
        let gone = with_board(with, work, move |here| {
            let items = items(&here.board, (T::TOOL, &connection));
            let gone = items.get(card.as_str()).map_or(&[][..], |item| &item.files_gone);
            gone.iter()
                .filter(|file| file.for_good && file.there == there)
                .count()
        });
        gone.await.map_err(None_::Stopped)?
    } else {
        0
    };
    let mut upload = format!("{}\n{}", T::TOOL.key, one.id);
    if before > 0 {
        upload = format!("{upload}\n{before}");
    }
    let asks = T::file(card, &one.id, small.map(|(id, _)| id)).ok_or(None_::Not(Trouble::Unread))?;
    // A small one is held whole, because nobody need have said how large it is.
    let held = match small {
        Some((_, size)) => {
            let mut whole = Whole(Vec::new());
            let fetched = with
                .trello
                .fetch(&asks, size.unwrap_or(MAX_SMALL), &mut whole)
                .await;
            let Ok(()) = fetched.map_err(None_::Not)?;
            if whole.0.is_empty() {
                return Err(None_::Not(Trouble::Unread));
            }
            whole.0
        }
        None => Vec::new(),
    };
    let mut into = Into {
        store,
        team_ref: &work.team_ref,
        upload,
        is_small: small.is_some(),
        size: small.map_or(one.size(), |_| held.len() as u64),
        at: 0,
        had: Vec::new(),
        id: None,
    };
    // Whether there is room for it, or it is here already, is known before a byte of it is asked for.
    into.sends(0).await.map_err(None_::Refused)?;
    if into.id.is_none() {
        if small.is_some() {
            into.takes(held.into()).await.map_err(None_::Refused)?;
        } else {
            let most = into.size;
            let fetched = with.trello.fetch(&asks, most, &mut into);
            fetched.await.map_err(None_::Not)?.map_err(None_::Refused)?;
        }
        into.sends(into.had.len()).await.map_err(None_::Refused)?;
    }
    // Fewer came than there were said to be.
    into.id.ok_or(None_::Not(Trouble::Unread))
}

/// The bytes of a small file, all of them.
struct Whole(Vec<u8>);

impl Takes for Whole {
    type Refused = Infallible;

    async fn takes(&mut self, bytes: Bytes) -> Result<(), Infallible> {
        self.0.extend_from_slice(&bytes);
        Ok(())
    }
}

/// Where the bytes of a file go that come from the tool.
struct Into<'a> {
    store: &'a Arc<Store>,
    team_ref: &'a str,
    upload: String,
    is_small: bool,
    size: u64,
    /// How many are in the store.
    at: u64,
    /// What came since.
    had: Vec<u8>,
    /// The file's id, once all of it is here.
    id: Option<String>,
}

impl Takes for Into<'_> {
    type Refused = Error;

    async fn takes(&mut self, bytes: Bytes) -> Result<(), Error> {
        self.had.extend_from_slice(&bytes);
        while self.had.len() >= MAX_PIECE {
            self.sends(MAX_PIECE).await?;
        }
        Ok(())
    }
}

impl Into<'_> {
    /// Puts the first `many` of what came into the store.
    async fn sends(&mut self, many: usize) -> Result<(), Error> {
        let rest = self.had.split_off(many);
        let bytes = std::mem::replace(&mut self.had, rest);
        let (team_ref, upload) = (self.team_ref.to_owned(), self.upload.clone());
        let (is_small, size, at) = (self.is_small, self.size, self.at);
        let took = aside(self.store, team_ref, move |store, team_ref| {
            let piece = Piece {
                team_ref,
                by: Sender::Server,
                upload: &upload,
                named: None,
                is_small,
                size,
                at,
                bytes: &bytes,
            };
            store.take(&piece, now())
        });
        if let Came::Whole(is) = took.await? {
            self.id = Some(is.id);
        }
        self.at += many as u64;
        Ok(())
    }
}

/// Writes one change on the team's board as it stands, where `made` makes one. Whether it did.
pub(super) async fn writes<T: There>(
    with: &With<T>,
    work: &AtWork,
    made: impl Fn(&Looking, Moment) -> Result<Option<Written>, NotMade> + Send + Sync + 'static,
) -> Result<bool, Stopped> {
    let is_made = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let says = Arc::clone(&is_made);
    let made = move |here: &Looking, at: Moment| {
        let file = made(here, at)?;
        // Made anew it can be there already.
        says.fetch_or(file.is_some(), std::sync::atomic::Ordering::SeqCst);
        Ok(Coming {
            files: file.into_iter().collect(),
            ..Coming::default()
        })
    };
    let written = with.arrivals.write(&with.folds, &with.engine, (work, None), made);
    written.await?;
    Ok(is_made.load(std::sync::atomic::Ordering::SeqCst))
}

/// Reads the team's board as it stands.
pub(super) async fn with_board<T: There, R: Send + 'static>(
    with: &With<T>,
    work: &AtWork,
    does: impl Fn(&Looking) -> R + Send + Sync + 'static,
) -> Result<R, Stopped> {
    let read = Arc::new(std::sync::Mutex::new(None));
    let says = Arc::clone(&read);
    let made = move |here: &Looking, _: Moment| {
        *held(&says) = Some(does(here));
        Ok(Coming {
            is: Far::default(),
            ..Coming::default()
        })
    };
    let written = with.arrivals.write(&with.folds, &with.engine, (work, None), made);
    written.await?;
    let read = held(&read).take();
    read.ok_or(Stopped::Held(super::Held::Fault))
}
