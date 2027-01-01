//! Which list here each list there goes to.
//!
//! A guess goes by the name first, then by what the list is for, which its name says where the tool does not, and by the place only where
//! nothing else is left. Each is shown to whoever brings the board, who can say otherwise.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::{MAX_LIST_NAME, MAX_LISTS};
use brigade_board::lists::{List, Lists, by_key};
use brigade_board::text::{lower, same_without_case};
use serde::{Deserialize, Serialize};

use crate::arrive::{cut_at_a_word, name_of};
use crate::source;

/// Where somebody said that a list goes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goes {
    /// To the list here with that key.
    To(String),
    /// Where the list there with that id goes.
    With(String),
    /// To a list of its own.
    New,
}

/// Where the lists there go, as whoever brings the board was shown it. That is what comes, whatever happened to the lists here
/// since.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shown {
    /// The key of the list here for each list there, by its id.
    pub goes: BTreeMap<String, String>,
    /// The names of those that are made for it, by their keys.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub made: BTreeMap<String, String>,
    /// Whether they come in place of the lists that a board begins with.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub instead: bool,
    /// The ids of those there that hold nothing and stay there.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub empty: BTreeSet<String>,
}

/// By what a list was matched, where nobody said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    Name,
    Meaning,
    Place,
}

/// A list there, and what becomes of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListGoes {
    pub board: String,
    pub id: String,
    pub name: String,
    /// How many of its cards come.
    pub cards: usize,
    /// What the tool says that it is for. Its name is looked at where it says nothing.
    #[serde(skip)]
    pub means: Option<source::Means>,
    /// The key of the list here, or none for an empty one that does not come.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Whether the list here is made for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
    /// Whether a list here has that name now, but for one that this one has for itself, so that none of its own can be made for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
}

/// Lists there that become one here, though their names are not the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Joined {
    pub names: Vec<String>,
    pub into: String,
}

/// Where every list goes, and the lists that the board has then.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub goes: Vec<ListGoes>,
    pub lists: Vec<List>,
    pub is_changed: bool,
    /// The list for finished work under the name it has there.
    pub renamed: Option<List>,
    pub joined: Vec<Joined>,
    /// The names of those that hold nothing and for which there is no room.
    pub empty: Vec<String>,
    /// Whether the lists come in place of those that the board began with.
    pub instead: bool,
    /// Whether nothing is otherwise than it was shown.
    pub is_as_shown: bool,
}

/// What a list's name says of the work in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Means {
    Todo,
    Doing,
    Review,
    Done,
}

/// A name in small letters, its words with one blank between them and no signs. One of signs alone is what it is.
fn plain(name: &str) -> String {
    let small = lower(name);
    let words = small
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let words = words.collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        small.trim().to_owned()
    } else {
        words
    }
}

/// Whether a word only counts: a number, a year, a month, a quarter.
fn counts(word: &str) -> bool {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    const WHOLE: [&str; 11] = [
        "january",
        "february",
        "march",
        "april",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let word = lower(word.trim_matches(|c: char| !c.is_alphanumeric()));
    // A quarter or a week, "Q3", and not a letter alone: "Quay W" is no "Quay".
    let digits = word.strip_prefix(['q', 'w']).unwrap_or(&word);
    word.is_empty()
        || !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        || MONTHS.contains(&word.as_str())
        || WHOLE.contains(&word.as_str())
}

/// A name without the words that only count: "Done 2026" is "Done". The name itself when nothing else is in it.
fn stem(name: &str) -> String {
    let kept: Vec<&str> = name.split_whitespace().filter(|word| !counts(word)).collect();
    let kept = kept.join(" ");
    if kept.is_empty() { name.to_owned() } else { kept }
}

fn means(name: &str) -> Option<Means> {
    const TODO: [&str; 11] = [
        "to do",
        "todo",
        "todos",
        "to plan",
        "next",
        "next up",
        "up next",
        "ready",
        "planned",
        "queue",
        "this week",
    ];
    const DOING: [&str; 11] = [
        "doing",
        "in progress",
        "wip",
        "work in progress",
        "working",
        "working on",
        "working on it",
        "started",
        "in development",
        "active",
        "now",
    ];
    const REVIEW: [&str; 12] = [
        "review",
        "in review",
        "waiting for review",
        "to review",
        "code review",
        "qa",
        "testing",
        "in testing",
        "to test",
        "test",
        "waiting for approval",
        "verify",
    ];
    const DONE: [&str; 12] = [
        "done",
        "finished",
        "complete",
        "completed",
        "shipped",
        "released",
        "closed",
        "deployed",
        "live",
        "resolved",
        "all done",
        "archive",
    ];
    let name = plain(&stem(name));
    let is = |names: &[&str]| names.contains(&name.as_str());
    if is(&TODO) {
        Some(Means::Todo)
    } else if is(&DOING) {
        Some(Means::Doing)
    } else if is(&REVIEW) {
        Some(Means::Review)
    } else if is(&DONE) {
        Some(Means::Done)
    } else {
        None
    }
}

impl ListGoes {
    /// What it is for: by the tool's word, and by its name where that says nothing, or that somebody looks the work over that is in progress.
    fn is_for(&self) -> Option<Means> {
        let by_name = means(&self.name);
        match self.means {
            None => by_name,
            Some(source::Means::New) => Some(Means::Todo),
            Some(source::Means::InProgress) => {
                by_name.filter(|is| *is == Means::Review).or(Some(Means::Doing))
            }
            Some(source::Means::Done) => Some(Means::Done),
        }
    }
}

/// A list here as it is to be, and the lists there that go to it.
struct Group {
    /// The key of one that the board has.
    key: Option<String>,
    name: String,
    /// What the name comes to: they are asked for again and again.
    plain: String,
    stem: String,
    means: Option<Means>,
    is_hidden: bool,
    of: Vec<usize>,
    /// Whether somebody said that a list there gets one of its own.
    is_asked: bool,
}

impl Group {
    fn new(key: Option<&str>, name: &str, is_hidden: bool) -> Self {
        let mut group = Self {
            key: key.map(str::to_owned),
            name: String::new(),
            plain: String::new(),
            stem: String::new(),
            means: None,
            is_hidden,
            of: Vec::new(),
            is_asked: false,
        };
        group.call(name);
        group
    }

    /// Whether the board has it or gets it.
    fn is_there(&self) -> bool {
        self.key.is_some() || !self.of.is_empty()
    }

    fn call(&mut self, name: &str) {
        name.clone_into(&mut self.name);
        self.plain = plain(name);
        self.stem = plain(&stem(name));
        self.means = means(name);
    }
}

struct Groups<'a> {
    there: &'a [ListGoes],
    all: Vec<Group>,
    by: Vec<Option<By>>,
}

