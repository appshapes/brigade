//! The board's writer: every act is one new change file. The caller has the clock and the randomness, and puts
//! what it is handed in the board and on the disk.

use std::collections::BTreeMap;

use crate::board::{Board, Extent};
use crate::change::{
    Change, Fields, Hide, ListName, MAX_CHANGE_BYTES, MAX_CHANGES, MAX_ITEMS, MAX_NUMBER, MAX_SEQ, VERSION,
};
use crate::decisions::{DecisionFields, place};
use crate::elsewhere::{Elsewhere, Theirs};
use crate::files::FileFields;
use crate::item::Item;
use crate::lists::List;
use crate::marks::{Cause, Considered, MAX_ASKED, MarkFields, SAME, TAKEN_BACK};
use crate::people::Person;
use crate::place::{Misplaced, Spot};
use crate::projects::{
    MAX_PROJECTS, MAX_REQUIREMENTS, Project, ProjectFields, Record, Requirement, RequirementFields,
};
use crate::releases::{MAX_RELEASES, MAX_SAID, Release, ReleaseFields, ReleaseOver};
use crate::text::{block, carries_credential, line};
use crate::time::Instant;
use crate::versions::Over;

/// Why an act is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The board, the work item, the lists or the numbers are at a cap.
    Full,
    /// Another work item has the number, or none can have it.
    NumberTaken,
    /// The change is larger than a reader takes.
    TooLarge,
    Empty,
    TooLong,
    SecretShaped,
    /// A project's fields and a comment in one change.
    OneAtATime,
    /// The work item cannot be put where it was to go.
    Misplaced(Misplaced),
}

/// Who a change is by, when, and where the random part of its names comes from.
pub struct Author<'a> {
    /// The member's label as the roster shows it, and the session's name; either may be empty.
    pub member: &'a str,
    /// The id of the member's person; empty while there is none.
    pub person: &'a str,
    pub session: &'a str,
    pub at: Instant,
    /// Fills what it is handed with random bytes.
    pub random: &'a mut dyn FnMut(&mut [u8]),
}

/// A comment with whom it is for, by name and id, and the versions of the notes that it answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub r#for: String,
    pub for_id: String,
    pub answers: Vec<String>,
    /// The files that go with it, or that are taken away or put back.
    pub files: Vec<FileFields>,
}

/// A change file: its path below the board's folder, and its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub bytes: Vec<u8>,
}

impl File {
    /// The version of what it says: the last eight characters of its name.
    #[must_use]
    pub fn version(&self) -> &str {
        let name = self.path.strip_suffix(".json").unwrap_or(&self.path);
        &name[name.len().saturating_sub(8)..]
    }
}

/// What a caller typed for a one-line field, as a change may carry it. Nothing is cut.
///
/// # Errors
/// Why the text is refused.
pub fn clean_line(raw: &str, most: usize) -> Result<String, Refused> {
    checked(line(raw), most)
}

/// The same for a text that keeps its line breaks.
///
/// # Errors
/// Why the text is refused.
pub fn clean_block(raw: &str, most: usize) -> Result<String, Refused> {
    checked(block(raw), most)
}

fn checked(text: String, most: usize) -> Result<String, Refused> {
    if text.is_empty() {
        Err(Refused::Empty)
    } else if text.chars().count() > most {
        Err(Refused::TooLong)
    } else if carries_credential(&text) {
        Err(Refused::SecretShaped)
    } else {
        Ok(text)
    }
}

