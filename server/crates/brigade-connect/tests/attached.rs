//! What hangs on a card: links that come, files that are to come, and what of them stays there.

#[allow(dead_code)]
mod both;

use std::collections::{BTreeMap, BTreeSet};

use both::{Both, CONNECTION, at, card};
use brigade_board::change::{Fields, MAX_CHANGES};
use brigade_board::files::{File as BoardFile, FileFields};
use brigade_board::write::{File, Note};
use brigade_connect::attached::{
    By, Goes, Hangs, Stays, address, came, files, gives, hung, links, on_their_way, removed_here, small,
    to_do, went,
};
use brigade_connect::back::Along;
use brigade_connect::follow::board_then;
use brigade_connect::source::{Attached, Does, Kept, Smaller};
use brigade_connect::trello::TRELLO;

const MOST: u64 = 25_000_000;

fn link(id: &str, name: &str, to: &str) -> Attached {
    Attached {
        id: id.to_owned(),
        name: name.to_owned(),
        is: Kept::Elsewhere(to.to_owned()),
        by: "kim".to_owned(),
        at: at(1),
        is_own: false,
    }
}

fn file(id: &str, name: &str, size: u64) -> Attached {
    Attached {
        id: id.to_owned(),
        name: name.to_owned(),
        is: Kept::There {
            size: Some(size),
            is_harmful: false,
        },
        by: "kim".to_owned(),
        at: at(1),
        is_own: false,
    }
}

/// Puts these on a card, as the tool says it.
fn attach(both: &mut Both, nth: usize, all: Vec<Attached>) {
    let card = both.card(nth);
    card.files = all
        .iter()
        .filter(|one| matches!(one.is, Kept::There { .. }))
        .count();
    card.attached = all;
}

fn is(id: &str) -> FileFields {
    FileFields {
        id: id.to_owned(),
        size: 12,
        kind: "text/plain".to_owned(),
        print: format!("sha256:{}", "0".repeat(64)),
        ..FileFields::default()
    }
}

const PEOPLE: [&str; 2] = ["kim", "sam"];

#[test]
fn an_address_is_written_as_a_browser_sends_it() {
    let is = [
        (
            "https://en.wikipedia.org/wiki/Murphy's_law",
            "https://en.wikipedia.org/wiki/Murphy%27s_law",
        ),
        (
            "https://de.wikipedia.org/wiki/Käse",
            "https://de.wikipedia.org/wiki/K%C3%A4se",
        ),
        ("HTTPS://Example.com/X", "https://example.com/X"),
        (
            "https://example.com/a?b=c d&e=\"f\"",
            "https://example.com/a?b=c%20d&e=%22f%22",
        ),
        (
            " https://example.com/K%C3%A4se#a ",
            "https://example.com/K%C3%A4se#a",
        ),
        ("http://example.com?A=1", "http://example.com?A=1"),
    ];
    for (typed, sent) in is {
        assert_eq!(address(typed).as_deref(), Some(sent));
    }
    let long = format!("https://example.com/{}", "ä".repeat(400));
    for not in [
        "",
        "example.com",
        "ftp://example.com/x",
        "javascript://x",
        "https://",
        "https:///x",
        &long,
    ] {
        assert_eq!(address(not), None, "{not}");
    }
}

#[test]
fn a_link_that_cannot_be_kept_stays_there_for_its_reason() {
    let mut one = card(1, "Ideas");
    one.attached = vec![
        link("a", "The tides", "https://example.com/tides"),
        link("b", "https://example.com/b", "https://example.com/b"),
        link("c", "Its admin", "https://kim:harbour-7@example.com/admin"),
        link("d", "A drive", "file://quay/plans"),
    ];
    let (come, left) = links(&one);
    let come: Vec<_> = come
        .iter()
        .map(|one| (one.name.as_str(), one.link.as_str()))
        .collect();
    assert_eq!(
        come,
        [
            ("The tides", "https://example.com/tides"),
            ("", "https://example.com/b")
        ]
    );
    assert_eq!((left.passwords, left.odd, left.too_many), (1, 1, 0));

    one.attached = (0..60)
        .map(|nth| link(&nth.to_string(), "", &format!("https://example.com/{nth}")))
        .collect();
    let (come, left) = links(&one);
    assert_eq!(
        (come.len(), left.passwords + left.odd, left.too_many),
        (50, 0, 10)
    );
}

