//! What a tool can say itself and Trello does not: whose comments and files stay, what a list is for, where a card stands as a text, and
//! its own words for a card. The tool of these tests is made up, and is nobody's.

#[allow(dead_code)]
mod both;

use std::collections::{BTreeMap, BTreeSet};

use both::{Both, CONNECTION, at, card, label};
use brigade_board::Board;
use brigade_board::files::FileFields;
use brigade_board::write::File;
use brigade_connect::arrive::{Arrival, Here, Why};
use brigade_connect::attached::{By, Hangs, Stays, came, files, hang, to_do};
use brigade_connect::follow::board_then;
use brigade_connect::source::{
    Attached, Kept, Means, NotHere, Piece, Source, SourceBoard, SourceList, SourceNote, SourcePerson,
    SourceTag, StaysThere, Tool, Was, Writers,
};
use brigade_connect::trello::TRELLO;
use brigade_connect::{Answers, arrive};

const SLATE: Tool = Tool {
    key: "slate",
    name: "slate",
    takes: TRELLO.takes,
    writers: Writers::AsTold,
    was: Was::PartOfIt,
};

const MOST: u64 = 25_000_000;

fn slate(made: impl Fn(&mut SourceBoard)) -> Both {
    Both::of(SLATE, made, |text| text)
}

/// Somebody there: the tool has no name that they sign in with.
fn who(id: &str, name: &str) -> SourcePerson {
    SourcePerson {
        id: id.to_owned(),
        name: name.to_owned(),
        ..SourcePerson::default()
    }
}

fn note(id: &str, of: &str, by: &str) -> SourceNote {
    SourceNote {
        id: id.to_owned(),
        card: of.to_owned(),
        by: who(by, "Mira Lund"),
        is_own: false,
        at: at(-20),
        changed_at: None,
        text: format!("Comment {id}."),
    }
}

fn stays(id: &str, of: &str, is: Piece, why: NotHere) -> StaysThere {
    StaysThere {
        id: id.to_owned(),
        card: of.to_owned(),
        is,
        why,
    }
}

fn comes(board: SourceBoard, here: &Board) -> Arrival {
    let source = Source {
        tool: SLATE,
        boards: vec![board],
    };
    let here = Here {
        board: here,
        people: &[],
        known: None,
        connection: CONNECTION,
        read_at: at(0),
        keeps: true,
    };
    arrive(&source, &here, &Answers::default())
}

fn left(arrival: &Arrival) -> Vec<(Why, usize)> {
    arrival.left.iter().map(|left| (left.why, left.count)).collect()
}

fn texts(both: &Both, nth: usize) -> Vec<&str> {
    let all = both.item(nth).comments.iter();
    all.map(|one| one.text.as_str()).collect()
}

/// Of five comments three come, also of somebody who is not on the board, and the two others are counted by why they stay. None is missing.
#[test]
fn a_comment_that_the_tool_says_stays_is_counted_by_its_reason_and_is_not_missing() {
    let mut one = card(1, "Doing");
    one.comments = 5;
    let board = SourceBoard {
        id: "ferry".to_owned(),
        name: "Ferry app".to_owned(),
        lists: vec![list("Doing", None)],
        people: vec![who("kim", "Kim Ortiz")],
        cards: vec![one],
        notes: ["a", "b", "c"].map(|id| note(id, "card1", "mira")).into(),
        stays: vec![
            stays("d", "card1", Piece::Note, NotHere::NoActivePerson),
            stays("e", "card1", Piece::Note, NotHere::ForSome),
            // Its card stays as well, and nothing is said of it.
            stays("f", "card9", Piece::Note, NotHere::ForSome),
        ],
        ..SourceBoard::default()
    };
    let arrival = comes(board.clone(), &Board::default());
    assert_eq!(arrival.cards[0].notes.len(), 3);
    assert_eq!(
        left(&arrival),
        [(Why::CommentsNoPerson, 1), (Why::CommentsForSome, 1)]
    );
    // One that the tool says nothing of is missing.
    let mut board = board;
    board.stays.pop();
    board.stays.pop();
    let arrival = comes(board, &Board::default());
    assert!(
        left(&arrival).contains(&(Why::MissingComments, 1)),
        "{:?}",
        left(&arrival)
    );
}

