//! The board: every change file of a team, by where it is, and what they add up to.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::change::{Change, MAX_CHANGES, MAX_ITEMS, change_name, valid_id};
use crate::item::Item;
use crate::lists::{List, Lists};
use crate::marks::Said;
use crate::people::{MAX_PEOPLE, People};
use crate::projects::{MAX_PROJECTS, MAX_REQUIREMENTS, Project, Requirement};
use crate::releases::{MAX_RELEASES, Release};
use crate::versions::{Had, every_text};

/// The entries of one directory by name: `None` for one that a reader does not take.
///
/// Nothing ever leaves a directory, so what lies past a reader's cap once lies there for good, and only its name
/// is kept.
///
/// A change is pointed to: a tree has room for eleven entries at once, which most work items never have, and a copy of the board has the
/// same ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Directory {
    entries: BTreeMap<String, Option<Arc<Change>>>,
    /// The first name past a cap, when there is one.
    end: Option<String>,
}

/// A text that a change sets, and the versions it names.
type Wording<'a> = (&'a String, Option<&'a Vec<String>>);

/// What an entry did to the directory it was put in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Put {
    /// The name was there, with the content it came with first.
    Known,
    /// It is new, and the changes a reader takes are the same.
    Beside,
    /// It is new, and they are others.
    Read,
}

impl Directory {
    /// Keeps an entry, a change of the work item `id` or none.
    fn put(&mut self, id: &str, name: &str, content: Option<&[u8]>) -> Put {
        if self.entries.contains_key(name) {
            return Put::Known;
        }
        let past = self.end.as_deref().is_some_and(|end| name >= end);
        let change = content
            .filter(|_| !past && change_name(name))
            .and_then(|bytes| Change::read(id, name, bytes));
        let read = change.is_some();
        self.entries.insert(name.to_owned(), change.map(Arc::new));
        if !past && self.entries.len() > MAX_CHANGES && self.end_at_the_cap() || read {
            Put::Read
        } else {
            Put::Beside
        }
    }

    /// Finds the end again after an entry before it, and says whether a change fell out.
    fn end_at_the_cap(&mut self) -> bool {
        let mut changes = 0;
        let mut entries = self.entries.iter().enumerate();
        let end = entries.find_map(|(index, (name, change))| {
            if index >= 2 * MAX_CHANGES || changes >= MAX_CHANGES {
                return Some(name.clone());
            }
            changes += usize::from(change.is_some());
            None
        });
        let Some(end) = end else {
            return false;
        };
        let mut fell = false;
        for (name, change) in self.entries.range_mut(end.clone()..) {
            if self.end.as_ref().is_some_and(|was| name >= was) {
                break;
            }
            fell |= change.take().is_some();
        }
        self.end = Some(end);
        fell
    }

    /// The changes a reader takes, the first by name out of at most twice as many entries, in the fold's order.
    fn changes(&self) -> Vec<&Change> {
        let mut changes: Vec<&Change> = self.entries.values().flatten().map(AsRef::as_ref).collect();
        changes.sort_by(|a, b| (a.seq, a.at, &a.name).cmp(&(b.seq, b.at, &b.name)));
        changes
    }

    /// Every text that the changes gave with `of`, oldest first.
    fn texts(&self, people: &People, of: impl Fn(&Change) -> Option<Wording<'_>>) -> Vec<Had> {
        let changes = self.changes().into_iter();
        every_text(changes.filter_map(|change| {
            let (text, named) = of(change)?;
            Some((change, people.by(change), text, named))
        }))
    }

    fn skipped(&self) -> usize {
        self.entries.len() - self.entries.values().flatten().count()
    }
}

