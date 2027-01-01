//! Which numbers work has while a board of another tool is here (`numbers.rs`, work item 779): no number is two things.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::{Fields, MAX_NUMBER};
use brigade_board::item::Item;
use brigade_board::time::Instant;
use brigade_board::write::{Author, File};
use brigade_connect::arrive::{Here, Numbered};
use brigade_connect::follow::board_then;
use brigade_connect::numbers::{above, begin_at, settle};
use brigade_connect::source::{Is, Source, SourceBoard, SourceCard, SourceList, Stands};
use brigade_connect::trello::TRELLO;
use brigade_connect::{Answers, Awaited, Following, Prints, arrive, follow};

const CONNECTION: &str = "00000000000000ee";

fn at(minute: i64) -> Instant {
    Instant {
        seconds: 1_798_000_000 + minute * 60,
        nanos: 0,
    }
}

fn card(board: &str, number: i64) -> SourceCard {
    SourceCard {
        id: format!("{board}{number}"),
        number,
        link: String::new(),
        is: Is::Work,
        title: format!("Card {number} of {board}"),
        text: String::new(),
        list: "Ideas".to_owned(),
        order: u64::try_from(number).unwrap() << 20,
        stands: Stands::Open,
        is_in_part: false,
        active: String::new(),
        people: Vec::new(),
        labels: Vec::new(),
        unknown_labels: 0,
        checklists: Vec::new(),
        due: None,
        says_done: false,
        files: 0,
        attached: Vec::new(),
        comments: 0,
        made_at: at(-9000),
        made_by: None,
        is_own: false,
        ..SourceCard::default()
    }
}

fn there(board: &str, numbers: impl IntoIterator<Item = i64>) -> SourceBoard {
    SourceBoard {
        id: board.to_owned(),
        name: board.to_owned(),
        workspace: "w".to_owned(),
        lists: vec![SourceList {
            id: "Ideas".to_owned(),
            name: "Ideas".to_owned(),
            is_archived: false,
            ..SourceList::default()
        }],
        cards: numbers.into_iter().map(|number| card(board, number)).collect(),
        ..SourceBoard::default()
    }
}

fn source(board: &SourceBoard) -> Source {
    Source {
        tool: TRELLO,
        boards: vec![board.clone()],
    }
}

/// A team's board, and what the server knows of the board there.
#[derive(Default)]
struct Team {
    board: Board,
    drawn: u8,
    above: Option<i64>,
    goes: BTreeMap<String, String>,
    prints: Prints,
    anew: bool,
}

impl Team {
    fn here(&self) -> Here<'_> {
        Here {
            board: &self.board,
            people: &[],
            known: None,
            connection: CONNECTION,
            read_at: at(0),
            numbers: if self.anew {
                Numbered::Beside
            } else {
                Numbered::Kept
            },
        }
    }

    fn takes(&mut self, files: &[File]) {
        self.board = board_then(&self.board, files);
    }

    /// Somebody adds a work item to a board as their machine has it: the file, and its number.
    fn made_on(&mut self, board: &Board, minute: i64) -> (File, i64) {
        self.drawn += 1;
        let drawn = self.drawn;
        let mut random = |out: &mut [u8]| out.fill(drawn);
        let mut author = Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: at(minute),
            random: &mut random,
        };
        let set = Fields {
            title: Some(format!("Made here {drawn}")),
            list: Some("todo".to_owned()),
            ..Fields::default()
        };
        (author.add(board, set).unwrap(), board.next_number())
    }

    /// Work that was here before, with a number.
    fn has(&mut self, number: i64) {
        let mut random = |out: &mut [u8]| out.fill(9);
        let mut author = Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: at(-1),
            random: &mut random,
        };
        let set = Fields {
            title: Some("Of before".to_owned()),
            list: Some("todo".to_owned()),
            ..Fields::default()
        };
        let file = author.add_numbered(&self.board, number, set).unwrap();
        self.takes(&[file]);
    }

    fn adds(&mut self) -> i64 {
        let board = self.board.clone();
        let (file, number) = self.made_on(&board, 1);
        self.takes(&[file]);
        number
    }

    fn brings(&mut self, board: &SourceBoard) {
        self.above = Some(above(&self.board));
        let arrival = arrive(&source(board), &self.here(), &Answers::default());
        self.goes = arrival.shown().goes;
        let files = arrival.files(&self.board).unwrap();
        self.takes(&files);
    }

    fn settles(&mut self, board: &str) -> usize {
        let files = settle(&self.board, (TRELLO, CONNECTION, board), self.above, at(5)).unwrap();
        self.takes(&files);
        files.len()
    }

    fn looks(&mut self, board: &SourceBoard) -> usize {
        let followed = BTreeSet::new();
        let following = Following {
            awaited: &Awaited::default(),
            goes: &self.goes,
            since: at(0),
            prints: &self.prints,
            key: b"a key",
            followed: &followed,
            went: &brigade_connect::back::Went::default(),
            for_others: &[],
        };
        let changes = follow(&source(board), &self.here(), &following).unwrap();
        self.takes(&changes.files);
        for (card, print) in &changes.prints {
            match print {
                Some(print) => self.prints.insert(card.clone(), *print),
                None => self.prints.remove(card),
            };
        }
        changes.files.len()
    }

    /// The number here of each card there, by its number there.
    fn cards(&self, board: &str) -> BTreeMap<i64, i64> {
        let of = |item: &Item| {
            let from = item.elsewhere.as_ref().filter(|from| from.board_id == board)?;
            Some((from.number, item.number))
        };
        self.board.items().filter_map(of).collect()
    }

    fn titled(&self, title: &str) -> &Item {
        self.board.items().find(|item| item.title == title).unwrap()
    }
}

