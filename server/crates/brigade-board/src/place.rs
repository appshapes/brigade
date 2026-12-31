//! The order of the work items within a list, set by hand (ADR 0064): `internal/harness/workitem/place.go` says
//! what a point is and why the id follows it.

use std::collections::BTreeSet;
use std::ops::Bound;

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::item::Item;

/// The least characters a point has, and what the point of a number has.
pub(crate) const HEAD: usize = 10;
/// What a point has at the bottom, where nearly a million steps fit under the next number.
const STEP: usize = 14;
/// The most: over a thousand moves into one and the same gap.
pub const MAX_POINT: usize = 256;
const BASE: i64 = 36;

/// Where a work item was put by hand: the list, by its key, and the point in it. An empty point is no place: where
/// its number puts it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub list: String,
    pub at: String,
}

/// Where to put a work item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot<'a> {
    /// By its number.
    None,
    Top,
    Bottom,
    /// Directly after the first work item or, when that is not in the list, directly before the second, each by
    /// its id.
    Beside(&'a str, &'a str),
    /// Where it stood when [`Item::standing`] was this.
    Back(&'a str),
}

/// One of a list's work items as they stand in another tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InRow<'a> {
    /// One that is on the board, by its id.
    Here(&'a str),
    /// One that comes, by the number it gets.
    New(i64),
}

/// Why a work item cannot be put somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misplaced {
    /// So many work items were put into the gap that no point is left in it.
    NoRoom,
    /// The work items to put it beside are not in the list.
    NeighboursGone,
    /// It cannot have stood there.
    NotItsPlace,
}

pub(crate) fn valid_point(at: &str) -> bool {
    (HEAD..=MAX_POINT).contains(&at.len()) && at.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'z'))
}

/// Where a number puts a work item.
pub(crate) fn point_of(number: i64) -> String {
    format!("5{number:09}")
}

/// The digit of a text at an index: 0 past its end.
fn digit(text: &str, index: usize) -> i64 {
    match text.as_bytes().get(index) {
        Some(b @ b'0'..=b'9') => i64::from(b - b'0'),
        Some(b @ b'a'..=b'z') => i64::from(b - b'a') + 10,
        _ => 0,
    }
}

/// The first `length` digits of a text and `add` more, which may be less than nothing: `None` when that is no
/// number of so many digits.
pub(crate) fn moved(text: &str, length: usize, mut add: i64) -> Option<String> {
    let mut out = vec![b'0'; length];
    for index in (0..length).rev() {
        add += digit(text, index);
        out[index] = b"0123456789abcdefghijklmnopqrstuvwxyz"[usize::try_from(add.rem_euclid(BASE)).ok()?];
        add = add.div_euclid(BASE);
    }
    String::from_utf8(out).ok().filter(|_| add == 0)
}

/// The point halfway between two standings, at the shortest length that has one. An empty `hi` is above everything.
pub(crate) fn between(lo: &str, hi: &str) -> Option<String> {
    // How far the one is from the other at the length so far: 0 or 1 where there is no room.
    let mut apart = i64::from(hi.is_empty());
    (1..=MAX_POINT).find_map(|length| {
        apart = apart * BASE + digit(hi, length - 1) - digit(lo, length - 1);
        (length >= HEAD && apart >= 2).then(|| moved(lo, length, apart / 2))?
    })
}

/// The point of something put between two standings. An end goes on by one step, so that no number of moves there uses the
/// room up. The bottom is under `end`, the number that the next work item gets, so that a new one comes after it: its steps
/// are the smaller ones.
fn point(lo: &str, hi: &str, end: String) -> Option<String> {
    let mut hi = hi.to_owned();
    let mut at = None;
    if lo.is_empty() {
        at = moved(&hi, HEAD, -1);
    } else if hi.is_empty() && lo < end.as_str() {
        at = moved(lo, STEP, 1).filter(|at| *at < end);
        hi = end;
    } else if hi.is_empty() {
        at = moved(lo, HEAD, 1);
    }
    at.or_else(|| between(lo, &hi))
}

