//! What hangs on a card: which links come, which files are to be brought, which stay there and why, and which are to go here,
//! because somebody took them off there.
//!
//! The bytes are the server's to fetch. What is here says of a card and its work item what there is to do, and writes the
//! change once a file is here.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use brigade_board::Board;
use brigade_board::change::{Fields, MAX_CHANGES};
use brigade_board::elsewhere::{Elsewhere, MAX_LINKS_ON_CARD, Theirs, WebLink, valid_web_link};
use brigade_board::files::{File, FileFields, MAX_FILES_READ};
use brigade_board::item::Item;
use brigade_board::text::line;
use brigade_board::time::Instant;
use brigade_board::write::{File as Written, Refused};

use serde::Serialize;

use crate::arrive::{Arrival, write_as};
use crate::back::Along;
use crate::source::{
    Attached, GoneFiles, Kept, NotHere, Piece, Smaller, Source, SourceBoard, SourceCard, Tool, Writers,
};
use crate::withheld::clean;

/// How far the tool's clock can be from the server's, in seconds.
const CLOCKS: i64 = 60;

/// The most files on a work item.
const MOST_FILES: usize = brigade_board::act::MAX_FILES;

/// An address as a browser sends it: what no address can have in it is written with `%`. None for one that is no page's, and for one
/// that is too long.
#[must_use]
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let (scheme, rest) = typed.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let (host, page) = rest.split_at(end);
    let mut out = format!("{scheme}://");
    for byte in host.to_ascii_lowercase().bytes().chain(page.bytes()) {
        if byte.is_ascii_graphic() && !b"<>\"'`\\".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    (!host.is_empty() && valid_web_link(&out)).then_some(out)
}

/// How many of a card's links cannot be kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinksLeft {
    /// Those with a password in the address.
    pub passwords: usize,
    /// Those whose address is no page's, or is longer than one that is kept.
    pub odd: usize,
    /// Those past the most that a work item has.
    pub too_many: usize,
}

/// The links on a card, and how many of them cannot be kept.
#[must_use]
pub fn links(card: &SourceCard) -> (Vec<WebLink>, LinksLeft) {
    let (mut out, mut left): (Vec<WebLink>, LinksLeft) = (Vec::new(), LinksLeft::default());
    for one in &card.attached {
        let Kept::Elsewhere(typed) = &one.is else {
            continue;
        };
        if has_password(typed) {
            left.passwords += 1;
            continue;
        }
        let Some(link) = address(typed) else {
            left.odd += 1;
            continue;
        };
        if out.len() == MAX_LINKS_ON_CARD {
            left.too_many += 1;
            continue;
        }
        // One that nobody gave a name has its address for one.
        let name = if one.name.trim() == typed.trim() {
            String::new()
        } else {
            clean(&line(&one.name)).text
        };
        out.push(WebLink { name, link });
    }
    (out, left)
}

/// How many of a card's files are there alone. One of ours is none of them.
#[must_use]
pub fn stay(card: &SourceCard, item: Option<&Item>, tool: Tool) -> usize {
    let here = item.map_or(&[][..], |item| &item.files);
    // Of which files it is the number, nobody knows now. Those that came hang there still, as far as anybody knows.
    if card.says_no_files {
        let came = here.iter().filter(|file| is_theirs(file, tool)).count();
        return card.files.saturating_sub(came);
    }
    let is_here = |one: &&Attached| {
        here.iter()
            .any(|file| is_theirs(file, tool) && file.there == one.id)
            || one.is_own && matches!(one.is, Kept::There { .. })
    };
    card.files - card.attached.iter().filter(is_here).count().min(card.files)
}

/// Whether a file on a work item came from there.
fn is_theirs(file: &File, tool: Tool) -> bool {
    let theirs = file.theirs.as_ref();
    !file.there.is_empty() && theirs.is_some_and(|theirs| theirs.tool == tool.key)
}

