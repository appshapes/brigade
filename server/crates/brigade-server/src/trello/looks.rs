//! A board that is here is looked at again: which of all boards changed, and what is on one of them now.
//!
//! One question tells of all boards at once when each was changed last. Of one that was, the server asks when each of its cards
//! was, and reads those that were, each by itself, or the whole board where they are many. Trello's history is asked for who did
//! what alone: what is so is what the cards say.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::made::{Made, Told};
use brigade_connect::source::{Attached, Gone, Label, Row, Smaller, Source, SourceBoard, SourceTag, Tool};
use brigade_connect::trello::way;
use brigade_connect::trello::writes::{self, Write};
use brigade_connect::trello::{self, Answered, Hung, TRELLO, asks};
use brigade_core::Error;
use ring::rand::{SecureRandom, SystemRandom};
use tokio::time::Instant;

use super::calls::Trouble;
use super::reading::{self, Pages, Whole};
use super::{ASKED_EVERY, Added, Asking, State, Trello, since};
use crate::app::filed::Going;
use crate::outbound::{Between, Takes};

/// How many cards are read one by one: with more, the whole board takes no longer.
const ONE_BY_ONE: usize = 30;

/// The most of a history that is read for who did what: of what was done before, nobody is named.
const MOST_DEEDS: usize = 10_000;

/// The most of one look's cards that is held, in bytes.
const MOST_BYTES: usize = 48 << 20;

/// Why nothing that is changed here can go to a board there, though its owner said yes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// The operator's token may only read.
    Key,
    /// The account may only look at that board.
    Board,
}

impl Bar {
    pub fn name(self) -> &'static str {
        match self {
            Self::Key => "key_only_reads",
            Self::Board => "board_only_reads",
        }
    }

    /// What the owner is told who would let changes go there.
    pub fn error(self, Tool { name, .. }: Tool) -> Error {
        match self {
            Self::Key => Error::conflict(
                &format!(
                    "This server's key may only read at {name}. Whoever runs this server can give it one that writes."
                ),
                "key_only_reads",
            ),
            Self::Board => Error::conflict(
                &format!(
                    "Brigade may only look at this board on {name}. An admin of the board there can let it change things."
                ),
                "board_only_reads",
            ),
        }
    }
}

/// A board, as the one question for all of them has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pulse {
    pub name: String,
    pub workspace: String,
    pub is_closed: bool,
    /// Another one when something on the board was changed.
    pub as_it_is: String,
}

/// Where each open card stood when it was looked at last, by its id.
pub type Rows = BTreeMap<String, Row>;

/// What is looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Whole,
    /// The cards that are others than they were.
    Changed(Rows),
    /// These, which somebody said changed, with what is known of the others.
    Cards(BTreeSet<String>, Rows),
}

/// What a look saw.
pub struct Look {
    pub source: Arc<Source>,
    pub rows: Rows,
    pub is_whole: bool,
    /// The board's name and its lists, as [`way::lists_in`] has them of a pulse.
    pub lists: String,
    /// The board as the tool answered it, for what the tool itself still asks of it: at Trello with its lists and labels.
    pub board: String,
    /// Up to when the tool had everything that it was asked for, where that is before the look began: the next one asks from there on. A tool
    /// that reads nothing but the cards that it was asked for has to say here from when on it was asked, or what changed of the others since
    /// then is never seen.
    pub until: Option<Moment>,
}

impl Look {
    fn its(&mut self) -> &mut SourceBoard {
        &mut Arc::make_mut(&mut self.source).boards[0]
    }
}

impl Look {
    /// Labels, and words of the tool's own, that its board has besides those of the cards that were read.
    pub fn has_labels(&mut self, (labels, tags): (Vec<Label>, Vec<SourceTag>)) {
        let its = self.its();
        (its.labels, its.tags) = (labels, tags);
    }
}

/// What the cards that were asked for one by one said.
#[derive(Default)]
pub(super) struct Read {
    pub cards: Vec<String>,
    /// Those that Trello has no more, or not for this account.
    pub gone: Vec<String>,
}

