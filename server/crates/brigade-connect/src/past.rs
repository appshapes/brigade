//! The cards that were archived there before their board came here, which stay there until an owner of the team has them brought too.
//!
//! Each comes as it would have come while it was open, and ends in the same moment as when somebody archived it there: it is on no list
//! of open work, and is found by search. None of it is news.

use brigade_board::Board;
use brigade_board::change::{Fields, MAX_ITEMS};
use brigade_board::elsewhere::Elsewhere;
use brigade_board::item::Item;
use brigade_board::stands::{DONE, DROPPED};
use brigade_board::time::Instant;
use brigade_board::write::{File, Refused};

use crate::arrive::{
    Answers, Here, ListGoes, Settled, arrive_with, id_of, is_open, item_in, known_cards, name_of, open_lists,
    tags_of,
};
use crate::copies::Found;
use crate::follow::{board_then, goes_on};
use crate::lists::Plan;
use crate::source::{Is, Source, SourceBoard, SourceCard, Stands, Tool};

/// The most archived cards of one board that come.
pub const MOST_ARCHIVED: usize = 5_000;

/// How many places of the team's board they leave free: a board that is full of what has ended takes no new work any more, and none of
/// it can be taken back.
pub const LEFT_FREE: usize = 5_000;

/// A board there, by the tool and by its id, with since when it is followed.
#[derive(Clone, Copy, Debug)]
pub struct Of<'a> {
    pub tool: Tool,
    pub board: &'a str,
    pub since: Instant,
}

/// Whether a work item came as one that was archived already: it had ended there before its board came. One that was here before, and was
/// tied to its card, did not come.
fn was_archived(item: &Item, of: Of<'_>) -> bool {
    let from = item.elsewhere.as_ref().filter(|_| item.created_theirs.is_some());
    from.is_some_and(|from| {
        from.tool == of.tool.key && from.board_id == of.board && from.stands == of.tool.ended
    }) && !item.said.state.is_empty()
        && !goes_on(&item.said.state)
        && item.said.state_at.is_some_and(|at| at < of.since)
}

/// How many work items came so.
#[must_use]
pub fn archived_here(board: &Board, of: Of<'_>) -> usize {
    board.items().filter(|item| was_archived(item, of)).count()
}

/// How many more can come, where so many of the board did.
#[must_use]
pub fn room_for_archived(board: &Board, here: usize) -> usize {
    let free = (MAX_ITEMS - LEFT_FREE).saturating_sub(board.items().count());
    MOST_ARCHIVED.saturating_sub(here).min(free)
}

/// The cards of a board there that are archived, or in a list that is.
fn archived(source: &SourceBoard) -> impl Iterator<Item = &SourceCard> {
    let open = open_lists(source);
    let cards = source.cards.iter();
    cards.filter(move |card| card.is == Is::Work && !is_open(card, &open))
}

/// All of them by their ids, whether they are here or not.
#[must_use]
pub fn all_archived(source: &SourceBoard) -> Vec<String> {
    archived(source).map(|card| card.id.clone()).collect()
}

/// How many of these cards are not here.
#[must_use]
pub fn missing(cards: &[String], tool: Tool, board: &Board) -> usize {
    let known = known_cards(tool, board);
    { cards.iter() }
        .filter(|card| !known.contains_key(card.as_str()))
        .count()
}

/// The archived cards of a board there that are not here, by their ids: those that changed last first. One that has a copy here is tied to it
/// by its owner's press alone ([`crate::copies`]), and is none of them.
#[must_use]
pub fn archived_there(source: &SourceBoard, tool: Tool, board: &Board) -> Vec<String> {
    let (known, copied) = (known_cards(tool, board), Found::on(board, &source.key));
    let mut cards: Vec<&SourceCard> = archived(source)
        .filter(|card| !known.contains_key(card.id.as_str()) && !copied.has(&card.key))
        .collect();
    cards.sort_by_cached_key(|card| std::cmp::Reverse((Instant::parse(&card.active), card.id.clone())));
    cards.into_iter().map(|card| card.id.clone()).collect()
}