/// The points that put new work items with these numbers between two standings, one after the other. An empty `hi` is above
/// everything. None when their numbers alone put them there, and when there is no room for so many.
fn points(lo: &str, hi: &str, numbers: &[i64], next: i64) -> Option<Vec<String>> {
    let own: Vec<String> = numbers.iter().map(|number| point_of(*number)).collect();
    let is_over = own.first().is_none_or(|first| first.as_str() > lo);
    let is_under = |last: &String| hi.is_empty() || last.as_str() < hi && !hi.starts_with(last.as_str());
    if own.is_sorted() && is_over && own.last().is_none_or(is_under) {
        return None;
    }
    let row = |start: &str, length: usize, step: i64| {
        let at = (1..)
            .take(numbers.len())
            .map(|nth| moved(start, length, nth * step));
        at.collect::<Option<Vec<String>>>()
    };
    if hi.is_empty() {
        let (end, start) = (
            point_of(next),
            if lo.is_empty() { point_of(0) } else { lo.to_owned() },
        );
        // As wide a step as fits under that number, so that one put between two of them later has a short place.
        let fits = |row: &Vec<String>| row.last().is_none_or(|last| *last < end);
        return [1296, 36, 1]
            .into_iter()
            .find_map(|step| row(&start, STEP, step).filter(fits))
            .or_else(|| row(&start, HEAD, 1));
    }
    // As far from one another as from the two they come between, at the shortest length that has room for all.
    let parts = i64::try_from(numbers.len()).ok()? + 1;
    let mut apart = 0;
    (1..=MAX_POINT).find_map(|length| {
        apart = apart * BASE + digit(hi, length - 1) - digit(lo, length - 1);
        (length >= HEAD && apart >= parts).then(|| row(lo, length, apart / parts))?
    })
}

impl Item {
    /// Where another tool put it last in the list that it is in there, as [`Item::standing`] has it, whatever was moved here
    /// since; `None` for one that the tool said nothing of.
    #[must_use]
    pub fn standing_there(&self) -> Option<String> {
        let list = &self.said.list;
        let place = self.said.place.as_ref().filter(|place| place.list == *list);
        let at = place.map_or_else(|| point_of(self.number), |place| place.at.clone());
        (!list.is_empty()).then(|| at + &self.id)
    }

    /// Where it stands in its list, as a place that it keeps whatever number it gets.
    #[must_use]
    pub fn stands_at(&self) -> Place {
        let place = self.place.as_ref().filter(|place| place.list == self.list);
        let at = place.map_or_else(|| point_of(self.number), |place| place.at.clone());
        let list = self.list.clone();
        Place { list, at }
    }

    /// The text a list is ordered by, compared byte by byte: no two work items have the same one.
    #[must_use]
    pub fn standing(&self) -> String {
        self.standing_in(&self.list)
    }

    fn standing_in(&self, list: &str) -> String {
        let point = self
            .place
            .as_ref()
            .filter(|place| place.list == list)
            .map_or_else(|| point_of(self.number), |place| place.at.clone());
        point + &self.id
    }
}

impl Board {
    /// The place that puts a work item at a spot of the list with that key, or `None` when it stands there, or
    /// would, without another one. The closed work items of the list are neighbours too, and the roadmap items are
    /// not.
    ///
    /// # Errors
    /// Why it cannot be put there.
    pub fn placed(&self, item: &Item, list: &str, spot: Spot<'_>) -> Result<Option<Place>, Misplaced> {
        let now = item.standing_in(list);
        let own = point_of(item.number);
        let place = |at: String| {
            Some(Place {
                list: list.to_owned(),
                at,
            })
        };
        let (lo, hi) = match spot {
            Spot::None => {
                let there = now.strip_suffix(&item.id) == Some(&own);
                return Ok(if there { None } else { place(String::new()) });
            }
            Spot::Back(standing) => {
                let at = standing
                    .strip_suffix(item.id.as_str())
                    .filter(|at| valid_point(at))
                    .ok_or(Misplaced::NotItsPlace)?;
                if standing == now {
                    return Ok(None);
                }
                return Ok(place(if at == own { String::new() } else { at.to_owned() }));
            }
            _ => self.gap(item, list, spot)?,
        };
        if now > lo && (hi.is_empty() || now < hi) {
            return Ok(None);
        }
        point(&lo, &hi, point_of(self.next_number()))
            .map(place)
            .ok_or(Misplaced::NoRoom)
    }

    /// The point between two standings, either of which may be empty for an end; `None` where no room is left. Both empty is a
    /// list with nothing in it, where a number is a place.
    #[must_use]
    pub fn point_between(&self, lo: &str, hi: &str) -> Option<String> {
        let is_empty = lo.is_empty() && hi.is_empty();
        let end = point_of(self.next_number());
        if is_empty {
            Some(point_of(1))
        } else {
            point(lo, hi, end)
        }
    }