#[test]
fn a_link_that_is_attached_or_taken_off_later_is_so_here() {
    let mut both = Both::new();
    let tides = || link("a", "The tides", "https://example.com/tides");
    attach(&mut both, 7, vec![tides()]);
    both.minute += 1;
    both.deed(7, Does::Attaches, "sam");
    assert_eq!(both.looks().files.len(), 1);
    let from = both.item(7).elsewhere.clone().unwrap();
    assert_eq!(from.links.len(), 1);
    let said = both.item(7).history.last().unwrap();
    let theirs = said.theirs.as_ref().unwrap();
    assert_eq!((said.by.as_str(), theirs.old), ("Sam Reyes, on Trello", false));

    assert_eq!(both.looks().files, []);
    attach(&mut both, 7, Vec::new());
    both.looks();
    assert_eq!(both.item(7).elsewhere.as_ref().unwrap().links, []);
}

#[test]
fn a_link_that_hung_there_before_links_came_is_no_news() {
    let mut both = Both::new();
    attach(
        &mut both,
        7,
        vec![link("a", "The tides", "https://example.com/tides")],
    );
    both.looks();
    let said = both.item(7).history.last().unwrap();
    assert!(said.theirs.as_ref().unwrap().old);
}

#[test]
fn what_stays_there_is_said_with_its_reason() {
    let mut one = card(1, "Ideas");
    let mut harmful = file("c", "invoice.exe", 10);
    harmful.is = Kept::There {
        size: Some(10),
        is_harmful: true,
    };
    let mut stranger = file("d", "from-outside.pdf", 10);
    "per".clone_into(&mut stranger.by);
    one.attached = vec![
        file("b", "film.mov", MOST + 1),
        harmful,
        stranger,
        file("a", "tides.pdf", MOST),
        link("e", "", "https://example.com"),
    ];
    one.files = 4;
    let people = BTreeSet::from(PEOPLE);
    let hangs = Hangs::from(&one);
    let to_do = files(&hangs, None, TRELLO, &people, MOST);
    let come: Vec<_> = to_do.come.iter().map(|one| one.id.as_str()).collect();
    let stay: Vec<_> = to_do
        .stay
        .iter()
        .map(|(one, why)| (one.id.as_str(), *why))
        .collect();
    assert_eq!(come, ["a"]);
    assert_eq!(
        stay,
        [
            ("b", Stays::TooLarge),
            ("c", Stays::Harmful),
            ("d", Stays::Stranger)
        ]
    );

    one.attached = (0..102)
        .map(|nth| file(&format!("{nth:03}"), "a.txt", 1))
        .collect();
    let hangs = Hangs::from(&one);
    let to_do = files(&hangs, None, TRELLO, &people, MOST);
    assert_eq!((to_do.come.len(), to_do.stay.len()), (100, 2));
}

/// Takes in what was written of a file, and makes sure that the next look has nothing to add.
fn takes(both: &mut Both, written: File) {
    both.here = board_then(&both.here, &[written]);
    assert_eq!(both.looks().files, []);
}