/// Whether an address signs somebody in: with a name and a password before its host, or with what is found to be one in a text.
fn has_password(typed: &str) -> bool {
    let rest = typed.split_once("://").map_or("", |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.contains('@') || clean(&line(typed)).is_held
}

/// The files on one card, as it was read last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hangs {
    pub all: Vec<Attached>,
    /// How many there are, also where nothing else of them was read.
    pub count: usize,
    /// When something of the card changed last.
    pub active: Instant,
    /// Those that stay because the tool says so, by their ids. None of them is among `all`.
    pub told: Vec<(String, NotHere)>,
}

impl From<&SourceCard> for Hangs {
    fn from(card: &SourceCard) -> Self {
        let files = card.attached.iter();
        Self {
            all: files
                .filter(|one| matches!(one.is, Kept::There { .. }))
                .cloned()
                .collect(),
            // That one is there of which nothing is said: it is none that somebody took off.
            count: card.files.max(usize::from(card.says_no_files)),
            active: Instant::parse(&card.active).unwrap_or_default(),
            told: Vec::new(),
        }
    }
}

impl Hangs {
    /// Whether the tool said now which files there are.
    #[must_use]
    pub fn is_known(&self) -> bool {
        !self.all.is_empty() || !self.told.is_empty() || self.count == 0
    }

    /// The files on the cards of a board that `is_wanted` says yes to, by the cards, with what the tool says of those that stay.
    #[must_use]
    pub fn on(board: &SourceBoard, is_wanted: impl Fn(&SourceCard) -> bool) -> BTreeMap<String, Self> {
        let cards = board.cards.iter().filter(|card| is_wanted(card));
        let mut all: BTreeMap<String, Self> = cards.map(|card| (card.id.clone(), Self::from(card))).collect();
        for one in board.stays.iter().filter(|one| one.is == Piece::File) {
            if let Some(hangs) = all.get_mut(&one.card) {
                hangs.told.push((one.id.clone(), one.why));
            }
        }
        all
    }
}

/// Why a file stays there, whatever is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stays {
    /// It is larger than the server takes.
    TooLarge,
    /// The tool marks it as harmful.
    Harmful,
    /// Whoever attached it is not on the board there.
    Stranger,
    /// The work item has as many as it can have.
    TooMany,
    /// The tool does not say how large it is.
    NoSize,
    /// The work item was changed as often as one can be.
    NoChanges,
    /// The tool says that no person with an active account attached it.
    NoPerson,
    /// The tool shows it to some people alone.
    ForSome,
}

/// What there is to do for the files of one card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files<'a> {
    /// Those that are to come, the oldest first.
    pub come: Vec<&'a Attached>,
    pub stay: Vec<(&'a Attached, Stays)>,
    /// Why each of those stays of which the tool says so itself. Nothing else is said of them.
    pub told: Vec<Stays>,
    /// The ids here of those that were taken off there.
    pub gone: Vec<String>,
}

