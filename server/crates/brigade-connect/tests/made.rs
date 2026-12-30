//! Which work made here gets a card there, and which card it is.

#[allow(dead_code)]
mod both;

use both::*;
use brigade_board::change::{Fields, MAX_CHANGES};
use brigade_board::elsewhere::Theirs;
use brigade_board::item::Item;
use brigade_board::write::Author;
use brigade_connect::back::{Back, Stays};
use brigade_connect::follow::board_then;
use brigade_connect::made::{Made, Making, NewCard, Told, WhyNot, due_new, is_full, new_card};
use brigade_connect::trello::TRELLO;

const KEY: &[u8] = b"a key";

impl Both {
    fn back(&self) -> Back<'_> {
        Back {
            tool: TRELLO,
            connection: CONNECTION,
            board: "ferry",
            goes: &self.goes,
            since: at(0),
            went: &self.went,
            known: Some(&self.known),
            key: KEY,
        }
    }

    fn adds(&mut self, title: &str) -> Item {
        let set = Fields {
            list: Some("ideas".to_owned()),
            ..both::title(title)
        };
        self.here(|who, board| who.add(board, set));
        let mut items = self.here.items();
        items.find(|item| item.title == title).unwrap().clone()
    }

    fn talked_about(&mut self, item: &Item, times: usize) {
        let mut nth = 0_u64;
        let mut random = |out: &mut [u8]| {
            nth += 1;
            out.iter_mut()
                .zip(nth.to_be_bytes().iter().cycle())
                .for_each(|(to, byte)| *to = *byte);
        };
        let mut author = Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: at(self.minute),
            random: &mut random,
        };
        let files: Vec<_> = (0..times)
            .map(|more| {
                author
                    .comment_on(item, more, "So it is.", Theirs::default())
                    .unwrap()
            })
            .collect();
        self.here = board_then(&self.here, &files);
    }

    fn new_card(&self, item: &Item) -> Option<Result<(NewCard, Making), WhyNot>> {
        new_card(
            &self.here,
            (&self.back(), Some(at(0))),
            (&self.there, &[]),
            &item.id,
            &[],
        )
    }

    /// Its card is asked for, and no answer comes.
    fn asks_for(&mut self, item: &Item) {
        let (_, making) = self.new_card(item).unwrap().unwrap();
        let making = Making {
            at: at(self.minute),
            ..making
        };
        self.went.making.insert(item.id.clone(), making);
    }
}

/// One that takes hardly any more changes could not say of a card that this is its own, so none is asked for, and it says why.
#[test]
fn one_that_takes_no_more_changes_gets_no_card() {
    let mut both = Both::new();
    let item = both.adds("Talked about for years");
    both.talked_about(&item, MAX_CHANGES - 5);
    let due = due_new(&both.here, &both.back(), Some(at(0)));
    assert_eq!(due.len(), 1, "it is not forgotten");
    assert_eq!(both.new_card(&item), Some(Err((Stays::Full, None))));
    assert!(!is_full(both.here.item(&item.id).unwrap()));

    // It was filled up while its card was made: nothing waits for it.
    let mut both = Both::new();
    let item = both.adds("Talked about for years");
    both.asks_for(&item);
    assert_eq!(due_new(&both.here, &both.back(), Some(at(0))), []);
    both.talked_about(&item, MAX_CHANGES - 2);
    assert!(is_full(both.here.item(&item.id).unwrap()));
    assert_eq!(due_new(&both.here, &both.back(), Some(at(0))).len(), 1);
    assert_eq!(both.new_card(&item), Some(Err((Stays::Full, None))));
}

/// A card of this server's that was there before is none that was asked for since, whatever its title is.
#[test]
fn a_card_that_was_there_before_is_not_the_one() {
    let mut both = Both::new();
    let item = both.adds("Paint the gate");
    // As one whose work item is not here: nobody reads it here.
    let mut own = card(30, "Ideas");
    (own.title, own.is_own, own.made_at) = ("Paint the gate".to_owned(), true, at(both.minute));
    both.there.cards.push(own);
    both.asks_for(&item);
    let made = both.look();
    assert_eq!(made.bound, [""; 0]);

    let mut own = card(31, "Ideas");
    (own.title, own.is_own, own.made_at) = ("Paint the gate".to_owned(), true, at(both.minute));
    both.there.cards.push(own);
    assert_eq!(both.look().bound, [item.id.as_str()]);
    let bound = board_then(&both.here, &both.look().files);
    let from = bound.item(&item.id).unwrap().elsewhere.clone().unwrap();
    assert_eq!(from.id, "card31");
}

/// The history names a card that was made and is among those that are open no more, also one with another title by now.
#[test]
fn the_history_says_which_card_it_was() {
    let mut both = Both::new();
    let item = both.adds("Paint the gate");
    both.asks_for(&item);
    let told = |id: &str, title: &str, minute: i64| Told {
        card: Made {
            id: id.to_owned(),
            number: 31,
            link: "https://trello.com/c/a".to_owned(),
        },
        title: title.to_owned(),
        at: at(minute),
    };
    both.there.made = vec![told("card40", "Paint the gate", both.minute - 60)];
    assert_eq!(both.look().told, []);
    // One that a work item has already is that one's.
    both.there.made.push(told("card3", "Paint the gate", both.minute));
    assert_eq!(both.look().told, []);
    both.there
        .made
        .push(told("card41", "Paint the gate", both.minute));
    let look = both.look();
    let [(id, made)] = &look.told[..] else {
        panic!("{:?}", look.told)
    };
    assert_eq!((id, made.id.as_str()), (&item.id, "card41"));
    assert_eq!(look.bound, [""; 0]);
}