#[test]
fn a_file_comes_once_and_goes_when_it_is_taken_off_there() {
    let people = BTreeSet::from(PEOPLE);
    let by = |minute| By {
        name: "Kim Ortiz",
        id: "kim",
        at: at(minute),
        is_old: false,
    };
    let mut both = Both::new();
    attach(
        &mut both,
        7,
        vec![file("a", "tides.txt", 12), file("b", "quay.txt", 12)],
    );
    both.looks();
    assert_eq!(both.item(7).elsewhere.as_ref().unwrap().files, 2);

    let written = came(
        both.item(7),
        (TRELLO, CONNECTION, "a"),
        "tides.txt",
        is("00000000000000aa"),
        by(3),
    );
    takes(&mut both, written.unwrap());
    let item = both.item(7).clone();
    let here = &item.files[0];
    assert_eq!(
        (here.name.as_str(), here.there.as_str(), here.by.as_str()),
        ("tides.txt", "a", "Kim Ortiz, on Trello")
    );
    assert_eq!(item.elsewhere.as_ref().unwrap().files, 1);
    let there = both.card(7).clone();
    let hangs = Hangs::from(&there);
    let to_do = files(&hangs, Some(&item), TRELLO, &people, MOST);
    assert_eq!((to_do.come.len(), to_do.gone.len()), (1, 0));

    // What is known only by its number says nothing of the one that is here.
    let mut counted = there.clone();
    (counted.attached, counted.files) = (Vec::new(), 2);
    assert_eq!(
        files(&Hangs::from(&counted), Some(&item), TRELLO, &people, MOST).gone,
        [""; 0]
    );

    attach(&mut both, 7, vec![file("b", "quay.txt", 12)]);
    both.looks();
    let (item, there) = (both.item(7).clone(), both.card(7).clone());
    let hangs = Hangs::from(&there);
    let to_do = files(&hangs, Some(&item), TRELLO, &people, MOST);
    assert_eq!(to_do.gone, ["00000000000000aa"]);
    let written = went(&item, (TRELLO, CONNECTION), &item.files[0], by(9));
    takes(&mut both, written.unwrap());
    let item = both.item(7).clone();
    assert_eq!((item.files.len(), item.files_gone.len()), (0, 1));

    // Somebody puts it back here: it was taken off there once, and is not again.
    both.here(|who, _| {
        let back = FileFields {
            id: "00000000000000aa".to_owned(),
            gone: Some(false),
            ..FileFields::default()
        };
        who.change_note(
            &item,
            None,
            Note {
                files: vec![back],
                ..Note::default()
            },
        )
    });
    let item = both.item(7).clone();
    assert_eq!(item.files.len(), 1);
    assert_eq!(
        files(&Hangs::from(&there), Some(&item), TRELLO, &people, MOST).gone,
        [""; 0]
    );
}

#[test]
fn of_a_whole_board_the_card_that_changed_last_is_first() {
    let mut both = Both::new();
    attach(&mut both, 7, vec![file("a", "tides.txt", 12)]);
    attach(
        &mut both,
        8,
        vec![file("b", "quay.txt", 20), file("c", "film.mov", MOST + 1)],
    );
    both.looks();
    let hangs = |nth: usize, active: i64, both: &mut Both| {
        let card = both.card(nth).clone();
        let hangs = Hangs {
            active: at(active),
            ..Hangs::from(&card)
        };
        (card.id, hangs)
    };
    let strange = Hangs {
        all: vec![file("d", "late.txt", 5)],
        count: 1,
        active: at(3),
        ..Hangs::default()
    };
    let cards = BTreeMap::from([
        hangs(7, 1, &mut both),
        hangs(8, 2, &mut both),
        ("not-here".to_owned(), strange),
    ]);
    let people = BTreeSet::from(PEOPLE);
    let to_do = |is_new| to_do(&cards, &both.here, (TRELLO, CONNECTION), (&people, MOST), is_new);
    let its = to_do(false);
    let come: Vec<_> = its.come.iter().map(|(_, _, one)| one.id.as_str()).collect();
    assert_eq!((come, its.bytes(), its.cards), (vec!["b", "a"], 32, 2));
    assert_eq!((its.stay.len(), its.gone.len(), its.here), (1, 0, (0, 0)));
    let its = to_do(true);
    assert_eq!((its.come[0].1, its.come[0].2.id.as_str(), its.cards), (0, "d", 3));
}

