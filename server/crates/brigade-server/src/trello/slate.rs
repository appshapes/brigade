//! A made-up tool for the tests, beside Trello: it is nobody's. It stands on the same boards as the stand-in for Trello and answers
//! otherwise, as Jira does: it says itself whose comments and files stay, orders its cards by a text, opens only some ways to a card, takes a change apart
//! into requests that wait for one another, never calls, and finds a card whose answer was lost by a mark.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::back::{Field, Goes};
use brigade_connect::made::{Made, NewCard, Told};
use brigade_connect::source::{
    Attached, Label, NotHere, Piece, Smaller, Source, SourceBoard, StaysThere, Tool, Was, Ways, Writers,
};
use brigade_connect::tells::{Ask, Requests, Write};
use brigade_connect::trello::requests::Asks;
use brigade_connect::trello::{Hung, Left, TRELLO, writes};
use brigade_core::connections::{Cut, Named};
use brigade_core::people::instant;
use serde_json::{Map, Value};
use tokio::time::Instant;

use super::looks::{Bar, Look, Pulse, Rows, What};
use super::{Trello, Trouble};
use crate::app::filed::Going;
use crate::engine::AtWork;
use crate::note::now;
use crate::outbound::Takes;
use crate::tool::{NotDone, There};

pub const SLATE: Tool = Tool {
    key: "slate",
    name: "slate",
    takes: TRELLO.takes,
    writers: Writers::AsTold,
    was: Was::PartOfIt,
    ended: TRELLO.ended,
    gone_files: TRELLO.gone_files,
};

/// How many seconds before a look its own search was complete.
const BEHIND: i64 = 5 * 60;

/// What a test has it say, and what it was asked.
#[derive(Default)]
pub struct Says {
    /// The comments and the files that stay there, by their ids.
    pub stays: BTreeMap<String, NotHere>,
    /// Where a card can go, by its id. One that has nothing here can go anywhere.
    pub ways: BTreeMap<String, Ways>,
    /// The ways by which cards were sent.
    pub sent: Vec<(String, String)>,
    /// From when on each look asked what was done there.
    pub since: Vec<Moment>,
    /// The marks that cards were asked for with, and those that were looked for.
    pub marks: Vec<String>,
    pub looked_for: Vec<String>,
}

pub struct Slate {
    pub trello: Arc<Trello>,
    says: Mutex<Says>,
}

/// A card's order there is a text that sorts as Trello's number does.
fn ranked((order, rank): (&mut u64, &mut String)) {
    *rank = format!("{:020}", std::mem::take(order));
}

fn numbered((order, rank): (&mut u64, &mut String)) {
    *order = std::mem::take(rank).parse().unwrap_or_default();
}

fn each(board: &mut SourceBoard, does: fn((&mut u64, &mut String))) {
    board
        .cards
        .iter_mut()
        .for_each(|card| does((&mut card.order, &mut card.rank)));
    board
        .others
        .iter_mut()
        .for_each(|row| does((&mut row.order, &mut row.rank)));
}

fn each_row(mut rows: Rows, does: fn((&mut u64, &mut String))) -> Rows {
    rows.values_mut()
        .for_each(|row| does((&mut row.order, &mut row.rank)));
    rows
}

/// The board as Trello would have it.
fn at_trello(board: &SourceBoard) -> SourceBoard {
    let mut board = board.clone();
    each(&mut board, numbered);
    board
}

impl Slate {
    pub fn new(trello: Arc<Trello>) -> Self {
        Self {
            trello,
            says: Mutex::default(),
        }
    }

    pub fn says(&self) -> MutexGuard<'_, Says> {
        self.says.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What Trello would say, as this tool says it.
    pub fn told(&self, mut source: Source) -> Source {
        source.tool = SLATE;
        source.boards.iter_mut().for_each(|board| self.tells(board));
        source
    }

    fn tells(&self, board: &mut SourceBoard) {
        let says = self.says();
        each(board, ranked);
        // Nobody has a name there that they sign in with.
        let of_cards = board.cards.iter_mut().filter_map(|card| card.made_by.as_mut());
        let people = board.people.iter_mut().chain(of_cards);
        let people = people.chain(board.notes.iter_mut().map(|note| &mut note.by));
        let people = people.chain(board.deeds.iter_mut().map(|deed| &mut deed.by));
        people.for_each(|person| person.username.clear());
        let mut stays = Vec::new();
        let mut stay = |card: &str, id: &str, is: Piece| {
            let why = says.stays.get(id).copied();
            stays.extend(why.map(|why| StaysThere {
                id: id.to_owned(),
                card: card.to_owned(),
                is,
                why,
            }));
            why.is_none()
        };
        board.notes.retain(|note| stay(&note.card, &note.id, Piece::Note));
        for card in &mut board.cards {
            card.ways = says.ways.get(&card.id).cloned().unwrap_or_default();
            let id = card.id.clone();
            card.attached.retain(|one| stay(&id, &one.id, Piece::File));
        }
        for one in stays {
            if !board.stays.contains(&one) {
                board.stays.push(one);
            }
        }
    }

