//! What the board holds of a file on a work item: its name, its size and what tells its bytes from any others. The bytes are
//! on the team's Brigade server alone, which gives out what they are and never what a change says of them: like all of the
//! folder, this is anyone's text. The Go side's `files.go` has the same.
//!
//! A file's bytes never change, so what the first change that adds it says of it holds, and a second one that adds the same
//! says nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::board::Board;
use crate::change::{Change, MAX_NUMBER, valid_id};
use crate::elsewhere::{Theirs, valid_elsewhere_id};
use crate::item::Item;
use crate::json::{Malformed, Members};
use crate::people::Who;
use crate::text::{cut, line};
use crate::time::Instant;

pub const MAX_FILES_IN_CHANGE: usize = 20;
pub const MAX_FILE_NAME: usize = 200;
pub const MAX_FILE_SIZE: i64 = 1 << 40;
const MAX_KIND: usize = 64;
/// How many files a work item is read to have or to have had.
pub const MAX_FILES_READ: usize = 1000;

/// What a line of the history says of the files of one change: the first few by name, and not all of a long name. Written small,
/// a change can do something to many.
const MAX_FILES_NAMED: usize = 5;
const MAX_FILE_NAME_NAMED: usize = 60;

/// The name of a file whose own cannot be used.
const NO_NAME: &str = "file";

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(number: &i64) -> bool {
    *number == 0
}

/// What a change says of one file: all of it, when it adds the file, or with `gone` that it takes the file away (true) or puts
/// it back (false).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FileFields {
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub size: i64,
    /// A media type, `image/png`, as the server read it from the bytes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The bytes' SHA-256: `sha256:` and 64 hexadecimal digits.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub print: String,
    /// A picture's sides, and whether the server has a small version of it too.
    #[serde(skip_serializing_if = "is_zero")]
    pub wide: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub high: i64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub small: bool,
    /// Its id in the tool that it came from: a text from there names it by that.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub there: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone: Option<bool>,
    /// Beside a `gone` that is true: the file is gone in the tool that it came from, or only some may read it there, so nothing here
    /// puts it back (ADR 0155). Whoever knows nothing of it reads `gone` alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub for_good: bool,
    /// The id that the tool gave it when it was put on the card there, and empty once it is there no more. The server says it, of a
    /// file that the item has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub went: Option<String>,
}

/// A file of a work item, and who added it when.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct File {
    pub id: String,
    pub name: String,
    pub size: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    pub print: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub wide: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub high: i64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub small: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub there: String,
    /// Its id on the card in another tool that it was added to from here.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub went: String,
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// That it was added in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
    /// When it was taken away, for one that is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone_at: Option<Instant>,
    /// Of one that is gone, that nothing puts it back. Its name is told no more.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub for_good: bool,
    /// Of one that is gone for good, that somebody here had removed it before.
    #[serde(skip)]
    pub was_removed: bool,
}

/// The name a file goes by: on one line, and nothing of a path.
#[must_use]
pub fn file_name(name: &str) -> String {
    let name = line(name);
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    if ["", ".", ".."].contains(&name) {
        return NO_NAME.to_owned();
    }
    cut(name.to_owned(), MAX_FILE_NAME)
}

/// Whether it can be a media type without parameters.
fn valid_kind(kind: &str) -> bool {
    let plain = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'z' | b'-' | b'+' | b'.');
    let word = |word: &str| !word.is_empty() && word.bytes().all(plain);
    kind.len() <= MAX_KIND
        && kind
            .split_once('/')
            .is_some_and(|(of, one)| word(of) && word(one))
}

/// Whether it can be a file's print.
#[must_use]
pub fn valid_print(print: &str) -> bool {
    let digit = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    let digits = print.strip_prefix("sha256:");
    digits.is_some_and(|digits| digits.len() == 64 && digits.bytes().all(digit))
}