#[test]
fn one_that_was_taken_off_here_does_not_come_again() {
    let people = BTreeSet::from(PEOPLE);
    let mut both = Both::new();
    attach(&mut both, 7, vec![file("a", "tides.txt", 12)]);
    both.looks();
    let by = By {
        at: at(3),
        ..By::default()
    };
    let written = came(
        both.item(7),
        (TRELLO, CONNECTION, "a"),
        "tides.txt",
        is("00000000000000aa"),
        by,
    );
    takes(&mut both, written.unwrap());
    let item = both.item(7).clone();
    both.here(|who, _| {
        let gone = FileFields {
            id: "00000000000000aa".to_owned(),
            gone: Some(true),
            ..FileFields::default()
        };
        who.change_note(
            &item,
            None,
            Note {
                files: vec![gone],
                ..Note::default()
            },
        )
    });
    let (item, there) = (both.item(7).clone(), both.card(7).clone());
    assert_eq!(item.files.len(), 0);
    let come = files(&Hangs::from(&there), Some(&item), TRELLO, &people, MOST)
        .come
        .len();
    assert_eq!(come, 0);
}

#[test]
fn the_largest_smaller_version_that_fits_stands_for_a_picture() {
    let of = |all: &[u64]| -> Vec<Smaller> {
        let all = all.iter().map(|size| Smaller {
            id: size.to_string(),
            size: Some(*size),
        });
        all.collect()
    };
    assert_eq!(
        small(&of(&[20, 180, 300]), 200).and_then(|small| small.size),
        Some(180)
    );
    assert_eq!(small(&of(&[300]), 200), None);
    let unsaid = [Smaller::default()];
    assert_eq!(small(&unsaid, 200), Some(&unsaid[0]));
}

/// A file of which the tool does not say how large it is would come as an empty one, and a work item at its cap takes none and gives
/// none away.
#[test]
fn what_cannot_be_known_or_written_stays_with_its_reason() {
    let mut both = Both::new();
    let mut unsized_ = file("a", "a.txt", 0);
    unsized_.is = Kept::There {
        size: None,
        is_harmful: false,
    };
    attach(&mut both, 6, vec![unsized_.clone(), file("b", "b.txt", 12)]);
    let hangs = Hangs::from(&*both.card(6));
    let people = BTreeSet::from(["kim"]);
    let its = files(&hangs, Some(both.item(6)), TRELLO, &people, MOST);
    assert_eq!(its.stay, [(&unsized_, Stays::NoSize)]);
    assert_eq!(its.come.len(), 1);

    for nth in both.item(6).changes()..MAX_CHANGES {
        let title = Fields {
            title: Some(format!("Quay {nth}")),
            ..Fields::default()
        };
        both.sets(6, title);
    }
    let its = files(&hangs, Some(both.item(6)), TRELLO, &people, MOST);
    assert_eq!(its.stay.last().map(|(_, why)| *why), Some(Stays::NoChanges));
    assert_eq!(its.come.len() + its.gone.len(), 0);
}

/// Somebody here adds these files, by the ids here, the names and the sizes.
fn adds(both: &mut Both, nth: usize, all: &[(&str, &str, i64)]) {
    let files = all.iter().map(|(id, name, size)| FileFields {
        name: (*name).to_owned(),
        size: *size,
        ..is(id)
    });
    says(both, nth, files.collect());
}

/// Somebody here takes one off, or puts it back.
fn sets_gone(both: &mut Both, nth: usize, id: &str, gone: bool) {
    let set = FileFields {
        id: id.to_owned(),
        gone: Some(gone),
        ..FileFields::default()
    };
    says(both, nth, vec![set]);
}

fn says(both: &mut Both, nth: usize, files: Vec<FileFields>) {
    let item = both.item(nth).clone();
    let note = Note {
        files,
        ..Note::default()
    };
    both.here(|who, _| who.change_note(&item, None, note));
}

/// The server says under which id one hangs there, or that it does no more.
fn is_hung(both: &mut Both, nth: usize, id: &str, there: &str) {
    let item = both.item(nth).clone();
    let mut all = item.files.iter().chain(&item.files_gone);
    let file = all.find(|file| file.id == id).unwrap();
    both.minute += 1;
    let written = hung(&item, (TRELLO, CONNECTION), file, (there, at(both.minute)));
    takes(both, written.unwrap());
}

