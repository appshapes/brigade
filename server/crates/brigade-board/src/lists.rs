//! The board's lists: what their changes add up to, and the names a caller may give them.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::change::{Change, ListName, MAX_LIST_KEY};
use crate::text::{line, lower, same_without_case};

/// One list: a key that never changes and a name that can.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct List {
    pub key: String,
    pub name: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// The lists the board has, and those it had once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lists {
    pub current: Vec<List>,
    pub past: Vec<List>,
}

/// Those of a board whose lists nobody has changed: it has three from the start, and no file that says so.
impl Default for Lists {
    fn default() -> Self {
        Self::fold(&[])
    }
}

/// Why lists cannot be named as asked: the word two of them would answer to.
#[derive(Debug, PartialEq, Eq)]
pub struct Clash(pub String);

/// The list of `lists` with that key.
#[must_use]
pub fn by_key<'a>(lists: &'a [List], key: &str) -> Option<&'a List> {
    lists.iter().find(|list| list.key == key)
}

/// The list that `word` names: by its key first, then by its name.
#[must_use]
pub fn find<'a>(lists: &'a [List], word: &str) -> Option<&'a List> {
    let word = line(word);
    by_key(lists, &lower(&word)).or_else(|| lists.iter().find(|list| same_without_case(&list.name, &word)))
}

fn answers(lists: &[List], list: &List) -> bool {
    lists.iter().any(|other| {
        other.key == list.key
            || same_without_case(&other.name, &list.name)
            || other.key == lower(&list.name)
            || list.key == lower(&other.name)
    })
}

/// The key a list named `name` is made with.
#[must_use]
pub fn list_key(name: &str) -> String {
    let name = line(name);
    let mut key = String::new();
    let mut hyphen = false;
    for c in lower(&name).chars() {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit()) {
            hyphen = true;
            continue;
        }
        if hyphen && !key.is_empty() {
            key.push('-');
        }
        hyphen = false;
        key.push(c);
    }
    if key.len() > MAX_LIST_KEY {
        key.truncate(MAX_LIST_KEY);
        key.truncate(key.trim_end_matches('-').len());
    }
    if key.is_empty() {
        let hash = ring::digest::digest(&ring::digest::SHA256, name.as_bytes());
        let digits: String = hash.as_ref()[..4]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        key = format!("list-{digits}");
    }
    key
}

impl Lists {
    /// The lists as their changes make them, in the fold's order.
    #[must_use]
    pub(crate) fn fold(changes: &[&Change]) -> Self {
        // The lists as they were first named, in that order, and where each key is among them.
        let mut first: Vec<ListName> = Vec::new();
        let mut place: BTreeMap<String, usize> = BTreeMap::new();
        let mut renamed: BTreeMap<&str, &str> = BTreeMap::new();
        let mut hidden: BTreeMap<&str, bool> = BTreeMap::new();
        let mut current: Vec<String> = Vec::new();
        for (key, name) in [("todo", "Todo"), ("doing", "Doing"), ("done", "Done")] {
            place.insert(key.into(), first.len());
            first.push(ListName {
                key: key.into(),
                name: name.into(),
            });
            current.push(key.into());
        }
        for change in changes {
            if let Some(lists) = &change.lists {
                for list in lists {
                    if !place.contains_key(&list.key) {
                        place.insert(list.key.clone(), first.len());
                        first.push(list.clone());
                    }
                }
                let next: Vec<String> = lists.iter().map(|list| list.key.clone()).collect();
                // A list the board drops takes its hiding with it.
                hidden.retain(|key, _| {
                    !current.iter().any(|had| had == key) || next.iter().any(|kept| kept == key)
                });
                current = next;
            }
            if let Some(list) = &change.rename {
                renamed.insert(&list.key, &list.name);
            }
            // Hiding is of a list the board has at this point of the order.
            if let Some(hide) = change.hide.as_ref().filter(|hide| current.contains(&hide.key)) {
                hidden.insert(&hide.key, hide.hidden);
            }
        }
        let named = |list: &ListName| List {
            key: list.key.clone(),
            name: renamed
                .get(list.key.as_str())
                .map_or_else(|| list.name.clone(), |name| (*name).to_owned()),
            hidden: hidden.get(list.key.as_str()).copied().unwrap_or_default(),
        };
        Self {
            current: current
                .iter()
                .filter_map(|key| place.get(key).map(|at| &first[*at]))
                .map(named)
                .collect(),
            past: first
                .iter()
                .filter(|list| !current.contains(&list.key))
                .map(named)
                .collect(),
        }
    }

    /// The board's lists as `names` asks for them, in that order: a list the board has or had by its key or
    /// name, or a new one.
    ///
    /// # Errors
    /// The name that made two lists answer to one word.
    pub fn named(&self, names: &[&str]) -> Result<Vec<List>, Clash> {
        let mut lists: Vec<List> = Vec::with_capacity(names.len());
        for name in names {
            let name = line(name);
            let list = find(&self.current, &name)
                .or_else(|| find(&self.past, &name))
                .cloned()
                .unwrap_or_else(|| List {
                    key: self.new_key(&name, &lists),
                    name: name.clone(),
                    hidden: false,
                });
            if answers(&lists, &list) {
                return Err(Clash(name));
            }
            lists.push(list);
        }
        Ok(lists)
    }

    fn new_key(&self, name: &str, set: &[List]) -> String {
        let base = list_key(name);
        let taken = |key: &str| {
            self.current
                .iter()
                .chain(&self.past)
                .chain(set)
                .any(|list| list.key == key || lower(&list.name) == key)
        };
        let mut key = base.clone();
        for number in 2.. {
            if !taken(&key) {
                break;
            }
            let suffix = format!("-{number}");
            let stem = &base[..base.len().min(MAX_LIST_KEY - suffix.len())];
            let stem = if stem.len() < base.len() {
                stem.trim_end_matches('-')
            } else {
                stem
            };
            key = format!("{stem}{suffix}");
        }
        key
    }

    /// The list `word` names, as it would be called `name`; `Ok(None)` when the board has no such list.
    ///
    /// # Errors
    /// When another list of the board already answers to the name.
    pub fn renamed(&self, word: &str, name: &str) -> Result<Option<List>, Clash> {
        let Some(was) = find(&self.current, word) else {
            return Ok(None);
        };
        let name = line(name);
        let taken = self.current.iter().any(|other| {
            other.key != was.key && (same_without_case(&other.name, &name) || other.key == lower(&name))
        });
        if taken {
            return Err(Clash(name));
        }
        Ok(Some(List { name, ..was.clone() }))
    }
}

impl From<&List> for ListName {
    fn from(list: &List) -> Self {
        Self {
            key: list.key.clone(),
            name: list.name.clone(),
        }
    }
}