/// Which files of a card are to come, stay and go. Those that are on the board there are `people`, where the tool does not say itself whose
/// files stay; `most` is the largest file that the server takes.
///
/// One that is on the work item, or was and was taken off here, does not come again. One that somebody put back here after it was
/// taken off there stays here. One that is gone for good comes again when it is there again, unless somebody here had removed it before.
#[must_use]
pub fn files<'a>(
    card: &'a Hangs,
    item: Option<&Item>,
    tool: Tool,
    people: &BTreeSet<&str>,
    most: u64,
) -> Files<'a> {
    let here = item.map_or(&[][..], |item| &item.files);
    let was_here = item.map_or(&[][..], |item| &item.files_gone);
    // What is at its cap takes nothing any more, and gives nothing away.
    let is_full = item.is_some_and(|item| item.changes() >= MAX_CHANGES);
    let is_for_good = tool.gone_files == GoneFiles::ForGood;
    let has_come = |id: &str| {
        let mut all = here.iter().chain(was_here);
        all.any(|file| is_theirs(file, tool) && file.there == id && (!file.for_good || file.was_removed))
    };
    let mut out = Files::default();
    let mut has = here.len();
    let mut there: Vec<(&Attached, Option<u64>, bool)> = Vec::new();
    for one in &card.all {
        if let Kept::There { size, is_harmful, .. } = &one.is {
            there.push((one, *size, *is_harmful));
        }
    }
    there.sort_by(|(a, ..), (b, ..)| (a.at, &a.id).cmp(&(b.at, &b.id)));
    for (one, size, is_harmful) in there {
        // Ours went there from here, also where the server has another account by now or the board says so alone.
        if one.is_own || here.iter().chain(was_here).any(|file| file.went == one.id) {
            continue;
        }
        if has_come(&one.id) {
            continue;
        }
        let stays = if tool.writers == Writers::OnTheBoard && !people.contains(one.by.as_str()) {
            Some(Stays::Stranger)
        } else if is_harmful {
            Some(Stays::Harmful)
        } else if size.is_none_or(|size| size > most) {
            Some(size.map_or(Stays::NoSize, |_| Stays::TooLarge))
        } else if is_full {
            Some(Stays::NoChanges)
        } else {
            (has >= MOST_FILES || has + was_here.len() >= MAX_FILES_READ).then_some(Stays::TooMany)
        };
        match stays {
            Some(why) => out.stay.push((one, why)),
            None => {
                has += 1;
                out.come.push(one);
            }
        }
    }
    for (id, why) in &card.told {
        match why {
            NotHere::NoActivePerson if has_come(id) => {}
            NotHere::NoActivePerson => out.told.push(Stays::NoPerson),
            NotHere::ForSome => out.told.push(Stays::ForSome),
        }
    }
    // A card of which only the number of its files is known says nothing of any of them.
    // What is gone for good goes also where nobody can write that down here any more.
    if card.is_known() && (!is_full || is_for_good) {
        // What came while its writer's account was active stays when that is closed. What only some may see now goes.
        let is_left_alone =
            |(id, why): &(String, NotHere), file: &File| *why == NotHere::NoActivePerson && *id == file.there;
        let is_there = |file: &File| {
            { card.all.iter() }.any(|one| one.id == file.there)
                || card.told.iter().any(|one| is_left_alone(one, file))
        };
        let goes = |file: &&File| {
            is_theirs(file, tool)
                && !is_there(file)
                && (is_for_good || item.is_some_and(|item| !was_taken_off(item, file, tool)))
        };
        // Nobody puts back either what was removed here before it was gone there.
        let removed = was_here.iter().filter(|file| is_for_good && !file.for_good);
        let gone = here.iter().chain(removed).filter(goes);
        out.gone = gone.map(|file| file.id.clone()).collect();
    }
    out
}

/// Which files of a work item are to go to its card, or off it, and which of ours were taken off there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gives<'a> {
    /// Those that are to go, the oldest first.
    pub go: Vec<&'a File>,
    /// Those that are there, though the answer that said so was lost, each with its id there.
    pub are_there: Vec<(&'a File, String)>,
    /// Those that stay for the password that their name has the form of.
    pub held: Vec<&'a File>,
    /// Those of ours that somebody took off there.
    pub off_here: Vec<&'a File>,
    /// Those of ours that somebody here removed.
    pub off_there: Vec<&'a File>,
    /// Those of ours that are on neither side any more.
    pub gone: Vec<&'a File>,
    /// How many were removed here and hang there still, and stay.
    pub still: usize,
    /// Those that are here and hang there no more, wherever they were added.
    pub not_there: Vec<&'a File>,
    /// That those which go do whenever they were added.
    pub all: bool,
}

impl Gives<'_> {
    /// Whether there is anything to do.
    #[must_use]
    pub fn is_due(&self) -> bool {
        let all = [&self.go, &self.off_here, &self.off_there, &self.gone];
        !self.are_there.is_empty() || all.iter().any(|some| !some.is_empty())
    }
}

/// Since when something goes to a board there from here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Goes {
    /// The files that are added here. What somebody there takes off of them goes here too then.
    pub files: Option<Instant>,
    /// What is changed here, and so also that a file which was put there from here is removed, whether files go or not.
    pub changes: Option<Instant>,
    /// Since when files went to its board when this very card was made for its work item, where they did: by the same word all of them go,
    /// those from before it too.
    pub along: Option<Instant>,
}

impl Goes {
    /// The same for one card.
    #[must_use]
    pub fn to(self, card: &str, along: &BTreeMap<String, Along>) -> Self {
        let along = along.get(card).map(|along| along.since);
        Self { along, ..self }
    }

