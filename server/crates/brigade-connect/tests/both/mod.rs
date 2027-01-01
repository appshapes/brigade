//! A board there and the team's board, for the tests of what goes from one to the other.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::Fields;
use brigade_board::item::Item;
use brigade_board::time::Instant;
use brigade_board::write::{Author, File, Refused};
use brigade_connect::arrive::{Here, Numbered};
use brigade_connect::back::Went;
use brigade_connect::follow::{Following, Prints, board_then, follow};
use brigade_connect::right::KnownAs;
use brigade_connect::source::{
    Deed, Does, Is, Label, Row, Source, SourceBoard, SourceCard, SourceList, SourceNote, SourcePerson,
    Stands, Tool,
};
use brigade_connect::trello::{TRELLO, stands};
use brigade_connect::{Answers, Awaited, Changes, arrive};

pub const CONNECTION: &str = "00000000000000ee";
pub const BROUGHT: i64 = 1_798_700_000;

pub fn at(minutes: i64) -> Instant {
    Instant {
        seconds: BROUGHT + minutes * 60,
        nanos: 0,
    }
}

pub fn person(id: &str, name: &str) -> SourcePerson {
    SourcePerson {
        id: id.to_owned(),
        name: name.to_owned(),
        username: id.to_owned(),
        ..SourcePerson::default()
    }
}

pub fn label(name: &str) -> Label {
    Label {
        name: name.to_owned(),
        colour: "red".to_owned(),
    }
}

/// The two switches that Trello has for how a card stands, turned one at a time as somebody there does.
pub trait Switches {
    fn archived(&mut self, is: bool);
    fn complete(&mut self, is: bool);
    fn is_archived(&self) -> bool;
    fn turns_archived(&mut self) {
        self.archived(!self.is_archived());
    }
}

impl Switches for SourceCard {
    fn archived(&mut self, is: bool) {
        self.stands = stands(is, self.says_done);
    }

    fn complete(&mut self, is: bool) {
        self.says_done = is;
        self.stands = stands(self.is_archived(), is);
    }

    fn is_archived(&self) -> bool {
        !self.stands.is_open()
    }
}

pub fn card(nth: usize, list: &str) -> SourceCard {
    SourceCard {
        id: format!("card{nth}"),
        number: i64::try_from(nth).unwrap(),
        link: format!("https://trello.com/c/{nth}"),
        is: Is::Work,
        title: format!("Quay {nth}"),
        text: String::new(),
        list: list.to_owned(),
        order: (nth as u64) << 40,
        stands: Stands::Open,
        is_in_part: false,
        active: String::new(),
        people: Vec::new(),
        labels: Vec::new(),
        unknown_labels: 0,
        checklists: Vec::new(),
        due: None,
        says_done: false,
        files: 0,
        attached: Vec::new(),
        comments: 0,
        made_at: at(-1000),
        made_by: Some(person("kim", "Kim Ortiz")),
        is_own: false,
        ..SourceCard::default()
    }
}

/// A board there and the team's board, which are in step until one of them is changed.
pub struct Both {
    pub tool: Tool,
    pub there: SourceBoard,
    pub here: Board,
    pub prints: Prints,
    pub goes: BTreeMap<String, String>,
    pub followed: BTreeSet<String>,
    pub minute: i64,
    pub drawn: u16,
    /// What went there.
    pub went: Went,
    /// Since when files go there.
    pub files: Option<Instant>,
    /// What is being made on the other boards of the team.
    pub awaited: Awaited,
    /// When the server's account wrote there for another team.
    pub for_others: Vec<(Instant, Option<Instant>)>,
    /// The cards that are read, when not all of them are.
    pub read: Option<BTreeSet<String>>,
    /// Who somebody there is by the server's own word.
    pub known: KnownAs,
}

pub const LISTS: [&str; 4] = ["Ideas", "Next up", "Doing", "Done"];

impl Both {
    pub fn new() -> Self {
        Self::brought(|text| text)
    }

    /// `writes`: what the files say that the board came with.
    pub fn brought(writes: impl Fn(String) -> String) -> Self {
        Self::of(TRELLO, |_| (), writes)
    }

