//! The made-up boards in `testdata/boards`, each with the answer that it is to have beside it.
//!
//! A directory has what Trello would answer, `<n>.board.json` and `<n>.actions.json`, and in `here.json` what is so on the
//! team's side where that matters. `answer.json` is what comes of them. After a change that is meant,
//! `BRIGADE_WRITE_ANSWERS=1 cargo test -p brigade-connect` writes the answers anew: read what is another than it was.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use brigade_board::Board;
use brigade_board::change::{Fields, MAX_LISTS, MAX_TITLE};
use brigade_board::text::carries_credential;
use brigade_board::time::Instant;
use brigade_board::write::Author;
use brigade_connect::arrive::Goes;
use brigade_connect::arrive::{Here, MOST_PEOPLE, Numbered, Why};
use brigade_connect::source::{Source, Stands};
use brigade_connect::trello::{Answered, read, stands};
use brigade_connect::{Answers, Arrival, arrive, connection_of, let_go};
use serde::Deserialize;
use serde_json::{Value, json};

/// The account that reads the boards, on each of them.
const ACCOUNT: &str = "aaaaaaaaaaaaaaaaaaaaaa01";
const CONNECTION: &str = "00000000000000ee";

/// What is so on the team's side.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct There {
    /// Its lists, by their names; those that a board begins with when there are none.
    lists: Vec<(String, String)>,
    /// Its work items: the number, the title and the list.
    items: Vec<(i64, String, String)>,
    people: BTreeMap<String, String>,
    answers: Answers,
    #[serde(skip)]
    numbers: Numbered,
}

fn read_at() -> Instant {
    Instant::parse("2027-01-02T09:00:00Z").unwrap()
}

impl There {
    fn board(&self) -> Board {
        let mut board = Board::default();
        let mut nth = 0_u8;
        let mut random = |out: &mut [u8]| {
            nth += 1;
            out.fill(nth);
        };
        let mut author = Author {
            member: "Kim",
            person: "",
            session: "",
            at: Instant::parse("2026-12-01T09:00:00Z").unwrap(),
            random: &mut random,
        };
        if !self.lists.is_empty() {
            let names: Vec<&str> = self.lists.iter().map(|(_, name)| name.as_str()).collect();
            let named = board.lists.named(&names).unwrap();
            assert!(
                named
                    .iter()
                    .map(|list| &list.key)
                    .eq(self.lists.iter().map(|(key, _)| key))
            );
            let file = author.set_lists(&board, &named).unwrap();
            board.put([(file.path.as_str(), file.bytes.as_slice())]);
        }
        for (number, title, list) in &self.items {
            let fields = Fields {
                title: Some(title.clone()),
                list: Some(list.clone()),
                ..Fields::default()
            };
            let file = author.add_numbered(&board, *number, fields).unwrap();
            board.put([(file.path.as_str(), file.bytes.as_slice())]);
        }
        board
    }

    fn arrive(&self, source: &Source, board: &Board) -> Arrival {
        let people: Vec<(&str, &str)> = self
            .people
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str()))
            .collect();
        let here = Here {
            board,
            people: &people,
            known: None,
            connection: CONNECTION,
            read_at: read_at(),
            numbers: self.numbers,
        };
        arrive(source, &here, &self.answers)
    }
}

/// What comes of it, as the app and the board have it.
fn answer(arrival: &Arrival, before: &Board) -> Value {
    let board = arrival.board(before).unwrap();
    let parts = board.parts();
    let mut lists: Vec<Value> = Vec::new();
    for list in &board.lists.current {
        let mut items: Vec<_> = board.items().filter(|item| item.list == list.key).collect();
        items.sort_by_key(|item| item.standing());
        let rows: Vec<Value> = items
            .iter()
            .map(|item| json!(format!("{} {}", item.number, item.title)))
            .collect();
        lists.push(json!({"key": list.key, "name": list.name, "items": rows}));
    }
    let cards: Vec<Value> = arrival
        .cards
        .iter()
        .map(|card| {
            let item = board.item(&arrival.item_of(card)).unwrap();
            let mut whole = board.whole(item);
            // A long text is as it is for its length: the answer is for a person to read.
            if let Some(text) = whole["description"].as_str().filter(|text| text.len() > 2_000) {
                whole["description"] = json!(format!("{} characters", text.chars().count()));
            }
            json!({
                "row": board.row(item, &parts),
                "whole": whole,
                "changed": card.changed,
            })
        })
        .collect();
    json!({
        "boards": arrival.boards,
        "lists": arrival.lists,
        "people": arrival.people,
        "colours": arrival.colours,
        "left": arrival.left,
        "board": lists,
        "cards": cards,
    })
}

fn directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/boards")
}

fn source(directory: &Path) -> Source {
    let mut texts = Vec::new();
    for nth in 1.. {
        let Ok(board) = fs::read_to_string(directory.join(format!("{nth}.board.json"))) else {
            break;
        };
        texts.push((
            board,
            fs::read_to_string(directory.join(format!("{nth}.actions.json"))).ok(),
        ));
    }
    let actions: Vec<Vec<&str>> = texts
        .iter()
        .map(|(_, actions)| actions.as_deref().into_iter().collect())
        .collect();
    let answers = texts.iter().zip(&actions).map(|((board, _), actions)| Answered {
        board,
        actions,
        ..Answered::default()
    });
    read(&answers.collect::<Vec<_>>(), ACCOUNT).unwrap()
}

fn case(name: &str) -> (Source, There, Board) {
    let directory = directory().join(name);
    let there: There = match fs::read_to_string(directory.join("here.json")) {
        Ok(text) => serde_json::from_str(&text).unwrap(),
        Err(_) => There::default(),
    };
    let board = there.board();
    (source(&directory), there, board)
}

