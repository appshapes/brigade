//! Which work made here gets a card there, and which card it is.

#[allow(dead_code)]
mod both;

use std::collections::BTreeSet;

use both::*;
use brigade_board::change::{Fields, MAX_CHANGES};
use brigade_board::elsewhere::Theirs;
use brigade_board::item::Item;
use brigade_board::time::Instant;
use brigade_board::write::Author;
use brigade_connect::back::{Back, Field, Stays, due};
use brigade_connect::follow::{board_then, differs};
use brigade_connect::made::{
    MADE_WITHIN, Made, Making, NewCard, Settled, Told, WhyNot, due_new, is_full, is_still_due, known_by_now,
    new_card, settled,
};
use brigade_connect::source::{Does, Is};
use brigade_connect::trello::TRELLO;
use brigade_connect::{Awaited, Changes};

fn made(id: &str) -> Made {
    Made {
        id: id.to_owned(),
        number: 31,
        link: "https://trello.com/c/a".to_owned(),
    }
}

const KEY: &[u8] = b"a key";

/// No text waits for a file.
static NONE: BTreeSet<String> = BTreeSet::new();

/// The labels that the board there has.
const LABELS: [&str; 2] = ["Pier", "Slip"];

impl Both {
    fn back(&self) -> Back<'_> {
        Back {
            waits: &NONE,
            tool: TRELLO,
            connection: CONNECTION,
            board: "ferry",
            goes: &self.goes,
            since: at(0),
            files: self.files,
            went: &self.went,
            known: Some(&self.known),
            key: KEY,
        }
    }

    fn adds(&mut self, title: &str) -> Item {
        let set = Fields {
            list: Some("ideas".to_owned()),
            ..both::title(title)
        };
        self.here(|who, board| who.add(board, set));
        let mut items = self.here.items();
        items.find(|item| item.title == title).unwrap().clone()
    }

    fn talked_about(&mut self, item: &Item, times: usize) {
        let mut nth = 0_u64;
        let mut random = |out: &mut [u8]| {
            nth += 1;
            out.iter_mut()
                .zip(nth.to_be_bytes().iter().cycle())
                .for_each(|(to, byte)| *to = *byte);
        };
        let mut author = Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: at(self.minute),
            random: &mut random,
        };
        let files: Vec<_> = (0..times)
            .map(|more| {
                author
                    .comment_on(item, more, "So it is.", Theirs::default())
                    .unwrap()
            })
            .collect();
        self.here = board_then(&self.here, &files);
    }

    fn new_card(&self, item: &Item) -> Option<Result<(NewCard, Making), WhyNot>> {
        new_card(
            &self.here,
            (&self.back(), Some(at(0))),
            (&self.there, &LABELS.map(|name| (name.to_owned(), label(name)))),
            &item.id,
            &[],
        )
    }

    /// Its card is there since, as the server's account made it.
    fn is_made(&mut self, nth: usize, item: &Item, text: &str) {
        let mut own = card(nth, "Ideas");
        (own.title, own.text) = (item.title.clone(), text.to_owned());
        (own.is_own, own.made_at, own.order) = (true, at(self.minute), 900 << 40);
        let labels = item.tags.iter().filter(|tag| LABELS.contains(&tag.as_str()));
        own.labels = labels.map(|tag| label(tag)).collect();
        self.there.cards.push(own);
    }

    /// The next look, and what the server remembers of it.
    fn looks_on(&mut self) -> Changes {
        let changes = self.looks();
        self.went.making.retain(|item, _| !changes.bound.contains(item));
        self.went.notes.extend(&changes.stay);
        changes
    }

    fn dues(&self) -> Vec<(i64, Vec<Field>, usize)> {
        let due = due(&self.here, &self.back()).into_iter();
        due.map(|due| (due.item.number, due.fields.into_keys().collect(), due.notes.len()))
            .collect()
    }

    /// Its card is asked for, which is the one with the number 31, and is not read yet.
    fn asks_for(&mut self, item: &Item) {
        let (_, making) = self.new_card(item).unwrap().unwrap();
        let making = Making {
            at: at(self.minute),
            card: made("card31"),
            ..making
        };
        self.went.making.insert(item.id.clone(), making);
    }
}

