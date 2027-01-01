//! Holds the crate to the Go side's rules: a case is a board's files, acts upon that board, and what
//! `internal/harness/workitem` makes of both (`internal/boardcases` writes them, ADR 0055).
//!
//! When a committed case fails, the two copies of the rules differ: the Go one was changed with its cases
//! (`make board-cases`), and this crate has to follow in the same commit, or the reverse.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

use brigade_board::Board;
use brigade_board::change::Fields;
use brigade_board::lists::{Clash, find};
use brigade_board::marks::MarkFields;
use brigade_board::place::{Misplaced, Spot};
use brigade_board::projects::{Project, ProjectFields, RequirementFields};
use brigade_board::releases::ReleaseFields;
use brigade_board::time::Instant;
use brigade_board::write::{Author, File, Refused, clean_block, clean_line};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Case {
    rule: String,
    #[serde(default)]
    files: Vec<Source>,
    #[serde(default)]
    acts: Vec<Act>,
    #[serde(default)]
    counts: bool,
    #[serde(default)]
    before: usize,
    board: Value,
}

#[derive(Deserialize)]
struct Source {
    path: String,
    #[serde(default)]
    text: String,
    base64: Option<String>,
    fill: Option<Fill>,
    #[serde(default)]
    copies: usize,
}

#[derive(Deserialize)]
struct Fill {
    with: String,
    times: usize,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Act {
    r#do: String,
    by: String,
    by_id: String,
    session: String,
    at: String,
    random: String,
    number: i64,
    item: String,
    set: Option<Fields>,
    set_project: Option<ProjectFields>,
    set_requirement: Option<RequirementFields>,
    set_mark: Option<MarkFields>,
    set_decision: Option<Value>,
    set_release: Option<ReleaseFields>,
    comment: String,
    list: String,
    hidden: bool,
    spot: Where,
    names: Vec<String>,
    drop: Vec<String>,
    name: String,
    text: String,
    fill: Option<Fill>,
    most: usize,
    gives: Value,
}

/// Where a place act puts its work item: the first member that is there says it.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Where {
    top: bool,
    bottom: bool,
    after: String,
    before: String,
    back: String,
}

impl Where {
    fn spot(&self) -> Spot<'_> {
        if !self.back.is_empty() {
            Spot::Back(&self.back)
        } else if self.top {
            Spot::Top
        } else if self.bottom {
            Spot::Bottom
        } else if self.after.is_empty() && self.before.is_empty() {
            Spot::None
        } else {
            Spot::Beside(&self.after, &self.before)
        }
    }
}

fn filled(text: &str, fill: Option<&Fill>) -> String {
    fill.map_or_else(
        || text.to_owned(),
        |fill| text.replace("<fill>", &fill.with.repeat(fill.times)),
    )
}