impl Groups<'_> {
    fn of(&self, list: usize) -> Option<usize> {
        self.all.iter().position(|group| group.of.contains(&list))
    }

    fn named(&self, name: &str) -> Option<usize> {
        let name = plain(name);
        self.all
            .iter()
            .position(|group| group.is_there() && group.plain == name && !name.is_empty())
    }

    /// Takes a list out of where it is.
    fn take(&mut self, list: usize) {
        for group in &mut self.all {
            group.of.retain(|had| *had != list);
        }
    }

    /// Puts a list where somebody said.
    fn send(&mut self, list: usize, group: usize) {
        self.take(list);
        self.put(list, group, None);
    }

    /// The list of its own that one has or gets; none where another list has its name.
    fn own(&mut self, list: usize) -> Option<usize> {
        let had = self.of(list);
        match self.named(&self.there[list].name) {
            Some(named) => (had == Some(named) && self.all[named].key.is_none()).then_some(named),
            None => {
                self.take(list);
                self.put_new(list);
                Some(self.all.len() - 1)
            }
        }
    }

    fn put(&mut self, list: usize, group: usize, by: Option<By>) {
        self.all[group].of.push(list);
        self.by[list] = by;
    }

    fn put_new(&mut self, list: usize) {
        self.all.push(Group {
            of: vec![list],
            means: self.there[list].is_for(),
            ..Group::new(None, &self.there[list].name, false)
        });
        self.by[list] = None;
    }

    fn cards(&self, group: usize) -> usize {
        self.all[group]
            .of
            .iter()
            .map(|list| self.there[*list].cards)
            .sum()
    }

    /// How many lists the board has too many.
    fn over(&self) -> usize {
        self.all
            .iter()
            .filter(|group| group.is_there())
            .count()
            .saturating_sub(MAX_LISTS)
    }

    /// The groups made for lists there, in their order.
    fn made(&self) -> Vec<usize> {
        let is = |at: &usize| self.all[*at].key.is_none() && !self.all[*at].of.is_empty();
        (0..self.all.len()).filter(is).collect()
    }

    fn join(&mut self, from: usize, into: usize, by: By) {
        for list in std::mem::take(&mut self.all[from].of) {
            self.put(list, into, Some(by));
        }
    }

    /// Where a list goes that nothing else is left for, among the groups but one: to what means the same, else by its place
    /// on its board, the first to the first, the last to the last, and one between to the work in progress.
    fn beside(&self, list: usize, but: Option<usize>) -> Option<(usize, By)> {
        let mut others: Vec<usize> = (0..self.all.len())
            .filter(|at| Some(*at) != but)
            .filter(|at| self.all[*at].is_there())
            .collect();
        // A list that the team hides gets one only where all of them are hidden.
        if others.iter().any(|at| !self.all[*at].is_hidden) {
            others.retain(|at| !self.all[*at].is_hidden);
        }
        let meaning = |is: Means| others.iter().copied().find(|at| self.all[*at].means == Some(is));
        if let Some(same) = self.there[list].is_for().and_then(meaning) {
            return Some((same, By::Meaning));
        }
        let on_board: Vec<usize> = (0..self.there.len())
            .filter(|at| self.there[*at].board == self.there[list].board)
            .collect();
        let place = if on_board.first() == Some(&list) {
            others.first().copied()
        } else if on_board.last() == Some(&list) {
            others.last().copied()
        } else {
            let before = on_board
                .iter()
                .rev()
                .filter(|at| **at < list)
                .filter_map(|at| self.of(*at));
            let mut before = before.filter(|group| others.contains(group));
            meaning(Means::Doing)
                .or_else(|| before.next())
                .or(others.first().copied())
        };
        Some((place?, By::Place))
    }
}

