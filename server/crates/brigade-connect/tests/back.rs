//! What is changed here goes there, once, and nothing goes round in a circle.

#[allow(dead_code)]
mod both;

use std::collections::BTreeSet;

use both::*;
use brigade_board::change::Fields;
use brigade_board::item::Item;
use brigade_board::place::Spot;
use brigade_board::stands::{DONE, DROPPED, LATER, OPEN};
use brigade_board::versions::Over;
use brigade_connect::back::{
    Back, Field, Goes, Set, Stayed, Stays, Turns, Way, Went, due, marks, way, with_files,
};
use brigade_connect::follow::{came_in, with_others};
use brigade_connect::source::{Deed, Does, Label, SourceNote, SourcePerson, Takes, Tool};
use brigade_connect::trello::TRELLO;
use brigade_connect::trello::asks::with_names;
use brigade_connect::trello::places::numbers;
use brigade_connect::trello::switches;

const OWN: &str = "brigade";
const KEY: &[u8] = b"a key";

/// Both boards, and what the server remembers of what went.
struct Ways {
    both: Both,
    since: i64,
    labels: Vec<(String, Label)>,
    /// The files that are on their way.
    waits: BTreeSet<String>,
    tool: Tool,
}

impl Ways {
    fn new() -> Self {
        Self {
            both: Both::new(),
            since: 1,
            labels: ["bug", "paid"]
                .map(|name| (format!("id-{name}"), label(name)))
                .into(),
            waits: BTreeSet::new(),
            tool: TRELLO,
        }
    }

    fn back<'a>(&'a self, went: &'a Went) -> Back<'a> {
        Back {
            tool: self.tool,
            connection: CONNECTION,
            board: "ferry",
            goes: &self.both.goes,
            since: at(self.since),
            files: None,
            went,
            known: Some(&self.both.known),
            key: KEY,
            waits: &self.waits,
        }
    }

    fn way(&self) -> Way {
        way(
            &self.both.here,
            &self.back(&self.both.went),
            &self.both.there,
            &self.labels,
        )
    }

    /// Trello takes what goes to one card alone.
    fn takes(&mut self, goes: &Goes) {
        let numbers = numbers(&self.both.there, std::slice::from_ref(goes));
        self.takes_at(goes, numbers.get(&goes.card).copied());
    }

    /// What Trello does with a request, and what its history has of it. `number` is the one of its new place.
    fn takes_at(&mut self, goes: &Goes, number: Option<f64>) {
        self.both.minute += 1;
        let at = at(self.both.minute);
        let (labels, set) = (self.labels.clone(), &goes.set);
        let nth = self
            .both
            .there
            .cards
            .iter()
            .position(|card| card.id == goes.card)
            .unwrap();
        let card = &mut self.both.there.cards[nth];
        let mut does = Vec::new();
        if let Some(title) = &set.title {
            does.push((
                Does::Titles,
                Some(std::mem::replace(&mut card.title, title.clone())),
            ));
        }
        if let Some(text) = &set.text {
            does.push((
                Does::Describes,
                Some(std::mem::replace(&mut card.text, text.clone())),
            ));
        }
        if let Some(list) = &set.list {
            card.list.clone_from(list);
        }
        if let Some(number) = number {
            card.order = number.to_bits();
        }
        if set.list.is_some() || set.place.is_some() {
            does.push((Does::Moves, None));
        }
        if set.people != Turns::default() {
            card.people.retain(|id| !set.people.off.contains(id));
            card.people.extend(set.people.on.iter().cloned());
            does.push((Does::Gives, None));
        }
        if let Some(everybody) = &set.everybody {
            card.people.clone_from(everybody);
            does.push((Does::Gives, None));
        }
        let of = |id: &String| labels.iter().find(|(had, _)| had == id).unwrap().1.clone();
        for label in set.labels.off.iter().map(of) {
            card.labels.retain(|had| *had != label);
        }
        card.labels.extend(set.labels.on.iter().map(of));
        let (archived, complete) = set.stands.map(switches).unzip();
        if let Some(complete) = complete.filter(|is| *is != card.says_done) {
            card.complete(complete);
            does.push((Does::Dates, None));
        }
        if let Some(archived) = archived.filter(|is| *is != card.is_archived()) {
            card.archived(archived);
            does.push((if archived { Does::Archives } else { Does::Opens }, None));
        }
        let list = card.list.clone();
        for (does, was) in does {
            self.both.there.deeds.push(Deed {
                card: goes.card.clone(),
                does,
                list: if does == Does::Moves {
                    list.clone()
                } else {
                    String::new()
                },
                by: person(OWN, "Brigade (sync)"),
                is_own: true,
                at,
                was,
                off: None,
            });
        }
        for (text, _) in &goes.notes {
            let nth = self.both.there.notes.len();
            let id = |card: &brigade_connect::source::SourceCard| card.id == goes.card;
            self.both
                .there
                .cards
                .iter_mut()
                .find(|card| id(card))
                .unwrap()
                .comments += 1;
            self.both.there.notes.push(SourceNote {
                id: format!("own{nth}"),
                card: goes.card.clone(),
                by: person(OWN, "Brigade (sync)"),
                is_own: true,
                at,
                changed_at: None,
                text: text.clone(),
            });
        }
        // The cards of a list stand in their order there.
        let lists: Vec<String> = self.both.there.lists.iter().map(|list| list.id.clone()).collect();
        let nth = |list: &str| lists.iter().position(|had| had == list);
        self.both
            .there
            .cards
            .sort_by_key(|card| (nth(&card.list), card.order));
    }

    /// One pass: what is due goes, and the cards are read again.
    fn goes(&mut self) -> Way {
        let way = self.way();
        // Once for all of them, as the server does.
        let numbers = numbers(&self.both.there, &way.goes);
        for goes in &way.goes {
            self.takes_at(goes, numbers.get(&goes.card).copied());
            if !goes.fields.is_empty() {
                let had = self.both.went.fields.entry(goes.card.clone()).or_default();
                had.extend(&goes.fields);
            }
            self.begins(goes);
            self.both
                .went
                .notes
                .extend(goes.notes.iter().map(|(_, mark)| mark));
        }
        self.both.went.notes.extend(&way.are_there);
        self.both.looks();
        self.settles();
        way
    }

    /// What is remembered right before something goes.
    fn begins(&mut self, goes: &Goes) {
        let went = &mut self.both.went;
        if !goes.tags.is_empty() {
            went.tags.entry(goes.card.clone()).or_default().extend(&goes.tags);
        }
        if let Some(off) = &goes.off {
            went.off.insert(goes.card.clone(), off.clone());
        }
    }

    fn settles(&mut self) {
        let none = self.both.went.unsent();
        let still = marks(&due(&self.both.here, &self.back(&none)));
        let mut went = self.both.went.clone();
        went.settle(&still);
        self.both.went = went;
    }

    /// Nothing more goes and nothing more comes, also for a server that remembers nothing.
    fn is_in_step(&mut self) {
        assert_eq!(self.way(), Way::default());
        let went = std::mem::take(&mut self.both.went);
        let way = self.way();
        let is_nothing = |goes: &Goes| goes.set == Set::default() && goes.notes.is_empty();
        assert!(way.goes.iter().all(is_nothing) && way.stays.is_empty(), "{way:?}");
        self.both.went = went;
        self.both.is_in_step();
    }

