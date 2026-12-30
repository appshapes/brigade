//! What `Board::put` gives back, and entries that are no work item near the cap of `items/`: neither shows in what a
//! board is, so no case can hold it.

use brigade_board::Board;

const CHANGE: &str =
    r#"{"v":1,"seq":1,"at":"2026-01-01T00:00:00Z","item":"ID","set":{"number":1,"title":"T","list":"todo"}}"#;

fn item(n: usize) -> (String, String) {
    let id = format!("{n:016x}");
    (
        format!("items/{id}/000000001-1767225600000-00000001.json"),
        CHANGE.replace("ID", &id),
    )
}

fn put(board: &mut Board, files: &[(String, String)]) -> Vec<String> {
    let new = board.put(files.iter().map(|(path, text)| (path.as_str(), text.as_bytes())));
    new.into_iter().map(str::to_owned).collect()
}

#[test]
fn put_gives_back_the_paths_that_are_new() {
    let mut board = Board::of([]);
    let stray = ("lists/x".to_owned(), String::new());
    let files = [item(1), stray, ("elsewhere/x".to_owned(), String::new())];
    assert_eq!(put(&mut board, &files), [files[0].0.clone(), files[1].0.clone()]);
    assert_eq!(put(&mut board, &[item(2), item(1)]), [item(2).0]);
}

/// Entries that are no work item count among the 40,000 a reader looks at, also when they come alone.
#[test]
fn strays_that_come_alone_push_work_items_past_the_cap() {
    let strays: Vec<_> = (0..39_998)
        .map(|n| (format!("items/!{n:05}"), String::new()))
        .collect();
    let items: Vec<_> = (0..5).map(item).collect();
    let mut board = Board::of([]);
    put(&mut board, &items);
    put(&mut board, &strays[..39_997]);
    assert_eq!(board.items().count(), 3);
    put(&mut board, &strays[39_997..]);
    assert_eq!(board.items().count(), 2);
}

/// A decision on one work item changes how one on another reads, and the other has no change of its own then. That shows in the board it was
/// made on alone, and in no copy.
#[test]
fn what_is_decided_elsewhere_shows_in_no_copy() {
    let decision = |n: usize, seq: usize, replaces: &str| {
        let id = format!("{n:016x}");
        (
            format!("items/{id}/{seq:09}-1767225600000-0000000{seq}.json"),
            format!(
                r#"{{"v":1,"item":"{id}","seq":{seq},"at":"2026-01-01T00:00:0{seq}Z","by":"dana@example.com","decision":{{"question":"Which colour?","options":[{{"text":"colour {seq}","chosen":true}}],"given_by":"dana@example.com"{replaces}}}}}"#
            ),
        )
    };
    let first = [item(1), item(2), decision(1, 2, "")];
    let replaces = r#","replaces":[{"in":"items/0000000000000001","version":"00000002"}]"#;
    let then = [decision(2, 3, replaces)];
    let on_first = |board: &Board| board.item("0000000000000001").unwrap().clone();

    let mut before = Board::of([]);
    put(&mut before, &first);
    let mut after = before.clone();
    put(&mut after, &then);
    let mut never_a_copy = Board::of([]);
    put(&mut never_a_copy, &first);
    assert_eq!(on_first(&before), on_first(&never_a_copy));
    put(&mut never_a_copy, &then);
    assert_eq!(on_first(&after), on_first(&never_a_copy));
    assert_ne!(on_first(&after), on_first(&before));
}
