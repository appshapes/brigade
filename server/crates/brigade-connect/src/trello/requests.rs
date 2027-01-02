//! Trello's requests for one board ([`crate::tells::Requests`]): those of [`super::writes`], with the number of each place.

use std::collections::BTreeMap;

use super::{places, writes};
use crate::back::{Goes, InList};
use crate::made::NewCard;
use crate::source::SourceBoard;
use crate::tells::{Ask, Requests, Write};

pub struct Asks<'a> {
    /// None where the board could not be read: then nothing goes there.
    there: Option<&'a SourceBoard>,
    /// The numbers of the cards that go to another place, counted once for all of them.
    numbers: BTreeMap<String, f64>,
    /// The cards that were made since the board was read: the work item of each, its list and its place there.
    made: Vec<(String, String, InList)>,
    /// The list and the place of the card that was asked for last.
    asked: Option<(String, InList)>,
}

impl<'a> Asks<'a> {
    /// `goes` are all that go to the board as it was read.
    #[must_use]
    pub fn of(there: Option<&'a SourceBoard>, goes: &[Goes]) -> Self {
        Self {
            there,
            numbers: there
                .map(|there| places::numbers(there, goes))
                .unwrap_or_default(),
            made: Vec::new(),
            asked: None,
        }
    }
}

impl Requests for Asks<'_> {
    fn card(&mut self, goes: &Goes) -> Vec<Ask> {
        let number = self.numbers.get(&goes.card).copied();
        let all = writes::card(goes, number).into_iter();
        // Each says by itself how the card is to be then, so none of them waits for another.
        all.map(|(of, write)| Ask {
            of,
            write,
            needs: None,
        })
        .collect()
    }

    fn comment(&self, card: &str, text: &str) -> Option<Write> {
        writes::comment(card, text)
    }

    /// Trello takes no mark.
    fn makes(&mut self, card: &NewCard, _: Option<&str>) -> Option<Write> {
        let number = places::number_of_new(self.there?, &self.made, (&card.list, &card.place));
        self.asked = Some((card.list.clone(), card.place.clone()));
        writes::makes(card, number)
    }

    fn became(&mut self, item: &str, _: &str) {
        let asked = self.asked.take();
        self.made
            .extend(asked.map(|(list, place)| (item.to_owned(), list, place)));
    }

    /// The numbers were counted before the first of them went, and each is between two that stand there.
    fn did_not_move(&mut self, _: &str) {}
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use serde_json::{Value, json};

    use super::*;
    use crate::back::Set;
    use crate::source::Row;

    const LIST: &str = "6b34509b9f3bc1400538d0a1";

    fn id(nth: usize) -> String {
        format!("6b34512c7bd0d77a891018e{nth}")
    }

    fn there() -> SourceBoard {
        let row = |nth: usize, number: f64| Row {
            id: id(nth),
            list: LIST.to_owned(),
            order: number.to_bits(),
            ..Row::default()
        };
        SourceBoard {
            others: vec![row(1, 10.0), row(2, 20.0), row(3, 40.0)],
            ..SourceBoard::default()
        }
    }

    fn goes(nth: usize, at: InList) -> Goes {
        Goes {
            card: id(nth),
            number: 1,
            set: Set {
                list: Some(LIST.to_owned()),
                place: Some(at),
                ..Set::default()
            },
            fields: BTreeMap::new(),
            tags: BTreeSet::new(),
            off: None,
            step: None,
            notes: Vec::new(),
        }
    }

    fn pos(write: &Write) -> Value {
        serde_json::from_str::<Value>(&write.body).unwrap()["pos"].clone()
    }

    /// Three that are on their way are counted together, whichever of them is asked for first and whatever became of another.
    #[test]
    fn several_cards_have_the_numbers_that_were_counted_for_all_of_them() {
        let (there, behind) = (there(), |nth: usize| InList::Behind(id(nth)));
        let all = [goes(3, InList::First), goes(7, behind(3)), goes(8, behind(7))];
        let counted = places::numbers(&there, &all);
        let mut asks = Asks::of(Some(&there), &all);
        for goes in all.iter().rev() {
            asks.did_not_move(&id(3));
            let of_it = asks.card(goes);
            assert_eq!(of_it.len(), 1);
            assert_eq!(of_it[0].needs, None);
            assert_eq!(pos(&of_it[0].write), json!(counted[&goes.card]));
            assert!(of_it[0].write == writes::card(goes, Some(counted[&goes.card]))[0].1);
        }
    }

    /// A new card stands behind the one that was made before it, which is known by its work item alone; one that was not made is passed over.
    #[test]
    fn a_new_card_stands_behind_the_one_that_was_made_before_it() {
        let there = there();
        let card = |place: InList| NewCard {
            title: "Quay 9".to_owned(),
            list: LIST.to_owned(),
            place,
            ..NewCard::default()
        };
        let mut asks = Asks::of(Some(&there), &[]);
        let mut at = |place: InList| pos(&asks.makes(&card(place), None).unwrap());
        assert_eq!(at(InList::Behind(id(1))), json!(15.0));
        // That one was refused.
        assert_eq!(at(InList::Behind(id(2))), json!(30.0));
        asks.became("item", &id(9));
        let mut at = |place: InList| pos(&asks.makes(&card(place), None).unwrap());
        assert_eq!(at(InList::Behind("item".to_owned())), json!(35.0));
        assert_eq!(at(InList::Behind(id(1))), json!(15.0));
    }
}