fn kept(numbers: impl IntoIterator<Item = i64>) -> BTreeMap<i64, i64> {
    numbers.into_iter().map(|number| (number, number)).collect()
}

#[test]
fn a_card_keeps_its_number_and_work_made_here_is_numbered_far_above() {
    for (cards, first) in [
        (1..=3, 10_001),
        (1..=2_700, 10_001),
        (4_998..=5_000, 10_001),
        (4_999..=5_001, 20_001),
        (9_990..=10_002, 20_001),
        (14_990..=15_001, 30_001),
    ] {
        let mut team = Team::default();
        team.brings(&there("a", cards.clone()));
        assert_eq!(team.cards("a"), kept(cards.clone()), "{cards:?}");
        assert_eq!(begin_at(&team.board), Some(first), "{cards:?}");
        assert_eq!([team.adds(), team.adds()], [first, first + 1], "{cards:?}");
        // Nothing tells of the number that nobody had.
        for item in team.board.items() {
            assert_eq!(item.former_numbers, [0; 0]);
            assert_eq!(item.history.len(), 1);
        }
        let board = there("a", cards);
        team.looks(&board);
        assert_eq!(team.settles("a") + team.looks(&board), 0);
    }
}

#[test]
fn work_of_before_keeps_its_number_and_the_card_with_that_one_gets_one_of_the_range() {
    let mut team = Team::default();
    assert_eq!([team.adds(), team.adds(), team.adds()], [1, 2, 3]);
    team.brings(&there("a", 2..=5));
    assert_eq!(team.above, Some(3));
    assert_eq!(team.cards("a"), [(2, 10_001), (3, 10_002), (4, 4), (5, 5)].into());
    assert_eq!(team.adds(), 10_003);
    assert_eq!(team.settles("a"), 0);
    let numbers: Vec<i64> = team.board.by_number().iter().map(|item| item.number).collect();
    assert_eq!(numbers, [1, 2, 3, 4, 5, 10_001, 10_002, 10_003]);
}

/// More work was made here than there are cards: the range is above all of it.
#[test]
fn the_range_is_above_the_work_that_is_here() {
    let mut team = Team::default();
    team.has(12_000);
    team.brings(&there("a", 1..=3));
    assert_eq!((team.above, team.adds()), (Some(12_000), 20_001));
    assert_eq!(team.settles("a"), 0);
}

/// The archived cards come later, by a press of their own or never, and each has its number then.
#[test]
fn a_card_that_stays_there_counts_as_well() {
    let mut board = there("a", [1, 2, 3, 9_500]);
    board.cards[3].stands = Stands::Away;
    let mut team = Team::default();
    team.brings(&board);
    assert_eq!(team.cards("a"), kept(1..=3));
    assert_eq!([team.adds(), team.adds()], [20_001, 20_002]);
    assert_eq!(team.looks(&board) + team.settles("a"), 0);
}