impl State {
    /// Takes in which boards there are.
    pub(super) fn take(&mut self, boards: Vec<way::Seen>) {
        self.pulses = boards
            .iter()
            .map(|board| {
                let pulse = Pulse {
                    name: board.name.clone(),
                    workspace: board.workspace.clone(),
                    is_closed: board.is_closed,
                    as_it_is: board.as_it_is.clone(),
                };
                (board.id.clone(), pulse)
            })
            .collect();
        self.boards = boards.into_iter().filter(|board| !board.is_closed).collect();
        self.seen = Some(Instant::now());
        // One that the account was taken off is nobody's when it comes back. One that is closed is on the list still.
        let there = &self.pulses;
        self.shown.retain(|id, _| there.contains_key(id));
        self.known.retain(|id, _| there.contains_key(id));
        self.tried.retain(|id, _| there.contains_key(id));
    }
}

impl Trello {
    /// The boards that the account is on, as they are now or were a few seconds ago.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn pulses(&self) -> Result<BTreeMap<String, Pulse>, Trouble> {
        let _asking = self.asking.lock().await;
        {
            let state = self.state();
            let is_new = |seen: Instant| Instant::now() < seen + ASKED_EVERY;
            if state.trouble.is_none() && state.seen.is_some_and(is_new) {
                return Ok(state.pulses.clone());
            }
        }
        let asked = self.ask_for_boards().await;
        if let Err(trouble) = asked {
            self.state().trouble = Some(trouble);
            self.say(trouble);
            return Err(trouble);
        }
        let mut state = self.state();
        state.trouble = None;
        Ok(state.pulses.clone())
    }

    /// Asks for the boards of the account, and takes in what there is.
    pub(super) async fn ask_for_boards(&self) -> Result<(), Trouble> {
        let account = self.own().await?.id;
        let boards = self
            .calls
            .read(&asks::boards(), move |text| way::boards(text, &account))
            .await?;
        self.state().take(boards);
        Ok(())
    }

    /// What keeps the server from changing anything on a board there, as Trello says now.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn bars(&self, board: &str) -> Result<Option<Bar>, Trouble> {
        if !self.calls.allowance().await?.writes {
            return Ok(Some(Bar::Key));
        }
        let account = self.own().await?.id;
        let only_looks = move |text: &str| way::only_looks(text, &account);
        let only_looks = self.calls.read(&asks::members(board), only_looks).await?;
        Ok(only_looks.then_some(Bar::Board))
    }

    /// Waits until something may go there, by the pace that Trello allows.
    pub async fn turn(&self) {
        self.calls.turn().await;
    }

    /// Changes something on a board, once, for whoever has waited for its turn.
    ///
    /// # Errors
    /// `NotTaken` or `Gone` where it is this one thing, else why nothing goes now. What was not answered for can have been done.
    pub async fn writes(&self, write: &Write) -> Result<(), Trouble> {
        self.calls.writes(write).await
    }

    /// Makes a card, once, for whoever has waited for its turn. None where Trello took it and did not say which it is.
    ///
    /// # Errors
    /// As [`Self::writes`]'s: what was not answered for can have been made.
    pub async fn makes(&self, write: &Write) -> Result<Option<Made>, Trouble> {
        let answer = self.calls.makes(write).await?;
        Ok(apart(|| writes::made(&answer)).flatten())
    }

    /// What time it is there, by its own answers.
    pub fn time_there(&self) -> Option<Moment> {
        self.calls.time_there()
    }

    /// When it last answered what it was asked.
    pub fn answered(&self) -> Option<Instant> {
        self.calls.answered()
    }

    /// The id of the server's account there.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn own_id(&self) -> Result<String, Trouble> {
        Ok(self.own().await?.id)
    }

    /// The cards that the account made since a moment, on whatever board they are. It tells of none on a board that the account may not
    /// read.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn own_cards(&self, since: Moment) -> Result<Vec<Told>, Trouble> {
        let mut room = MOST_BYTES;
        let mut pages = Pages::new(&self.calls, &mut room);
        let asks = |_, last: Option<&str>| asks::own_cards(since, last);
        let (pages, is_all) = pages.read(usize::MAX, asks, |_| ()).await?;
        if !is_all {
            return Err(Trouble::TooLarge);
        }
        let read = || pages.iter().map(|page| trello::own_cards(page)).collect();
        let read: Option<Vec<Vec<_>>> = apart(read).flatten();
        Ok(read.ok_or(Trouble::Unread)?.into_iter().flatten().collect())
    }

    /// What can hide a card that was made on a board since a moment, by the board's own history. That is looked through from `looked` on.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn left(
        &self,
        board: &str,
        (looked, since): (Moment, Moment),
    ) -> Result<trello::Left, Trouble> {
        let account = self.own_id().await?;
        let mut room = MOST_BYTES;
        let mut pages = Pages::new(&self.calls, &mut room);
        let asks = |_, last: Option<&str>| asks::left(board, looked, last);
        let (pages, is_all) = pages.read(usize::MAX, asks, |_| ()).await?;
        if !is_all {
            return Err(Trouble::TooLarge);
        }
        apart(|| trello::left(&pages, &account, since))
            .flatten()
            .ok_or(Trouble::Unread)
    }

    /// What hangs on one card now, and the account's own id, by which its own are known.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn attachments(&self, card: &str) -> Result<(Hung, String), Trouble> {
        let account = self.own().await?.id;
        let asks = asks::attachments(card).ok_or(Trouble::Unread)?;
        let its = account.clone();
        let read = move |text: &str| brigade_connect::trello::attachments(text, &its);
        Ok((self.calls.read(&asks, read).await?, account))
    }

    /// Puts a file on a card, once, for whoever has waited for its turn. It does not become the card's picture.
    ///
    /// # Errors
    /// `TooLarge` where Trello takes none so large there, and else as [`Self::writes`].
    pub async fn gives(
        &self,
        card: &str,
        (name, kind): (&str, &str),
        file: Going,
    ) -> Result<Attached, Trouble> {
        let account = self.own().await?.id;
        let asks = asks::gives(card).ok_or(Trouble::Unread)?;
        let boundary = boundary().ok_or(Trouble::Down)?;
        let (before, after) = form(&boundary, name, kind);
        let body = Between {
            before: before.into(),
            file,
            after: after.into(),
        };
        let answer = self.calls.gives(&asks, &boundary, body).await?;
        apart(|| brigade_connect::trello::given(&answer, &account))
            .flatten()
            .ok_or(Trouble::Unread)
    }

    /// The smaller versions of a picture on a card.
    pub async fn smaller(&self, card: &str, attachment: &str) -> Result<Vec<Smaller>, Trouble> {
        self.calls.smaller(card, attachment).await
    }

    /// Fetches the bytes that [`asks::file`] asks for, and hands them on as they come: at most `most` of them.
    ///
    /// # Errors
    /// Why Trello did not give them, and within, why no more was wanted.
    pub async fn fetch<T: Takes>(
        &self,
        asks: &str,
        most: u64,
        to: &mut T,
    ) -> Result<Result<(), T::Refused>, Trouble> {
        self.calls.fetch(asks, most, to).await
    }

    /// Whether the account is on a board, by the board's own word.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn is_on(&self, board: &str) -> Result<bool, Trouble> {
        let account = self.own().await?.id;
        match self
            .calls
            .read(&asks::members(board), move |text| way::is_on(text, &account))
            .await
        {
            Err(Trouble::Gone) => Ok(false),
            is_on => is_on,
        }
    }

    /// Whether a team may go on with a board that it followed while the account stood on it since `added`, and since when it does now.
    /// Taken off and added again, the board is to be shown to be the team's as if it were new: it can have been added for another.
    ///
    /// # Errors
    /// `unavailable` when Trello did not say, and `conflict` when there is something to be done there first.
    pub async fn taken_back(
        &self,
        of: Asking<'_>,
        board: &str,
        (workspace, added): (&str, &str),
    ) -> Result<String, Error> {
        let trouble = |trouble: Trouble| Error::unavailable(&trouble.message(TRELLO));
        let is_new = |seen: Instant| Instant::now() < seen + ASKED_EVERY;
        if self.state().seen.is_some_and(is_new)
            && let Ok(added) = self.is_theirs_again(of, board, (workspace, added)).await
        {
            return Ok(added);
        }
        // Whoever presses may have done just now what was to be done, so it is asked again before they are refused.
        self.boards_anew(of.is_alone).await.map_err(trouble)?;
        self.is_theirs_again(of, board, (workspace, added)).await
    }

    /// Asks which boards there are, now or as soon as the last time is long enough ago: however often somebody presses, Trello is
    /// asked as often as it allows. All who wait are told by one question. The minute's own question has the boards, and not whose
    /// they are, so of that one the rest is asked.
    async fn boards_anew(&self, is_alone: bool) -> Result<(), Trouble> {
        let begun = Instant::now();
        loop {
            let last = |state: &State| state.asked.max(state.seen);
            let due = last(&self.state()).map(|at| at + ASKED_EVERY);
            if let Some(wait) = due.and_then(|due| due.checked_duration_since(Instant::now())) {
                tokio::time::sleep(wait).await;
            }
            let _asking = self.asking.lock().await;
            let has_boards = {
                let state = self.state();
                let is_since = |at: Option<Instant>| at.is_some_and(|at| at >= begun);
                if is_since(state.asked) {
                    return state.trouble.map_or(Ok(()), Err);
                }
                let has_boards = is_since(state.seen);
                if !has_boards && last(&state).is_some_and(|at| Instant::now() < at + ASKED_EVERY) {
                    continue;
                }
                has_boards
            };
            let asked = if has_boards {
                let account = self.own().await?.id;
                self.learn_whose(&account, is_alone).await
            } else {
                self.boards(is_alone).await
            };
            let mut state = self.state();
            state.asked = Some(Instant::now());
            state.trouble = asked.err();
            return asked;
        }
    }

    /// [`Self::taken_back`], by the boards as they were seen last.
    async fn is_theirs_again(
        &self,
        of: Asking<'_>,
        board: &str,
        (workspace, added): (&str, &str),
    ) -> Result<String, Error> {
        let trouble = |trouble: Trouble| Error::unavailable(&trouble.message(TRELLO));
        let pulse = self.state().pulses.get(board).cloned();
        let Some(pulse) = pulse else {
            return Err(Error::conflict(
                "Brigade is not on that board on Trello. Add it there first.",
                "not_there",
            ));
        };
        if pulse.workspace != workspace {
            return Err(Error::conflict(
                "That board is in another workspace on Trello. Move it back there first.",
                "elsewhere",
            ));
        }
        let not_shown = || {
            Error::conflict(
                "Brigade was added to that board again, and this server cannot tell for which team.",
                "not_shown",
            )
        };
        let is_theirs =
            |state: &State, known: &Added| since(known) == added || state.board(board, of).is_some();
        // What was asked after the boards were is no other now for whoever presses again.
        {
            let state = self.state();
            let known = state.known.get(board).filter(|known| Some(known.at) > state.seen);
            if known.is_some_and(|known| !is_theirs(&state, &known.added)) {
                return Err(not_shown());
            }
        }
        let account = self.own().await.map_err(trouble)?.id;
        let now = self.added(board, &account).await.map_err(trouble)?;
        let mut state = self.state();
        // Whoever showed it while the account stood otherwise on it has to show it anew.
        state.learn(board, now.clone(), Instant::now());
        if is_theirs(&state, &now) {
            Ok(since(&now))
        } else {
            Err(not_shown())
        }
    }

    /// Looks at a board that is here. `since` is when it was looked at last, `words` are the lists that had a word of ours, and
    /// `added` is when the account was added to it. None, with nothing of the board read, when it was taken off and added again.
    ///
    /// # Errors
    /// What became of the question that was not answered, `Gone` when the account is not on the board: then nothing is known of any
    /// card.
    pub async fn look_again(
        &self,
        board: &str,
        (since, words, added): (Moment, &BTreeSet<String>, &str),
        what: What,
    ) -> Result<Option<Look>, Trouble> {
        let account = self.own().await?.id;
        if !self.is_on_since(board, &account, added).await? {
            return Ok(None);
        }
        let look = self.looked(board, (since, words), what, &account).await?;
        Ok(Some(look))
    }

    async fn looked(
        &self,
        board: &str,
        (since, words): (Moment, &BTreeSet<String>),
        what: What,
        account: &str,
    ) -> Result<Look, Trouble> {
        let mut room = MOST_BYTES;
        let (had, named) = match what {
            What::Whole => return self.whole_again(board, (since, words), account).await,
            What::Changed(had) => (had, None),
            What::Cards(cards, had) => (had, Some(cards)),
        };
        // What stands where is asked before the cards: one that is changed between is another the next time.
        let mut rows = match named {
            Some(_) => had.clone(),
            None => self.rows(board, &mut room).await?,
        };
        let mut cards = named.unwrap_or_default();
        cards.extend(
            rows.iter()
                .filter(|(id, row)| had.get(*id) != Some(row))
                .map(|(id, _)| id.clone()),
        );
        if cards.len() > ONE_BY_ONE {
            return self.whole_again(board, (since, words), account).await;
        }
        let of_board = self
            .calls
            .text(&asks::board(board))
            .await?
            .ok_or(Trouble::TooLarge)?;
        let read = self.cards(&cards, &mut room).await?;
        let deeds = self.deeds(board, since, &mut room).await?;
        self.is_there_for(&read, board).await?;
        let mut source = parsed(&of_board, (&read.cards, &[]), &deeds, account).await?;
        let its = &mut source.boards[0];
        for card in &read.gone {
            rows.remove(card);
            if !its.gone.iter().any(|gone| gone.card == *card) {
                its.gone.push(Gone {
                    card: card.clone(),
                    ..Gone::default()
                });
            }
        }
        for gone in &its.gone {
            if cards.contains(&gone.card) {
                rows.remove(&gone.card);
            }
        }
        take_rows(its, &mut rows);
        Ok(Look {
            source: Arc::new(source),
            rows,
            is_whole: false,
            lists: lists_of(&of_board).await?,
            board: of_board,
            until: None,
        })
    }

    /// Asks for cards that a look had no word of, and takes in where they went. One that is open on the board is left for the next
    /// look: it came meanwhile.
    ///
    /// # Errors
    /// What became of the question that was not answered.
    pub async fn look_for_cards(
        &self,
        board: &str,
        look: &mut Look,
        cards: &[String],
    ) -> Result<(), Trouble> {
        let account = self.own().await?.id;
        let mut room = MOST_BYTES;
        let cards: BTreeSet<String> = cards.iter().take(ONE_BY_ONE).cloned().collect();
        let read = self.cards(&cards, &mut room).await?;
        self.is_there_for(&read, board).await?;
        let asked = cards;
        let more = parsed(&look.board, (&read.cards, &[]), &[], &account).await?;
        let mut more = more.boards.into_iter().next().unwrap_or_default();
        // A list that the board does not name was made after it was asked, so its card is one for the next look too.
        let closed = more.lists.iter().filter(|list| list.is_archived);
        let closed: BTreeSet<&str> = closed.map(|list| list.id.as_str()).collect();
        let ended = more.cards.drain(..);
        let ended = ended.filter(|card| !card.stands.is_open() || closed.contains(card.list.as_str()));
        let ended: Vec<_> = ended.collect();
        let its = look.its();
        // What was written on one right before it ended is on it alone where nothing of the board but its open cards was read.
        let had: BTreeSet<String> = its.notes.iter().map(|note| note.id.clone()).collect();
        let is_theirs = |card: &str| ended.iter().any(|one| one.id == card);
        its.notes.extend(
            { more.notes.into_iter() }.filter(|note| is_theirs(&note.card) && !had.contains(&note.id)),
        );
        // Each is known whole now, or as one that is there no more; of one that is open again the next look says how it is.
        let is_ended = |id: &str| ended.iter().any(|one| one.id == id);
        its.cards
            .retain(|card| !(asked.contains(&card.id) && (card.is_in_part || is_ended(&card.id))));
        its.cards.extend(ended);
        its.gone.append(&mut more.gone);
        let gone = |card| Gone {
            card,
            ..Gone::default()
        };
        its.gone.extend(read.gone.into_iter().map(gone));
        Ok(())
    }

    async fn whole_again(
        &self,
        board: &str,
        (since, words): (Moment, &BTreeSet<String>),
        account: &str,
    ) -> Result<Look, Trouble> {
        let _place = self.reading.acquire().await.map_err(|_| Trouble::Down)?;
        let mut room = MOST_BYTES;
        let mut rows = self.rows(board, &mut room).await?;
        let counted = AtomicUsize::new(0);
        let whole = tokio::time::timeout(reading::MOST_TIME, reading::whole(&self.calls, board, &counted));
        let whole = whole.await.map_err(|_| Trouble::Late)??;
        let deeds = self.deeds(board, since, &mut room).await?;
        let of_board = whole.board().to_owned();
        let source = sourced(whole.and(deeds), account.to_owned(), words.clone()).await?;
        source.boards.iter().for_each(|board| keep_open(board, &mut rows));
        Ok(Look {
            source: Arc::new(source),
            rows,
            is_whole: true,
            lists: lists_of(&of_board).await?,
            board: of_board,
            until: None,
        })
    }

    /// Before a card counts as gone, whether the account is on its board still: when it was taken off meanwhile, every card of a
    /// board that not everybody can read seems to be.
    pub(super) async fn is_there_for(&self, read: &Read, board: &str) -> Result<(), Trouble> {
        match read.gone.is_empty() || self.is_on(board).await? {
            true => Ok(()),
            false => Err(Trouble::Gone),
        }
    }

    async fn rows(&self, board: &str, room: &mut usize) -> Result<Rows, Trouble> {
        let mut pages = Pages::new(&self.calls, room);
        let read = pages.read(usize::MAX, |_, last| asks::rows(board, last), |_| ());
        let (pages, is_all) = read.await?;
        if !is_all {
            return Err(Trouble::TooLarge);
        }
        let rows = apart(|| {
            pages
                .iter()
                .map(|page| trello::rows(page))
                .collect::<Option<Vec<_>>>()
        });
        let rows = rows.flatten().ok_or(Trouble::Unread)?;
        Ok(rows
            .into_iter()
            .flatten()
            .map(|row| (row.id.clone(), row))
            .collect())
    }

    pub(super) async fn cards(&self, cards: &BTreeSet<String>, room: &mut usize) -> Result<Read, Trouble> {
        let mut read = Read::default();
        for card in cards.iter().filter(|card| asks::is_id(card)) {
            match self.calls.text(&asks::card(card)).await {
                Ok(Some(text)) => {
                    *room = room.checked_sub(text.len()).ok_or(Trouble::TooLarge)?;
                    read.cards.push(text);
                }
                // It stays as it was.
                Ok(None) => {}
                Err(Trouble::Gone) => read.gone.push(card.clone()),
                Err(trouble) => return Err(trouble),
            }
        }
        Ok(read)
    }

    /// Who did what since, in pages, the newest first.
    async fn deeds(&self, board: &str, since: Moment, room: &mut usize) -> Result<Vec<String>, Trouble> {
        let mut pages = Pages::new(&self.calls, room);
        let asks = |_, last: Option<&str>| asks::deeds(board, since, last);
        Ok(pages.read(MOST_DEEDS, asks, |_| ()).await?.0)
    }
}

