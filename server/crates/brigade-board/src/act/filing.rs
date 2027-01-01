//! Files on a work item: added, taken away and put back.
//!
//! An act names a file that the server has already. What the file is, the server says ([`Act::say_files`]) and nobody else.

use serde::Deserialize;

use super::{Act, Reason, Refusal, no};
use crate::files::{FileFields, MAX_FILES_IN_CHANGE, MAX_FILES_READ, file_name, valid_print};
use crate::item::Item;
use crate::text::carries_credential;

/// How many files a work item can have.
pub const MAX_FILES: usize = 100;

/// A file that goes on a work item, under the name that whoever adds it gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct NewFile {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// What the server says it is.
    #[serde(skip)]
    is: FileFields,
}

impl Act {
    fn new_files(&self) -> &[NewFile] {
        match self {
            Self::Add { files, .. } | Self::Edit { files, .. } | Self::Comment { files, .. } => files,
            Self::Files { add, .. } => add,
            _ => &[],
        }
    }

    /// Whether it does something with files.
    #[must_use]
    pub fn is_of_files(&self) -> bool {
        matches!(self, Self::Files { .. }) || !self.new_files().is_empty()
    }

    /// The ids of the files that the act adds, and of those that it puts back.
    #[must_use]
    pub fn files_needed(&self) -> (Vec<&str>, Vec<&str>) {
        let back = if let Self::Files { back, .. } = self {
            back.as_slice()
        } else {
            &[]
        };
        (
            self.new_files().iter().map(|file| file.id.as_str()).collect(),
            back.iter().map(String::as_str).collect(),
        )
    }

    /// Says what each file is that the act adds. One of which nothing is said is refused.
    pub fn say_files(&mut self, all: &[FileFields]) {
        let files = match self {
            Self::Add { files, .. } | Self::Edit { files, .. } | Self::Comment { files, .. } => files,
            Self::Files { add, .. } => add,
            _ => return,
        };
        for file in files {
            if let Some(is) = all.iter().find(|is| is.id == file.id) {
                file.is = is.clone();
            }
        }
    }
}

/// What a change says of files that it adds to an item, or to one that it makes. One that the item has is passed over, and
/// one that it had is put back.
pub(super) fn new(files: &[NewFile], item: Option<&Item>) -> Result<Vec<FileFields>, Refusal> {
    at_once(files.len())?;
    let mut out: Vec<FileFields> = Vec::new();
    for file in files {
        let is_in = |all: &[crate::files::File]| all.iter().any(|had| had.id == file.id);
        if out.iter().any(|had| had.id == file.id) || item.is_some_and(|item| is_in(&item.files)) {
            continue;
        }
        if file.is.id != file.id || !valid_print(&file.is.print) {
            return no(Reason::NoSuchFile, "add");
        }
        let had = item.and_then(|item| item.files_gone.iter().find(|had| had.id == file.id));
        if had.is_some_and(|had| had.for_good) {
            return no(Reason::NoSuchFile, "add");
        }
        if had.is_some() {
            out.push(said(&file.id, false));
            continue;
        }
        let name = file_name(&file.name);
        if carries_credential(&name) {
            return no(Reason::SecretShaped, "file_name");
        }
        out.push(FileFields {
            name,
            gone: None,
            ..file.is.clone()
        });
    }
    fits(item, &out)?;
    Ok(out)
}

fn said(id: &str, is_gone: bool) -> FileFields {
    FileFields {
        id: id.to_owned(),
        gone: Some(is_gone),
        ..FileFields::default()
    }
}

/// Before anything else is said of them: whoever asks the act has not looked what each of too many is.
fn at_once(count: usize) -> Result<(), Refusal> {
    if count > MAX_FILES_IN_CHANGE {
        return no(Reason::TooMany, "files_at_once");
    }
    Ok(())
}

fn fits(item: Option<&Item>, change: &[FileFields]) -> Result<(), Refusal> {
    let count = |is: fn(&FileFields) -> bool| change.iter().filter(|file| is(file)).count();
    let (more, added) = (
        count(|file| file.gone != Some(true)),
        count(|file| file.gone.is_none()),
    );
    let (has, had) = item.map_or((0, 0), |item| (item.files.len(), item.files_gone.len()));
    if more > 0 && has + more > MAX_FILES {
        return no(Reason::TooMany, "files");
    }
    // A reader passes over what is beyond, so nobody would see it.
    if added > 0 && has + had + added > MAX_FILES_READ {
        return no(Reason::BoardFull, "files");
    }
    Ok(())
}

/// What a change says that adds files, takes some away and puts others back. What is so already is passed over.
pub(super) fn change(
    item: &Item,
    add: &[NewFile],
    remove: &[String],
    back: &[String],
) -> Result<Vec<FileFields>, Refusal> {
    at_once(add.len() + remove.len() + back.len())?;
    let mut out = new(add, Some(item))?;
    for (ids, is_gone, field) in [(remove, true, "remove"), (back, false, "back")] {
        let (from, to) = if is_gone {
            (&item.files, &item.files_gone)
        } else {
            (&item.files_gone, &item.files)
        };
        for id in ids {
            if out.iter().any(|had| had.id == *id) || to.iter().any(|file| file.id == *id) {
                continue;
            }
            if !from.iter().any(|file| file.id == *id && !file.for_good) {
                return no(Reason::NoSuchFile, field);
            }
            out.push(said(id, is_gone));
        }
    }
    fits(Some(item), &out)?;
    Ok(out)
}
