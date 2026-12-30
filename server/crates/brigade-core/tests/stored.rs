//! The stored form of every record and of the state, as a released server wrote it (work item 385).
//!
//! `server/testdata/stored/<version>/entries.jsonl` is the log of a released server opened, one entry to a
//! line, and `data/snapshots` beside it holds its snapshots: the state as JSON under one header line. Every
//! data directory an operator has is made of these. A member added to a record or to the state without a
//! default makes this build refuse them, and here that is a test that fails with the member's name, where it
//! would otherwise be a server that does not start. `brigade-server`'s `tests/stored.rs` holds that the
//! lines are what the release's sealed log holds, and starts this build on the directory.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use brigade_core::State;
use brigade_core::record::{Entry, Event};
use serde_json::Value;

/// The first release whose stored form is kept. It is never taken away: a directory that release wrote is
/// somebody's until they say otherwise.
const FIRST_KEPT: &str = "0.9.0";

/// The released versions whose stored form this build is held to: every directory kept, which a release
/// adds its own to.
fn releases() -> Vec<String> {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/stored");
    let mut releases: Vec<String> = std::fs::read_dir(kept)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    releases.sort();
    assert!(
        releases.iter().any(|release| release == FIRST_KEPT),
        "{releases:?}"
    );
    releases
}

/// A version as three numbers, so that 0.10.0 comes after 0.9.0. A pre-release counts as the release it is for.
fn numbers(version: &str) -> Vec<u32> {
    let release = version.split('-').next().unwrap();
    release.split('.').map(|part| part.parse().unwrap()).collect()
}

/// The kinds of record that no kept release's log ever holds: the two of a recorded move hold a move ticket
/// whole, which is the shape of a join secret, and no file of the repository holds one. `record.rs` has
/// their bytes, written by hand.
const HELD_BY_NO_RELEASE: [&str; 2] = ["team.move_cleared", "team.move_recorded"];

/// The kinds of record that are new, each with the last release that does not have it: `("team.set", "0.74.0")`.
/// Until the directory of a later release is kept, no log has to hold the kind; from then on one has to. So
/// nobody takes an entry off for a release to be cut, and one that a kept log holds may go at any time.
const NEW_AFTER: [(&str, &str); 2] = [("team.owner_set", "0.75.0"), ("team.owners_seen", "0.75.0")];

fn kept(release: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/stored")
        .join(release)
}