impl FileFields {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        Ok(Self {
            id: members.text("id")?,
            name: members.text("name")?,
            size: members.integer("size")?.unwrap_or_default(),
            kind: members.text("kind")?,
            print: members.text("print")?,
            wide: members.integer("wide")?.unwrap_or_default(),
            high: members.integer("high")?.unwrap_or_default(),
            small: members.get("small")?.unwrap_or_default(),
            there: members.text("there")?,
            gone: members.get("gone")?,
            for_good: members.get("for_good")?.unwrap_or_default(),
            went: members.get("went")?,
        })
    }

    /// What can be used of a change's files, each once.
    pub(crate) fn clean(all: Vec<Self>) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for mut file in all {
            let is_one = valid_id(&file.id)
                && (file.gone.is_some() || file.went.is_some() || valid_print(&file.print));
            if !is_one || out.len() >= MAX_FILES_IN_CHANGE || out.iter().any(|had| had.id == file.id) {
                continue;
            }
            if file.gone.is_some() || file.went.is_some() {
                out.push(Self {
                    id: file.id,
                    gone: file.gone,
                    for_good: file.for_good && file.gone == Some(true),
                    went: file.went.filter(|id| id.is_empty() || valid_elsewhere_id(id)),
                    ..Self::default()
                });
                continue;
            }
            file.name = file_name(&file.name);
            file.for_good = false;
            file.size = file.size.clamp(0, MAX_FILE_SIZE);
            if !valid_kind(&file.kind) {
                file.kind.clear();
            }
            (file.wide, file.high) = (file.wide.clamp(0, MAX_NUMBER), file.high.clamp(0, MAX_NUMBER));
            if file.wide == 0 || file.high == 0 {
                (file.wide, file.high) = (0, 0);
            }
            if !valid_elsewhere_id(&file.there) {
                file.there.clear();
            }
            out.push(file);
        }
        out
    }
}

impl Board {
    /// The ids of the files that some work item has. The bytes of every other can go.
    #[must_use]
    pub fn files_named(&self) -> BTreeSet<String> {
        let all = self.items().flat_map(|item| &item.files);
        all.map(|file| file.id.clone()).collect()
    }

    /// The ids of the files that some work item has, or had, and that were added after a moment, as their dates say.
    #[must_use]
    pub fn files_after(&self, moment: Instant) -> BTreeSet<String> {
        let all = self
            .items()
            .flat_map(|item| item.files.iter().chain(&item.files_gone));
        all.filter(|file| file.at > moment)
            .map(|file| file.id.clone())
            .collect()
    }

    /// A file that some work item has, by its id.
    #[must_use]
    pub fn file(&self, id: &str) -> Option<&File> {
        self.items()
            .flat_map(|item| &item.files)
            .find(|file| file.id == id)
    }

    /// The fingerprint that the board gives of a file that some work item has, by its id. Work items that differ in it give none: one
    /// of them is not true, and nobody can say which.
    #[must_use]
    pub fn print_of(&self, id: &str) -> Option<&str> {
        let all = self.items().flat_map(|item| &item.files);
        let mut prints = all.filter(|file| file.id == id).map(|file| file.print.as_str());
        let first = prints.next()?;
        Some(if prints.all(|print| print == first) {
            first
        } else {
            ""
        })
    }
}

/// The ids of the files that the change under that path says are gone for good, as a board reads it. Only a server writes that.
#[must_use]
pub fn said_gone_for_good(path: &str, content: &str) -> Vec<String> {
    let item = path.strip_prefix("items/").and_then(|path| path.split_once('/'));
    let change = item.and_then(|(id, name)| Change::read(id, name, content.as_bytes()));
    let files = change.into_iter().flat_map(|change| change.files);
    files.filter(|file| file.for_good).map(|file| file.id).collect()
}

fn is_of_jira(theirs: Option<&Theirs>) -> bool {
    theirs.is_some_and(|theirs| theirs.tool == "jira")
}