/// One of the server's own, attached at this minute.
fn own(id: &str, name: &str, size: u64, minute: i64) -> Attached {
    Attached {
        by: "brigade".to_owned(),
        at: at(minute),
        is_own: true,
        ..file(id, name, size)
    }
}

/// What there is to do for a card, each by its name: `go`, `there`, `held`, `off here`, `off there`, `gone` and `still`.
/// Files go there `since` then, and changes always.
fn does(both: &mut Both, nth: usize, since: Option<i64>) -> Vec<String> {
    does_by(both, nth, [since, Some(0)])
}

fn does_by(both: &mut Both, nth: usize, since: [Option<i64>; 2]) -> Vec<String> {
    does_along(both, nth, since, None)
}

fn does_along(
    both: &mut Both,
    nth: usize,
    [files, changes]: [Option<i64>; 2],
    along: Option<i64>,
) -> Vec<String> {
    let (item, card) = (both.item(nth).clone(), both.card(nth).clone());
    let since = Goes {
        files: files.map(at),
        changes: changes.map(at),
        along: along.map(at),
    };
    let gives = gives(&Hangs::from(&card), &item, TRELLO, since);
    let named = |what: &'static str, all: &[&BoardFile]| -> Vec<String> {
        all.iter().map(|file| format!("{what} {}", file.name)).collect()
    };
    let there = gives.are_there.iter();
    let there = there.map(|(file, id)| format!("there {} {id}", file.name));
    let mut out = named("go", &gives.go);
    out.extend(there);
    out.extend(named("held", &gives.held));
    out.extend(named("off here", &gives.off_here));
    out.extend(named("off there", &gives.off_there));
    out.extend(named("gone", &gives.gone));
    out.extend((gives.still > 0).then(|| format!("still {}", gives.still)));
    // It is told of, and is nothing to be done.
    let not_there: BTreeSet<&str> = gives.not_there.iter().map(|file| file.name.as_str()).collect();
    let off_here = gives.off_here.iter();
    assert!(
        off_here
            .clone()
            .all(|file| not_there.contains(file.name.as_str()))
    );
    out
}

const A: &str = "00000000000000aa";
const B: &str = "00000000000000bb";

#[test]
fn one_that_is_added_here_goes_once() {
    let mut both = Both::new();
    adds(&mut both, 7, &[(A, "tides.txt", 12)]);
    assert_eq!(does(&mut both, 7, Some(0)), ["go tides.txt"]);
    // Nobody said that files go there, or somebody said so only after it was added.
    assert_eq!(does(&mut both, 7, None), [""; 0]);
    let after = both.minute + 1;
    assert_eq!(does(&mut both, 7, Some(after)), [""; 0]);

    attach(&mut both, 7, vec![own("t1", "tides.txt", 12, 2)]);
    is_hung(&mut both, 7, A, "t1");
    assert_eq!(both.item(7).files[0].went, "t1");
    assert_eq!(does(&mut both, 7, Some(0)), [""; 0]);
    // It does not come back as another one.
    let (item, there) = (both.item(7).clone(), both.card(7).clone());
    let people = BTreeSet::from(["kim", "sam", "brigade"]);
    let hangs = Hangs::from(&there);
    let to_do = files(&hangs, Some(&item), TRELLO, &people, MOST);
    assert_eq!((to_do.come.len(), to_do.stay.len(), to_do.gone.len()), (0, 0, 0));
}