/// The bytes of a text in base64, padded.
fn base64(text: &str) -> Vec<u8> {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut held, mut bits) = (0_u32, 0);
    for byte in text.bytes().filter(|byte| *byte != b'=') {
        let digit = DIGITS.iter().position(|digit| *digit == byte).expect("base64");
        held = (held << 6 | digit as u32) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

impl Source {
    fn files(&self) -> impl Iterator<Item = (String, Vec<u8>)> {
        let text = filled(&self.text, self.fill.as_ref());
        (1..=self.copies.max(1)).map(move |n| {
            let numbered = |text: &str| {
                text.replace("<n>", &n.to_string())
                    .replace("<n9>", &format!("{n:09}"))
                    .replace("<n16>", &format!("{n:016x}"))
            };
            let content = self
                .base64
                .as_ref()
                .map_or_else(|| numbered(&text).into_bytes(), |raw| base64(raw));
            (numbered(&self.path), content)
        })
    }
}

fn board_of(board: &Board, counts: bool) -> Value {
    let mut out = json!({"skipped": board.skipped(), "next_number": board.next_number()});
    let mut put = |name: &str, value: Value| {
        if ![json!([]), json!(""), json!(0)].contains(&value) {
            out[name] = value;
        }
    };
    if counts {
        put("held", board.items().count().into());
        put("held_requirements", board.requirements().len().into());
        return out;
    }
    put("lists", json!(board.lists.current));
    put("order", json!(board.order));
    put(
        "roadmap",
        board.roadmap().iter().map(|item| item.id.as_str()).collect(),
    );
    put(
        "clashes",
        board.clashes().iter().map(|item| item.id.as_str()).collect(),
    );
    put(
        "finished_list",
        board.finished_list().map_or("", |list| &list.key).into(),
    );
    put("people", board.people.everyone().map(|who| json!(who)).collect());
    put("projects", json!(board.projects()));
    put("requirements", json!(board.requirements()));
    let behind = board.behind();
    let readings = board.requirements().into_iter().filter_map(|one| {
        let reading = board.reading(one, &behind);
        let said = reading.reads != "unsaid" || !reading.coming.is_empty() || !reading.replaced_by.is_empty();
        let mut value = json!(reading);
        value["requirement"] = one.record.id.as_str().into();
        said.then_some(value)
    });
    put("readings", readings.collect());
    let ids = |items: Vec<&brigade_board::item::Item>| {
        items.iter().map(|item| item.id.clone()).collect::<Vec<String>>()
    };
    let contents = board.contents();
    let releases = board.releases().into_iter().map(|one| {
        let mut value = json!(one);
        let planning = board
            .by_number()
            .into_iter()
            .filter(|item| item.releases.contains(&one.record.id));
        let (carried, without) = board.carried(one);
        let id = one.record.id.as_str();
        let with = board.by_number().into_iter();
        let with = with.filter(|item| board.with_roadmap(item).contains(&id));
        let goals = contents.goals(one).into_iter().map(|(above, more, unsaid)| {
            let mut goal = json!({"item": above.id});
            if more > 0 {
                goal["more"] = more.into();
            }
            if unsaid > 0 {
                goal["unsaid"] = unsaid.into();
            }
            goal
        });
        let goals: Vec<Value> = goals.collect();
        if !goals.is_empty() {
            value["goals"] = goals.into();
        }
        for (name, items) in [
            ("planning", planning.collect()),
            ("carried", carried),
            ("without", without),
            ("with", with.collect()),
        ] {
            if !items.is_empty() {
                value[name] = json!(ids(items));
            }
        }
        value
    });
    put("releases", releases.collect());
    let next = |project: &&Project| {
        (
            project.record.id.clone(),
            json!(board.next_label(&project.record.id)),
        )
    };
    let next: serde_json::Map<String, Value> = board.projects().iter().map(next).collect();
    if !next.is_empty() {
        put("next_labels", next.into());
    }
    let changed = board.projects().into_iter().filter_map(|project| {
        let changed = board.changed(project, Instant::NONE);
        (!changed.is_empty()).then(|| (project.record.id.clone(), json!(changed)))
    });
    let changed: serde_json::Map<String, Value> = changed.collect();
    if !changed.is_empty() {
        put("changed", changed.into());
    }
    let finished = board.projects().into_iter().filter_map(|project| {
        let finished = board.finished_since(project, Instant::NONE);
        (!finished.is_empty()).then(|| (project.record.id.clone(), json!(finished)))
    });
    let finished: serde_json::Map<String, Value> = finished.collect();
    if !finished.is_empty() {
        put("finished", finished.into());
    }
    let clashes = board.label_clashes();
    put(
        "label_clashes",
        clashes.iter().map(|one| one.record.id.as_str()).collect(),
    );
    let parts = board.parts();
    let placed = board.items().any(|item| item.place.is_some());
    let cards = board.cards();
    let items = board.by_number().into_iter().map(|item| {
        let mut value = json!(item);
        value["stands"] = board.stands(item).into();
        if let Some(part) = parts.get(item.id.as_str()) {
            value["part"] = (*part).into();
        }
        if board.in_progress(&item.list) {
            value["in_progress"] = true.into();
        }
        let waits = board.waits(item);
        let asks: Vec<usize> = (0..waits.len()).filter(|at| board.asks(&waits[*at])).collect();
        if !waits.is_empty() {
            value["waits"] = json!(waits);
        }
        if !asks.is_empty() {
            value["asks"] = json!(asks);
        }
        let done_by = board.done_by(item);
        if !board.releases().is_empty() && !done_by.is_empty() {
            value["done_by"] = done_by.into();
        }
        let carried_by = board.carried_by(item);
        if !carried_by.is_empty() {
            value["carried_by"] = carried_by.into();
        }
        let with_roadmap = board.with_roadmap(item);
        if !with_roadmap.is_empty() {
            value["with_roadmap"] = with_roadmap.into();
        }
        if board.shipped(item) {
            value["shipped"] = true.into();
        }
        for id in &item.releases {
            value["in_releases"][id] = board.in_release(item, id).into();
        }
        if placed {
            value["standing"] = item.standing().into();
        }
        if let Some(above) = board.roadmap_of(item) {
            value["under"] = above.id.as_str().into();
        }
        if let Some(project) = board.project_of(item) {
            value["in_project"] = project.record.id.as_str().into();
        }
        for one in item.elsewhere.iter().flat_map(|from| &from.links) {
            if let Some(to) = cards.linked_to(&one.link) {
                value["links_to"][&one.link] = to.id.as_str().into();
            }
        }
        value
    });
    put("items", items.collect());
    out
}

fn word(refused: Refused) -> &'static str {
    match refused {
        Refused::Full => "full",
        Refused::NumberTaken => "number_taken",
        Refused::TooLarge => "too_large",
        Refused::Empty => "empty",
        Refused::TooLong => "too_long",
        Refused::SecretShaped => "secret_shaped",
        Refused::OneAtATime => "one_at_a_time",
        Refused::Misplaced(Misplaced::NoRoom) => "no_room",
        Refused::Misplaced(Misplaced::NeighboursGone) => "neighbours_gone",
        Refused::Misplaced(Misplaced::NotItsPlace) => "not_its_place",
    }
}

