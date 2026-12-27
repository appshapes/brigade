//! Holds taking back to its plain meaning: it is as if the answer had never been given. So each shared board on which an
//! answer is taken back is held against the same board without the files of what was taken back, of what goes with it, and
//! of the take-backs. Go holds its half to it in `marks_test.go`, on these boards and on histories of three machines.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use brigade_board::Board;
use brigade_board::marks::Cause;
use serde_json::{Value, json};

type Files = BTreeMap<String, String>;

/// One answer as its file says it.
struct Said {
    path: String,
    file: Value,
}

impl Said {
    fn is(&self) -> &str {
        self.file["mark"]["is"].as_str().unwrap_or_default()
    }

    fn of(&self) -> &str {
        self.file["mark"]["of"].as_str().unwrap_or_default()
    }

    fn lines(&self, name: &str) -> Vec<&str> {
        let lines = self.file["mark"]["considered"][name].as_array();
        lines.into_iter().flatten().filter_map(Value::as_str).collect()
    }
}

/// What was said of the requirement, by its version.
fn said_in(files: &Files, requirement: &str) -> BTreeMap<String, Said> {
    let of = format!("requirements/{requirement}/");
    let read = files.iter().filter(|(path, _)| path.starts_with(&of));
    let read = read.filter_map(|(path, text)| {
        let file: Value = serde_json::from_str(text).ok()?;
        let version = path.strip_suffix(".json")?.rsplit('-').next()?.to_owned();
        let path = path.clone();
        file["mark"].is_object().then_some((version, Said { path, file }))
    });
    read.collect()
}

/// Every answer that the writer of that one had, by what each names.
fn had(all: &BTreeMap<String, Said>, version: &str) -> BTreeSet<String> {
    let (mut had, mut next) = (BTreeSet::new(), vec![version.to_owned()]);
    while let Some(version) = next.pop() {
        for named in all[&version].lines("answers") {
            if all.contains_key(named) && had.insert(named.to_owned()) {
                next.push(named.to_owned());
            }
        }
    }
    had
}

/// The files as if some answers had never been written: theirs are not there, and whoever named one names what that one
/// named.
fn never_said(files: &Files, all: &BTreeMap<String, Said>, out: &BTreeSet<&str>) -> Files {
    let mut files = files.clone();
    for (version, one) in all {
        if out.contains(version.as_str()) {
            files.remove(&one.path);
            continue;
        }
        let mut file = one.file.clone();
        if file["mark"]["considered"].is_object() {
            let (mut names, mut seen) = (Vec::new(), BTreeSet::new());
            let mut next = one.lines("answers");
            while let Some(named) = next.pop() {
                if !seen.insert(named) {
                    continue;
                }
                match all.get(named).filter(|_| out.contains(named)) {
                    Some(gone) => next.extend(gone.lines("answers")),
                    None => names.push(named),
                }
            }
            file["mark"]["considered"]["answers"] = json!(names);
        }
        files.insert(one.path.clone(), file.to_string());
    }
    files
}