#[test]
fn one_whose_answer_was_lost_is_known_by_its_name_and_size() {
    let mut both = Both::new();
    adds(&mut both, 7, &[(A, "tides.txt", 12)]);
    adds(&mut both, 7, &[(B, "tides.txt", 12)]);
    // One upload of two that look alike stands for one of them.
    attach(&mut both, 7, vec![own("t1", "tides.txt", 12, 2)]);
    assert_eq!(
        does(&mut both, 7, Some(0)),
        ["go tides.txt", "there tides.txt t1"]
    );
    is_hung(&mut both, 7, A, "t1");
    assert_eq!(does(&mut both, 7, Some(0)), ["go tides.txt"]);

    // It is found out also where files go no more, and where somebody removed it here before it was known. Then it goes off again.
    is_hung(&mut both, 7, A, "");
    assert_eq!(does(&mut both, 7, None), ["there tides.txt t1"]);
    sets_gone(&mut both, 7, B, true);
    is_hung(&mut both, 7, A, "t2");
    assert_eq!(does(&mut both, 7, None), ["there tides.txt t1"]);
    is_hung(&mut both, 7, B, "t1");
    assert_eq!(does(&mut both, 7, None), ["off there tides.txt"]);
    is_hung(&mut both, 7, B, "");
    sets_gone(&mut both, 7, B, false);
    is_hung(&mut both, 7, A, "t1");

    // Neither of another size, nor somebody's of that name, nor one from long before is it.
    for other in [
        own("t2", "tides.txt", 13, 2),
        own("t2", "Tides.txt", 12, 2),
        file("t2", "tides.txt", 12),
        own("t2", "tides.txt", 12, -9),
    ] {
        attach(&mut both, 7, vec![own("t1", "tides.txt", 12, 2), other]);
        assert_eq!(does(&mut both, 7, Some(0)), ["go tides.txt"]);
    }
}

#[test]
fn one_of_ours_that_is_taken_off_on_one_side_goes_on_the_other() {
    let mut both = Both::new();
    adds(&mut both, 7, &[(A, "tides.txt", 12), (B, "quay.txt", 12)]);
    let hang = vec![own("t1", "tides.txt", 12, 2), own("t2", "quay.txt", 12, 2)];
    attach(&mut both, 7, hang.clone());
    is_hung(&mut both, 7, A, "t1");
    is_hung(&mut both, 7, B, "t2");
    attach(&mut both, 7, vec![hang[0].clone()]);
    assert_eq!(does(&mut both, 7, Some(0)), ["off here quay.txt"]);
    // A card of which only the number is known says nothing.
    both.card(7).attached = Vec::new();
    both.card(7).files = 1;
    assert_eq!(does(&mut both, 7, Some(0)), [""; 0]);
    attach(&mut both, 7, hang.clone());
    sets_gone(&mut both, 7, A, true);
    assert_eq!(does(&mut both, 7, Some(0)), ["off there tides.txt"]);
    // So it is with the files off: nothing new goes, and what somebody removes here is taken off.
    assert_eq!(does(&mut both, 7, None), ["off there tides.txt"]);
    assert_eq!(removed_here(both.item(7), Some(at(0))), (1, 0));
    // It stays there where changes went there no more by then, and it is said so.
    let after = both.minute + 1;
    for since in [None, Some(after)] {
        assert_eq!(does_by(&mut both, 7, [since, since]), ["still 1"]);
        assert_eq!(removed_here(both.item(7), since.map(at)), (0, 1));
    }

    attach(&mut both, 7, vec![hang[1].clone()]);
    assert_eq!(does(&mut both, 7, Some(0)), ["gone tides.txt"]);
    is_hung(&mut both, 7, A, "");
    assert_eq!(does(&mut both, 7, Some(0)), [""; 0]);
    // Put back here, it goes there again.
    sets_gone(&mut both, 7, A, false);
    assert_eq!(does(&mut both, 7, Some(0)), ["go tides.txt"]);
}

#[test]
fn one_that_came_from_there_is_left_there_when_it_is_removed_here() {
    let mut both = Both::new();
    attach(&mut both, 7, vec![file("a", "tides.txt", 12)]);
    both.looks();
    let by = By {
        name: "Kim Ortiz",
        id: "kim",
        at: at(3),
        is_old: false,
    };
    let of = (TRELLO, CONNECTION, "a");
    let written = came(both.item(7), of, "tides.txt", is(A), by);
    takes(&mut both, written.unwrap());
    both.minute = 5;
    assert_eq!(does(&mut both, 7, Some(0)), [""; 0]);
    sets_gone(&mut both, 7, A, true);
    assert_eq!(does(&mut both, 7, Some(0)), ["still 1"]);
    attach(&mut both, 7, Vec::new());
    assert_eq!(does(&mut both, 7, Some(0)), [""; 0]);
}