fn clash(Clash(name): Clash) -> String {
    format!("clash: {name}")
}

impl Act {
    fn answer(&self, board: &Board) -> Value {
        let clean = match self.r#do.as_str() {
            "clean-line" => Some(clean_line as fn(&str, usize) -> _),
            "clean-block" => Some(clean_block as fn(&str, usize) -> _),
            _ => None,
        };
        if let Some(clean) = clean {
            return match clean(&filled(&self.text, self.fill.as_ref()), self.most) {
                Ok(text) => json!({"text": text}),
                Err(refused) => json!({"refused": word(refused)}),
            };
        }
        let (files, refused) = match self.act(board) {
            Ok((files, refused)) => (files, refused.err().map(|refused| word(refused).to_owned())),
            Err(refused) => (Vec::new(), Some(refused)),
        };
        let mut out = json!({});
        if refused.as_deref() == Some("no_room")
            && let Some(item) = board.item(&self.item)
            && let Some(crowded) = board.crowded(item, &self.list, self.spot.spot())
        {
            out["crowded"] = crowded.id.as_str().into();
        }
        if !files.is_empty() {
            let mut files: Vec<(String, String)> = files
                .into_iter()
                .map(|file| {
                    let text = String::from_utf8(file.bytes).expect("UTF-8");
                    let run = self.fill.as_ref().map(|fill| fill.with.repeat(fill.times));
                    let text = run.map_or_else(|| text.clone(), |run| text.replace(&run, "<fill>"));
                    (file.path, text)
                })
                .collect();
            files.sort();
            out["files"] = files
                .iter()
                .map(|(path, text)| json!({"path": path, "text": text}))
                .collect();
        }
        if let Some(refused) = refused {
            out["refused"] = refused.into();
        }
        out
    }

    /// The files the act writes and why it stopped, or the name two lists would answer to.
    fn act(&self, board: &Board) -> Result<(Vec<File>, Result<(), Refused>), String> {
        let bytes: Vec<u8> = (0..self.random.len() / 2)
            .map(|at| u8::from_str_radix(&self.random[2 * at..2 * at + 2], 16).expect("hexadecimal"))
            .collect();
        let mut stream = bytes.iter().cycle();
        let mut who = Author {
            member: &self.by,
            person: &self.by_id,
            session: &self.session,
            at: Instant::parse(&self.at).expect("a time"),
            random: &mut |out| out.fill_with(|| *stream.next().expect("random bytes")),
        };
        let set = || self.set.clone().unwrap_or_default();
        let list = || find(&board.lists.current, &self.list).expect("a list of the board");
        let made = match self.r#do.as_str() {
            "add" => who.add(board, set()),
            "add-numbered" => who.add_numbered(board, self.number, set()),
            "change" => who.change(
                board.item(&self.item).expect("a work item of the board"),
                self.set.clone(),
                &filled(&self.comment, self.fill.as_ref()),
            ),
            "place" => {
                let item = board.item(&self.item).expect("a work item of the board");
                let made = who.place(board, item, &self.list, self.spot.spot());
                return Ok(made.map_or_else(
                    |refused| (Vec::new(), Err(refused)),
                    |file| (file.into_iter().collect(), Ok(())),
                ));
            }
            "set-lists" => {
                let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
                let next = board.lists.named(&names).map_err(clash)?;
                let held = board.dropping(&next, &self.drop);
                if !held.is_empty() {
                    let held: String = held
                        .iter()
                        .map(|held| format!(" {} {}+{}", held.list.key, held.open, held.roadmap))
                        .collect();
                    return Err(format!("list_not_empty:{held}"));
                }
                who.set_lists(board, &next)
            }
            "rename-list" => {
                let renamed = board.lists.renamed(&self.list, &self.name).map_err(clash)?;
                who.rename_list(board, &renamed.expect("a list of the board"))
            }
            "hide-list" => who.hide_list(board, &list().key, self.hidden),
            "set-order" => who.set_order(board, self.names.clone()),
            "repair" => return Ok(who.repair(board)),
            "repair-labels" => return Ok(who.repair_labels(board)),
            "add-project" => who.add_project(board, self.set_project.clone().expect("its fields")),
            "change-project" => who.change_project(
                board.project(&self.item).expect("a project of the board"),
                self.set_project.clone(),
                &filled(&self.comment, self.fill.as_ref()),
            ),
            "add-requirement" => {
                who.add_requirement(board, self.set_requirement.clone().expect("its fields"))
            }
            "change-requirement" => who.change_requirement(
                board.requirement(&self.item).expect("a requirement of the board"),
                self.set_requirement.clone(),
                &filled(&self.comment, self.fill.as_ref()),
            ),
            "mark" if self.set_mark.as_ref().is_some_and(|mark| mark.is == "taken_back") => who.take_back(
                board.requirement(&self.item).expect("a requirement of the board"),
                &self.set_mark.as_ref().expect("a mark").of,
            ),
            "mark" => who.mark(
                board,
                board.requirement(&self.item).expect("a requirement of the board"),
                self.set_mark.clone().expect("a mark"),
                &self.comment,
            ),
            "decide" => {
                let decision = self.set_decision.clone().expect("a decision");
                let decision = serde_json::from_value(decision).expect("its fields");
                who.decide(board, &self.item, decision)
            }
            "add-release" => who.add_release(board, self.set_release.clone().expect("its fields")),
            "change-release" => {
                let release = board.release(&self.item).expect("a release of the board");
                return Ok(who.change_release(release, self.set_release.clone().expect("its fields")));
            }
            "place-requirement" => {
                let one = board.requirement(&self.item).expect("a requirement of the board");
                let placed = board.place_of(Some(one), &one.project, self.spot.spot());
                match placed {
                    Ok(None) => return Ok((Vec::new(), Ok(()))),
                    Err(misplaced) => Err(Refused::Misplaced(misplaced)),
                    Ok(place) => {
                        let set = RequirementFields {
                            place,
                            ..RequirementFields::default()
                        };
                        who.change_requirement(one, Some(set), "")
                    }
                }
            }
            other => panic!("no such act: {other}"),
        };
        Ok(made.map_or_else(|refused| (Vec::new(), Err(refused)), |file| (vec![file], Ok(()))))
    }
}

