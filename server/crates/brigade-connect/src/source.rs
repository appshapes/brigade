//! The work of another tool, in words of no tool.

use brigade_board::time::Instant;

/// The tool: what a change calls it, and what a person does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    pub key: &'static str,
    pub name: &'static str,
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
    /// The oldest first.
    pub notes: Vec<SourceNote>,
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
    pub is_archived: bool,
    /// The ids of its members, in their order there. The account that reads the board is none of them.
    pub people: Vec<String>,
    pub labels: Vec<Label>,
    /// How many more it has, of which the tool did not say what they are.
    pub unknown_labels: usize,
    pub checklists: Vec<Checklist>,
    pub due: Option<Instant>,
    pub is_complete: bool,
    pub files: usize,
    /// How many comments the tool says it has, where that is said.
    pub comments: usize,
    pub made_at: Instant,
    /// Who made it, where the tool's history says so.
    pub made_by: Option<SourcePerson>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
    pub text: String,
}