/// The lists here, and what becomes of them when others come.
pub(crate) struct Ours<'a> {
    lists: &'a Lists,
    /// Those that stay.
    stay: Vec<&'a List>,
    /// Whether others come in place of those that the board began with, and whether they are not there yet.
    instead: bool,
    is_replacing: bool,
    /// The keys of those that hold work of what comes already.
    begun: BTreeSet<&'a str>,
    /// The keys of those that hold any work.
    full: BTreeSet<&'a str>,
}

impl<'a> Ours<'a> {
    pub(crate) fn of(board: &'a Board, shown: Option<&Shown>, begun: BTreeSet<&'a str>) -> Self {
        let lists = &board.lists;
        let is_untouched = lists.current == Lists::default().current;
        let is_fresh = || is_untouched && board.items().next().is_none();
        let instead = shown.map_or_else(is_fresh, |shown| shown.instead);
        // Once they are there, or somebody changed the board's lists, no list here makes room for another; nor does one that
        // holds work by now, or did when it was shown as one that work goes to.
        let is_replacing = instead && is_untouched;
        let is_shown = |key: &String| {
            shown
                .is_some_and(|shown| !shown.made.contains_key(key) && shown.goes.values().any(|to| to == key))
        };
        let stays = |list: &&List| {
            !is_replacing || is_shown(&list.key) || board.items().any(|item| item.list == list.key)
        };
        Self {
            lists,
            stay: lists.current.iter().filter(stays).collect(),
            instead,
            is_replacing,
            begun,
            full: board.items().map(|item| item.list.as_str()).collect(),
        }
    }
}

/// Finds where each list goes. `there` has the lists that are open, board by board and in their order, each without `to`.
/// A board with no work and the lists it began with takes theirs in place of its own.
pub(crate) fn plan(
    there: Vec<ListGoes>,
    answers: &BTreeMap<String, Goes>,
    shown: Option<&Shown>,
    ours: &Ours<'_>,
) -> Plan {
    let mut groups = Groups {
        there: &there,
        by: vec![None; there.len()],
        all: ours
            .stay
            .iter()
            .map(|list| Group {
                is_asked: true,
                ..Group::new(Some(&list.key), &list.name, list.hidden)
            })
            .collect(),
    };
    let mut empty = Vec::new();
    let is_as_shown = match shown {
        Some(shown) => follow(&mut groups, shown, ours, &mut empty),
        None => {
            match_each(&mut groups, answers);
            true
        }
    };
    make_room(&mut groups, &mut empty);

    // The order: those here as they are, and a new one behind the one that the list before it goes to.
    let mine = 0..ours.stay.len();
    let mut order: Vec<usize> = mine.clone().filter(|_| !ours.is_replacing).collect();
    let mut before: Option<(usize, &str)> = None;
    for (at, list) in there.iter().enumerate() {
        let Some(group) = groups.of(at) else { continue };
        if !order.contains(&group) {
            let behind = before
                .filter(|(_, board)| *board == list.board)
                .map(|(group, _)| group);
            let place = behind.and_then(|group| order.iter().position(|had| *had == group));
            order.insert(place.map_or(0, |place| place + 1), group);
        }
        before = Some((group, &list.board));
    }
    // Those that stay beside the ones that come in place of the others stand before them, and one with the finished work behind.
    let (done, open): (Vec<usize>, Vec<usize>) = mine
        .filter(|at| !order.contains(at))
        .partition(|at| groups.all[*at].means == Some(Means::Done));
    order = [open, order, done].concat();

    let (lists_after, renamed) = keys(&groups, &order, ours);
    let joined = joined(&groups, &order);
    let to: Vec<Option<(String, bool)>> = (0..there.len())
        .map(|list| {
            let group = groups.of(list)?;
            let at = order.iter().position(|had| *had == group)?;
            Some((lists_after[at].key.clone(), groups.all[group].key.is_none()))
        })
        .collect();
    let is_named = |(at, list): (usize, &ListGoes)| {
        let had = groups.named(&list.name).map(|group| &groups.all[group]);
        had.is_some_and(|had| had.key.is_some() || had.of != [at])
    };
    let named: Vec<bool> = there.iter().enumerate().map(is_named).collect();
    let by = groups.by;
    let goes = there
        .into_iter()
        .zip(to)
        .zip(by)
        .zip(named)
        .map(|(((list, to), by), named)| ListGoes {
            named,
            new: to.as_ref().is_some_and(|(_, is_new)| *is_new),
            to: to.map(|(key, _)| key),
            by,
            ..list
        });
    let goes = goes.collect();
    Plan {
        goes,
        is_changed: lists_after.iter().map(|list| &list.key).ne(ours
            .lists
            .current
            .iter()
            .map(|list| &list.key)),
        lists: lists_after,
        renamed,
        joined,
        empty,
        instead: ours.instead,
        is_as_shown,
    }
}

