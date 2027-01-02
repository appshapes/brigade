//! Where an issue stands in its list in Jira: by its rank, which Jira gives it behind or before another issue. A list here can have the issues
//! of several statuses, and they stand in one row by it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::back::{Goes, InList};
use crate::source::SourceBoard;

/// The open issues of a space that have a rank, list by list in their order, as they stand once each that goes to another place went there.
#[derive(Clone, Debug, Default)]
pub struct Places {
    rows: BTreeMap<String, Vec<String>>,
    /// The rank of each as it was read, but for those that got another one since.
    ranks: BTreeMap<String, String>,
    /// The list of each that was read.
    lists: BTreeMap<String, String>,
    /// Where each that went was put.
    put: BTreeMap<String, InList>,
    /// Those of them of which it is not known where they stand.
    lost: BTreeSet<String>,
}

impl Places {
    /// `goes` are all that go to the space as it was read: whoever goes to another place is where it goes, and not where it was.
    #[must_use]
    pub fn of(there: &SourceBoard, goes: &[Goes]) -> Self {
        let moving = goes.iter().filter(|goes| goes.set.place.is_some());
        let moving: BTreeSet<&str> = moving.map(|goes| goes.card.as_str()).collect();
        let cards = { there.cards.iter() }.filter(|card| card.stands.is_open());
        let cards = cards.map(|card| (&card.rank, &card.id, &card.list));
        let others = there.others.iter().map(|row| (&row.rank, &row.id, &row.list));
        let all: BTreeSet<_> = { cards.chain(others) }
            .filter(|(rank, id, _)| !rank.is_empty() && !moving.contains(id.as_str()))
            .collect();
        let mut places = Self::default();
        for (_, id, list) in all {
            places.rows.entry(list.clone()).or_default().push(id.clone());
        }
        let cards = there.cards.iter().map(|card| (&card.id, &card.rank));
        let ranks = cards.chain(there.others.iter().map(|row| (&row.id, &row.rank)));
        places.ranks = { ranks.filter(|(_, rank)| !rank.is_empty()) }
            .map(|(id, rank)| (id.clone(), rank.clone()))
            .collect();
        places.lists = { there.cards.iter() }
            .map(|card| (card.id.clone(), card.list.clone()))
            .collect();
        places
    }

    /// Puts an issue where it is to stand, and says it as Jira is asked for it. None where it stands there by the rank that it has, and where it
    /// is beside nothing that has one, as in an empty list and in a space that knows no order.
    pub fn puts(&mut self, goes: &Goes) -> Option<Value> {
        let list = goes.set.list.as_ref().or_else(|| self.lists.get(&goes.card))?;
        let mut at = goes.set.place.as_ref()?;
        // What was to stand behind one that is not where it was put stands behind the one before that.
        while let InList::Behind(one) = at
            && self.lost.contains(one)
        {
            at = self.put.get(one)?;
        }
        let row = self.rows.entry(list.clone()).or_default();
        let nth = match at {
            InList::First => 0,
            InList::Behind(one) => { row.iter() }
                .position(|id| id == one)
                .map_or(row.len(), |nth| nth + 1),
        };
        let (before, after) = (
            nth.checked_sub(1).map(|nth| row[nth].clone()),
            row.get(nth).cloned(),
        );
        row.insert(nth, goes.card.clone());
        let at = at.clone();
        self.put.insert(goes.card.clone(), at);
        let rank = |id: &String| self.ranks.get(id);
        let is_right = rank(&goes.card).is_some_and(|own| {
            let is_before = before
                .as_ref()
                .is_none_or(|id| rank(id).is_some_and(|rank| rank < own));
            is_before
                && after
                    .as_ref()
                    .is_none_or(|id| rank(id).is_some_and(|rank| own < rank))
        });
        if is_right {
            return None;
        }
        self.ranks.remove(&goes.card);
        match before {
            Some(before) => Some(json!({"issues": [goes.card], "rankAfterIssue": before})),
            None => Some(json!({"issues": [goes.card], "rankBeforeIssue": after?})),
        }
    }

    pub fn did_not_move(&mut self, card: &str) {
        for row in self.rows.values_mut() {
            row.retain(|id| id != card);
        }
        self.lost.insert(card.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::back::Set;
    use crate::source::Row;

    fn there() -> SourceBoard {
        let row = |id: &str, list: &str, rank: &str| Row {
            id: id.to_owned(),
            list: list.to_owned(),
            rank: rank.to_owned(),
            ..Row::default()
        };
        let others = vec![
            row("3", "doing", "0|i3:"),
            row("1", "doing", "0|i1:"),
            row("2", "doing", "0|i2:"),
            row("8", "unranked", ""),
        ];
        SourceBoard {
            others,
            ..SourceBoard::default()
        }
    }

    fn goes(id: &str, list: &str, at: InList) -> Goes {
        Goes {
            card: id.to_owned(),
            number: 1,
            set: Set {
                list: Some(list.to_owned()),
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

    /// Each stands beside one that is there by then, whoever went before it.
    #[test]
    fn a_place_is_beside_another_issue() {
        let behind = |id: &str| InList::Behind(id.to_owned());
        let after = |id: &str, one: &str| Some(json!({"issues": [id], "rankAfterIssue": one}));
        let all = [
            goes("5", "doing", InList::First),
            goes("6", "doing", InList::First),
            goes("2", "doing", behind("3")),
            goes("7", "doing", behind("2")),
            goes("9", "done", InList::First),
            goes("4", "unranked", behind("8")),
        ];
        let mut places = Places::of(&there(), &all);
        let before = |id: &str, one: &str| Some(json!({"issues": [id], "rankBeforeIssue": one}));
        let asked = all.each_ref().map(|goes| places.puts(goes));
        let is = [
            before("5", "1"),
            before("6", "5"),
            after("2", "3"),
            after("7", "2"),
            None,
            None,
        ];
        assert_eq!(asked, is);

        // One that is not where it was put has nothing behind it.
        let mut places = Places::of(&there(), &all);
        assert_eq!(places.puts(&all[2]), after("2", "3"));
        places.did_not_move("2");
        assert_eq!(places.puts(&all[3]), after("7", "3"));

        // Nothing is asked for one that stands there already.
        let stays = [goes("2", "doing", behind("1")), goes("3", "doing", behind("2"))];
        let mut places = Places::of(&there(), &stays);
        assert_eq!(stays.each_ref().map(|goes| places.puts(goes)), [None, None]);
    }
}
