//! What a tool can say itself and Trello does not: whose comments and files stay, what a list is for, where a card stands as a text, and
//! its own words for a card. The tool of these tests is made up, and is nobody's.

#[allow(dead_code)]
mod both;

use std::collections::{BTreeMap, BTreeSet};

use both::{Both, CONNECTION, at, card, label};
use brigade_board::Board;
use brigade_board::change::Fields;
use brigade_board::files::FileFields;
use brigade_board::stands::{DONE, DROPPED, OPEN};
use brigade_board::write::File;
use brigade_connect::arrive::{Arrival, Here, Numbered, Why};
use brigade_connect::attached::{By, Hangs, Stays, came, files, hang, to_do};
use brigade_connect::back::{Back, Between, Field, Stays as Stay, Turns, way};
use brigade_connect::follow::board_then;
use brigade_connect::jira::JIRA;
use brigade_connect::jira::writes::comes_back;
use brigade_connect::source::{
    Attached, Behind, End, GoneFiles, Kept, Line, Means, NotHere, Other, Piece, Source, SourceBoard,
    SourceList, SourceNote, SourcePerson, SourceRelease, SourceTag, Stands, StaysThere, To, Tool, Wants, Was,
    Way, Ways, When, Writers,
};
use brigade_connect::trello::TRELLO;
use brigade_connect::withheld::looked_through;
use brigade_connect::{Answers, arrive};