/// What brings the archived cards of a board there, which `source` has alone and whole. One that is open by now, or here, is none of
/// them. `goes` is where the lists there go.
///
/// Each is written with its first change last. A work item is none until that one is here, so whatever comes between two of them, the
/// server's end or somebody else's change, a card is here with its end and all that is on it, or not at all. Its work item is named after
/// what is written, so the next time goes on with what is there where all of it is the same, and has nothing to do with it where somebody
/// changed the card there since.
///
/// # Errors
/// When the board refuses one, which leaves none of them written.
pub fn past(
    source: &Source,
    here: &Here<'_>,
    goes: &std::collections::BTreeMap<String, String>,
    since: Instant,
) -> Result<Vec<File>, Refused> {
    let [board] = &source.boards[..] else {
        return Ok(Vec::new());
    };
    let comes = archived_there(board, source.tool, here.board);
    let open = open_lists(board);
    let mut opened = board.clone();
    opened
        .cards
        .retain(|card| !card.is_in_part && comes.contains(&card.id));
    opened.notes.retain(|note| comes.contains(&note.card));
    let when: Vec<(String, Instant)> = { opened.cards.iter() }
        .map(|card| {
            let notes = opened.notes.iter().filter(|note| note.card == card.id);
            let last = notes.map(|note| note.at).max().unwrap_or(card.made_at);
            let ended = Instant::parse(&card.active).unwrap_or(last).max(last);
            // It ended before the board came, whatever was written on it there since.
            let before = Instant {
                seconds: since.seconds - 1,
                nanos: 0,
            };
            (card.id.clone(), ended.min(before))
        })
        .collect();
    opened
        .cards
        .iter_mut()
        .for_each(|card| card.stands = Stands::Open);
    opened.lists.iter_mut().for_each(|list| list.is_archived = false);
    let lists = &here.board.lists.current;
    let finished = here.board.finished_list().map(|list| list.key.as_str());
    let to = |list: &str| {
        let to = goes.get(list).map(String::as_str);
        // A list that was archived has none here, and gets none: what was in it goes where the work here ends.
        to.filter(|key| lists.iter().any(|list| list.key == *key))
            .or(finished)
            .map(str::to_owned)
    };
    let plan = Plan {
        goes: { opened.lists.iter() }
            .map(|list| ListGoes {
                board: board.id.clone(),
                id: list.id.clone(),
                name: name_of(&list.name, brigade_board::change::MAX_LIST_NAME, "List"),
                cards: 0,
                means: list.means,
                to: to(&list.id),
                new: false,
                by: None,
                named: false,
            })
            .collect(),
        lists: lists.clone(),
        ..Plan::default()
    };
    let settled = Settled {
        plan,
        tags: tags_of(&[board, &opened]),
        since: None,
        is_past: true,
    };
    let opened = Source {
        tool: source.tool,
        boards: vec![opened],
    };
    let mut arrival = arrive_with(&opened, here, &Answers::default(), true, Some(settled));
    let mut cards = std::mem::take(&mut arrival.cards);
    let mut drafts = Vec::new();
    for card in &mut cards {
        card.fields.place = None;
        drafts.push(arrival.comes_as(&format!("draft of {}", card.elsewhere.id), here.board, card)?);
    }
    let then = board_then(here.board, &drafts.concat());
    let known = known_cards(source.tool, &then);
    let mut files = Vec::new();
    for (card, drafted) in cards.iter().zip(drafts) {
        let id = card.elsewhere.id.as_str();
        let (Some(draft), Some((_, at))) = (known.get(id), when.iter().find(|(card, _)| card == id)) else {
            continue;
        };
        // Whether it ended as done or only ended is told as of one that is archived while the board is here: many mark a card as
        // complete and archive it in one step, from whatever list it is in (work item 778).
        let there = board.cards.iter().find(|card| card.id == id);
        let list = there.and_then(|card| goes.get(&card.list));
        let state = match there.map(|card| card.stands_in(&open)) {
            Some(Stands::Done) => Some(DONE),
            Some(Stands::Dropped) => Some(DROPPED),
            _ => (finished == Some(draft.list.as_str()) && list.map(String::as_str) == finished)
                .then_some(DONE),
        };
        let set = Fields {
            state: state.map(str::to_owned),
            closed: state.is_none().then_some(true),
            elsewhere: Some(Elsewhere {
                stands: source.tool.ended.to_owned(),
                ..card.elsewhere.clone()
            }),
            ..Fields::default()
        };
        let ends = |item: &Item| {
            arrival.write(("", ""), *at, ("past", id), |who| {
                who.change_there(item, 0, set.clone(), arrival.theirs("", "", *at))
            })
        };
        let end = ends(draft)?;
        let written: String = { drafted.iter().skip(1).chain([&end]) }
            .map(|file| String::from_utf8_lossy(&file.bytes))
            .collect();
        let name = format!("{id} {}", id_of(here.connection, "written", &written));
        let mut its = arrival.comes_as(&name, here.board, card)?.into_iter();
        let first = its.next();
        // The same with its own id: nothing is asked of what is here of it already.
        let mut item = (*draft).clone();
        item.id = first.as_ref().map(item_in).unwrap_or_default().to_owned();
        files.extend(its.chain([ends(&item)?]).chain(first));
    }
    Ok(files)
}