/// How the requirement reads, and what is asked of it, each with whether it is that of the cause given.
fn asked<T>(files: &Files, requirement: &str, of: impl Fn(&str, &[Cause<'_>]) -> T) -> T {
    let board = Board::of(files.iter().map(|(path, text)| (path.as_str(), text.as_bytes())));
    let behind = board.behind();
    let one = board.requirement(requirement).expect("the requirement");
    let reading = board.reading(one, &behind);
    let after = reading.doubt.as_ref().map(|doubt| doubt.after.as_slice());
    of(reading.reads, after.unwrap_or_default())
}

/// The questions in a word each; a release that came out is one, whichever of its items somebody had not.
fn questions(files: &Files, requirement: &str) -> BTreeSet<String> {
    let one = |cause: &Cause<'_>| match cause.cause {
        "released" => format!("released {}", cause.release),
        _ => cause.asked(),
    };
    asked(files, requirement, |_, after| after.iter().map(one).collect())
}

/// What is wrong with the requirement, held to that meaning.
///
/// The two boards rightly differ in one thing. An answer that a mark is still so, whose writer took for good what counts
/// for nothing and had not heard so, answered only what they were asked. Without it, too, the board shows what nobody is
/// asked for its sake: whatever is asked there and not here, one of these was asked; and whatever is asked here is asked
/// there, or on the board with one of these alone, which had the work as it stood when it was written.
fn wrong(files: &Files, requirement: &str) -> Vec<String> {
    let all = said_in(files, requirement);
    let named =
        |one: &Said| one.is() == "taken_back" && all.get(one.of()).is_some_and(|of| of.is() != "taken_back");
    let taken: BTreeSet<&str> = all.values().filter(|one| named(one)).map(Said::of).collect();
    let gone: BTreeSet<&str> = all
        .iter()
        .filter(|(version, one)| {
            let over = one.is() == "same" && taken.contains(one.of());
            one.is() == "taken_back" || over || taken.contains(version.as_str())
        })
        .map(|(version, _)| version.as_str())
        .collect();
    let unheard: BTreeSet<&str> = all
        .iter()
        .filter(|(version, one)| one.is() == "same" && !gone.contains(version.as_str()))
        .filter(|(version, _)| {
            let had = had(&all, version);
            let told: BTreeSet<&str> = had
                .iter()
                .filter(|by| all[*by].is() == "taken_back")
                .map(|by| all[by].of())
                .collect();
            had.iter().any(|before| {
                let one = &all[before];
                let heard = told.contains(before.as_str()) || one.is() == "same" && told.contains(one.of());
                gone.contains(before.as_str()) && one.is() != "taken_back" && !heard
            })
        })
        .map(|(version, _)| version.as_str())
        .collect();

    let mut wrong = Vec::new();
    let out: BTreeSet<&str> = gone.union(&unheard).copied().collect();
    let without = never_said(files, &all, &out);
    let reads = |files: &Files| asked(files, requirement, |reads, _| reads.to_owned());
    if reads(files) != reads(&without) {
        wrong.push(format!(
            "reads {}, and {} where it was never said",
            reads(files),
            reads(&without)
        ));
    }
    let now = questions(files, requirement);
    let lines: Vec<&str> = unheard
        .iter()
        .flat_map(|version| all[*version].lines("asked"))
        .collect();
    wrong.extend(asked(&without, requirement, |_, after| {
        let silent = after.iter().filter(|cause| {
            let short = format!("released {}", cause.release);
            !now.contains(&cause.asked()) && !(cause.cause == "released" && now.contains(&short))
        });
        let silent = silent.filter(|cause| !lines.iter().any(|line| cause.answered_by(line)));
        let silent = silent.map(|cause| format!("nobody was asked {:?}, and it is not asked", cause.asked()));
        silent.collect::<Vec<_>>()
    }));
    let mut may = questions(&without, requirement);
    for only in &unheard {
        let out: BTreeSet<&str> = out.iter().copied().filter(|one| one != only).collect();
        may.extend(questions(&never_said(files, &all, &out), requirement));
    }
    let more = now.difference(&may);
    wrong.extend(more.map(|cause| format!("{cause:?} is asked, and nobody who counts can say why")));
    wrong
}

#[test]
fn an_answer_that_was_taken_back_was_never_given() {
    let boards =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../internal/harness/workitem/testdata/boards");
    let (mut held, mut found) = (0, Vec::new());
    for entry in fs::read_dir(boards).expect("the shared boards") {
        let path = entry.expect("a file").path();
        let text = fs::read_to_string(&path).expect("a board");
        if !text.contains("taken_back") {
            continue;
        }
        let case: Value = serde_json::from_str(&text).expect("a case");
        let files = case["files"].as_array().expect("its files").iter();
        let files: Files = files
            .map(|file| {
                let of = |name: &str| file[name].as_str().unwrap_or_default().to_owned();
                (of("path"), of("text"))
            })
            .collect();
        let board = Board::of(files.iter().map(|(path, text)| (path.as_str(), text.as_bytes())));
        for one in board.requirements() {
            held += 1;
            let wrong = wrong(&files, &one.record.id).into_iter();
            found.extend(wrong.map(|wrong| format!("{} {}: {wrong}", path.display(), one.label)));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    assert!(held >= 26, "only {held} requirements were held to it");
}