/// A machine that was offline while the board came gives its work the numbers that the cards get. Whatever order things come in,
/// each card ends with its own, and the work made here is found by the number that it had.
#[test]
fn a_low_number_from_a_machine_that_was_offline_goes_to_the_card() {
    let mut team = Team::default();
    assert_eq!([team.adds(), team.adds()], [1, 2]);
    let old = team.board.clone();
    let mut board = there("a", [3, 4, 5]);
    team.brings(&board);
    let (file, number) = team.made_on(&old, 2);
    assert_eq!(number, 3);

    // The server is the first to see it.
    team.takes(std::slice::from_ref(&file));
    let before = team.board.clone();
    assert_eq!(team.settles("a"), 1);
    let made = |team: &Team| {
        let item = team.titled("Made here 3");
        (item.number, item.former_numbers.clone())
    };
    assert_eq!(made(&team), (10_001, vec![3]));
    assert_eq!(team.cards("a"), kept(3..=5));
    assert_eq!(team.settles("a"), 0);

    // A member's machine is, and gives the younger of the two another number: that is the card where it was made at Trello after it.
    team.board = before;
    let card = team.titled("Card 3 of a").clone();
    let mut random = |out: &mut [u8]| out.fill(7);
    let mut author = Author {
        member: "kim@example.com",
        person: "",
        session: "",
        at: at(3),
        random: &mut random,
    };
    let set = Fields {
        number: Some(team.board.next_number()),
        ..Fields::default()
    };
    let file = author.change(&card, Some(set), "").unwrap();
    team.takes(&[file]);
    assert_eq!(team.cards("a")[&3], 10_001);
    assert_eq!(team.settles("a"), 2);
    assert_eq!(made(&team), (10_002, vec![3]));
    assert_eq!(team.cards("a"), kept(3..=5));
    // What was done to the card is no act of the team's own.
    assert!(team.titled("Card 3 of a").former_numbers.contains(&10_001));

    // One number is free there until its card is made, and a card made after the other has gone gets it.
    let mut ahead = old.clone();
    for _ in 0..4 {
        let (file, _) = team.made_on(&ahead, 3);
        ahead = board_then(&ahead, &[file]);
    }
    let (file, number) = team.made_on(&ahead, 4);
    assert_eq!(number, 7);
    team.takes(&[file]);
    assert_eq!(team.settles("a"), 1);
    board.cards.push(card_of(7));
    team.looks(&board);
    assert_eq!(team.cards("a"), kept([3, 4, 5, 7]));
    assert_eq!(team.board.clashes().len(), 0);
}

fn card_of(number: i64) -> SourceCard {
    card("a", number)
}

/// A card that came while something else had its number takes it once it is free.
#[test]
fn a_card_that_met_such_a_number_has_its_own_afterwards() {
    let mut team = Team::default();
    let old = team.board.clone();
    let mut board = there("a", [1, 2]);
    team.brings(&board);
    let mut ahead = old;
    for _ in 0..2 {
        let (file, _) = team.made_on(&ahead, 2);
        ahead = board_then(&ahead, &[file]);
    }
    let (file, number) = team.made_on(&ahead, 2);
    assert_eq!(number, 3);
    team.takes(&[file]);
    board.cards.push(card_of(3));
    team.looks(&board);
    assert_eq!(team.cards("a")[&3], 10_001);
    assert_eq!(team.settles("a"), 2);
    assert_eq!(team.cards("a"), kept(1..=3));
    assert_eq!(team.settles("a"), 0);
}

#[test]
fn when_the_cards_come_near_new_work_goes_to_the_next_range() {
    let mut team = Team::default();
    let mut board = there("a", [1, 2]);
    team.brings(&board);
    assert_eq!(team.adds(), 10_001);
    board.cards.push(card_of(9_000));
    team.looks(&board);
    assert_eq!((begin_at(&team.board), team.adds()), (Some(10_001), 10_002));
    board.cards.push(card_of(9_001));
    team.looks(&board);
    assert_eq!((begin_at(&team.board), team.adds()), (Some(20_001), 20_001));
    // What was numbered here keeps its number, and the card with that one gets another.
    board.cards.extend((9_999..=10_003).map(card_of));
    team.looks(&board);
    assert_eq!(team.settles("a"), 0);
    assert_eq!(team.titled("Made here 1").number, 10_001);
    let cards = team.cards("a");
    assert_eq!(
        (cards[&9_999], cards[&10_000], cards[&10_003]),
        (9_999, 10_000, 10_003)
    );
    assert_eq!((cards[&10_001], cards[&10_002]), (20_002, 20_003));
    assert_eq!(begin_at(&team.board), Some(20_001));
}

