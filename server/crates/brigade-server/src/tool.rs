//! What the follower asks of a tool whose boards are followed. Each tool has one of its own behind it, with its own pace, and one follower goes
//! with each: a tool that does not answer stops no board of another one.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::back::Goes;
use brigade_connect::copies::{Issue, Those};
use brigade_connect::jira::JIRA;
use brigade_connect::made::{Made, Told};
use brigade_connect::source::{Attached, Label, Smaller, Tool};
use brigade_connect::tells::{Requests, Write};
use brigade_connect::trello::{Hung, Left, TRELLO};
use brigade_core::connections::{Cut, Named};
use brigade_core::state::Team;
use brigade_core::trials::{self, Trial};
use tokio::time::Instant;

use crate::app::filed::Going;
use crate::engine::AtWork;
use crate::outbound::Takes;
use crate::trello::Trouble;
use crate::trello::looks::{Bar, Look, Pulse, What};

/// The tools that this server knows, each with what an owner turns on for their team to have it.
const ALL: &[(Tool, &Trial)] = &[
    (TRELLO, &trials::TRELLO),
    (JIRA, &trials::JIRA),
    // The made-up one of the tests has no switch of its own.
    #[cfg(test)]
    (crate::trello::slate::SLATE, &trials::TRELLO),
];

/// The tool of that key, where this server knows one.
pub fn named(key: &str) -> Option<Tool> {
    all().find(|tool| tool.key == key)
}

pub fn all() -> impl Iterator<Item = Tool> {
    ALL.iter().map(|(tool, _)| *tool)
}

/// What an owner turns on to have that tool.
pub fn switch(tool: Tool) -> Option<&'static Trial> {
    let mut all = ALL.iter();
    all.find(|(one, _)| one.key == tool.key).map(|(_, trial)| *trial)
}

/// What an owner turns on to have any of them.
pub fn switches() -> Vec<&'static Trial> {
    ALL.iter().map(|(_, trial)| *trial).collect()
}

/// Whether a team has that tool.
pub fn is_on(team: &Team, key: &str) -> bool {
    let mut all = ALL.iter();
    all.any(|(tool, trial)| tool.key == key && team.trials.contains_key(trial.name))
}

/// Why something was not done there, and the tool's own words where it did not take it and said why: one line, looked through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotDone {
    pub why: Trouble,
    pub says: Option<String>,
    /// Of a card that was not made: what somebody has to fill in on it, by the tool's names.
    pub wants: Vec<String>,
}

impl From<Trouble> for NotDone {
    fn from(why: Trouble) -> Self {
        Self {
            why,
            says: None,
            wants: Vec::new(),
        }
    }
}

/// The turn to read something large whole, which one alone has in the whole server, as long as it is kept. It is waited for before one of the
/// places at which boards are worked on ([`crate::app::arrivals::Arrivals::place`]) and never at one: a team that waits keeps no other from its.
pub type Alone<'a> = tokio::sync::MutexGuard<'a, ()>;