pub(crate) fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Author<'_> {
    /// The file of a change under `directory`, after the changes `seen` there.
    fn write(&mut self, directory: &str, seen: Extent, change: Change) -> Result<File, Refused> {
        if seen.seq >= MAX_SEQ || seen.changes >= MAX_CHANGES {
            return Err(Refused::Full);
        }
        let change = Change {
            v: VERSION,
            seq: seen.seq + 1,
            at: self.at,
            by: self.member.to_owned(),
            session: self.session.to_owned(),
            by_id: self.person.to_owned(),
            ..change
        };
        let mut bytes = serde_json::to_vec(&change).map_err(|_| Refused::TooLarge)?;
        bytes.push(b'\n');
        if bytes.len() > MAX_CHANGE_BYTES {
            return Err(Refused::TooLarge);
        }
        let mut random = [0; 4];
        (self.random)(&mut random);
        let name = format!(
            "{:09}-{:013}-{}",
            change.seq,
            self.at.millis(),
            hexadecimal(&random)
        );
        Ok(File {
            path: format!("{directory}/{name}.json"),
            bytes,
        })
    }

    /// A new work item under the board's next number. `set` names its title and its list at least.
    ///
    /// # Errors
    /// When the board or the numbers are at a cap.
    pub fn add(&mut self, board: &Board, set: Fields) -> Result<File, Refused> {
        self.add_numbered(board, board.next_number(), set)
    }

    /// A new work item under a number of the caller's: one carried over keeps the number it had.
    ///
    /// # Errors
    /// When the board is at a cap, or the number cannot be had.
    pub fn add_numbered(&mut self, board: &Board, number: i64, set: Fields) -> Result<File, Refused> {
        self.add_from(board, number, set, None)
    }

    /// [`Author::add`] with files on it from the start.
    ///
    /// # Errors
    /// As [`Author::add`]'s.
    pub fn add_with(&mut self, board: &Board, set: Fields, files: Vec<FileFields>) -> Result<File, Refused> {
        let change = Change {
            files,
            ..Change::default()
        };
        self.add_as(board, board.next_number(), set, change)
    }

    /// [`Author::add_numbered`] of one that was made in another tool, where there is one.
    ///
    /// # Errors
    /// As [`Author::add_numbered`]'s.
    pub fn add_from(
        &mut self,
        board: &Board,
        number: i64,
        set: Fields,
        theirs: Option<Theirs>,
    ) -> Result<File, Refused> {
        let change = Change {
            theirs,
            ..Change::default()
        };
        self.add_as(board, number, set, change)
    }

    fn add_as(&mut self, board: &Board, number: i64, set: Fields, change: Change) -> Result<File, Refused> {
        if board.items().count() >= MAX_ITEMS || number > MAX_NUMBER && number == board.next_number() {
            return Err(Refused::Full);
        }
        if !(1..=MAX_NUMBER).contains(&number) || board.items().any(|item| item.number == number) {
            return Err(Refused::NumberTaken);
        }
        let mut random = [0; 8];
        (self.random)(&mut random);
        let item = hexadecimal(&random);
        let set = Some(Fields {
            number: Some(number),
            ..set
        });
        self.write(
            &format!("items/{item}"),
            Extent::default(),
            Change {
                item,
                set: set.map(Box::new),
                ..change
            },
        )
    }

    /// A comment of another tool on a work item that has so many changes: one of many that arrive together, for which
    /// [`Author::change_note`] would need the board folded again after each.
    ///
    /// # Errors
    /// When the work item is at a cap, or the comment is too large.
    pub fn comment_after(
        &mut self,
        item: &str,
        changes: usize,
        text: &str,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        let seq = i64::try_from(changes).map_err(|_| Refused::Full)?;
        self.comment_from(item, Extent { seq, changes }, text, theirs)
    }

    /// A comment of another tool on a work item of the board, as the one after so many `more` that are no part of it yet.
    ///
    /// # Errors
    /// As [`Author::comment_after`]'s.
    pub fn comment_on(
        &mut self,
        item: &Item,
        more: usize,
        text: &str,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        let seen = Extent {
            seq: item.extent.seq + i64::try_from(more).map_err(|_| Refused::Full)?,
            changes: item.extent.changes + more,
        };
        self.comment_from(&item.id, seen, text, theirs)
    }

    fn comment_from(
        &mut self,
        item: &str,
        seen: Extent,
        text: &str,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        let change = Change {
            item: item.to_owned(),
            comment: text.to_owned(),
            theirs: Some(theirs),
            ..Change::default()
        };
        self.write(&format!("items/{item}"), seen, change)
    }

    /// What was changed of a work item in another tool, as the change after so many `more` that are no part of it yet. A text is
    /// written over the version that the tool had last, so one that was written here meanwhile stands beside it, unless `set` says what
    /// it is written over.
    ///
    /// # Errors
    /// When the work item is at a cap, or the change is too large.
    pub fn change_there(
        &mut self,
        item: &Item,
        more: usize,
        mut set: Fields,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        // Where the tool never had a text, one that somebody wrote here was not known there either. That there is none is nobody's text.
        let over = |said: &str, (shown, text): (&str, &str), ours: Option<Instant>| {
            let shown = if ours.is_none() || text.is_empty() {
                shown
            } else {
                ""
            };
            let version = if said.is_empty() { shown } else { said };
            let named = (!version.is_empty()).then(|| version.to_owned());
            named.into_iter().collect::<Vec<_>>()
        };
        let over = Over {
            title: set.title.as_ref().map(|_| {
                let shown = (item.title_version.as_str(), item.title.as_str());
                over(&item.said.title.version, shown, item.ours.title)
            }),
            description: set.description.as_ref().map(|_| {
                let (said, ours) = (&item.said.description, item.ours.description);
                over(
                    &said.version,
                    (&item.description_version, &item.description),
                    ours,
                )
            }),
            next: Vec::new(),
        };
        set.over = set.over.or_else(|| (over != Over::default()).then_some(over));
        let seen = Extent {
            seq: item.extent.seq + i64::try_from(more).map_err(|_| Refused::Full)?,
            changes: item.extent.changes + more,
        };
        let change = Change {
            item: item.id.clone(),
            set: Some(Box::new(set)),
            theirs: Some(theirs),
            ..Change::default()
        };
        self.write(&format!("items/{}", item.id), seen, change)
    }

    /// Files that came to a work item from another tool, or were taken off there, and what `set` says beside.
    ///
    /// # Errors
    /// When the work item is at a cap, or the change is too large.
    pub fn files_there(
        &mut self,
        item: &Item,
        files: Vec<FileFields>,
        set: Fields,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        let change = Change {
            item: item.id.clone(),
            set: (set != Fields::default()).then(|| Box::new(set)),
            files,
            theirs: Some(theirs),
            ..Change::default()
        };
        self.write(&format!("items/{}", item.id), item.extent, change)
    }

    /// Where a work item comes from, said anew.
    ///
    /// # Errors
    /// When the work item is at a cap, or the change is too large.
    pub fn say_elsewhere(
        &mut self,
        item: &Item,
        elsewhere: Elsewhere,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        let change = Change {
            item: item.id.clone(),
            set: Some(Box::new(Fields {
                elsewhere: Some(elsewhere),
                ..Fields::default()
            })),
            theirs: Some(theirs),
            ..Change::default()
        };
        self.write(&format!("items/{}", item.id), item.extent, change)
    }

    /// The first change of a person who is on no board yet, under an id of the caller's.
    ///
    /// # Errors
    /// When the change is too large.
    pub fn add_person(&mut self, id: &str, person: Person) -> Result<File, Refused> {
        let change = Change {
            item: id.to_owned(),
            person: Some(Box::new(person)),
            ..Change::default()
        };
        self.write(&format!("people/{id}"), Extent::default(), change)
    }

    /// One change of a work item: the fields it sets, a comment, or both.
    ///
    /// # Errors
    /// When the work item is at a cap, or the change is too large.
    pub fn change(&mut self, item: &Item, set: Option<Fields>, comment: &str) -> Result<File, Refused> {
        let text = comment.to_owned();
        self.change_note(
            item,
            set,
            Note {
                text,
                ..Note::default()
            },
        )
    }

    /// [`Author::change`] with a comment that is for somebody, or an answer.
    ///
    /// # Errors
    /// When the work item is at a cap, or the change is too large.
    pub fn change_note(&mut self, item: &Item, set: Option<Fields>, note: Note) -> Result<File, Refused> {
        let set = set.map(|mut set| {
            if set.over.is_none() {
                set.over = Over::shown(item, &set);
            }
            set
        });
        let change = Change {
            item: item.id.clone(),
            set: set.map(Box::new),
            comment: note.text,
            r#for: note.r#for,
            for_id: note.for_id,
            answers: note.answers,
            files: note.files,
            ..Change::default()
        };
        self.write(&format!("items/{}", item.id), item.extent, change)
    }

    /// A work item put at a spot of the list with that key, which is another than its own when it moves there: one
    /// change with the list, the place or both, or none when there is nothing to write.
    ///
    /// # Errors
    /// When it cannot be put there, or the work item is at a cap.
    pub fn place(
        &mut self,
        board: &Board,
        item: &Item,
        list: &str,
        spot: Spot<'_>,
    ) -> Result<Option<File>, Refused> {
        let set = Fields {
            list: (list != item.list).then(|| list.to_owned()),
            place: board.placed(item, list, spot).map_err(Refused::Misplaced)?,
            ..Fields::default()
        };
        if set == Fields::default() {
            return Ok(None);
        }
        self.change(item, Some(set), "").map(Some)
    }

    fn change_lists(&mut self, board: &Board, change: Change) -> Result<File, Refused> {
        self.write("lists", board.lists_extent, change)
    }

    /// The board's lists, all of them and in order ([`crate::lists::Lists::named`] makes them).
    ///
    /// # Errors
    /// When the lists are at a cap.
    pub fn set_lists(&mut self, board: &Board, lists: &[List]) -> Result<File, Refused> {
        let change = Change {
            lists: Some(lists.iter().map(ListName::from).collect()),
            ..Change::default()
        };
        self.change_lists(board, change)
    }

    /// One list's new name ([`crate::lists::Lists::renamed`] makes it).
    ///
    /// # Errors
    /// When the lists are at a cap.
    pub fn rename_list(&mut self, board: &Board, list: &List) -> Result<File, Refused> {
        let change = Change {
            rename: Some(list.into()),
            ..Change::default()
        };
        self.change_lists(board, change)
    }

    /// Whether one list is left out of the default listing.
    ///
    /// # Errors
    /// When the lists are at a cap.
    pub fn hide_list(&mut self, board: &Board, key: &str, hidden: bool) -> Result<File, Refused> {
        let change = Change {
            hide: Some(Hide {
                key: key.to_owned(),
                hidden,
            }),
            ..Change::default()
        };
        self.change_lists(board, change)
    }

    /// A project's or a requirement's first change, in a new directory below `place`.
    fn first(&mut self, place: &str, change: Change) -> Result<File, Refused> {
        let mut random = [0; 8];
        (self.random)(&mut random);
        let item = hexadecimal(&random);
        self.write(
            &format!("{place}/{item}"),
            Extent::default(),
            Change { item, ..change },
        )
    }

    fn next(&mut self, place: &str, record: &Record, change: Change) -> Result<File, Refused> {
        let item = record.id.clone();
        self.write(
            &format!("{place}/{item}"),
            record.extent,
            Change { item, ..change },
        )
    }

    /// A new project. `set` names it.
    ///
    /// # Errors
    /// When the board has as many as it takes, or the change is too large.
    pub fn add_project(&mut self, board: &Board, set: ProjectFields) -> Result<File, Refused> {
        if board.projects().len() >= MAX_PROJECTS {
            return Err(Refused::Full);
        }
        let change = Change {
            project: Some(Box::new(set)),
            ..Change::default()
        };
        self.first("projects", change)
    }

    /// One change of a project: the fields it sets, or a comment, which has a change of its own because it might not
    /// fit beside both texts.
    ///
    /// # Errors
    /// When it has both, when the project is at a cap, or when the change is too large.
    pub fn change_project(
        &mut self,
        project: &Project,
        set: Option<ProjectFields>,
        comment: &str,
    ) -> Result<File, Refused> {
        if set.is_some() && !comment.is_empty() {
            return Err(Refused::OneAtATime);
        }
        let set = set.map(|set| ProjectFields {
            over: set.over.clone().or_else(|| set.over(project)),
            ..set
        });
        let change = Change {
            project: set.map(Box::new),
            comment: comment.to_owned(),
            ..Change::default()
        };
        self.next("projects", &project.record, change)
    }

    /// A new requirement of a project, under the label and at the place `set` gives it, or the project's next and its
    /// last.
    ///
    /// # Errors
    /// When the board has as many as it takes, when there is no room for it, or when the change is too large.
    pub fn add_requirement(&mut self, board: &Board, set: RequirementFields) -> Result<File, Refused> {
        if board.requirements().len() >= MAX_REQUIREMENTS {
            return Err(Refused::Full);
        }
        let mut set = set;
        if let Some(project) = &set.project {
            set.label = set.label.or_else(|| Some(board.next_label(project)));
            if set.place.is_none() {
                set.place = board
                    .place_of(None, project, Spot::Bottom)
                    .map_err(Refused::Misplaced)?;
            }
        }
        let change = Change {
            requirement: Some(Box::new(set)),
            ..Change::default()
        };
        self.first("requirements", change)
    }

    /// One change of a requirement: the fields it sets, a comment, or both.
    ///
    /// # Errors
    /// When the requirement is at a cap, or the change is too large.
    pub fn change_requirement(
        &mut self,
        requirement: &Requirement,
        set: Option<RequirementFields>,
        comment: &str,
    ) -> Result<File, Refused> {
        let set = set.map(|set| RequirementFields {
            over: set.over.clone().or_else(|| set.over(requirement)),
            ..set
        });
        let change = Change {
            requirement: set.map(Box::new),
            comment: comment.to_owned(),
            ..Change::default()
        };
        self.next("requirements", &requirement.record, change)
    }

    /// What the writer says of a requirement, with what stands behind it. A day that has not come is no mark of today:
    /// the caller refuses it.
    ///
    /// # Errors
    /// When the requirement is at a cap, or the change is too large.
    pub fn mark(
        &mut self,
        board: &Board,
        requirement: &Requirement,
        mark: MarkFields,
        comment: &str,
    ) -> Result<File, Refused> {
        let confirmed = mark.is != SAME && board.is_so(mark.since.as_ref(), self.at);
        let last = requirement.mark().filter(|_| mark.is == SAME);
        let since = last.map_or(mark.since.as_ref(), |last| last.since.as_ref());
        let behind = board.behind();
        let doubt = last.and_then(|_| board.reading(requirement, &behind).doubt);
        let asked = doubt.iter().flat_map(|doubt| &doubt.after).take(MAX_ASKED);
        let considered = Considered {
            dropped: board.dropped(since).map(|one| one.record.id.clone()).collect(),
            asked: asked.map(Cause::asked).collect(),
            ..board.considers(requirement, &behind)
        };
        let mark = MarkFields {
            of: last.map(|last| last.version.clone()).unwrap_or_default(),
            considered: Some(considered),
            confirmed,
            ..mark
        };
        let change = Change {
            mark: Some(Box::new(mark)),
            comment: comment.to_owned(),
            ..Change::default()
        };
        self.next("requirements", &requirement.record, change)
    }

    /// One change of a decision on what `in` names, as `items/<id>`. The caller has seen to it that the board has that and
    /// that the decision says something.
    ///
    /// # Errors
    /// When what it stands on can take no more changes, or the change is too large.
    pub fn decide(&mut self, board: &Board, r#in: &str, decision: DecisionFields) -> Result<File, Refused> {
        let extent = match place(r#in) {
            Some(("items", id)) => board.item(id).map(|item| item.extent),
            Some(("requirements", id)) => board.requirement(id).map(|one| one.record.extent),
            Some((_, id)) => board.project(id).map(|project| project.record.extent),
            None => None,
        };
        let (Some(extent), Some((_, id))) = (extent, place(r#in)) else {
            return Err(Refused::Empty);
        };
        let change = Change {
            item: id.to_owned(),
            decision: Some(Box::new(decision)),
            ..Change::default()
        };
        self.write(r#in, extent, change)
    }

    /// The change that says that the answer with that version counts for nothing. It is no answer, so it considers nothing
    /// but the answers its writer had: whoever answers after it knows of it.
    ///
    /// # Errors
    /// When the requirement can take no more changes.
    pub fn take_back(&mut self, requirement: &Requirement, version: &str) -> Result<File, Refused> {
        let considered = Considered {
            answers: requirement.last_answers(),
            ..Considered::default()
        };
        let mark = MarkFields {
            is: TAKEN_BACK.to_owned(),
            of: version.to_owned(),
            considered: Some(considered),
            ..MarkFields::default()
        };
        let change = Change {
            mark: Some(Box::new(mark)),
            ..Change::default()
        };
        self.next("requirements", &requirement.record, change)
    }

    /// A new release of a project. The caller checked that its name is free on its line.
    ///
    /// # Errors
    /// When the board has as many as it takes, or the change is too large.
    pub fn add_release(&mut self, board: &Board, set: ReleaseFields) -> Result<File, Refused> {
        self.release_is_new(board, set, None)
    }

    /// The same of a release of another tool, by whoever made it there.
    ///
    /// # Errors
    /// As for [`Self::add_release`].
    pub fn bring_release(
        &mut self,
        board: &Board,
        set: ReleaseFields,
        theirs: Theirs,
    ) -> Result<File, Refused> {
        self.release_is_new(board, set, Some(theirs))
    }

    fn release_is_new(
        &mut self,
        board: &Board,
        set: ReleaseFields,
        theirs: Option<Theirs>,
    ) -> Result<File, Refused> {
        if board.releases().len() >= MAX_RELEASES {
            return Err(Refused::Full);
        }
        let change = Change {
            release: Some(Box::new(set)),
            theirs,
            ..Change::default()
        };
        self.first("releases", change)
    }

    /// What `set` says of a release: the first items with the rest of it, and more than one change says in changes of
    /// their own.
    ///
    /// # Errors
    /// Beside the files made before it: when the release is at a cap, or a change is too large.
    pub fn change_release(
        &mut self,
        release: &Release,
        set: ReleaseFields,
    ) -> (Vec<File>, Result<(), Refused>) {
        self.release_is_now(release, set, None)
    }

    /// The same by somebody in another tool. That it is not out after all is an empty day in `published`: nobody says that here.
    ///
    /// # Errors
    /// As for [`Self::change_release`].
    pub fn say_of_release(
        &mut self,
        release: &Release,
        set: ReleaseFields,
        theirs: Theirs,
    ) -> (Vec<File>, Result<(), Refused>) {
        self.release_is_now(release, set, Some(theirs))
    }

    fn release_is_now(
        &mut self,
        release: &Release,
        mut set: ReleaseFields,
        theirs: Option<Theirs>,
    ) -> (Vec<File>, Result<(), Refused>) {
        if let Some(over) = release
            .notes
            .over(set.notes.as_ref())
            .filter(|_| set.over.is_none())
        {
            set.over = Some(ReleaseOver { notes: Some(over) });
        }
        let mut carried = std::mem::take(&mut set.carried).into_iter();
        let mut without = std::mem::take(&mut set.without).into_iter();
        let mut at = release.record.clone();
        let mut files = Vec::new();
        loop {
            // The rest goes with the last of them: one that stops half way has not said that the release is out.
            let last = carried.len().max(without.len()) <= MAX_SAID;
            let rest = if last {
                std::mem::take(&mut set)
            } else {
                ReleaseFields::default()
            };
            let one = ReleaseFields {
                carried: carried.by_ref().take(MAX_SAID).collect(),
                without: without.by_ref().take(MAX_SAID).collect(),
                ..rest
            };
            let change = Change {
                release: Some(Box::new(one)),
                theirs: theirs.clone(),
                ..Change::default()
            };
            match self.next("releases", &at, change) {
                Ok(file) => files.push(file),
                Err(refused) => return (files, Err(refused)),
            }
            if last {
                return (files, Ok(()));
            }
            at.extent.seq += 1;
            at.extent.changes += 1;
        }
    }

    /// Another label for each requirement that carries one an older one of its project carries too: the changes made,
    /// and why it stopped when it did not reach the last.
    ///
    /// # Errors
    /// Beside the files made before it: when one of the requirements is at a cap.
    pub fn repair_labels(&mut self, board: &Board) -> (Vec<File>, Result<(), Refused>) {
        let (mut files, mut given) = (Vec::new(), BTreeMap::new());
        for requirement in board.label_clashes() {
            let labels = given
                .entry(&requirement.project)
                .or_insert_with(|| board.labels(&requirement.project));
            let set = RequirementFields {
                label: Some(labels.next()),
                ..RequirementFields::default()
            };
            match self.change_requirement(requirement, Some(set), "") {
                Ok(file) => files.push(file),
                Err(refused) => return (files, Err(refused)),
            }
        }
        (files, Ok(()))
    }

    /// The roadmap items' order, by id.
    ///
    /// # Errors
    /// When the roadmap is at a cap.
    pub fn set_order(&mut self, board: &Board, order: Vec<String>) -> Result<File, Refused> {
        let change = Change {
            order: (!order.is_empty()).then_some(order),
            ..Change::default()
        };
        self.write("roadmap", board.order_extent, change)
    }

    /// Another number for each work item that carries one an older work item carries too: the changes made, and
    /// why it stopped when it did not reach the last.
    ///
    /// # Errors
    /// Beside the files made before it: when the numbers, or one of the work items, are at a cap.
    pub fn repair(&mut self, board: &Board) -> (Vec<File>, Result<(), Refused>) {
        let mut files = Vec::new();
        for (number, item) in (board.next_number()..).zip(board.clashes()) {
            if number > MAX_NUMBER {
                return (files, Err(Refused::Full));
            }
            let set = Fields {
                number: Some(number),
                ..Fields::default()
            };
            match self.change(item, Some(set), "") {
                Ok(file) => files.push(file),
                Err(refused) => return (files, Err(refused)),
            }
        }
        (files, Ok(()))
    }
}
