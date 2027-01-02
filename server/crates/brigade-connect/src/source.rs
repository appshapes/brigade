//! The work of another tool, in words of no tool.

use std::collections::BTreeSet;

use brigade_board::time::Instant;

use crate::back::Field;

/// The tool: what a change calls it, what a person does, and what it takes of what is written here.
#[derive(Clone, Copy, Debug)]
pub struct Tool {
    pub key: &'static str,
    pub name: &'static str,
    pub takes: Takes,
    pub writers: Writers,
    pub was: Was,
    /// How a card stands that ended there ([`brigade_board::elsewhere::Elsewhere::stands`]).
    pub ended: &'static str,
    pub gone_files: GoneFiles,
}

impl PartialEq for Tool {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Tool {}

/// Who says whose comments and files come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writers {
    /// Those of whoever is among the board's `people` come. [`SourceBoard::stays`] is empty then.
    OnTheBoard,
    /// The tool says it of each: what it hands over comes, and what stays is in [`SourceBoard::stays`].
    AsTold,
}

/// What becomes here of a file that came from there and is there no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoneFiles {
    /// Somebody can put it back, as one that was removed here.
    CanComeBack,
    /// Nothing puts it back, and its bytes go at once: where the tool hides a file from us, that looks as if it were deleted. It comes anew
    /// once it is there again (ADR 0155).
    ForGood,
}

/// What [`Deed::was`] has of a card's text. A title is always the title itself, and where nothing is known there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Was {
    TheText,
    /// The whole of it, in another form than the one that a text comes in.
    AnotherForm,
    PartOfIt,
}

/// To how many people a card can be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    Several,
    /// Whoever it is given to takes the place of the one before.
    One,
}

/// What a tool takes of what is written here. Each length is in characters.
#[derive(Clone, Copy, Debug)]
pub struct Takes {
    /// The fields that go there. None of the others is ever due.
    pub fields: &'static [Field],
    /// Those of them that a new card is made with. The others that its work item has go to it once it is there, like any other change.
    pub made_with: &'static [Field],
    /// The longest title.
    pub title: usize,
    /// The longest text of a card.
    pub text: usize,
    /// The longest comment; none where no comment goes there, and then none is due.
    pub comment: Option<usize>,
    pub people: Given,
    /// The address by which a text there shows a file that hangs on the same card: of the card, the file and the file's name.
    pub shows: fn(&str, &str, &str) -> Option<String>,
    /// A text of a card with the name alone of each file that it shows so.
    pub with_names: fn(&str, &str) -> String,
    /// A text of ours as the tool gives it back, where it has another form of it: by that a comment of ours is known there.
    pub comes_back: fn(&str) -> String,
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
    Sprints,
    Estimates,
    LoggedTime,
    Components,
    /// The versions in which a fault was found.
    FoundIn,
    WebLinks,
}

/// One board there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceBoard {
    pub id: String,
    pub name: String,
    /// What stands in front of the number in the key of each of its cards; empty where the tool has no such keys.
    pub key: String,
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
    /// Those who do not come along though a card can have one: whose account there is closed, programs, and who has no name there.
    pub former: Vec<SourcePerson>,
    /// In their order there, list by list.
    pub cards: Vec<SourceCard>,
    /// The other open cards, when only some were read: each is as it was, and no more is told of it than where it stands.
    pub others: Vec<Row>,
    /// Labels that its cards have, when only some were read: two that would come to one tag are told apart by all there are.
    pub labels: Vec<Label>,
    /// The same of the cards' `tags`, by which two of one name are told apart.
    pub tags: Vec<SourceTag>,
    /// Those that are on the board no more, where the tool says so. One that is merely missing is none of them.
    pub gone: Vec<Gone>,
    /// The oldest first.
    pub notes: Vec<SourceNote>,
    /// Who did what to its cards, as far as the tool's history was read: the oldest first.
    pub deeds: Vec<Deed>,
    pub uses: Vec<Uses>,
    /// How many fields of the tool's own its cards use, past those that `uses` names.
    pub more_fields: usize,
    /// The comments and the files that stay there, of the cards that were read whole.
    pub stays: Vec<StaysThere>,
    /// What else stays there, counted, where the board was read whole.
    pub behind: Vec<Behind>,
    /// None where they were not read. Else each one that was, also one that is out.
    pub releases: Option<Vec<SourceRelease>>,
    /// What they are there; none where the tool has no releases.
    pub releases_are: Option<ReleasesAre>,
    /// Whether it has versions though its epics are the releases.
    pub could_be_versions: bool,
    /// What a card that is made there for work from here is, where the tool has several kinds of them: the kind's id and its name.
    pub makes: Option<(String, String)>,
    /// Those that will not come out any more, by their ids. One that is merely missing is none of them, and one that is handed over again
    /// is there again.
    pub releases_gone: Vec<String>,
    /// What ends work there, each by itself, though all of them can be one list in `lists`.
    pub ends: Vec<End>,
    /// What its owner named for work that ends here, by its name there: as done, and as dropped. Each is none where nothing is named.
    pub done_as: Option<String>,
    pub dropped_as: Option<String>,
    /// Those of the two that its owner has to name again: what was named is not there any more or ends no work now, or nobody knows it, as
    /// once a server that does not write it down ran in between. To name nothing for dropped work is a choice, and is not in here.
    pub to_name: Vec<To>,
    /// The highest number that a card there has, also of those that are not handed over; 0 where the cards say it.
    pub highest: i64,
    /// The keys of its epics, whatever becomes of them.
    pub epics: BTreeSet<String>,
    /// Those of its cards that do not come, of which more is asked all the same because of a copy of them here ([`crate::copies`]).
    pub aside: Vec<Aside>,
}