    fn look(&self, look: Look) -> Look {
        let mut until = instant(now());
        until.seconds -= BEHIND;
        Look {
            source: Arc::new(self.told(Source::clone(&look.source))),
            rows: each_row(look.rows, ranked),
            until: Some(until),
            ..look
        }
    }
}

/// Its requests are Trello's, each taken apart: first what is filled in, then how the card goes, and where it stands once it has.
pub struct InSteps<'a> {
    asks: Asks<'static>,
    slate: &'a Slate,
}

impl InSteps<'_> {
    fn apart(&self, goes: &Goes, ask: Ask, all: &mut Vec<Ask>) {
        let body = serde_json::from_str::<Map<String, Value>>(&ask.write.body);
        let (Ok(mut body), "PUT") = (body, ask.write.method) else {
            all.push(Ask { needs: None, ..ask });
            return;
        };
        let mut step = |names: &[&str], of: &[Field], needs: Option<usize>| {
            let its: Map<String, Value> = { names.iter() }
                .filter_map(|name| body.remove_entry(*name))
                .collect();
            if its.is_empty() {
                return None;
            }
            let of: BTreeSet<Field> = of
                .iter()
                .copied()
                .filter(|field| ask.of.contains(field))
                .collect();
            let body = Value::Object(its).to_string();
            let write = Write {
                body,
                ..ask.write.clone()
            };
            all.push(Ask { of, write, needs });
            Some(all.len() - 1)
        };
        step(
            &["name", "desc", "idMembers"],
            &[Field::Title, Field::Text, Field::Person],
            None,
        );
        let went = step(
            &["idList", "closed", "dueComplete"],
            &[Field::List, Field::State],
            None,
        );
        let of: &[Field] = match went {
            Some(_) => &[Field::Place],
            None => &[Field::List, Field::Place],
        };
        step(&["pos"], of, went);
        assert!(body.is_empty(), "{body:?}");
        let mut says = self.slate.says();
        if let (Some(_), Some(Ways::These(ways))) = (went, says.ways.get(&goes.card)) {
            let way = goes.set.way.clone().expect("it goes by a way");
            assert!(ways.iter().any(|one| one.id == way), "{way} is not open");
            says.sent.push((goes.card.clone(), way));
        }
    }
}

impl Requests for InSteps<'_> {
    fn card(&mut self, goes: &Goes) -> Vec<Ask> {
        let mut all = Vec::new();
        for ask in self.asks.card(goes) {
            self.apart(goes, ask, &mut all);
        }
        all
    }

    fn comment(&self, card: &str, text: &str) -> Option<Write> {
        self.asks.comment(card, text)
    }

    fn makes(&mut self, card: &NewCard, mark: Option<&str>) -> Option<Write> {
        let write = self.asks.makes(card, None)?;
        let mut body: Value = serde_json::from_str(&write.body).unwrap();
        body["mark"] = mark.expect("it takes one").into();
        Some(Write {
            body: body.to_string(),
            ..write
        })
    }

    fn became(&mut self, item: &str, card: &str) {
        self.asks.became(item, card);
    }

    fn did_not_move(&mut self, card: &str) {
        self.asks.did_not_move(card);
    }
}

impl There for Slate {
    const TOOL: Tool = SLATE;
    const OVERLAP: i64 = 60;
    const LARGEST: &'static [u64] = Trello::LARGEST;

    type Requests<'a> = InSteps<'a>;

    fn whole_every(cards: usize) -> Duration {
        Trello::whole_every(cards)
    }

    async fn pulses(&self, boards: &BTreeSet<String>) -> Result<BTreeMap<String, Pulse>, Trouble> {
        let mut all = There::pulses(&*self.trello, boards).await?;
        all.retain(|board, _| boards.contains(board));
        Ok(all)
    }

    /// It does not say: no owner decided that it may.
    async fn later(&self, _: &str, _: &str) -> Result<Option<Vec<Named>>, Trouble> {
        Ok(None)
    }

    async fn look_again(&self, of: &AtWork, since: Moment, what: What) -> Result<Option<Look>, Trouble> {
        self.says().since.push(since);
        // Only these are read, so what was changed of the others since then is still to be asked for.
        let until = matches!(what, What::Cards(..)).then_some(since);
        let what = match what {
            What::Whole => What::Whole,
            What::Changed(rows) => What::Changed(each_row(rows, numbered)),
            What::Cards(cards, rows) => What::Cards(cards, each_row(rows, numbered)),
        };
        let look = There::look_again(&*self.trello, of, since, what).await?;
        Ok(look.map(|look| {
            let look = self.look(look);
            Look {
                until: until.or(look.until),
                ..look
            }
        }))
    }

