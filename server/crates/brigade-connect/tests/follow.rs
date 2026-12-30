//! What changes at a board there changes on the team's board, once, and what was changed here stands.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::Fields;
use brigade_board::item::Item;
use brigade_board::place::Spot;
use brigade_board::time::Instant;
use brigade_board::write::{Author, File, Refused};
use brigade_connect::arrive::Here;
use brigade_connect::follow::{Following, Prints, board_then, came_in, follow};
use brigade_connect::past::{Of, archived_here, archived_there, past, room_for_archived};
use brigade_connect::right::{KnownAs, put_right};
use brigade_connect::source::{
    Checklist, Deed, Does, Gone, Is, Label, Row, Source, SourceBoard, SourceCard, SourceList, SourceNote,
    SourcePerson, Tick,
};
use brigade_connect::trello::TRELLO;
use brigade_connect::{Answers, Changes, arrive, let_go};

const CONNECTION: &str = "00000000000000ee";
const BROUGHT: i64 = 1_798_700_000;

fn at(minutes: i64) -> Instant {
    Instant {
        seconds: BROUGHT + minutes * 60,
        nanos: 0,
    }
}

fn person(id: &str, name: &str) -> SourcePerson {
    SourcePerson {
        id: id.to_owned(),
        name: name.to_owned(),
        username: id.to_owned(),
    }
}

fn label(name: &str) -> Label {
    Label {
        name: name.to_owned(),
        colour: "red".to_owned(),
    }
}

fn card(nth: usize, list: &str) -> SourceCard {
    SourceCard {
        id: format!("card{nth}"),
        number: i64::try_from(nth).unwrap(),
        link: format!("https://trello.com/c/{nth}"),
        is: Is::Work,
        title: format!("Quay {nth}"),
        text: String::new(),
        list: list.to_owned(),
        order: (nth as u64) << 40,
        is_archived: false,
        is_in_part: false,
        active: String::new(),
        people: Vec::new(),
        labels: Vec::new(),
        unknown_labels: 0,
        checklists: Vec::new(),
        due: None,
        is_complete: false,
        files: 0,
        comments: 0,
        made_at: at(-1000),
        made_by: Some(person("kim", "Kim Ortiz")),
    }
}

/// A board there and the team's board, which are in step until one of them is changed.
struct Both {
    there: SourceBoard,
    here: Board,
    prints: Prints,
    goes: BTreeMap<String, String>,
    followed: BTreeSet<String>,
    minute: i64,
    drawn: u8,
    /// The cards that are read, when not all of them are.
    read: Option<BTreeSet<String>>,
    /// Who somebody there is by the server's own word.
    known: KnownAs,
}

const LISTS: [&str; 4] = ["Ideas", "Next up", "Doing", "Done"];

impl Both {
    fn new() -> Self {
        Self::brought(|text| text)
    }

    /// `writes`: what the files say that the board came with.
    fn brought(writes: impl Fn(String) -> String) -> Self {
        let mut there = SourceBoard {
            id: "ferry".to_owned(),
            name: "Ferry app".to_owned(),
            workspace: "w".to_owned(),
            lists: LISTS
                .iter()
                .map(|name| SourceList {
                    id: (*name).to_owned(),
                    name: (*name).to_owned(),
                    is_archived: false,
                })
                .collect(),
            people: vec![person("kim", "Kim Ortiz"), person("sam", "Sam Reyes")],
            ..SourceBoard::default()
        };
        for (nth, list) in LISTS.iter().enumerate() {
            there.cards.extend((1..=5).map(|of| card(nth * 5 + of, list)));
        }
        let mut both = Self {
            there,
            here: Board::default(),
            prints: Prints::new(),
            goes: BTreeMap::new(),
            followed: BTreeSet::new(),
            minute: 0,
            drawn: 0,
            read: None,
            known: KnownAs::new(),
        };
        let source = both.source();
        let here = Here {
            board: &both.here,
            people: &[],
            known: None,
            connection: CONNECTION,
            read_at: at(0),
            keeps: true,
        };
        let arrival = arrive(&source, &here, &Answers::default());
        both.goes = arrival.shown().goes;
        let mut files = arrival.files(&both.here).unwrap();
        for file in &mut files {
            file.bytes = writes(String::from_utf8(std::mem::take(&mut file.bytes)).unwrap()).into_bytes();
        }
        both.here = board_then(&both.here, &files);
        // The first look takes the prints, and finds nothing else.
        let first = both.looks();
        assert_eq!(first.files, []);
        assert_eq!(first.prints.len(), 20);
        both
    }

    fn source(&self) -> Source {
        let mut board = self.there.clone();
        if let Some(read) = &self.read {
            let cards = std::mem::take(&mut board.cards);
            let (read, others): (Vec<_>, Vec<_>) =
                cards.into_iter().partition(|card| read.contains(&card.id));
            board.cards = read;
            let others = others.into_iter().filter(|card| !card.is_archived);
            let row = |card: SourceCard| Row {
                id: card.id,
                list: card.list,
                order: card.order,
                active: String::new(),
            };
            board.others = others.map(row).collect();
        }
        Source {
            tool: TRELLO,
            boards: vec![board],
        }
    }

    fn look(&self) -> Changes {
        let source = self.source();
        let here = Here {
            board: &self.here,
            people: &[],
            known: Some(&self.known),
            connection: CONNECTION,
            read_at: at(self.minute),
            keeps: true,
        };
        let following = Following {
            goes: &self.goes,
            since: at(0),
            prints: &self.prints,
            key: b"a key",
            followed: &self.followed,
        };
        follow(&source, &here, &following).unwrap()
    }

    /// One look a minute later, with what comes of it.
    fn looks(&mut self) -> Changes {
        self.minute += 1;
        let changes = self.look();
        self.takes(&changes);
        changes
    }

    fn takes(&mut self, changes: &Changes) {
        self.here = board_then(&self.here, &changes.files);
        self.goes.clone_from(&changes.goes);
        for (card, print) in &changes.prints {
            match print {
                Some(print) => self.prints.insert(card.clone(), *print),
                None => self.prints.remove(card),
            };
        }
    }

    fn card(&mut self, nth: usize) -> &mut SourceCard {
        let id = format!("card{nth}");
        self.there.cards.iter_mut().find(|card| card.id == id).unwrap()
    }

    fn item(&self, nth: usize) -> &Item {
        let id = format!("card{nth}");
        let mut items = self.here.items();
        items
            .find(|item| item.elsewhere.as_ref().is_some_and(|from| from.id == id))
            .unwrap()
    }

    /// Somebody of the team changes a work item here.
    fn here(&mut self, write: impl FnOnce(&mut Author<'_>, &Board) -> Result<File, Refused>) {
        self.minute += 1;
        self.drawn += 1;
        let drawn = self.drawn;
        let mut random = |out: &mut [u8]| out.fill(drawn);
        let mut author = Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: at(self.minute),
            random: &mut random,
        };
        let file = write(&mut author, &self.here).unwrap();
        self.here = board_then(&self.here, &[file]);
    }

    fn sets(&mut self, nth: usize, set: Fields) {
        let item = self.item(nth).clone();
        self.here(|who, _| who.change(&item, Some(set), ""));
    }

    fn deed(&mut self, nth: usize, does: Does, by: &str) {
        let at = at(self.minute);
        let list = match does {
            Does::Moves => self.card(nth).list.clone(),
            _ => String::new(),
        };
        self.there.deeds.push(Deed {
            card: format!("card{nth}"),
            does,
            list,
            by: person(by, if by == "kim" { "Kim Ortiz" } else { "Sam Reyes" }),
            at,
        });
    }

    fn note(&mut self, nth: usize, id: &str, text: &str) {
        let at = at(self.minute + 1);
        self.card(nth).comments += 1;
        self.there.notes.push(SourceNote {
            id: id.to_owned(),
            card: format!("card{nth}"),
            by: person("kim", "Kim Ortiz"),
            is_own: false,
            at,
            changed_at: None,
            text: text.to_owned(),
        });
    }

    /// Moves a card to a list, before the one that is `nth` there.
    fn moves(&mut self, card: usize, list: &str, nth: usize) {
        let id = format!("card{card}");
        let from = self.there.cards.iter().position(|card| card.id == id).unwrap();
        let mut moved = self.there.cards.remove(from);
        list.clone_into(&mut moved.list);
        let row: Vec<usize> = (0..self.there.cards.len())
            .filter(|at| self.there.cards[*at].list == list)
            .collect();
        let nth = nth.min(row.len());
        let before = |at: usize| row.get(at).map(|at| self.there.cards[*at].order);
        let (lo, hi) = (nth.checked_sub(1).and_then(before), before(nth));
        moved.order = match (lo, hi) {
            (lo, Some(hi)) => u64::midpoint(lo.unwrap_or_default(), hi),
            (lo, None) => lo.unwrap_or_default() + (1 << 40),
        };
        let to = row.get(nth).copied().or_else(|| row.last().map(|at| at + 1));
        self.there
            .cards
            .insert(to.unwrap_or(self.there.cards.len()), moved);
    }

    /// The cards of a list here in their order, by their numbers there.
    fn row(&self, name: &str) -> Vec<i64> {
        let list = self
            .here
            .lists
            .current
            .iter()
            .find(|list| list.name == name)
            .unwrap();
        let mut items: Vec<&Item> = self.here.items().filter(|item| item.list == list.key).collect();
        items.sort_by_key(|item| item.standing());
        items
            .iter()
            .map(|item| item.elsewhere.as_ref().map_or(0, |from| from.number))
            .collect()
    }

    fn row_there(&self, name: &str) -> Vec<i64> {
        let cards = self.there.cards.iter();
        cards
            .filter(|card| card.list == name && !card.is_archived)
            .map(|card| card.number)
            .collect()
    }

    /// Nothing more comes of the same answers, with the prints and without them.
    fn is_in_step(&mut self) {
        assert!(self.look().is_empty(), "a second look: {:?}", texts(&self.look()));
        let prints = std::mem::take(&mut self.prints);
        assert_eq!(texts(&self.look()), [""; 0], "without the prints");
        self.prints = prints;
    }
}

fn texts(changes: &Changes) -> Vec<String> {
    changes
        .files
        .iter()
        .map(|file| String::from_utf8(file.bytes.clone()).unwrap())
        .collect()
}

