//! What becomes of the work items that somebody copied from a space by a script before the space came (`copies.rs`, work item 836): each is
//! its issue's from then on, and no issue is here twice.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::board::TextOf;
use brigade_board::change::Fields;
use brigade_board::item::Item;
use brigade_board::stands::Wait;
use brigade_board::time::Instant;
use brigade_board::write::Author;
use brigade_connect::arrive::{Here, Numbered, Why};
use brigade_connect::copies::{Copies, Issue, key_in_front, waiting, were};
use brigade_connect::follow::board_then;
use brigade_connect::jira::JIRA;
use brigade_connect::jira::differs::differs;
use brigade_connect::source::{
    Aside, Is, Source, SourceBoard, SourceCard, SourceList, SourceNote, SourcePerson, SourceTag, Stands,
};
use brigade_connect::{Answers, Arrival, Awaited, Following, Prints, arrive, follow};

const CONNECTION: &str = "00000000000000ee";

fn at(minute: i64) -> Instant {
    Instant {
        seconds: 1_798_000_000 + minute * 60,
        nanos: 0,
    }
}

/// An issue on the list "To do" there, which nobody here has.
fn issue(number: i64, title: &str) -> SourceCard {
    SourceCard {
        id: format!("i{number}"),
        number,
        key: format!("KEY-{number}"),
        link: format!("https://quay.example/browse/KEY-{number}"),
        is: Is::Work,
        title: title.to_owned(),
        text: format!("What Jira says of {number}."),
        list: "s1".to_owned(),
        order: u64::try_from(number).unwrap() << 20,
        made_at: at(-9000),
        ..SourceCard::default()
    }
}

fn tag(name: &str) -> SourceTag {
    SourceTag {
        name: name.to_owned(),
        ..SourceTag::default()
    }
}

fn finished(number: i64, title: &str, stands: Stands) -> Aside {
    Aside {
        id: format!("i{number}"),
        number,
        key: format!("KEY-{number}"),
        title: title.to_owned(),
        list: "s3".to_owned(),
        stands,
        ..Aside::default()
    }
}

fn note(issue: i64, id: &str, text: &str) -> SourceNote {
    SourceNote {
        id: id.to_owned(),
        card: format!("i{issue}"),
        by: SourcePerson {
            id: "sam".to_owned(),
            name: "Sam Lee".to_owned(),
            ..SourcePerson::default()
        },
        at: at(-100),
        text: text.to_owned(),
        is_own: false,
        changed_at: None,
    }
}

fn space(cards: Vec<SourceCard>) -> SourceBoard {
    let list = |(id, name): (&str, &str)| SourceList {
        id: id.to_owned(),
        name: name.to_owned(),
        ..SourceList::default()
    };
    SourceBoard {
        id: "space".to_owned(),
        name: "Ferry app".to_owned(),
        key: "KEY".to_owned(),
        lists: [("s1", "To do"), ("s2", "Doing"), ("s3", "Done")]
            .map(list)
            .into(),
        highest: cards.iter().map(|card| card.number).max().unwrap_or_default(),
        cards,
        ..SourceBoard::default()
    }
}

/// A team's board.
#[derive(Default)]
struct Team {
    board: Board,
    drawn: u8,
}

impl Team {
    /// Work that is here before the space comes, as a script or a person wrote it.
    fn has(&mut self, title: &str, set: Fields) -> String {
        let board = self.board.clone();
        let set = Fields {
            title: Some(title.to_owned()),
            list: Some(set.list.unwrap_or_else(|| "todo".to_owned())),
            ..set
        };
        let file = self.writes(|who| who.add(&board, set).unwrap());
        self.board = board_then(&self.board, &[file]);
        self.item(title).id.clone()
    }

    fn sets(&mut self, id: &str, set: Fields, comment: &str) {
        let item = self.board.item(id).unwrap().clone();
        let file = self.writes(|who| who.change(&item, Some(set), comment).unwrap());
        self.board = board_then(&self.board, &[file]);
    }

