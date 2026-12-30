//! Which numbers work has on a team's board while a board of another tool is on it (work item 779, ADR 0130).
//!
//! A card keeps its number here, and the tool goes on giving out numbers. So work that is made here is numbered from a round number
//! on, far above the cards. No reader is told of that: each gives a new work item one more than the highest number that one has or
//! had, so the server gives a card that round number for a moment, and its own again.

use std::collections::BTreeSet;

use brigade_board::Board;
use brigade_board::change::{Fields, MAX_NUMBER};
use brigade_board::elsewhere::Theirs;
use brigade_board::item::{Item, ROUND_NUMBERS};
use brigade_board::time::Instant;
use brigade_board::write::{File, Refused};

use crate::arrive::write_as;
use crate::source::Tool;

/// No board there has so many cards. The next work item here is numbered after the highest, so a card that says it has such a
/// number is not believed.
pub(crate) const FAR: i64 = MAX_NUMBER / 100;

/// How far above the highest card the numbers of work that is made here begin at least, and how near the cards may come to them
/// before those of new work begin anew.
const ROOM: i64 = 5_000;
const NEAR: i64 = 1_000;

/// The round numbers that cards had for a moment, and one that a card still has where the server was stopped right then.
fn rounds(board: &Board) -> impl Iterator<Item = i64> {
    board.items().flat_map(|item| {
        let left = is_left(item).then_some(item.number);
        item.ranges.iter().copied().chain(left)
    })
}

/// Whether a card still has the round number that it was to have for a moment.
pub(crate) fn is_left(item: &Item) -> bool {
    let from = item.elsewhere.as_ref();
    item.number % ROUND_NUMBERS == 0 && from.is_some_and(|from| from.number != item.number)
}

/// The first number of work that is made here, as long as a board is here whose cards keep theirs.
#[must_use]
pub fn begin_at(board: &Board) -> Option<i64> {
    rounds(board).max().map(|last| last + 1)
}

/// That number, and before it those that it was until the cards came near.
#[must_use]
pub fn began_at(board: &Board) -> Vec<i64> {
    let all: BTreeSet<i64> = rounds(board).map(|round| round + 1).collect();
    all.into_iter().collect()
}

/// The highest number of work that was made here, before a board comes: whatever is made here after that and has a number between it
/// and the first of the new ones was made by somebody who did not know of the board.
#[must_use]
pub fn above(board: &Board) -> i64 {
    let first = rounds(board).min().unwrap_or(MAX_NUMBER);
    let here = board.items().filter(|item| item.elsewhere.is_none());
    let here = here.map(|item| item.number).filter(|number| *number < first);
    here.max().unwrap_or_default()
}

/// The round number after which the numbers of new work are to begin, where they do not yet or the cards have come near. `highest`
/// is the highest number of a card. None where there is no room for it: such a number would be read by nobody.
pub(crate) fn range(board: &Board, highest: i64) -> Option<i64> {
    let is_far = |begin: i64| highest + NEAR < begin;
    if highest == 0 || begin_at(board).is_some_and(is_far) {
        return None;
    }
    let least = (highest + ROOM).max(board.next_number());
    let round = (least + ROUND_NUMBERS - 1) / ROUND_NUMBERS * ROUND_NUMBERS;
    (round < MAX_NUMBER).then_some(round)
}

/// What the server says of a card by itself, which is no news of anybody's.
fn server(tool: Tool) -> Theirs {
    Theirs {
        tool: tool.key.to_owned(),
        old: true,
        ..Theirs::default()
    }
}

/// The changes that give a work item that round number and then the one it has.
///
/// # Errors
/// When the work item is at a cap.
pub(crate) fn lift(item: &Item, range: i64, whose: (Tool, &str, Instant)) -> Result<[File; 2], Refused> {
    Ok([gives(item, 0, range, whose)?, gives(item, 1, item.number, whose)?])
}

/// The change that gives a card a number, after so many `more` of it.
pub(crate) fn gives(
    item: &Item,
    more: usize,
    number: i64,
    (tool, connection, at): (Tool, &str, Instant),
) -> Result<File, Refused> {
    let set = Fields {
        number: Some(number),
        ..Fields::default()
    };
    let of = format!("{} {number}", item.id);
    write_as(connection, ("", ""), at, ("number", &of), |who| {
        who.change_there(item, more, set, server(tool))
    })
}

/// The changes that give each work item the number that is right for it: work that was made here under a low number, on a machine
/// that did not know of the board yet, the next one for work that is made here; and a card its own, where such work had it and the
/// card was given another. A card that has another number for any other reason keeps that, because people know it by now. `above` is the highest number that work had here before the board came, and none
/// where that is not known; `keeps` is whether the cards of that board keep their numbers. Each work item can be found by the number that it had.
///
/// # Errors
/// When the board refuses a change for another reason than that a work item takes no more.
pub fn settle(
    board: &Board,
    (tool, connection, board_there): (Tool, &str, &str),
    (above, keeps): (Option<i64>, bool),
    at: Instant,
) -> Result<Vec<File>, Refused> {
    // What was numbered here keeps its number when the numbers of new work begin anew.
    let Some(first) = rounds(board).min() else {
        return Ok(Vec::new());
    };
    let mut files = Vec::new();
    let mut takes = |file: Result<File, Refused>| match file {
        Err(Refused::Full) => Ok(false),
        file => {
            files.push(file?);
            Ok(true)
        }
    };
    let made_here = |item: &Item, number: i64| {
        let set = Fields {
            number: Some(number),
            ..Fields::default()
        };
        let of = format!("{} {number}", item.id);
        write_as(connection, ("", ""), at, ("number", &of), |who| {
            who.change(item, Some(set), "")
        })
    };
    let all = board.by_number();
    let mut moved = BTreeSet::new();
    let mut next = board.next_number();
    for item in &all {
        let is_low = above.is_some_and(|above| above < item.number) && item.number < first;
        if item.elsewhere.is_none() && is_low && next <= MAX_NUMBER && takes(made_here(item, next))? {
            moved.insert(&item.id);
            next += 1;
        }
    }
    if !keeps {
        return Ok(files);
    }
    // The numbers that work made here had for a while.
    let left: BTreeSet<i64> = { all.iter().filter(|item| item.elsewhere.is_none()) }
        .flat_map(|item| {
            let now = moved.contains(&item.id).then_some(item.number);
            item.former_numbers.iter().copied().chain(now)
        })
        .collect();
    let mut taken: BTreeSet<i64> = { all.iter() }
        .filter(|item| !moved.contains(&item.id))
        .map(|item| item.number)
        .collect();
    for item in &all {
        let from = item.elsewhere.as_ref();
        let Some(from) = from.filter(|from| from.tool == tool.key && from.board_id == board_there) else {
            continue;
        };
        let own = from.number;
        let is_without = item.former_numbers.contains(&own) || left.contains(&own);
        let is_due = (1..FAR).contains(&own) && own != item.number && is_without && !taken.contains(&own);
        // It is no act of the team's own: a card that nobody here touched ends with its card there.
        if is_due && takes(gives(item, 0, own, (tool, connection, at)))? {
            taken.insert(own);
        }
    }
    Ok(files)
}