    /// The same of another tool, whose board is `made` first.
    pub fn of(tool: Tool, made: impl Fn(&mut SourceBoard), writes: impl Fn(String) -> String) -> Self {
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
                    ..SourceList::default()
                })
                .collect(),
            people: vec![person("kim", "Kim Ortiz"), person("sam", "Sam Reyes")],
            ..SourceBoard::default()
        };
        for (nth, list) in LISTS.iter().enumerate() {
            there.cards.extend((1..=5).map(|of| card(nth * 5 + of, list)));
        }
        made(&mut there);
        let mut both = Self {
            tool,
            there,
            here: Board::default(),
            prints: Prints::new(),
            goes: BTreeMap::new(),
            followed: BTreeSet::new(),
            minute: 0,
            drawn: 0,
            went: Went::default(),
            files: None,
            awaited: Awaited::default(),
            for_others: Vec::new(),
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
            numbers: Numbered::Kept,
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

    pub fn source(&self) -> Source {
        let mut board = self.there.clone();
        if let Some(read) = &self.read {
            let cards = std::mem::take(&mut board.cards);
            let (read, others): (Vec<_>, Vec<_>) =
                cards.into_iter().partition(|card| read.contains(&card.id));
            board.cards = read;
            let others = others.into_iter().filter(|card| !card.is_archived());
            let row = |card: SourceCard| Row {
                id: card.id,
                list: card.list,
                order: card.order,
                rank: card.rank,
                active: String::new(),
                ..Row::default()
            };
            board.others = others.map(row).collect();
        }
        Source {
            tool: self.tool,
            boards: vec![board],
        }
    }

    pub fn look(&self) -> Changes {
        let source = self.source();
        let here = Here {
            board: &self.here,
            people: &[],
            known: Some(&self.known),
            connection: CONNECTION,
            read_at: at(self.minute),
            numbers: Numbered::Kept,
        };
        let following = Following {
            goes: &self.goes,
            since: at(0),
            prints: &self.prints,
            key: b"a key",
            followed: &self.followed,
            went: &self.went,
            awaited: &self.awaited,
            for_others: &self.for_others,
        };
        follow(&source, &here, &following).unwrap()
    }

    /// One look a minute later, with what comes of it.
    pub fn looks(&mut self) -> Changes {
        self.minute += 1;
        let changes = self.look();
        self.takes(&changes);
        changes
    }

    pub fn takes(&mut self, changes: &Changes) {
        self.here = board_then(&self.here, &changes.files);
        self.goes.clone_from(&changes.goes);
        self.went.sees(changes);
        for (card, print) in &changes.prints {
            match print {
                Some(print) => self.prints.insert(card.clone(), *print),
                None => self.prints.remove(card),
            };
        }
    }

    pub fn card(&mut self, nth: usize) -> &mut SourceCard {
        let id = format!("card{nth}");
        self.there.cards.iter_mut().find(|card| card.id == id).unwrap()
    }

    pub fn item(&self, nth: usize) -> &Item {
        let id = format!("card{nth}");
        let mut items = self.here.items();
        items
            .find(|item| item.elsewhere.as_ref().is_some_and(|from| from.id == id))
            .unwrap()
    }

    /// Somebody of the team changes a work item here.
    pub fn here(&mut self, write: impl FnOnce(&mut Author<'_>, &Board) -> Result<File, Refused>) {
        self.minute += 1;
        self.drawn += 1;
        let [drawn, more] = self.drawn.to_le_bytes();
        let mut random = |out: &mut [u8]| {
            out.fill(drawn);
            if more > 0 {
                out[0] = more;
            }
        };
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

    pub fn sets(&mut self, nth: usize, set: Fields) {
        let item = self.item(nth).clone();
        self.here(|who, _| who.change(&item, Some(set), ""));
    }

    pub fn deed(&mut self, nth: usize, does: Does, by: &str) {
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
            is_own: false,
            at,
            was: None,
            off: None,
        });
    }

    pub fn note(&mut self, nth: usize, id: &str, text: &str) {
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
    pub fn moves(&mut self, card: usize, list: &str, nth: usize) {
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
    pub fn row(&self, name: &str) -> Vec<i64> {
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

    pub fn row_there(&self, name: &str) -> Vec<i64> {
        let cards = self.there.cards.iter();
        cards
            .filter(|card| card.list == name && !card.is_archived())
            .map(|card| card.number)
            .collect()
    }

    /// Nothing more comes of the same answers, with the prints and without them.
    pub fn is_in_step(&mut self) {
        assert!(self.look().is_empty(), "a second look: {:?}", texts(&self.look()));
        let prints = std::mem::take(&mut self.prints);
        assert_eq!(texts(&self.look()), [""; 0], "without the prints");
        self.prints = prints;
    }
}

pub fn texts(changes: &Changes) -> Vec<String> {
    changes
        .files
        .iter()
        .map(|file| String::from_utf8(file.bytes.clone()).unwrap())
        .collect()
}

pub fn said(item: &Item) -> Vec<(String, String)> {
    let events = item.history.iter().skip(1);
    events
        .map(|event| (event.by.clone(), event.what.clone()))
        .collect()
}

pub fn title(text: &str) -> Fields {
    Fields {
        title: Some(text.to_owned()),
        ..Fields::default()
    }
}