    fn comments(&mut self, nth: usize, text: &str) {
        let item = self.both.item(nth).clone();
        self.both.here(|who, _| who.change(&item, None, text));
    }

    fn own_notes(&self, nth: usize) -> Vec<&str> {
        let id = format!("card{nth}");
        let notes = self
            .both
            .there
            .notes
            .iter()
            .filter(|note| note.is_own && note.card == id);
        notes.map(|note| note.text.as_str()).collect()
    }
}

fn state(state: &str) -> Fields {
    Fields {
        state: Some(state.to_owned()),
        ..Fields::default()
    }
}

/// What the history says after what the board came with.
fn told(item: &Item) -> Vec<String> {
    said(item)
        .into_iter()
        .map(|(by, what)| format!("{by}: {what}"))
        .collect()
}

#[test]
fn what_is_changed_here_is_so_there_and_is_no_news_here() {
    let mut way = Ways::new();
    let doing = way.both.goes["Doing"].clone();
    way.both.sets(
        6,
        Fields {
            title: Some("As we call it".to_owned()),
            description: Some("What it is about.\n\nMore.".to_owned()),
            list: Some(doing),
            tags: Some(vec!["Bug".to_owned(), "ours".to_owned()]),
            ..Fields::default()
        },
    );
    way.comments(6, "It is under way.");
    let (before, updated) = (told(way.both.item(6)), way.both.item(6).updated_at);
    let went = way.goes();
    assert_eq!((went.goes.len(), went.stays.len()), (1, 0));
    let card = way.both.card(6).clone();
    assert_eq!(
        (card.title.as_str(), card.text.as_str()),
        ("As we call it", "What it is about.\n\nMore.")
    );
    assert_eq!((card.list.as_str(), card.labels), ("Doing", vec![label("bug")]));
    assert_eq!(way.own_notes(6), ["dana:\n\nIt is under way."]);
    let item = way.both.item(6);
    assert_eq!((told(item), item.updated_at), (before, updated));
    assert_eq!(item.tags, ["Bug", "ours"]);
    assert!(item.title_beside.is_empty() && item.description_beside.is_empty());
    assert_eq!(brigade_connect::follow::differs(item), None);
    way.is_in_step();
}

#[test]
fn what_was_so_before_the_owner_said_yes_stays_here() {
    let mut way = Ways::new();
    way.both.sets(1, title("Ours"));
    way.comments(1, "From before.");
    way.both.sets(2, state(DONE));
    way.since = way.both.minute;
    assert_eq!(way.way(), Way::default());
    // From then on only what is changed goes, and not all of the work item.
    way.comments(1, "From after.");
    way.goes();
    assert_eq!(way.own_notes(1), ["dana:\n\nFrom after."]);
    assert_eq!(way.both.card(1).title, "Quay 1");
    assert!(!way.both.card(2).is_archived());
}

#[test]
fn ended_work_is_put_away_there_and_opened_again() {
    let mut way = Ways::new();
    way.both.sets(6, state(DONE));
    way.both.sets(7, state(DROPPED));
    way.both.sets(8, state(LATER));
    way.goes();
    let is = |way: &mut Ways, nth| {
        let card = way.both.card(nth);
        (card.is_archived(), card.says_done)
    };
    assert_eq!(
        [6, 7, 8].map(|nth| is(&mut way, nth)),
        [(true, true), (true, false), (false, false)]
    );
    assert_eq!(
        [6, 7, 8].map(|nth| way.both.item(nth).state.clone()),
        [DONE, DROPPED, LATER]
    );
    way.is_in_step();
    // A team's own rules move what is put away there, which is nothing here.
    way.both.card(6).list = "Doing".to_owned();
    way.both.deed(6, Does::Moves, "kim");
    assert_eq!(way.both.looks().files, []);
    assert_eq!(way.both.item(6).state, DONE);
    way.is_in_step();

    way.both.sets(6, state(OPEN));
    way.goes();
    assert_eq!(is(&mut way, 6), (false, false));
    assert_eq!(way.both.card(6).list, "Next up");
    assert_eq!(way.both.item(6).state, OPEN);
    way.is_in_step();
    // And again, though the same went once.
    way.both.sets(6, state(DONE));
    way.goes();
    assert_eq!(is(&mut way, 6), (true, true));
    way.is_in_step();
}

/// The server's own acts there are no news from there, and what somebody there does with the same card is.
#[test]
fn what_the_server_did_there_is_not_told_as_come_from_there() {
    let mut way = Ways::new();
    let came = |way: &Ways| -> Vec<(i64, String, String)> {
        let all = came_in(&way.both.here, TRELLO.key, 20).into_iter();
        all.map(|one| (one.number, one.by.to_owned(), one.what.to_owned()))
            .collect()
    };
    let doing = way.both.goes["Doing"].clone();
    way.both.sets(6, state(DONE));
    way.both.sets(7, state(DROPPED));
    way.both.sets(
        8,
        Fields {
            list: Some(doing),
            tags: Some(vec!["bug".to_owned()]),
            ..title("Quay 8, both sides")
        },
    );
    way.comments(8, "I take it.");
    way.goes();
    assert_eq!(came(&way), []);
    // What is so there now is in the history all the same.
    assert!(
        told(way.both.item(6))
            .iter()
            .any(|one| one.contains("archived on Trello"))
    );
    way.both.sets(6, state(OPEN));
    way.goes();
    assert_eq!(came(&way), []);

    // Somebody there opens a card that the server put away.
    way.both.minute += 5;
    let card = way.both.card(7);
    card.archived(false);
    way.both.deed(7, Does::Opens, "kim");
    way.both.looks();
    let opened = came(&way);
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!((opened[0].0, opened[0].1.as_str()), (7, "Kim Ortiz, on Trello"));
    assert_eq!(way.both.item(7).state, OPEN);
    // So does one of whom nothing says who they are, after the server put it away once more.
    way.both.sets(7, state(DROPPED));
    way.goes();
    assert_eq!(came(&way).len(), 1);
    way.both.minute += 5;
    way.both.there.deeds.clear();
    way.both.card(7).archived(false);
    way.both.looks();
    assert_eq!(came(&way).len(), 2, "{:?}", came(&way));
    // A mark of the server's and what somebody there does come in one look: each stays its own.
    way.both.sets(9, state(DONE));
    let all = way.way();
    way.takes(&all.goes[0]);
    let went = way.both.went.fields.entry(all.goes[0].card.clone()).or_default();
    went.extend(&all.goes[0].fields);
    way.both.minute += 1;
    way.both.card(9).title = "Quay nine".to_owned();
    way.both.deed(9, Does::Titles, "kim");
    way.both.looks();
    let last = came(&way);
    let of: Vec<_> = last.iter().filter(|one| one.0 == 9).collect();
    assert_eq!(of.len(), 1, "{of:?}");
    assert_eq!(
        (of[0].1.as_str(), of[0].2.as_str()),
        ("Kim Ortiz, on Trello", "retitled")
    );
}

