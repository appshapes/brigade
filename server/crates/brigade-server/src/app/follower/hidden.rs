//! What can keep the server from knowing that a work item has no card there. That one has none is believed only when nothing here is so
//! ([`super::makes::judged`]), and one is asked for only then: each new reason has its place in this list, and is asked after in one function.

use std::collections::BTreeSet;

use brigade_connect::made::{CLOCKS, LOOKED_BACK, New, Settled, Told, settled};

use super::super::asked::{Asking, Open};
use super::Moment;
use crate::engine::AtWork;
use crate::tool::There;
use crate::trello::Trouble;

/// A reason for which nobody can say that there is no card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hidden {
    /// The server's own file of what it asked for cannot be read.
    OwnFileUnread,
    /// That file is younger than the work item, and the one before it is gone, with whatever was asked for then.
    OwnFileNew,
    /// The server has another account by now. What that made says nothing of what the one before it made.
    AnotherAccount,
    /// The tool refuses what is asked, or says nothing that can be read, and does so for good, or it did not say it for ten minutes though it
    /// answers other questions.
    NotSaid,
    /// A card was taken to a board that the account is not on, and can be the one.
    CardTaken,
    /// A whole list was, and nothing says what was in it.
    ListTaken,
    /// The account is off the board, though that can be read, or was for a while.
    WasOff,
    /// The board was closed for a while.
    WasClosed,
}

/// So often is the tool asked in vain what came of a request, while it answers other questions: a minute each.
const UNSAID_AT_MOST: u32 = 10;

/// Where a card can be hidden.
pub enum Where<'a, T> {
    /// In what the server wrote down itself, of a work item that is meant for a board.
    Here(&'a AtWork, &'a New),
    /// At the tool, which is asked for the card of a request.
    There(&'a T, &'a Request<'a>),
}

/// A card that was asked for and not answered for.
pub struct Request<'a> {
    pub open: &'a Open,
    /// The cards that an answer was had for.
    pub known: &'a BTreeSet<String>,
    /// It would be there by now.
    pub is_over: bool,
}

impl Request<'_> {
    /// What came of it, by the cards that the account says that it made, or by the one that has its mark.
    pub fn is(&self, all: &[Told]) -> Settled {
        let open = self.open;
        if open.mark.is_some() {
            return match all {
                [told, ..] => Settled::Is(told.card.clone()),
                [] if self.is_over => Settled::NotMade,
                [] => Settled::NotYet,
            };
        }
        let asked = (open.board.as_str(), open.making.list.as_str(), open.there);
        settled(all, self.known, asked, self.is_over)
    }
}

/// Whether something can hide a card, and what; and beside that what the account says that it made, where the tool was asked. The board there is
/// asked only when the account names none: one that it names is not hidden.
///
/// # Errors
/// Why the tool did not say it now, though it can say it the next time.
pub async fn hides<T: There>(
    asking: &Asking,
    of: Where<'_, T>,
) -> Result<(Option<Hidden>, Vec<Told>), Trouble> {
    let only = |hidden| Ok((Some(hidden), Vec::new()));
    let (trello, request) = match of {
        _ if asking.is_unread() => return only(Hidden::OwnFileUnread),
        Where::Here(work, new) => {
            let is_new = asking.now().is_from_before(&work.team_ref, new);
            return Ok((is_new.then_some(Hidden::OwnFileNew), Vec::new()));
        }
        Where::There(trello, request) => (trello, request),
    };
    let there = request.open.there;
    let said = async {
        let board = &request.open.board;
        let all = if let Some(mark) = &request.open.mark {
            let made = trello.marked((board, there), mark).await?;
            let told = made.map(|card| Told {
                card,
                ..Told::default()
            });
            Vec::from_iter(told)
        } else {
            if trello.own_id().await? != request.open.by {
                return only(Hidden::AnotherAccount);
            }
            let boards = BTreeSet::from([board.clone()]);
            trello.own_cards(&boards, back_by(there, LOOKED_BACK)).await?
        };
        if request.is(&all) != Settled::NotMade {
            return Ok((None, all));
        }
        let looked = back_by(there, LOOKED_BACK);
        let left = trello.left(&request.open.board, (looked, there)).await?;
        let can_be = |card: &String| {
            !request.known.contains(card) && T::made_at(card).is_none_or(|at| at >= back_by(there, CLOCKS))
        };
        let hidden = if left.cards.iter().any(can_be) {
            Some(Hidden::CardTaken)
        } else if left.list {
            Some(Hidden::ListTaken)
        } else if left.was_off {
            Some(Hidden::WasOff)
        } else if left.was_closed {
            Some(Hidden::WasClosed)
        } else {
            let is_off = !trello.is_on(&request.open.board).await?;
            is_off.then_some(Hidden::WasOff)
        };
        Ok((hidden, all))
    };
    let trouble = match said.await {
        Err(trouble) => trouble,
        said => return said,
    };
    // Asking again says the same of these.
    let is_for_good = matches!(
        trouble,
        Trouble::TooLarge | Trouble::Unread | Trouble::Gone | Trouble::Refused
    );
    if asking.is_unsaid(trello.answered()) >= UNSAID_AT_MOST || is_for_good {
        return only(Hidden::NotSaid);
    }
    Err(trouble)
}

fn back_by(at: Moment, seconds: i64) -> Moment {
    Moment {
        seconds: at.seconds - seconds,
        nanos: 0,
    }
}
