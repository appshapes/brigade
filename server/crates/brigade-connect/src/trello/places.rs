//! Where a card stands in its list at Trello: a number of its own, by which the list is ordered. One that goes between two others gets a
//! number between theirs.

use std::collections::{BTreeMap, BTreeSet};

use crate::back::{Goes, InList};
use crate::source::SourceBoard;

/// Between two cards that stand one behind the other, and behind the last.
const STEP: f64 = 65_536.0;

/// The numbers of the open cards of a board, list by list.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// By the list's id, each card with its number, in their order.
    lists: BTreeMap<String, Vec<(String, f64)>>,
}

impl Places {
    #[must_use]
    pub fn of(there: &SourceBoard) -> Self {
        Self::but_for(there, &BTreeSet::new())
    }

    fn but_for(there: &SourceBoard, moving: &BTreeSet<&str>) -> Self {
        let mut all = Self::default();
        let cards = { there.cards.iter() }.filter(|card| card.stands.is_open());
        let cards = cards.map(|card| (&card.id, &card.list, card.order));
        let others = there.others.iter().map(|row| (&row.id, &row.list, row.order));
        let mut had = BTreeSet::new();
        for (id, list, order) in cards.chain(others) {
            if !moving.contains(id.as_str()) && had.insert(id) {
                let row = all.lists.entry(list.clone()).or_default();
                row.push((id.clone(), f64::from_bits(order)));
            }
        }
        for row in all.lists.values_mut() {
            in_order(row);
        }
        all
    }

    /// Puts a card where it is to stand in a list, and says its number. One that is to stand behind a card that is not there stands last.
    pub fn puts(&mut self, card: &str, list: &str, at: &InList) -> f64 {
        for row in self.lists.values_mut() {
            row.retain(|(id, _)| id != card);
        }
        let row = self.lists.entry(list.to_owned()).or_default();
        let nth = match at {
            InList::First => 0,
            InList::Behind(one) => { row.iter() }
                .position(|(id, _)| id == one)
                .map_or(row.len(), |nth| nth + 1),
        };
        let before = nth.checked_sub(1).map(|nth| row[nth].1);
        let number = match (before, row.get(nth).map(|(_, number)| *number)) {
            (Some(before), Some(after)) => before + (after - before) / 2.0,
            (Some(before), None) => before + STEP,
            (None, Some(after)) => after / 2.0,
            (None, None) => STEP,
        };
        // Between two of one number there is none, so it stands where that number has it, and the next one is counted from there.
        row.push((card.to_owned(), number));
        in_order(row);
        number
    }
}

fn in_order(row: &mut [(String, f64)]) {
    row.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
}

/// The number of each card that goes to another place, by its id, for several that go one after the other.
#[must_use]
pub fn numbers(there: &SourceBoard, goes: &[Goes]) -> BTreeMap<String, f64> {
    let placed = goes
        .iter()
        .filter_map(|goes| Some((goes, goes.set.place.as_ref()?)));
    let moving: BTreeSet<&str> = placed.clone().map(|(goes, _)| goes.card.as_str()).collect();
    let mut places = Places::but_for(there, &moving);
    let lists: BTreeMap<&str, &str> = { there.cards.iter() }
        .map(|card| (card.id.as_str(), card.list.as_str()))
        .collect();
    let number = |(goes, at): (&Goes, &InList)| {
        let list = { goes.set.list.as_deref() }.or_else(|| lists.get(goes.card.as_str()).copied())?;
        Some((goes.card.clone(), places.puts(&goes.card, list, at)))
    };
    placed.filter_map(number).collect()
}

/// The number of a new card, behind those that were made in one go before it: each by its id here, with its list and its place there.
#[must_use]
pub fn number_of_new(
    there: &SourceBoard,
    made: &[(String, String, InList)],
    (list, at): (&str, &InList),
) -> f64 {
    let mut places = Places::of(there);
    for (id, list, at) in made {
        places.puts(id, list, at);
    }
    places.puts("", list, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Row;

    /// A list with three cards, by their ids.
    fn there() -> SourceBoard {
        let row = |id: &str, number: f64| Row {
            id: id.to_owned(),
            list: "doing".to_owned(),
            order: number.to_bits(),
            active: String::new(),
            ..Row::default()
        };
        SourceBoard {
            others: vec![row("c", 40.0), row("a", 10.0), row("b", 20.0)],
            ..SourceBoard::default()
        }
    }

    #[test]
    fn a_number_lies_between_those_of_the_cards_around() {
        let behind = |id: &str| InList::Behind(id.to_owned());
        let at = |list: &str, at: &InList| number_of_new(&there(), &[], (list, at));
        assert_eq!(at("doing", &InList::First).to_bits(), 5.0_f64.to_bits());
        assert_eq!(at("doing", &behind("a")).to_bits(), 15.0_f64.to_bits());
        assert_eq!(at("doing", &behind("c")).to_bits(), (40.0 + STEP).to_bits());
        assert_eq!(at("doing", &behind("gone")).to_bits(), (40.0 + STEP).to_bits());
        assert_eq!(at("todo", &InList::First).to_bits(), STEP.to_bits());
    }

    /// Two that go behind one of two with the same number stand behind each other all the same.
    #[test]
    fn beside_two_of_one_number_the_next_is_counted_from_where_the_last_stands() {
        let mut both = there();
        both.others.truncate(2);
        both.others[0].order = 10.0_f64.to_bits();
        let mut places = Places::of(&both);
        let first = places.puts("k", "doing", &InList::Behind("a".to_owned()));
        let second = places.puts("l", "doing", &InList::Behind("k".to_owned()));
        assert_eq!((first, second), (10.0, 10.0 + STEP));
    }

    #[test]
    fn several_that_go_at_once_stand_as_they_were_put() {
        let behind = |id: &str| InList::Behind(id.to_owned());
        let mut places = Places::of(&there());
        let mut numbers = Vec::new();
        for (card, at) in [
            ("x", behind("a")),
            ("y", behind("x")),
            ("b", InList::First),
            ("z", behind("y")),
        ] {
            numbers.push((card, places.puts(card, "doing", &at)));
        }
        let row = &places.lists["doing"];
        let ids: Vec<&str> = row.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "x", "y", "z", "c"]);
        assert!(row.is_sorted_by(|a, b| a.1 < b.1), "{row:?}");
        assert!(numbers.iter().all(|(card, number)| {
            row.iter()
                .any(|(id, had)| id == card && had.to_bits() == number.to_bits())
        }));
    }
}