/// Where two values first differ.
fn difference(at: &str, go: &Value, rust: &Value) -> Option<String> {
    if go == rust {
        return None;
    }
    match (go, rust) {
        (Value::Object(a), Value::Object(b)) => a.keys().chain(b.keys()).find_map(|name| {
            difference(
                &format!("{at}.{name}"),
                a.get(name).unwrap_or(&Value::Null),
                b.get(name).unwrap_or(&Value::Null),
            )
        }),
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(index, (a, b))| difference(&format!("{at}[{index}]"), a, b)),
        _ => {
            let short = |value: &Value| value.to_string().chars().take(300).collect::<String>();
            Some(format!(
                "{at}\n    Go:   {}\n    Rust: {}",
                short(go),
                short(rust)
            ))
        }
    }
}

/// What the crate makes of a case otherwise than Go.
fn differences(text: &str) -> Vec<String> {
    let case: Case = serde_json::from_str(text).expect("a case");
    let files: Vec<(String, Vec<u8>)> = case.files.iter().flat_map(Source::files).collect();
    let board = Board::of(
        files
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
    );
    let mut now = board_of(&board, case.counts);
    if case.before > 0 {
        let before: Vec<(String, Vec<u8>)> =
            case.files[..case.before].iter().flat_map(Source::files).collect();
        let before = before
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()));
        let asked = Board::of(before)
            .questions()
            .map(|before| json!(board.to_say(&before)));
        if let Some(asked) = asked.filter(|asked| *asked != json!([])) {
            now["asked"] = asked;
        }
    }
    let mut found: Vec<String> = difference("board", &case.board, &now).into_iter().collect();
    for (index, act) in case.acts.iter().enumerate() {
        let at = format!("acts[{index}] ({})", act.r#do);
        found.extend(difference(&at, &act.gives, &act.answer(&board)));
    }
    // A server takes the files one at a time and in any order. The boards at a cap would be folded thousands of
    // times over.
    if files.len() < 500 {
        let mut grown = Board::of([]);
        for (path, bytes) in files.iter().rev() {
            let file = (path.as_str(), bytes.as_slice());
            let places = [
                "lists/",
                "roadmap/",
                "people/",
                "items/",
                "projects/",
                "requirements/",
                "releases/",
            ];
            let ours = places.iter().any(|of| path.starts_with(of));
            assert!(
                grown.put([file]).len() <= usize::from(ours),
                "{path} is another's"
            );
            assert!(grown.put([file]).is_empty(), "{path} is known");
        }
        if grown != board {
            found.push("the files taken one at a time, the last first, make another board".to_owned());
        }
    } else {
        // Those arrive in three parts, each with every third file, the last first.
        let mut grown = Board::of([]);
        for part in 0..3 {
            let some = files.iter().rev().skip(part).step_by(3);
            grown.put(some.map(|(path, bytes)| (path.as_str(), bytes.as_slice())));
        }
        if grown != board {
            found.push("the files taken in three parts make another board".to_owned());
        }
    }
    if copies_differ(&files, &board) {
        found.push("a copy of the board and the board it was made of change each other".to_owned());
    }
    found
        .into_iter()
        .map(|difference| format!("{}\n  {difference}", case.rule))
        .collect()
}