/// Every kind of record this build knows, by the name the log gives it. The list is the build's own and
/// nothing here keeps it in step: it is what the reader says it expects when it meets a kind it does not
/// know, so a kind added to [`Event`] is in it from the moment it compiles.
fn every_kind() -> BTreeSet<String> {
    let refusal = serde_json::from_str::<Event>(r#"{"kind":"no.such.kind"}"#)
        .expect_err("no record is of that kind")
        .to_string();
    let (_, expected) = refusal
        .split_once("expected one of ")
        .expect("the refusal of an unknown kind names the kinds there are");
    let kinds: BTreeSet<String> = expected
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    assert!(kinds.len() >= 20 && kinds.contains("session.opened"), "{refusal}");
    kinds
}

/// The kinds a line of a log names, read as JSON and not as records: what the line holds, whether or not
/// this build reads it.
fn kinds_in(line: &str) -> Vec<String> {
    let entry: Value = serde_json::from_str(line).expect("a line of a kept log is JSON");
    entry["records"]
        .as_array()
        .expect("an entry has records")
        .iter()
        .map(|record| {
            record["kind"]
                .as_str()
                .expect("a record names its kind")
                .to_owned()
        })
        .collect()
}

/// Every entry a release wrote is read by this build, and this build writes it as the release did, byte
/// for byte: no member is missing that this build asks for, and none is added that it always writes.
#[test]
fn every_entry_a_release_wrote_is_read_and_is_written_the_same() {
    let mut held = BTreeSet::new();
    for release in &releases() {
        let log = std::fs::read_to_string(kept(release).join("entries.jsonl")).unwrap();
        for (number, line) in log.lines().enumerate() {
            let entry = Entry::decode(line.as_bytes()).unwrap_or_else(|why| {
                panic!(
                    "server {release} wrote entry {} of {:?}, and this build does not read it: {why}",
                    number + 1,
                    kinds_in(line)
                )
            });
            assert_eq!(
                String::from_utf8(entry.encode()).unwrap(),
                line,
                "this build writes entry {} of server {release} with other bytes than that server did",
                number + 1
            );
            held.extend(kinds_in(line));
        }
    }
    let newest = releases()
        .into_iter()
        .max_by_key(|release| numbers(release))
        .unwrap();
    let wrong = wrong_in_the_lists(&every_kind(), &held, &newest, &HELD_BY_NO_RELEASE, &NEW_AFTER);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every kind there is has its stored form held by a release's own bytes, or is named with the reason it is
/// not. A kind that is new is neither until it is put in one place or the other. What is wrong with that, a
/// line for each: `newest` is the newest release whose directory is kept.
fn wrong_in_the_lists(
    kinds: &BTreeSet<String>,
    held: &BTreeSet<String>,
    newest: &str,
    never: &[&str],
    new: &[(&str, &str)],
) -> Vec<String> {
    let mut wrong = Vec::new();
    for kind in never {
        if held.contains(*kind) || !kinds.contains(*kind) {
            wrong.push(format!(
                "HELD_BY_NO_RELEASE names `{kind}`, which a kept log holds or which is no kind of record"
            ));
        }
    }
    for (kind, last_without) in new {
        if !kinds.contains(*kind) {
            wrong.push(format!("NEW_AFTER names `{kind}`, which is no kind of record"));
        }
        // A later number would hide the kind from the release that brings it.
        if numbers(last_without) > numbers(env!("CARGO_PKG_VERSION")) {
            wrong.push(format!(
                "NEW_AFTER says that {last_without} does not have `{kind}`, and that release is not out: name the \
                 last one that is"
            ));
        }
    }
    for kind in kinds.difference(held) {
        if never.contains(&kind.as_str()) {
            continue;
        }
        match new.iter().find(|(named, _)| named == kind) {
            None => wrong.push(format!(
                "no kept release's log holds a record `{kind}`: name it in NEW_AFTER with the last release that \
                 does not have it (server/testdata/stored/README.md)"
            )),
            Some((_, last_without)) if numbers(newest) > numbers(last_without) => wrong.push(format!(
                "NEW_AFTER says that {last_without} is the last release without `{kind}`, and the log of {newest} \
                 holds none. If {newest} has the kind, nothing in the scenario of \
                 crates/brigade-server/tests/stored.rs makes one: add what does, and have the directory of {newest} \
                 written again. If the kind landed after {newest}, name {newest} there \
                 (server/testdata/stored/README.md)"
            )),
            Some(_) => {}
        }
    }
    wrong
}

/// The lists say the same of one build before a release is out and after it, with nothing taken off either.
#[test]
fn a_kind_that_is_new_is_asked_for_once_a_later_release_has_left_its_directory() {
    let set = |kinds: &[&str]| {
        kinds
            .iter()
            .map(|kind| (*kind).to_owned())
            .collect::<BTreeSet<_>>()
    };
    let kinds = set(&["moved", "old", "new"]);
    let new = [("new", "0.9.0")];
    let wrong = |held: &[&str], newest: &str, new: &[(&str, &str)]| {
        wrong_in_the_lists(&kinds, &set(held), newest, &["moved"], new)
    };
    let nothing: [String; 0] = [];
    // Before the release that brings it, and once that one's log holds it.
    assert_eq!(wrong(&["old"], "0.9.0", &new), nothing);
    assert_eq!(wrong(&["old", "new"], "0.10.0", &new), nothing);
    assert_eq!(wrong(&["old", "new"], "0.10.0", &[]), nothing);
    for (held, newest, new, says) in [
        (&["old"][..], "0.10.0", &new[..], "the log of 0.10.0 holds none"),
        (&["old"], "0.9.0", &[], "name it in NEW_AFTER"),
        (
            &["old", "new"],
            "0.9.0",
            &[("gone", "0.9.0")],
            "NEW_AFTER names `gone`",
        ),
        (&["old"], "0.9.0", &[("new", "999.0.0")], "is not out"),
        (
            &["old", "new", "moved"],
            "0.9.0",
            &[],
            "HELD_BY_NO_RELEASE names `moved`",
        ),
    ] {
        let wrong = wrong(held, newest, new);
        assert!(wrong.len() == 1 && wrong[0].contains(says), "{says}: {wrong:?}");
    }
}

/// The state a snapshot file holds: what comes after its header line.
fn state_in(snapshot: &Path) -> String {
    let file = std::fs::read_to_string(snapshot).unwrap();
    file.split_once('\n').expect("a header line").1.to_owned()
}

/// Every snapshot a release wrote is read as the state by this build, and this build writes that state
/// with the members the release wrote and no other. The snapshots hold what a server's state is made of:
/// sessions with pending and acknowledged messages among it.
#[test]
fn every_snapshot_a_release_wrote_is_read_and_is_written_the_same() {
    for release in &releases() {
        // The snapshots of the directory on the file log, those of the one on the Cavalry feed, and the
        // one the release wrote when it was started again on the feed it had left.
        let mut snapshots = vec![kept(release).join("feed-end.json")];
        for data in ["data", "feed-data"] {
            let held = std::fs::read_dir(kept(release).join(data).join("snapshots")).unwrap();
            snapshots.extend(held.map(|entry| entry.unwrap().path()));
        }
        snapshots.sort();
        assert!(!snapshots.is_empty(), "server {release} left no snapshot");
        let (mut sessions, mut pending, mut acked, mut keys) = (0, 0, 0, 0);
        for snapshot in &snapshots {
            let written = state_in(snapshot);
            let state: State = serde_json::from_str(&written).unwrap_or_else(|why| {
                panic!(
                    "server {release} wrote {}, and this build does not read its state: {why}",
                    snapshot.display()
                )
            });
            assert_eq!(
                serde_json::to_value(&state).unwrap(),
                serde_json::from_str::<Value>(&written).unwrap(),
                "this build writes the state of {} with other members than server {release} did",
                snapshot.display()
            );
            for session in state.teams.values().flat_map(|team| team.sessions.values()) {
                sessions += 1;
                pending += session.pending.len();
                acked += session.acked.len();
                keys += session.idempotency.len();
            }
        }
        // The positive control: the state read is a state with everything in it, and not an empty one.
        assert!(
            sessions > 0 && pending > 0 && acked > 0 && keys > 0,
            "the snapshots of server {release} hold {sessions} sessions, {pending} pending and {acked} \
             acknowledged messages and {keys} idempotency keys"
        );
    }
}