/// Each list to where it was shown to go; one that was not there then goes by its name and what that says. The answer is
/// whether nothing is otherwise than it was shown: no list here is gone, and there is room for all that are made.
fn follow(groups: &mut Groups<'_>, shown: &Shown, ours: &Ours<'_>, empty: &mut Vec<String>) -> bool {
    let there = groups.there;
    let mut is_as_shown = true;
    // Those that were shown in one list are in one, whatever became of it.
    let mut went: BTreeMap<&str, usize> = BTreeMap::new();
    for (at, list) in there.iter().enumerate() {
        let Some(key) = shown.goes.get(&list.id) else {
            continue;
        };
        if let Some(group) = went.get(key.as_str()) {
            groups.put(at, *group, None);
            continue;
        }
        let made = shown.made.get(key);
        let has_key = |group: &Group| group.key.as_ref() == Some(key);
        let had = match made {
            // One that was to be made and is there. Once some of it came, all of them were made, and then it can have a number
            // behind its name, or another name that somebody gave it since. Its key alone says nothing: that can be the key of a
            // list that was never made for it, which holds nothing that came, or only what belongs to another one.
            Some(name) => {
                let is_called = |group: &Group, name: &str| same_without_case(&group.name, name);
                let find = |is_it: &dyn Fn(&Group) -> bool| groups.all.iter().position(is_it);
                let is_free = |group: &Group| !shown.made.values().any(|name| is_called(group, name));
                let has_come = |group: &Group| {
                    is_free(group) && group.key.as_deref().is_some_and(|key| ours.begun.contains(key))
                };
                let with_number = |is_it: &dyn Fn(&Group) -> bool| {
                    (2..=MAX_LISTS + 1)
                        .find_map(|nth| find(&|group| is_it(group) && is_called(group, &numbered(name, nth))))
                };
                find(&|group| is_called(group, name)).or_else(|| {
                    if ours.begun.is_empty() {
                        return None;
                    }
                    // One that holds nothing yet can be it as well, and one that holds the team's own work alone cannot.
                    let is_empty = |group: &Group| {
                        is_free(group) && group.key.as_deref().is_none_or(|key| !ours.full.contains(key))
                    };
                    with_number(&has_come)
                        .or_else(|| with_number(&is_empty))
                        .or_else(|| find(&|group| has_key(group) && has_come(group)))
                })
            }
            None => groups.all.iter().position(has_key),
        };
        let group = had.unwrap_or_else(|| {
            // One that is gone comes back under the name that it had.
            is_as_shown &= made.is_some();
            let past = || by_key(&ours.lists.past, key).map(|list| &list.name);
            let name = made.or_else(past).unwrap_or(&list.name);
            let group = Group::new(None, &name_of(name, MAX_LIST_NAME, "List"), false);
            groups.all.push(Group {
                is_asked: true,
                // By the tool's word, as it was shown, and by the name that it was shown under where the tool has none.
                means: list.means.and(list.is_for()).or(group.means),
                ..group
            });
            groups.all.len() - 1
        });
        went.insert(key, group);
        groups.put(at, group, None);
    }
    is_as_shown &= groups.over() == 0;
    // One that was to stay there stays, as long as it holds nothing.
    let stays = |at: usize| there[at].cards == 0 && shown.empty.contains(&there[at].id);
    empty.extend(
        (0..there.len())
            .filter(|at| stays(*at))
            .map(|at| there[at].name.clone()),
    );
    guess_each(groups, stays);
    is_as_shown
}

/// Each list by its name, then by what the name says; and then those that somebody sent elsewhere. The guess is the same
/// whatever was said, so that one that is sent to a list takes no other one's place there, and one that leaves makes none.
fn match_each(groups: &mut Groups<'_>, answers: &BTreeMap<String, Goes>) {
    guess_each(groups, |_| false);
    let there = groups.there;
    for (at, list) in there.iter().enumerate() {
        let Some(Goes::To(key)) = answers.get(&list.id) else {
            continue;
        };
        let is_it = |group: &Group| group.key.as_ref() == Some(key);
        if let Some(group) = groups.all.iter().position(is_it) {
            groups.send(at, group);
        }
    }
    // Those that go with another one leave where the guess had them before any gets a list of its own: that can have the name of
    // one that they alone were in.
    let mut with = BTreeMap::new();
    for (at, list) in there.iter().enumerate() {
        if let Some(Goes::With(id)) = answers.get(&list.id)
            && let Some(other) = there
                .iter()
                .position(|other| other.id == *id && other.id != list.id)
        {
            with.insert(at, other);
            groups.take(at);
        }
    }
    for (at, list) in there.iter().enumerate() {
        if let Some(Goes::New) = answers.get(&list.id)
            && let Some(own) = groups.own(at)
        {
            groups.all[own].is_asked = true;
        }
    }
    let went: BTreeSet<usize> = with.keys().copied().collect();
    // The other one may itself go with a third. Those that go round in a ring get their own.
    while let Some((at, group)) = with
        .iter()
        .find_map(|(at, other)| Some((*at, groups.of(*other)?)))
    {
        with.remove(&at);
        groups.put(at, group, None);
    }
    for at in with.into_keys() {
        if groups.own(at).is_none()
            && let Some(named) = groups.named(&there[at].name)
        {
            groups.put(at, named, Some(By::Name));
        }
    }
    // A new list is that of the one with its name. Where that one left, also to come back with another, it is that of the next.
    for group in groups.all.iter().filter(|group| group.key.is_none()) {
        let is_its = |at: &&usize| plain(&there[**at].name) == group.plain && !went.contains(*at);
        let mut its = group.of.iter().filter(is_its);
        if let Some(first) = its.next()
            && its.all(|at| groups.by[*at].is_some())
        {
            groups.by[*first] = None;
        }
    }
}