fn said(item: &Item) -> Vec<(String, String)> {
    let events = item.history.iter().skip(1);
    events
        .map(|event| (event.by.clone(), event.what.clone()))
        .collect()
}

fn title(text: &str) -> Fields {
    Fields {
        title: Some(text.to_owned()),
        ..Fields::default()
    }
}

#[test]
fn what_somebody_changed_there_is_so_here_under_their_name() {
    let mut both = Both::new();
    both.minute = 10;
    let changed = both.card(6);
    "The gate opens late".clone_into(&mut changed.title);
    "On Sundays.".clone_into(&mut changed.text);
    changed.labels = vec![label("bug")];
    changed.people = vec!["sam".to_owned()];
    changed.checklists = vec![Checklist {
        name: "Try it".to_owned(),
        items: vec![Tick {
            text: "On a phone".to_owned(),
            is_done: true,
        }],
    }];
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Titles, "kim");
    both.deed(6, Does::Describes, "kim");
    both.deed(6, Does::Moves, "sam");
    let changes = both.looks();
    assert_eq!((changes.files.len(), changes.cards), (3, 1));
    let item = both.item(6);
    assert_eq!(
        (item.title.as_str(), item.description.as_str()),
        ("The gate opens late", "On Sundays.")
    );
    assert_eq!(
        (item.list_name.as_str(), item.assignee.as_str()),
        ("Doing", "Sam Reyes")
    );
    assert_eq!(item.tags, ["bug"]);
    let from = item.elsewhere.as_ref().unwrap();
    assert_eq!(
        (from.list.as_str(), from.tags.as_slice()),
        ("Doing", &["bug".to_owned()][..])
    );
    assert_eq!(from.added.as_ref().unwrap().ticks[0].name, "Try it");
    let of = |by: &str, what: &str| (by.to_owned(), what.to_owned());
    assert_eq!(
        said(item),
        [
            of("Kim Ortiz, on Trello", "retitled; description changed"),
            of("Sam Reyes, on Trello", "moved to Doing"),
            of("", "assigned to Sam Reyes; tagged bug; changed on Trello"),
        ]
    );
    assert!(
        item.history
            .iter()
            .skip(1)
            .all(|event| !event.theirs.as_ref().unwrap().old),
        "it is news"
    );
    assert_eq!(both.row("Doing"), [6, 11, 12, 13, 14, 15]);
    both.is_in_step();
}

#[test]
fn what_was_changed_here_stands_while_nothing_changes_there() {
    let mut both = Both::new();
    let doing = both.goes["Doing"].clone();
    both.sets(
        6,
        Fields {
            title: Some("As we call it".to_owned()),
            list: Some(doing),
            tags: Some(vec!["ours".to_owned()]),
            assignee: Some("dana@example.com".to_owned()),
            ..Fields::default()
        },
    );
    assert!(both.look().is_empty());
    // A change there of something else leaves all of that as it is.
    "More of it.".clone_into(&mut both.card(6).text);
    both.card(6).labels = vec![label("bug")];
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (item.title.as_str(), item.list_name.as_str()),
        ("As we call it", "Doing")
    );
    assert_eq!(
        (item.assignee.as_str(), item.description.as_str()),
        ("dana@example.com", "More of it.")
    );
    assert_eq!(item.tags, ["ours", "bug"]);
    both.is_in_step();
    // The label is taken off there, and what was put on here stays.
    both.card(6).labels.clear();
    both.looks();
    assert_eq!(both.item(6).tags, ["ours"]);
    both.is_in_step();
}

#[test]
fn a_tag_that_was_taken_off_here_does_not_come_back_with_another() {
    let mut both = Both::new();
    both.card(1).labels = vec![label("bug"), label("later")];
    both.looks();
    both.sets(
        1,
        Fields {
            tags: Some(vec!["later".to_owned()]),
            ..Fields::default()
        },
    );
    both.card(1).labels.push(label("paid"));
    both.looks();
    assert_eq!(both.item(1).tags, ["later", "paid"]);
    both.is_in_step();
}

#[test]
fn a_text_that_was_changed_on_both_sides_stands_twice() {
    let mut both = Both::new();
    both.sets(3, title("As we call it"));
    "As they call it".clone_into(&mut both.card(3).title);
    both.looks();
    let item = both.item(3);
    assert_eq!(item.title, "As they call it");
    let beside: Vec<&str> = item.title_beside.iter().map(|had| had.text.as_str()).collect();
    assert_eq!(beside, ["As we call it"]);
    both.is_in_step();
    // Changed there alone, nothing stands beside it.
    "Another".clone_into(&mut both.card(4).title);
    both.looks();
    "One more".clone_into(&mut both.card(4).title);
    both.looks();
    assert_eq!(both.item(4).title, "One more");
    assert!(both.item(4).title_beside.is_empty());
}

fn to_list(both: &Both, name: &str) -> Fields {
    Fields {
        list: Some(both.goes[name].clone()),
        ..Fields::default()
    }
}

/// Trello did not answer for hours, and meanwhile both sides changed one thing: the later one holds, whichever comes later.
#[test]
fn of_two_who_changed_one_thing_the_later_one_holds() {
    let mut both = Both::new();
    let (kim, sam) = (person("kim", "Kim Ortiz"), person("sam", "Sam Reyes"));
    both.there.people = vec![kim, sam];
    both.minute = 10;
    for nth in [6, 7] {
        both.moves(nth, "Doing", 0);
        both.deed(nth, Does::Moves, "kim");
    }
    both.card(9).is_archived = true;
    both.deed(9, Does::Archives, "kim");
    both.minute = 200;
    let done = to_list(&both, "Done");
    both.sets(6, done);
    let later = Fields {
        state: Some("later".to_owned()),
        ..Fields::default()
    };
    both.sets(9, later);
    both.looks();
    let is = |both: &Both, nth: usize| {
        let item = both.item(nth);
        let there = &item.elsewhere.as_ref().unwrap();
        (
            item.list_name.clone(),
            there.list.clone(),
            item.state.clone(),
            there.stands.clone(),
        )
    };
    let so = |here: &str, there: &str, state: &str, stands: &str| {
        (
            here.to_owned(),
            there.to_owned(),
            state.to_owned(),
            stands.to_owned(),
        )
    };
    assert_eq!(is(&both, 6), so("Done", "Doing", "open", "open"));
    assert_eq!(is(&both, 7), so("Doing", "Doing", "open", "open"));
    assert_eq!(is(&both, 9), so("Next up", "Next up", "later", "archived"));
    // It is said as what it is, a work item that is elsewhere here than there, and stays so.
    let apart = brigade_connect::follow::differs(both.item(6)).unwrap();
    assert_eq!((apart.here, apart.there), ("Done", "Doing"));
    assert_eq!(both.looks().files, []);
    // Moved once more there, that is the later one, also back to where it was before all of this.
    both.minute = 300;
    both.moves(6, "Next up", 0);
    both.deed(6, Does::Moves, "kim");
    both.looks();
    assert_eq!(is(&both, 6), so("Next up", "Next up", "open", "open"));
}

/// The server wrote what a look came to and was ended before it kept the prints.
#[test]
fn what_was_written_already_undoes_nothing_that_was_changed_here_since() {
    let mut both = Both::new();
    let old = both.prints.clone();
    both.moves(6, "Doing", 0);
    "Theirs".clone_into(&mut both.card(6).title);
    "Their text".clone_into(&mut both.card(6).text);
    both.looks();
    both.prints = old;
    let set = Fields {
        title: Some("Ours, later".to_owned()),
        description: Some("Our text".to_owned()),
        ..to_list(&both, "Done")
    };
    both.sets(6, set);
    assert_eq!(texts(&both.looks()), [""; 0]);
    let item = both.item(6);
    assert_eq!(
        (item.list_name.as_str(), item.title.as_str()),
        ("Done", "Ours, later")
    );
    assert_eq!(
        (item.description.as_str(), item.title_beside.len()),
        ("Our text", 0)
    );
}

/// Another person is put on a card beside the one who has it: the work item stays with whoever it was given to here.
#[test]
fn a_second_person_there_takes_a_card_from_nobody_here() {
    let mut both = Both::new();
    both.there.people = vec![person("kim", "Kim Ortiz"), person("sam", "Sam Reyes")];
    both.card(6).people = vec!["kim".to_owned()];
    both.looks();
    let set = Fields {
        assignee: Some("Dana Reed".to_owned()),
        assignee_id: Some(String::new()),
        ..Fields::default()
    };
    both.sets(6, set);
    both.card(6).people.push("sam".to_owned());
    both.looks();
    let item = both.item(6);
    assert_eq!(item.assignee, "Dana Reed");
    assert_eq!(item.elsewhere.as_ref().unwrap().people.len(), 2);
}

/// A card goes to another board that is followed too, and comes back to the list that it was in.
#[test]
fn a_card_that_was_on_another_board_meanwhile_is_where_it_is_there() {
    let mut both = Both::new();
    both.followed.insert("other".to_owned());
    let nth = both
        .there
        .cards
        .iter()
        .position(|card| card.id == "card6")
        .unwrap();
    let mut card = both.there.cards.remove(nth);
    both.there.gone.push(Gone {
        card: card.id.clone(),
        to: Some(("other".to_owned(), "Other".to_owned())),
    });
    both.looks();
    let had = std::mem::replace(&mut card.list, "other-doing".to_owned());
    let list = SourceList {
        id: "other-doing".to_owned(),
        name: "Doing".to_owned(),
        is_archived: false,
    };
    let other = SourceBoard {
        id: "other".to_owned(),
        name: "Other".to_owned(),
        workspace: both.there.workspace.clone(),
        lists: vec![list],
        cards: vec![card.clone()],
        ..SourceBoard::default()
    };
    let source = Source {
        tool: TRELLO,
        boards: vec![other],
    };
    both.minute += 1;
    let here = Here {
        board: &both.here,
        people: &[],
        known: None,
        connection: CONNECTION,
        read_at: at(both.minute),
        keeps: true,
    };
    let following = Following {
        goes: &[("other-doing".to_owned(), both.goes["Doing"].clone())].into(),
        since: at(0),
        prints: &Prints::new(),
        key: b"a key",
        followed: &both.followed,
    };
    let changes = follow(&source, &here, &following).unwrap();
    both.here = board_then(&both.here, &changes.files);
    assert_eq!(both.item(6).list_name, "Doing");

    card.list = had;
    both.there.gone.clear();
    both.there.cards.insert(nth, card);
    both.looks();
    let item = both.item(6);
    let there = item.elsewhere.as_ref().unwrap();
    assert_eq!(
        (there.board_id.as_str(), there.list.as_str()),
        (both.there.id.as_str(), "Next up")
    );
    assert_eq!(item.list_name, "Next up");
}