/// A tool whose boards are followed. No call lets it list what nobody named: each has the boards, the board or the card that it is about. The
/// one exception is [`There::later`], and it says what allows it.
pub trait There: Send + Sync + 'static {
    const TOOL: Tool;
    /// How many seconds before the last look what was done there is asked for again: the clocks there and here are not one.
    const OVERLAP: i64;

    /// Whether nothing but the minute's question tells that a board was closed to the account and is open again. Then it is asked for in a pause too.
    const TELLS_NO_BREAK: bool = false;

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

    /// The open boards of a workspace by name, for the owners of a team to be told which of them is a later one. Asked only for a workspace
    /// that an owner of the team brought as a whole, which is what allows it there, and right after [`Self::pulses`], from whose answer it is.
    /// None where the account is not in that workspace since `added`, and where the tool does not say.
    ///
    /// A board that not everybody in the workspace can see is never among them. Without an owner's decision for that very tool, it answers
    /// none: nobody is told there of what they did not bring.
    fn later(
        &self,
        workspace: &str,
        added: &str,
    ) -> impl Future<Output = Result<Option<Vec<Named>>, Trouble>> + Send;

    /// Waits until the look that comes next may begin, where it is to read more than two at once may. It decides that with it.
    fn alone(&self, _: &AtWork, _: &What) -> impl Future<Output = Option<Alone<'_>>> + Send {
        std::future::ready(None)
    }

    /// Looks at a board that is here, for the team that it is here for. What was done there is asked for from `since` on. None, with nothing of
    /// the board read, when the account was let in anew. What it saw has that board, also where only some cards were read.
    fn look_again(
        &self,
        of: &AtWork,
        since: Moment,
        what: What,
    ) -> impl Future<Output = Result<Option<Look>, Trouble>> + Send;

    /// Asks for cards that a look had no word of, and takes in where they went.
    fn look_for_cards(
        &self,
        of: &AtWork,
        look: &mut Look,
        cards: &[String],
    ) -> impl Future<Output = Result<(), Trouble>> + Send;

    /// Whether the account may still read a board, by that board's own word.
    fn is_on(&self, board: &str) -> impl Future<Output = Result<bool, Trouble>> + Send;

    /// Why a board is read no more, as it stands there now. `had` is the workspace that it was brought from.
    fn cut(had: &str, now: (&str, bool)) -> Option<Cut>;

    /// The cards of a board that are not on the team's board though somebody copied them by a script: which of them are meant is said with
    /// what was found there.
    fn copied(
        &self,
        _of: &AtWork,
        _those: &Those,
    ) -> impl Future<Output = Result<Vec<Issue>, Trouble>> + Send {
        std::future::ready(Ok(Vec::new()))
    }

    /// A board of a team cannot be read any more, from now on.
    fn is_shut(&self, _team_ref: &str, _board: &str) {}

    /// Forgets what one of these teams showed to be its own where that cannot be read any more. Asked each minute, because no look is at what nobody
    /// brought.
    fn sees_shown(&self, _teams: &BTreeSet<String>) -> impl Future<Output = ()> + Send {
        async {}
    }

    /// Whether the lists of a board are in a look as its pulse has them.
    fn has_lists_of(look: &Look, as_it_is: &str) -> bool;

    /// All labels of the board that was looked at, with their ids.
    fn labels(look: &Look) -> Vec<(String, Label)>;

    /// Whether the operator lets anything go there at all.
    fn writes_back(&self) -> bool {
        true
    }

    /// Why nothing may be written on a board there, where that is so.
    fn bars(&self, board: &str) -> impl Future<Output = Result<Option<Bar>, Trouble>> + Send;

    /// Waits for the turn of one write. Whoever has it asks right then whether it may still go.
    fn turn(&self) -> impl Future<Output = ()> + Send;

    /// The requests for a board as it was looked at. `goes` are all changes of cards that go to it before it is looked at again. New cards
    /// are not among them: they are asked for one by one.
    fn requests<'a>(&'a self, look: &'a Look, goes: &[Goes]) -> Self::Requests<'a>;

    /// Sends one of them, once, for whoever has waited for its turn.
    fn writes(&self, write: &Write) -> impl Future<Output = Result<(), NotDone>> + Send;

    /// Makes a card, once. None where the answer says nothing that can be read of it.
    ///
    /// # Errors
    /// `Busy`, `NotTaken`, `Gone` and `Refused` only where it is sure that no card was made: it is asked for again, or given up. Whatever
    /// can have made one all the same, such as an answer that did not come in time, is another one, and the card is looked for then.
    fn makes(&self, write: &Write) -> impl Future<Output = Result<Option<Made>, NotDone>> + Send;

    /// What a card that is asked for now for a work item can be found by there when the answer is lost: another one for each request. None
    /// for a tool that takes nothing of the kind: then [`Self::own_cards`] says what came of it.
    fn mark(&self, item: &str) -> Option<String>;

    /// The card with that mark, wherever the account can see it, asked for on that board at that moment there. None where there is none yet.
    ///
    /// Once the request is a minute old, none is taken for the word that no card was made, and another is asked for.
    ///
    /// # Errors
    /// Also where it found none and cannot know that, such as a search that can be later than that: the card is then looked for again, and
    /// after ten minutes the work item says that it is not known.
    fn marked(
        &self,
        asked: (&str, Moment),
        mark: &str,
    ) -> impl Future<Output = Result<Option<Made>, Trouble>> + Send;

    /// The account's own id.
    fn own_id(&self) -> impl Future<Output = Result<String, Trouble>> + Send;

    /// The cards that the account made on these boards since a moment. It can name others beside them. A tool that takes a mark is never
    /// asked.
    fn own_cards(
        &self,
        boards: &BTreeSet<String>,
        since: Moment,
    ) -> impl Future<Output = Result<Vec<Told>, Trouble>> + Send;

    /// What can hide a card that was made on a board. `from` are the time from which its history is looked through, and the one since which
    /// the card can have been made, in this order.
    fn left(&self, board: &str, from: (Moment, Moment))
    -> impl Future<Output = Result<Left, Trouble>> + Send;

    /// When a card was made, by its id alone; none where that does not say it. By this a card is known to be too early for one whose answer
    /// was lost, so without it more of them wait until that is settled.
    fn made_at(card: &str) -> Option<Moment>;

    /// The time at the tool, by its last answer.
    fn time_there(&self) -> Option<Moment>;

    /// When it answered last.
    fn answered(&self) -> Option<Instant>;

    /// What hangs now on one card of the board that is at work, and the account's own id, by which its own are known.
    fn attachments(
        &self,
        of: &AtWork,
        card: &str,
    ) -> impl Future<Output = Result<(Hung, String), Trouble>> + Send;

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