/// Where each list goes that is nowhere yet, when nobody says anything, but for those that stay there.
fn guess_each(groups: &mut Groups<'_>, stays: impl Fn(usize) -> bool) {
    let there = groups.there;
    let ours = groups.all.len();
    // The lists of the first board can be new here. Those of the others go to one that is there: 24 are for all of them.
    let first = there.first().map(|list| list.board.as_str());
    let mut rest = Vec::new();
    for (at, list) in there.iter().enumerate() {
        if groups.of(at).is_some() || stays(at) {
            continue;
        }
        match groups.named(&list.name) {
            Some(group) => groups.put(at, group, Some(By::Name)),
            None if ours == 0 && Some(list.board.as_str()) == first => groups.put_new(at),
            None => rest.push(at),
        }
    }
    for at in rest {
        let list = &there[at];
        if Some(list.board.as_str()) != first
            && let Some((group, by)) = groups.beside(at, None)
        {
            groups.put(at, group, Some(by));
            continue;
        }
        let is_free = |group: &Group| {
            group.key.is_some()
                && !group.is_hidden
                && !group.of.iter().any(|had| there[*had].board == list.board)
        };
        let same = list.is_for().and_then(|is| {
            groups
                .all
                .iter()
                .position(|group| is_free(group) && group.means == Some(is))
        });
        match same
            .map(|group| (group, By::Meaning))
            .or_else(|| Some((groups.named(&list.name)?, By::Name)))
        {
            Some((group, by)) => groups.put(at, group, Some(by)),
            None => groups.put_new(at),
        }
    }
}

/// Makes the lists as few as a board has: those that hold nothing go first, then those that say the same are one, then the
/// smallest go to one that is there.
fn make_room(groups: &mut Groups<'_>, empty: &mut Vec<String>) {
    for group in groups.made().into_iter().rev() {
        let is_finished = groups.all[group].means == Some(Means::Done);
        if groups.over() > 0 && groups.cards(group) == 0 && !groups.all[group].is_asked && !is_finished {
            groups.all[group].of.clear();
            empty.insert(0, groups.all[group].name.clone());
        }
    }
    for group in groups.made() {
        if groups.over() == 0 {
            return;
        }
        if groups.all[group].is_asked || groups.all[group].of.is_empty() {
            continue;
        }
        let name = stem(&groups.all[group].name);
        let is_same = |at: &usize| {
            *at != group && !groups.all[*at].is_asked && groups.all[*at].stem == groups.all[group].stem
        };
        let same: Vec<usize> = groups.made().into_iter().filter(is_same).collect();
        let into = groups
            .named(&name)
            .filter(|at| *at != group && !same.contains(at));
        if same.is_empty() && into.is_none() {
            continue;
        }
        for one in same {
            groups.join(one, group, By::Name);
        }
        match into {
            Some(into) => groups.join(group, into, By::Name),
            None => {
                let is_for = groups.all[group].means;
                groups.all[group].call(&name);
                groups.all[group].means = is_for;
            }
        }
    }
    while groups.over() > 0 {
        let made = groups.made();
        let is_open = |at: &&usize| !groups.all[**at].is_asked && groups.all[**at].means != Some(Means::Done);
        let smallest = |all: Vec<usize>| all.into_iter().rev().min_by_key(|at| groups.cards(*at));
        let open = made.iter().filter(is_open).copied().collect();
        // One that somebody asked for is the last to go.
        let guessed = made
            .iter()
            .filter(|at| !groups.all[**at].is_asked)
            .copied()
            .collect();
        let found = smallest(open)
            .or_else(|| smallest(guessed))
            .or_else(|| smallest(made));
        let found =
            found.and_then(|from| Some((from, groups.beside(*groups.all[from].of.first()?, Some(from))?)));
        let Some((from, (into, by))) = found else { return };
        groups.join(from, into, by);
    }
}

/// The name of a list that is told apart from another by a number.
fn numbered(name: &str, nth: usize) -> String {
    format!("{} {nth}", cut_at_a_word(name, MAX_LIST_NAME - 3))
}

/// The lists that the board has then, each with its key; and the one for finished work under another name than the key's.
fn keys(
    groups: &Groups<'_>,
    order: &[usize],
    Ours {
        lists, is_replacing, ..
    }: &Ours<'_>,
) -> (Vec<List>, Option<List>) {
    // Those that stay are what they are, whatever they are called: two members can have given two of them one name.
    let stays: Vec<&List> = order
        .iter()
        .filter_map(|at| by_key(&lists.current, groups.all[*at].key.as_deref()?))
        .collect();
    let is_theirs = |new: &List| {
        stays.iter().any(|had| {
            had.key == new.key
                || same_without_case(&had.name, &new.name)
                || had.key == lower(&new.name)
                || new.key == lower(&had.name)
        })
    };
    let mut new: Vec<List> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    for at in order.iter().filter(|at| groups.all[**at].key.is_none()) {
        let group = &groups.all[*at];
        let mut word = group.name.clone();
        // A name that another list answers to, by its key: a number behind it tells the two apart.
        for nth in 2..=MAX_LISTS + 1 {
            let mut all: Vec<&str> = words.iter().map(String::as_str).collect();
            all.push(&word);
            if let Ok(named) = lists.named(&all)
                && !named.last().is_some_and(is_theirs)
            {
                new = named;
                break;
            }
            word = numbered(&group.name, nth);
        }
        words.push(word);
    }
    let mut new = new.into_iter();
    let mut made: Vec<List> = order
        .iter()
        .filter_map(|at| match groups.all[*at].key.as_deref() {
            Some(key) => by_key(&lists.current, key).cloned(),
            None => new.next(),
        })
        .collect();
    // A list that the board had once comes back under the name it had then.
    let mut renamed = None;
    let finished = order
        .iter()
        .rposition(|at| groups.all[*at].means == Some(Means::Done));
    if let Some(at) = finished.filter(|_| *is_replacing && by_key(&made, "done").is_none()) {
        made[at].key = "done".to_owned();
        renamed = Some(made[at].clone());
    }
    (made, renamed)
}