#[test]
fn a_list_that_is_put_away_there_takes_no_card_that_is_opened_again() {
    let mut way = Ways::new();
    way.both.sets(6, state(DONE));
    way.goes();
    way.both.there.lists[1].is_archived = true;
    way.both.looks();
    way.both.sets(6, state(OPEN));
    let went = way.goes();
    let no_list = Stayed::new(6, Stays::NoList, Some(Field::List));
    assert_eq!(went.stays, [no_list]);
}

#[test]
fn a_place_goes_between_the_same_two() {
    let mut way = Ways::new();
    let item = way.both.item(10).clone();
    let before = way.both.item(7).clone();
    way.both.here(|who, board| {
        let place = board
            .placed(&item, &item.list, Spot::Beside("", &before.id))
            .unwrap();
        let set = Fields {
            place,
            ..Fields::default()
        };
        who.change(&item, Some(set), "")
    });
    assert_eq!(way.both.row("Next up"), [6, 10, 7, 8, 9]);
    way.goes();
    assert_eq!(way.both.row_there("Next up"), [6, 10, 7, 8, 9]);
    assert_eq!(way.both.row("Next up"), [6, 10, 7, 8, 9]);
    way.is_in_step();
    // To another list, first of all.
    let (item, first) = (way.both.item(8).clone(), way.both.item(11).clone());
    way.both.here(|who, board| {
        let place = board
            .placed(&item, &first.list, Spot::Beside("", &first.id))
            .unwrap();
        let set = Fields {
            place,
            list: Some(first.list.clone()),
            ..Fields::default()
        };
        who.change(&item, Some(set), "")
    });
    way.goes();
    assert_eq!(way.both.row_there("Doing"), [8, 11, 12, 13, 14, 15]);
    assert_eq!(way.both.row("Doing"), [8, 11, 12, 13, 14, 15]);
    way.is_in_step();
}

/// Between what goes and what is read of it somebody here changes the same again. The answer of the first takes nothing back, also of a card
/// that is marked as complete on an open list.
#[test]
fn what_is_changed_here_again_meanwhile_is_not_undone() {
    for is_complete in [false, true] {
        changed_here_again_meanwhile(is_complete);
    }
}

fn changed_here_again_meanwhile(is_complete: bool) {
    let mut way = Ways::new();
    way.both.card(6).complete(is_complete);
    way.both.looks();
    let (doing, done) = (way.both.goes["Doing"].clone(), way.both.goes["Done"].clone());
    let set = |list: &str, title: &str| Fields {
        title: Some(title.to_owned()),
        list: Some(list.to_owned()),
        ..Fields::default()
    };
    way.both.sets(6, set(&doing, "The first"));
    way.both.sets(7, state(DONE));
    let all = way.way();
    way.both.sets(6, set(&done, "The second"));
    way.both.sets(7, state(OPEN));
    all.goes.iter().for_each(|goes| way.takes(goes));
    way.both.looks();
    way.settles();
    let item = way.both.item(6);
    assert_eq!((item.title.as_str(), &item.list), ("The second", &done));
    assert!(item.title_beside.is_empty());
    assert_eq!(way.both.item(7).state, OPEN);
    way.goes();
    let card = way.both.card(6).clone();
    assert_eq!((card.title.as_str(), card.list.as_str()), ("The second", "Done"));
    assert!(!way.both.card(7).is_archived());
    way.is_in_step();
}

/// The later one holds, and of a text both stand until somebody chooses, whose choice goes there.
#[test]
fn what_both_sides_changed() {
    let mut way = Ways::new();
    let doing = way.both.goes["Doing"].clone();
    way.both.sets(
        6,
        Fields {
            title: Some("Ours".to_owned()),
            list: Some(doing),
            ..Fields::default()
        },
    );
    way.both.minute += 1;
    way.both.card(6).title = "Theirs".to_owned();
    way.both.moves(6, "Done", 0);
    way.both.deed(6, Does::Titles, "kim");
    way.both.deed(6, Does::Moves, "kim");
    way.both.looks();
    assert_eq!(way.both.item(6).list_name, "Done");
    assert_eq!(way.way(), Way::default());
    let item = way.both.item(6).clone();
    assert_eq!((item.title.as_str(), item.title_beside.len()), ("Theirs", 1));
    let beside = item.title_beside.iter().map(|had| had.version.clone());
    let chosen = Fields {
        over: Some(Over {
            title: Some(beside.chain([item.title_version.clone()]).collect()),
            ..Over::default()
        }),
        ..title("Ours, and theirs")
    };
    way.both.sets(6, chosen);
    way.goes();
    assert_eq!(way.both.card(6).title, "Ours, and theirs");
    way.is_in_step();
}

#[test]
fn a_comment_goes_once_whatever_the_server_remembers() {
    let mut way = Ways::new();
    way.comments(3, "Done.");
    way.comments(3, "Done.");
    let all = way.way();
    // The first of the two arrived, and the server ended before it wrote that down.
    let mut first = all.goes[0].clone();
    assert_eq!(first.notes.len(), 2);
    first.notes.truncate(1);
    way.takes(&first);
    let went = way.goes();
    assert_eq!((went.are_there.len(), went.goes[0].notes.len()), (1, 1));
    assert_eq!(way.own_notes(3).len(), 2);
    way.is_in_step();
    way.comments(3, "Done.");
    way.goes();
    assert_eq!(way.own_notes(3).len(), 3);
    way.is_in_step();
}

#[test]
fn what_would_take_something_away_there_stays_here() {
    let mut way = Ways::new();
    way.both.card(4).text = "The door.\n\npassword: hunter2-Blue!".to_owned();
    way.both.card(5).title = "A long one ".repeat(80);
    way.both.looks();
    assert!(!way.both.item(4).description.contains("hunter2"));
    way.both.sets(
        4,
        Fields {
            description: Some("The door, once more.".to_owned()),
            ..Fields::default()
        },
    );
    way.both.sets(5, title("A short one"));
    way.both.sets(
        6,
        Fields {
            assignee: Some("dana@example.com".to_owned()),
            ..Fields::default()
        },
    );
    way.comments(7, &"word ".repeat(3300));
    let went = way.goes();
    let of = Stayed::new;
    assert_eq!(
        went.stays,
        [
            of(4, Stays::NotWhole, Some(Field::Text)),
            of(5, Stays::NotWhole, Some(Field::Title)),
            of(6, Stays::NobodyThere, Some(Field::Person)),
            of(7, Stays::TooLong, None),
        ]
    );
    assert!(went.goes.is_empty());
    assert!(way.both.card(4).text.contains("hunter2"));
}

/// What a tool takes is the tool's own. This one takes short titles and no comment.
#[test]
fn a_tool_that_takes_less_gets_less() {
    let mut way = Ways::new();
    way.tool.takes = Takes {
        title: 11,
        comment: None,
        ..TRELLO.takes
    };
    // Something in its text did not come, and would be gone there.
    way.both.card(6).has_lost = true;
    way.both.sets(4, title("A short one"));
    way.both.sets(5, title("A longer one"));
    way.both.sets(
        6,
        Fields {
            description: Some("The door, once more.".to_owned()),
            ..Fields::default()
        },
    );
    way.comments(7, "Done.");
    let went = way.goes();
    let of = Stayed::new;
    assert_eq!(
        went.stays,
        [
            of(5, Stays::TooLong, Some(Field::Title)),
            of(6, Stays::NotWhole, Some(Field::Text)),
        ]
    );
    let titles: Vec<_> = went.goes.iter().map(|goes| goes.set.title.as_deref()).collect();
    assert_eq!(titles, [Some("A short one")]);
    assert!(way.own_notes(7).is_empty());
}