/// Two labels that would come to one tag are told apart by all the labels of the board, also when only some cards are read.
#[test]
fn a_label_has_the_same_tag_whichever_cards_are_read() {
    let mut both = Both::new();
    both.card(1).labels = vec![label("web shop")];
    both.card(2).labels = vec![label("web, shop")];
    both.looks();
    let had = both.item(2).tags.clone();
    assert_ne!(both.item(1).tags, had);
    both.there.labels = brigade_connect::arrive::labels_of(&both.there);
    both.card(3).labels = vec![label("web, shop")];
    both.read = Some(["card3".to_owned()].into());
    both.looks();
    assert_eq!(both.item(3).tags, had);
}

#[test]
fn an_update_that_reads_a_text_otherwise_changes_no_card() {
    let mut both = Both::new();
    // As if the release before had come to another text of the same card, and somebody has written over it since.
    both.sets(2, title("As we call it"));
    let item = both.item(2).clone();
    let theirs = item.created_theirs.clone().unwrap();
    both.here(|who, _| who.change_there(&item, 0, title("Quay 2 as it was read once"), theirs));
    // The print that it kept then is beside that change.
    let print = serde_json::to_value(both.prints["card2"]).unwrap();
    let parts = print.as_str().unwrap();
    let print = format!("{}{:016x}", &parts[..parts.len() - 16], both.item(2).said.so_far);
    both.prints
        .insert("card2".to_owned(), serde_json::from_value(print.into()).unwrap());
    both.sets(2, title("As we call it now"));
    assert!(both.look().is_empty());
    // Without the prints it cannot be told, and then both texts stand.
    both.prints.clear();
    both.looks();
    let item = both.item(2);
    assert_eq!((item.title.as_str(), item.title_beside.len()), ("Quay 2", 2));
}

#[test]
fn a_comment_comes_changes_and_goes() {
    let mut both = Both::new();
    both.note(2, "n1", "Is it the lock?");
    both.note(2, "n2", "No.");
    both.looks();
    let texts_of =
        |both: &Both| -> Vec<String> { both.item(2).comments.iter().map(|one| one.text.clone()).collect() };
    assert_eq!(texts_of(&both), ["Is it the lock?", "No."]);
    assert!(!both.item(2).comments[0].theirs.as_ref().unwrap().old);
    // The page lists each of them once.
    let came: Vec<&str> = came_in(&both.here, TRELLO.key, 9)
        .iter()
        .map(|one| one.what)
        .collect();
    assert_eq!(came, ["commented", "commented"]);
    both.is_in_step();
    "Is it the hinge?".clone_into(&mut both.there.notes[0].text);
    both.looks();
    assert_eq!(texts_of(&both), ["Is it the hinge?", "No."]);
    // The tool says that there are two and gives one: nothing was deleted.
    let had = both.there.notes.remove(1);
    both.looks();
    assert_eq!(texts_of(&both), ["Is it the hinge?", "No."]);
    both.card(2).comments = 1;
    both.looks();
    assert!(both.item(2).comments[1].theirs.as_ref().unwrap().deleted);
    assert_eq!(texts_of(&both), ["Is it the hinge?", ""]);
    both.is_in_step();
    // Its writer left the board there: what they wrote stays.
    drop(had);
    both.there.people.retain(|one| one.id != "kim");
    both.looks();
    assert_eq!(texts_of(&both), ["Is it the hinge?", ""]);
    both.is_in_step();
}

#[test]
fn a_card_of_our_own_account_s_words_is_no_news() {
    let mut both = Both::new();
    both.note(2, "own", "Moved by Brigade.");
    both.there.notes[0].is_own = true;
    both.looks();
    assert!(both.item(2).comments.is_empty());
}

#[test]
fn an_archived_card_ends_and_one_that_is_opened_again_goes_on() {
    let mut both = Both::new();
    both.minute = 5;
    both.card(16).is_archived = true;
    both.deed(16, Does::Archives, "sam");
    both.card(1).is_archived = true;
    both.looks();
    assert_eq!(
        (both.item(16).state.as_str(), both.item(1).state.as_str()),
        ("done", "ended")
    );
    assert_eq!(
        said(both.item(16)),
        [(
            "Sam Reyes, on Trello".to_owned(),
            "ended: done; archived on Trello".to_owned()
        )]
    );
    both.is_in_step();
    // Whatever else is said of an archived card is not read.
    both.card(1).title.clear();
    assert!(both.look().is_empty());
    "Quay 1 again".clone_into(&mut both.card(1).title);
    both.card(1).is_archived = false;
    both.looks();
    assert_eq!(
        (both.item(1).state.as_str(), both.item(1).title.as_str()),
        ("open", "Quay 1 again")
    );
    both.is_in_step();
    // One that somebody here ended for a reason of their own stays ended, unless somebody there is known to have opened it later.
    for (nth, by, then) in [(2, None, "dropped"), (3, Some("kim"), "open")] {
        let set = Fields {
            state: Some("dropped".to_owned()),
            ..Fields::default()
        };
        both.sets(nth, set);
        both.card(nth).is_archived = true;
        both.looks();
        assert_eq!(both.item(nth).state, "dropped");
        both.card(nth).is_archived = false;
        both.minute += 1;
        if let Some(by) = by {
            both.deed(nth, Does::Opens, by);
        }
        both.looks();
        assert_eq!(both.item(nth).state, then);
        both.is_in_step();
    }
}

#[test]
fn the_cards_of_an_archived_list_end_with_it() {
    let mut both = Both::new();
    both.there.lists[3].is_archived = true;
    let changes = both.looks();
    assert_eq!(changes.cards, 5);
    assert!((16..=20).all(|nth| both.item(nth).state == "done"));
    both.is_in_step();
}

/// Many finish a card by marking it and archiving it in one step, from whatever list it is in, and archive a list of finished ones.
#[test]
fn a_card_that_is_marked_complete_ends_as_done_from_any_list() {
    let state = |both: &Both, nth| both.item(nth).state.clone();
    let mut both = Both::new();
    both.minute = 5;
    both.card(6).is_complete = true;
    both.looks();
    assert_eq!(state(&both, 6), "open", "the mark alone ends nothing");
    both.card(6).is_archived = true;
    both.card(7).is_complete = true;
    both.card(7).is_archived = true;
    both.deed(7, Does::Archives, "sam");
    both.card(8).is_archived = true;
    both.looks();
    assert_eq!([6, 7, 8].map(|nth| state(&both, nth)), ["done", "done", "ended"]);
    assert_eq!(
        said(both.item(7)).last().unwrap(),
        &(
            "Sam Reyes, on Trello".to_owned(),
            "ended: done; archived on Trello".to_owned()
        )
    );
    both.is_in_step();
    both.card(6).is_archived = false;
    both.looks();
    assert_eq!(state(&both, 6), "open");
    // The mark of each card counts, where their list is archived with all of them.
    both.card(1).is_complete = true;
    both.there.lists[0].is_archived = true;
    both.looks();
    assert_eq!([1, 2].map(|nth| state(&both, nth)), ["done", "ended"]);
    both.is_in_step();
    // A card that is deleted was not finished by that, and one that somebody here ended keeps how.
    both.card(9).is_complete = true;
    both.card(10).is_complete = true;
    both.looks();
    both.sets(
        10,
        Fields {
            state: Some("dropped".to_owned()),
            ..Fields::default()
        },
    );
    both.card(10).is_archived = true;
    both.there.cards.retain(|card| card.id != "card9");
    both.there.gone.push(Gone {
        card: "card9".to_owned(),
        to: None,
    });
    both.looks();
    assert_eq!([9, 10].map(|nth| state(&both, nth)), ["ended", "dropped"]);
    both.is_in_step();
}

#[test]
fn a_card_ends_only_where_the_tool_says_that_it_is_gone() {
    let mut both = Both::new();
    let gone = |both: &mut Both, nth: usize| both.there.cards.retain(|card| card.id != format!("card{nth}"));
    for nth in [1, 2, 3, 4] {
        gone(&mut both, nth);
    }
    assert!(both.look().is_empty(), "they are merely missing");
    both.sets(2, title("We work on it"));
    both.followed.insert("other".to_owned());
    let to = |nth: usize, to: Option<(&str, &str)>| Gone {
        card: format!("card{nth}"),
        to: to.map(|(id, name)| (id.to_owned(), name.to_owned())),
    };
    both.there.gone = vec![
        to(1, None),
        to(2, None),
        to(3, Some(("strange", "Quays"))),
        to(4, Some(("other", "Followed"))),
    ];
    both.looks();
    let is = |nth: usize| {
        let item = both.item(nth);
        let from = item.elsewhere.as_ref().unwrap();
        (item.state.as_str(), from.stands.as_str(), from.board.as_str())
    };
    assert_eq!(is(1), ("ended", "deleted", "Ferry app"));
    assert_eq!(
        is(2),
        ("open", "deleted", "Ferry app"),
        "somebody here works on it"
    );
    assert_eq!(is(3), ("ended", "moved", "Quays"));
    assert_eq!(
        is(4),
        ("open", "open", "Followed"),
        "the board that it went to tells of the rest"
    );
    both.is_in_step();
}

#[test]
fn a_new_card_comes_to_its_place_and_is_news() {
    let mut both = Both::new();
    both.minute = 5;
    let mut new = card(21, "Next up");
    new.made_at = at(5);
    both.there.cards.push(new);
    both.moves(21, "Next up", 2);
    both.looks();
    assert_eq!(both.row("Next up"), [6, 7, 21, 8, 9, 10]);
    let item = both.item(21);
    assert!(!item.created_theirs.as_ref().unwrap().old);
    assert_eq!(item.created_by, "Kim Ortiz, on Trello");
    both.is_in_step();
}