/// Keeps an entry of a place that has a directory for each id: with a name and the content below it, or alone.
fn put_below(files: &mut BTreeMap<String, Directory>, id: &str, below: Option<(&str, Option<&[u8]>)>) -> Put {
    if let Some((name, content)) = below.filter(|_| valid_id(id)) {
        return files.entry(id.to_owned()).or_default().put(id, name, content);
    }
    match files.entry(id.to_owned()) {
        Entry::Occupied(_) => Put::Known,
        Entry::Vacant(entry) => {
            entry.insert(Directory::default());
            Put::Beside
        }
    }
}

/// A place that has a directory for each id, and what each makes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Below<T> {
    files: BTreeMap<String, Directory>,
    /// What the directories make, past the reader's cap too.
    folded: BTreeMap<String, T>,
    /// The first entry past the reader's cap, when there is one.
    end: Option<String>,
}

impl<T> Below<T> {
    /// Folds the directories of those ids again, and finds the end: the first `most` that make something, out of at
    /// most twice as many entries.
    fn fold(&mut self, ids: &BTreeSet<String>, most: usize, make: impl Fn(&str, &[&Change]) -> Option<T>) {
        for id in ids {
            match self
                .files
                .get(id)
                .and_then(|directory| make(id, &directory.changes()))
            {
                Some(one) => self.folded.insert(id.clone(), one),
                None => self.folded.remove(id),
            };
        }
        let mut held = 0;
        self.end = self.files.keys().enumerate().find_map(|(index, id)| {
            if index >= 2 * most || held >= most {
                return Some(id.clone());
            }
            held += usize::from(self.folded.contains_key(id));
            None
        });
    }

    fn within(&self, id: &str) -> bool {
        self.end.as_deref().is_none_or(|end| id < end)
    }

    /// What a reader takes, by id.
    pub(crate) fn held(&self) -> impl Iterator<Item = &T> {
        let within = self.folded.iter().take_while(|(id, _)| self.within(id));
        within.map(|(_, one)| one)
    }

    pub(crate) fn get(&self, id: &str) -> Option<&T> {
        self.folded.get(id).filter(|_| self.within(id))
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut T> {
        self.folded.get_mut(id)
    }
}

/// How far the changes of a directory go: the highest sequence, and how many there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    pub seq: i64,
    pub changes: usize,
}

impl Extent {
    pub(crate) fn of(changes: &[&Change]) -> Self {
        Self {
            seq: changes.iter().map(|change| change.seq).max().unwrap_or_default(),
            changes: changes.len(),
        }
    }
}

/// A team's board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    lists_files: Directory,
    roadmap_files: Directory,
    /// Every entry of `items/`; one that is no work item's directory has no entries of its own.
    item_files: BTreeMap<String, Directory>,
    /// Every entry of `people/`, as `item_files` has those of `items/`.
    people_files: BTreeMap<String, Directory>,
    /// The first entry of `people/` past a reader's cap, when there is one.
    people_end: Option<String>,
    /// The work items the directories make, past the reader's cap too: [`Board::items`] is within it.
    pub(crate) folded: BTreeMap<String, Arc<Item>>,
    /// The first entry of `items/` past a reader's cap, when there is one.
    items_end: Option<String>,
    pub(crate) project_files: Below<Project>,
    pub(crate) requirement_files: Below<Requirement>,
    pub(crate) release_files: Below<Release>,
    /// The releases that say something of a work item, by its id. A release never comes to say less, but one past the
    /// reader's cap is no release.
    pub(crate) said_in: BTreeMap<String, BTreeSet<String>>,

    pub lists: Lists,
    /// When each list was hidden last and by whom, by its key.
    pub(crate) hid: BTreeMap<String, Said>,
    pub people: People,
    /// The ids the latest order of the roadmap names.
    pub order: Vec<String>,
    pub(crate) lists_extent: Extent,
    pub(crate) order_extent: Extent,
}