impl SourceBoard {
    /// The ids of its cards and of those beside them.
    pub(crate) fn ids(&self) -> impl Iterator<Item = &str> {
        let aside = self.aside.iter().map(|card| card.id.as_str());
        self.cards.iter().map(|card| card.id.as_str()).chain(aside)
    }
}

/// A card of which nothing comes but what ties a copy of it that is here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aside {
    pub id: String,
    pub number: i64,
    pub key: String,
    pub link: String,
    pub title: String,
    /// The id of its list, and what its own status is called.
    pub list: String,
    pub stands_as: String,
    pub stands: Stands,
}

/// A comment or a file that stays there. It has no text, no name and no writer, so that none of them can come this way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaysThere {
    pub id: String,
    /// The id of its card.
    pub card: String,
    pub is: Piece,
    pub why: NotHere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    Note,
    File,
}

/// Why the tool says of a comment or a file that it stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotHere {
    /// It is of nobody who is a person with an active account. What is here of it already is left alone.
    NoActivePerson,
    /// The tool shows it to some people alone. What is here of it goes, as if it had been deleted there.
    ForSome,
}

/// What of a board stays there, and how many.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Behind {
    /// Cards that the tool shows to some people alone, and to the account that reads the board.
    ForSome(usize),
    /// Cards that the account cannot open: so many at most.
    Hidden(usize),
    /// Those that had ended before the board came. They are not among its `cards`.
    Finished(usize),
    /// Epics that are no release here.
    Epics(usize),
    /// What stands above the epics and has not ended, with the tool's own words for what it is.
    AboveEpics { count: usize, types: Vec<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleasesAre {
    Epics,
    Versions,
}

/// What work goes out in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceRelease {
    pub id: String,
    /// Whole, as it stands there.
    pub name: String,
    /// The tool's key for it, where it has one.
    pub key: String,
    pub text: String,
    pub link: Option<String>,
    /// As 2027-01-31.
    pub day: Option<String>,
    pub is_out: bool,
    /// The ids of all cards that are in it there, also of those that are not handed over.
    pub cards: Vec<String>,
}

/// What ends the work of a card that comes to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct End {
    pub id: String,
    /// The ids of the others of that name: each kind of card can have one of its own.
    pub also: Vec<String>,
    pub name: String,
    /// Whether the work is not going to be done then.
    pub is_dropped: bool,
    /// The kinds of card that cannot come to it, by their names there; none where no card can, because only a release ends so.
    pub lacks: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceList {
    pub id: String,
    pub name: String,
    pub is_archived: bool,
    /// None where the tool does not say it: its name is looked at then.
    pub means: Option<Means>,
}