#[test]
fn a_new_list_comes_with_its_first_card_and_one_that_was_taken_off_here_stays_off() {
    let mut both = Both::new();
    both.there.lists.insert(
        2,
        SourceList {
            id: "blocked".to_owned(),
            name: "Blocked".to_owned(),
            is_archived: false,
        },
    );
    assert!(both.look().files.is_empty(), "there is nothing in it");
    both.moves(6, "blocked", 0);
    both.looks();
    let names: Vec<&str> = both
        .here
        .lists
        .current
        .iter()
        .map(|list| list.name.as_str())
        .collect();
    assert_eq!(names, ["Ideas", "Next up", "Blocked", "Doing", "Done"]);
    assert_eq!(both.row("Blocked"), [6]);
    both.is_in_step();
    // The team takes it off its board, once nothing is in it.
    let doing = both.goes["Doing"].clone();
    both.sets(
        6,
        Fields {
            list: Some(doing),
            ..Fields::default()
        },
    );
    let left: Vec<_> = both
        .here
        .lists
        .current
        .iter()
        .filter(|list| list.name != "Blocked")
        .cloned()
        .collect();
    both.here(|who, board| who.set_lists(board, &left));
    "Still blocked there".clone_into(&mut both.card(6).title);
    both.looks();
    assert_eq!(both.here.lists.current.len(), 4);
    assert_eq!(
        (both.item(6).list_name.as_str(), both.item(6).title.as_str()),
        ("Doing", "Still blocked there")
    );
}

#[test]
fn a_place_that_was_chosen_here_stands_beside_the_order_there() {
    let mut both = Both::new();
    let item = both.item(10).clone();
    let list = item.list.clone();
    both.here(|who, board| Ok(who.place(board, &item, &list, Spot::Top)?.unwrap()));
    assert_eq!(both.row("Next up"), [10, 6, 7, 8, 9]);
    assert!(both.look().is_empty());
    both.moves(6, "Next up", 2);
    let changes = both.looks();
    assert_eq!(changes.cards, 1, "one card was moved");
    assert_eq!(both.row("Next up"), [10, 7, 8, 6, 9]);
    both.is_in_step();
}

#[test]
fn a_list_that_was_sorted_there_is_so_here() {
    let mut both = Both::new();
    for (nth, card) in both
        .there
        .cards
        .iter_mut()
        .filter(|card| card.list == "Doing")
        .enumerate()
    {
        card.order = 9000 - nth as u64;
    }
    both.there.cards[10..15].reverse();
    let changes = both.looks();
    assert_eq!(changes.cards, 4, "one keeps its place");
    assert_eq!(both.row("Doing"), [15, 14, 13, 12, 11]);
    both.is_in_step();
}

/// Numbers that are the same in every run.
struct Choices(u64);

impl Choices {
    fn of(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % most as u64).unwrap()
    }
}

/// A card that no answer has a word of did not end: it is said which, so that it is asked for by itself.
#[test]
fn a_card_that_nothing_is_said_of_is_asked_for() {
    let mut both = Both::new();
    let taken = both.there.cards.remove(3);
    let looked = both.looks();
    assert_eq!((looked.files.len(), looked.unsure), (0, vec![taken.id.clone()]));
    assert_eq!(both.item(4).state, "open");
    both.there.gone.push(Gone {
        card: taken.id,
        to: None,
    });
    let looked = both.looks();
    assert!(looked.unsure.is_empty());
    assert_eq!(both.item(4).state, "ended");
    assert_eq!(both.looks().files, []);
}

/// It went to a board that nobody follows, somebody opened it again here, and it came back there, marked and archived, before
/// anybody looked: of a card whose answer has no more than where it is, how it ended is asked for first.
#[test]
fn a_card_that_came_back_and_ended_there_is_read_whole_before_it_ends() {
    let mut both = Both::new();
    both.minute = 5;
    let taken = both.there.cards.remove(5);
    both.there.gone.push(Gone {
        card: taken.id.clone(),
        to: Some(("other".to_owned(), "Workshop".to_owned())),
    });
    both.looks();
    assert_eq!(both.item(6).elsewhere.as_ref().unwrap().stands, "moved");
    both.minute += 1;
    both.sets(
        6,
        Fields {
            state: Some("open".to_owned()),
            ..Fields::default()
        },
    );
    both.minute += 1;
    both.there.gone.clear();
    both.there.cards.push(SourceCard {
        is_archived: true,
        is_in_part: true,
        ..taken
    });
    assert_eq!(both.looks().unsure, ["card6"]);
    assert_eq!(both.item(6).state, "open");
    both.card(6).is_in_part = false;
    both.card(6).is_complete = true;
    assert!(both.looks().unsure.is_empty());
    let item = both.item(6);
    let stands = item.elsewhere.as_ref().unwrap().stands.as_str();
    assert_eq!((item.state.as_str(), stands), ("done", "archived"));
    both.is_in_step();
}

/// Whatever is changed there, and however much of it before anybody looks, the board here ends as the one there is; and a look
/// at the same answers changes nothing.
#[test]
fn any_changes_there_end_in_step() {
    for seed in 1..=60 {
        let mut choices = Choices(seed * 7919);
        let mut both = Both::new();
        for _ in 0..12 {
            // Now and then only the cards that changed are read.
            let mut touched = BTreeSet::new();
            for _ in 0..=choices.of(5) {
                let nth = 1 + choices.of(20);
                touched.insert(format!("card{nth}"));
                match choices.of(8) {
                    0..=2 => both.moves(nth, LISTS[choices.of(4)], choices.of(6)),
                    3 => both.card(nth).title = format!("Pier {}", choices.of(50)),
                    4 => {
                        let labels = ["bug", "Later", "paid", "old"];
                        let kept = labels.iter().filter(|_| choices.of(2) == 0);
                        both.card(nth).labels = kept.map(|name| label(name)).collect();
                    }
                    5 => {
                        let people = ["kim", "sam"].iter().filter(|_| choices.of(2) == 0);
                        both.card(nth).people = people.map(|id| (*id).to_owned()).collect();
                    }
                    6 => both.card(nth).is_archived ^= true,
                    _ => both.card(nth).text = format!("It is {}.", choices.of(50)),
                }
            }
            both.read = (choices.of(2) == 0).then_some(touched);
            if choices.of(6) == 0 {
                both.prints.clear();
                both.read = None;
            }
            let looked = both.looks();
            assert!(looked.unsure.is_empty(), "seed {seed}: {:?}", looked.unsure);
            both.read = None;
            for card in both.there.cards.clone().iter().filter(|card| !card.is_archived) {
                let nth = usize::try_from(card.number).unwrap();
                let item = both.item(nth);
                assert_eq!(
                    (&item.title, &item.description),
                    (&card.title, &card.text),
                    "seed {seed}, card {nth}"
                );
                assert_eq!(
                    (&item.list_name, item.state.as_str()),
                    (&card.list, "open"),
                    "seed {seed}, card {nth}"
                );
                let mut tags = item.tags.clone();
                tags.sort();
                let mut labels: Vec<String> = card.labels.iter().map(|label| label.name.clone()).collect();
                labels.sort();
                assert_eq!(tags, labels, "seed {seed}, card {nth}");
                let first = card
                    .people
                    .first()
                    .map_or("", |id| if id == "kim" { "Kim Ortiz" } else { "Sam Reyes" });
                assert_eq!(item.assignee, first, "seed {seed}, card {nth}");
                assert!(item.title_beside.is_empty() && item.description_beside.is_empty());
            }
            for list in LISTS {
                let open: Vec<i64> = both
                    .row(list)
                    .into_iter()
                    .filter(|number| both.item(usize::try_from(*number).unwrap()).state == "open")
                    .collect();
                assert_eq!(open, both.row_there(list), "seed {seed}, {list}");
            }
            both.is_in_step();
        }
    }
}

/// Written, prints not kept (round two failed), then put back there.
#[test]
fn put_back_there_after_a_look_whose_prints_were_not_kept() {
    let mut both = Both::new();
    let old = both.prints.clone();
    both.moves(6, "Doing", 0);
    "Theirs".clone_into(&mut both.card(6).title);
    both.looks();
    both.prints = old;
    let order = 6_u64 << 40;
    both.moves(6, "Next up", 0);
    both.card(6).order = order;
    "Quay 6".clone_into(&mut both.card(6).title);
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (item.list_name.as_str(), item.title.as_str()),
        ("Next up", "Quay 6")
    );
}

/// Both move it to the same list, here a little later.
#[test]
fn both_did_the_same_and_it_differs_from_nothing() {
    let mut both = Both::new();
    both.there.people = vec![person("kim", "Kim Ortiz"), person("sam", "Sam Reyes")];
    both.minute = 10;
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Moves, "kim");
    both.minute = 12;
    let set = to_list(&both, "Doing");
    both.sets(6, set);
    both.looks();
    assert_eq!(both.item(6).list_name, "Doing");
    assert_eq!(both.item(6).elsewhere.as_ref().unwrap().list, "Doing");
    assert_eq!(brigade_connect::follow::differs(both.item(6)), None);
}

/// A loser, then here it is put back: the card is elsewhere, and that is said.
#[test]
fn a_loser_and_then_back_here_differs() {
    let mut both = Both::new();
    both.minute = 10;
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Moves, "kim");
    both.minute = 12;
    let set = to_list(&both, "Done");
    both.sets(6, set);
    both.looks();
    let set = to_list(&both, "Next up");
    both.sets(6, set);
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (
            item.list_name.as_str(),
            item.elsewhere.as_ref().unwrap().list.as_str()
        ),
        ("Next up", "Doing")
    );
    assert!(brigade_connect::follow::differs(item).is_some());
}

/// A loser, then archived, moved back while archived, opened again.
#[test]
fn a_loser_that_was_archived_and_comes_back_in_the_list_of_before() {
    let mut both = Both::new();
    both.minute = 10;
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Moves, "kim");
    both.minute = 12;
    let set = to_list(&both, "Done");
    both.sets(6, set);
    both.looks();
    both.minute = 20;
    both.card(6).is_archived = true;
    both.deed(6, Does::Archives, "kim");
    both.looks();
    both.minute = 30;
    both.moves(6, "Next up", 0);
    both.deed(6, Does::Moves, "kim");
    both.card(6).is_archived = false;
    both.deed(6, Does::Opens, "kim");
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (
            item.list_name.as_str(),
            item.elsewhere.as_ref().unwrap().list.as_str(),
            item.state.as_str()
        ),
        ("Next up", "Next up", "open")
    );
}