/// Leaves the rows of open lists alone, as Trello itself tells them: a card whose list was archived is another one once that is open
/// again.
fn keep_open(board: &SourceBoard, rows: &mut Rows) {
    let open = board.lists.iter().filter(|list| !list.is_archived);
    let open: BTreeSet<&str> = open.map(|list| list.id.as_str()).collect();
    rows.retain(|_, row| open.contains(row.list.as_str()));
}

/// Has the open cards that were not read stand beside those that were, and the rows say where those stand.
fn take_rows(board: &mut SourceBoard, rows: &mut Rows) {
    keep_open(board, rows);
    let open = board.lists.iter().filter(|list| !list.is_archived);
    let open: BTreeSet<&str> = open.map(|list| list.id.as_str()).collect();
    for card in &board.cards {
        if !card.stands.is_open() || !open.contains(card.list.as_str()) {
            rows.remove(&card.id);
            continue;
        }
        let row = Row {
            id: card.id.clone(),
            list: card.list.clone(),
            order: card.order,
            rank: card.rank.clone(),
            active: card.active.clone(),
            stands_since: card.stands_since,
        };
        rows.insert(card.id.clone(), row);
    }
    let read: BTreeSet<&str> = board.cards.iter().map(|card| card.id.as_str()).collect();
    let others = rows.values().filter(|row| !read.contains(row.id.as_str()));
    let others: Vec<Row> = others.cloned().collect();
    board.others = others;
}

