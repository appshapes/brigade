//! The places of work items that come into a list among those that are here.

use brigade_board::Board;
use brigade_board::place::{InRow, Place};

/// A work item of the list `todo`: its number, and the point it was put at, if it was.
fn put(board: &mut Board, number: i64, at: Option<&str>) {
    let id = id(number);
    let place = at.map_or_else(String::new, |at| {
        format!(r#","place":{{"list":"todo","at":"{at}"}}"#)
    });
    let path = format!("items/{id}/000000001-1767225600000-00000001.json");
    let text = format!(
        r#"{{"v":1,"seq":1,"at":"2026-01-01T00:00:00Z","item":"{id}","set":{{"number":{number},"title":"T","list":"todo"{place}}}}}"#
    );
    board.put([(path.as_str(), text.as_bytes())]);
}

fn id(number: i64) -> String {
    format!("{number:016x}")
}

fn stand(board: &Board) -> Vec<i64> {
    let mut all: Vec<_> = board.items().filter(|item| item.list == "todo").collect();
    all.sort_by_key(|item| item.standing());
    all.iter().map(|item| item.number).collect()
}

/// Brings those of the row that are not here yet.
fn bring(board: &mut Board, row: &[i64], next: i64) {
    let is_here = |number: i64| board.item(&id(number)).is_some();
    let ids: Vec<String> = row.iter().map(|number| id(*number)).collect();
    let of = row.iter().zip(&ids).map(|(number, id)| {
        if is_here(*number) {
            InRow::Here(id)
        } else {
            InRow::New(*number)
        }
    });
    let of: Vec<InRow<'_>> = of.collect();
    let places: Vec<Option<Place>> = board.places_among("todo", &of, next);
    for ((number, one), place) in row.iter().zip(&of).zip(places) {
        match one {
            InRow::Here(_) => assert_eq!(place, None),
            InRow::New(_) => put(board, *number, place.as_ref().map(|place| place.at.as_str())),
        }
    }
}

/// Whichever of them came before it broke off, and as often as it does, the rest comes where it was shown.
#[test]
fn a_row_that_is_broken_off_keeps_its_order() {
    let mut random = 7_u64;
    let mut below = |most: usize| {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((random >> 33) % most as u64).unwrap()
    };
    for _ in 0..400 {
        let had: Vec<i64> = (1..=i64::try_from(below(4)).unwrap()).collect();
        let mut row: Vec<i64> = (10..10 + i64::try_from(1 + below(40)).unwrap()).collect();
        for at in (1..row.len()).rev() {
            row.swap(at, below(at + 1));
        }
        let next = 60;
        let mut whole = Board::of([]);
        had.iter().for_each(|number| put(&mut whole, *number, None));
        let mut broken = whole.clone();
        bring(&mut whole, &row, next);
        assert_eq!(stand(&whole), [had.clone(), row.clone()].concat());
        for _ in 0..4 {
            // A pass that comes to some of them alone: each at the place that it was given among all.
            let mut pass = broken.clone();
            bring(&mut pass, &row, next);
            for number in &row {
                let is_missing = broken.item(&id(*number)).is_none();
                if is_missing && below(3) == 0 {
                    let place = pass.item(&id(*number)).unwrap().place.clone();
                    put(
                        &mut broken,
                        *number,
                        place.as_ref().map(|place| place.at.as_str()),
                    );
                }
            }
        }
        bring(&mut broken, &row, next);
        assert_eq!(stand(&broken), stand(&whole));
    }
}

/// What somebody of the team moved or added meanwhile stays where they put it, and the rest comes beside its neighbours.
#[test]
fn what_people_did_in_the_list_meanwhile_stays() {
    let mut board = Board::of([]);
    put(&mut board, 1, None);
    bring(&mut board, &[30, 20], 60);
    // 20 goes to the top by hand, and a new one is added.
    let top = board
        .placed(
            board.item(&id(20)).unwrap(),
            "todo",
            brigade_board::place::Spot::Top,
        )
        .unwrap()
        .unwrap();
    let mut moved = Board::of([]);
    put(&mut moved, 1, None);
    put(&mut moved, 20, Some(&top.at));
    put(
        &mut moved,
        30,
        board
            .item(&id(30))
            .unwrap()
            .place
            .as_ref()
            .map(|place| place.at.as_str()),
    );
    put(&mut moved, 61, None);
    assert_eq!(stand(&moved), [20, 1, 30, 61]);
    bring(&mut moved, &[40, 30, 25, 20, 15, 12], 61);
    assert_eq!(stand(&moved), [20, 15, 12, 1, 40, 30, 25, 61]);
}

/// Many that come between two, which stand as near to one another as two can.
#[test]
fn there_is_room_for_many_in_one_gap() {
    let mut board = Board::of([]);
    put(&mut board, 5001, Some("500000000000"));
    put(&mut board, 5002, Some("500000000001"));
    let row: Vec<i64> = [5001].into_iter().chain((1..=5000).rev()).chain([5002]).collect();
    bring(&mut board, &row, 5003);
    assert_eq!(stand(&board), row);
}
