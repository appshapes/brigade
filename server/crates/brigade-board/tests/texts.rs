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

/// Whoever wrote the text that is shown in another tool is told with the tool, as whoever wrote one that stands beside it is.
#[test]
fn who_wrote_the_one_shown_elsewhere_is_told_with_the_tool() {
    let theirs = json!({"tool": "trello", "by": "5f0000000000000000000a01"});
    let file = |seq: u32, version: &str, more: Value| {
        let second = 10 + seq;
        let mut file = json!({"v": 1, "seq": seq, "at": format!("2026-01-01T00:00:{second}Z"), "item": ITEM});
        file.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let path = format!("items/{ITEM}/{seq:09}-17672256{second}000-{version}.json");
        (path, file.to_string())
    };
    let files = [
        file(
            1,
            "000000ab",
            json!({"by": "dana", "set": {"number": 1, "title": "Mail", "description": "First.", "list": "todo"}}),
        ),
        file(
            2,
            "000000b2",
            json!({"by": "dana", "set": {"description": "Ours.", "over": {"description": ["000000ab"]}}}),
        ),
        file(
            3,
            "000000b3",
            json!({"by": "Mira Lund, on Trello", "theirs": theirs, "set": {"description": "Hers.", "over": {"description": ["000000ab"]}}}),
        ),
    ];
    let board = Board::of(files.iter().map(|(path, file)| (path.as_str(), file.as_bytes())));
    let item = board.whole(board.item(ITEM).unwrap());
    assert_eq!(
        (
            &item["description"],
            item["description_beside"].as_array().unwrap().len()
        ),
        (&json!("Hers."), 1)
    );
    let writer = &item["written"]["description"];
    assert_eq!(
        (&writer["by"], &writer["theirs"]),
        (&json!("Mira Lund, on Trello"), &theirs)
    );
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
            had("Sam's.", "sam", true),
            had("Dana's.", "dana", false)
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

/// Of each text of the description its words, the text its writer had, who kept it, and whether it waits.
fn of_each(board: &Board) -> Vec<Value> {
    let texts = board.texts(TextOf::Description(ITEM)).unwrap();
    let texts = serde_json::to_value(texts).unwrap();
    let told = |one: &Value| json!([one["text"], one["over"], one["kept"]["by"], one["is_beside"]]);
    texts.as_array().unwrap().iter().map(told).collect()
}

#[test]
fn a_kept_text_stays_its_writers_and_each_says_what_its_writer_had() {
    let at_once: [Writes; 4] = [
        ("00000001", 2, "dana", "One.", Some(&[][..])),
        ("00000002", 3, "dana", "Dana's.", Some(&["00000001"][..])),
        ("00000003", 3, "sam", "Sam's.", Some(&["00000001"][..])),
        // The same words again, by which name the settling knows them.
        ("00000004", 4, "sam", "Sam's.", Some(&["00000003"][..])),
    ];
    let with = |more: &[Writes]| {
        let mut all = at_once.to_vec();
        all.extend_from_slice(more);
        board(&all)
    };
    let [none, one] = [Value::Null, json!("00000001")];
    assert_eq!(
        of_each(&with(&[])),
        [
            json!(["One.", none, none, none]),
            json!(["Dana's.", one, none, true]),
            json!(["Sam's.", one, none, none]),
        ]
    );
    let both = &["00000004", "00000002"][..];
    let kept: Writes = ("00000005", 5, "kim", "Dana's.", Some(both));
    let board_of = with(&[kept]);
    assert_eq!(
        of_each(&board_of),
        [
            json!(["One.", none, none, none]),
            json!(["Sam's.", one, none, none]),
            json!(["Dana's.", one, "kim", none]),
        ]
    );
    let texts = board_of.texts(TextOf::Description(ITEM)).unwrap();
    assert!(texts[1].not_kept && !texts[2].not_kept);
    // The app is told of as many as there are to read.
    let whole = board_of.whole(board_of.item(ITEM).unwrap());
    assert_eq!(whole["had"], json!({"description": 3}));
    // What is written over it names the change that kept it.
    let on = with(&[kept, ("00000006", 6, "sam", "Next.", Some(&["00000005"]))]);
    assert_eq!(of_each(&on)[3], json!(["Next.", "00000002", none, none]));
    // Written from both, it is over the one that was shown.
    let made = with(&[("00000005", 5, "kim", "Ours.", Some(both))]);
    assert_eq!(of_each(&made)[3], json!(["Ours.", "00000003", none, none]));
    // Two who each found nothing there, and a Brigade that does not say what it had.
    let first = board(&[
        ("00000001", 2, "dana", "Dana's.", Some(&[])),
        ("00000002", 2, "sam", "Sam's.", Some(&[])),
        ("00000003", 3, "kim", "Kim's.", None),
    ]);
    assert_eq!(
        of_each(&first),
        [
            json!(["Dana's.", none, none, none]),
            json!(["Sam's.", "", none, none]),
            json!(["Kim's.", none, none, none]),
        ]
    );
}

#[test]
fn only_who_had_read_several_chose_between_them() {
    let first: Writes = ("00000001", 2, "dana", "One.", Some(&[]));
    let on_first = Some(&["00000001"][..]);
    let two = [
        first,
        ("00000002", 3, "dana", "Dana's.", on_first),
        ("00000003", 3, "sam", "Sam's.", on_first),
    ];
    let with = |more: &[Writes]| {
        let mut all = two.to_vec();
        all.extend_from_slice(more);
        board(&all)
    };
    let kept = |board: &Board| -> Vec<Value> {
        let texts = serde_json::to_value(board.texts(TextOf::Description(ITEM)).unwrap()).unwrap();
        let told = |one: &Value| json!([one["text"], one["by"], one["kept"]["by"], one["not_kept"]]);
        texts.as_array().unwrap()[1..].iter().map(told).collect()
    };
    let none = Value::Null;
    // The same words by chance, over the one shown: kim wrote them, and nobody chose.
    assert_eq!(
        kept(&with(&[("00000004", 4, "kim", "Dana's.", Some(&["00000003"]))])),
        [
            json!(["Dana's.", "dana", none, none]),
            json!(["Sam's.", "sam", none, none]),
            json!(["Dana's.", "kim", none, none]),
        ]
    );
    // A third came while two were settled: of the two one was chosen, and the third waits.
    let third = with(&[
        ("00000004", 3, "noor", "Noor's.", on_first),
        ("00000005", 4, "kim", "Dana's.", Some(&["00000003", "00000002"])),
    ]);
    assert_eq!(
        kept(&third),
        [
            json!(["Sam's.", "sam", none, true]),
            json!(["Noor's.", "noor", none, none]),
            json!(["Dana's.", "dana", "kim", none]),
        ]
    );
    // Somebody who had an earlier one alone wrote over it, and chose nothing.
    assert_eq!(
        kept(&with(&[(
            "00000004",
            4,
            "dana",
            "Dana's next.",
            Some(&["00000002"])
        )])),
        [
            json!(["Dana's.", "dana", none, none]),
            json!(["Sam's.", "sam", none, none]),
            json!(["Dana's next.", "dana", none, none]),
        ]
    );
    // More at once than stand beside each other: the oldest is out of sight, and nobody chose against it.
    let names: Vec<String> = (2..=11).map(|nth| format!("{nth:08x}")).collect();
    let texts: Vec<String> = (2..=11).map(|nth| format!("Text {nth}")).collect();
    let mut many = vec![first];
    for (name, text) in names.iter().zip(&texts) {
        many.push((name.clone().leak(), 3, "sam", text.clone().leak(), on_first));
    }
    assert!(kept(&board(&many)).iter().all(|one| one[3] == none));
}
