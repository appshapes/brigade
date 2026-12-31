//! The work of another tool, in words of no tool.

use std::collections::BTreeSet;

use brigade_board::time::Instant;

/// The tool: what a change calls it, what a person does, and what it takes of what is written here.
#[derive(Clone, Copy, Debug)]
pub struct Tool {
    pub key: &'static str,
    pub name: &'static str,
    pub takes: Takes,
}

impl PartialEq for Tool {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Tool {}

/// What a tool takes of what is written here. Each length is in characters.
#[derive(Clone, Copy, Debug)]
pub struct Takes {
    /// The longest title.
    pub title: usize,
    /// The longest text of a card.
    pub text: usize,
    /// The longest comment; none where no comment goes there, and then none is due.
    pub comment: Option<usize>,
    /// Whether a text there can be written over by ours. Where the tool's own form of a text has more in it than comes here, that would be
    /// taken away.
    pub is_text_ours_to_write: bool,
    /// The address by which a text there shows a file that hangs on the same card: of the card, the file and the file's name.
    pub shows: fn(&str, &str, &str) -> Option<String>,
    /// A text of a card with the name alone of each file that it shows so.
    pub with_names: fn(&str, &str) -> String,
}

/// What was read, of one board or of several.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub tool: Tool,
    pub boards: Vec<SourceBoard>,
}

/// Who may comment on a board there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Commenters {
    /// Its members, or some of them.
    #[default]
    Members,
    /// Everybody of its workspace too.
    Workspace,
    /// Anybody who has an account there.
    Anybody,
}

/// What a board there uses that has no place here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uses {
    StartDates,
    Votes,
    Covers,
    Stickers,
    Places,
    CustomFields,
    PowerUps,
    /// A date or a person that one line of a checklist has.
    TickDates,
    TickPeople,
    /// A text about the board as a whole.
    About,
}

/// One board there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceBoard {
    pub id: String,
    pub name: String,
    pub link: String,
    /// The id of its workspace, and its name where the tool says it. Both are empty for a board that is in none.
    pub workspace: String,
    pub workspace_name: String,
    pub is_closed: bool,
    /// Whether anybody can read it there.
    pub is_public: bool,
    pub commenters: Commenters,
    /// In their order there.
    pub lists: Vec<SourceList>,
    /// The names of the lists that stand there for this server alone, to show whose the board is. None of them is among `lists`.
    pub ours: Vec<String>,
    /// Its members, but for the account that reads it.
    pub people: Vec<SourcePerson>,
    /// Those of them whose account there is closed: a card can still have one.
    pub former: Vec<SourcePerson>,
    /// In their order there, list by list.
    pub cards: Vec<SourceCard>,
    /// The other open cards, when only some were read: each is as it was, and no more is told of it than where it stands.
    pub others: Vec<Row>,
    /// Labels that its cards have, when only some were read: two that would come to one tag are told apart by all there are.
    pub labels: Vec<Label>,
    /// Those that are on the board no more, where the tool says so. One that is merely missing is none of them.
    pub gone: Vec<Gone>,
    /// The oldest first.
    pub notes: Vec<SourceNote>,
    /// Who did what to its cards, as far as the tool's history was read: the oldest first.
    pub deeds: Vec<Deed>,
    pub uses: Vec<Uses>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceList {
    pub id: String,
    pub name: String,
    pub is_archived: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourcePerson {
    pub id: String,
    pub name: String,
    /// What tells two of one name apart there.
    pub username: String,
}

/// What a card is: work, or something that only looks like it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Is {
    #[default]
    Work,
    /// A line between cards.
    Line,
    /// A card of another place, shown here as well.
    Mirror,
    /// Only a link, to a board or a page.
    Link,
    /// What new cards are made from.
    Template,
}

/// How a card stands there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stands {
    /// On the board's lists.
    #[default]
    Open,
    /// Off them, and the work was done.
    Done,
    /// Off them, and the work is not going to be done.
    Dropped,
    /// Off them, and the tool does not say how it ended.
    Away,
}