    fn writes<T>(&mut self, write: impl FnOnce(&mut Author<'_>) -> T) -> T {
        self.drawn += 1;
        let drawn = self.drawn;
        let mut random = |out: &mut [u8]| out.fill(drawn);
        write(&mut Author {
            member: "dana@example.com",
            person: "",
            session: "",
            at: at(i64::from(drawn) - 500),
            random: &mut random,
        })
    }

    fn item(&self, title: &str) -> &Item {
        let mut all = self.board.items().filter(|item| item.title == title);
        let item = all.next().unwrap_or_else(|| panic!("no {title:?} here"));
        assert!(all.next().is_none(), "{title:?} is here twice");
        item
    }

    fn here(&self) -> Here<'_> {
        Here {
            board: &self.board,
            people: &[],
            known: None,
            connection: CONNECTION,
            read_at: at(0),
            numbers: Numbered::Kept,
        }
    }

    fn looks(&self, space: &SourceBoard, same: &[(&str, &str)]) -> Arrival {
        let answers = Answers {
            same: { same.iter() }
                .map(|(id, title)| ((*id).to_owned(), Some((*title).to_owned())))
                .collect(),
            ..Answers::default()
        };
        arrive(&source(space), &self.here(), &answers)
    }

    /// Has the space come, and holds that no issue is here twice and that a second look at it finds nothing more to write.
    fn brings(&mut self, space: &SourceBoard, same: &[(&str, &str)]) -> Arrival {
        let arrival = self.looks(space, same);
        self.board = arrival.board(&self.board).unwrap();
        let mut keys = BTreeSet::new();
        for from in self.board.items().filter_map(|item| item.elsewhere.as_ref()) {
            assert!(keys.insert(from.key.clone()), "{} is here twice", from.key);
        }
        let again = self.looks(space, same).files(&self.board).unwrap();
        assert_eq!(again.len(), 0, "a second press writes something");
        arrival
    }

    /// What the follower writes of a space that is as it is.
    fn follows(&self, space: &SourceBoard) -> usize {
        let goes: BTreeMap<String, String> = { space.lists.iter() }
            .filter_map(|there| {
                let mut here = self.board.lists.current.iter();
                let list = here.find(|list| list.name == there.name)?;
                Some((there.id.clone(), list.key.clone()))
            })
            .collect();
        let followed = BTreeSet::from([space.id.clone()]);
        let following = Following {
            goes: &goes,
            followed: &followed,
            since: at(0),
            key: b"a key",
            prints: &Prints::new(),
            awaited: &Awaited::default(),
            went: &brigade_connect::back::Went::default(),
            for_others: &[],
        };
        let changes = follow(&source(space), &self.here(), &following).unwrap();
        changes.files.len()
    }
}

fn source(space: &SourceBoard) -> Source {
    Source {
        tool: JIRA,
        boards: vec![space.clone()],
    }
}

fn says(arrival: &Arrival) -> &Copies {
    &arrival.copies
}

#[test]
fn a_title_has_a_key_in_one_of_three_forms() {
    for (title, is) in [
        ("KEY-41: Ferry times", Some(("KEY-41", "Ferry times"))),
        ("KEY-41 Ferry times", Some(("KEY-41", "Ferry times"))),
        ("[KEY-41] Ferry times", Some(("KEY-41", "Ferry times"))),
        ("  KEY-41:  Ferry times ", Some(("KEY-41", "Ferry times"))),
        ("KEY-41", Some(("KEY-41", ""))),
        ("KEY-41:Ferry times", None),
        ("KEY-41b Ferry times", None),
        ("KEY-41.2 Ferry times", None),
        ("KEY-041 Ferry times", None),
        ("KEY- Ferry times", None),
        ("KEYS-41 Ferry times", None),
        ("key-41 Ferry times", None),
        ("[KEY-41 Ferry times", None),
        ("Ferry times (KEY-41)", None),
        ("About KEY-41: Ferry times", None),
    ] {
        assert_eq!(key_in_front(title, "KEY"), is, "{title}");
    }
    assert_eq!(key_in_front("-41 Ferry times", ""), None);
}

