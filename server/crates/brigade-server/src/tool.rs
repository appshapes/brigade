//! What the follower asks of a tool whose boards are followed. Each tool has one of its own behind it, with its own pace, and one follower goes
//! with each: a tool that does not answer stops no board of another one.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::back::Goes;
use brigade_connect::made::{Made, Told};
use brigade_connect::source::{Attached, Label, Smaller, Tool};
use brigade_connect::tells::{Requests, Write};
use brigade_connect::trello::{Hung, Left, TRELLO};
use brigade_core::connections::Cut;
use tokio::time::Instant;

use crate::app::filed::Going;
use crate::outbound::Takes;
use crate::trello::Trouble;
use crate::trello::looks::{Bar, Look, Pulse, What};

/// The tool of that key, where this server knows one.
pub fn named(key: &str) -> Option<Tool> {
    [TRELLO].into_iter().find(|tool| tool.key == key)
}

/// A tool whose boards are followed. No call lets it list what nobody named: each has the boards, the board or the card that it is about.
pub trait There: Send + Sync + 'static {
    const TOOL: Tool;
    /// How many seconds before the last look what was done there is asked for again: the clocks there and here are not one.
    const OVERLAP: i64;

    /// The largest files that it takes, the smallest first, where it is one thing on one board and another on the next.
    const LARGEST: &'static [u64];

    /// How often a board with so many open cards is read whole, whatever was heard of it.
    fn whole_every(cards: usize) -> Duration;

    /// What goes there in the tool's own form, for one board as it was read.
    type Requests<'a>: Requests
    where
        Self: 'a;

    /// Each of these boards that the account sees now, and by what it is told that something on it was changed.
    fn pulses(
        &self,
        boards: &BTreeSet<String>,
    ) -> impl Future<Output = Result<BTreeMap<String, Pulse>, Trouble>> + Send;

    /// Looks at a board that is here. Of `of` the first is from when on what was done there is asked for, the lists that had a word of ours are next,
    /// and the last is when the account was let in. None, with nothing of the board read, when it was let in anew. What it saw has that board,
    /// also where only some cards were read.
    fn look_again(
        &self,
        board: &str,
        of: (Moment, &BTreeSet<String>, &str),
        what: What,
    ) -> impl Future<Output = Result<Option<Look>, Trouble>> + Send;

    /// Asks for cards that a look had no word of, and takes in where they went.
    fn look_for_cards(
        &self,
        board: &str,
        look: &mut Look,
        cards: &[String],
    ) -> impl Future<Output = Result<(), Trouble>> + Send;

    /// Whether the account may still read a board, by that board's own word.
    fn is_on(&self, board: &str) -> impl Future<Output = Result<bool, Trouble>> + Send;

    /// Why a board is read no more, as it stands there now. `had` is the workspace that it was brought from.
    fn cut(had: &str, now: (&str, bool)) -> Option<Cut>;

    /// Whether the lists of a board are in a look as its pulse has them.
    fn has_lists_of(look: &Look, as_it_is: &str) -> bool;

    /// All labels of the board that was looked at, with their ids.
    fn labels(look: &Look) -> Vec<(String, Label)>;

    /// Why nothing may be written on a board there, where that is so.
    fn bars(&self, board: &str) -> impl Future<Output = Result<Option<Bar>, Trouble>> + Send;

    /// Waits for the turn of one write. Whoever has it asks right then whether it may still go.
    fn turn(&self) -> impl Future<Output = ()> + Send;

    /// The requests for a board as it was looked at. `goes` are all changes of cards that go to it before it is looked at again. New cards
    /// are not among them: they are asked for one by one.
    fn requests<'a>(&'a self, look: &'a Look, goes: &[Goes]) -> Self::Requests<'a>;

    /// Sends one of them, once, for whoever has waited for its turn.
    fn writes(&self, write: &Write) -> impl Future<Output = Result<(), Trouble>> + Send;

    /// Makes a card, once. None where the answer says nothing that can be read of it.
    ///
    /// # Errors
    /// `Busy`, `NotTaken`, `Gone` and `Refused` only where it is sure that no card was made: it is asked for again, or given up. Whatever
    /// can have made one all the same, such as an answer that did not come in time, is another one, and the card is looked for then.
    fn makes(&self, write: &Write) -> impl Future<Output = Result<Option<Made>, Trouble>> + Send;

    /// The account's own id.
    fn own_id(&self) -> impl Future<Output = Result<String, Trouble>> + Send;

    /// The cards that the account made on these boards since a moment. It can name others beside them.
    fn own_cards(
        &self,
        boards: &BTreeSet<String>,
        since: Moment,
    ) -> impl Future<Output = Result<Vec<Told>, Trouble>> + Send;

    /// What can hide a card that was made on a board. `from` are the time from which its history is looked through, and the one since which
    /// the card can have been made, in this order.
    fn left(&self, board: &str, from: (Moment, Moment))
    -> impl Future<Output = Result<Left, Trouble>> + Send;

    /// When a card was made, by its id alone. Cards are told apart by it after an answer was lost, so a tool whose
    /// ids do not say it needs another way to find its card, and cannot only answer none here.
    fn made_at(card: &str) -> Option<Moment>;

    /// The time at the tool, by its last answer.
    fn time_there(&self) -> Option<Moment>;

    /// When it answered last.
    fn answered(&self) -> Option<Instant>;

    /// What hangs on one card now, and the account's own id, by which its own are known.
    fn attachments(&self, card: &str) -> impl Future<Output = Result<(Hung, String), Trouble>> + Send;

    /// Puts a file on a card, once, for whoever has waited for its turn.
    fn gives(
        &self,
        card: &str,
        named: (&str, &str),
        file: Going,
    ) -> impl Future<Output = Result<Attached, Trouble>> + Send;

    /// The smaller versions of a picture on a card.
    fn smaller(&self, card: &str, file: &str) -> impl Future<Output = Result<Vec<Smaller>, Trouble>> + Send;

    /// Where the bytes of a file on a card are asked for, or those of its smaller version `small`. None where either has an id that is none.
    fn file(card: &str, file: &str, small: Option<&str>) -> Option<String>;

    /// What takes a file off a card.
    fn takes_off(card: &str, file: &str) -> Option<Write>;

    /// Fetches the bytes that [`Self::file`] asks for, and hands them on as they come: at most `most` of them.
    fn fetch<F: Takes>(
        &self,
        asks: &str,
        most: u64,
        to: &mut F,
    ) -> impl Future<Output = Result<Result<(), F::Refused>, Trouble>> + Send;

    /// Has the tool call for these boards and no other, where it is one that calls.
    fn is_called_for(&self, boards: &BTreeSet<String>) -> impl Future<Output = Result<(), Trouble>> + Send;
}