impl Stands {
    #[must_use]
    pub fn is_open(self) -> bool {
        self == Self::Open
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceCard {
    pub id: String,
    pub number: i64,
    pub link: String,
    pub is: Is,
    pub title: String,
    pub text: String,
    /// The id of its list.
    pub list: String,
    /// What the tool orders the cards of a list by: one behind another has the greater. Nothing else can be told from it.
    pub order: u64,
    /// How it stands by itself. In a list that is archived it is off the board all the same: [`Self::stands_in`].
    pub stands: Stands,
    /// Whether no more was asked of it than where it is and how it stands. The rest says nothing then.
    pub is_in_part: bool,
    /// When something about it was changed last, as the tool writes it, where it was asked for.
    pub active: String,
    /// The ids of its members, in their order there. The account that reads the board is none of them.
    pub people: Vec<String>,
    pub labels: Vec<Label>,
    /// How many more it has, of which the tool did not say what they are.
    pub unknown_labels: usize,
    pub checklists: Vec<Checklist>,
    pub due: Option<Instant>,
    /// Whether the tool says of it that its work is done. It can say so of one that stands open.
    pub says_done: bool,
    /// Its files and its links, in their order there. Of a card that was not asked for them it is only known how many there are.
    pub attached: Vec<Attached>,
    pub files: usize,
    /// How many comments the tool says it has, where that is said.
    pub comments: usize,
    pub made_at: Instant,
    /// Who made it, where the tool's history says so.
    pub made_by: Option<SourcePerson>,
    /// Whether the tool's history says that the account that reads the board made it.
    pub is_own: bool,
}

impl SourceCard {
    /// How it stands among the lists that are open: in one that was archived it is away, though the tool may call it open.
    #[must_use]
    pub fn stands_in(&self, open: &BTreeSet<&str>) -> Stands {
        match self.stands {
            Stands::Open if open.contains(self.list.as_str()) => Stands::Open,
            Stands::Open if self.says_done => Stands::Done,
            Stands::Open => Stands::Away,
            ended => ended,
        }
    }
}

/// A file on a card, or a link that hangs there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attached {
    pub id: String,
    pub name: String,
    pub is: Kept,
    /// The id of whoever attached it, and when.
    pub by: String,
    pub at: Instant,
    /// Whether the account that reads the board did: then it is a file of ours, and nobody's there.
    pub is_own: bool,
}

/// Where what is attached is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// By the tool itself: a file of so many bytes.
    There {
        /// None where the tool does not say it.
        size: Option<u64>,
        /// Whether the tool marks it as harmful.
        is_harmful: bool,
    },
    /// Somewhere else: only its address, as it was typed.
    Elsewhere(String),
}

impl Default for Kept {
    fn default() -> Self {
        Self::Elsewhere(String::new())
    }
}

/// A smaller version of a picture, which the tool made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Smaller {
    pub id: String,
    pub size: u64,
}

/// Where an open card stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    /// The id of its list.
    pub list: String,
    /// As a card's.
    pub order: u64,
    /// When something about it was changed last, as the tool writes it.
    pub active: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Label {
    /// Empty for a label that is a colour alone.
    pub name: String,
    pub colour: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checklist {
    pub name: String,
    pub items: Vec<Tick>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub text: String,
    pub is_done: bool,
}

/// A comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceNote {
    pub id: String,
    /// The id of its card.
    pub card: String,
    pub by: SourcePerson,
    /// Whether the account that reads the board wrote it.
    pub is_own: bool,
    pub at: Instant,
    /// When its text was changed last, if it was.
    pub changed_at: Option<Instant>,
    pub text: String,
}

/// A card that was deleted, or moved to another board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gone {
    pub card: String,
    /// The id and the name of the board that it is on now; `None` for a deleted one.
    pub to: Option<(String, String)>,
}

/// What somebody does to a card there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Does {
    /// To another list, or to another place in its list.
    Moves,
    Titles,
    Describes,
    /// Puts somebody on it, or takes somebody off.
    Gives,
    Ticks,
    /// Sets its date, or that it is complete.
    Dates,
    /// Attaches a file or a link, or takes one off.
    Attaches,
    Archives,
    Opens,
    /// Deletes it, or moves it to another board.
    Removes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deed {
    pub card: String,
    pub does: Does,
    /// The list that it was moved to, by its id; empty for all else, and where the tool does not say it.
    pub list: String,
    pub by: SourcePerson,
    /// Whether the account that reads the board did it, for the work item here.
    pub is_own: bool,
    pub at: Instant,
    /// The title or the text that stood there before, where that is what it changed.
    pub was: Option<String>,
    /// The id of what was attached to the card until this took it off.
    pub off: Option<String>,
}