/// One that takes hardly any more changes could not say of a card that this is its own, so none is asked for, and it says why.
#[test]
fn one_that_takes_no_more_changes_gets_no_card() {
    let mut both = Both::new();
    let item = both.adds("Talked about for years");
    both.talked_about(&item, MAX_CHANGES - 5);
    let due = due_new(&both.here, &both.back(), Some(at(0)));
    assert_eq!(due.len(), 1, "it is not forgotten");
    assert_eq!(both.new_card(&item), Some(Err((Stays::Full, None))));
    assert!(!is_full(both.here.item(&item.id).unwrap()));

    // It was filled up while its card was made: nothing waits for it.
    let mut both = Both::new();
    let item = both.adds("Talked about for years");
    both.asks_for(&item);
    assert_eq!(due_new(&both.here, &both.back(), Some(at(0))), []);
    both.talked_about(&item, MAX_CHANGES - 2);
    assert!(is_full(both.here.item(&item.id).unwrap()));
    assert_eq!(due_new(&both.here, &both.back(), Some(at(0))).len(), 1);
    assert_eq!(both.new_card(&item), Some(Err((Stays::Full, None))));
}

/// Of what the account made, the only card that no answer was had for is the one, wherever it is by now and whatever it says.
#[test]
fn the_only_card_without_an_answer_is_the_one() {
    let told = |id: &str, board: &str, list: &str, seconds: i64| Told {
        card: made(id),
        board: board.to_owned(),
        list: list.to_owned(),
        at: Instant { seconds, nanos: 0 },
    };
    let since = Instant {
        seconds: 1_000_000,
        nanos: 0,
    };
    let known = ["known".to_owned()].into();
    let is = |all: &[Told], is_over| settled(all, &known, ("ferry", "ideas", since), is_over);
    let had = told("known", "ferry", "ideas", since.seconds + 1);
    let its = told("its", "ferry", "ideas", since.seconds + 1);
    let one = |told: Told| [had.clone(), told];
    assert_eq!(is(&one(its.clone()), false), Settled::Is(made("its")));
    // Two pages can both have it.
    assert_eq!(is(&[its.clone(), its.clone()], false), Settled::Is(made("its")));
    // On another board now, the list says nothing of where it was made.
    let moved = told("its", "quays", "stored", since.seconds + 1);
    assert_eq!(is(&one(moved), false), Settled::Is(made("its")));
    let unsaid = told("its", "ferry", "", since.seconds + 1);
    assert_eq!(is(&one(unsaid), true), Settled::Is(made("its")));

    for all in [vec![], vec![had.clone()]] {
        assert_eq!(is(&all, false), Settled::NotYet);
        assert_eq!(is(&all, true), Settled::NotMade);
    }
    // What does not fit is taken for none, and says that something is there. It is not said before the other can have come.
    let early = told("early", "ferry", "ideas", since.seconds - MADE_WITHIN);
    let other = told("other", "ferry", "doing", since.seconds + 1);
    // Asked for much later by somebody else, as after a copy of the server's data was put back.
    let late = told("late", "ferry", "ideas", since.seconds + 3600);
    for all in [vec![early.clone()], vec![other], vec![late], vec![early, its]] {
        assert_eq!(is(&all, false), Settled::NotYet, "{all:?}");
        assert_eq!(is(&all, true), Settled::Unclear, "{all:?}");
    }
}

/// While a card is asked for and not answered for, one that the account made since is nobody's yet. A person's comes at once, whatever its
/// title is, and so does each that an answer was had for.
#[test]
fn a_card_waits_until_it_is_known_whose_it_is() {
    let mut both = Both::new();
    let own = |both: &Both, nth: usize| {
        let mut own = card(nth, "Ideas");
        (own.is_own, own.made_at, own.made_by) = (true, at(both.minute), None);
        own
    };
    let since = Some(at(both.minute));
    both.awaited.since = since;
    both.there.cards.push(own(&both, 31));
    let look = both.look();
    assert_eq!((look.left_alone, look.cards), (vec!["card31".to_owned()], 0));

    both.awaited.known.insert("card31".to_owned());
    assert_eq!(both.look().cards, 1);
    // It is another board's work item's, which does not know it yet.
    (both.awaited.since, both.awaited.cards) = (None, both.awaited.known.clone());
    assert_eq!(both.look().left_alone, ["card31"]);
    let accounts = Some(["the account".to_owned()].into());
    both.awaited = Awaited {
        since,
        accounts,
        ..Awaited::default()
    };
    // Nobody says who made it.
    both.card(31).is_own = false;
    assert_eq!(both.look().left_alone, ["card31"]);
    both.card(31).made_by = both.there.people.first().cloned();
    assert_eq!(both.look().left_alone, [""; 0]);
    // The server has another account since, or does not know which ones it had.
    let by = both.there.people[0].id.clone();
    for accounts in [Some([by].into()), None] {
        both.awaited.accounts = accounts;
        assert_eq!(both.look().left_alone, ["card31"]);
    }
}