/// The files that a work item had before go onto the card that was made for it, by the word of the board's owner by which files went there then
/// and by no other, and are found there after a lost answer also when that word is taken back.
#[test]
fn those_from_before_go_onto_a_card_that_was_made_for_them() {
    let mut both = Both::new();
    adds(&mut both, 7, &[(A, "tides.txt", 12)]);
    let said = both.minute + 1;
    assert_eq!(does_by(&mut both, 7, [Some(said), Some(said)]), [""; 0]);
    let since = [Some(said), Some(said)];
    assert_eq!(does_along(&mut both, 7, since, Some(said)), ["go tides.txt"]);
    assert_eq!(does_along(&mut both, 7, since, Some(said - 1)), [""; 0]);
    assert_eq!(does_along(&mut both, 7, [None, Some(said)], Some(said)), [""; 0]);

    let open = BTreeSet::from(["card7".to_owned()]);
    let along = |since| {
        let along = Along {
            since: at(since),
            text: None,
        };
        BTreeMap::from([("card7".to_owned(), along)])
    };
    let on = |since| on_their_way(&both.here, (TRELLO, CONNECTION), &open, (at(said), &along(since)));
    assert_eq!((on(said).len(), on(said - 1).len()), (1, 0));

    attach(&mut both, 7, vec![own("t1", "tides.txt", 12, 2)]);
    for files in [Some(said), None] {
        let does = does_along(&mut both, 7, [files, Some(said)], Some(said));
        assert_eq!(does, ["there tides.txt t1"]);
    }
}

#[test]
fn a_name_with_the_form_of_a_password_stays_here() {
    let mut both = Both::new();
    let name = format!("ghp_{}.txt", "a1B2".repeat(9));
    adds(&mut both, 7, &[(A, &name, 12)]);
    assert_eq!(does(&mut both, 7, Some(0)), [format!("held {name}")]);
}

#[test]
fn a_file_is_on_its_way_until_the_board_says_that_it_went() {
    let mut both = Both::new();
    adds(&mut both, 7, &[(A, "tides.txt", 12)]);
    let on = |both: &Both, open: &str, since| {
        let open = BTreeSet::from([open.to_owned()]);
        on_their_way(
            &both.here,
            (TRELLO, CONNECTION),
            &open,
            (at(since), &BTreeMap::new()),
        )
    };
    assert_eq!(on(&both, "card7", 0), BTreeSet::from([A.to_owned()]));
    // Not of a card that is archived, nor of one from before.
    assert_eq!(on(&both, "card8", 0), BTreeSet::new());
    assert_eq!(on(&both, "card7", both.minute + 1), BTreeSet::new());
    attach(&mut both, 7, vec![own("t1", "tides.txt", 12, 2)]);
    is_hung(&mut both, 7, A, "t1");
    assert_eq!(on(&both, "card7", 0), BTreeSet::new());
}

/// One that was put there from here is known by its id there, whoever the server's account is by now: it does not come as a second one.
#[test]
fn one_of_ours_does_not_come_back_under_another_account() {
    let people = BTreeSet::from(PEOPLE);
    let mut both = Both::new();
    adds(&mut both, 7, &[("00000000000000aa", "quay.txt", 2)]);
    is_hung(&mut both, 7, "00000000000000aa", "a");
    attach(&mut both, 7, vec![file("a", "quay.txt", 12)]);
    let hangs = Hangs::from(&*both.card(7));
    for is_gone in [false, true] {
        if is_gone {
            sets_gone(&mut both, 7, "00000000000000aa", true);
        }
        let its = files(&hangs, Some(both.item(7)), TRELLO, &people, MOST);
        assert_eq!(its.come.len(), 0, "{is_gone}");
    }
}