/// What holds of every arrival, whatever it is of.
fn holds(name: &str, source: &Source, arrival: &Arrival, before: &Board) {
    let board = arrival.board(before).unwrap();
    assert!(board.lists.current.len() <= MAX_LISTS, "{name}");
    assert_eq!(board.lists.current, arrival.lists_then, "{name}");
    let had = before.items().count();
    assert_eq!(board.items().count(), had + arrival.cards.len(), "{name}");
    // Every open card of a board that comes is a work item, or is counted as something that is none.
    let open: usize = arrival
        .boards
        .iter()
        .filter(|board| board.comes)
        .map(|board| board.cards)
        .sum();
    assert_eq!(arrival.cards.len(), open, "{name}");
    let mut numbers: Vec<i64> = board.items().map(|item| item.number).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(
        numbers.len(),
        board.items().count(),
        "{name}: two have one number"
    );
    for card in &arrival.cards {
        let item = board.item(&arrival.item_of(card)).unwrap();
        assert_eq!(item.number, card.number, "{name}");
        assert!(item.title.chars().count() <= MAX_TITLE, "{name}");
        assert!(
            board.lists.current.iter().any(|list| list.key == item.list),
            "{name}: {}",
            item.list
        );
        assert!(card.at <= read_at() && item.created_at <= read_at(), "{name}");
    }
    let _ = source;
    let said = serde_json::to_string(&answer(arrival, before)).unwrap();
    assert!(!carries_credential(&said), "{name}");
}