#[test]
fn a_copy_is_tied_to_its_issue_and_takes_what_jira_says() {
    let mut team = Team::default();
    let epic = team.has(
        "KEY-1: Timetable",
        Fields {
            kind: Some("roadmap".to_owned()),
            ..Fields::default()
        },
    );
    let text = "Copy of Jira ticket [KEY-41](https://quay.example/browse/KEY-41).\n\nOld words.";
    let copy = team.has(
        "KEY-41: Ferry Times are wrong",
        Fields {
            description: Some(text.to_owned()),
            tags: Some(vec!["jira".to_owned(), "bug".to_owned(), "harbour".to_owned()]),
            assignee: Some("dana@example.com".to_owned()),
            roadmap: Some(epic.clone()),
            ..Fields::default()
        },
    );
    team.sets(&copy, Fields::default(), "Ours, and it stays.");
    let number = team.board.item(&copy).unwrap().number;
    let waits = Wait {
        item: copy.clone(),
        ..Wait::default()
    };
    let waiter = team.has(
        "Print them",
        Fields {
            description: Some(format!("After work item {number}.")),
            waits_on: Some(vec![waits.clone()]),
            ..Fields::default()
        },
    );
    let mut space = space(vec![issue(41, "Ferry times are wrong"), issue(42, "Another")]);
    space.cards[0].list = "s2".to_owned();
    space.cards[0].tags = ["Bug", "Summer"].map(tag).into();
    space.epics = BTreeSet::from(["KEY-1".to_owned()]);

    let arrival = team.brings(&space, &[]);
    assert_eq!((says(&arrival).tied, says(&arrival).roadmap), (1, 1));
    assert!(says(&arrival).tagged);
    assert_eq!(says(&arrival).first, "KEY-41: Ferry Times are wrong");
    let item = team.item("Ferry times are wrong");
    assert_eq!((&item.id, item.number), (&copy, number));
    assert_eq!(item.description, "What Jira says of 41.");
    assert!(item.title_beside.is_empty() && item.description_beside.is_empty());
    assert!(item.assignee.is_empty());
    let list = team.board.lists.current.iter().find(|list| list.key == item.list);
    assert_eq!(list.unwrap().name, "Doing");
    // The team's own tag stays.
    assert_eq!(item.tags, ["bug", "harbour", "Summer"]);
    assert_eq!(item.roadmap, epic);
    assert_eq!(item.comments.len(), 1);
    let from = item.elsewhere.as_ref().unwrap();
    assert_eq!(
        (from.id.as_str(), from.key.as_str(), from.stands.as_str()),
        ("i41", "KEY-41", "open")
    );
    // The words from before are in its history.
    let texts = |of| {
        team.board
            .texts(of)
            .unwrap()
            .into_iter()
            .map(|one| one.text.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(TextOf::Title(&copy))[0], "KEY-41: Ferry Times are wrong");
    assert_eq!(texts(TextOf::Description(&copy))[0], text);
    // What waits on it still does, and its number is nobody else's.
    assert_eq!(team.board.item(&waiter).unwrap().waits_on, [waits]);
    let has = |item: &&Item| item.number == number;
    assert_eq!(team.board.items().filter(has).count(), 1);
    // The roadmap item is as it was, and the first look after the press finds nothing to write.
    assert_eq!(team.board.item(&epic).unwrap().title, "KEY-1: Timetable");
    assert!(team.board.item(&epic).unwrap().elsewhere.is_none());
    assert_eq!(team.follows(&space), 0);
}

#[test]
fn a_title_that_had_no_room_is_the_issue_s_as_far_as_it_goes() {
    let long = "Ferry times ".repeat(30);
    let cut: String = format!("KEY-41: {long}").chars().take(199).collect();
    let mut team = Team::default();
    team.has(&format!("{cut}…"), Fields::default());
    team.has("KEY-42: Ferry…", Fields::default());
    let arrival = team.brings(&space(vec![issue(41, &long), issue(42, "Ferry times")]), &[]);
    assert!(!says(&arrival).tagged);
    assert_eq!(says(&arrival).tied, 1);
    // A short one that ends like that was not cut.
    assert_eq!(says(&arrival).differ.len(), 1);
    // What does not come whole is named as Jira names it, though the copy has a number of its own here.
    let long = arrival.left.iter().find(|left| left.why == Why::LongTitle);
    let long = long.expect("a title of 360 characters is cut");
    assert_eq!((long.key.as_str(), long.card), ("KEY-41", Some(1)));
}

#[test]
fn what_is_not_clear_stays_at_jira_until_the_owner_says_so() {
    let mut team = Team::default();
    let other = team.has("KEY-41: Winter times", Fields::default());
    let (one, two) = (
        team.has("KEY-42: Twice", Fields::default()),
        team.has("KEY-42: twice", Fields::default()),
    );
    team.has("KEY-99: Gone there", Fields::default());
    team.has("Beside it (KEY-43)", Fields::default());
    let space = space(vec![
        issue(41, "Ferry times"),
        issue(42, "Twice"),
        issue(43, "Beside it"),
    ]);

    let arrival = team.brings(&space, &[]);
    let is = says(&arrival);
    assert_eq!(
        (is.tied, is.others, is.differ.len(), is.several.len()),
        (0, 1, 1, 1)
    );
    assert_eq!(
        (is.differ[0].title.as_str(), is.differ[0].same),
        ("Ferry times", false)
    );
    assert_eq!(is.differ[0].here[0].id, other);
    let those: Vec<&str> = is.several[0].here.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(those, [one.as_str(), two.as_str()]);
    let here: Vec<&str> = team
        .board
        .items()
        .filter_map(|item| Some(item.elsewhere.as_ref()?.key.as_str()))
        .collect();
    assert_eq!(here, ["KEY-43"]);
    // Nor does the follower bring them.
    assert_eq!(team.follows(&space), 0);
    // Nor when somebody at Jira changes them.
    let mut changed = space.clone();
    for card in &mut changed.cards {
        card.text = "Said anew.".to_owned();
    }
    // That one is the work item that came.
    assert_eq!(team.follows(&changed), 1);
    let issues = { is.differ.iter().chain(&is.several) }.map(|one| Issue {
        id: one.id.clone(),
        key: one.key.clone(),
        title: one.title.clone(),
        stands: Stands::Open,
    });
    let issues: Vec<Issue> = issues.collect();
    let now = |team: &Team| {
        let is = waiting(&team.board, JIRA, &issues);
        (is.differ.len(), is.several.len(), is.clear)
    };
    assert_eq!(now(&team), (1, 1, 0));
    assert_eq!(were(&team.board, "space"), 0);

    // The owner says that the one is it, and ends one of the two.
    team.sets(
        &two,
        Fields {
            closed: Some(true),
            ..Fields::default()
        },
        "",
    );
    // What is clear by now is tied at the next look.
    assert_eq!(now(&team), (1, 0, 1));
    // Their word is for the title that they had in front of them, and for no other.
    let old = team.looks(&space, &[("i41", "What it was called")]);
    assert_eq!((says(&old).tied, says(&old).differ[0].same), (1, false));
    let called = says(&old).differ[0].here[0].title.clone();
    let arrival = team.brings(&space, &[("i41", &called)]);
    assert_eq!(now(&team), (0, 0, 0));
    assert_eq!(were(&team.board, "space"), 2);
    assert_eq!(says(&arrival).tied, 2);
    assert_eq!(team.board.item(&other).unwrap().title, "Ferry times");
    assert_eq!(team.board.item(&one).unwrap().title, "Twice");
    assert!(team.board.item(&two).unwrap().elsewhere.is_none());
}

#[test]
fn a_copy_ends_or_is_opened_again_as_its_issue_stands() {
    let mut team = Team::default();
    let tagged = |tags: &[&str]| Fields {
        tags: Some(tags.iter().map(|tag| (*tag).to_owned()).collect()),
        ..Fields::default()
    };
    let done = team.has("KEY-1: Long done", tagged(&["Jira", "app"]));
    let dropped = team.has("KEY-2: Given up", tagged(&["jira"]));
    let opened = team.has("KEY-3: Goes on", Fields::default());
    let ended = Fields {
        closed: Some(true),
        ..Fields::default()
    };
    team.sets(&opened, ended.clone(), "");
    let both = team.has("KEY-4: Other words", Fields::default());
    team.sets(&both, ended, "");
    let mut space = space(vec![issue(3, "Goes on")]);
    space.aside = vec![
        finished(1, "Long done", Stands::Done),
        finished(2, "Given up", Stands::Dropped),
        finished(4, "Ended at both", Stands::Done),
    ];
    let arrival = team.brings(&space, &[]);
    let is = says(&arrival);
    assert_eq!(
        (is.tied, is.open, is.done, is.dropped, is.opened),
        (3, 1, 1, 1, 1)
    );
    // One that has ended at both, under another title, is nobody's question.
    assert!(is.differ.is_empty());
    let state = |id: &str| team.board.item(id).unwrap().state.as_str();
    assert_eq!(
        (state(&done), state(&dropped), state(&opened)),
        ("done", "dropped", "open")
    );
    assert_eq!(team.board.item(&done).unwrap().title, "Long done");
    // The script's own tag goes from these too, and the team's stay.
    assert!(is.tagged);
    let tags = |id: &str| team.board.item(id).unwrap().tags.clone();
    assert_eq!(
        (tags(&done), tags(&dropped)),
        (vec!["app".to_owned()], Vec::new())
    );
    assert_eq!(team.follows(&space), 0);
}

/// The server ends somewhere in the middle of the press: what goes on then ties and brings the rest, and none of it a second time.
#[test]
fn a_press_that_was_cut_off_goes_on_where_it_was() {
    let mut team = Team::default();
    for title in [
        "KEY-1: One",
        "KEY-2: Two",
        "KEY-3: Three",
        "KEY-3 Three",
        "KEY-4: Old",
        "KEY-6: Six",
    ] {
        team.has(title, Fields::default());
    }
    let titles = [(1, "One"), (2, "Zwei"), (3, "Three"), (5, "Five")];
    let mut space = space(titles.map(|(number, title)| issue(number, title)).into());
    space.aside = vec![finished(4, "Old", Stands::Done)];
    // What the owner said was held against the board when they pressed.
    let answers = Answers {
        same: [("i2".to_owned(), None)].into(),
        ..Answers::default()
    };
    let goes_on = |board: &Board| {
        let team = Team {
            board: board.clone(),
            drawn: 0,
        };
        arrive(&source(&space), &team.here(), &answers)
            .files(board)
            .unwrap()
    };
    let keys = |board: &Board| {
        let from = board
            .items()
            .filter_map(|item| Some((item, item.elsewhere.as_ref()?)));
        let mut keys: Vec<(String, String)> = from
            .map(|(item, from)| (from.key.clone(), format!("{} {}", item.number, item.state)))
            .collect();
        keys.sort();
        keys
    };
    let files = goes_on(&team.board);
    let whole = keys(&board_then(&team.board, &files));
    let came: Vec<&str> = whole.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(came, ["KEY-1", "KEY-2", "KEY-4", "KEY-5"]);
    assert!(files.len() > 4);
    for cut in 0..files.len() {
        let some = board_then(&team.board, &files[..cut]);
        let rest = goes_on(&some);
        let then = board_then(&some, &rest);
        assert_eq!(keys(&then), whole, "after {cut} of {}", files.len());
        assert!(goes_on(&then).is_empty());
    }
}

#[test]
fn a_comment_that_was_copied_does_not_come_again() {
    let mut team = Team::default();
    let copy = team.has("KEY-41: Ferry times", Fields::default());
    team.sets(
        &copy,
        Fields::default(),
        "Sam Lee (2026-12-01):\n\nThe **winter** times are wrong.",
    );
    team.sets(&copy, Fields::default(), "I think: yes.");
    team.sets(&copy, Fields::default(), "Is the winter plan fixed?\nNot yet");
    let mut space = space(vec![issue(41, "Ferry times")]);
    space.cards[0].comments = 4;
    space.notes = vec![
        note(41, "n1", "The winter times are wrong."),
        note(41, "n2", "The winter times are wrong."),
        note(41, "n3", "I say yes."),
        // Somebody here wrote the same words, in an answer of their own.
        note(41, "n4", "Not yet"),
    ];
    let arrival = team.brings(&space, &[]);
    assert_eq!(says(&arrival).notes, 1);
    let item = team.item("Ferry times");
    let mut came: Vec<&str> = { item.comments.iter() }
        .filter_map(|one| Some(one.theirs.as_ref()?.id.as_str()))
        .collect();
    came.sort_unstable();
    // Two with the same words were copied as one: the other one comes.
    assert_eq!(came, ["n2", "n3", "n4"]);
    assert_eq!(item.elsewhere.as_ref().unwrap().comments_left, 0);
    assert_eq!(team.follows(&space), 0);
    // Somebody puts a word of it right there: the copy is that one still.
    space.notes[0].text = "The winter times are all wrong.".to_owned();
    space.notes[0].changed_at = Some(at(-1));
    assert_eq!(team.follows(&space), 0);
    // And one that says something else altogether is news.
    space.notes[0].text = "Forget it, Ann found the leaflet.".to_owned();
    assert_eq!(team.follows(&space), 1);
}

#[test]
fn the_example_of_a_number_is_one_that_comes() {
    let space = space(vec![issue(41, "Ferry times"), issue(42, "Two quays")]);
    for (stay, key) in [
        (vec![], "KEY-41"),
        (vec!["i41"], "KEY-42"),
        (vec!["i41", "i42"], "KEY-41"),
    ] {
        let stay = stay.into_iter().map(str::to_owned).collect();
        assert_eq!(differs(&space, &stay).key, key);
    }
}