/// A loser, the prints are lost, and it is moved back there.
#[test]
fn a_loser_without_prints_that_is_moved_back_there() {
    let mut both = Both::new();
    both.minute = 10;
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Moves, "kim");
    both.minute = 12;
    let set = to_list(&both, "Done");
    both.sets(6, set);
    both.looks();
    both.minute = 30;
    both.prints.clear();
    both.moves(6, "Next up", 0);
    both.deed(6, Does::Moves, "kim");
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (
            item.list_name.as_str(),
            item.elsewhere.as_ref().unwrap().list.as_str()
        ),
        ("Next up", "Next up")
    );
}

/// Here it was moved away and back, later than there.
#[test]
fn moved_here_to_and_fro_later_than_there() {
    let mut both = Both::new();
    both.minute = 10;
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Moves, "kim");
    both.minute = 200;
    let set = to_list(&both, "Done");
    both.sets(6, set);
    let set = to_list(&both, "Next up");
    both.sets(6, set);
    both.looks();
    assert_eq!(both.item(6).list_name, "Next up");
}

/// To a followed board, and archived there before that one is looked at.
#[test]
fn to_another_followed_board_and_archived_there() {
    let mut both = Both::new();
    both.followed.insert("other".to_owned());
    let nth = both
        .there
        .cards
        .iter()
        .position(|card| card.id == "card6")
        .unwrap();
    let mut card = both.there.cards.remove(nth);
    both.there.gone.push(Gone {
        card: card.id.clone(),
        to: Some(("other".to_owned(), "Other".to_owned())),
    });
    both.looks();
    "other-doing".clone_into(&mut card.list);
    card.is_archived = true;
    let list = SourceList {
        id: "other-doing".to_owned(),
        name: "Doing".to_owned(),
        is_archived: false,
    };
    let other = SourceBoard {
        id: "other".to_owned(),
        name: "Other".to_owned(),
        workspace: "w".to_owned(),
        lists: vec![list],
        cards: vec![card],
        ..SourceBoard::default()
    };
    let ferry = std::mem::replace(&mut both.there, other);
    let ferry_goes = both.goes.clone();
    both.goes = [("other-doing".to_owned(), ferry_goes["Doing"].clone())].into();
    let prints = std::mem::take(&mut both.prints);
    both.looks();
    both.there = ferry;
    both.goes = ferry_goes;
    both.prints = prints;
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (
            item.elsewhere.as_ref().unwrap().stands.as_str(),
            item.state.as_str()
        ),
        ("archived", "ended")
    );
}

/// The assigned person, both the same.
#[test]
fn both_gave_it_to_one_person() {
    let mut both = Both::new();
    both.there.people = vec![person("kim", "Kim Ortiz"), person("sam", "Sam Reyes")];
    both.card(7).people = vec!["kim".to_owned()];
    both.looks();
    let (name, id) = (both.item(7).assignee.clone(), both.item(7).assignee_id.clone());
    both.minute = 10;
    both.card(6).people = vec!["kim".to_owned()];
    both.deed(6, Does::Gives, "kim");
    both.minute = 12;
    let set = Fields {
        assignee: Some(name.clone()),
        assignee_id: Some(id),
        ..Fields::default()
    };
    both.sets(6, set);
    both.looks();
    assert_eq!(both.item(6).assignee, name);
    assert_eq!(brigade_connect::follow::differs(both.item(6)), None);
}

/// A card is opened again there, later than it was ended here.
#[test]
fn opened_again_there_later_than_ended_here() {
    let mut both = Both::new();
    both.minute = 10;
    both.card(6).is_archived = true;
    both.deed(6, Does::Archives, "kim");
    both.looks();
    let set = Fields {
        state: Some("done".to_owned()),
        ..Fields::default()
    };
    both.sets(6, set);
    both.minute = 30;
    both.card(6).is_archived = false;
    both.deed(6, Does::Opens, "kim");
    both.looks();
    assert_eq!(both.item(6).state, "open");
}

/// The board that a card went to is followed, and may be paused: it is asked for no more with every look all the same.
#[test]
fn a_card_that_went_to_a_followed_board_is_asked_for_once() {
    let mut both = Both::new();
    both.followed.insert("other".to_owned());
    let card = both.there.cards.remove(0).id;
    assert_eq!(both.looks().unsure, [card.as_str()]);
    let to = Some(("other".to_owned(), "Other".to_owned()));
    both.there.gone.push(Gone { card, to });
    assert_eq!(both.looks().unsure, [""; 0]);
    both.there.gone.clear();
    assert_eq!(
        both.looks(),
        Changes {
            goes: both.goes.clone(),
            ..Changes::default()
        }
    );
}

/// Whoever is known from there is matched with somebody here, the work item is given to another, and a second person comes there.
#[test]
fn a_second_person_there_after_the_first_was_matched_with_somebody_here() {
    use brigade_board::people::Person;
    for matched in [false, true] {
        let mut both = Both::new();
        both.card(6).people = vec!["kim".to_owned()];
        both.looks();
        let was = both.item(6).assignee_id.clone();
        let had = both.here.people.now(&was).unwrap().clone();
        if matched {
            let now = "00000000000000aa";
            let elsewhere = had.elsewhere.clone();
            both.here(|who, _| {
                who.add_person(
                    now,
                    Person {
                        name: "kim@example.com".to_owned(),
                        elsewhere,
                        ..Person::default()
                    },
                )
            });
            both.here(|who, _| {
                who.add_person(
                    &was,
                    Person {
                        into: now.to_owned(),
                        name: had.name.clone(),
                        ..Person::default()
                    },
                )
            });
            assert_eq!(both.here.people.now(&was).unwrap().id, now);
            assert_eq!(both.item(6).assignee_id, now);
            assert_eq!(both.looks().files, []);
        }
        let set = Fields {
            assignee: Some("Dana Reed".to_owned()),
            assignee_id: Some(String::new()),
            ..Fields::default()
        };
        both.sets(6, set);
        both.minute += 5;
        both.card(6).people.push("sam".to_owned());
        both.deed(6, Does::Gives, "sam");
        both.looks();
        assert_eq!(both.item(6).assignee, "Dana Reed", "matched: {matched}");
    }
}

/// A copy of the team's board from before a change is put back beside the prints from after it.
#[test]
fn what_a_copy_that_was_put_back_does_not_have_comes_again() {
    let mut both = Both::new();
    let copy = both.here.clone();
    both.moves(6, "Doing", 0);
    "Theirs".clone_into(&mut both.card(6).title);
    both.looks();
    both.here = copy;
    both.looks();
    let item = both.item(6);
    assert_eq!(
        (item.list_name.as_str(), item.title.as_str()),
        ("Doing", "Theirs")
    );
    both.is_in_step();
}

/// A board that came before the key of a card's list was written down is in step all the same, and has the key with the next move.
#[test]
fn a_board_that_came_without_the_keys_of_its_lists_is_in_step() {
    let without = |text: String| {
        let mut all: serde_json::Value = serde_json::from_str(&text).unwrap();
        if let Some(from) = all.pointer_mut("/set/elsewhere") {
            assert!(from.as_object_mut().unwrap().remove("list_key").is_some());
        }
        all.to_string()
    };
    let mut both = Both::brought(without);
    let from = |both: &Both| both.item(6).elsewhere.clone().unwrap().list_key;
    assert_eq!(from(&both), "");
    assert_eq!(brigade_connect::follow::differs(both.item(6)), None);
    both.moves(6, "Doing", 0);
    both.looks();
    assert_eq!(both.item(6).list_name, "Doing");
    assert_eq!(from(&both), both.item(6).list);
    both.is_in_step();
}

/// Two lists there have one name and go to two here; the print does not count.
#[test]
fn a_move_between_two_lists_of_one_name_is_seen_without_a_print() {
    let mut both = Both::new();
    both.there.lists[2].name = "Next up".to_owned();
    both.prints.clear();
    both.moves(6, "Doing", 0);
    both.looks();
    assert_eq!(both.item(6).list, both.goes["Doing"]);
}

/// The same, where a look wrote and its prints were not kept.
#[test]
fn a_move_between_two_lists_of_one_name_is_seen_after_a_look_that_broke_off() {
    let mut both = Both::new();
    both.there.lists[2].name = "Next up".to_owned();
    "Quay six".clone_into(&mut both.card(6).title);
    let prints = both.prints.clone();
    both.looks();
    both.prints = prints;
    both.moves(6, "Doing", 0);
    both.looks();
    both.looks();
    assert_eq!(both.item(6).list, both.goes["Doing"]);
}

/// A list that was taken off here, one of whose cards is there still, while the card's print does not count.
#[test]
fn a_list_that_was_taken_off_here_does_not_come_back_without_a_print() {
    let mut both = Both::new();
    both.there.lists.insert(
        2,
        SourceList {
            id: "blocked".to_owned(),
            name: "Blocked".to_owned(),
            is_archived: false,
        },
    );
    both.moves(6, "blocked", 0);
    both.looks();
    let doing = both.goes["Doing"].clone();
    both.sets(
        6,
        Fields {
            list: Some(doing),
            ..Fields::default()
        },
    );
    let left: Vec<_> = both
        .here
        .lists
        .current
        .iter()
        .filter(|list| list.name != "Blocked")
        .cloned()
        .collect();
    both.here(|who, board| who.set_lists(board, &left));
    // A look that writes and whose prints are not kept.
    "Still blocked there".clone_into(&mut both.card(6).title);
    let prints = both.prints.clone();
    both.looks();
    assert_eq!(both.here.lists.current.len(), 4, "with its print");
    both.prints = prints;
    both.looks();
    let names: Vec<&str> = both
        .here
        .lists
        .current
        .iter()
        .map(|list| list.name.as_str())
        .collect();
    assert_eq!(names, ["Ideas", "Next up", "Doing", "Done"]);
}