    /// Whether all files of its work item go there, whenever they were added.
    fn is_of_all(self) -> bool {
        self.files.is_some() && self.along == self.files
    }

    /// Since when the files of its work item go there: every one is later than the beginning of all time.
    fn files_since(self, item: &Item) -> Option<Instant> {
        let since = self.files.and_then(|since| goes_since(item, since));
        since.map(|since| {
            if self.is_of_all() {
                Instant::default()
            } else {
                since
            }
        })
    }
}

/// Since when that is so of one work item: what was done here before it was followed goes nowhere.
fn of_item(item: &Item, since: Instant) -> Instant {
    item.said.on_since.map_or(since, |on| on.max(since))
}

/// What is at its cap takes nothing any more, so that nobody could say here what went.
fn is_at_cap(item: &Item) -> bool {
    item.changes() + 1 >= MAX_CHANGES
}

/// Since when files that somebody adds to a work item go to its card, where those of its board do `since` then.
fn goes_since(item: &Item, since: Instant) -> Option<Instant> {
    (!is_at_cap(item)).then(|| of_item(item, since))
}

/// Whether a file of ours that was removed here is to be taken off its card.
fn is_to_go_off(item: &Item, file: &File, changes: Option<Instant>) -> bool {
    let since = changes.map(|since| of_item(item, since));
    !file.went.is_empty() && since.is_some_and(|since| file.gone_at.is_some_and(|at| at > since))
}

/// The files of a work item that are to be taken off its card, as the board says alone.
pub fn to_go_off(item: &Item, changes: Option<Instant>) -> impl Iterator<Item = &File> {
    let removed = item.files_gone.iter();
    removed.filter(move |file| is_to_go_off(item, file, changes) && !is_at_cap(item))
}

/// Of a work item whose card was not looked at, because it is archived for one: how many files of ours were removed here that hang there as
/// far as the board says, those that are to be taken off first, and then those that stay.
#[must_use]
pub fn removed_here(item: &Item, changes: Option<Instant>) -> (usize, usize) {
    let ours = item.files_gone.iter().filter(|file| !file.went.is_empty());
    let off = ours
        .clone()
        .filter(|file| is_to_go_off(item, file, changes))
        .count();
    (off, ours.count() - off)
}

/// Whether a file on a work item is to go to its card, unless its name keeps it here.
fn is_to_go(file: &File, since: Instant) -> bool {
    file.went.is_empty() && file.theirs.is_none() && file.at > since
}

/// The files that are on their way to those cards of a board that are `open`, by their ids here, as the team's board says alone.
#[must_use]
pub fn on_their_way(
    board: &Board,
    of: (Tool, &str),
    open: &BTreeSet<String>,
    (since, along): (Instant, &BTreeMap<String, Along>),
) -> BTreeSet<String> {
    let items = items(board, of).into_iter();
    let items = items.filter(|(card, _)| open.contains(*card));
    let goes = Goes {
        files: Some(since),
        ..Goes::default()
    };
    let files = items.filter_map(|(card, item)| Some((item, goes.to(card, along).files_since(item)?)));
    let files = files.flat_map(|(item, since)| item.files.iter().filter(move |file| is_to_go(file, since)));
    files
        .filter(|file| !clean(&file.name).is_held)
        .map(|file| file.id.clone())
        .collect()
}

/// Whether a file of this work item that is here alone can go onto its card, as far as is known without it.
#[must_use]
pub fn has_some_to_go(item: &Item) -> bool {
    let can_go = |file: &File| file.went.is_empty() && file.there.is_empty() && !clean(&file.name).is_held;
    !is_at_cap(item) && item.files.iter().any(can_go)
}