/// What looks like a password on its way in is not brought, and goes no more on its way out.
#[test]
fn what_looks_like_a_password_does_not_go() {
    let mut way = Ways::new();
    way.both.sets(
        4,
        Fields {
            description: Some("The door.\n\npassword: hunter2-Blue!".to_owned()),
            ..Fields::default()
        },
    );
    way.both.sets(5, title("The password is hunter2-Blue!"));
    way.comments(6, "Take password: hunter2-Blue! for the door.");
    way.comments(6, "I have told you the password.");
    let went = way.goes();
    let of = |number, field| Stayed::new(number, Stays::Password, field);
    let all = [of(4, Some(Field::Text)), of(5, Some(Field::Title)), of(6, None)];
    assert_eq!(went.stays, all);
    assert_eq!(way.own_notes(6).len(), 1);
    let cards = &way.both.there.cards;
    assert!(
        !cards
            .iter()
            .any(|card| card.text.contains("hunter2") || card.title.contains("hunter2"))
    );
    // Without it the text goes.
    way.both.sets(5, title("The password is in the safe"));
    way.goes();
    assert_eq!(way.both.card(5).title, "The password is in the safe");
}

/// Somebody there writes between our reading of the card and our writing to it.
#[test]
fn a_text_that_was_written_over_there_stands_beside_ours() {
    let mut way = Ways::new();
    way.both.sets(
        6,
        Fields {
            title: Some("Ours".to_owned()),
            description: Some("Our words.".to_owned()),
            ..Fields::default()
        },
    );
    let all = way.way();
    way.both.minute += 1;
    way.both.card(6).title = "Theirs".to_owned();
    way.both.deed(6, Does::Titles, "kim");
    all.goes.iter().for_each(|goes| way.takes(goes));
    way.both.looks();
    way.settles();
    let item = way.both.item(6).clone();
    let mut titles: Vec<&str> = item.title_beside.iter().map(|had| had.text.as_str()).collect();
    titles.push(&item.title);
    titles.sort_unstable();
    assert_eq!(titles, ["Ours", "Theirs"]);
    assert!(told(&item).contains(&"Kim Ortiz, on Trello: retitled".to_owned()));
    assert_eq!(
        (item.description.as_str(), item.description_beside.len()),
        ("Our words.", 0)
    );
    // Nothing goes and nothing comes before somebody has chosen.
    assert_eq!(way.way().goes, []);
    assert_eq!(way.both.looks().files, []);
    let all = item.title_beside.iter().map(|had| had.version.clone());
    let chosen = Fields {
        over: Some(Over {
            title: Some(all.chain([item.title_version.clone()]).collect()),
            ..Over::default()
        }),
        ..title("Theirs, and ours")
    };
    way.both.sets(6, chosen);
    way.goes();
    assert_eq!(way.both.card(6).title, "Theirs, and ours");
    way.is_in_step();
}

/// The server's account wrote over somebody's text before the board came here, for whomever that was.
#[test]
fn what_was_written_over_before_the_board_came_is_no_news() {
    let mut way = Ways::new();
    let minute = std::mem::replace(&mut way.both.minute, -5);
    for (does, was) in [(Does::Titles, "An old title"), (Does::Describes, "An old text.")] {
        way.both.deed(6, does, "kim");
        way.both.deed(6, does, "sam");
        let ours = way.both.there.deeds.last_mut().unwrap();
        (ours.is_own, ours.was) = (true, Some(was.to_owned()));
    }
    way.both.minute = minute;
    // The first look at it after it came.
    way.both.prints.clear();
    let before = way.both.item(6).clone();
    way.both.looks();
    let item = way.both.item(6);
    assert_eq!(
        (&item.title, &item.description),
        (&before.title, &before.description)
    );
    assert!(item.title_beside.is_empty() && item.description_beside.is_empty());
}

/// A person here is on that board when somebody of there is known to be them.
#[test]
fn whoever_it_is_given_to_is_on_the_card() {
    let mut way = Ways::new();
    way.both.card(6).people = vec!["kim".to_owned(), "stranger".to_owned()];
    way.both.looks();
    let mut people = way.both.here.people.everyone();
    let sam = people.find(|one| one.name.starts_with("Sam")).unwrap().clone();
    drop(people);
    let gives = |id: &str, label: &str| Fields {
        assignee: Some(label.to_owned()),
        assignee_id: Some(id.to_owned()),
        ..Fields::default()
    };
    way.both.sets(6, gives(&sam.id, sam.label()));
    way.goes();
    assert_eq!(way.both.card(6).people, ["sam", "stranger"]);
    assert_eq!(way.both.item(6).assignee, "Sam Reyes");
    way.is_in_step();
    way.both.sets(6, gives("", ""));
    way.goes();
    assert_eq!(way.both.card(6).people, ["stranger"]);
    assert!(way.both.item(6).unassigned());
    way.is_in_step();

    // By the server's own word Kim's account there is Sam's, whatever the board's files say, and Sam's own is nobody's.
    let word = |id: &str, person: &str| (("trello".to_owned(), id.to_owned()), person.to_owned());
    way.both.known = [word("kim", &sam.id), word("sam", "0000000000000001")].into();
    let id = "0000000000000001";
    let path = format!("people/{id}/000000001-1798700000000-{}.json", &id[8..]);
    let text = format!(
        r#"{{"v":1,"item":"{id}","seq":1,"at":"2026-12-31T00:00:00Z","person":{{"name":"Another"}}}}"#
    );
    way.both.here.put([(path.as_str(), text.as_bytes())]);
    way.both.sets(6, gives(&sam.id, sam.label()));
    way.goes();
    assert_eq!(way.both.card(6).people, ["kim", "stranger"]);
}

/// One of two texts that stand beside each other, chosen word for word.
fn chooses(way: &mut Ways, nth: usize, text: &str) {
    let item = way.both.item(nth).clone();
    let all = item.title_beside.iter().map(|had| had.version.clone());
    let chosen = Fields {
        over: Some(Over {
            title: Some(all.chain([item.title_version.clone()]).collect()),
            ..Over::default()
        }),
        ..title(text)
    };
    way.both.sets(nth, chosen);
}

