//! What is changed here goes there, once, and nothing goes round in a circle.

#[allow(dead_code)]
mod both;

use both::*;
use brigade_board::change::Fields;
use brigade_board::item::Item;
use brigade_board::place::Spot;
use brigade_board::stands::{DONE, DROPPED, LATER, OPEN};
use brigade_board::versions::Over;
use brigade_connect::back::{Back, Field, Goes, Set, Stayed, Stays, Way, Went, due, marks, way};
use brigade_connect::source::{Deed, Does, Label, SourceNote};
use brigade_connect::trello::TRELLO;

const OWN: &str = "brigade";
const KEY: &[u8] = b"a key";

/// Both boards, and what the server remembers of what went.
struct Ways {
    both: Both,
    went: Went,
    since: i64,
    labels: Vec<(String, Label)>,
}

impl Ways {
    fn new() -> Self {
        Self {
            both: Both::new(),
            went: Went::default(),
            since: 1,
            labels: ["bug", "paid"]
                .map(|name| (format!("id-{name}"), label(name)))
                .into(),
        }
    }

    fn back<'a>(&'a self, went: &'a Went) -> Back<'a> {
        Back {
            tool: TRELLO,
            connection: CONNECTION,
            board: "ferry",
            goes: &self.both.goes,
            since: at(self.since),
            went,
            key: KEY,
        }
    }

    fn way(&self) -> Way {
        way(
            &self.both.here,
            &self.back(&self.went),
            &self.both.there,
            &self.labels,
        )
    }

    /// What Trello does with a request, and what its history has of it.
    fn takes(&mut self, goes: &Goes) {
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
        if let Some(place) = set.place {
            card.order = place.to_bits();
        }
        if set.list.is_some() || set.place.is_some() {
            does.push((Does::Moves, None));
        }
        if let Some(people) = &set.people {
            card.people.clone_from(people);
            does.push((Does::Gives, None));
        }
        if let Some(ids) = &set.labels {
            let of = |id: &String| labels.iter().find(|(had, _)| had == id).unwrap().1.clone();
            card.labels = ids.iter().map(of).collect();
        }
        if let Some(complete) = set.complete.filter(|is| *is != card.is_complete) {
            card.is_complete = complete;
            does.push((Does::Dates, None));
        }
        if let Some(archived) = set.archived.filter(|is| *is != card.is_archived) {
            card.is_archived = archived;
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
            });
        }
        for (text, _) in &goes.notes {
            let nth = self.both.there.notes.len();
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
        for goes in &way.goes {
            self.takes(goes);
            if !goes.fields.is_empty() {
                let had = self.went.fields.entry(goes.card.clone()).or_default();
                had.extend(&goes.fields);
            }
            self.went.notes.extend(goes.notes.iter().map(|(_, mark)| mark));
        }
        self.went.notes.extend(&way.are_there);
        self.both.looks();
        self.settles();
        way
    }

    fn settles(&mut self) {
        let none = Went::default();
        let still = marks(&due(&self.both.here, &self.back(&none)));
        let mut went = self.went.clone();
        went.settle(&still);
        self.went = went;
    }

    /// Nothing more goes and nothing more comes, also for a server that remembers nothing.
    fn is_in_step(&mut self) {
        assert_eq!(self.way(), Way::default());
        let went = std::mem::take(&mut self.went);
        let way = self.way();
        let is_nothing = |goes: &Goes| goes.set == Set::default() && goes.notes.is_empty();
        assert!(way.goes.iter().all(is_nothing) && way.stays.is_empty(), "{way:?}");
        self.went = went;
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
    assert!(!way.both.card(2).is_archived);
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
        (card.is_archived, card.is_complete)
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

#[test]
fn a_list_that_is_put_away_there_takes_no_card_that_is_opened_again() {
    let mut way = Ways::new();
    way.both.sets(6, state(DONE));
    way.goes();
    way.both.there.lists[1].is_archived = true;
    way.both.looks();
    way.both.sets(6, state(OPEN));
    let went = way.goes();
    let no_list = Stayed {
        number: 6,
        why: Stays::NoList,
        field: Some(Field::List),
    };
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

/// Between what goes and what is read of it somebody here changes the same again. The answer of the first takes nothing back.
#[test]
fn what_is_changed_here_again_meanwhile_is_not_undone() {
    let mut way = Ways::new();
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
    assert!(!way.both.card(7).is_archived);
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
    let of = |number, why, field| Stayed { number, why, field };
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
    let of = |number, field| Stayed {
        number,
        why: Stays::Password,
        field,
    };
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
}