/// Only how many files there are changed, while the print does not count.
#[test]
fn how_many_files_a_card_has_is_seen_without_a_print() {
    let mut both = Both::new();
    "Quay one".clone_into(&mut both.card(1).title);
    let prints = both.prints.clone();
    both.looks();
    both.prints = prints;
    both.card(1).files = 3;
    both.looks();
    both.looks();
    assert_eq!(both.item(1).elsewhere.as_ref().unwrap().files, 3);
}

/// Somebody on the card came to the team's board, while the print does not count.
#[test]
fn somebody_who_came_to_the_board_is_seen_without_a_print() {
    let mut both = Both::new();
    both.card(1).people = vec!["sam".to_owned()];
    let sam = both.there.people.iter().position(|one| one.id == "sam").unwrap();
    let was = both.there.people.remove(sam);
    both.looks();
    "Quay one".clone_into(&mut both.card(1).title);
    let prints = both.prints.clone();
    both.looks();
    both.prints = prints;
    both.there.people.push(was);
    both.looks();
    both.looks();
    assert_eq!(both.item(1).assignee, "Sam Reyes");
}

/// The list of a card gets another name, another list takes its old one, and the card is moved there; no print.
#[test]
fn a_move_to_a_list_that_took_the_name_of_the_one_before_is_seen_without_a_print() {
    for with_print in [true, false] {
        let mut both = Both::new();
        both.there.lists[1].name = "Last week".to_owned();
        both.there.lists[2].name = "Next up".to_owned();
        "Quay six".clone_into(&mut both.card(6).title);
        let prints = both.prints.clone();
        both.looks();
        if !with_print {
            both.prints = prints;
        }
        both.moves(6, "Doing", 0);
        both.deed(6, Does::Moves, "kim");
        both.looks();
        both.looks();
        assert_eq!(both.item(6).list, both.goes["Doing"], "with print {with_print}");
    }
}

/// A list that was taken off here and has another name there by now; no print.
#[test]
fn a_list_that_was_taken_off_here_and_renamed_there_does_not_come_back_without_a_print() {
    for with_print in [true, false] {
        let mut both = Both::new();
        both.there.lists.insert(
            2,
            SourceList {
                id: "blocked".to_owned(),
                name: "Blocked".to_owned(),
                is_archived: false,
            },
        );
        both.moves(6, "blocked", 0);
        both.looks();
        let doing = both.goes["Doing"].clone();
        both.sets(
            6,
            Fields {
                list: Some(doing),
                ..Fields::default()
            },
        );
        let left: Vec<_> = both
            .here
            .lists
            .current
            .iter()
            .filter(|list| list.name != "Blocked")
            .cloned()
            .collect();
        both.here(|who, board| who.set_lists(board, &left));
        both.there.lists[2].name = "Waiting".to_owned();
        "Still there".clone_into(&mut both.card(6).title);
        let prints = both.prints.clone();
        both.looks();
        if !with_print {
            both.prints = prints;
        }
        both.looks();
        let names: Vec<&str> = both
            .here
            .lists
            .current
            .iter()
            .map(|list| list.name.as_str())
            .collect();
        assert_eq!(
            (names, both.item(6).list_name.as_str()),
            (vec!["Ideas", "Next up", "Doing", "Done"], "Doing"),
            "with print {with_print}"
        );
    }
}

/// Cards that are made in a list with nothing in it, each at the top, are here in the order that they have there, and those that
/// come later as well. What a new work item's id begins with decides nothing.
#[test]
fn new_cards_of_an_empty_list_come_in_their_order() {
    for seed in 0..40 {
        let mut both = Both::new();
        both.there.lists.push(SourceList {
            id: "new".to_owned(),
            name: "Later".to_owned(),
            is_archived: false,
        });
        for (from, to) in [(0, 2), (2, 7), (7, 8)] {
            for nth in from..to {
                let mut one = card(100 + seed * 10 + nth, "new");
                one.order = ((1000 - nth) as u64) << 20;
                both.there.cards.push(one);
            }
            both.there.cards.sort_by_key(|card| card.order);
            both.looks();
            assert_eq!(both.row("Later"), both.row_there("new"), "{seed}: {to}");
            both.is_in_step();
        }
    }
}

/// A list and a board that have another name there: every card in it says so, nobody is told of it, and the list here keeps its own.
#[test]
fn another_name_of_a_list_or_a_board_is_what_its_cards_say() {
    let mut both = Both::new();
    both.sets(
        6,
        Fields {
            list: Some(both.goes["Ideas"].clone()),
            ..Fields::default()
        },
    );
    "Soon".clone_into(&mut both.there.lists[1].name);
    let told: Vec<usize> = (6..=10).map(|nth| both.item(nth).history.len()).collect();
    // One of them is changed as well, and the others are not even read.
    "Quay seven".clone_into(&mut both.card(7).title);
    both.read = Some(BTreeSet::from(["card7".to_owned()]));
    both.looks();
    let list = |both: &Both, nth: usize| both.item(nth).elsewhere.as_ref().unwrap().list.clone();
    assert!((6..=10).all(|nth| list(&both, nth) == "Soon"));
    assert_eq!(list(&both, 1), "Ideas");
    assert_eq!(
        brigade_connect::follow::differs(both.item(6)).map(|apart| (apart.here, apart.there)),
        Some(("Ideas", "Soon"))
    );
    let now: Vec<usize> = (6..=10).map(|nth| both.item(nth).history.len()).collect();
    assert_eq!(now[1], told[1] + 1);
    assert_eq!((now[0], &now[2..]), (told[0], &told[2..]));
    assert_eq!(both.item(8).list_name, "Next up");
    both.read = None;
    both.is_in_step();

    "Ferry".clone_into(&mut both.there.name);
    both.looks();
    assert!((1..=20).all(|nth| both.item(nth).elsewhere.as_ref().unwrap().board == "Ferry"));
    both.is_in_step();
}

/// What somebody does to a card right before it is archived is read once, with the archiving: all of it is here, and then it ends.
#[test]
fn what_was_said_of_a_card_right_before_it_was_archived_comes() {
    for is_with_prints in [true, false] {
        let mut both = Both::new();
        both.looks();
        if !is_with_prints {
            both.prints.clear();
        }
        both.note(7, "n1", "Closed: the harbour agreed on Tuesday.");
        "Quay seven".clone_into(&mut both.card(7).title);
        "As agreed.".clone_into(&mut both.card(7).text);
        both.card(7).people = vec!["sam".to_owned()];
        both.card(7).labels = vec![label("Agreed")];
        both.deed(7, Does::Titles, "kim");
        both.moves(7, "Done", 0);
        both.deed(7, Does::Moves, "kim");
        both.minute += 1;
        both.card(7).is_archived = true;
        both.deed(7, Does::Archives, "sam");
        // One whose whole list goes, and one of which nothing else was said.
        both.note(1, "n2", "Not this year.");
        both.there.lists[0].is_archived = true;
        both.card(12).is_archived = true;
        let changes = both.looks();
        assert_eq!(changes.cards, 7);
        let item = both.item(7);
        assert_eq!(
            (
                item.title.as_str(),
                item.description.as_str(),
                item.assignee.as_str()
            ),
            ("Quay seven", "As agreed.", "Sam Reyes")
        );
        assert_eq!((item.list_name.as_str(), item.state.as_str()), ("Done", "done"));
        assert_eq!(item.tags, ["Agreed"]);
        assert_eq!(item.comments[0].text, "Closed: the harbour agreed on Tuesday.");
        assert_eq!(item.history.last().unwrap().by, "Sam Reyes, on Trello");
        let item = both.item(1);
        assert_eq!(
            (item.comments[0].text.as_str(), item.state.as_str()),
            ("Not this year.", "ended")
        );
        assert_eq!(both.item(12).state, "ended");
        both.is_in_step();
        // Of one that is archived nothing more is read until it is open again.
        "Quay eight".clone_into(&mut both.card(7).title);
        assert!(both.look().is_empty());
        both.card(7).is_archived = false;
        both.minute += 1;
        both.deed(7, Does::Opens, "kim");
        both.looks();
        let item = both.item(7);
        assert_eq!(
            (item.title.as_str(), item.state.as_str(), item.comments.len()),
            ("Quay eight", "open", 1)
        );
        both.is_in_step();
    }
}

/// Of a card that was read in part, what is not known of it is no news: it is asked for, and nothing of it is written before.
#[test]
fn a_card_that_was_read_in_part_is_asked_for_and_not_judged() {
    for is_with_prints in [true, false] {
        let mut both = Both::new();
        both.looks();
        if !is_with_prints {
            both.prints.clear();
        }
        let whole = both.card(7).clone();
        *both.card(7) = SourceCard {
            title: String::new(),
            text: String::new(),
            number: 0,
            link: String::new(),
            is_archived: true,
            is_in_part: true,
            people: Vec::new(),
            labels: Vec::new(),
            ..whole.clone()
        };
        let had = both.item(7).clone();
        let changes = both.look();
        assert_eq!(changes.unsure, ["card7"]);
        assert_eq!(changes.cards, 0);
        assert!(changes.files.is_empty());
        *both.card(7) = SourceCard {
            is_archived: true,
            ..whole
        };
        both.looks();
        let now = both.item(7);
        assert_eq!(
            (&now.title, &now.tags, now.number),
            (&had.title, &had.tags, had.number)
        );
        assert_ne!(now.state, "open");
        // One that ended is not asked for again, however little is said of it.
        both.card(7).is_in_part = true;
        assert!(both.look().unsure.is_empty());
    }
}

/// A title that is too long is cut: whoever gave it is said to have changed it, and nobody else anything beside that.
#[test]
fn a_title_that_is_cut_is_one_change_of_whoever_gave_it() {
    let mut both = Both::new();
    both.looks();
    let had = both.item(7).history.len();
    both.card(7).title = "Say it on the signs at both quays. ".repeat(20);
    both.deed(7, Does::Titles, "kim");
    both.looks();
    let item = both.item(7);
    let news: Vec<_> = item.history[had..]
        .iter()
        .map(|event| (&event.by, &event.what))
        .collect();
    assert_eq!(news.len(), 1, "{news:?}");
    both.is_in_step();
}