/// Whichever of the two somebody chooses is there then, also theirs, which the tool had last as far as the team's board knows.
#[test]
fn either_of_two_texts_is_there_once_it_is_chosen() {
    for (chosen, writes) in [("Theirs", 1), ("Ours", 0)] {
        let mut way = Ways::new();
        way.both.sets(6, title("Ours"));
        let all = way.way();
        way.both.minute += 1;
        way.both.card(6).title = "Theirs".to_owned();
        way.both.deed(6, Does::Titles, "kim");
        all.goes.iter().for_each(|goes| way.takes(goes));
        way.both.looks();
        way.settles();
        assert_eq!(way.both.item(6).title_beside.len(), 1);
        assert_eq!(way.way().goes, []);
        chooses(&mut way, 6, chosen);
        let went = way.goes();
        let set = went.goes.iter().filter(|goes| goes.set.title.is_some());
        assert_eq!(set.count(), writes, "{chosen}");
        assert_eq!(way.both.card(6).title, chosen);
        assert_eq!(
            (
                way.both.item(6).title.as_str(),
                way.both.item(6).title_beside.len()
            ),
            (chosen, 0)
        );
        way.is_in_step();
        // What somebody there writes then is no second text beside it, also where it is the one that was not chosen.
        let other = if chosen == "Ours" { "Theirs" } else { "Ours" };
        for next in [other, "The next"] {
            way.both.minute += 5;
            way.both.card(6).title = next.to_owned();
            way.both.deed(6, Does::Titles, "kim");
            way.both.looks();
            let item = way.both.item(6);
            assert_eq!(
                (item.title.as_str(), item.title_beside.len()),
                (next, 0),
                "{chosen}"
            );
            way.is_in_step();
        }
    }
}

/// The tool gives a text back in a form of its own. It is nobody's words, not when it comes and not when another takes its place.
#[test]
fn a_form_that_the_tool_gives_a_text_is_nobodys() {
    let mut way = Ways::new();
    let takes = |way: &mut Ways, text: &str| {
        let words = Fields {
            description: Some(text.to_owned()),
            ..Fields::default()
        };
        way.both.sets(6, words);
        let all = way.way();
        assert_eq!(all.goes.len(), 1);
        let goes = &all.goes[0];
        way.both
            .went
            .fields
            .insert(goes.card.clone(), goes.fields.clone());
        way.takes(goes);
        way.both.card(6).text = text.replace("* ", "- ");
        way.both.looks();
        way.settles();
        let item = way.both.item(6).clone();
        assert_eq!(
            (item.description.as_str(), item.description_beside.len()),
            (text, 0)
        );
        way.is_in_step();
    };
    takes(&mut way, "* The quay");
    takes(&mut way, "* The quay\n* The gate");
    takes(&mut way, "* The gate");
    // Somebody there goes on from that form.
    way.both.minute += 5;
    way.both.card(6).text = "- The gate, at noon".to_owned();
    way.both.deed(6, Does::Describes, "kim");
    way.both.looks();
    let item = way.both.item(6);
    assert_eq!(
        (item.description.as_str(), item.description_beside.len()),
        ("- The gate, at noon", 0)
    );
    way.is_in_step();
}

/// A title goes, and is taken back here before the answer was read: what was there before goes too.
#[test]
fn a_title_that_is_taken_back_goes_back() {
    let mut way = Ways::new();
    way.both.sets(6, title("In a hurry"));
    let all = way.way();
    all.goes.iter().for_each(|goes| way.takes(goes));
    way.both.sets(6, title("Quay 6"));
    way.both.looks();
    way.settles();
    way.goes();
    assert_eq!(way.both.card(6).title, "Quay 6");
    assert_eq!(way.both.item(6).title, "Quay 6");
    way.is_in_step();
}