async fn lists_of(board: &str) -> Result<String, Trouble> {
    let board = board.to_owned();
    let read = tokio::task::spawn_blocking(move || apart(|| way::its_lists(&board)));
    read.await.ok().flatten().flatten().ok_or(Trouble::Unread)
}

/// `archived` are the pages that have every card of the board in part.
pub(super) async fn parsed(
    board: &str,
    (cards, archived): (&[String], &[String]),
    deeds: &[String],
    account: &str,
) -> Result<Source, Trouble> {
    let (board, cards) = (board.to_owned(), format!("[{}]", cards.join(",")));
    let archived = archived.to_vec();
    let (deeds, account) = (deeds.to_vec(), account.to_owned());
    let read = tokio::task::spawn_blocking(move || {
        apart(|| {
            let deeds: Vec<&str> = deeds.iter().map(String::as_str).collect();
            let archived: Vec<&str> = archived.iter().map(String::as_str).collect();
            let answered = Answered {
                board: &board,
                cards: &[&cards],
                all_cards: &archived,
                actions: &deeds,
            };
            trello::read(&[answered], &account).ok()
        })
    });
    read.await.ok().flatten().flatten().ok_or(Trouble::Unread)
}

/// What stands between the parts of a form: nothing that a file has in it, whoever made that.
fn boundary() -> Option<String> {
    let mut bytes = [0; 16];
    SystemRandom::new().fill(&mut bytes).ok()?;
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Some(format!("brigade-{digits}"))
}