/// What came while its writer's account was active stays when that is closed, and what is deleted beside it is seen all the same. What only
/// some may read now goes, also where not every comment of the card was read.
#[test]
fn a_comment_that_is_here_stays_or_goes_by_why_it_stays_there() {
    let mut both = slate(|there| {
        there.cards[1].comments = 3;
        there.notes = ["a", "b", "c"].map(|id| note(id, "card2", "mira")).into();
    });
    assert_eq!(texts(&both, 2), ["Comment a.", "Comment b.", "Comment c."]);

    both.there.notes.remove(0);
    both.there
        .stays
        .push(stays("a", "card2", Piece::Note, NotHere::NoActivePerson));
    both.looks();
    assert_eq!(texts(&both, 2), ["Comment a.", "Comment b.", "Comment c."]);
    both.is_in_step();

    let deleted = |both: &Both| -> Vec<bool> {
        let all = both.item(2).comments.iter();
        all.map(|one| one.theirs.as_ref().unwrap().deleted).collect()
    };
    both.there.notes.remove(0);
    both.card(2).comments = 2;
    both.looks();
    assert_eq!(deleted(&both), [false, true, false]);
    both.is_in_step();

    both.there.notes.remove(0);
    both.there
        .stays
        .push(stays("c", "card2", Piece::Note, NotHere::ForSome));
    both.card(2).comments = 9;
    both.looks();
    assert_eq!(deleted(&both), [false, true, true]);
    both.is_in_step();
}

fn file(id: &str, by: &str) -> Attached {
    Attached {
        id: id.to_owned(),
        name: format!("{id}.png"),
        is: Kept::There {
            size: Some(12),
            is_harmful: false,
        },
        by: by.to_owned(),
        at: at(1),
        is_own: false,
    }
}

/// Whose files come says the tool, whoever is on the board; those that stay are counted by why, and have no name.
#[test]
fn a_file_that_the_tool_says_stays_is_counted_by_its_reason() {
    let mut both = slate(|_| ());
    let mut card = both.card(3).clone();
    (card.files, card.attached) = (4, vec![file("x", "nobody-on-the-board")]);
    both.there.cards[2] = card;
    both.there.stays = vec![
        stays("y", "card3", Piece::File, NotHere::NoActivePerson),
        stays("z", "card3", Piece::File, NotHere::ForSome),
        stays("w", "card3", Piece::File, NotHere::ForSome),
        stays("v", "card3", Piece::Note, NotHere::ForSome),
    ];
    let cards = Hangs::on(&both.there, |_| true);
    let to_do = to_do(
        &cards,
        &both.here,
        (SLATE, CONNECTION),
        (&BTreeSet::new(), MOST),
        false,
    );
    let come: Vec<&str> = to_do.come.iter().map(|(_, _, one)| one.id.as_str()).collect();
    assert_eq!(come, ["x"]);
    assert_eq!(to_do.stay, []);
    assert_eq!(
        to_do.told,
        [(3, Stays::NoPerson), (3, Stays::ForSome), (3, Stays::ForSome)]
    );
    let source = Source {
        tool: SLATE,
        boards: vec![both.there.clone()],
    };
    let none = Board::default();
    let all = hang(&source, &comes(both.there.clone(), &none), &none, MOST);
    let stay: Vec<(Stays, usize)> = all.stay.iter().map(|one| (one.why, one.count)).collect();
    assert_eq!(
        (all.files, stay),
        (1, vec![(Stays::NoPerson, 1), (Stays::ForSome, 2)])
    );
}