/// The board is let go of, something happens there, and it is brought again.
fn is_brought_again(both: &mut Both, meanwhile: impl FnOnce(&mut Both)) {
    both.minute += 1;
    let files = let_go(&both.here, (TRELLO, CONNECTION, "ferry"), at(both.minute)).unwrap();
    both.here = board_then(&both.here, &files);
    meanwhile(both);
    both.minute += 10;
    let here = Here {
        board: &both.here,
        people: &[],
        known: None,
        connection: CONNECTION,
        read_at: at(both.minute),
        keeps: true,
    };
    let arrival = arrive(&both.source(), &here, &Answers::default());
    let files = arrival.files(&both.here).unwrap();
    both.goes = arrival.shown().goes;
    both.here = board_then(&both.here, &files);
}

/// To bring a board again changes no card, and the look after it writes all that changed there meanwhile.
#[test]
fn what_changed_while_a_board_was_let_go_of_comes_with_the_look_after_it_is_brought_again() {
    for is_with_prints in [true, false] {
        let mut both = Both::new();
        both.card(7).labels = vec![label("Agreed")];
        both.card(7).people = vec!["kim".to_owned()];
        both.looks();
        is_brought_again(&mut both, |both| {
            both.moves(7, "Doing", 0);
            both.card(7).labels = vec![label("Bug")];
            both.card(7).people = vec!["sam".to_owned()];
            "Quay seven".clone_into(&mut both.card(7).title);
            both.card(8).is_archived = true;
            both.note(8, "n1", "Not this year.");
        });
        if !is_with_prints {
            both.prints.clear();
        }
        both.looks();
        let item = both.item(7);
        assert_eq!(
            (item.title.as_str(), item.list_name.as_str()),
            ("Quay seven", "Doing")
        );
        assert_eq!(
            (item.tags.as_slice(), item.assignee.as_str()),
            (&["Bug".to_owned()][..], "Sam Reyes")
        );
        assert_eq!(brigade_connect::follow::differs(item), None);
        let item = both.item(8);
        assert_ne!(item.state, "open");
        assert_eq!(item.comments[0].text, "Not this year.");
        both.is_in_step();
        assert!(both.look().is_empty());
    }
}

/// A board whose lists were read before somebody made another one: a card in that one is not judged by what is not known.
#[test]
fn a_card_in_a_list_that_is_not_known_yet_waits_for_the_next_look() {
    let mut both = Both::new();
    both.looks();
    both.moves(6, "Parked", 0);
    both.deed(6, Does::Moves, "kim");
    let had = both.item(6).history.len();
    let changes = both.looks();
    assert_eq!(changes.unsure, ["card6"]);
    assert_eq!(both.item(6).history.len(), had);
    both.there.lists.push(SourceList {
        id: "Parked".to_owned(),
        name: "Parked".to_owned(),
        is_archived: false,
    });
    both.looks();
    let item = both.item(6);
    assert_eq!((item.list_name.as_str(), item.state.as_str()), ("Parked", "open"));
    assert_eq!(item.history.len(), had + 1);
    both.is_in_step();
}

/// A list is made, a card goes there with its last words, and the list is archived before anybody looked: the card ends where it was.
#[test]
fn the_last_words_on_a_card_in_a_list_that_nobody_saw_open_come() {
    for is_with_prints in [true, false] {
        let mut both = Both::new();
        both.looks();
        if !is_with_prints {
            both.prints.clear();
        }
        let had = both.item(6).list.clone();
        both.there.lists.push(SourceList {
            id: "Parked".to_owned(),
            name: "Parked".to_owned(),
            is_archived: true,
        });
        both.moves(6, "Parked", 0);
        both.note(6, "n1", "Not this year.");
        "Quay six".clone_into(&mut both.card(6).title);
        both.looks();
        let item = both.item(6);
        assert_eq!((item.title.as_str(), item.comments.len()), ("Quay six", 1));
        assert_eq!(item.list, had);
        assert_ne!(item.state, "open");
        assert!(both.look().is_empty());
        both.there.lists.last_mut().unwrap().is_archived = false;
        both.looks();
        assert_eq!(both.item(6).elsewhere.as_ref().unwrap().list, "Parked");
        both.is_in_step();
    }
}

/// One list takes the name that another one had, and a card goes there, all in one look and with no print.
#[test]
fn a_card_that_goes_to_a_list_with_the_name_of_its_own_is_moved() {
    let mut both = Both::new();
    both.there.lists[1].name = "Last week".to_owned();
    both.there.lists[2].name = "Next up".to_owned();
    both.prints.clear();
    both.moves(6, "Doing", 0);
    both.deed(6, Does::Moves, "kim");
    both.looks();
    assert_eq!(both.item(6).list, both.goes["Doing"]);
}

/// Cards that had ended before their board was let go of: one that is opened there meanwhile is open here once the board is brought
/// again, and what somebody here said of one stands.
#[test]
fn a_card_that_had_ended_before_its_board_was_let_go_of_opens_with_it() {
    for is_with_prints in [true, false] {
        let mut both = Both::new();
        both.looks();
        both.minute += 1;
        both.moves(9, "Done", 0);
        for nth in [6, 7, 8, 9] {
            both.card(nth).is_archived = true;
            both.deed(nth, Does::Archives, "kim");
        }
        both.there.lists[0].is_archived = true;
        both.looks();
        assert!([1, 6, 7, 8, 9].iter().all(|nth| both.item(*nth).state != "open"));
        // One is opened again here, one is opened and dropped, one is opened and done once more, and one that is open there is dropped.
        let sets = |both: &mut Both, nth: usize, is: &str| {
            both.minute += 1;
            let is = Fields {
                state: Some(is.to_owned()),
                ..Fields::default()
            };
            both.sets(nth, is);
        };
        sets(&mut both, 7, "open");
        sets(&mut both, 8, "open");
        sets(&mut both, 8, "dropped");
        sets(&mut both, 9, "open");
        sets(&mut both, 9, "done");
        sets(&mut both, 12, "dropped");
        is_brought_again(&mut both, |both| {
            both.there.lists[0].is_archived = false;
            both.card(6).is_archived = false;
            both.moves(6, "Doing", 0);
            both.card(8).is_archived = false;
            both.card(9).is_archived = false;
            // The history is read from the day on which the board was brought.
            both.there.deeds.clear();
        });
        if !is_with_prints {
            both.prints.clear();
        }
        both.looks();
        both.looks();
        assert_eq!(
            (both.item(1).state.as_str(), both.item(6).state.as_str()),
            ("open", "open")
        );
        assert_eq!(both.item(6).list_name, "Doing");
        assert_eq!(
            (both.item(7).state.as_str(), both.item(8).state.as_str()),
            ("open", "dropped")
        );
        assert_eq!(both.item(9).state, "done");
        assert_eq!(both.item(12).state, "dropped");
        // A change of a card that is dropped here does not open it.
        "Quay eight".clone_into(&mut both.card(8).title);
        "Quay nine".clone_into(&mut both.card(9).title);
        "Quay twelve".clone_into(&mut both.card(12).title);
        both.looks();
        assert_eq!(
            (both.item(8).state.as_str(), both.item(12).state.as_str()),
            ("dropped", "dropped")
        );
        assert_eq!(both.item(9).state, "done");
        assert!(both.look().is_empty());
    }
}

/// Who somebody there is goes by the server's word: a file that a member wrote by hand gives their cards to nobody.
#[test]
fn a_match_is_put_right_by_the_servers_word_alone() {
    let mut both = Both::new();
    let is = |both: &mut Both, id: &str, name: &str, elsewhere: &str| {
        let path = format!("people/{id}/000000001-1798700000000-{}.json", &id[8..]);
        let text = format!(
            r#"{{"v":1,"item":"{id}","seq":1,"at":"2026-12-31T00:00:00Z","person":{{"name":"{name}"{elsewhere}}}}}"#
        );
        both.here.put([(path.as_str(), text.as_bytes())]);
    };
    let kim = r#","elsewhere":[{"tool":"trello","id":"kim","name":"kim"}]"#;
    is(&mut both, "00000000000000c3", "Kim Ortiz", kim);
    is(&mut both, "00000000000000d4", "Dana Whitfield", "");
    both.card(6).people = vec!["kim".to_owned()];
    both.looks();
    assert_eq!(both.item(6).assignee_id, "00000000000000c3");

    is(&mut both, "0000000000000001", "Somebody Else", kim);
    let rights = |both: &mut Both, person: &str| {
        both.known = [(("trello".to_owned(), "kim".to_owned()), person.to_owned())].into();
        put_right(
            &both.here,
            (TRELLO, CONNECTION, "ferry"),
            &both.known,
            at(both.minute),
        )
        .unwrap()
    };
    assert_eq!(rights(&mut both, "00000000000000c3"), []);
    let files = rights(&mut both, "00000000000000d4");
    assert_eq!(files.len(), 1);
    both.here = board_then(&both.here, &files);
    assert_eq!(both.item(6).assignee_id, "00000000000000d4");
    assert_eq!(rights(&mut both, "00000000000000d4"), [], "nothing is left to do");

    // What Trello says next is read by the same word, also of a card that is judged anew.
    both.prints.clear();
    both.card(6).people.push("sam".to_owned());
    both.looks();
    assert_eq!(both.item(6).assignee_id, "00000000000000d4");
    assert_eq!(rights(&mut both, "00000000000000d4"), []);
    assert_eq!(both.looks().files, []);
}

impl Both {
    /// The board with cards that were archived there before it came: `archived` are their numbers, each with its list and with the
    /// minute, before the board came, at which it was changed last.
    fn with_archived(archived: &[(usize, &str, i64)]) -> Self {
        let mut both = Self::new();
        both.there.lists.push(SourceList {
            id: "Sprint 12".to_owned(),
            name: "Sprint 12".to_owned(),
            is_archived: true,
        });
        for (nth, list, minute) in archived {
            both.there.cards.push(SourceCard {
                is_archived: *list != "Sprint 12",
                active: at(*minute).rfc3339(),
                ..card(*nth, list)
            });
        }
        both
    }