/// The form with which a file is put on a card: what stands before its bytes, and what behind them.
fn form(boundary: &str, name: &str, kind: &str) -> (String, String) {
    let part = |of: &str, says: &str| {
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{of}\"\r\n\r\n{says}\r\n")
    };
    let kind = if kind.is_empty() {
        "application/octet-stream"
    } else {
        kind
    };
    // The name goes as a text of its own. In the file's own part, from which a download there has its name, it could end what it stands
    // in, so there it is without what does.
    let plain = |c: char| {
        if c.is_control() || ['"', '\\', '/'].contains(&c) {
            '_'
        } else {
            c
        }
    };
    let of_file: String = name.chars().map(plain).collect();
    let before = [
        part("name", name),
        part("setCover", "false"),
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{of_file}\"\r\nContent-Type: {kind}\r\n\r\n"
        ),
    ];
    (before.concat(), format!("\r\n--{boundary}--\r\n"))
}

async fn sourced(whole: Whole, account: String, words: BTreeSet<String>) -> Result<Source, Trouble> {
    let read = tokio::task::spawn_blocking(move || apart(|| whole.source(&account, &words)));
    read.await.ok().flatten().flatten().ok_or(Trouble::Unread)
}

#[cfg(test)]
mod tests {
    use super::form;

    /// The name goes whole in a part of its own, and in the file's part without what would end that line or be a path.
    #[test]
    fn a_name_ends_nothing_of_the_form() {
        let (before, after) = form("b", "a \"quay\"; name=\"x\"/käse.png", "");
        let lines: Vec<&str> = before.split("\r\n").collect();
        assert_eq!(
            lines,
            [
                "--b",
                "Content-Disposition: form-data; name=\"name\"",
                "",
                "a \"quay\"; name=\"x\"/käse.png",
                "--b",
                "Content-Disposition: form-data; name=\"setCover\"",
                "",
                "false",
                "--b",
                "Content-Disposition: form-data; name=\"file\"; filename=\"a _quay_; name=_x__käse.png\"",
                "Content-Type: application/octet-stream",
                "",
                "",
            ]
        );
        assert_eq!(after, "\r\n--b--\r\n");
    }
}