const SLATE: Tool = Tool {
    key: "slate",
    name: "slate",
    takes: TRELLO.takes,
    writers: Writers::AsTold,
    was: Was::PartOfIt,
    ended: TRELLO.ended,
    gone_files: GoneFiles::CanComeBack,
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
        numbers: Numbered::Kept,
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
    // It is here, so nothing says that it stays there.
    assert_eq!(left(&comes(both.there.clone(), &both.here)), []);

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

/// An empty board takes the lists as they were shown, and the one that the tool has for finished work is the board's list for that, though
/// neither its name nor its place says so.
#[test]
fn the_list_for_finished_work_is_the_same_when_the_board_comes_as_it_was_shown() {
    let names = [
        ("Gesunken", Means::Done),
        ("Werft", Means::New),
        ("See", Means::InProgress),
    ];
    let board = SourceBoard {
        id: "slate".to_owned(),
        lists: names.map(|(name, means)| list(name, Some(means))).into(),
        cards: (101..=103).map(|nth| card(nth, names[nth - 101].0)).collect(),
        ..SourceBoard::default()
    };
    let here = Board::default();
    let shown = comes(board.clone(), &here);
    let source = Source {
        tool: SLATE,
        boards: vec![board],
    };
    let here = Here {
        board: &here,
        people: &[],
        known: None,
        connection: CONNECTION,
        read_at: at(0),
        numbers: Numbered::Kept,
    };
    let answers = Answers {
        shown: Some(shown.shown()),
        ..Answers::default()
    };
    let brought = arrive(&source, &here, &answers);
    assert_eq!(brought.lists_then, shown.lists_then);
    let done = { brought.lists_then.iter() }.find(|list| list.key == "done");
    assert_eq!(done.map(|list| list.name.as_str()), Some("Gesunken"));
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

fn leads(id: &str, to: To, wants: &[(&str, When)]) -> Way {
    let wants = wants.iter().map(|(field, when)| Wants {
        field: (*field).to_owned(),
        when: *when,
    });
    Way {
        id: id.to_owned(),
        to,
        wants: wants.collect(),
    }
}

/// What goes to the card of the 11th work item, which is in "Doing" there, when it can go these ways: the way, the list and how it stands
/// then; and what stays, with what is to be filled in.
type Goes = (Option<String>, Option<String>, Option<Stands>);

type Stayed = (Stay, Field, Vec<String>);

fn goes(both: &Both) -> (Vec<Goes>, Vec<Stayed>) {
    let all = way_of(both);
    let goes = all.goes.into_iter().map(|goes| goes.set);
    (
        goes.map(|set| (set.way, set.list, set.stands)).collect(),
        { all.stays.into_iter() }
            .map(|one| (one.why, one.field.unwrap(), one.asks))
            .collect(),
    )
}

fn way_of(both: &Both) -> brigade_connect::back::Way {
    let back = Back {
        tool: both.tool,
        connection: CONNECTION,
        board: "ferry",
        goes: &both.goes,
        since: at(0),
        files: None,
        went: &both.went,
        known: Some(&both.known),
        key: b"a key",
        waits: &BTreeSet::new(),
    };
    way(&both.here, &back, &both.there, &[])
}

/// A card goes only by a way that it has from where it is, the first that asks for nothing. Where it has none, or each asks for something, it
/// stays and says so; and where its ways were not read, nothing is said of it.
#[test]
fn a_card_goes_by_a_way_that_it_has() {
    let list = |name: &str| To::List(name.to_owned());
    let (before, during) = (("Due date", When::Before), ("Resolution", When::OnlyDuring));
    let mut both = slate(|_| ());
    let key = both.goes["Next up"].clone();
    both.sets(
        11,
        Fields {
            list: Some(key),
            ..Fields::default()
        },
    );
    let mut with = |ways: Ways| {
        both.card(11).ways = ways;
        goes(&both)
    };
    let stays = |why: Stay, asks: &[&str]| {
        let asks = asks.iter().map(|one| (*one).to_owned()).collect();
        (vec![], vec![(why, Field::List, asks)])
    };
    let by = |way: Option<&str>| {
        (
            vec![(way.map(str::to_owned), Some("Next up".to_owned()), None)],
            vec![],
        )
    };
    assert_eq!(with(Ways::Anywhere), by(None));
    assert_eq!(
        with(Ways::These(vec![
            leads("21", list("Done"), &[]),
            leads("31", list("Next up"), &[before]),
            leads("41", list("Next up"), &[]),
        ])),
        by(Some("41"))
    );
    assert_eq!(with(Ways::These(Vec::new())), stays(Stay::NoWay, &[]));
    assert_eq!(
        with(Ways::These(vec![leads("21", list("Done"), &[])])),
        stays(Stay::NoWay, &[])
    );
    assert_eq!(
        with(Ways::These(vec![leads("31", list("Next up"), &[before])])),
        stays(Stay::AsksFirst, &["Due date"])
    );
    assert_eq!(
        with(Ways::These(vec![leads("31", list("Next up"), &[before, during])])),
        stays(Stay::AsksDuring, &["Resolution"])
    );
    assert_eq!(with(Ways::Unknown), (vec![], vec![]));
    // What a field is called there is shown here, and nobody looked through it.
    let named = ("Gate code, password: Quay-7-gate!", When::Before);
    assert_eq!(
        with(Ways::These(vec![leads("31", list("Next up"), &[named])])),
        stays(Stay::AsksFirst, &["Gate code, password: [password left out]"])
    );
}

/// Where several lists there are one here, the first that the card has a way to is taken.
#[test]
fn a_card_goes_to_whichever_of_the_lists_it_has_a_way_to() {
    let mut both = slate(|_| ());
    let key = both.goes["Next up"].clone();
    both.there.lists.insert(2, list("Later on", None));
    both.goes.insert("Later on".to_owned(), key.clone());
    both.sets(
        11,
        Fields {
            list: Some(key),
            ..Fields::default()
        },
    );
    both.card(11).ways = Ways::These(vec![leads("51", To::List("Later on".to_owned()), &[])]);
    let to = (Some("51".to_owned()), Some("Later on".to_owned()), None);
    assert_eq!(goes(&both), (vec![to], vec![]));
}

/// The end of work goes to the one status that was named for it, whether the work item was ended or only moved to the last list, and both
/// are one step; a card whose work is done there already goes nowhere.
#[test]
fn an_end_is_one_step_to_what_was_named_for_it() {
    let ways = || {
        Ways::These(vec![
            leads("21", To::List("Done".to_owned()), &[]),
            leads("61", To::Done, &[]),
            leads("71", To::Dropped, &[]),
        ])
    };
    let went = |set: &dyn Fn(&Both) -> Fields, done: Option<bool>| {
        let mut both = slate(|_| ());
        both.card(11).ways = ways();
        if let Some(is_dropped) = done {
            both.card(11).says_done = true;
            if is_dropped {
                both.card(11).stands = Stands::Dropped;
            }
        }
        let set = set(&both);
        both.sets(11, set);
        goes(&both)
    };
    let list = |both: &Both| Some(both.goes["Done"].clone());
    let moved = |both: &Both| Fields {
        list: list(both),
        ..Fields::default()
    };
    let state = |state: &str| Some(state.to_owned());
    let ended = |_: &Both| Fields {
        state: state(DONE),
        ..Fields::default()
    };
    let both_of_them = |both: &Both| Fields {
        list: list(both),
        state: state(DONE),
        ..Fields::default()
    };
    let dropped = |_: &Both| Fields {
        state: state(DROPPED),
        ..Fields::default()
    };
    let way = |way: &str, stands: Option<Stands>| (vec![(Some(way.to_owned()), None, stands)], vec![]);
    assert_eq!(went(&moved, None), way("61", None));
    assert_eq!(went(&ended, None), way("61", Some(Stands::Done)));
    assert_eq!(went(&both_of_them, None), way("61", Some(Stands::Done)));
    assert_eq!(went(&dropped, None), way("71", Some(Stands::Dropped)));
    assert_eq!(went(&ended, Some(false)), (vec![(None, None, None)], vec![]));
    assert_eq!(went(&dropped, Some(false)), way("71", Some(Stands::Dropped)));

    // One that is opened again goes back to the list that it is in here.
    let mut both = slate(|_| ());
    both.sets(11, ended(&both));
    both.card(11).stands = Stands::Done;
    both.looks();
    both.sets(
        11,
        Fields {
            state: state(OPEN),
            ..Fields::default()
        },
    );
    both.card(11).ways = Ways::These(vec![leads("81", To::List("Doing".to_owned()), &[])]);
    let back = (
        Some("81".to_owned()),
        Some("Doing".to_owned()),
        Some(Stands::Open),
    );
    assert_eq!(goes(&both), (vec![back], vec![]));
}

/// What stays says from where to where its card was to go, in the tool's words, and of dropped work whether nothing was named for it there
/// or its kind has nothing of that name.
#[test]
fn what_stays_says_which_way_it_did_not_go() {
    let mut both = slate(|_| ());
    both.sets(
        11,
        Fields {
            state: Some(DROPPED.to_owned()),
            ..Fields::default()
        },
    );
    both.card(11).ways = Ways::These(vec![leads("61", To::Done, &[])]);
    let between = |to: Option<&str>| {
        let from = "Doing".to_owned();
        let to = to.map(str::to_owned);
        Some(Between { from, to })
    };
    let of = |both: &Both| {
        let mut all = way_of(both).stays.into_iter();
        let one = all.next().unwrap();
        assert!(all.next().is_none());
        (one.why, one.way, one.kind)
    };
    assert_eq!(of(&both), (Stay::NotNamed, between(None), None));
    both.there.to_name = vec![To::Done];
    assert_eq!(of(&both), (Stay::NotNamed, between(None), None));
    both.there.to_name = vec![To::Done, To::Dropped];
    assert_eq!(of(&both), (Stay::DroppedAgain, between(None), None));
    both.there.to_name.clear();
    both.there.dropped_as = Some("Rejected".to_owned());
    assert_eq!(of(&both), (Stay::NoWay, between(Some("Rejected")), None));
    both.card(11).kind = "Bug".to_owned();
    both.card(11).kind_lacks = vec![To::Dropped];
    let bug = Some("Bug".to_owned());
    assert_eq!(of(&both), (Stay::KindLacksIt, between(Some("Rejected")), bug));
    both.card(11).ways = Ways::These(vec![leads("71", To::Dropped, &[("Reason", When::Before)])]);
    assert_eq!(of(&both), (Stay::AsksFirst, between(Some("Rejected")), None));

    // The word for how it stands goes before the name of its list, and neither brings a password here.
    both.card(11).stands_as = "Waits, password: Quay-7-gate!".to_owned();
    let from = "Waits, password: [password left out]".to_owned();
    let to = Some("Rejected".to_owned());
    assert_eq!(of(&both).1, Some(Between { from, to }));

    // The same of done work. A type that lacks the status for the other end is no reason.
    both.sets(
        11,
        Fields {
            state: Some(DONE.to_owned()),
            ..Fields::default()
        },
    );
    both.there.done_as = Some("Shipped".to_owned());
    both.card(11).stands_as = String::new();
    assert_eq!(of(&both), (Stay::NoWay, between(Some("Shipped")), None));
    both.card(11).kind_lacks = vec![To::Done];
    let bug = Some("Bug".to_owned());
    assert_eq!(of(&both), (Stay::KindLacksIt, between(Some("Shipped")), bug));
}

/// Jira takes a title, a text, tags, where a work item is and how it ended, and a comment. A tag that is no label of the space yet stays here.
#[test]
fn what_goes_to_jira() {
    let mut both = Both::of(JIRA, |_| (), |text| text);
    let list = both.goes["Next up"].clone();
    let card = both.card(11);
    card.ways = Ways::These(vec![leads("41", To::List("Next up".to_owned()), &[])]);
    both.sets(
        11,
        Fields {
            title: Some("Another title".to_owned()),
            description: Some("Another text.".to_owned()),
            tags: Some(vec!["gate".to_owned()]),
            list: Some(list),
            ..Fields::default()
        },
    );
    let item = both.item(11).clone();
    both.here(|who, _| who.change(&item, None, "**Done**, but for #4."));
    let all = way_of(&both);
    assert_eq!(all.stays, []);
    let [one] = &all.goes[..] else {
        panic!("{:?}", all.goes)
    };
    let fields: Vec<_> = one.fields.keys().collect();
    assert_eq!(fields, [&Field::Title, &Field::Text, &Field::List, &Field::Tags]);
    assert_eq!(one.set.labels, Turns::default());
    let set = [&one.set.title, &one.set.text, &one.set.way].map(|one| one.as_deref());
    assert_eq!(set, [Some("Another title"), Some("Another text."), Some("41")]);
    let [(said, _)] = &one.notes[..] else {
        panic!("{:?}", one.notes)
    };
    assert!(said.ends_with(":\n\n**Done**, but for #4."), "{said}");

    // Jira gives it back in its own form, and it is known there by that: so it does not go once more when the answer was lost.
    both.there.notes.push(SourceNote {
        is_own: true,
        text: comes_back(said),
        ..note("7", "card11", "us")
    });
    let all = way_of(&both);
    assert_eq!((all.goes[0].notes.len(), all.are_there.len()), (0, 1));
}

/// Work that is finished there has left the lists and is there still: a comment goes to it, and when it goes on here it is opened there.
#[test]
fn work_that_is_finished_there_is_written_to_still() {
    let mut both = Both::of(JIRA, |_| (), |text| text);
    both.card(11).stands = Stands::Done;
    both.looks();
    assert_eq!(both.item(11).state, DONE);
    both.card(11).ways = Ways::These(vec![leads("81", To::List("Doing".to_owned()), &[])]);
    assert_eq!(way_of(&both).goes, []);
    let item = both.item(11).clone();
    both.here(|who, _| who.change(&item, None, "The paint is dry."));
    let all = way_of(&both);
    assert_eq!(
        (all.goes.len(), all.goes[0].notes.len(), &all.goes[0].set.way),
        (1, 1, &None)
    );
    both.sets(
        11,
        Fields {
            state: Some(OPEN.to_owned()),
            ..Fields::default()
        },
    );
    let all = way_of(&both);
    assert_eq!(all.goes[0].set.way.as_deref(), Some("81"));
    // Nothing that was looked at meanwhile ends it here again.
    both.looks();
    assert_eq!(both.item(11).state, OPEN);
    both.card(11).stands = Stands::Open;
    both.looks();
    assert_eq!(
        (both.item(11).state.as_str(), &way_of(&both).goes[0].set.way),
        (OPEN, &None)
    );
}

/// Whatever a tool hands over is looked through for what signs somebody in, also what no list, card or comment has.
#[test]
fn nothing_that_is_handed_over_has_a_password_in_it() {
    const HAS: &str = "The password: Quay-7-gate!";
    const HELD: &str = "The password: [password left out]";
    let has = || HAS.to_owned();
    let other = || Other {
        id: "9".to_owned(),
        title: Some(has()),
        ..Other::default()
    };
    let mut one = card(1, "Doing");
    (one.stands_as, one.ended_as) = (has(), has());
    one.lines = vec![
        Line::Due("2027-01-31".to_owned()),
        Line::Priority(has()),
        Line::PartOf(other()),
        Line::Linked(vec![(has(), other())]),
    ];
    one.ways = Ways::These(vec![leads("91", To::Done, &[(HAS, When::Before)])]);
    let release = SourceRelease {
        name: has(),
        text: has(),
        ..SourceRelease::default()
    };
    let end = End {
        name: has(),
        lacks: Some(vec![has()]),
        ..End::default()
    };
    let above = Behind::AboveEpics {
        count: 1,
        types: vec![has()],
    };
    let source = Source {
        tool: SLATE,
        boards: vec![SourceBoard {
            cards: vec![one],
            releases: Some(vec![release]),
            ends: vec![end],
            behind: vec![above],
            ..SourceBoard::default()
        }],
    };
    assert_eq!(format!("{source:?}").matches(HAS).count(), 12);
    let looked = looked_through(&source).unwrap();
    let says = format!("{looked:?}");
    assert!(!says.contains("Quay-7"), "{says}");
    assert_eq!(says.matches(HELD).count(), 12);
    // Once more changes nothing.
    assert!(looked_through(&looked).unwrap() == looked);
    // Trello says none of this, and nothing of a board of its is copied.
    assert!(looked_through(&Both::new().source()).is_none());
}