    /// The places that bring new work items into the list with that key in the order that is given, among those of it that
    /// are here: each stands directly after the one before it, or before the one after it where none is before. With none of
    /// them here they stand at the bottom. No place is given to one whose number alone puts it there, to one for which there
    /// is no room, and to those that are here. `next` is the number that the work item after all of them gets: what is added
    /// by hand later comes after them.
    #[must_use]
    pub fn places_among(&self, list: &str, row: &[InRow<'_>], next: i64) -> Vec<Option<Place>> {
        let of_list = |item: &&Item| item.list == list && !item.is_roadmap();
        let mut all: BTreeSet<String> = self.items().filter(of_list).map(Item::standing).collect();
        // One that somebody put into another list here says nothing of this one.
        let stands: Vec<Option<String>> = row
            .iter()
            .map(|one| match one {
                InRow::Here(id) => self.item(id).filter(of_list).map(Item::standing),
                InRow::New(_) => None,
            })
            .collect();
        let mut places = vec![None; row.len()];
        let mut before: Option<&String> = None;
        let mut from = 0;
        while from < row.len() {
            let to = (from..row.len())
                .find(|at| stands[*at].is_some())
                .unwrap_or(row.len());
            let new: Vec<(usize, i64)> = (from..to)
                .filter_map(|at| match row[at] {
                    InRow::New(number) => Some((at, number)),
                    InRow::Here(_) => None,
                })
                .collect();
            let after = stands.get(to).and_then(Option::as_ref);
            let under = |of: &String| all.range(..of.clone()).next_back().cloned();
            let above = |of: &String| {
                all.range((Bound::Excluded(of.clone()), Bound::Unbounded))
                    .next()
                    .cloned()
            };
            let (lo, hi) = match (before, after) {
                (Some(before), _) => (Some(before.clone()), above(before)),
                (None, Some(after)) => (under(after), Some(after.clone())),
                (None, None) => (all.last().cloned(), None),
            };
            let numbers: Vec<i64> = new.iter().map(|(_, number)| *number).collect();
            let points = points(&lo.unwrap_or_default(), &hi.unwrap_or_default(), &numbers, next);
            for (nth, (at, number)) in new.into_iter().enumerate() {
                let point = points.as_ref().map(|points| points[nth].clone());
                all.insert(point.clone().unwrap_or_else(|| point_of(number)));
                places[at] = point.map(|at| Place {
                    list: list.to_owned(),
                    at,
                });
            }
            before = after.or(before);
            from = to + 1;
        }
        places
    }

    /// The standings a work item put at a spot is between: none under it at the top, and none above it at the bottom.
    fn gap(&self, item: &Item, list: &str, spot: Spot<'_>) -> Result<(String, String), Misplaced> {
        let there = |id: &str| {
            self.item(id)
                .filter(|other| other.id != item.id && other.list == list && !other.is_roadmap())
                .map(Item::standing)
        };
        match spot {
            Spot::Top => Ok((String::new(), self.nearest(item, list, "").1)),
            Spot::Bottom => Ok((self.nearest(item, list, "~").0, String::new())),
            Spot::Beside(after, before) => {
                if let Some(lo) = there(after) {
                    let hi = self.nearest(item, list, &lo).1;
                    return Ok((lo, hi));
                }
                let hi = there(before).ok_or(Misplaced::NeighboursGone)?;
                Ok((self.nearest(item, list, &hi).0, hi))
            }
            Spot::None | Spot::Back(_) => Err(Misplaced::NeighboursGone),
        }
    }

    /// The work item to put elsewhere in the list and back, so that there is room again where [`Board::placed`] found
    /// none: `Crowded` in `internal/harness/workitem/place.go` says which that is and why. None when neither of the two
    /// beside the gap has any room.
    #[must_use]
    pub fn crowded(&self, item: &Item, list: &str, spot: Spot<'_>) -> Option<&Item> {
        let (lo, hi) = self.gap(item, list, spot).ok()?;
        let there = self
            .items()
            .filter(|other| other.list == list && !other.is_roadmap());
        let mut all: Vec<(String, &Item)> = there.map(|other| (other.standing(), other)).collect();
        all.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let standing = |at: Option<usize>| at.and_then(|at| all.get(at)).map_or("", |(text, _)| text);
        let beside = all
            .iter()
            .enumerate()
            .filter(|(_, (text, _))| *text == lo || *text == hi);
        let room = beside.filter_map(|(at, (_, other))| {
            let point = between(standing(at.checked_sub(1)), standing(Some(at + 1)))?;
            Some((point.len(), *other))
        });
        room.min_by_key(|(length, _)| *length).map(|(_, other)| other)
    }

    /// The standings right under and right above a text among a list's other work items: empty for none.
    fn nearest(&self, item: &Item, list: &str, text: &str) -> (String, String) {
        let (mut under, mut above) = (String::new(), String::new());
        for other in self.items() {
            if other.id == item.id || other.list != list || other.is_roadmap() {
                continue;
            }
            let standing = other.standing();
            if standing.as_str() < text && standing > under {
                under = standing;
            } else if standing.as_str() > text && (above.is_empty() || standing < above) {
                above = standing;
            }
        }
        (under, above)
    }
}