#[test]
fn each_board_has_the_answer_beside_it() {
    let is_writing = std::env::var_os("BRIGADE_WRITE_ANSWERS").is_some();
    let mut names: Vec<String> = fs::read_dir(directory())
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(names.len() >= 17, "{names:?}");
    let mut wrong = String::new();
    for name in names {
        let (source, there, before) = case(&name);
        let arrival = there.arrive(&source, &before);
        holds(&name, &source, &arrival, &before);
        let mut said = serde_json::to_string_pretty(&answer(&arrival, &before)).unwrap();
        said.push('\n');
        let file = directory().join(&name).join("answer.json");
        if is_writing {
            fs::write(&file, &said).unwrap();
        } else if fs::read_to_string(&file).unwrap_or_default() != said {
            writeln!(wrong, "{name}: its answer.json has another answer").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Nothing that was held back is anywhere in what comes of a board, in no part and under no name.
#[test]
fn what_is_held_back_is_said_nowhere() {
    let (source, there, before) = case("passwords");
    let arrival = there.arrive(&source, &before);
    let files = arrival.files(&before).unwrap();
    let written: Vec<String> = files
        .iter()
        .map(|file| String::from_utf8(file.bytes.clone()).unwrap())
        .collect();
    let said = format!("{arrival:?} {} {}", written.join(""), answer(&arrival, &before));
    for held in ["Quay7", "4711", "made-up", "harbour\""] {
        assert!(!said.contains(held), "{held}");
    }
    assert!(said.contains("Thank you") && said.contains("harbour master"));
}

#[test]
fn the_same_input_gives_the_same_bytes_and_another_connection_other_ids() {
    let (source, there, before) = case("ferry-app");
    let one = there.arrive(&source, &before).files(&before).unwrap();
    let two = there.arrive(&source, &before).files(&before).unwrap();
    assert!(
        one.iter()
            .map(|file| (&file.path, &file.bytes))
            .eq(two.iter().map(|file| (&file.path, &file.bytes)))
    );
    let here = Here {
        board: &before,
        people: &[],
        known: None,
        connection: "00000000000000ef",
        read_at: read_at(),
        numbers: Numbered::Kept,
    };
    let other = arrive(&source, &here, &Answers::default());
    let first = there.arrive(&source, &before);
    assert_ne!(other.item_of(&other.cards[0]), first.item_of(&first.cards[0]));
}

/// A made-up board of so many cards, each with three comments, a label and somebody on it.
fn large(boards: usize, cards: usize, people: usize) -> Source {
    let id = |kind: usize, nth: usize| format!("6b34{kind:04x}{nth:016x}");
    let texts: Vec<(String, String)> = (0..boards)
        .map(|board| {
            let of = 10 * board;
            let members: Vec<Value> =
                (0..people).map(|nth| json!({"id": id(9, nth), "fullName": format!("Person {nth}"), "username": format!("p{nth}")})).collect();
            let lists: Vec<Value> =
                ["Ideas", "Next up", "In progress", "Done"].iter().enumerate().map(|(nth, name)| json!({"id": id(of + 1, nth), "name": name, "pos": nth})).collect();
            let all: Vec<Value> = (0..cards)
                .map(|nth| {
                    json!({"id": id(of + 2, nth), "idShort": nth + 1, "name": format!("Card {nth}"), "desc": "What it is about.",
                        "idList": id(of + 1, nth % 4), "idLabels": [id(of + 3, nth % 5)], "idMembers": [id(9, nth % 50)],
                        "pos": (cards - nth) * 1024, "badges": {"comments": 3}})
                })
                .collect();
            let labels: Vec<Value> = (0..5).map(|nth| json!({"id": id(of + 3, nth), "name": format!("Label {nth}"), "color": "green"})).collect();
            let actions: Vec<Value> = (0..cards * 3)
                .map(|nth| json!({"id": id(of + 4, nth), "type": "commentCard", "idMemberCreator": id(9, nth % 50), "date": "2026-12-28T09:00:00.000Z",
                    "memberCreator": {"fullName": format!("Person {}", nth % 50)}, "data": {"text": "Looked at it.", "card": {"id": id(of + 2, nth / 3)}}}))
                .collect();
            let whole = json!({"id": id(of + 5, 0), "name": format!("Board {board}"), "lists": lists, "cards": all, "labels": labels, "members": members});
            (whole.to_string(), Value::Array(actions).to_string())
        })
        .collect();
    let actions: Vec<[&str; 1]> = texts.iter().map(|(_, actions)| [actions.as_str()]).collect();
    let answered: Vec<Answered<'_>> = texts
        .iter()
        .zip(&actions)
        .map(|((board, _), actions)| Answered {
            board,
            actions,
            ..Answered::default()
        })
        .collect();
    read(&answered, ACCOUNT).unwrap()
}

#[test]
fn a_board_of_a_thousand_cards_comes_whole_and_in_its_order() {
    let source = large(1, 1_000, 50);
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("large", &source, &arrival, &before);
    assert_eq!(arrival.cards.len(), 1_000);
    assert!(
        arrival
            .cards
            .iter()
            .all(|card| card.notes.len() == 3 && card.number == card.elsewhere.number)
    );
    let board = arrival.board(&before).unwrap();
    let mut ideas: Vec<_> = board.items().filter(|item| item.list == "ideas").collect();
    ideas.sort_by_key(|item| item.standing());
    // Trello has the last one first here, so that no number says the order.
    let numbers: Vec<i64> = ideas.iter().map(|item| item.number).collect();
    assert!(
        numbers.len() == 250 && numbers.is_sorted_by(|a, b| a > b),
        "{numbers:?}"
    );
}

#[test]
fn past_ten_thousand_cards_a_board_stays_whole_or_does_not_come() {
    let source = large(3, 4_000, 700);
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("three large ones", &source, &arrival, &before);
    assert_eq!(
        arrival.boards.iter().map(|board| board.comes).collect::<Vec<_>>(),
        [true, true, false]
    );
    assert_eq!(arrival.cards.len(), 8_000);
    let left: Vec<(Why, usize)> = arrival.left.iter().map(|left| (left.why, left.count)).collect();
    // Fifty are on a card, and no more than those come of a board with more people than there is room for.
    assert_eq!(left, [(Why::TooManyCards, 4_000), (Why::TooManyPeople, 650)]);
    assert!(arrival.people.len() == 50 && arrival.people.len() < MOST_PEOPLE);
}

#[test]
fn a_card_in_the_answers_of_two_boards_comes_once() {
    let mut source = large(2, 4, 4);
    let twice = source.boards[0].cards[1].clone();
    source.boards[1].cards[2] = brigade_connect::source::SourceCard {
        list: source.boards[1].cards[2].list.clone(),
        ..twice
    };
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("moved meanwhile", &source, &arrival, &before);
    assert_eq!(
        arrival.boards.iter().map(|board| board.cards).collect::<Vec<_>>(),
        [4, 3]
    );
}

#[test]
fn who_does_not_come_along_is_named_on_their_cards() {
    let mut source = large(1, 600, 600);
    for (nth, card) in source.boards[0].cards.iter_mut().enumerate() {
        card.people = vec![format!("6b340009{nth:016x}")];
    }
    let gone = source.boards[0].people.remove(0);
    source.boards[0].cards[1].people.insert(0, gone.id.clone());
    source.boards[0].former.push(gone);
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("very many", &source, &arrival, &before);
    let nobody: Vec<_> = arrival
        .cards
        .iter()
        .filter(|card| card.fields.assignee.is_none())
        .collect();
    let said: usize = arrival
        .left
        .iter()
        .filter(|left| left.why == Why::Unassigned)
        .map(|left| left.count)
        .sum();
    assert!(
        nobody.len() >= 100 && nobody.len() == said,
        "{} {said}",
        nobody.len()
    );
    assert!(
        nobody
            .iter()
            .all(|card| card.elsewhere.people[0].name.starts_with("Person "))
    );
    // The first who comes along has it.
    let number = source.boards[0].cards[1].number;
    let two = arrival.cards.iter().find(|card| card.number == number).unwrap();
    assert_eq!(two.elsewhere.people.len(), 2);
    assert_eq!(two.fields.assignee.as_ref(), Some(&two.elsewhere.people[1].name));
    assert!(
        arrival
            .left
            .iter()
            .any(|left| left.why == Why::Unassigned && left.name == "Person 0" && left.count == 1)
    );
}

#[test]
fn people_past_the_fiftieth_of_a_card_are_counted() {
    let mut source = large(1, 2, 60);
    let all = source.boards[0].people.iter().map(|person| person.id.clone());
    source.boards[0].cards[0].people = all.collect();
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    let card = arrival
        .cards
        .iter()
        .max_by_key(|card| card.elsewhere.people.len())
        .unwrap();
    assert_eq!(card.elsewhere.people.len(), 50);
    let left: Vec<_> = arrival
        .left
        .iter()
        .filter(|left| left.why == Why::TooManyOnCard)
        .collect();
    assert_eq!(
        (left.len(), left[0].card, left[0].count),
        (1, Some(card.number), 10)
    );
}

#[test]
fn two_labels_that_would_be_one_tag_are_told_apart() {
    let long = "Customer escalation from the harbour office in the";
    let mut source = large(1, 5, 5);
    let label = |name: String| brigade_connect::source::Label {
        name,
        colour: "red".to_owned(),
    };
    for (card, names) in [
        (0, vec![format!("{long} north")]),
        (1, vec![format!("{long} south")]),
        (2, vec!["A, B".to_owned(), "A B".to_owned()]),
        (3, vec![format!("{long} NORTH")]),
    ] {
        source.boards[0].cards[card].labels = names.into_iter().map(label).collect();
    }
    source.boards[0].cards[4].labels = Vec::new();
    source.boards[0].cards[4].unknown_labels = 2;
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("labels", &source, &arrival, &before);
    let mut tags: Vec<String> = arrival
        .cards
        .iter()
        .flat_map(|card| card.fields.tags.clone().unwrap_or_default())
        .collect();
    assert!(
        tags.iter()
            .all(|tag| tag.chars().count() <= brigade_board::change::MAX_TAG)
    );
    tags.sort();
    tags.dedup();
    assert_eq!(tags.len(), 4, "{tags:?}");
    let changed = arrival
        .left
        .iter()
        .filter(|left| left.why == Why::ChangedLabel)
        .count();
    assert_eq!(changed, 3, "each but \"A B\": {:?}", arrival.left);
    assert!(
        arrival
            .left
            .iter()
            .any(|left| left.why == Why::MissingLabels && left.count == 2)
    );
}

#[test]
fn a_number_near_the_highest_leaves_room_for_the_cards() {
    let there: There = serde_json::from_value(json!({"items": [[999_999_999, "The last", "todo"]]})).unwrap();
    let before = there.board();
    let arrival = there.arrive(&large(2, 4, 4), &before);
    holds("numbers", &large(2, 4, 4), &arrival, &before);
}

/// What is odd on purpose takes no longer than what is not: the server makes four looks at once and no more.
#[test]
fn a_hostile_board_is_read_in_no_time() {
    let mut source = large(1, 1_000, 50);
    for card in &mut source.boards[0].cards {
        card.title = "BEGIN".repeat(3_276);
        card.text = "-----BEGIN PRIVATE KEY ".repeat(700);
    }
    source.boards[0]
        .lists
        .extend((0..1_000).map(|nth| brigade_connect::source::SourceList {
            id: format!("list{nth}"),
            name: format!("Quay {nth} of {}", nth * 7),
            is_archived: false,
            ..brigade_connect::source::SourceList::default()
        }));
    let there = There::default();
    let before = there.board();
    let from = std::time::Instant::now();
    let arrival = there.arrive(&source, &before);
    println!("{:?}", from.elapsed());
    holds("hostile", &source, &arrival, &before);
}

/// The same labels are the same tags whichever card has them first, and so many that are alike take no time.
#[test]
fn a_labels_tag_does_not_hang_on_the_order_of_the_cards() {
    let label = |name: &str| brigade_connect::source::Label {
        name: name.to_owned(),
        colour: "red".to_owned(),
    };
    let names = ["a,b", "a b", "bug,", "Bug", ",", ",,"];
    let tags_of = |names: &[&str]| {
        let mut source = large(1, names.len(), 2);
        for (card, name) in source.boards[0].cards.iter_mut().zip(names) {
            card.labels = vec![label(name)];
        }
        let there = There::default();
        let before = there.board();
        let arrival = there.arrive(&source, &before);
        holds("order", &source, &arrival, &before);
        let mut tags: Vec<(String, Option<Vec<String>>)> = source.boards[0]
            .cards
            .iter()
            .map(|card| {
                let one = arrival
                    .cards
                    .iter()
                    .find(|one| one.elsewhere.id == card.id)
                    .unwrap();
                (card.labels[0].name.clone(), one.fields.tags.clone())
            })
            .collect();
        tags.sort();
        tags
    };
    let one = tags_of(&names);
    assert_eq!(one, tags_of(&[",,", "Bug", ",", "a b", "bug,", "a,b"]));
    let of = |name: &str| {
        one.iter()
            .find(|(had, _)| had == name)
            .unwrap()
            .1
            .clone()
            .unwrap()
            .join("|")
    };
    assert_eq!(
        [of("a b"), of("Bug"), of(","), of(",,")],
        ["a b", "Bug", "red", "red"]
    );
    assert_eq!([of("a,b"), of("bug,")], ["a b 2", "bug 2"]);

    let mut source = large(1, 2_000, 2);
    for (nth, card) in source.boards[0].cards.iter_mut().enumerate() {
        card.labels = (0..12)
            .map(|at| label(&format!("{} {}", "harbour ".repeat(8), nth * 12 + at)))
            .collect();
    }
    let there = There::default();
    let before = there.board();
    let from = std::time::Instant::now();
    let arrival = there.arrive(&source, &before);
    println!("{:?}", from.elapsed());
    let all: std::collections::BTreeSet<String> = arrival
        .cards
        .iter()
        .flat_map(|card| card.fields.tags.clone().unwrap())
        .collect();
    assert_eq!(all.len(), 24_000);
}

#[test]
fn of_a_card_that_was_moved_while_the_boards_were_read_the_open_one_comes() {
    let mut source = large(2, 4, 2);
    let moved = source.boards[0].cards[0].clone();
    source.boards[0].cards[0].stands = Stands::Away;
    source.boards[1].cards[0] = brigade_connect::source::SourceCard {
        list: source.boards[1].cards[0].list.clone(),
        ..moved
    };
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("moved", &source, &arrival, &before);
    assert_eq!(
        arrival.boards.iter().map(|board| board.cards).collect::<Vec<_>>(),
        [3, 4]
    );
    assert!(!arrival.left.iter().any(|left| left.why == Why::ArchivedCards));
}

#[test]
fn a_number_that_no_board_there_reaches_is_not_taken_over() {
    let mut source = large(1, 4, 2);
    source.boards[0].cards[0].number = 999_999_998;
    let there = There::default();
    let before = there.board();
    let arrival = there.arrive(&source, &before);
    holds("far", &source, &arrival, &before);
    assert_eq!(arrival.board(&before).unwrap().next_number(), 10_002);
}

/// The board with some of the files on it.
fn with<'a>(board: &Board, files: impl Iterator<Item = &'a brigade_board::write::File>) -> Board {
    let mut then = board.clone();
    then.put(files.map(|file| (file.path.as_str(), file.bytes.as_slice())));
    then
}

#[test]
fn an_arrival_that_was_broken_off_anywhere_goes_on_and_brings_nothing_twice() {
    let (source, there, before) = case("ferry-app");
    let all = there.arrive(&source, &before).files(&before).unwrap();
    let whole = with(&before, all.iter());
    let shape = |board: &Board| {
        let mut items: Vec<_> = board
            .items()
            .map(|item| {
                let mut said: Vec<_> = item.comments.iter().map(|one| one.text.clone()).collect();
                said.sort();
                (
                    item.number,
                    item.id.clone(),
                    item.title.clone(),
                    item.list.clone(),
                    said,
                )
            })
            .collect();
        items.sort();
        let mut rows: Vec<_> = board.items().collect();
        rows.sort_by_key(|item| (item.list.clone(), item.standing()));
        (items, rows.iter().map(|item| item.number).collect::<Vec<_>>())
    };
    assert!(there.arrive(&source, &whole).files(&whole).unwrap().is_empty());
    for kept in 0..all.len() {
        let half = with(&before, all[..kept].iter());
        let more = there.arrive(&source, &half).files(&half).unwrap();
        assert_eq!(more.len(), all.len() - kept, "after {kept}");
        let done = with(&half, more.iter());
        assert_eq!(shape(&done), shape(&whole), "after {kept}");
        assert!(there.arrive(&source, &done).files(&done).unwrap().is_empty());
    }
}

/// The server keeps where each list goes as it was shown, and nothing else of what the owner said. That is enough to go on with,
/// also before the lists are on the board.
#[test]
fn where_the_lists_went_is_all_that_an_arrival_goes_on_with() {
    let mut names: Vec<_> = fs::read_dir(directory())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(names.len() > 10);
    for name in names {
        let (source, mut there, before) = case(&name);
        let first = there.arrive(&source, &before);
        let went = first.shown();
        let all = first.files(&before).unwrap();
        let whole = with(&before, all.iter());
        let lists = all.iter().filter(|file| file.path.starts_with("lists/")).count();
        for kept in [0, lists, lists + 1, all.len() / 2, all.len()] {
            let kept = if kept == 0 {
                0
            } else {
                kept.clamp(lists, all.len())
            };
            let half = with(&before, all[..kept].iter());
            there.answers.shown = Some(went.clone());
            let again = there.arrive(&source, &half);
            assert!(again.is_as_shown, "{name} after {kept}");
            assert_eq!(again.shown().goes, went.goes, "{name} after {kept}");
            let done = with(&half, again.files(&half).unwrap().iter());
            assert_eq!(done.lists.current, whole.lists.current, "{name} after {kept}");
            assert_eq!(done.items().count(), whole.items().count(), "{name} after {kept}");
        }
    }
}

/// A board there with one card in each of these lists, whose ids are in the order of the first of each pair.
fn with_lists(lists: &[(&str, &str)]) -> Source {
    let (mut source, ..) = case("ferry-app");
    let board = &mut source.boards[0];
    let (list, card) = (board.lists[0].clone(), board.cards[0].clone());
    let list = |(id, name): &(&str, &str)| brigade_connect::source::SourceList {
        id: (*id).to_owned(),
        name: (*name).to_owned(),
        ..list.clone()
    };
    let cards = lists.iter().zip(100..).map(|((id, _), number)| {
        let mut card = card.clone();
        (card.id, card.number, card.list) = (format!("card{number}"), number, (*id).to_owned());
        card
    });
    board.cards = cards.collect();
    board.lists = lists.iter().map(list).collect();
    source
}

/// The board's lists, each with the numbers in it.
fn in_lists(board: &Board) -> Vec<(String, Vec<i64>)> {
    let lists = board.lists.current.iter().map(|list| {
        let items = board.items().filter(|item| item.list == list.key);
        let mut numbers: Vec<i64> = items.map(|item| item.number).collect();
        numbers.sort_unstable();
        (list.name.clone(), numbers)
    });
    lists.collect()
}

/// A team's own lists, by their names, and its work items: the number and the list.
fn a_team(lists: &[&str], items: &[(i64, &str)]) -> There {
    let named = Board::default().lists.named(lists).unwrap();
    There {
        lists: named.into_iter().map(|list| (list.key, list.name)).collect(),
        items: items
            .iter()
            .map(|(number, list)| (*number, format!("Quay {number}"), (*list).to_owned()))
            .collect(),
        ..There::default()
    }
}

/// What comes when it was shown with `there` as it was, and the team has `then` by now.
fn comes(source: &Source, there: &There, mut then: There) -> (bool, Vec<(String, Vec<i64>)>) {
    then.answers.shown = Some(there.arrive(source, &there.board()).shown());
    let board = then.board();
    let arrival = then.arrive(source, &board);
    let done = with(&board, arrival.files(&board).unwrap().iter());
    // And once more, as after a stop when all of it is there.
    then.answers.shown = Some(arrival.shown());
    let again = then.arrive(source, &done);
    assert!(again.is_as_shown && again.files(&done).unwrap().is_empty());
    // Nor does the server know more after a stop than what it was shown.
    then.answers.shown = Some(there.arrive(source, &there.board()).shown());
    assert!(then.arrive(source, &done).files(&done).unwrap().is_empty());
    (arrival.is_as_shown, in_lists(&done))
}

fn lists_of(all: &[(&str, &[i64])]) -> Vec<(String, Vec<i64>)> {
    let list = |(name, numbers): &(&str, &[i64])| ((*name).to_owned(), numbers.to_vec());
    all.iter().map(list).collect()
}

/// An empty board takes the lists from there in place of its own. The team's first work item, added after the look, changes
/// nothing of that but that the list that it is in stays.
#[test]
fn the_first_work_item_after_the_look_moves_no_card() {
    let theirs = with_lists(&[
        ("a", "Ideas"),
        ("b", "Next up"),
        ("c", "In progress"),
        ("d", "Shipped"),
    ]);
    let empty = There::default();
    let shown: [(&str, &[i64]); 4] = [
        ("Ideas", &[100]),
        ("Next up", &[101]),
        ("In progress", &[102]),
        ("Shipped", &[103]),
    ];
    let (is_as_shown, lists) = comes(&theirs, &empty, There::default());
    assert!(is_as_shown);
    assert_eq!(lists, lists_of(&shown));

    let first = |list: &str| There {
        items: vec![(1, "Quay 1".to_owned(), list.to_owned())],
        ..There::default()
    };
    for (list, name) in [("todo", "Todo"), ("doing", "Doing")] {
        let (is_as_shown, lists) = comes(&theirs, &empty, first(list));
        assert!(is_as_shown);
        assert_eq!(lists, lists_of(&[&[(name, &[1][..])], &shown[..]].concat()));
    }
    // One for finished work stays behind the others.
    let (_, lists) = comes(&theirs, &empty, first("done"));
    assert_eq!(lists, lists_of(&[&shown[..], &[("Done", &[1][..])]].concat()));
    // One of the same name is the one that was shown.
    let theirs = with_lists(&[("a", "Next up"), ("b", "Todo"), ("c", "Done")]);
    let (_, lists) = comes(&theirs, &empty, first("todo"));
    assert_eq!(
        lists,
        lists_of(&[("Next up", &[100]), ("Todo", &[1, 101]), ("Done", &[102])])
    );
    // Whoever changed the board's lists meanwhile has them, beside those that come.
    let theirs = with_lists(&[("a", "Ideas"), ("b", "Done")]);
    let (_, lists) = comes(&theirs, &empty, a_team(&["Wanting", "Done"], &[]));
    assert_eq!(
        lists,
        lists_of(&[("Ideas", &[100]), ("Wanting", &[]), ("Done", &[101])])
    );
}

/// What was said of the lists is in where they go, and nothing works it out again.
#[test]
fn a_list_that_somebody_sent_to_another_one_stays_with_it() {
    let theirs = with_lists(&[("m", "Todo"), ("x", "C#"), ("b", "Bugs")]);
    let ours = ["Todo", "Done", "Bugs", "Later"];
    let mut there = a_team(&ours, &[(1, "bugs")]);
    let goes = Goes::With("x".to_owned());
    there.answers.lists.insert("b".to_owned(), goes);
    let (is_as_shown, lists) = comes(&theirs, &there, a_team(&ours, &[(1, "bugs")]));
    assert!(is_as_shown);
    let shown = lists_of(&[
        ("Todo", &[100]),
        ("C#", &[101, 102]),
        ("Done", &[]),
        ("Bugs", &[1]),
        ("Later", &[]),
    ]);
    assert_eq!(lists, shown);
}

#[test]
fn what_cannot_be_as_it_was_shown_says_so() {
    let theirs = with_lists(&[("a", "Todo"), ("b", "Later on"), ("c", "Done")]);
    let ours = a_team(&["Todo", "Doing", "Done"], &[(1, "todo")]);
    // The list that some of it was to go to is gone. Where some of it is here, it comes back for the rest.
    let less = a_team(&["Doing", "Done"], &[(1, "doing")]);
    let (is_as_shown, lists) = comes(&theirs, &ours, less);
    assert!(!is_as_shown);
    assert!(lists.contains(&("Todo".to_owned(), vec![100])), "{lists:?}");
    // One that is not in it can go.
    let (is_as_shown, _) = comes(&theirs, &ours, a_team(&["Todo", "Done"], &[(1, "todo")]));
    assert!(is_as_shown);
    // There is no room any more for the one that is new.
    let many: Vec<String> = (0..22).map(|nth| format!("Quay {nth}")).collect();
    let mut names = vec!["Todo", "Done"];
    names.extend(many.iter().map(String::as_str));
    let (is_as_shown, _) = comes(&theirs, &ours, a_team(&names, &[(1, "todo")]));
    assert!(!is_as_shown);
}

#[test]
fn a_board_that_was_let_go_is_followed_again_as_the_same_work() {
    let (source, there, before) = case("ferry-app");
    let first = there.arrive(&source, &before);
    let here = with(&before, first.files(&before).unwrap().iter());
    let of = (source.tool, CONNECTION, source.boards[0].id.as_str());
    let gone = let_go(&here, of, read_at()).unwrap();
    assert_eq!(gone.len(), first.cards.len());
    let here = with(&here, gone.iter());
    let stands = |board: &Board, how: &str| {
        let from = board.items().filter_map(|item| item.elsewhere.as_ref());
        from.filter(|from| from.stands == how).count()
    };
    assert_eq!(stands(&here, "let go"), first.cards.len());
    assert!(let_go(&here, of, read_at()).unwrap().is_empty());

    // Another board is looked at: those stay as they are, and it is said how many there are.
    let (mut other, ..) = case("times");
    other.boards[0].id = "cccccccccccccccccccccccc".to_owned();
    for (nth, card) in other.boards[0].cards.iter_mut().enumerate() {
        card.id = format!("cccccccccccccccccccccc{nth:02}");
    }
    let look = there.arrive(&other, &here);
    assert_eq!((look.let_go, look.boards[0].known), (first.cards.len(), 0));

    let again = there.arrive(&source, &here);
    assert_eq!((again.let_go, again.boards[0].known), (0, first.cards.len()));
    let files = again.files(&here).unwrap();
    assert_eq!(files.len(), first.cards.len());
    let here = with(&here, files.iter());
    assert_eq!(stands(&here, "open"), first.cards.len());
    assert_eq!(here.items().count(), before.items().count() + first.cards.len());
}

/// Whoever came along as a person of their own, and is somebody of the team by what the owner says now, is one with them for good:
/// the look says who goes. Of whoever is matched on the first way in there is nothing to say.
#[test]
fn who_came_before_and_is_somebody_of_the_team_now_is_said() {
    let (source, mut there, before) = case("ferry-app");
    let first = there.arrive(&source, &before);
    assert!(first.people.iter().all(|person| person.joins.is_none()));
    let new = first.people.iter().find(|person| !person.here).unwrap();
    let here = with(&before, first.files(&before).unwrap().iter());
    there
        .people
        .insert("00000000000000c9".to_owned(), "noor".to_owned());
    let joins = |there: &There| {
        let look = there.arrive(&source, &here);
        let mut people = look.people.into_iter();
        people.find(|person| person.id == new.id).unwrap().joins
    };
    assert_eq!(joins(&there), None);
    there
        .answers
        .people
        .insert(new.id.clone(), "00000000000000c9".to_owned());
    assert_eq!(joins(&there).as_ref(), Some(&new.name));
    assert!(
        there
            .arrive(&source, &before)
            .people
            .iter()
            .all(|person| person.joins.is_none())
    );
}

#[test]
fn a_connection_has_one_id_for_a_team_and_a_workspace() {
    let tool = brigade_connect::trello::TRELLO;
    let id = connection_of("team", tool, "workspace");
    assert_eq!(id, connection_of("team", tool, "workspace"));
    assert!(brigade_board::change::valid_id(&id));
    assert_ne!(id, connection_of("another", tool, "workspace"));
    assert_ne!(id, connection_of("team", tool, "another"));
}

/// Cards that somebody moved at the tool stand in another order than their numbers: what is broken off keeps that order too.
#[test]
fn an_arrival_that_was_broken_off_keeps_the_order_that_the_cards_have_there() {
    for name in ["ferry-app", "a-team-with-work"] {
        let (mut source, there, before) = case(name);
        source.boards[0].cards.reverse();
        let all = there.arrive(&source, &before).files(&before).unwrap();
        let whole = with(&before, all.iter());
        let rows = |board: &Board| {
            let mut rows: Vec<_> = board.items().collect();
            rows.sort_by_key(|item| (item.list.clone(), item.standing()));
            rows.iter()
                .map(|item| (item.list.clone(), item.number))
                .collect::<Vec<_>>()
        };
        for kept in 0..all.len() {
            let half = with(&before, all[..kept].iter());
            let done = with(&half, there.arrive(&source, &half).files(&half).unwrap().iter());
            assert_eq!(rows(&done), rows(&whole), "{name} after {kept} of {}", all.len());
        }
    }
}

/// A list that is to be new is the one that was made for it, and never another that has its key.
#[test]
fn no_list_takes_what_was_never_its() {
    let empty = There::default();
    // The finished work's list is made under the key that the team's own has.
    let theirs = with_lists(&[("a", "Ideas"), ("d", "Shipped")]);
    let (is_as_shown, lists) = comes(
        &theirs,
        &empty,
        a_team(&["Todo", "Doing", "Done", "Extra"], &[(1, "done")]),
    );
    assert!(is_as_shown);
    let done = lists.iter().find(|(name, _)| name == "Done").unwrap();
    let shipped = lists.iter().find(|(name, _)| name == "Shipped").unwrap();
    assert_eq!((&done.1, &shipped.1), (&vec![1], &vec![101]), "{lists:?}");
    // Two names come to one key.
    let theirs = with_lists(&[("a", "Ideas"), ("c", "C#")]);
    let (is_as_shown, lists) = comes(&theirs, &empty, a_team(&["Todo", "C", "Done"], &[(1, "c")]));
    assert!(is_as_shown);
    let c = lists.iter().find(|(name, _)| name == "C").unwrap();
    assert_eq!(c.1, [1], "{lists:?}");
}

/// Its name's key is another list's by then, so it has a number behind it, and is found again after a stop.
#[test]
fn a_list_that_got_a_number_is_made_once() {
    let theirs = with_lists(&[("a", "Ideas"), ("b", "Doing")]);
    let mut there = There::default();
    there.answers.shown = Some(there.arrive(&theirs, &there.board()).shown());
    let mut random = |out: &mut [u8]| out.fill(9);
    let mut author = Author {
        member: "Kim",
        person: "",
        session: "",
        at: Instant::parse("2026-12-02T09:00:00Z").unwrap(),
        random: &mut random,
    };
    let was = a_team(&["Todo", "Doing", "Done"], &[(1, "doing")]).board();
    let review = was.lists.renamed("doing", "Review").unwrap().unwrap();
    let board = with(&was, [author.rename_list(&was, &review).unwrap()].iter());
    let files = there.arrive(&theirs, &board).files(&board).unwrap();
    let done = with(&board, files.iter());
    let in_list = |name: &str| {
        let lists = in_lists(&done);
        lists.into_iter().find(|(had, _)| had == name).unwrap().1
    };
    assert_eq!((in_list("Review"), in_list("Doing 2")), (vec![1], vec![101]));
    assert!(there.arrive(&theirs, &done).files(&done).unwrap().is_empty());
}

/// What was shown in one list is in one when that has gone.
#[test]
fn two_that_go_to_one_list_stay_together_when_it_is_gone() {
    let theirs = with_lists(&[("a", "Todo"), ("b", "Waiting"), ("c", "Done")]);
    let mut ours = a_team(&["Todo", "Doing", "Done"], &[(1, "doing")]);
    ours.answers
        .lists
        .insert("b".to_owned(), Goes::To("todo".to_owned()));
    let (is_as_shown, lists) = comes(&theirs, &ours, a_team(&["Doing", "Done"], &[(1, "doing")]));
    assert!(!is_as_shown);
    let expected: [(&str, &[i64]); 3] = [("Todo", &[100, 101]), ("Doing", &[1]), ("Done", &[102])];
    assert_eq!(lists, lists_of(&expected));
}

/// One that was to stay there does not come because others that became one left room for it, and does once it holds a card.
#[test]
fn an_empty_list_that_was_to_stay_there_stays() {
    let mut names: Vec<String> = ('a'..='v').map(|letter| format!("{letter} pier")).collect();
    names.extend(["Freight", "Summer", "Done 2024", "Done 2025", "Done 2026"].map(str::to_owned));
    let ids: Vec<String> = (0..names.len()).map(|nth| format!("l{nth:02}")).collect();
    let pairs: Vec<(&str, &str)> = ids
        .iter()
        .zip(&names)
        .map(|(id, name)| (id.as_str(), name.as_str()))
        .collect();
    let full = with_lists(&pairs);
    let mut source = full.clone();
    source.boards[0]
        .cards
        .retain(|card| card.list != "l22" && card.list != "l23");
    let mut there = There::default();
    let board = there.board();
    let look = there.arrive(&source, &board);
    let stays = |arrival: &Arrival| {
        let left = arrival.left.iter().find(|left| left.why == Why::EmptyLists);
        left.map(|left| left.of.clone()).unwrap_or_default()
    };
    assert_eq!(
        (look.lists_then.len(), stays(&look)),
        (23, vec!["Freight".to_owned(), "Summer".to_owned()])
    );
    there.answers.shown = Some(look.shown());
    let comes = there.arrive(&source, &board);
    assert_eq!(
        (&comes.lists_then, stays(&comes)),
        (&look.lists_then, stays(&look))
    );
    let comes = there.arrive(&full, &board);
    assert!(stays(&comes).is_empty() && comes.lists_then.len() <= 24);
}

/// The team's own list that only looks like one with a number behind it takes nothing of what comes.
#[test]
fn a_list_of_the_teams_own_with_a_number_is_left_alone() {
    let theirs = with_lists(&[("a", "Doing"), ("b", "Ideas")]);
    let mut there = a_team(&["Todo", "Doing", "Done", "Ideas 2"], &[(1, "ideas-2")]);
    let before = there.board();
    let look = there.arrive(&theirs, &before);
    there.answers.shown = Some(look.shown());
    let files = look.files(&before).unwrap();
    // The first card is here and the one of Ideas is not, when somebody deletes that list and the server stops.
    let first = files.iter().position(|file| file.path.starts_with("items/"));
    let half = with(&before, files[..=first.unwrap()].iter());
    let mut random = |out: &mut [u8]| out.fill(9);
    let mut author = Author {
        member: "Kim",
        person: "",
        session: "",
        at: Instant::parse("2027-01-03T00:00:00Z").unwrap(),
        random: &mut random,
    };
    let left = half.lists.current.iter().filter(|list| list.name != "Ideas");
    let left: Vec<_> = left.cloned().collect();
    let half = with(&half, [author.set_lists(&half, &left).unwrap()].iter());
    let rest = there.arrive(&theirs, &half).files(&half).unwrap();
    let lists = in_lists(&with(&half, rest.iter()));
    assert!(lists.contains(&("Ideas 2".to_owned(), vec![1])), "{lists:?}");
    assert!(lists.contains(&("Ideas".to_owned(), vec![101])), "{lists:?}");
}

/// To let go of a board and to bring it again is no change of a card, also when the card there is another by then.
#[test]
fn a_board_that_is_brought_again_changes_no_card() {
    let (mut source, there, before) = case("dates-ticks-files");
    let first = there.arrive(&source, &before).files(&before).unwrap();
    let here = with(&before, first.iter());
    let board_there = source.boards[0].id.clone();
    let of = (source.tool, CONNECTION, board_there.as_str());
    let gone = let_go(&here, of, Instant::parse("2027-01-03T09:00:00Z").unwrap()).unwrap();
    let gone = with(&here, gone.iter());
    for card in &mut source.boards[0].cards {
        (card.says_done, card.due) = (!card.says_done, None);
        card.stands = stands(!card.stands.is_open(), card.says_done);
        card.checklists.clear();
    }
    let again = there.arrive(&source, &gone).files(&gone).unwrap();
    assert!(!again.is_empty());
    let again = with(&gone, again.iter());
    let is = |board: &Board| -> Vec<_> {
        let items = board.items();
        items
            .map(|item| {
                (
                    item.id.clone(),
                    item.updated_at,
                    item.history.len(),
                    item.elsewhere.clone().and_then(|from| from.added),
                )
            })
            .collect()
    };
    assert_eq!((is(&gone), is(&again)), (is(&here), is(&here)));
}

struct Random(u64);

impl Random {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(n).unwrap()).unwrap()
    }
}

