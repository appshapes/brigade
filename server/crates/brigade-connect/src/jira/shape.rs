//! What a tool hands over, as it is settled on work item 831. This file goes once those types are in [`crate::source`]: each member of
//! [`super::Space`] and [`super::Beside`] then stands on the board and on its card, under the name that it has here.

/// What the releases are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleasesAre {
    Epics,
    Versions,
}

/// A status that ends work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub id: String,
    pub name: String,
    pub is_dropped: bool,
}

/// What a list means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Means {
    New,
    InProgress,
    Done,
}

/// A comment or a file that stays there. It has no text, no name and no writer: none of them can come here by this way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaysThere {
    pub id: String,
    pub card: String,
    pub is: Hung,
    pub why: NotHere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hung {
    Note,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotHere {
    /// No person with an active account wrote or attached it.
    NoActivePerson,
    /// The tool shows it to some people alone.
    ForSome,
}

/// What else stays there, counted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Behind {
    /// Cards that the tool shows to some people alone, and that we can open.
    ForSome(usize),
    /// Cards that we cannot open: there are this many at most.
    Hidden(usize),
    /// Finished before the board came.
    Finished(usize),
    /// Epics that are no release here.
    Epics(usize),
    /// What stands above the epics and is not finished, with the tool's own words for its types.
    AboveEpics { count: usize, types: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRelease {
    pub id: String,
    /// Whole, however long.
    pub name: String,
    /// An epic's; empty for a version.
    pub key: String,
    pub text: String,
    pub link: Option<String>,
    /// As 2027-01-31.
    pub day: Option<String>,
    pub is_out: bool,
}

/// What is a tag here and no label there. `key` is empty for a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceTag {
    pub name: String,
    pub key: String,
}

/// One row under the text of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// As 2027-01-31: a day, without a time.
    Due(String),
    Priority(String),
    PartOf(Other),
    /// Each with the tool's word for that link, such as "blocks".
    Linked(Vec<(String, Other)>),
    /// By their id, who is among `people` or `former`.
    ReportedBy(String),
}

/// Another card. Its title is missing where that one has to stay there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    pub id: String,
    pub key: String,
    pub link: String,
    pub title: Option<String>,
}