/// A file that came is left alone when its writer's account is closed, and is taken off once only some may see it: also where nothing else is
/// known of the card's files.
#[test]
fn a_file_that_is_here_stays_or_goes_by_why_it_stays_there() {
    let mut both = slate(|_| ());
    let item = both.item(3).clone();
    let one = file("x", "mira");
    let id = "00000000000000f1";
    let is = FileFields {
        id: id.to_owned(),
        size: 12,
        kind: "image/png".to_owned(),
        print: format!("sha256:{}", "0".repeat(64)),
        ..FileFields::default()
    };
    let by = By {
        name: "Mira Lund, on slate",
        id: "mira",
        at: at(2),
        is_old: false,
    };
    let came = came(&item, (SLATE, CONNECTION, &one.id), &one.name, is, by).unwrap();
    both.here = board_then(&both.here, &[came]);
    let none = BTreeSet::new();
    let gone = |both: &Both, told: &[(&str, NotHere)]| -> Vec<String> {
        let hangs = Hangs {
            count: 1,
            told: { told.iter() }
                .map(|(id, why)| ((*id).to_owned(), *why))
                .collect(),
            ..Hangs::default()
        };
        files(&hangs, Some(both.item(3)), SLATE, &none, MOST).gone
    };
    assert_eq!(gone(&both, &[("x", NotHere::NoActivePerson)]), [""; 0]);
    assert_eq!(gone(&both, &[]), [""; 0], "only the number of its files is known");
    assert_eq!(gone(&both, &[("x", NotHere::ForSome)]), [id]);
}

fn list(name: &str, means: Option<Means>) -> SourceList {
    SourceList {
        id: name.to_owned(),
        name: name.to_owned(),
        is_archived: false,
        means,
    }
}

/// What a list is for is the tool's word where it has one, and its name says it where it has none.
#[test]
fn a_list_goes_by_what_the_tool_says_it_is_for() {
    let both = Both::new();
    let goes = |means: [Option<Means>; 3]| -> Vec<Option<String>> {
        let names = ["Rejected", "Harbour", "Quay"];
        let board = SourceBoard {
            id: "slate".to_owned(),
            lists: names
                .iter()
                .zip(means)
                .map(|(name, means)| list(name, means))
                .collect(),
            cards: (101..=103).map(|nth| card(nth, names[nth - 101])).collect(),
            ..SourceBoard::default()
        };
        let arrival = comes(board, &both.here);
        let name = |key: &String| arrival.lists_then.iter().find(|list| list.key == *key);
        let all = arrival.lists.iter().map(|list| list.to.as_ref());
        all.map(|to| to.and_then(name).map(|list| list.name.clone()))
            .collect()
    };
    let is = |names: [&str; 3]| names.map(|name| Some(name.to_owned())).to_vec();
    assert_eq!(goes([None; 3]), is(["Rejected", "Harbour", "Quay"]));
    assert_eq!(
        goes([Some(Means::Done), Some(Means::InProgress), Some(Means::New)]),
        is(["Done", "Doing", "Next up"])
    );
}

/// Every card of it has the same number for its place, and the text behind that says where it stands.
#[test]
fn two_cards_whose_ranks_change_places_change_places_here() {
    let mut both = slate(|there| {
        for (nth, card) in there.cards.iter_mut().enumerate() {
            (card.order, card.rank) = (0, format!("0|i{nth:04}:"));
        }
    });
    let first = both.row("Ideas");
    assert_eq!(first, [1, 2, 3, 4, 5]);
    let (one, two) = (both.card(1).rank.clone(), both.card(2).rank.clone());
    (both.card(1).rank, both.card(2).rank) = (two, one);
    both.there.cards.swap(0, 1);
    both.looks();
    assert_eq!(both.row("Ideas"), [2, 1, 3, 4, 5]);
    both.is_in_step();
    // Also where that one alone is read.
    both.card(1).rank = "0|i0003z:".to_owned();
    both.read = Some(BTreeSet::from(["card1".to_owned()]));
    both.looks();
    assert_eq!(both.row("Ideas"), [2, 3, 4, 1, 5]);
}

