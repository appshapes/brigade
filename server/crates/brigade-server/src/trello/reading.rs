//! One board, read whole.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use brigade_connect::apart::apart;
use brigade_connect::source::Source;
use brigade_connect::trello::{self, Answered, asks, way};

use super::calls::{Calls, Trouble};

/// The longest that a board is read.
pub const MOST_TIME: Duration = Duration::from_secs(5 * 60);

/// The most of one board that is held while it is read, in bytes.
const MOST_BYTES: usize = 64 << 20;

/// More open cards than come: a board that has them does not come, and says so.
const MOST_CARDS: usize = 11_000;

/// The most answers of one kind.
const MOST_ANSWERS: usize = 60;

/// The fewest things that are asked for at once, where more of them were too long an answer.
const FEWEST: usize = 10;

/// What Trello answered of a board.
pub struct Whole {
    board: String,
    cards: Vec<String>,
    all_cards: Vec<String>,
    history: Vec<String>,
}

impl Whole {
    /// The board with its lists and labels, as Trello answered it.
    pub fn board(&self) -> &str {
        &self.board
    }

    /// The same with more of its history, which may have been in it already.
    pub fn and(mut self, history: Vec<String>) -> Self {
        self.history.extend(history);
        self
    }

    /// The board in words of no tool, without the empty lists that had a word of ours for their name.
    pub fn source(&self, account: &str, words: &BTreeSet<String>) -> Option<Source> {
        let answered = Answered {
            board: &self.board,
            cards: &texts(&self.cards),
            all_cards: &texts(&self.all_cards),
            actions: &texts(&self.history),
        };
        let mut source = trello::read(&[answered], account).ok()?;
        for board in &mut source.boards {
            let used: BTreeSet<&str> = board
                .cards
                .iter()
                .filter(|card| card.stands.is_open())
                .map(|card| card.list.as_str())
                .collect();
            board
                .lists
                .retain(|list| !words.contains(&list.id) || used.contains(list.id.as_str()));
        }
        Some(source)
    }
}

fn texts(of: &[String]) -> Vec<&str> {
    of.iter().map(String::as_str).collect()
}

/// The pages of one kind.
pub struct Pages<'a> {
    calls: &'a Calls,
    /// How many bytes may still come.
    room: &'a mut usize,
}

impl<'a> Pages<'a> {
    pub fn new(calls: &'a Calls, room: &'a mut usize) -> Self {
        Self { calls, room }
    }

    /// Reads pages until there are no more, or `most` things, or no room. A page that would be too long an answer is asked for
    /// with fewer things. Also whether that was all.
    pub async fn read(
        &mut self,
        most: usize,
        asks: impl Fn(usize, Option<&str>) -> String,
        read: impl Fn(usize),
    ) -> Result<(Vec<String>, bool), Trouble> {
        let (mut pages, mut last, mut count) = (Vec::new(), None::<String>, 0);
        let mut size = asks::MOST_ON_A_PAGE;
        while pages.len() < MOST_ANSWERS && count < most {
            let Some(text) = self.calls.text(&asks(size, last.as_deref())).await? else {
                if size == FEWEST {
                    break;
                }
                size = (size / 4).max(FEWEST);
                continue;
            };
            let page = apart(|| way::page(&text)).flatten();
            let (had, oldest) = page.ok_or(Trouble::Unread)?;
            let Some(room) = self.room.checked_sub(text.len()) else {
                break;
            };
            *self.room = room;
            count += had;
            read(count);
            pages.push(text);
            // One that goes on from where it was would never end.
            if had < size || oldest.is_none() || oldest == last {
                return Ok((pages, true));
            }
            last = oldest;
        }
        Ok((pages, false))
    }
}

/// Reads a board with its cards, how many are archived, its comments and who made each card.
///
/// The cards that are open come first and whole. Of the archived ones nothing is asked but that they are there: a board has
/// many, and none of them comes. When a history is longer than is read here, the oldest comments are missing, and the look says
/// so at each card, because the card itself knows how many it has.
pub async fn whole(calls: &Calls, board: &str, cards: &AtomicUsize) -> Result<Whole, Trouble> {
    whole_in(calls, board, cards, MOST_BYTES).await
}

/// The same with so many bytes of room.
pub async fn whole_in(
    calls: &Calls,
    board: &str,
    cards: &AtomicUsize,
    mut room: usize,
) -> Result<Whole, Trouble> {
    let of_board = calls.text(&asks::board(board)).await?.ok_or(Trouble::TooLarge)?;
    room = room.checked_sub(of_board.len()).ok_or(Trouble::TooLarge)?;
    let mut pages = Pages::new(calls, &mut room);
    let read = pages.read(
        MOST_CARDS,
        |most, last| asks::cards(board, most, last),
        |count| cards.store(count, Ordering::Relaxed),
    );
    let (read, is_all) = read.await?;
    // With more than come the board says so itself. Fewer that are not all would be lost without a word.
    if !is_all && cards.load(Ordering::Relaxed) < MOST_CARDS {
        return Err(Trouble::TooLarge);
    }
    let all = pages.read(usize::MAX, |_, last| asks::all_cards(board, last), |_| ());
    let (all, is_all) = all.await?;
    if !is_all {
        return Err(Trouble::TooLarge);
    }
    let history = pages.read(usize::MAX, |most, last| asks::history(board, most, last), |_| ());
    Ok(Whole {
        history: history.await?.0,
        board: of_board,
        cards: read,
        all_cards: all,
    })
}
