//! The archived cards of a board, for a team that follows it, once an owner of it asked for them.

use std::collections::BTreeSet;
use std::time::Duration;

use tokio::time::Instant;

use brigade_connect::source::Source;
use brigade_connect::trello::asks;

use super::looks::parsed;
use super::reading::Pages;
use super::{Trello, Trouble};

/// The most bytes that are held at once of a board's cards.
const MOST_BYTES: usize = 48 << 20;

/// How many cards are read before they are written.
pub const AT_ONCE: usize = 30;

/// How long one takes at least, of all teams' together. Trello counts the questions of all of them as one, and nobody waits for a card of
/// long ago.
const EACH_TAKES: Duration = Duration::from_millis(if cfg!(test) { 2 } else { 250 });

impl Trello {
    /// A board with every card of it that is archived, or in an archived list, of which nothing is said but that and when it was
    /// changed last. None, with nothing of the board read, when the account was taken off it and added again since `added`.
    ///
    /// # Errors
    /// What became of the question that was not answered, and [`Trouble::Gone`] when the account is not on the board.
    pub async fn archive(&self, board: &str, added: &str) -> Result<Option<Source>, Trouble> {
        let account = self.own().await?.id;
        if !self.is_on_since(board, &account, added).await? {
            return Ok(None);
        }
        let of_board = { self.calls.text(&asks::board(board)).await? }.ok_or(Trouble::TooLarge)?;
        let mut room = MOST_BYTES;
        let mut pages = Pages::new(&self.calls, &mut room);
        let read = pages.read(usize::MAX, |_, last| asks::all_cards(board, last), |_| ());
        let (pages, is_all) = read.await?;
        if !is_all {
            return Err(Trouble::TooLarge);
        }
        parsed(&of_board, (&[], &pages), &[], &account).await.map(Some)
    }

    /// The board with these cards of it alone, whole, as [`Self::archive`] has it. One that is there no more is missing.
    ///
    /// # Errors
    /// As [`Self::archive`]'s.
    pub async fn archived(
        &self,
        board: &str,
        added: &str,
        cards: &[String],
    ) -> Result<Option<Source>, Trouble> {
        let account = self.own().await?.id;
        if !self.is_on_since(board, &account, added).await? {
            return Ok(None);
        }
        let of_board = { self.calls.text(&asks::board(board)).await? }.ok_or(Trouble::TooLarge)?;
        let (mut room, mut read) = (MOST_BYTES, super::looks::Read::default());
        for card in cards {
            {
                // Whoever has waited longest is next, whichever team's it is.
                let mut next = self.next_archived.lock().await;
                tokio::time::sleep_until(*next).await;
                *next = Instant::now() + EACH_TAKES;
            }
            let one = self.cards(&BTreeSet::from([card.clone()]), &mut room).await?;
            // Trello has it, and says more of it than is read.
            if one.cards.is_empty() && one.gone.is_empty() {
                return Err(Trouble::TooLarge);
            }
            read.cards.extend(one.cards);
            read.gone.extend(one.gone);
        }
        self.is_there_for(&read, board).await?;
        parsed(&of_board, (&read.cards, &[]), &[], &account)
            .await
            .map(Some)
    }
}