/// The files of an item that are gone for good after all of its changes. Only Jira can say so, and of its own files alone: one from another
/// tool can be put back, whatever somebody wrote by hand.
pub(crate) fn gone_for_good(changes: &[&Change]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let says_any = |change: &&Change| {
        is_of_jira(change.theirs.as_ref()) && change.files.iter().any(|file| file.for_good)
    };
    if !changes.iter().any(says_any) {
        return out;
    }
    let mut is_theirs = BTreeMap::new();
    for change in changes {
        let theirs = is_of_jira(change.theirs.as_ref());
        for file in &change.files {
            if file.gone.is_none() && file.went.is_none() {
                is_theirs.entry(file.id.as_str()).or_insert(theirs);
            }
            if file.for_good && theirs && is_theirs.get(file.id.as_str()) == Some(&true) {
                out.insert(file.id.clone());
            }
        }
    }
    out
}

impl Item {
    /// Does to the item's files what a change says, and says what that changed, and of which files. Those of `lost` are gone for good
    /// in the end, so no line names them, also none from before that.
    pub(crate) fn keep_files(
        &mut self,
        change: &Change,
        by: &Who,
        lost: &BTreeSet<String>,
    ) -> (Vec<String>, Vec<String>) {
        let (mut what, mut of) = (Vec::new(), Vec::new());
        let mut now_lost = 0;
        for file in &change.files {
            let had = self.all_files.iter().position(|had| had.id == file.id);
            if let (Some(at), Some(went), Some(_)) = (had, &file.went, &change.theirs) {
                self.all_files[at].went.clone_from(went);
            }
            if let Some(had) = had.map(|at| &mut self.all_files[at]) {
                if had.for_good {
                    continue;
                }
                if file.for_good && is_of_jira(change.theirs.as_ref()) && is_of_jira(had.theirs.as_ref()) {
                    (had.for_good, had.was_removed) = (true, had.gone_at.is_some());
                    had.gone_at.get_or_insert(change.at);
                    now_lost += 1;
                    of.push(file.id.clone());
                    continue;
                }
            }
            let (done, at) = match (file.gone, had) {
                (None, None) if file.went.is_none() && self.all_files.len() < MAX_FILES_READ => {
                    self.all_files.push(File {
                        id: file.id.clone(),
                        name: file.name.clone(),
                        size: file.size,
                        kind: file.kind.clone(),
                        print: file.print.clone(),
                        wide: file.wide,
                        high: file.high,
                        small: file.small,
                        there: file.there.clone(),
                        went: String::new(),
                        at: change.at,
                        by: by.name.clone(),
                        by_id: by.id.clone(),
                        session: change.session.clone(),
                        theirs: change.theirs.clone(),
                        gone_at: None,
                        for_good: false,
                        was_removed: false,
                    });
                    ("added", self.all_files.len() - 1)
                }
                (Some(gone), Some(at)) if gone != self.all_files[at].gone_at.is_some() => {
                    self.all_files[at].gone_at = gone.then_some(change.at);
                    (if gone { "removed" } else { "put back" }, at)
                }
                _ => continue,
            };
            // What follows after "; " in a line of the history is another thing that was done.
            if what.len() < MAX_FILES_NAMED {
                let name = if lost.contains(&file.id) {
                    "a file".to_owned()
                } else {
                    cut(self.all_files[at].name.clone(), MAX_FILE_NAME_NAMED).replace(';', ",")
                };
                what.push(format!("{done} {name}"));
            }
            of.push(file.id.clone());
        }
        match of.len() - now_lost - what.len() {
            0 => {}
            1 => what.push("and 1 more file".to_owned()),
            more => what.push(format!("and {more} more files")),
        }
        match now_lost {
            0 => {}
            1 => what.push("deleted a file, or let only some read it".to_owned()),
            some => what.push(format!("deleted {some} files, or let only some read them")),
        }
        (what, of)
    }

    /// Sets which files the item has, and which it had: the one that was taken away last is the first of those.
    pub(crate) fn tell_files(&mut self) {
        let mut all = std::mem::take(&mut self.all_files);
        for file in all.iter_mut().filter(|file| file.for_good) {
            NO_NAME.clone_into(&mut file.name);
        }
        (self.files_gone, self.files) = all.into_iter().partition(|file| file.gone_at.is_some());
        self.files_gone
            .sort_by_key(|file| std::cmp::Reverse(file.gone_at));
    }
}