/// Whether copies of a board that go on by themselves, at the same time, are other boards than those that never were copies. A copy has the
/// same changes in memory as the board it was made of.
fn copies_differ(files: &[(String, Vec<u8>)], whole: &Board) -> bool {
    fn file((path, bytes): &(String, Vec<u8>)) -> (&str, &[u8]) {
        (path.as_str(), bytes.as_slice())
    }
    let (first, rest) = files.split_at(files.len() / 2);
    let (some, others) = rest.split_at(rest.len() / 2);
    let of = |parts: &[&[(String, Vec<u8>)]]| Board::of(parts.iter().copied().flatten().map(file));
    let half = of(&[first]);
    std::thread::scope(|scope| {
        let goes_on = |with: &'static str| {
            let mut copy = half.clone();
            scope.spawn(move || {
                if with != "others" {
                    copy.put(some.iter().map(file));
                }
                let mut next = copy.clone();
                if with != "some" {
                    next.put(others.iter().rev().map(file));
                }
                next
            })
        };
        let all = [goes_on("some"), goes_on("others"), goes_on("both")];
        let [some_alone, others_alone, both] = all.map(|copy| copy.join().expect("a copy"));
        some_alone != of(&[first, some])
            || others_alone != of(&[first, others])
            || both != *whole
            || half != of(&[first])
    })
}

