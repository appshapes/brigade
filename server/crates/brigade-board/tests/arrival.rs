//! A board's files that arrive in any order, one at a time or some at a time, near the caps of a reader: they end as
//! the board that all of them at once make. A server gets them so from its members' machines.
//!
//! The committed cases hold what a board is, and take their small ones a file at a time too (`cases.rs`). What an
//! arrival can do only near a cap is here: a file that comes late pushes another one past it.

use brigade_board::Board;

/// Numbers that are the same in every run.
struct Choices(u64);

impl Choices {
    fn number(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn shuffle<T>(&mut self, list: &mut [T]) {
        for at in (1..list.len()).rev() {
            let other = (self.number() % (at as u64 + 1)) as usize;
            list.swap(at, other);
        }
    }
}

type Files = Vec<(String, String)>;

/// The board of the files, `batch` at a time.
fn arrived(files: &Files, batch: usize) -> Board {
    let mut board = Board::of([]);
    for some in files.chunks(batch) {
        board.put(
            some.iter()
                .map(|(path, content)| (path.as_str(), content.as_bytes())),
        );
    }
    board
}

/// 2,300 changes and up to 2,500 entries that are none in each of the three places, where a reader takes the first
/// 2,000 changes among the first 4,000 entries. Every ninth change is of a shape no reader knows.
#[test]
fn changes_near_the_cap_make_one_board_in_any_order() {
    for seed in 1..=2 {
        let mut choices = Choices(seed * 7919);
        let mut files = Files::new();
        for directory in ["lists", "roadmap", "items/00000000000000aa"] {
            for n in 0..2300_u64 {
                let says = match directory {
                    "lists" => format!(r#""rename":{{"key":"todo","name":"N{n}"}}"#),
                    "roadmap" => format!(r#""order":["{n:016x}"]"#),
                    _ => format!(
                        r#""item":"00000000000000aa","set":{{"number":{},"title":"T{n}","list":"todo"}},"comment":"c{n}""#,
                        n + 1
                    ),
                };
                let shape = if choices.number().is_multiple_of(9) { 2 } else { 1 };
                let (place, seq) = (choices.number() % 5000, 1 + choices.number() % 5000);
                files.push((
                    format!("{directory}/{place:09}-1767225600000-{n:08x}.json"),
                    format!(r#"{{"v":{shape},"seq":{seq},"at":"2026-01-01T00:00:00Z",{says}}}"#),
                ));
            }
            for n in 0..choices.number() % 2500 {
                let place = choices.number() % 5000;
                files.push((format!("{directory}/{place:09}x{n}"), "{}".to_owned()));
            }
        }
        let whole = arrived(&files, usize::MAX);
        assert!(whole.items().count() == 1 && whole.skipped() > 0);
        for batch in [1, 7, 500] {
            choices.shuffle(&mut files);
            assert!(arrived(&files, batch) == whole, "seed {seed}, {batch} at a time");
        }
    }
}

/// More work items than a reader takes. Some have no title until their second file.
#[test]
fn work_items_near_the_cap_make_one_board_in_any_order() {
    let mut choices = Choices(4242);
    let mut files = Files::new();
    for n in 1..=20_300_u64 {
        let id = format!("{:016x}", choices.number());
        let mut change = |seq: u64, set: String| {
            files.push((
                format!("items/{id}/{seq:09}-1767225600000-00000001.json"),
                format!(r#"{{"v":1,"item":"{id}","seq":{seq},"at":"2026-01-01T00:00:00Z","set":{{{set}}}}}"#),
            ));
        };
        let title = if n % 50 == 0 { "" } else { "t" };
        change(1, format!(r#""number":{n},"title":"{title}","list":"todo""#));
        if n % 50 == 0 {
            change(2, r#""title":"later""#.to_owned());
        }
    }
    for n in 0..300 {
        files.push((
            format!("items/{:x}stray{n}", choices.number() % 16),
            "x".to_owned(),
        ));
    }
    let whole = arrived(&files, usize::MAX);
    assert_eq!(whole.items().count(), 20_000);
    for batch in [1, 333] {
        choices.shuffle(&mut files);
        assert!(arrived(&files, batch) == whole, "{batch} at a time");
    }
}