/// What of a work item's files is to go to its card, which is open there: those that somebody added here `since` its board has them go.
/// None where it does not. Of a work item that this card was made for while they went, all go. One that was put there from here and is removed
/// here goes off it in any case, while changes go there.
///
/// One that came from there is there already. One that was removed here goes off the card where we put it there, and stays where somebody
/// there did.
#[must_use]
pub fn gives<'a>(card: &Hangs, item: &'a Item, tool: Tool, since: Goes) -> Gives<'a> {
    let mut out = Gives::default();
    // A card of which only the number of its files is known says nothing of any of them.
    let is_read = !card.all.is_empty() || !card.told.is_empty() || card.count == 0;
    if !is_read {
        return out;
    }
    let hangs = |id: &str| {
        { card.all.iter() }.any(|one| one.id == id) || card.told.iter().any(|(told, _)| told == id)
    };
    // Which of ours hang there without anybody here knowing it: the answer that said so was lost. That is found out also where files go
    // there no more, or where the file was removed here meanwhile.
    let named = |id: &String| {
        let all = item.files.iter().chain(&item.files_gone);
        all.clone().any(|file| file.went == *id)
    };
    let mut lost: Vec<&Attached> = { card.all.iter() }
        .filter(|one| one.is_own && !named(&one.id))
        .collect();
    let went_since = since.changes.and_then(|since| goes_since(item, since));
    let went_since = went_since.map(|went| since.along.map_or(went, |_| Instant::default()));
    let mut is_there = |file: &'a File| {
        let is_it = |one: &&Attached| {
            // An older one of the same name and size is another file.
            let is_since = one.at.seconds + CLOCKS >= file.at.seconds;
            is_since && one.name == file.name && one.size() == file.size.unsigned_abs()
        };
        let may_be = went_since.is_some_and(|since| is_to_go(file, since));
        let at = lost.iter().position(is_it).filter(|_| may_be);
        at.map(|at| (file, lost.swap_remove(at).id.clone()))
    };
    let mut here: Vec<&File> = item.files.iter().collect();
    here.sort_by_key(|file| (file.at, &file.id));
    let found: Vec<_> = { here.iter().copied() }
        .chain(&item.files_gone)
        .filter_map(&mut is_there)
        .collect();
    out.are_there = found;
    for file in &here {
        let id = match file.went.is_empty() {
            false => &file.went,
            true if is_theirs(file, tool) => &file.there,
            true => continue,
        };
        if !id.is_empty() && !hangs(id) {
            out.not_there.push(file);
        }
    }
    let removed = item.files_gone.iter();
    for file in removed {
        match () {
            () if !file.went.is_empty() && !hangs(&file.went) => {
                if since.changes.is_some() && !is_at_cap(item) {
                    out.gone.push(file);
                }
            }
            () if is_to_go_off(item, file, since.changes) => out.off_there.push(file),
            () => {
                let is_there = !file.went.is_empty() || is_theirs(file, tool) && hangs(&file.there);
                out.still += usize::from(is_there);
            }
        }
    }
    out.all = since.is_of_all();
    let Some(since) = since.files_since(item) else {
        return out;
    };
    for file in here {
        if !file.went.is_empty() {
            if !hangs(&file.went) {
                out.off_here.push(file);
            }
            continue;
        }
        if !is_to_go(file, since) || out.are_there.iter().any(|(found, _)| found.id == file.id) {
            continue;
        }
        if clean(&file.name).is_held {
            out.held.push(file);
        } else {
            out.go.push(file);
        }
    }
    out
}

/// What there is to do for the files of a whole board. Each names its card there and the number of its work item, which is 0 for a card
/// that is not here yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToDo {
    /// Those that are to come: of the card that changed last first, and of one card the oldest.
    pub come: Vec<(String, i64, Attached)>,
    pub stay: Vec<(i64, Attached, Stays)>,
    /// Why each of those stays of which the tool says so itself.
    pub told: Vec<(i64, Stays)>,
    /// Those that were taken off there, by their ids here.
    pub gone: Vec<(String, String)>,
    /// How many are here, and their bytes.
    pub here: (usize, u64),
    /// How many cards have one that is here or is to come.
    pub cards: usize,
}

impl ToDo {
    /// How many bytes are to come.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.come.iter().map(|(_, _, one)| one.size()).sum()
    }
}

impl Attached {
    /// Its name as it is shown here: one line, and nothing in it that signs somebody in.
    #[must_use]
    pub fn shown(&self) -> String {
        clean(&line(&self.name)).text
    }

    /// How many bytes a file has: none of a link, and where that is not known.
    #[must_use]
    pub fn size(&self) -> u64 {
        match self.is {
            Kept::There { size, .. } => size.unwrap_or_default(),
            Kept::Elsewhere(_) => 0,
        }
    }
}