/// A field that holds a text, of what has that id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextOf<'a> {
    Title(&'a str),
    Description(&'a str),
    Demand(&'a str),
    RequirementText(&'a str),
    ProjectText(&'a str),
    OutOfScope(&'a str),
}

impl Board {
    /// The board that files make: each its path below the board's folder, and its content.
    pub fn of<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Self {
        let mut board = Self::default();
        board.put(files);
        board
    }

    /// Every text that one field of a work item, a requirement or a project has had, oldest first: the last is the one
    /// shown. `None` for what the board does not have.
    #[must_use]
    pub fn texts(&self, of: TextOf<'_>) -> Option<Vec<Had>> {
        let people = &self.people;
        match of {
            TextOf::Title(id) | TextOf::Description(id) => {
                self.item(id)?;
                let is_title = matches!(of, TextOf::Title(_));
                Some(self.item_files.get(id)?.texts(people, |change| {
                    let set = change.set.as_ref()?;
                    let over = set.over.as_ref();
                    if is_title {
                        Some((set.title.as_ref()?, over.and_then(|over| over.title.as_ref())))
                    } else {
                        let named = over.and_then(|over| over.description.as_ref());
                        Some((set.description.as_ref()?, named))
                    }
                }))
            }
            TextOf::Demand(id) | TextOf::RequirementText(id) => {
                self.requirement(id)?;
                let is_demand = matches!(of, TextOf::Demand(_));
                Some(self.requirement_files.files.get(id)?.texts(people, |change| {
                    let set = change.requirement.as_ref()?;
                    let over = set.over.as_ref();
                    if is_demand {
                        Some((set.title.as_ref()?, over.and_then(|over| over.title.as_ref())))
                    } else {
                        Some((set.text.as_ref()?, over.and_then(|over| over.text.as_ref())))
                    }
                }))
            }
            TextOf::ProjectText(id) | TextOf::OutOfScope(id) => {
                self.project(id)?;
                let is_text = matches!(of, TextOf::ProjectText(_));
                Some(self.project_files.files.get(id)?.texts(people, |change| {
                    let set = change.project.as_ref()?;
                    let over = set.over.as_ref();
                    if is_text {
                        Some((set.text.as_ref()?, over.and_then(|over| over.text.as_ref())))
                    } else {
                        let named = over.and_then(|over| over.out_of_scope.as_ref());
                        Some((set.out_of_scope.as_ref()?, named))
                    }
                }))
            }
        }
    }

    /// Takes more files, folds what they touch once, and gives back the paths of those that are new: a name the
    /// board has keeps the content it came with first.
    ///
    /// A path is one below `lists/`, `roadmap/`, `people/`, `projects/`, `requirements/`, `releases/` or `items/`; what
    /// lies below an entry of the last five that is no directory of an id is one entry with it. Anything else in the folder is not the
    /// board's, as file sync's marker.
    pub fn put<'a>(&mut self, files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Vec<&'a str> {
        let mut new = Vec::new();
        let (mut lists, mut roadmap, mut people, mut items) = (false, false, false, BTreeSet::new());
        let (mut projects, mut requirements, mut releases) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let entries = self.item_files.len();
        for (path, content) in files {
            let mut parts = path.splitn(4, '/');
            let (first, second, third) = (parts.next(), parts.next(), parts.next());
            let put = match (first, second, third) {
                (Some("lists"), Some(name), deeper) => {
                    let put = self
                        .lists_files
                        .put("", name, deeper.is_none().then_some(content));
                    lists |= put == Put::Read;
                    put
                }
                (Some("roadmap"), Some(name), deeper) => {
                    let put = self
                        .roadmap_files
                        .put("", name, deeper.is_none().then_some(content));
                    roadmap |= put == Put::Read;
                    put
                }
                (Some("items"), Some(id), below) => {
                    let below = below.map(|name| (name, parts.next().is_none().then_some(content)));
                    let put = put_below(&mut self.item_files, id, below);
                    if put == Put::Read {
                        items.insert(id);
                    }
                    put
                }
                (Some("people"), Some(id), below) => {
                    let below = below.map(|name| (name, parts.next().is_none().then_some(content)));
                    let put = put_below(&mut self.people_files, id, below);
                    // An entry that is nobody counts towards the reader's cap.
                    people |= put == Put::Read || put == Put::Beside;
                    put
                }
                (Some(place @ ("projects" | "requirements" | "releases")), Some(id), below) => {
                    let below = below.map(|name| (name, parts.next().is_none().then_some(content)));
                    let (files, touched) = match place {
                        "projects" => (&mut self.project_files.files, &mut projects),
                        "releases" => (&mut self.release_files.files, &mut releases),
                        _ => (&mut self.requirement_files.files, &mut requirements),
                    };
                    let put = put_below(files, id, below);
                    if put != Put::Known {
                        touched.insert(id.to_owned());
                    }
                    put
                }
                _ => Put::Known,
            };
            if put != Put::Known {
                new.push(path);
            }
        }
        if roadmap {
            self.fold_order();
        }
        let others = people && self.fold_people();
        if lists {
            self.fold_lists();
        }
        if lists || others {
            self.fold_hidden();
        }
        if lists || others {
            // The names of the lists and of the people are in every item's history, so a change of them folds every
            // item again.
            let ids: Vec<String> = self.item_files.keys().cloned().collect();
            ids.iter().for_each(|id| self.fold_item(id));
        } else {
            items.iter().for_each(|id| self.fold_item(id));
        }
        if others {
            projects.extend(self.project_files.files.keys().cloned());
            requirements.extend(self.requirement_files.files.keys().cloned());
            releases.extend(self.release_files.files.keys().cloned());
        }
        let people = &self.people;
        if !projects.is_empty() {
            let make = |id: &str, changes: &[&Change]| Project::fold(id, changes, people);
            self.project_files.fold(&projects, MAX_PROJECTS, make);
        }
        if !requirements.is_empty() {
            let make = |id: &str, changes: &[&Change]| Requirement::fold(id, changes, people);
            self.requirement_files.fold(&requirements, MAX_REQUIREMENTS, make);
        }
        if !releases.is_empty() {
            let make = |id: &str, changes: &[&Change]| Release::fold(id, changes, people);
            self.release_files.fold(&releases, MAX_RELEASES, make);
            for id in &releases {
                for item in self
                    .release_files
                    .get(id)
                    .into_iter()
                    .flat_map(Release::said_items)
                {
                    let said_in = self.said_in.entry(item.to_owned()).or_default();
                    said_in.insert(id.clone());
                }
            }
        }
        if !requirements.is_empty() || !releases.is_empty() {
            self.date_the_marks();
        }
        if self.item_files.len() > MAX_ITEMS && (self.item_files.len() != entries || !items.is_empty()) {
            self.end_at_the_cap();
        }
        if !new.is_empty() {
            self.decide();
        }
        new
    }

    /// Says from when each mark is true, which the releases it is said of decide.
    fn date_the_marks(&mut self) {
        let mut requirements = std::mem::take(&mut self.requirement_files.folded);
        for one in requirements.values_mut() {
            self.date(&mut one.marks);
        }
        self.requirement_files.folded = requirements;
    }

    fn fold_lists(&mut self) {
        let changes = self.lists_files.changes();
        self.lists_extent = Extent::of(&changes);
        self.lists = Lists::fold(&changes);
    }

    fn fold_hidden(&mut self) {
        let changes = self.lists_files.changes();
        let hiding = changes.iter().filter_map(|change| {
            let hide = change.hide.as_ref().filter(|hide| hide.hidden)?;
            Some((hide.key.clone(), Said::of(change, &self.people)))
        });
        self.hid = hiding.collect();
    }

    /// Folds the people again, and says whether they are others than before.
    fn fold_people(&mut self) -> bool {
        let mut held = 0;
        self.people_end = self
            .people_files
            .iter()
            .enumerate()
            .find_map(|(index, (id, directory))| {
                if index >= 2 * MAX_PEOPLE || held >= MAX_PEOPLE {
                    return Some(id.clone());
                }
                let mut changes = directory.entries.values().flatten();
                held += usize::from(changes.any(|change| change.person.is_some()));
                None
            });
        let end = self.people_end.as_deref();
        let within = self
            .people_files
            .iter()
            .take_while(|(id, _)| end.is_none_or(|end| id.as_str() < end));
        let people = People::fold(within.map(|(id, directory)| (id, directory.changes())));
        let others = people != self.people;
        self.people = people;
        others
    }

    fn fold_order(&mut self) {
        let changes = self.roadmap_files.changes();
        self.order_extent = Extent::of(&changes);
        let last = changes.iter().rev().find_map(|change| change.order.clone());
        self.order = last.unwrap_or_default();
    }

    fn fold_item(&mut self, id: &str) {
        let Some(directory) = self.item_files.get(id) else {
            return;
        };
        match Item::fold(id, &directory.changes(), &self.lists.current, &self.people) {
            Some(item) => self.folded.insert(id.to_owned(), Arc::new(item)),
            None => self.folded.remove(id),
        };
    }

    fn end_at_the_cap(&mut self) {
        let mut held = 0;
        let mut ids = self.item_files.keys().enumerate();
        self.items_end = ids.find_map(|(index, id)| {
            if index >= 2 * MAX_ITEMS || held >= MAX_ITEMS {
                return Some(id.clone());
            }
            held += usize::from(self.folded.contains_key(id));
            None
        });
    }

    fn within(&self, id: &str) -> bool {
        self.items_end.as_deref().is_none_or(|end| id < end)
    }

    /// The work items a reader takes, by id: the first 20,000, out of at most twice as many entries.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.folded
            .values()
            .map(AsRef::as_ref)
            .take_while(|item: &&Item| self.within(&item.id))
    }

    /// The work item with that id.
    #[must_use]
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.folded.get(id).filter(|_| self.within(id)).map(AsRef::as_ref)
    }

    /// Whether the board has an entry of that id already, whatever is in it.
    pub(crate) fn has_entry(&self, id: &str) -> bool {
        self.item_files.contains_key(id)
    }

    /// Whether a directory has a change of that person's, made in no session, whose name ends in `ending`.
    pub(crate) fn has_change(&self, directory: &str, ending: &str, person: &str) -> bool {
        let entries = match directory.split_once('/') {
            Some(("items", id)) => self.item_files.get(id),
            Some(("projects", id)) => self.project_files.files.get(id),
            Some(("requirements", id)) => self.requirement_files.files.get(id),
            Some(("releases", id)) => self.release_files.files.get(id),
            _ if directory == "lists" => Some(&self.lists_files),
            _ if directory == "roadmap" => Some(&self.roadmap_files),
            _ => None,
        };
        let mut changes = entries.into_iter().flat_map(|of| of.entries.values().flatten());
        changes.any(|change| {
            let name = change.name.strip_suffix(".json").unwrap_or(&change.name);
            name.ends_with(ending) && change.by_id == person && change.session.is_empty()
        })
    }

    /// Whether there is more on the board than a reader takes: one more work item can then put another one out.
    #[must_use]
    pub fn is_past_the_cap(&self) -> bool {
        self.items_end.is_some()
    }

    /// How many entries a reader leaves out: what is no change and no work item, and what is past a cap.
    #[must_use]
    pub fn skipped(&self) -> usize {
        let below = |files: &BTreeMap<String, Directory>, end: Option<&str>| {
            files
                .iter()
                .map(|(id, directory)| {
                    if directory.entries.is_empty() || end.is_some_and(|end| id.as_str() >= end) {
                        1
                    } else {
                        directory.skipped()
                    }
                })
                .sum::<usize>()
        };
        self.lists_files.skipped()
            + self.roadmap_files.skipped()
            + below(&self.people_files, self.people_end.as_deref())
            + below(&self.item_files, self.items_end.as_deref())
            + below(&self.project_files.files, self.project_files.end.as_deref())
            + below(
                &self.requirement_files.files,
                self.requirement_files.end.as_deref(),
            )
            + below(&self.release_files.files, self.release_files.end.as_deref())
    }

    /// Every item by number, then by creation: the order that decides which of two keeps a number.
    #[must_use]
    pub fn by_number(&self) -> Vec<&Item> {
        let mut items: Vec<&Item> = self.items().collect();
        items.sort_by(|a, b| (a.number, a.created_at, &a.id).cmp(&(b.number, b.created_at, &b.id)));
        items
    }

    /// The items that carry a number an older one carries too, in the order they are given another.
    #[must_use]
    pub fn clashes(&self) -> Vec<&Item> {
        self.by_number()
            .windows(2)
            .filter(|pair| pair[0].number == pair[1].number)
            .map(|pair| pair[1])
            .collect()
    }

    /// The number a new work item takes: one more than any a work item has or had.
    #[must_use]
    pub fn next_number(&self) -> i64 {
        1 + self
            .items()
            .flat_map(|item| {
                let had = item.former_numbers.iter().chain(&item.ranges);
                had.chain([&item.number])
            })
            .max()
            .copied()
            .unwrap_or_default()
    }

    /// The roadmap items that have not ended: those the order names, as it names them, then the others by number.
    #[must_use]
    pub fn roadmap(&self) -> Vec<&Item> {
        let open = |item: &&Item| item.is_roadmap() && !item.ended();
        let mut items: Vec<&Item> = self
            .order
            .iter()
            .filter_map(|id| self.item(id))
            .filter(open)
            .collect();
        let named = items.len();
        for item in self.by_number().into_iter().filter(open) {
            if !items[..named].iter().any(|had| had.id == item.id) {
                items.push(item);
            }
        }
        items
    }

    /// The roadmap item a work item is under, when the board has it as one.
    #[must_use]
    pub fn roadmap_of(&self, item: &Item) -> Option<&Item> {
        if item.is_roadmap() {
            return None;
        }
        self.item(&item.roadmap).filter(|above| above.is_roadmap())
    }

    /// The list for finished work: the one keyed `done`, else the last the board shows.
    #[must_use]
    pub fn finished_list(&self) -> Option<&List> {
        let lists = &self.lists.current;
        crate::lists::by_key(lists, "done").or_else(|| lists.iter().rev().find(|list| !list.hidden))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server keeps every change of every board for as long as somebody uses it, and most say one short thing.
    #[test]
    fn a_change_takes_no_room_for_what_it_does_not_say() {
        let empty = size_of::<Change>();
        assert!(empty <= 640, "a change that says nothing takes {empty} bytes");
        let entry = size_of::<Option<Arc<Change>>>();
        assert_eq!(entry, size_of::<usize>(), "a directory points to its changes");
    }

    #[test]
    fn a_copy_of_a_board_has_the_same_changes_and_work_items() {
        let id = "0a1b2c3d4e5f6071";
        let path = format!("items/{id}/000000001-1770000000000-0a1b2c3d.json");
        let change = br#"{"v":1,"item":"0a1b2c3d4e5f6071","seq":1,"at":"2026-12-30T10:00:00Z","set":{"title":"The gate","number":1,"list":"todo"}}"#;
        let mut board = Board::default();
        board.put([(path.as_str(), &change[..])]);
        let copy = board.clone();
        let of = |board: &Board| {
            let change = board.item_files[id].entries.values().flatten().next();
            (Arc::as_ptr(change.unwrap()), Arc::as_ptr(&board.folded[id]))
        };
        assert_eq!(of(&board), of(&copy));
    }
}