/// The tool's own words for a card are tags, before its labels: one word is one tag, and two things of one name have their keys before it.
#[test]
fn the_tools_own_words_are_tags_before_the_labels() {
    let word = |name: &str, key: &str| SourceTag {
        name: name.to_owned(),
        key: key.to_owned(),
    };
    let mut cards: Vec<_> = (1..=3).map(|nth| card(nth, "Doing")).collect();
    cards[0].tags = vec![word("Task", "")];
    cards[0].labels = vec![label("harbour"), label("Task")];
    cards[1].tags = vec![word("Bug", ""), word("Night boat", "FERRY-7")];
    cards[2].tags = vec![word("night boat", "FERRY-9"), word("Day boat", "FERRY-8")];
    let board = SourceBoard {
        id: "ferry".to_owned(),
        lists: vec![list("Doing", None)],
        cards,
        ..SourceBoard::default()
    };
    let arrival = comes(board.clone(), &Board::default());
    let tags: Vec<_> = { arrival.cards.iter() }
        .map(|card| card.fields.tags.clone().unwrap_or_default())
        .collect();
    assert_eq!(
        tags,
        [
            vec!["Task", "harbour"],
            vec!["Bug", "FERRY-7 Night boat"],
            vec!["FERRY-9 night boat", "Day boat"]
        ]
    );
    // Where only some cards were read, the words of the others say it.
    let mut some = board;
    some.cards.truncate(2);
    some.tags = vec![word("night boat", "FERRY-9")];
    let arrival = comes(some, &Board::default());
    assert_eq!(
        arrival.cards[1].fields.tags,
        Some(vec!["Bug".to_owned(), "FERRY-7 Night boat".to_owned()])
    );
}

/// Two of one name have a number each where the tool has nothing else to tell them apart by, and keep it.
#[test]
fn two_people_of_one_name_get_a_number_each() {
    let board = |people: Vec<SourcePerson>| {
        let mut card = card(1, "Doing");
        card.people = people.iter().map(|who| who.id.clone()).collect();
        SourceBoard {
            id: "ferry".to_owned(),
            lists: vec![list("Doing", None)],
            people,
            cards: vec![card],
            ..SourceBoard::default()
        }
    };
    let names = |arrival: &Arrival| -> Vec<(String, String)> {
        let all = arrival.people.iter();
        all.map(|who| (who.name.clone(), who.username.clone())).collect()
    };
    let is = |all: &[(&str, &str)]| -> Vec<(String, String)> {
        let all = all.iter();
        all.map(|(name, username)| ((*name).to_owned(), (*username).to_owned()))
            .collect()
    };
    let both = [
        who("m1", "Mira Lund"),
        who("t", "Tomas Reed"),
        who("m2", "mira  lund"),
    ];
    let arrival = comes(board(both.to_vec()), &Board::default());
    assert_eq!(
        names(&arrival),
        is(&[
            ("Mira Lund (slate 1)", "slate 1"),
            ("Tomas Reed", ""),
            ("mira lund (slate 2)", "slate 2")
        ])
    );
    // They keep them, in whatever order they are read, and whoever comes then has the next that is free.
    let files: Vec<File> = arrival.files(&Board::default()).unwrap();
    let here = board_then(&Board::default(), &files);
    let people = vec![who("m3", "Mira Lund"), both[2].clone(), both[0].clone()];
    let usernames: BTreeMap<String, String> = { comes(board(people), &here).people.into_iter() }
        .map(|who| (who.id, who.username))
        .collect();
    let usernames: Vec<&str> = usernames.values().map(String::as_str).collect();
    assert_eq!(usernames, ["slate 1", "slate 2", "slate 3"]);
}

/// Work that is made here is numbered past the highest card there, also where that card is not handed over.
#[test]
fn a_card_that_is_not_handed_over_counts_for_the_numbers() {
    let range = |highest: i64| {
        let board = SourceBoard {
            id: "ferry".to_owned(),
            lists: vec![list("Doing", None)],
            cards: vec![card(1, "Doing")],
            highest,
            ..SourceBoard::default()
        };
        let arrival = comes(board, &Board::default());
        let files = arrival.files(&Board::default()).unwrap();
        board_then(&Board::default(), &files).next_number()
    };
    assert!(range(0) < 20_000, "{}", range(0));
    assert!(range(54_321) > 54_321, "{}", range(54_321));
}