/// What a list is for, by the tool's own word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Means {
    New,
    InProgress,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourcePerson {
    pub id: String,
    pub name: String,
    /// What tells two of one name apart there.
    pub username: String,
    /// Their own page there, or empty.
    pub link: String,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceCard {
    pub id: String,
    pub number: i64,
    /// The whole key that the number is a part of, where the tool has one.
    pub key: String,
    pub link: String,
    pub is: Is,
    pub title: String,
    pub text: String,
    /// The id of its list.
    pub list: String,
    /// What the tool orders the cards of a list by: one behind another has the greater. Nothing else can be told from it.
    pub order: u64,
    /// The same as a text, behind `order`, where the tool has a text for it.
    pub rank: String,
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
    /// Whether nothing is known of its files now, not even how many there are.
    pub says_no_files: bool,
    /// How many comments the tool says it has, where that is said.
    pub comments: usize,
    pub made_at: Instant,
    /// Who made it, where the tool's history says so.
    pub made_by: Option<SourcePerson>,
    /// Whether the tool's history says that the account that reads the board made it.
    pub is_own: bool,
    /// What is a tag here and no label there. They go before its labels.
    pub tags: Vec<SourceTag>,
    /// What stands beside its text, in this order.
    pub lines: Vec<Line>,
    /// The ids of the releases that it is in.
    pub releases: Vec<String>,
    /// Whether its text has something there that did not come.
    pub has_lost: bool,
    /// Whether a picture stands in one of its texts, which comes as its name.
    pub has_pictures: bool,
    /// Since when it stands as it does, where the tool says it.
    pub stands_since: Option<Instant>,
    /// Why one that is finished there is on the lists all the same, or is not any more: one of the words that [`Theirs::why`] can be, and
    /// empty where nothing but the card itself is the reason.
    ///
    /// [`Theirs::why`]: brigade_board::elsewhere::Theirs::why
    pub because: &'static str,
    /// The tool's word for how it stands, where its list has another name, and the one with which it ended.
    pub stands_as: String,
    pub ended_as: String,
    pub ways: Ways,
    /// What the tool calls a card of its kind, and the ends, of those that the owner named, for which that kind has nothing of that name.
    pub kind: String,
    pub kind_lacks: Vec<To>,
}

/// A word of a card that is a tag here.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceTag {
    /// Whole, as it stands there.
    pub name: String,
    /// The key of what it names, by which two of one name are told apart; empty where it is a word alone.
    pub key: String,
}

/// One thing that stands beside a card's text. Its heading is ours to say: here it has only its kind, and the values are the tool's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A day, as 2027-01-31. It has no time.
    Due(String),
    Priority(String),
    PartOf(Other),
    /// Each with the tool's word for what it is to this one, such as "blocks".
    Linked(Vec<(String, Other)>),
    /// Somebody of the board's `people` or `former`, by their id.
    ReportedBy(String),
}

/// Another card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Other {
    pub id: String,
    pub key: String,
    pub link: String,
    /// None where that card is one that stays there.
    pub title: Option<String>,
}

/// Where a card can go from where it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Ways {
    #[default]
    Anywhere,
    /// By these alone. There can be none.
    These(Vec<Way>),
    /// They were not read, so that nothing is known of any.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    /// What the tool calls it.
    pub id: String,
    pub to: To,
    /// What it asks for first.
    pub wants: Vec<Wants>,
}

/// Where a way leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    /// A list, by its id.
    List(String),
    /// What the board's owner named for work that is done, and for work that is dropped.
    Done,
    Dropped,
}

/// Something that has to be filled in there before a card can go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wants {
    /// Its name there.
    pub field: String,
    pub when: When,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Before,
    /// While the card goes, and at no other time.
    OnlyDuring,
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
    /// None where the tool does not say it before it gives it.
    pub size: Option<u64>,
}

/// Where an open card stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    /// The id of its list.
    pub list: String,
    /// As a card's.
    pub order: u64,
    pub rank: String,
    /// When something about it was changed last, as the tool writes it.
    pub active: String,
    /// As a card's.
    pub stands_since: Option<Instant>,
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

/// A card that is on the board no more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gone {
    pub card: String,
    /// The id and the name of the board that it is on now; `None` for a deleted one, unless `how` says something else.
    pub to: Option<(String, String)>,
    pub how: How,
}

/// How a card left its board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    /// As [`Gone::to`] says.
    #[default]
    AsSaid,
    /// It was moved to a board that is not named.
    Moved,
    /// The tool shows it to some people alone now.
    ForSome,
    /// It cannot be read any more, and the tool does not say why.
    Unreadable,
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
    /// The title or the text that stood there before, where that is what it changed. Of a text, [`Tool::was`] says what this is of it.
    pub was: Option<String>,
    /// The id of what was attached to the card until this took it off.
    pub off: Option<String>,
}