/// The work item of each card there that is here.
#[must_use]
pub fn items<'a>(board: &'a Board, (tool, connection): (Tool, &str)) -> BTreeMap<&'a str, &'a Item> {
    let all = board.items().filter_map(|item| {
        let from = item.elsewhere.as_ref()?;
        (from.tool == tool.key && from.connection == connection).then_some((from.id.as_str(), item))
    });
    all.collect()
}

/// [`files`] of all cards of a board. A card that is not here is passed over, but where the board `is_new`: then it is about to come.
#[must_use]
pub fn to_do(
    cards: &BTreeMap<String, Hangs>,
    board: &Board,
    (tool, connection): (Tool, &str),
    (people, most): (&BTreeSet<&str>, u64),
    is_new: bool,
) -> ToDo {
    let items = items(board, (tool, connection));
    let mut out = ToDo::default();
    let mut all: Vec<_> = cards.iter().collect();
    all.sort_by(|(one, a), (other, b)| (&b.active, one).cmp(&(&a.active, other)));
    for (card, hangs) in all {
        let item = items.get(card.as_str()).copied();
        if item.is_none() && !is_new {
            continue;
        }
        let number = item.map_or(0, |item| item.number);
        let its = files(hangs, item, tool, people, most);
        let here = item.map_or(&[][..], |item| &item.files).iter();
        let here: Vec<&File> = here
            .filter(|file| is_theirs(file, tool) && hangs.all.iter().any(|one| one.id == file.there))
            .collect();
        out.cards += usize::from(!here.is_empty() || !its.come.is_empty());
        out.here.0 += here.len();
        out.here.1 += here.iter().map(|file| file.size.unsigned_abs()).sum::<u64>();
        let come = its
            .come
            .into_iter()
            .map(|one| (card.clone(), number, one.clone()));
        out.come.extend(come);
        let stay = its.stay.into_iter().map(|(one, why)| (number, one.clone(), why));
        out.stay.extend(stay);
        out.told.extend(its.told.into_iter().map(|why| (number, why)));
        out.gone.extend(its.gone.into_iter().map(|id| (card.clone(), id)));
    }
    out
}

/// What hangs on the cards of a board that is about to come.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Hang {
    /// How many files are to come, their bytes, and on how many cards they are.
    pub files: usize,
    pub bytes: u64,
    pub cards: usize,
    /// How many stay there for each reason, and the bytes of the largest of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stay: Vec<StayThere>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct StayThere {
    pub why: Stays,
    pub count: usize,
    pub size: u64,
}

/// The files on the cards that come, on boards of `source`. What of them is here since the board came before is not among them.
#[must_use]
pub fn hang(source: &Source, arrival: &Arrival, board: &Board, most: u64) -> Hang {
    let comes: BTreeSet<&str> = arrival
        .cards
        .iter()
        .map(|card| card.elsewhere.id.as_str())
        .collect();
    let mut cards = BTreeMap::new();
    let mut people = BTreeSet::new();
    for board in &source.boards {
        cards.extend(Hangs::on(board, |card| comes.contains(card.id.as_str())));
        let its = board.people.iter().chain(&board.former);
        people.extend(its.map(|person| person.id.as_str()));
    }
    let of = (arrival.tool, arrival.connection.as_str());
    let to_do = to_do(&cards, board, of, (&people, most), true);
    let mut stay: BTreeMap<Stays, (usize, u64)> = BTreeMap::new();
    for (_, one, why) in &to_do.stay {
        let its = stay.entry(*why).or_default();
        *its = (its.0 + 1, its.1.max(one.size()));
    }
    for (_, why) in &to_do.told {
        stay.entry(*why).or_default().0 += 1;
    }
    Hang {
        files: to_do.come.len(),
        bytes: to_do.bytes(),
        cards: to_do
            .come
            .iter()
            .map(|(card, ..)| card)
            .collect::<BTreeSet<_>>()
            .len(),
        stay: stay
            .into_iter()
            .map(|(why, (count, size))| StayThere { why, count, size })
            .collect(),
    }
}

