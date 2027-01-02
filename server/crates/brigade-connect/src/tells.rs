//! What a tool's own requests are made from, for those that change something there. A tool's module makes them, and the server sends them:
//! nothing is sent from here.

use std::collections::BTreeSet;

use crate::back::{Field, Goes};
use crate::made::NewCard;

/// One request that changes something there.
#[derive(Clone, PartialEq, Eq)]
pub struct Write {
    pub method: &'static str,
    /// The path, with no word of anybody's in it.
    pub path: String,
    /// JSON, or empty for what has none.
    pub body: String,
}

/// One request of those that change a card.
#[derive(Clone, PartialEq, Eq)]
pub struct Ask {
    /// The fields that it is of.
    pub of: BTreeSet<Field>,
    pub write: Write,
    /// Which of the same card's has to have been taken before this one goes, by its place among them.
    pub needs: Option<usize>,
}

/// The requests of a tool for one board as it was read, for several cards that go one after the other.
pub trait Requests: Send {
    /// The change of a card, in the order in which its requests go. None for what changes nothing there: a field of `goes` that no request
    /// is of counts as gone, and is never tried again, but for those that [`Requests::may_not`] names. So what else a tool cannot take
    /// has to be left out of `goes` before, and said of it ([`crate::back::Way::stays`]).
    fn card(&mut self, goes: &Goes) -> Vec<Ask>;

    /// What nobody is asked for, because the account may not do it. It waits here until it may.
    fn may_not(&self) -> BTreeSet<Field> {
        BTreeSet::new()
    }

    /// A comment on a card. None where no such comment can be written: nobody is told of it.
    fn comment(&self, card: &str, text: &str) -> Option<Write>;

    /// A new card. `mark` is what it can be found by there when the answer is lost, for a tool that takes one. None where no card can be
    /// made of it.
    fn makes(&mut self, card: &NewCard, mark: Option<&str>) -> Option<Write>;

    /// The card that was asked for last was made for the work item `item`: what is to stand behind that one stands behind `card`.
    fn became(&mut self, item: &str, card: &str);

    /// A request that had a card's place in it was not taken, or not asked for because one that it needs was not, or its answer was lost.
    /// Where the card stands is not known then, so nothing is to be put behind it. It is not called for a place that had no request.
    fn did_not_move(&mut self, card: &str);
}