#[test]
fn the_committed_cases_read_as_go_reads_them() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../internal/harness/workitem/testdata/boards");
    let mut paths: Vec<_> = fs::read_dir(&root)
        .expect("the committed cases")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no case in {}", root.display());
    let found: Vec<String> = paths
        .iter()
        .flat_map(|path| {
            let name = path.file_name().unwrap_or_default().display().to_string();
            differences(&fs::read_to_string(path).expect("a case"))
                .into_iter()
                .map(move |difference| format!("{name}: {difference}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "the Rust rules differ from the Go rules:\n{}",
        found.join("\n")
    );
}

/// `make server-test` writes the file with `brigade-board-cases random`, which prints its seed.
#[test]
#[ignore = "needs the random cases that make server-test writes"]
fn the_random_cases_read_as_go_reads_them() {
    let path = std::env::var_os("BRIGADE_BOARD_CASES").expect("BRIGADE_BOARD_CASES names the file");
    let lines = BufReader::new(fs::File::open(path).expect("the random cases")).lines();
    let lines: Vec<String> = lines.map(|line| line.expect("a line")).collect();
    let read = lines.len();
    let each = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let found: Vec<String> = std::thread::scope(|scope| {
        let parts: Vec<_> = lines
            .chunks(read.div_ceil(each).max(1))
            .map(|part| scope.spawn(|| part.iter().flat_map(|line| differences(line)).collect::<Vec<_>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().expect("a part of the cases"))
            .collect()
    });
    assert!(read > 0, "no random case to read");
    assert!(
        found.is_empty(),
        "the Rust rules differ from the Go rules in {} places of {read} random boards; print one with\n  go run \
         ./cmd/brigade-board-cases random --seed <seed> --only <n>\ncut it down to the rule it shows, and commit it \
         beside the others:\n{}",
        found.len(),
        found[..found.len().min(20)].join("\n")
    );
}

/// The one cap no case holds: 40,000 files for one more rule are too many for the Go side to write in each run.
#[test]
fn a_reader_looks_at_no_more_than_40_000_entries_of_the_work_items() {
    let id = "00000000000000aa";
    let item = format!(
        r#"{{"v":1,"item":"{id}","seq":1,"at":"2026-01-01T00:00:00Z","set":{{"number":1,"title":"t","list":"todo"}}}}"#
    );
    for (strays, read) in [(39_999, 1), (40_000, 0)] {
        let strays: Vec<String> = (0..strays).map(|n| format!("items/!{n:05}")).collect();
        let path = format!("items/{id}/000000001-1767225600000-00000001.json");
        let files = strays.iter().map(|path| (path.as_str(), &b"x"[..]));
        let board = Board::of(files.chain([(path.as_str(), item.as_bytes())]));
        assert_eq!(board.items().count(), read);
        assert_eq!(board.item(id).is_some(), read == 1);
        assert_eq!(board.skipped(), strays.len() + 1 - read);
    }
}
