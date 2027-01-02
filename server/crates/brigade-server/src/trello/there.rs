//! Trello as the follower asks it. Everything here is what [`Trello`] does by itself.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::back::Goes;
use brigade_connect::made::{Made, Told};
use brigade_connect::source::{Attached, Label, Smaller, Tool};
use brigade_connect::tells::Write;
use brigade_connect::trello::requests::Asks;
use brigade_connect::trello::{self, Hung, Left, TRELLO, asks, way, writes};
use brigade_core::connections::{Cut, Named};
use tokio::time::Instant;

use super::looks::{Bar, Look, Pulse, What};
use super::{Trello, Trouble};
use crate::app::filed::Going;
use crate::engine::AtWork;
use crate::outbound::Takes;
use crate::tool::{NotDone, There};

impl There for Trello {
    const TOOL: Tool = TRELLO;
    const OVERLAP: i64 = 10 * 60;
    /// On a board of a free workspace, and on one that is paid for.
    const LARGEST: &'static [u64] = &[10 << 20, 250 << 20];

    type Requests<'a> = Asks<'a>;

    /// For what moves no time there: the name of a label, and who is on the board.
    fn whole_every(_: usize) -> Duration {
        Duration::from_secs(60 * 60)
    }

    /// The questions have all boards that the account sees. These say only which workspaces it asks for first.
    async fn pulses(&self, boards: &BTreeSet<String>) -> Result<BTreeMap<String, Pulse>, Trouble> {
        self.state().follows(boards);
        self.pulses().await
    }

    async fn later(&self, workspace: &str, added: &str) -> Result<Option<Vec<Named>>, Trouble> {
        self.later(workspace, added).await
    }

    async fn look_again(&self, of: &AtWork, since: Moment, what: What) -> Result<Option<Look>, Trouble> {
        let its = (since, &of.followed.words, of.followed.added.as_str());
        self.look_again(&of.board, its, what).await
    }

    async fn look_for_cards(&self, of: &AtWork, look: &mut Look, cards: &[String]) -> Result<(), Trouble> {
        self.look_for_cards(&of.board, look, cards).await
    }

    async fn is_on(&self, board: &str) -> Result<bool, Trouble> {
        self.is_on(board).await
    }

    fn cut(had: &str, (workspace, is_closed): (&str, bool)) -> Option<Cut> {
        match is_closed {
            _ if workspace != had => Some(Cut::MovedAway),
            true => Some(Cut::Closed),
            false => None,
        }
    }

    fn has_lists_of(look: &Look, as_it_is: &str) -> bool {
        way::lists_in(as_it_is) == look.lists
    }

    fn labels(look: &Look) -> Vec<(String, Label)> {
        apart(|| writes::labels(&look.board)).unwrap_or_default()
    }

    async fn bars(&self, board: &str) -> Result<Option<Bar>, Trouble> {
        self.bars(board).await
    }

    async fn turn(&self) {
        self.turn().await;
    }

    fn requests<'a>(&'a self, look: &'a Look, goes: &[Goes]) -> Asks<'a> {
        Asks::of(look.source.boards.first(), goes)
    }

    async fn writes(&self, write: &Write) -> Result<(), NotDone> {
        Ok(self.writes(write).await?)
    }

    async fn makes(&self, write: &Write) -> Result<Option<Made>, NotDone> {
        Ok(self.makes(write).await?)
    }

    fn mark(&self, _: &str) -> Option<String> {
        None
    }

    async fn marked(&self, _: (&str, Moment), _: &str) -> Result<Option<Made>, Trouble> {
        Ok(None)
    }

    async fn own_id(&self) -> Result<String, Trouble> {
        self.own_id().await
    }

    /// It tells what the account did, on whatever board that was.
    async fn own_cards(&self, _: &BTreeSet<String>, since: Moment) -> Result<Vec<Told>, Trouble> {
        self.own_cards(since).await
    }

    async fn left(&self, board: &str, from: (Moment, Moment)) -> Result<Left, Trouble> {
        self.left(board, from).await
    }

    fn made_at(card: &str) -> Option<Moment> {
        trello::made_at(card)
    }

    fn time_there(&self) -> Option<Moment> {
        self.time_there()
    }

    fn answered(&self) -> Option<Instant> {
        self.answered()
    }

    async fn attachments(&self, _: &AtWork, card: &str) -> Result<(Hung, String), Trouble> {
        self.attachments(card).await
    }

    async fn gives(&self, card: &str, named: (&str, &str), file: Going) -> Result<Attached, Trouble> {
        self.gives(card, named, file).await
    }

    async fn smaller(&self, card: &str, file: &str) -> Result<Vec<Smaller>, Trouble> {
        self.smaller(card, file).await
    }

    fn file(card: &str, file: &str, small: Option<&str>) -> Option<String> {
        asks::file(card, file, small)
    }

    fn takes_off(card: &str, file: &str) -> Option<Write> {
        writes::takes_off(card, file)
    }

    async fn fetch<F: Takes>(
        &self,
        asks: &str,
        most: u64,
        to: &mut F,
    ) -> Result<Result<(), F::Refused>, Trouble> {
        self.fetch(asks, most, to).await
    }

    async fn is_called_for(&self, boards: &BTreeSet<String>) -> Result<(), Trouble> {
        self.is_called_for(boards).await
    }
}