    async fn look_for_cards(&self, of: &AtWork, look: &mut Look, cards: &[String]) -> Result<(), Trouble> {
        let its = &mut Arc::make_mut(&mut look.source).boards[0];
        each(its, numbered);
        let found = There::look_for_cards(&*self.trello, of, look, cards).await;
        self.tells(&mut Arc::make_mut(&mut look.source).boards[0]);
        found
    }

    async fn is_on(&self, board: &str) -> Result<bool, Trouble> {
        There::is_on(&*self.trello, board).await
    }

    fn cut(had: &str, now: (&str, bool)) -> Option<Cut> {
        Trello::cut(had, now)
    }

    fn has_lists_of(look: &Look, as_it_is: &str) -> bool {
        Trello::has_lists_of(look, as_it_is)
    }

    fn labels(look: &Look) -> Vec<(String, Label)> {
        <Trello as There>::labels(look)
    }

    async fn bars(&self, board: &str) -> Result<Option<Bar>, Trouble> {
        There::bars(&*self.trello, board).await
    }

    async fn turn(&self) {
        There::turn(&*self.trello).await;
    }

    fn requests<'a>(&'a self, look: &'a Look, goes: &[Goes]) -> InSteps<'a> {
        let there = look.source.boards.first().map(at_trello);
        // A test's: nobody misses it.
        let there: Option<&'static SourceBoard> = there.map(|there| &*Box::leak(Box::new(there)));
        InSteps {
            asks: Asks::of(there, goes),
            slate: self,
        }
    }

    async fn writes(&self, write: &Write) -> Result<(), NotDone> {
        There::writes(&*self.trello, write).await
    }

    async fn makes(&self, write: &Write) -> Result<Option<Made>, NotDone> {
        There::makes(&*self.trello, write).await
    }

    fn mark(&self, item: &str) -> Option<String> {
        let mut says = self.says();
        let mark = format!("{item}-{}", says.marks.len());
        says.marks.push(mark.clone());
        Some(mark)
    }

    async fn marked(&self, _: (&str, Moment), mark: &str) -> Result<Option<Made>, Trouble> {
        self.says().looked_for.push(mark.to_owned());
        let read = |text: &str| match text {
            "null" => Some(None),
            card => writes::made(card).map(Some),
        };
        self.trello.calls.read(&format!("/1/marked/{mark}"), read).await
    }

    async fn own_id(&self) -> Result<String, Trouble> {
        There::own_id(&*self.trello).await
    }

    async fn own_cards(&self, _: &BTreeSet<String>, _: Moment) -> Result<Vec<Told>, Trouble> {
        panic!("a card is found by its mark")
    }

    async fn left(&self, board: &str, from: (Moment, Moment)) -> Result<Left, Trouble> {
        There::left(&*self.trello, board, from).await
    }

    fn made_at(_: &str) -> Option<Moment> {
        None
    }

    fn time_there(&self) -> Option<Moment> {
        There::time_there(&*self.trello)
    }

    fn answered(&self) -> Option<Instant> {
        There::answered(&*self.trello)
    }

    async fn attachments(&self, of: &AtWork, card: &str) -> Result<(Hung, String), Trouble> {
        let (mut hung, account) = There::attachments(&*self.trello, of, card).await?;
        let says = self.says();
        hung.all.retain(|one| match says.stays.get(&one.id) {
            Some(why) => {
                hung.told.push((one.id.clone(), *why));
                false
            }
            None => true,
        });
        Ok((hung, account))
    }

    async fn gives(&self, card: &str, named: (&str, &str), file: Going) -> Result<Attached, Trouble> {
        There::gives(&*self.trello, card, named, file).await
    }

    async fn smaller(&self, card: &str, file: &str) -> Result<Vec<Smaller>, Trouble> {
        There::smaller(&*self.trello, card, file).await
    }

    fn file(card: &str, file: &str, small: Option<&str>) -> Option<String> {
        Trello::file(card, file, small)
    }

    fn takes_off(card: &str, file: &str) -> Option<Write> {
        Trello::takes_off(card, file)
    }

    async fn fetch<F: Takes>(
        &self,
        asks: &str,
        most: u64,
        to: &mut F,
    ) -> Result<Result<(), F::Refused>, Trouble> {
        There::fetch(&*self.trello, asks, most, to).await
    }

    /// It calls nobody.
    async fn is_called_for(&self, _: &BTreeSet<String>) -> Result<(), Trouble> {
        Ok(())
    }
}