/// What was shown is what comes, for boards of any lists, and again wherever it is broken off.
#[test]
fn what_was_shown_comes_whatever_the_lists_are() {
    const LONG: &str = "Waiting for somebody to look at the thing that we made last week again";
    const NAMES: [&str; 32] = [
        "Todo",
        "To do",
        "To-do",
        "Doing",
        "In progress",
        "Done",
        "done",
        "Done 2024",
        "Done 2025",
        "Shipped",
        "Review",
        "Ideas",
        "Ideas 2",
        "ideas",
        "C#",
        "C",
        "C++",
        "!!!",
        "???",
        "List",
        "",
        "Next up",
        "Next",
        LONG,
        "Archive",
        "日本",
        "日 本",
        "2024",
        "2025",
        "Later",
        "Q3",
        "Quay W",
    ];
    for seed in 1..600_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let is_big = seed % 5 == 0;
        let ids: Vec<String> = (0..=random.next(if is_big { 34 } else { 8 }))
            .map(|nth| format!("l{nth:02}"))
            .collect();
        let names: Vec<String> = (0..ids.len())
            .map(|nth| match random.next(4) {
                0 => format!("Pier {nth}"),
                _ => NAMES[random.next(NAMES.len())].to_owned(),
            })
            .collect();
        let pairs: Vec<(&str, &str)> = ids
            .iter()
            .map(String::as_str)
            .zip(names.iter().map(String::as_str))
            .collect();
        let mut source = with_lists(&pairs);
        let empty: Vec<&String> = ids.iter().filter(|_| random.next(4) == 0).collect();
        source.boards[0].cards.retain(|card| !empty.contains(&&card.list));
        let mut there = There::default();
        if random.next(2) == 0 {
            let mut ours = vec!["Todo"];
            for _ in 0..random.next(if is_big { 22 } else { 5 }) {
                let more = [ours.as_slice(), &[NAMES[random.next(NAMES.len())]]].concat();
                if Board::default().lists.named(&more).is_ok() {
                    ours = more;
                }
            }
            there = a_team(&ours, &[(1, "todo")]);
        }
        for id in &ids {
            let goes = match random.next(8) {
                0 => Goes::New,
                1 => Goes::With(ids[random.next(ids.len())].clone()),
                _ => continue,
            };
            there.answers.lists.insert(id.clone(), goes);
        }
        let board = there.board();
        let look = there.arrive(&source, &board);
        there.answers.shown = Some(look.shown());
        let comes = there.arrive(&source, &board);
        let goes = |arrival: &Arrival| -> Vec<Option<String>> {
            arrival.lists.iter().map(|list| list.to.clone()).collect()
        };
        assert!(comes.is_as_shown, "{seed}");
        assert_eq!(
            (goes(&comes), &comes.lists_then),
            (goes(&look), &look.lists_then),
            "{seed}"
        );
        let files = look.files(&board).unwrap();
        let whole = in_lists(&with(&board, files.iter()));
        let least = files
            .iter()
            .filter(|file| file.path.starts_with("lists/"))
            .count();
        for kept in [least, files.len().midpoint(least), files.len()] {
            let half = with(&board, files[..kept].iter());
            let rest = there.arrive(&source, &half);
            assert!(rest.is_as_shown, "{seed}, {kept}");
            let done = with(&half, rest.files(&half).unwrap().iter());
            assert_eq!(in_lists(&done), whole, "{seed}, {kept}");
        }
    }
}

/// Several boards are looked at together and come one after the other. What was shown is what is here then: the lists, the numbers
/// and the order of the work in each list.
#[test]
fn boards_that_come_one_after_the_other_are_as_they_were_shown_together() {
    for name in ["a-workspace", "two-of-a-workspace"] {
        let (source, mut there, before) = case(name);
        let shown = there.arrive(&source, &before);
        let together = in_lists(&shown.board(&before).unwrap());
        let mut board = there.board();
        for comes in shown.boards.iter().filter(|board| board.comes) {
            let of = Source {
                boards: source
                    .boards
                    .iter()
                    .filter(|one| one.id == comes.id)
                    .cloned()
                    .collect(),
                ..source.clone()
            };
            there.answers.shown = Some(shown.shown_of(&comes.id));
            there.numbers = Numbered::Anew;
            let arrival = there.arrive(&of, &board);
            assert!(arrival.is_as_shown, "{name}, {}", comes.name);
            board = arrival.board(&board).unwrap();
        }
        assert_eq!(in_lists(&board), together, "{name}");
    }
}