/// Each board has a card 1, so those of a board that comes beside another are numbered anew.
#[test]
fn a_second_board_is_numbered_anew() {
    let mut team = Team::default();
    team.brings(&there("a", 1..=3));
    team.anew = true;
    let mut board = there("b", 2..=5);
    team.brings(&board);
    assert_eq!(team.cards("a"), kept(1..=3));
    let numbers = |team: &Team| team.cards("b").into_values().collect::<Vec<_>>();
    assert_eq!(numbers(&team), [10_001, 10_002, 10_003, 10_004]);
    board.cards.push(card("b", 77));
    team.looks(&board);
    assert_eq!(numbers(&team), [10_001, 10_002, 10_003, 10_004, 10_005]);
}

/// People know a card by the number that it has here: it gets its own on no other occasion than that work made here had that.
#[test]
fn a_card_keeps_a_number_that_it_was_given_for_good() {
    let mut team = Team::default();
    team.brings(&there("a", 1..=3));
    team.anew = true;
    let board = there("b", [77, 78]);
    team.brings(&board);
    let had = team.cards("b");
    assert_eq!(had, [(77, 10_001), (78, 10_002)].into());
    // Both are let go of, and the second comes back alone.
    team.anew = false;
    team.brings(&board);
    assert_eq!(team.settles("b") + team.looks(&board) + team.settles("b"), 0);
    assert_eq!(team.cards("b"), had);
}

/// Somebody wrote a number near the highest there can be. There is no room for a range, and nothing is written for one again and again.
#[test]
fn with_no_room_for_a_range_there_is_none() {
    for number in [MAX_NUMBER - 9_998, MAX_NUMBER - 1, MAX_NUMBER] {
        let mut team = Team::default();
        team.has(number);
        let board = there("a", 1..=3);
        team.brings(&board);
        assert_eq!((begin_at(&team.board), team.cards("a")), (None, kept(1..=3)));
        team.looks(&board);
        assert_eq!(team.looks(&board) + team.settles("a"), 0);
    }
}

/// A second board comes beside one that has no card yet: none of its cards takes a number that one there gets.
#[test]
fn a_second_board_leaves_the_numbers_to_the_first() {
    let mut team = Team::default();
    team.brings(&there("a", []));
    team.anew = true;
    team.brings(&there("b", 1..=3));
    assert_eq!(team.cards("b"), [(1, 10_001), (2, 10_002), (3, 10_003)].into());
    assert_eq!((begin_at(&team.board), team.adds()), (Some(10_001), 10_004));
    team.anew = false;
    team.looks(&there("a", 1..=2));
    assert_eq!(team.cards("a"), kept(1..=2));
}

/// A board that had no card when it came, and one that is here since before there was a range.
#[test]
fn the_range_comes_with_the_first_card() {
    let mut team = Team::default();
    let mut board = there("a", []);
    team.brings(&board);
    assert_eq!((begin_at(&team.board), team.adds()), (None, 1));
    // Nobody could know: it has its number before any card does.
    team.above = Some(1);
    board.cards.extend([card_of(1), card_of(2)]);
    team.looks(&board);
    assert_eq!(begin_at(&team.board), Some(10_001));
    assert_eq!(team.cards("a"), [(1, 10_001), (2, 2)].into());
}

/// The server can be stopped between any two changes. What it does next is what it would have done.
#[test]
fn it_goes_on_wherever_it_was_stopped() {
    let board = there("a", 1..=3);
    let team = Team::default();
    let files = arrive(&source(&board), &team.here(), &Answers::default())
        .files(&team.board)
        .unwrap();
    for kept_files in 0..=files.len() {
        let mut team = Team::default();
        team.takes(&files[..kept_files]);
        let rest = arrive(&source(&board), &team.here(), &Answers::default());
        let rest = rest.files(&team.board).unwrap();
        team.takes(&rest);
        assert_eq!(team.cards("a"), kept(1..=3), "{kept_files}");
        assert_eq!(team.adds(), 10_001, "{kept_files}");
        // The same where the first look after it comes instead.
        let mut team = Team::default();
        team.takes(&files[..kept_files]);
        let from = begin_at(&team.board);
        team.settles("a");
        assert!(begin_at(&team.board) == from && team.cards("a").iter().all(|(there, here)| there == here));
    }
}