/// The server ends between what the board says and what is kept beside it. What its work item was told before it had a card stays here all the
/// same, also when the machine that wrote it was ahead.
#[test]
fn what_stays_is_known_after_a_stop() {
    let mut both = Both::new();
    let item = both.adds("Paint the gate");
    both.minute += 2;
    let now = both.minute;
    both.here(|who, _| who.change(&item, None, "Not for them."));
    both.minute = now;
    let item = both.here.item(&item.id).unwrap().clone();
    both.asks_for(&item);
    both.is_made(31, &item, "");
    both.minute += 1;
    let look = both.look();
    both.here = board_then(&both.here, &look.files);
    assert_eq!(both.dues(), [(31, vec![], 1)], "nobody remembers it");
    let learned = known_by_now(&both.here, &both.back());
    assert_eq!((learned.known.len(), learned.stay.len()), (1, 1));
    assert!(learned.anothers.is_empty());
    learned.is_kept(&mut both.went);
    assert!(both.went.making.is_empty());
    assert_eq!(both.dues(), []);
}

/// Somebody makes a template of the card before it is read: it is its work item's all the same, and nothing waits for it.
#[test]
fn a_card_that_became_a_template_is_its_work_items() {
    let mut both = Both::new();
    let item = both.adds("Paint the gate");
    both.asks_for(&item);
    both.is_made(31, &item, "");
    both.card(31).is = Is::Template;
    assert_eq!(both.looks_on().bound, [item.id.as_str()]);
    assert!(both.here.item(&item.id).unwrap().elsewhere.is_some());
}

/// A machine whose clock is behind changes a work item, by its time before that was made: the change goes to the card.
#[test]
fn a_change_from_before_the_work_item_itself_goes() {
    let mut both = Both::new();
    both.minute = 20;
    let item = both.adds("Paint the gate");
    both.asks_for(&item);
    both.is_made(31, &item, "");
    let now = both.minute;
    both.minute = 10;
    both.here(|who, _| who.change(&item, Some(both::title("Paint the quay gate")), ""));
    both.minute = now;
    assert_eq!(both.looks_on().bound, [item.id.as_str()]);
    both.looks_on();
    assert_eq!(both.dues(), [(31, vec![Field::Title], 0)]);
}

/// The tool gives a text back in a form of its own. That is no change of anybody's, and what somebody there writes next replaces it.
#[test]
fn the_tools_own_form_of_a_new_card_is_no_change() {
    for form in ["Both * sides", "Both - sides"] {
        let mut both = Both::new();
        let set = Fields {
            list: Some("ideas".to_owned()),
            description: Some("Both * sides".to_owned()),
            ..both::title("Paint the gate")
        };
        both.here(|who, board| who.add(board, set));
        let mut items = both.here.items();
        let item = items.find(|item| item.title == "Paint the gate").unwrap().clone();
        drop(items);
        both.asks_for(&item);
        both.is_made(31, &item, form);
        both.looks_on();
        both.looks_on();
        let then = both.here.item(&item.id).unwrap();
        assert_eq!(then.description, "Both * sides");
        assert!(
            differs(then).is_none_or(|one| one.what.is_empty()),
            "{form}: {:?}",
            differs(then)
        );
        assert_eq!(both.dues(), []);
        both.minute += 1;
        both.card(31).text = "In red.".to_owned();
        both.deed(31, Does::Describes, "kim");
        both.looks_on();
        let then = both.here.item(&item.id).unwrap();
        assert_eq!(
            (then.description.as_str(), then.description_beside.len()),
            ("In red.", 0),
            "{form}"
        );
        // What is written here next goes, and nothing of it once it is as it is there.
        for (text, due) in [
            ("In blue.", vec![(31, vec![Field::Text], 0)]),
            ("In red.", vec![]),
        ] {
            both.minute += 1;
            let set = Fields {
                description: Some(text.to_owned()),
                ..Fields::default()
            };
            both.here(|who, board| who.change(board.item(&item.id).unwrap(), Some(set), ""));
            assert_eq!(both.dues(), due, "{form}");
            both.looks_on();
        }
    }
}

