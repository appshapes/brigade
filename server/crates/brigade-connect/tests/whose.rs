//! That a card has one work item, in what is about to be written.

#[allow(dead_code)]
mod both;

use std::collections::{BTreeMap, BTreeSet};

use both::*;
use brigade_board::change::Fields;
use brigade_board::elsewhere::{LET_GO, Theirs};
use brigade_board::write::{Author, File};
use brigade_connect::follow::board_then;
use brigade_connect::trello::TRELLO;
use brigade_connect::whose::{TwoOfOne, one_each};

impl Both {
    /// What gives a card to the work item of another one, as it `stands`; `drawn` tells such files apart.
    fn gives(&self, nth: usize, card: &str, stands: &str, drawn: u8) -> File {
        let item = self.item(nth);
        let mut from = item.elsewhere.clone().unwrap();
        card.clone_into(&mut from.id);
        stands.clone_into(&mut from.stands);
        let set = Fields {
            elsewhere: Some(from),
            ..Fields::default()
        };
        let theirs = Theirs {
            tool: TRELLO.key.to_owned(),
            ..Theirs::default()
        };
        let mut random = |out: &mut [u8]| out.fill(drawn);
        let mut author = Author {
            member: "",
            person: "",
            session: "",
            at: at(9),
            random: &mut random,
        };
        author.change_there(item, 0, set, theirs).unwrap()
    }

    fn each(&self, files: &[File], made_for: &[(&str, &str)]) -> Result<BTreeSet<String>, TwoOfOne> {
        let made_for: BTreeMap<String, String> = made_for
            .iter()
            .map(|(card, item)| ((*card).to_owned(), (*item).to_owned()))
            .collect();
        let of = made_for.values().cloned().collect();
        one_each(&self.here, TRELLO, files, &made_for, &of)
    }
}

/// A card is given to a work item only while no other one has it, however that stands there, and only when it was not made for another one.
#[test]
fn a_card_has_one_work_item() {
    let mut both = Both::new();
    let [first, second] = [1, 2].map(|nth| both.item(nth).id.clone());
    let new = "a-new-card";
    assert_eq!(
        both.each(&[both.gives(1, new, "open", 1)], &[]),
        Ok(BTreeSet::new())
    );

    // Made for it, or for another one.
    let ones = Ok(BTreeSet::from([first.clone()]));
    assert_eq!(
        both.each(&[both.gives(1, new, "open", 1)], &[(new, &first)]),
        ones
    );
    assert_eq!(
        both.each(&[both.gives(1, new, "open", 1)], &[(new, &second)]),
        Err(TwoOfOne)
    );

    // Two of one go.
    let two = [both.gives(1, new, "open", 1), both.gives(2, new, "open", 2)];
    assert_eq!(both.each(&two, &[]), Err(TwoOfOne));

    // Another one has it, also one that was let go of.
    assert_eq!(
        both.each(&[both.gives(1, "card2", "open", 1)], &[]),
        Err(TwoOfOne)
    );
    both.here = board_then(&both.here, &[both.gives(2, "card2", LET_GO, 3)]);
    assert_eq!(
        both.each(&[both.gives(1, "card2", "open", 1)], &[]),
        Err(TwoOfOne)
    );

    // One that has it is told how it stands, and nothing else that is written is looked at.
    assert_eq!(
        both.each(&[both.gives(2, "card2", "open", 1)], &[]),
        Ok(BTreeSet::new())
    );
    let words = both.gives(1, "card1", "open", 1);
    let words = File {
        path: words.path.replace("items/", "projects/"),
        ..words
    };
    assert_eq!(both.each(&[words], &[]), Ok(BTreeSet::new()));
}
