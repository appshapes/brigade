//! What a text has been: every wording that a field had, by whom and when, and which of two that stood beside each other
//! was not kept (work item 719).

use brigade_board::Board;
use brigade_board::board::TextOf;
use serde_json::{Value, json};

const ITEM: &str = "00000000000000b1";

/// A change that sets the description: its version, its sequence, who made it, its text and the versions it names, or
/// none, as a Brigade from before writes it.
type Writes = (
    &'static str,
    u32,
    &'static str,
    &'static str,
    Option<&'static [&'static str]>,
);

/// A board with one work item, and what was written of its description.
fn board(changes: &[Writes]) -> Board {
    let mut files = vec![
        (
            "lists/000000001-1767225601000-000000aa.json".to_owned(),
            json!({"v": 1, "seq": 1, "at": "2026-01-01T00:00:01Z", "lists": [{"key": "todo", "name": "Todo"}]}),
        ),
        (
            format!("items/{ITEM}/000000001-1767225602000-000000ab.json"),
            json!({"v": 1, "seq": 1, "at": "2026-01-01T00:00:02Z", "item": ITEM, "by": "dana", "set": {"number": 1, "title": "Mail", "list": "todo"}}),
        ),
    ];
    for (at, (version, seq, by, text, named)) in changes.iter().enumerate() {
        let second = 10 + at;
        let mut set = json!({"description": text});
        if let Some(named) = named {
            set["over"] = json!({"description": named});
        }
        files.push((
            format!("items/{ITEM}/{seq:09}-17672256{second}000-{version}.json"),
            json!({"v": 1, "seq": seq, "at": format!("2026-01-01T00:00:{second}Z"), "item": ITEM, "by": by, "set": set}),
        ));
    }
    let files: Vec<(String, String)> = files
        .into_iter()
        .map(|(path, file)| (path, file.to_string()))
        .collect();
    Board::of(files.iter().map(|(path, file)| (path.as_str(), file.as_bytes())))
}

/// Each text with who wrote it, and whether it was not kept.
fn told(board: &Board) -> Vec<(String, String, bool)> {
    let texts = board.texts(TextOf::Description(ITEM)).unwrap();
    texts
        .into_iter()
        .map(|one| (one.text.text, one.text.by, one.not_kept))
        .collect()
}

fn had(text: &str, by: &str, not_kept: bool) -> (String, String, bool) {
    (text.to_owned(), by.to_owned(), not_kept)
}

#[test]
fn every_wording_is_there_with_who_wrote_it() {
    let board = board(&[
        ("00000001", 2, "dana", "One.", Some(&[])),
        ("00000002", 3, "sam", "Two.", Some(&["00000001"])),
        // The same words again are no other text.
        ("00000003", 4, "kim", "Two.", Some(&["00000002"])),
        ("00000004", 5, "kim", "", Some(&["00000003"])),
    ]);
    assert_eq!(
        told(&board),
        [
            had("One.", "dana", false),
            had("Two.", "sam", false),
            had("", "kim", false)
        ]
    );
    let whole = board.whole(board.item(ITEM).unwrap());
    assert_eq!(whole["had"], json!({"description": 3}));
    assert_eq!(whole["written"], Value::Null);
    assert_eq!(board.texts(TextOf::Title(ITEM)).unwrap().len(), 1);
    assert_eq!(board.texts(TextOf::Title("00000000000000ff")), None);
    assert_eq!(board.texts(TextOf::ProjectText(ITEM)), None);
}

#[test]
fn the_one_that_was_not_kept_says_so() {
    let at_once: [Writes; 3] = [
        ("00000001", 2, "dana", "One.", Some(&[][..])),
        ("00000002", 3, "dana", "Dana's.", Some(&["00000001"][..])),
        ("00000003", 3, "sam", "Sam's.", Some(&["00000001"][..])),
    ];
    let both = &["00000002", "00000003"][..];
    let with = |more: &[Writes]| {
        let mut all = at_once.to_vec();
        all.extend_from_slice(more);
        board(&all)
    };
    // While both stand, nobody has chosen, and the app is told who wrote the one shown.
    let open = with(&[]);
    assert_eq!(
        told(&open),
        [
            had("One.", "dana", false),
            had("Dana's.", "dana", false),
            had("Sam's.", "sam", false)
        ]
    );
    let whole = open.whole(open.item(ITEM).unwrap());
    assert_eq!(
        whole["written"]["description"],
        json!({"at": "2026-01-01T00:00:12Z", "by": "sam"})
    );
    // The one shown is kept: that writes no other text.
    let first = had("One.", "dana", false);
    let kept = told(&with(&[("00000004", 4, "kim", "Sam's.", Some(both))]));
    assert_eq!(
        kept,
        [
            first.clone(),
            had("Dana's.", "dana", true),
            had("Sam's.", "sam", false)
        ]
    );
    // The other one is kept.
    let other = told(&with(&[("00000004", 4, "kim", "Dana's.", Some(both))]));
    assert_eq!(
        other,
        [
            first.clone(),
            had("Dana's.", "dana", false),
            had("Sam's.", "sam", true),
            had("Dana's.", "kim", false)
        ]
    );
    // One is written from both.
    let new = told(&with(&[("00000004", 4, "kim", "Ours.", Some(both))]));
    assert_eq!(
        new,
        [
            first.clone(),
            had("Dana's.", "dana", true),
            had("Sam's.", "sam", true),
            had("Ours.", "kim", false)
        ]
    );
    // Written over the one shown alone: the other stands there still, and nobody chose.
    let over = told(&with(&[("00000004", 4, "kim", "Kim's.", Some(&["00000003"]))]));
    assert_eq!(
        over,
        [
            first.clone(),
            had("Dana's.", "dana", false),
            had("Sam's.", "sam", false),
            had("Kim's.", "kim", false)
        ]
    );
    // A Brigade from before says nothing of what it writes over, and takes the other away unseen.
    let old = told(&with(&[("00000004", 4, "kim", "Kim's.", None)]));
    assert_eq!(
        old,
        [
            first,
            had("Dana's.", "dana", true),
            had("Sam's.", "sam", false),
            had("Kim's.", "kim", false)
        ]
    );
}