/// The lists of other names that became one, for whoever is to say yes to it.
fn joined(groups: &Groups<'_>, order: &[usize]) -> Vec<Joined> {
    let of = order.iter().map(|at| &groups.all[*at]).filter(|group| {
        group.of.iter().any(|list| groups.by[*list] == Some(By::Place))
            || group.key.is_none() && group.of.len() > 1
    });
    let joined = of.map(|group| {
        let mut names: Vec<String> = Vec::new();
        for list in &group.of {
            let name = &groups.there[*list].name;
            if !names.iter().any(|had| plain(had) == plain(name)) {
                names.push(name.clone());
            }
        }
        Joined {
            names,
            into: group.name.clone(),
        }
    });
    joined
        .filter(|one| {
            one.names.len() > 1
                || one
                    .names
                    .first()
                    .is_some_and(|name| plain(name) != plain(&one.into))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plan with nothing shown before.
    fn plan(there: Vec<ListGoes>, answers: &BTreeMap<String, Goes>, lists: &Lists, is_fresh: bool) -> Plan {
        let stay = lists.current.iter().filter(|_| !is_fresh);
        let ours = Ours {
            lists,
            stay: stay.collect(),
            instead: is_fresh,
            is_replacing: is_fresh,
            begun: BTreeSet::new(),
            full: BTreeSet::new(),
        };
        super::plan(there, answers, None, &ours)
    }

    fn there(board: &str, names: &[(&str, usize)]) -> Vec<ListGoes> {
        let list = |(at, (name, cards)): (usize, &(&str, usize))| ListGoes {
            board: board.to_owned(),
            id: format!("{board}{at}"),
            name: (*name).to_owned(),
            cards: *cards,
            means: None,
            to: None,
            new: false,
            by: None,
            named: false,
        };
        names.iter().enumerate().map(list).collect()
    }

    fn lists(names: &[(&str, &str)]) -> Lists {
        let current = names.iter().map(|(key, name)| List {
            key: (*key).to_owned(),
            name: (*name).to_owned(),
            hidden: false,
        });
        Lists {
            current: current.collect(),
            past: Vec::new(),
        }
    }

    fn keys_of(plan: &Plan) -> Vec<&str> {
        plan.goes
            .iter()
            .map(|list| list.to.as_deref().unwrap_or("-"))
            .collect()
    }

    fn names_of(plan: &Plan) -> Vec<&str> {
        plan.lists.iter().map(|list| list.name.as_str()).collect()
    }

    #[test]
    fn an_empty_board_takes_the_lists_as_they_are() {
        let names = [
            ("Ideas", 6),
            ("Next up", 6),
            ("In progress", 3),
            ("Waiting for review", 2),
            ("Done", 5),
        ];
        let made = plan(there("a", &names), &BTreeMap::new(), &Lists::default(), true);
        assert_eq!(names_of(&made), names.map(|(name, _)| name));
        assert_eq!(
            keys_of(&made),
            ["ideas", "next-up", "in-progress", "waiting-for-review", "done"]
        );
        assert!(made.is_changed && made.renamed.is_none() && made.joined.is_empty());
        // A list for finished work of another name is the board's list for that.
        let made = plan(
            there("a", &[("A", 1), ("Shipped", 1)]),
            &BTreeMap::new(),
            &Lists::default(),
            true,
        );
        assert_eq!(keys_of(&made), ["a", "done"]);
        assert_eq!(made.renamed.map(|list| list.name).as_deref(), Some("Shipped"));
    }

    #[test]
    fn a_board_with_work_keeps_its_lists_and_the_others_are_matched() {
        let ours = lists(&[
            ("todo", "Todo"),
            ("doing", "Doing"),
            ("review", "Review"),
            ("done", "Done"),
        ]);
        let names = [
            ("Ideas", 6),
            ("Next up", 6),
            ("In progress", 3),
            ("Waiting for review", 2),
            ("Done", 5),
        ];
        let made = plan(there("a", &names), &BTreeMap::new(), &ours, false);
        assert_eq!(keys_of(&made), ["ideas", "todo", "doing", "review", "done"]);
        assert_eq!(names_of(&made), ["Ideas", "Todo", "Doing", "Review", "Done"]);
        let by: Vec<Option<By>> = made.goes.iter().map(|list| list.by).collect();
        assert_eq!(
            by,
            [
                None,
                Some(By::Meaning),
                Some(By::Meaning),
                Some(By::Meaning),
                Some(By::Name)
            ]
        );

        // What somebody said counts, and what makes no sense is as if nobody had said it.
        let answers = BTreeMap::from([
            ("a0".to_owned(), Goes::With("a1".to_owned())),
            ("a1".to_owned(), Goes::To("doing".to_owned())),
            ("a2".to_owned(), Goes::New),
            ("a3".to_owned(), Goes::To("nowhere".to_owned())),
            ("a4".to_owned(), Goes::With("a4".to_owned())),
        ]);
        let made = plan(there("a", &names), &answers, &ours, false);
        assert_eq!(
            keys_of(&made),
            ["doing", "doing", "in-progress", "review", "done"]
        );
    }

    #[test]
    fn what_is_said_of_one_list_moves_no_other() {
        let ours = lists(&[("todo", "Todo"), ("doing", "Doing"), ("done", "Done")]);
        let names = [
            ("Ideas", 6),
            ("Next up", 6),
            ("In progress", 3),
            ("WIP", 1),
            ("Waiting for review", 2),
            ("Done", 5),
        ];
        let goes = |answers: &[(usize, Goes)]| {
            let answers = answers.iter().map(|(at, goes)| (format!("a{at}"), goes.clone()));
            let made = plan(there("a", &names), &answers.collect(), &ours, false);
            keys_of(&made).into_iter().map(str::to_owned).collect::<Vec<_>>()
        };
        let to = |key: &str| Goes::To(key.to_owned());
        let with = |at: usize| Goes::With(format!("a{at}"));
        assert_eq!(
            goes(&[]),
            ["ideas", "todo", "doing", "wip", "waiting-for-review", "done"]
        );
        // Both are in it, and nothing is guessed into what one left.
        assert_eq!(
            goes(&[(4, to("doing"))]),
            ["ideas", "todo", "doing", "wip", "doing", "done"]
        );
        assert_eq!(
            goes(&[(2, to("todo"))]),
            ["ideas", "todo", "todo", "wip", "waiting-for-review", "done"]
        );
        // Of two with one name, the one that stays has the list for itself.
        let made = plan(
            there("a", &[("Backlog", 1), ("Backlog", 1), ("Ideas", 1)]),
            &BTreeMap::from([("a0".to_owned(), to("todo")), ("a2".to_owned(), with(1))]),
            &ours,
            false,
        );
        assert_eq!(keys_of(&made), ["todo", "backlog", "backlog"]);
        assert!(made.goes.iter().all(|list| list.by.is_none()));
        // Also when the other one comes back to it.
        let made = plan(
            there("a", &[("Backlog", 1), ("Backlog", 1), ("Ideas", 1)]),
            &BTreeMap::from([("a0".to_owned(), with(1))]),
            &ours,
            false,
        );
        assert_eq!(keys_of(&made), ["backlog", "backlog", "ideas"]);
        let named = |made: &Plan| made.goes.iter().map(|list| list.named).collect::<Vec<_>>();
        assert_eq!(named(&made), [true, true, false]);
        // When both have left it, each can have it again.
        let made = plan(
            there("a", &[("Backlog", 1), ("Backlog", 1), ("Ideas", 1)]),
            &BTreeMap::from([("a0".to_owned(), to("doing")), ("a1".to_owned(), to("doing"))]),
            &ours,
            false,
        );
        assert_eq!(named(&made), [false, false, false]);
        let made = plan(
            there("a", &[("Backlog", 1), ("Backlog", 1), ("Ideas", 1)]),
            &BTreeMap::from([("a0".to_owned(), with(1))]),
            &ours,
            false,
        );
        assert!(made.goes.iter().all(|list| list.by.is_none()));

        // Every list, sent to every list of the team, to every other one that has its own, and to its own.
        let before = goes(&[]);
        for at in 0..names.len() {
            let withs = [0, 3, 4].into_iter().filter(|other| *other != at).map(with);
            for one in ["todo", "doing", "done"]
                .map(to)
                .into_iter()
                .chain(withs)
                .chain([Goes::New])
            {
                let mut after = goes(&[(at, one)]);
                after[at].clone_from(&before[at]);
                assert_eq!(after, before);
            }
        }
    }

    #[test]
    fn where_there_is_room_for_one_more_the_one_that_was_asked_for_gets_it() {
        let mut ours = lists(&[("doing", "Doing")]);
        ours.current.extend((0..22).map(|nth| List {
            key: format!("quay-{nth}x"),
            name: format!("Quay {nth}x"),
            hidden: false,
        }));
        let answers = BTreeMap::from([
            ("a0".to_owned(), Goes::New),
            ("a2".to_owned(), Goes::To("quay-1x".to_owned())),
        ]);
        let names = [("WIP", 1), ("Done", 1), ("Zebra", 1)];
        let made = plan(there("a", &names), &answers, &ours, false);
        assert_eq!(made.lists.len(), MAX_LISTS);
        assert_eq!(made.goes[0].to.as_deref(), Some("wip"));
        assert!(made.goes[1].to.is_some());
    }

    #[test]
    fn two_lists_of_the_team_with_one_name_both_stay() {
        let ours = lists(&[("todo", "Backlog"), ("doing", "Backlog"), ("done", "Done")]);
        let made = plan(
            there("a", &[("Backlog", 1), ("Quay", 1)]),
            &BTreeMap::new(),
            &ours,
            false,
        );
        assert_eq!(names_of(&made), ["Backlog", "Quay", "Backlog", "Done"]);
        assert_eq!(keys_of(&made), ["todo", "quay"]);
        let named: Vec<bool> = made.goes.iter().map(|list| list.named).collect();
        assert_eq!(named, [true, false]);
    }

    #[test]
    fn a_team_that_hides_all_its_lists_has_no_more_than_there_is_room_for() {
        let names: Vec<String> = (0..24).map(|nth| format!("Quay {nth}x")).collect();
        let mut ours = lists(&[]);
        ours.current = names
            .iter()
            .map(|name| List {
                key: lower(name).replace(' ', "-"),
                name: name.clone(),
                hidden: true,
            })
            .collect();
        let made = plan(there("a", &[("Harbour", 3)]), &BTreeMap::new(), &ours, false);
        assert_eq!(made.lists, ours.current);
        assert!(made.goes[0].to.is_some());
    }

    #[test]
    fn lists_of_signs_alone_are_what_they_are() {
        let names = [("🔥", 1), ("✅", 1), ("???", 1), ("🔥", 1)];
        let made = plan(there("a", &names), &BTreeMap::new(), &Lists::default(), true);
        assert_eq!(names_of(&made).len(), 3, "{:?}", made.lists);
        let many: Vec<String> = (0..26).map(|nth| "?".repeat(nth + 1)).collect();
        let many: Vec<(&str, usize)> = many.iter().map(|name| (name.as_str(), 1)).collect();
        let made = plan(there("a", &many), &BTreeMap::new(), &Lists::default(), true);
        assert_eq!(made.lists.len(), 24);
        assert_eq!(
            made.joined.iter().map(|one| one.names.len() - 1).sum::<usize>(),
            2
        );
    }

    #[test]
    fn thirty_lists_become_twenty_four_and_no_card_is_without_one() {
        let mut names: Vec<(String, usize)> = (0..23)
            .map(|nth| (format!("Quay {}", char::from(b'A' + nth)), 2))
            .collect();
        for at in [3, 7, 11, 15] {
            names[at].1 = 0;
        }
        names.extend(
            [("Done 2024", 4), ("Done 2025", 5), ("Done 2026", 6)]
                .map(|(name, cards)| (name.to_owned(), cards)),
        );
        names.extend((23..26).map(|nth| (format!("Quay {}", char::from(b'A' + nth)), 1)));
        names.push(("The last".to_owned(), 1));
        let of: Vec<(&str, usize)> = names
            .iter()
            .map(|(name, cards)| (name.as_str(), *cards))
            .collect();
        let made = plan(there("a", &of), &BTreeMap::new(), &Lists::default(), true);
        assert_eq!((of.len(), made.lists.len()), (30, 24));
        assert_eq!(made.empty, ["Quay D", "Quay H", "Quay L", "Quay P"]);
        let joined = [Joined {
            names: ["Done 2024", "Done 2025", "Done 2026"].map(str::to_owned).into(),
            into: "Done".to_owned(),
        }];
        assert_eq!(made.joined, joined);
        assert!(made.goes.iter().all(|list| list.to.is_some() == (list.cards > 0)));

        // With nothing that says the same, the smallest go to one that is there, and it is said.
        let of: Vec<(String, usize)> = (0..26)
            .map(|nth| (format!("Quay {}", char::from(b'A' + nth)), 30 - usize::from(nth)))
            .collect();
        let of: Vec<(&str, usize)> = of.iter().map(|(name, cards)| (name.as_str(), *cards)).collect();
        let made = plan(there("a", &of), &BTreeMap::new(), &Lists::default(), true);
        assert_eq!((made.lists.len(), made.joined.len()), (24, 2));
        assert!(made.goes.iter().all(|list| list.to.is_some()));
    }

    #[test]
    fn the_lists_of_several_boards_go_to_those_of_the_first() {
        let mut all = there("a", &[("To do", 1), ("Doing", 1), ("Done", 1)]);
        all.extend(there("b", &[("to-do", 1), ("Blocked", 1), ("Finished", 1)]));
        all.extend(there("c", &[("Notes", 1), ("Someday", 1), ("Old", 1)]));
        let made = plan(all, &BTreeMap::new(), &Lists::default(), true);
        assert_eq!(names_of(&made), ["To do", "Doing", "Done"]);
        assert_eq!(
            keys_of(&made),
            [
                "to-do", "doing", "done", "to-do", "doing", "done", "to-do", "doing", "done"
            ]
        );
        let by: Vec<Option<By>> = made.goes[3..].iter().map(|list| list.by).collect();
        let place = Some(By::Place);
        assert_eq!(
            by,
            [Some(By::Name), place, Some(By::Meaning), place, place, place]
        );
    }

    #[test]
    fn two_names_with_nothing_in_common_but_a_digit_stay_two() {
        let made = plan(
            there("a", &[("План 1", 1), ("Готово 1", 1), ("1", 1)]),
            &BTreeMap::new(),
            &Lists::default(),
            true,
        );
        assert_eq!(made.lists.len(), 3);
        assert_eq!(keys_of(&made).iter().collect::<BTreeSet<_>>().len(), 3);
    }
}