/// Whether the tool said already that a file was taken off there: what it says first of one is that it came.
fn was_taken_off(item: &Item, file: &File, tool: Tool) -> bool {
    let said = item.history.iter().filter(|event| {
        let theirs = event.theirs.as_ref();
        theirs.is_some_and(|theirs| theirs.tool == tool.key) && event.files.contains(&file.id)
    });
    said.count() > 1
}

/// The smaller version of a picture that stands in its place before somebody opens it: the largest of at most `most` bytes, or one of which
/// nobody says how large it is.
#[must_use]
pub fn small(all: &[Smaller], most: u64) -> Option<&Smaller> {
    let fits = all
        .iter()
        .filter(|small| small.size.is_none_or(|size| size <= most));
    fits.max_by_key(|small| small.size)
}

/// Who did something to a file there, as the tool names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct By<'a> {
    pub name: &'a str,
    pub id: &'a str,
    pub at: Instant,
    /// Whether it was before the files of the board began to come, and is no news to anybody.
    pub is_old: bool,
}

/// Where a file comes from: the tool, the connection, and the id there of what it is.
type FileThere<'a> = (Tool, &'a str, &'a str);

/// The change that puts a file on its work item, once its bytes are here: `is` is what the server read from them.
///
/// # Errors
/// When the work item is at a cap.
pub fn came(
    item: &Item,
    (tool, connection, there): FileThere<'_>,
    name: &str,
    is: FileFields,
    by: By<'_>,
) -> Result<Written, Refused> {
    let file = FileFields {
        name: clean(&line(name)).text,
        there: there.to_owned(),
        gone: None,
        ..is
    };
    says(item, (tool, connection, there), "file", file, by)
}

/// The change that takes a file off its work item, because somebody took it off there, for good where the tool has it so.
///
/// # Errors
/// As [`came`]'s.
pub fn went(
    item: &Item,
    (tool, connection): (Tool, &str),
    file: &File,
    by: By<'_>,
) -> Result<Written, Refused> {
    let gone = FileFields {
        id: file.id.clone(),
        gone: Some(true),
        for_good: tool.gone_files == GoneFiles::ForGood && is_theirs(file, tool),
        // Of one of ours it is nowhere any more, so that it goes there again when somebody puts it back.
        went: (!file.went.is_empty()).then(String::new),
        ..FileFields::default()
    };
    let there = if file.went.is_empty() {
        &file.there
    } else {
        &file.went
    };
    says(item, (tool, connection, there), "file gone", gone, by)
}

/// The change that says of a file of ours under which id it hangs on its card, or, with none, that it does no more. It is nobody's act and
/// no news.
///
/// # Errors
/// As [`came`]'s.
pub fn hung(
    item: &Item,
    (tool, connection): (Tool, &str),
    file: &File,
    (went, at): (&str, Instant),
) -> Result<Written, Refused> {
    let says_so = FileFields {
        id: file.id.clone(),
        went: Some(went.to_owned()),
        ..FileFields::default()
    };
    let by = By {
        at,
        is_old: true,
        ..By::default()
    };
    // The same file can go there, be taken off and go once more.
    let of = format!("{} {} {went}", file.id, file.went);
    says(item, (tool, connection, &of), "file went", says_so, by)
}

fn says(
    item: &Item,
    (tool, connection, there): FileThere<'_>,
    kind: &str,
    file: FileFields,
    by: By<'_>,
) -> Result<Written, Refused> {
    let theirs = Theirs {
        tool: tool.key.to_owned(),
        by: by.id.to_owned(),
        old: by.is_old,
        ..Theirs::default()
    };
    // How many of the card's files are there alone is told with each that comes.
    let stay = item.elsewhere.clone().map(|from| Elsewhere {
        files: match (file.gone, &file.went) {
            (None, None) => (from.files - 1).max(0),
            _ => from.files,
        },
        ..from
    });
    let set = Fields {
        elsewhere: stay.filter(|now| Some(now) != item.elsewhere.as_ref()),
        ..Fields::default()
    };
    write_as(connection, (by.name, ""), by.at, (kind, there), |who| {
        who.files_there(item, vec![file], set, theirs)
    })
}