/// The list that a new card stands in there was taken off the board here: it does not come back for a work item that is in another.
#[test]
fn a_list_that_was_taken_off_here_stays_off() {
    let mut both = Both::new();
    both.there.cards.retain(|card| card.list != "Ideas");
    let mut lists = both.here.lists.current.clone();
    lists.retain(|list| list.key != "ideas");
    both.here(|who, board| {
        lists.push(board.lists.named(&["Someday"]).unwrap().remove(0));
        who.set_lists(board, &lists)
    });
    let set = Fields {
        list: Some("someday".to_owned()),
        ..both::title("Paint the gate")
    };
    both.here(|who, board| who.add(board, set));
    let mut items = both.here.items();
    let item = items.find(|item| item.title == "Paint the gate").unwrap().clone();
    drop(items);
    both.asks_for(&item);
    both.is_made(31, &item, "");
    for _ in 0..3 {
        both.looks_on();
    }
    let keys: Vec<&str> = both
        .here
        .lists
        .current
        .iter()
        .map(|list| list.key.as_str())
        .collect();
    assert_eq!(keys, ["next-up", "doing", "done", "someday"]);
    let then = both.here.item(&item.id).unwrap();
    assert_eq!((then.list.as_str(), then.elsewhere.is_some()), ("someday", true));
    assert_eq!(both.dues(), []);
}

/// Right before it is asked for, somebody says that it stays here.
#[test]
fn one_that_is_to_stay_is_due_no_more() {
    let mut both = Both::new();
    let item = both.adds("Paint the gate");
    both.asks_for(&item);
    assert!(is_still_due(&both.here, &both.back(), Some(at(0)), &item.id));
    assert!(!is_still_due(&both.here, &both.back(), None, &item.id));
}

/// Between the making of a card and its first reading somebody there moves it, gives it to somebody and changes its labels: all of that comes
/// here, by whoever did it, as it would a minute later.
#[test]
fn what_is_done_to_a_card_before_it_is_read_comes_here() {
    let mut both = Both::new();
    let set = Fields {
        list: Some("ideas".to_owned()),
        tags: Some(vec!["Pier".to_owned(), "only here".to_owned()]),
        ..both::title("Paint the gate")
    };
    both.here(|who, board| who.add(board, set));
    let mut items = both.here.items();
    let item = items.find(|item| item.title == "Paint the gate").unwrap().clone();
    drop(items);
    both.asks_for(&item);
    both.is_made(31, &item, "");
    both.minute += 1;
    both.moves(31, "Doing", 0);
    both.deed(31, Does::Moves, "kim");
    both.card(31).people = vec!["sam".to_owned()];
    both.deed(31, Does::Gives, "sam");
    both.card(31).labels = vec![label("Slip")];
    assert_eq!(both.looks_on().bound, [item.id.as_str()]);
    let bound = both.item(31);
    assert_eq!((bound.list.as_str(), bound.assignee.as_str()), ("ideas", ""));
    both.looks_on();
    let then = both.item(31).clone();
    assert_eq!(
        (then.list.as_str(), then.assignee.as_str()),
        ("doing", "Sam Reyes")
    );
    assert_eq!(then.tags, ["only here", "Slip"]);
    assert_eq!(both.row("Doing")[0], 31);
    let mut said = said(&then);
    said.retain(|(by, _)| by.contains("Kim") || by.contains("Sam"));
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(both.dues(), []);
    both.is_in_step();
}

/// Nobody did anything to it: only that it has a card is said, and nothing of it is told as somebody's.
#[test]
fn a_card_that_nobody_touched_brings_no_news() {
    let mut both = Both::new();
    let set = Fields {
        list: Some("ideas".to_owned()),
        tags: Some(vec!["pier".to_owned(), "only here".to_owned()]),
        ..both::title("Paint the gate")
    };
    both.here(|who, board| who.add(board, set));
    let mut items = both.here.items();
    let item = items.find(|item| item.title == "Paint the gate").unwrap().clone();
    drop(items);
    both.asks_for(&item);
    both.is_made(31, &item, "");
    both.card(31).labels = vec![label("Pier")];
    both.looks_on();
    let bound = both.item(31).clone();
    both.looks_on();
    let then = both.item(31);
    assert_eq!((&then.tags, &then.list), (&item.tags, &item.list));
    assert_eq!(then.history.len(), bound.history.len());
    both.is_in_step();
}