/// Who somebody is on the team's board can change: two are found to be one, or somebody is called something else. A comment of theirs
/// that went does not go again.
#[test]
fn a_comment_goes_once_whoever_its_writer_turns_out_to_be() {
    let mut way = Ways::new();
    way.comments(3, "Done.");
    way.goes();
    let before = way.both.item(3).comments[0].by_id.clone();
    let person = brigade_board::people::Person {
        name: "Dana Reed".to_owned(),
        labels: vec![brigade_board::people::PersonLabel {
            label: "dana@example.com".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    way.both.here(|who, _| who.add_person("0123456789abcdef", person));
    let comment = &way.both.item(3).comments[0];
    assert_eq!(comment.by, "Dana Reed");
    assert_ne!(comment.by_id, before);
    way.goes();
    assert_eq!(way.own_notes(3).len(), 1);
}

/// A card comes from a board that nothing goes to onto one that it does. What was written before it came was written for the readers of
/// the first.
#[test]
fn what_was_written_before_a_card_came_onto_a_board_stays_here() {
    let mut way = Ways::new();
    way.since = 0;
    way.comments(6, "For the readers of the other board.");
    way.both.sets(6, title("From before"));
    let item = way.both.item(6).clone();
    let from = |board: &str| {
        let mut from = item.elsewhere.clone().unwrap();
        board.clone_into(&mut from.board_id);
        Fields {
            elsewhere: Some(from),
            ..Fields::default()
        }
    };
    let moves = |way: &mut Ways, board: &str| {
        let theirs = brigade_board::elsewhere::Theirs {
            tool: TRELLO.key.to_owned(),
            ..Default::default()
        };
        let set = from(board);
        way.both.here(|who, _| who.change_there(&item, 0, set, theirs));
    };
    moves(&mut way, "the-other");
    assert_eq!(way.way(), Way::default());
    moves(&mut way, "ferry");
    assert_eq!(way.way(), Way::default());
    way.comments(6, "For whoever reads this one.");
    assert_eq!(way.way().goes[0].notes.len(), 1);
    assert_eq!(way.way().goes[0].set, Set::default());
}

/// Two teams follow one board, and one of them writes to it. For the other that is as if somebody there did it.
#[test]
fn what_went_there_for_another_team_is_news_here() {
    let mut way = Ways::new();
    way.both.sets(6, title("For another team"));
    way.both.sets(7, state(DONE));
    let doing = way.both.goes["Doing"].clone();
    way.both.sets(
        8,
        Fields {
            list: Some(doing),
            ..Fields::default()
        },
    );
    way.comments(6, "They said so.");
    let all = way.way();
    let mut other = Ways::new();
    other.both.minute = way.both.minute;
    other.both.for_others = vec![(at(0), None)];
    all.goes.iter().for_each(|goes| other.takes(goes));
    other.both.looks();
    let item = other.both.item(6);
    assert_eq!(item.title, "For another team");
    let note = &item.comments[0];
    assert_eq!(
        (note.by.as_str(), note.text.contains("They said so.")),
        ("Brigade (sync), on Trello", true)
    );
    assert_eq!(other.both.item(7).state, DONE);
    assert_eq!(other.both.item(8).list_name, "Doing");
    other.is_in_step();
    // Once the board is this team's to write to, what it did before stays what it was.
    other.both.for_others = vec![(at(0), Some(at(other.both.minute)))];
    other.both.minute += 5;
    other.since = other.both.minute;
    other.both.sets(6, title("Ours now"));
    other.goes();
    assert_eq!(other.both.card(6).title, "Ours now");
    assert_eq!(other.both.item(6).comments.len(), 1);
    other.is_in_step();
}

/// Another team wrote there until a moment ago. What the account did then was theirs, and a step that the server remembers as its own is not.
#[test]
fn a_step_that_the_server_remembers_was_for_no_other_team() {
    let mut both = Both::new();
    both.there.deeds = [person(OWN, "Brigade (sync)"), SourcePerson::default()]
        .map(|by| Deed {
            card: "card6".to_owned(),
            does: Does::Moves,
            list: String::new(),
            by,
            is_own: true,
            at: at(5),
            was: None,
            off: None,
        })
        .into();
    let source = with_others(&both.source(), &[(at(0), Some(at(5)))]).unwrap();
    let is_own: Vec<bool> = source.boards[0].deeds.iter().map(|deed| deed.is_own).collect();
    assert_eq!(is_own, [false, true]);
}

/// A comment that is deleted there is gone here too, on a card that has comments of ours.

#[test]
fn a_comment_that_is_deleted_there_is_missed_beside_ours() {
    let mut way = Ways::new();
    way.both.note(6, "theirs1", "The first.");
    way.both.note(6, "theirs2", "The second.");
    way.both.looks();
    way.comments(6, "Ours.");
    way.goes();
    way.both.there.notes.retain(|note| note.id != "theirs1");
    way.both.card(6).comments -= 1;
    way.both.looks();
    let left = way.both.item(6).comments.iter();
    let left: Vec<&str> = left
        .filter(|one| one.theirs.as_ref().is_none_or(|theirs| !theirs.deleted))
        .map(|one| one.text.as_str())
        .collect();
    assert_eq!(left, ["The second.", "Ours."]);
    way.is_in_step();
}

/// A tag goes there, and is taken off here before that was read. The answer does not put it on again, and what somebody there put on
/// meanwhile comes.
#[test]
fn a_tag_that_is_changed_here_meanwhile_stays_changed() {
    let mut way = Ways::new();
    let tags = |tags: &[&str]| Fields {
        tags: Some(tags.iter().map(|tag| (*tag).to_owned()).collect()),
        ..Fields::default()
    };
    way.both.sets(6, tags(&["bug"]));
    let all = way.way();
    way.begins(&all.goes[0]);
    way.both.card(6).labels.push(label("paid"));
    all.goes.iter().for_each(|goes| way.takes(goes));
    assert_eq!(way.both.card(6).labels, [label("paid"), label("bug")]);
    way.both.sets(6, tags(&[]));
    way.both.looks();
    way.settles();
    assert_eq!(way.both.item(6).tags, ["paid"]);
    assert!(way.both.went.tags.is_empty());
    way.goes();
    assert_eq!(way.both.card(6).labels, [label("paid")]);
    way.is_in_step();
}

/// What goes to one list at once stands there in the order that it has here.
#[test]
fn many_that_go_at_once_keep_their_order() {
    let mut way = Ways::new();
    let done = way.both.goes["Doing"].clone();
    for nth in [3, 1, 5, 2] {
        way.both.sets(
            nth,
            Fields {
                list: Some(done.clone()),
                ..Fields::default()
            },
        );
    }
    let here = way.both.row("Doing");
    way.goes();
    assert_eq!(way.both.row_there("Doing"), here);
    let mut orders: Vec<u64> = { way.both.there.cards.iter() }.map(|card| card.order).collect();
    orders.sort_unstable();
    orders.dedup();
    assert_eq!(orders.len(), 20);
    way.is_in_step();
}

/// The title says that a password comes, and the comment is nothing but that.
#[test]
fn a_bare_password_under_its_title_does_not_go() {
    let mut way = Ways::new();
    way.both.sets(6, title("The password of the door"));
    way.goes();
    way.comments(6, "hunter2-Blue!");
    let went = way.goes();
    assert_eq!((went.goes.len(), went.stays[0].why), (0, Stays::Password));
}

fn tags(tags: &[&str]) -> Fields {
    Fields {
        tags: Some(tags.iter().map(|tag| (*tag).to_owned()).collect()),
        ..Fields::default()
    }
}

fn nobody() -> Fields {
    Fields {
        assignee: Some(String::new()),
        assignee_id: Some(String::new()),
        ..Fields::default()
    }
}

fn words(text: &str) -> Fields {
    Fields {
        description: Some(text.to_owned()),
        ..Fields::default()
    }
}

/// The card goes to a board that nobody here follows, is worked on here meanwhile, and comes back.
#[test]
fn what_was_written_while_a_card_was_away_stays_here() {
    let mut way = Ways::new();
    let item = way.both.item(6).clone();
    let stands = |way: &mut Ways, stands: &str| {
        let mut from = item.elsewhere.clone().unwrap();
        stands.clone_into(&mut from.stands);
        let set = Fields {
            elsewhere: Some(from),
            ..Fields::default()
        };
        let theirs = brigade_board::elsewhere::Theirs {
            tool: TRELLO.key.to_owned(),
            ..Default::default()
        };
        way.both.here(|who, _| who.change_there(&item, 0, set, theirs));
    };
    stands(&mut way, brigade_board::elsewhere::MOVED);
    way.comments(6, "Written while it was away.");
    way.both.sets(6, title("Named while it was away"));
    assert_eq!(way.way(), Way::default());
    stands(&mut way, brigade_board::elsewhere::STANDS_OPEN);
    assert_eq!(way.way(), Way::default());
    way.comments(6, "Written since.");
    let all = way.way();
    assert_eq!((all.goes[0].notes.len(), &all.goes[0].set), (1, &Set::default()));
}

/// The first of several things that go to a card is done, and the server is stopped or a later one fails. What is tried again takes
/// nobody else off the card.
#[test]
fn whoever_stays_on_a_card_is_not_taken_off_at_the_next_try() {
    let mut way = Ways::new();
    way.both.card(6).people = vec!["kim".to_owned(), "sam".to_owned()];
    way.both.looks();
    way.both.sets(6, nobody());
    way.both.sets(6, tags(&["bug"]));
    let all = way.way();
    way.begins(&all.goes[0]);
    let mut first = all.goes[0].clone();
    assert_eq!(first.set.people.off, ["kim"]);
    first.set.labels = Turns::default();
    way.takes(&first);
    way.both.looks();
    way.settles();
    way.goes();
    let card = way.both.card(6);
    assert_eq!(
        (&card.people[..], &card.labels[..]),
        (&["sam".to_owned()][..], &[label("bug")][..])
    );
    // Whoever remembers nothing of it takes the next one off: the card says that it is theirs.
    assert_eq!(way.way(), Way::default());
    way.both.is_in_step();
}

/// The same is chosen here twice, and somebody there undid the first.
#[test]
fn what_went_once_goes_again_when_it_is_said_again() {
    let mut way = Ways::new();
    way.both.card(6).people = vec!["kim".to_owned(), "sam".to_owned()];
    way.both.looks();
    way.both.sets(6, nobody());
    way.goes();
    assert_eq!(way.both.card(6).people, ["sam"]);
    way.both.minute += 5;
    way.both.card(6).people = vec!["kim".to_owned()];
    way.both.deed(6, Does::Gives, "sam");
    way.both.looks();
    assert_eq!(way.both.item(6).assignee, "Kim Ortiz");
    way.both.sets(6, nobody());
    way.goes();
    assert!(way.both.card(6).people.is_empty());
    way.is_in_step();
}

/// A tag was to go there and did not, and is taken off here again. That somebody there puts it on later is their doing.
#[test]
fn a_tag_that_did_not_go_is_nobodys_later() {
    let mut way = Ways::new();
    way.both.sets(6, tags(&["bug"]));
    let all = way.way();
    way.begins(&all.goes[0]);
    // No answer came, and the card is read as it is after every try.
    way.both.looks();
    assert!(way.both.went.tags.is_empty());
    way.both.sets(6, tags(&[]));
    way.both.minute += 5;
    way.both.card(6).labels.push(label("bug"));
    way.both.looks();
    assert_eq!(way.both.item(6).tags, ["bug"]);
    way.goes();
    assert_eq!(way.both.card(6).labels, [label("bug")]);
    way.is_in_step();
}

/// Has ours stand there in the tool's own form of it.
fn goes_as_a_form(way: &mut Ways, nth: usize) {
    let all = way.way();
    let goes = all.goes[0].clone();
    way.both
        .went
        .fields
        .insert(goes.card.clone(), goes.fields.clone());
    way.takes(&goes);
    let card = way.both.card(nth);
    card.text = card.text.replace("* ", "- ");
}

/// A picture that stands in a text of ours goes by its name, in a comment too. What stands there then is nobody's edit, and somebody
/// there who goes on from it means what they write.
#[test]
fn a_picture_in_a_text_goes_by_its_name() {
    let mut way = Ways::new();
    let ours = "The quay:\n![quay-3.jpg](file:3f2a9c01d4e87b56)\n![not one](file:3f2a)";
    way.both.sets(6, words(ours));
    let all = way.way();
    let goes = all.goes[0].clone();
    assert_eq!(
        goes.set.text.as_deref(),
        Some("The quay:\nquay-3.jpg\n![not one](file:3f2a)")
    );
    (way.both.went.fields).insert(goes.card.clone(), goes.fields.clone());
    way.takes(&goes);
    way.both.looks();
    way.settles();
    let item = way.both.item(6).clone();
    assert_eq!(
        (item.description.as_str(), item.description_beside.len()),
        (ours, 0)
    );
    way.is_in_step();

    way.both.minute += 5;
    way.both.card(6).text = "The quay, at noon:\nquay-3.jpg".to_owned();
    way.both.deed(6, Does::Describes, "kim");
    way.both.looks();
    assert_eq!(way.both.item(6).description, "The quay, at noon:\nquay-3.jpg");
    way.is_in_step();
}

/// So does each picture in a comment, once, whatever the server remembers of what went.
#[test]
fn a_comment_with_pictures_goes_once_with_their_names() {
    let mut way = Ways::new();
    let text = "Before ![a.png](file:3f2a9c01d4e87b56) and after ![b.png](file:3f2a9c01d4e87b57).";
    way.comments(6, text);
    way.goes();
    let notes = way.own_notes(6);
    assert_eq!(notes.len(), 1);
    assert!(
        format!("{notes:?}").contains("Before a.png and after b.png."),
        "{notes:?}"
    );
    way.goes();
    assert_eq!(way.own_notes(6).len(), 1);
    assert_eq!(way.both.item(6).comments.last().unwrap().text, text);
    way.is_in_step();
}

#[test]
fn a_file_in_a_text_is_found_wherever_it_stands() {
    let is = [
        ("", ""),
        ("a ![b.png](file:0123456789abcdef) c", "a b.png c"),
        ("![a](file:0123456789abcdef)![b](file:0123456789abcdef)", "ab"),
        ("![a ![b](file:0123456789abcdef)", "a ![b"),
        (
            "![a](https://example.com/a.png)",
            "![a](https://example.com/a.png)",
        ),
        (
            "![a](https://example.com) ![b](file:0123456789abcdef)",
            "![a](https://example.com) b",
        ),
        ("![ä](file:0123456789ABCDEF)", "![ä](file:0123456789ABCDEF)"),
        ("![a](file:0123456789äbcdef)", "![a](file:0123456789äbcdef)"),
        ("![a\nb](file:0123456789abcdef)", "![a\nb](file:0123456789abcdef)"),
        ("![", "!["),
    ];
    for (ours, there) in is {
        assert_eq!(with_files(ours, |_| None), there);
    }
}

#[test]
fn a_text_that_went_is_known_whatever_address_its_files_had() {
    let hangs = |id: &str, name: &str| {
        format!("![quay.png](https://trello.com/1/cards/card6/attachments/{id}/download/{name})")
    };
    let is = [
        (format!("a {} b", hangs("f1", "quay.png")), "a quay.png b"),
        (hangs("f1", "a").repeat(2), "quay.pngquay.png"),
        (format!("![a ![b {}", hangs("f1", "a")), "![a ![b quay.png"),
        (
            "![a](https://trello.com/1/cards/card7/attachments/f1/download/a)".to_owned(),
            "![a](https://trello.com/1/cards/card7/attachments/f1/download/a)",
        ),
        (
            "](https://trello.com/1/cards/card6/attachments/f1)".to_owned(),
            "](https://trello.com/1/cards/card6/attachments/f1)",
        ),
        (
            "![a](https://trello.com/1/cards/card6/attachments/".to_owned(),
            "![a](https://trello.com/1/cards/card6/attachments/",
        ),
        (
            "![a](https://trello.com/1/cards/card6/attachments/ü b)".to_owned(),
            "![a](https://trello.com/1/cards/card6/attachments/ü b)",
        ),
    ];
    for (there, named) in is {
        assert_eq!(with_names("card6", &there), named);
    }
}

/// The title of a card changes long after its text went. The form that the tool gave to the text is no news then.
#[test]
fn a_new_title_leaves_the_text_as_it_is() {
    let mut way = Ways::new();
    way.both.sets(6, words("* The quay"));
    goes_as_a_form(&mut way, 6);
    way.both.looks();
    way.settles();
    // What the history has of it is not read any more.
    way.both.there.deeds.clear();
    way.both.minute += 60;
    way.both.card(6).title = "Another".to_owned();
    way.both.deed(6, Does::Titles, "kim");
    way.both.looks();
    let item = way.both.item(6);
    assert_eq!(
        (item.title.as_str(), item.description.as_str()),
        ("Another", "* The quay")
    );
    way.is_in_step();
    way.both.sets(6, title("From here"));
    way.goes();
    assert_eq!(way.both.item(6).description, "* The quay");
    way.is_in_step();
}

fn chooses_words(way: &mut Ways, nth: usize, text: &str) {
    let item = way.both.item(nth).clone();
    let all = item.description_beside.iter().map(|had| had.version.clone());
    let chosen = Fields {
        over: Some(Over {
            description: Some(all.chain([item.description_version.clone()]).collect()),
            ..Over::default()
        }),
        ..words(text)
    };
    way.both.sets(nth, chosen);
}

/// Somebody there writes right before ours lands, which stands there in the tool's own form. Whatever is chosen of the two, or a third,
/// is there then, that form is nobody's text, and what somebody there writes next comes in its place.
#[test]
fn a_form_beside_somebodys_words_is_nobodys_either() {
    for (chosen, is_stopped) in [
        ("* Ours", false),
        ("* Ours", true),
        ("Theirs", false),
        ("* A third", false),
    ] {
        let mut way = Ways::new();
        way.both.sets(6, words("* Ours"));
        let all = way.way();
        way.both.minute += 1;
        way.both.card(6).text = "Theirs".to_owned();
        way.both.deed(6, Does::Describes, "kim");
        way.takes(&all.goes[0]);
        let card = &all.goes[0].card;
        way.both
            .went
            .fields
            .insert(card.clone(), all.goes[0].fields.clone());
        way.both.card(6).text = "- Ours".to_owned();
        way.both.looks();
        way.settles();
        assert_eq!(way.both.item(6).description_beside.len(), 1, "{chosen}");
        assert_eq!(way.way().goes, []);
        chooses_words(&mut way, 6, chosen);
        if is_stopped {
            // It is there, and the server does not know that it is.
            let went = way.both.went.fields.clone();
            goes_as_a_form(&mut way, 6);
            way.both.went.fields = went;
            way.both.looks();
            way.settles();
        }
        goes_as_a_form(&mut way, 6);
        way.both.looks();
        way.settles();
        let there = chosen.replace("* ", "- ");
        assert_eq!(way.both.card(6).text, there);
        let stands = |way: &Ways, text: &str| {
            let item = way.both.item(6);
            let had = (item.description.as_str(), item.description_beside.len());
            assert_eq!(had, (text, 0), "{chosen}");
        };
        stands(&way, chosen);
        way.is_in_step();
        way.both.minute += 15;
        way.both.there.deeds.clear();
        way.both.card(6).text = "The next".to_owned();
        way.both.deed(6, Does::Describes, "kim");
        way.both.looks();
        stands(&way, "The next");
        way.is_in_step();
        // Somebody there takes it back to what stood there before.
        way.both.minute += 5;
        way.both.card(6).text.clone_from(&there);
        way.both.deed(6, Does::Describes, "kim");
        way.both.looks();
        stands(&way, &there);
        way.is_in_step();
    }
}

/// Somebody there takes a title back to what it was, or to a form that the tool gave to an earlier one of ours, before ours was read
/// there: what they did last stands on both sides.
#[test]
fn what_somebody_there_takes_back_after_ours_is_taken_back() {
    let mut way = Ways::new();
    way.both.sets(6, title("In a hurry"));
    let all = way.way();
    way.takes(&all.goes[0]);
    let went = &mut way.both.went.fields;
    went.insert(all.goes[0].card.clone(), all.goes[0].fields.clone());
    way.both.minute += 1;
    way.both.card(6).title = "Quay 6".to_owned();
    way.both.deed(6, Does::Titles, "kim");
    way.both.looks();
    way.settles();
    let item = way.both.item(6);
    assert_eq!((item.title.as_str(), item.title_beside.len()), ("Quay 6", 0));
    way.is_in_step();

    let mut way = Ways::new();
    way.both.sets(6, words("* The quay"));
    goes_as_a_form(&mut way, 6);
    way.both.looks();
    way.settles();
    way.both.minute += 5;
    way.both.sets(6, words("* The gate"));
    let all = way.way();
    way.takes(&all.goes[0]);
    let went = &mut way.both.went.fields;
    went.insert(all.goes[0].card.clone(), all.goes[0].fields.clone());
    way.both.minute += 1;
    way.both.card(6).text = "- The quay".to_owned();
    way.both.deed(6, Does::Describes, "kim");
    way.both.looks();
    way.settles();
    let item = way.both.item(6);
    assert_eq!(
        (item.description.as_str(), item.description_beside.len()),
        ("- The quay", 0)
    );
    way.is_in_step();
}

/// A card is put away and opened again there. The form that the tool gave to its text is nobody's words then either.
#[test]
fn a_form_is_nobodys_also_after_its_card_was_put_away() {
    for is_written in [false, true] {
        let mut way = Ways::new();
        way.both.sets(6, words("* The quay"));
        goes_as_a_form(&mut way, 6);
        way.both.looks();
        way.settles();
        way.both.minute += 5;
        way.both.card(6).archived(true);
        way.both.deed(6, Does::Archives, "kim");
        way.both.looks();
        way.settles();
        if is_written {
            way.both.minute += 5;
            way.both.sets(6, words("* The gate"));
        }
        way.both.there.deeds.clear();
        way.both.minute += 5;
        way.both.card(6).archived(false);
        way.both.deed(6, Does::Opens, "kim");
        way.both.looks();
        way.settles();
        let item = way.both.item(6);
        let text = if is_written { "* The gate" } else { "* The quay" };
        assert_eq!(
            (
                item.state.as_str(),
                item.description.as_str(),
                item.description_beside.len()
            ),
            ("open", text, 0)
        );
        way.goes();
        assert_eq!(
            way.both.card(6).text,
            if is_written { "* The gate" } else { "- The quay" }
        );
        way.is_in_step();
    }
}

/// The same soon after ours went, while the history there still has it: the form is no other text, and ours does not go again.
#[test]
fn a_form_does_not_go_again_when_its_card_is_opened_again_soon() {
    let mut way = Ways::new();
    way.both.sets(6, words("* The quay"));
    goes_as_a_form(&mut way, 6);
    way.both.looks();
    way.settles();
    way.both.minute += 1;
    way.both.card(6).archived(true);
    way.both.deed(6, Does::Archives, "kim");
    way.both.looks();
    way.settles();
    way.both.minute += 1;
    way.both.card(6).archived(false);
    way.both.deed(6, Does::Opens, "kim");
    way.both.looks();
    way.settles();
    let item = way.both.item(6);
    assert_eq!(
        (item.state.as_str(), item.description.as_str()),
        ("open", "* The quay")
    );
    way.is_in_step();
    // What is written here after that goes as ever.
    way.both.minute += 1;
    way.both.sets(6, words("* The gate"));
    way.goes();
    assert_eq!(way.both.card(6).text, "* The gate");
    way.is_in_step();
}

/// A card had no text. Somebody here wrote one and took it off again, and then somebody there writes one: that is the only one.
#[test]
fn a_text_there_stands_beside_none_that_is_empty() {
    let mut way = Ways::new();
    way.both.card(6).text = String::new();
    way.both.sets(6, words("Not yet"));
    way.both.sets(6, words(""));
    way.both.minute += 1;
    way.both.card(6).text = "Theirs".to_owned();
    way.both.deed(6, Does::Describes, "kim");
    way.both.looks();
    let item = way.both.item(6);
    assert_eq!(
        (item.description.as_str(), item.description_beside.len()),
        ("Theirs", 0)
    );
}

/// A card that is to move and cannot be told where yet stands where it stood until then, and one that goes beside it does not get its
/// number: Trello would have the two in any order.
#[test]
fn one_that_goes_beside_a_card_that_still_waits_to_move_gets_a_number_of_its_own() {
    let mut way = Ways::new();
    // Here card 13 goes last, and card 2 right behind card 12, where card 13 still stands there.
    let twelfth = way.both.item(12).id.clone();
    for (nth, spot) in [(13, Spot::Bottom), (2, Spot::Beside(&twelfth, ""))] {
        let (item, list) = (way.both.item(nth).clone(), way.both.goes["Doing"].clone());
        let place = way.both.here.placed(&item, &list, spot).unwrap();
        way.both.sets(
            nth,
            Fields {
                place,
                list: Some(list),
                ..Fields::default()
            },
        );
    }
    assert_eq!(way.both.row("Doing"), [11, 12, 2, 14, 15, 13]);
    way.both.card(13).is_in_part = true;
    way.goes();
    let orders = [2, 13].map(|nth| way.both.card(nth).order);
    assert_ne!(orders[0], orders[1]);
    assert_eq!(way.both.row_there("Doing"), [11, 12, 2, 13, 14, 15]);
    way.both.card(13).is_in_part = false;
    way.goes();
    assert_eq!(way.both.row_there("Doing"), [11, 12, 2, 14, 15, 13]);
    way.is_in_step();
}
