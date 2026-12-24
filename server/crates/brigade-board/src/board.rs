//! The board: every change file of a team, by where it is, and what they add up to.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use crate::change::{Change, MAX_CHANGES, MAX_ITEMS, change_name, valid_id};
use crate::item::Item;
use crate::lists::{List, Lists};

/// The entries of one directory by name: `None` for one that a reader does not take.
///
/// Nothing ever leaves a directory, so what lies past a reader's cap once lies there for good, and only its name
/// is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Directory {
    entries: BTreeMap<String, Option<Change>>,
    /// The first name past a cap, when there is one.
    end: Option<String>,
}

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
        self.entries.insert(name.to_owned(), change);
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
        let mut changes: Vec<&Change> = self.entries.values().flatten().collect();
        changes.sort_by(|a, b| (a.seq, a.at, &a.name).cmp(&(b.seq, b.at, &b.name)));
        changes
    }

    fn skipped(&self) -> usize {
        self.entries.len() - self.entries.values().flatten().count()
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
    /// The work items the directories make, past the reader's cap too: [`Board::items`] is within it.
    folded: BTreeMap<String, Item>,
    /// The first entry of `items/` past a reader's cap, when there is one.
    items_end: Option<String>,

    pub lists: Lists,
    /// The ids the latest order of the roadmap names.
    pub order: Vec<String>,
    pub(crate) lists_extent: Extent,
    pub(crate) order_extent: Extent,
}

impl Board {
    /// The board that files make: each its path below the board's folder, and its content.
    pub fn of<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Self {
        let mut board = Self::default();
        board.fold_lists();
        board.put(files);
        board
    }

    /// Takes more files, folds what they touch once, and gives back the paths of those that are new: a name the
    /// board has keeps the content it came with first.
    ///
    /// A path is one below `lists/`, `roadmap/` or `items/`; what lies below an entry of `items/` that is no work
    /// item's directory is one entry with it. Anything else in the folder is not the board's, as file sync's marker.
    pub fn put<'a>(&mut self, files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Vec<&'a str> {
        let mut new = Vec::new();
        let (mut lists, mut roadmap, mut items) = (false, false, BTreeSet::new());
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
                (Some("items"), Some(id), Some(name)) if valid_id(id) => {
                    let content = parts.next().is_none().then_some(content);
                    let directory = self.item_files.entry(id.to_owned()).or_default();
                    let put = directory.put(id, name, content);
                    if put == Put::Read {
                        items.insert(id);
                    }
                    put
                }
                (Some("items"), Some(stray), _) => match self.item_files.entry(stray.to_owned()) {
                    Entry::Occupied(_) => Put::Known,
                    Entry::Vacant(entry) => {
                        entry.insert(Directory::default());
                        Put::Beside
                    }
                },
                _ => Put::Known,
            };
            if put != Put::Known {
                new.push(path);
            }
        }
        if roadmap {
            self.fold_order();
        }
        if lists {
            // The lists' names are in every item's history, so a change of them folds every item again.
            self.fold_lists();
            let ids: Vec<String> = self.item_files.keys().cloned().collect();
            ids.iter().for_each(|id| self.fold_item(id));
        } else {
            items.iter().for_each(|id| self.fold_item(id));
        }
        if self.item_files.len() > MAX_ITEMS && (self.item_files.len() != entries || !items.is_empty()) {
            self.end_at_the_cap();
        }
        new
    }

    fn fold_lists(&mut self) {
        let changes = self.lists_files.changes();
        self.lists_extent = Extent::of(&changes);
        self.lists = Lists::fold(&changes);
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
        match Item::fold(id, &directory.changes(), &self.lists.current) {
            Some(item) => self.folded.insert(id.to_owned(), item),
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
        self.folded.values().take_while(|item| self.within(&item.id))
    }

    /// The work item with that id.
    #[must_use]
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.folded.get(id).filter(|_| self.within(id))
    }

    /// How many entries a reader leaves out: what is no change and no work item, and what is past a cap.
    #[must_use]
    pub fn skipped(&self) -> usize {
        let items = self.item_files.iter().map(|(id, directory)| {
            if directory.entries.is_empty() || !self.within(id) {
                1
            } else {
                directory.skipped()
            }
        });
        self.lists_files.skipped() + self.roadmap_files.skipped() + items.sum::<usize>()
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
            .flat_map(|item| item.former_numbers.iter().chain([&item.number]))
            .max()
            .copied()
            .unwrap_or_default()
    }

    /// The open roadmap items: those the order names, as it names them, then the others by number.
    #[must_use]
    pub fn roadmap(&self) -> Vec<&Item> {
        let open = |item: &&Item| item.is_roadmap() && !item.closed;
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

    /// Whether a work item is finished: closed, or in the list for finished work.
    #[must_use]
    pub fn finished(&self, item: &Item) -> bool {
        item.closed || self.finished_list().is_some_and(|list| list.key == item.list)
    }
}