    fn past(&self) -> Of<'_> {
        Of {
            tool: TRELLO,
            board: &self.there.id,
            since: at(0),
        }
    }

    /// The archived cards of the board come, as many as the board has here.
    fn brings_the_past(&mut self) -> Vec<File> {
        let source = self.source();
        let here = Here {
            board: &self.here,
            people: &[],
            known: Some(&self.known),
            connection: CONNECTION,
            read_at: at(self.minute),
            keeps: true,
        };
        let files = past(&source, &here, &self.goes, at(0)).unwrap();
        self.here = board_then(&self.here, &files);
        files
    }

    fn has_none_left(&self) -> bool {
        archived_there(&self.there, TRELLO, &self.here).is_empty()
    }
}

/// Many finish a card by marking it as complete and archiving it in one step, from whatever list it is in, and archive a list of finished ones.
#[test]
fn a_card_that_was_marked_complete_and_archived_before_the_board_came_is_done_from_any_list() {
    let mut both = Both::with_archived(&[
        (71, "Doing", -300),
        (72, "Doing", -200),
        (73, "Sprint 12", -100),
        (74, "Sprint 12", -50),
    ]);
    both.card(71).is_complete = true;
    both.card(73).is_complete = true;
    both.brings_the_past();
    assert_eq!(
        [71, 72, 73, 74].map(|nth| both.item(nth).state.as_str()),
        ["done", "ended", "done", "ended"]
    );
    // They stand in the list that their list there goes to all the same.
    assert_eq!(
        [71, 73].map(|nth| both.item(nth).list_name.as_str()),
        ["Doing", "Done"]
    );
    assert_eq!(both.item(71).said.state_at, Some(at(-300)));
    both.is_in_step();
}

/// An archived card comes with its number, its text and its comments, has ended on the day when it ended there, and is no news. A card
/// that was in the list for finished work is done, and one of a list that is archived itself makes no list here.
#[test]
fn cards_that_were_archived_before_the_board_came_come_as_ended_work() {
    let mut both = Both::with_archived(&[(71, "Done", -300), (72, "Doing", -200), (73, "Sprint 12", -100)]);
    both.minute = -250;
    both.note(72, "n1", "We gave this up.");
    // Somebody wrote on it since the board is here, which nobody here waits for.
    both.minute = 5;
    both.note(73, "n2", "Long ago, that.");
    let lists = both.here.lists.current.clone();
    let order: Vec<Vec<i64>> = LISTS.iter().map(|list| both.row(list)).collect();
    assert_eq!(
        archived_there(&both.there, TRELLO, &both.here),
        ["card73", "card72", "card71"],
        "those that changed last come first"
    );
    both.brings_the_past();

    let is = |nth: usize| {
        let item = both.item(nth);
        let from = item.elsewhere.as_ref().unwrap();
        (
            (item.number, item.state.as_str(), item.list_name.as_str()),
            (from.stands.as_str(), from.list.as_str()),
            item.said.state_at,
        )
    };
    let ended = is(72).0.1;
    assert!(ended != "open" && ended != "done", "{ended}");
    assert_eq!(
        is(71),
        ((71, "done", "Done"), ("archived", "Done"), Some(at(-300)))
    );
    assert_eq!(
        is(72),
        ((72, ended, "Doing"), ("archived", "Doing"), Some(at(-200)))
    );
    let before = Instant {
        seconds: at(0).seconds - 1,
        nanos: 0,
    };
    assert_eq!(
        is(73),
        ((73, ended, "Done"), ("archived", "Sprint 12"), Some(before))
    );
    assert_eq!(both.item(72).comments[0].text, "We gave this up.");
    assert_eq!(both.item(73).comments[0].text, "Long ago, that.");
    assert_eq!(both.here.lists.current, lists);
    for (list, had) in LISTS.iter().zip(order) {
        let mut row = both.row(list);
        row.retain(|number| *number < 70);
        assert_eq!(row, had, "{list}");
    }
    assert_eq!(came_in(&both.here, "trello", 10), [], "none of it is news");
    assert_eq!(archived_here(&both.here, both.past()), 3);
    assert!(both.has_none_left());
    both.is_in_step();
    assert!(both.brings_the_past().is_empty(), "they come once");
}

/// One that is opened again there goes on here, like any other card, and one that ended while the board is here did not come archived.
#[test]
fn a_card_that_came_archived_goes_on_when_it_is_opened_there() {
    let mut both = Both::with_archived(&[(71, "Doing", -300)]);
    both.brings_the_past();
    both.card(3).is_archived = true;
    both.looks();
    assert_eq!(both.item(3).elsewhere.as_ref().unwrap().stands, "archived");
    assert_eq!(archived_here(&both.here, both.past()), 1);
    both.card(71).is_archived = false;
    both.deed(71, Does::Opens, "sam");
    both.looks();
    let item = both.item(71);
    assert_eq!((item.state.as_str(), item.list_name.as_str()), ("open", "Doing"));
    assert_eq!(item.elsewhere.as_ref().unwrap().stands, "open");
    both.is_in_step();
}

/// The log is cut wherever a record of it ends, by the server's end, and somebody else's change can come after any step. A card is here
/// with its end and all that is on it, or not at all, and the next time the rest of them comes, once.
#[test]
fn an_archived_card_comes_whole_or_not_at_all_wherever_it_is_cut_off() {
    let mut both = Both::with_archived(&[(71, "Doing", -300), (72, "Done", -200), (73, "Doing", -100)]);
    both.card(73).is_complete = true;
    both.minute = -290;
    for (nth, notes) in [(71, 40), (72, 3)] {
        for note in 0..notes {
            both.note(nth, &format!("n{nth}-{note}"), &format!("Note {note}"));
        }
    }
    both.minute = 5;
    let before = both.here.clone();
    let files = both.brings_the_past();
    let whole = both.here.clone();
    let of = |board: &Board| -> Vec<Item> {
        let items = board.items().filter(|item| item.number > 70);
        items.cloned().collect()
    };
    assert_eq!(files.len(), 40 + 3 + 3 * 2);
    for cut in 0..files.len() {
        both.here = board_then(&before, &files[..cut]);
        for item in of(&both.here) {
            assert_eq!(Some(&item), whole.item(&item.id), "{cut}");
        }
        let left = 3 - of(&both.here).len();
        assert_eq!(
            archived_there(&both.there, TRELLO, &both.here).len(),
            left,
            "{cut}"
        );
        assert_eq!(archived_here(&both.here, both.past()), 3 - left, "{cut}");
        // Nobody's look has anything to do with one that is not here.
        both.is_in_step();
        both.brings_the_past();
        let now = of(&both.here);
        assert_eq!(now.len(), 3, "{cut}");
        for item in now {
            let is = whole.item(&item.id).unwrap();
            let texts =
                |item: &Item| -> Vec<String> { item.comments.iter().map(|one| one.text.clone()).collect() };
            assert_eq!(texts(&item), texts(is), "{cut}");
            assert_eq!(
                (&item.state, &item.said.state_at, &item.elsewhere, &item.history),
                (&is.state, &is.said.state_at, &is.elsewhere, &is.history),
                "{cut}"
            );
        }
        assert!(both.has_none_left() && both.brings_the_past().is_empty());
        both.is_in_step();
    }
}

/// The server ended in the middle of bringing an archived card, and somebody at Trello changes it before the rest comes: it comes as it
/// is by then, with nothing of what it was.
#[test]
fn an_archived_card_that_was_cut_off_and_changed_since_comes_as_it_is_now() {
    let mut first = Both::with_archived(&[(71, "Doing", -300)]);
    first.minute = -290;
    for note in ["n1", "n2", "n3"] {
        first.note(71, note, note);
    }
    first.minute = 5;
    first.card(71).is_complete = true;
    let before = first.here.clone();
    let files = first.brings_the_past();
    let there = first.there.clone();
    for (cut, is_open) in (0..files.len()).flat_map(|cut| [(cut, false), (cut, true)]) {
        let mut both = Both::with_archived(&[]);
        (both.here, both.there) = (board_then(&before, &files[..cut]), there.clone());
        // One comment is gone, one says something else, one is new, and the card is not complete any more.
        both.there.notes.retain(|note| note.id != "n1");
        let edited = both.there.notes.iter_mut().find(|note| note.id == "n2");
        "n2, put right".clone_into(&mut edited.unwrap().text);
        both.minute = 6;
        both.note(71, "n4", "n4");
        both.card(71).is_complete = false;
        both.card(71).is_archived = !is_open;
        if is_open {
            both.looks();
        } else {
            both.brings_the_past();
        }
        let item = both.item(71);
        let stands = item.elsewhere.as_ref().unwrap().stands.as_str();
        let is = if is_open {
            ("open", "open")
        } else {
            ("ended", "archived")
        };
        assert_eq!((item.state.as_str(), stands), is, "{cut}");
        let texts: BTreeSet<&str> = item.comments.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(texts, BTreeSet::from(["n2, put right", "n3", "n4"]), "{cut}");
        assert_eq!(item.comments.len(), 3, "{cut}");
        assert_eq!(both.here.items().filter(|item| item.number == 71).count(), 1);
        both.is_in_step();
    }
}

/// A card that came to be open again before it was read, and one that was read in part, wait: the look for the open cards has the first,
/// and nothing is known of the other.
#[test]
fn only_what_is_archived_and_was_read_whole_comes_as_ended_work() {
    let mut both = Both::with_archived(&[(71, "Doing", -300), (72, "Doing", -300)]);
    both.card(71).is_archived = false;
    both.card(72).is_in_part = true;
    assert!(both.brings_the_past().is_empty());
}

/// A number that is taken here by now is another's, and the card's own finds it all the same.
#[test]
fn an_archived_card_whose_number_is_taken_gets_the_next() {
    let mut both = Both::with_archived(&[(21, "Doing", -300)]);
    let made = Fields {
        list: Some(both.item(1).list.clone()),
        ..title("Made here")
    };
    both.here(|who, board| who.add_numbered(board, 21, made));
    assert_eq!(both.here.items().filter(|item| item.number == 21).count(), 1);
    both.brings_the_past();
    let item = both.item(21);
    assert_eq!(
        (item.number, item.elsewhere.as_ref().unwrap().number),
        (10_001, 21),
        "the next of new work's, which no card there can have"
    );
}

#[test]
fn archived_cards_leave_room_for_new_work() {
    let both = Both::new();
    assert_eq!(room_for_archived(&both.here, 0), 5_000);
    assert_eq!(room_for_archived(&both.here, 4_990), 10);
    assert_eq!(room_for_archived(&both.here, 5_001), 0);
}
