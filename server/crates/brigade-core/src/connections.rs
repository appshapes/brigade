//! Which boards of another tool a team follows: what its owner connected, and how far that is.
//!
//! The server alone writes a team's board for a connection, and only while this says that the board there is followed. What
//! is on the board of it, the work items and the people, says itself where it is from; this says what the server goes on
//! with.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::elsewhere::MAX_TOOLS_OF_PERSON;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::Error;
use crate::execute::Outcome;
use crate::hash::Entropy;
use crate::people::{Known, known_elsewhere};
use crate::record::{Event, Setting};
use crate::state::{State, Team};
use crate::time::Timestamp;
use crate::trials::{FILES, JIRA, of_tool};

/// How many boards there one team follows.
pub const MOST_BOARDS: usize = 100;
/// The same of the spaces of Jira. Each of them costs the server a question a minute there where its versions are the releases here, and is
/// read whole once a day (ADR 0162).
pub const MOST_SPACES: usize = 10;

/// How many boards of a tool a team follows at most.
#[must_use]
pub fn most_boards(tool: &str) -> usize {
    if tool == JIRA.name {
        MOST_SPACES
    } else {
        MOST_BOARDS
    }
}

/// Of how many boards the team is told what happened to them last: more are never in sight at once. What came by one press is told in one
/// line, and is one of them.
const MOST_TOLD: usize = 10;

/// How far the server is with a board there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Its work is on its way onto the team's board. A server that ended meanwhile goes on with it.
    #[default]
    Arriving,
    /// All of it is here.
    Here,
    /// Its work items are told that they are followed no more, and then it is gone from here.
    Leaving,
}

/// Why the server reads a board there no more, though the team follows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cut {
    /// The server's account was taken off the board.
    TakenOff,
    /// It was taken off and added again. That can have been for another team, so this one's owner is asked.
    AddedAgain,
    /// The board was moved to another workspace.
    MovedAway,
    /// It is in this team's workspace again, and waits for the owner.
    MovedBack,
    /// The board was closed.
    Closed,
}

impl Cut {
    /// Whether it ends only by the word of the team's owner.
    #[must_use]
    pub fn is_for_the_owner(self) -> bool {
        self != Self::Closed
    }
}

/// Since when a board is not read, and by whom or by what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Since<T> {
    pub is: T,
    pub since: Timestamp,
}

/// The cards that were archived on a board before it came here, once an owner of the team had them brought too.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Past {
    /// The person who asked for them last, and when.
    pub by: String,
    pub since: Timestamp,
    /// How many of them were here then, and how many were to come.
    #[serde(default)]
    pub had: usize,
    pub of: usize,
    /// When those had come, and how many it were then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub came: Option<Timestamp>,
    #[serde(default)]
    pub items: usize,
    /// How many of them could not be read, and are there still.
    #[serde(default, skip_serializing_if = "is_none")]
    pub unread: usize,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde passes it so")]
fn is_none(count: &usize) -> bool {
    *count == 0
}

/// One board there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Followed {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// The person who brought it, and when.
    pub by: String,
    pub since: Timestamp,
    /// The key of the list here for each list there, by its id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub goes: BTreeMap<String, String>,
    /// The names of the lists that are made for it, by their keys, until it is here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub made: BTreeMap<String, String>,
    /// Whether they come in place of the lists that the board here began with.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub instead: bool,
    /// The lists there that hold nothing and stay there, by their ids, until it is here.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub empty: BTreeSet<String>,
    /// The lists there that only said whose the board is, by their ids. They never come.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub words: BTreeSet<String>,
    /// When the server's account was added to the board there, empty where the tool does not say. Taken off and added again, it is
    /// not read for this team until the owner brings it anew.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub added: String,
    /// The highest number that work had here before it came: what is made here under a higher one, and under one that a card can
    /// get, was made by somebody who did not know of it. None of a board that was brought before 0.76.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<i64>,
    /// Whether its cards are numbered anew, as those of every board that comes beside another are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub anew: bool,
    /// Whether it was brought together with others, by one press.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub together: bool,
    /// The person who let go of it, once somebody did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub let_go_by: String,
    #[serde(default)]
    pub is: Stage,
    /// The person who had the server stop reading it for a while.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<Since<String>>,
    /// When it went on after it was paused or cut: before that it was not behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub went_on: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<Since<Cut>>,
    /// The owner who said that what is changed here goes there too, and when: nothing from before does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writes: Option<Since<String>>,
    /// The owner who said that new work goes there too, and when: work from before it does not, and none that somebody keeps here. It
    /// ends with the word above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_work: Option<Since<String>>,
    /// When that was so before, the latest last: what the server's account did there then, it did for this team.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrote: Vec<Wrote>,
    /// Its archived cards, which stay there until somebody asks for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub past: Option<Past>,
    #[serde(default, skip_serializing_if = "FilesCome::is_unsaid")]
    pub files: FilesCome,
    /// The owner by whose act a file that is added here goes there too, and when: they had it in front of them that it does, with this
    /// board's name. Of a card that was there then none from before goes, and none at all of a board that nothing is written to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gives: Option<Since<String>>,
    /// The files that were on the team's board already when an owner had them go, by their ids, though their dates say that they were added
    /// later: a machine's clock was ahead. They stay here, unless their work item gets its card after that.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub before: BTreeSet<String>,
    /// Of a space of Jira: how it was read when its owner brought it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<Space>,
}

/// How a space of Jira is read for a team: as its owner saw it, whatever was added there since.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    /// Whether its versions are the releases; else its epics are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub versions: bool,
    /// The ids of the statuses that end work which is not going to be done.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub dropped: BTreeSet<String>,
    /// The ids of the statuses that work goes to there when it ends here, as done and as dropped. None: it stays as it is there.
    /// One that is not there any more, and an empty one, is to be named again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped_to: Option<String>,
    /// The id of the type that new work from here gets there, as the owner said last. None: no new work goes there yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_as: Option<String>,
    /// The ids of the issues whose copies here have another title and are theirs, as the owner said when it was brought.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub same: BTreeSet<String>,
}

/// Where work that ends here goes in a space of Jira, by the ids of its statuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndsGoTo {
    pub done: String,
    /// None: what is dropped stays as it is there. Empty: its owner has to name it still.
    pub dropped: Option<String>,
    /// The id of the type that new work gets there, where the owner said none yet.
    pub new_as: Option<String>,
}

/// How many of those a board has at most.
const MOST_BEFORE: usize = 1_000;

/// Whether the files on a board's open cards come too.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilesCome {
    /// Nobody said so, and no owner was told that they will: a board that was here before they could come.
    #[default]
    Unsaid,
    /// An owner had it in front of them that they will.
    Seen(Timestamp),
    /// The owner who said that they come.
    Yes(Since<String>),
    /// The owner who said that they stay. Nothing of them follows then, also not that one was taken off there.
    No(Since<String>),
}

/// How long an owner has to say something before the files of a board come that was here before.
pub const FILES_COME_AFTER: i64 = 24 * 60 * 60;

impl FilesCome {
    fn is_unsaid(&self) -> bool {
        *self == Self::Unsaid
    }

    /// From when on they come, which can lie ahead.
    #[must_use]
    pub fn since(&self) -> Option<Timestamp> {
        match self {
            Self::Unsaid | Self::No(_) => None,
            Self::Seen(at) => Some(at.plus_seconds(FILES_COME_AFTER)),
            Self::Yes(said) => Some(said.since),
        }
    }
}

/// What the app says of the files of a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesSay {
    /// An owner has it in front of them that they will come.
    Seen,
    /// An owner had them come, or stay. Where they stay, none goes there either.
    Come(bool),
    /// An owner had them come, and those that are added here go there.
    Both,
    /// An owner had those that are added here go there. What comes from there is as it was.
    Go,
}

/// From when until when what was changed here went to a board there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrote {
    pub since: Timestamp,
    pub until: Timestamp,
}

/// How many times of writing are remembered of one board.
const MOST_WROTE: usize = 32;

/// After another team wrote to a board there, for how many seconds nothing goes there for the next one: the tool's clock is not the
/// server's, and what the account did for the one has to be told from what it did for the other.
pub const BETWEEN_TWO: i64 = 40;

impl Followed {
    /// The same, with nothing that is changed here going there any more.
    fn writes_no_more(self, now: Timestamp) -> Self {
        let mut then = self;
        then.new_work = None;
        then.gives = None;
        if let Some(writes) = then.writes.take() {
            then.wrote.push(Wrote {
                since: writes.since,
                until: now,
            });
            keep_last(&mut then.wrote);
        }
        then
    }

    /// Whether what is changed here goes there, or waits to go: an owner's yes stands. One that was cut off, but for a board that is only
    /// closed there, asks for a new yes once it is back.
    #[must_use]
    pub fn goes_there(&self) -> bool {
        let is_over = { self.cut.as_ref() }.is_some_and(|cut| cut.is.is_for_the_owner());
        self.is == Stage::Here && self.writes.is_some() && !is_over
    }

    /// Whether a file that is added here can go there: something is written to it, and its files do not stay where they are. None goes to a
    /// space of Jira.
    #[must_use]
    pub fn may_give(&self) -> bool {
        let takes_files = self.space.is_none() && !matches!(self.files, FilesCome::No(_));
        self.is == Stage::Here && self.writes.is_some() && takes_files
    }

    /// Whether nobody knows any more how its owner had this space of Jira read: a server from before spaces could come wrote the state down
    /// without it. Whoever brings one always says it, so that it is missing says this alone.
    #[must_use]
    pub fn has_lost_its_way(&self, tool: &str) -> bool {
        tool == JIRA.name && self.is != Stage::Leaving && self.space.is_none()
    }

    /// The same as the server works on it: one that has lost its way is shut, whatever is written down of it.
    #[must_use]
    pub fn at_work(&self, tool: &str) -> Self {
        let mut at_work = self.clone();
        if self.has_lost_its_way(tool) {
            at_work.cut = Some(Since {
                is: Cut::TakenOff,
                since: self.cut.as_ref().map_or(self.since, |cut| cut.since),
            });
        }
        at_work
    }

    /// Whether the server has something to do for it beside keeping it in step.
    #[must_use]
    pub fn is_unfinished(&self) -> bool {
        match self.is {
            // One that cannot be read any more waits for its owner, who lets go of it and brings it again.
            Stage::Arriving => self.cut.is_none(),
            Stage::Here => self.past_that_comes().is_some(),
            Stage::Leaving => true,
        }
    }

    /// The archived cards that are on their way here now: none while the board is not read.
    #[must_use]
    pub fn past_that_comes(&self) -> Option<&Past> {
        let is_read = self.is == Stage::Here && self.paused.is_none() && self.cut.is_none();
        self.past.as_ref().filter(|past| is_read && past.came.is_none())
    }
}

fn keep_last(wrote: &mut Vec<Wrote>) {
    let more = wrote.len().saturating_sub(MOST_WROTE);
    wrote.drain(..more);
}

/// What the times of a board that was let go of are kept under.
fn of_board(tool: &str, board: &str) -> String {
    format!("{tool} {board}")
}

/// What the server found out about a board that is here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Its name there by now.
    pub name: Option<String>,
    /// Where its lists go by now.
    pub goes: Option<BTreeMap<String, String>>,
    /// Whether it cannot be read any more, or can again.
    pub cut: Option<Option<Cut>>,
}

/// What happened to a board there last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Happened {
    /// All of it is here.
    Came,
    /// The same of one that the team had let go of.
    CameAgain,
    LetGo,
}

/// What everybody in the team is told of a board there: one line, however many cards it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub tool: String,
    pub name: String,
    pub is: Happened,
    /// The person who pressed for it, and when the server was through with it.
    pub by: String,
    pub at: Timestamp,
    /// How many work items were here from it then.
    pub items: usize,
    /// Of one that came with others by one press: the workspace's name, and when that was. What came by it is told together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<With>,
}

/// By which press several boards came.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct With {
    pub workspace: String,
    pub since: Timestamp,
}

/// A team's tie to one workspace of another tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    /// The tool's word.
    pub tool: String,
    /// The workspace's id there, empty for a board that is in none, and its name.
    pub workspace: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workspace_name: String,
    /// The boards that are followed, by their ids there. Never none.
    pub boards: BTreeMap<String, Followed>,
    /// Where an owner brought the workspace, and not single boards of it: when the server's account was added to it, empty where the
    /// tool does not say. They are told of a board that is made there later, as long as the account is in it since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole: Option<String>,
    /// The open boards of such a one that are not followed, by their ids. Of each only what is written here is known.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub others: BTreeMap<String, Other>,
}

/// A board of a workspace that the team follows, which it does not follow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Other {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// When the server saw it first.
    pub since: Timestamp,
    /// The owner who left it there, and when. Until somebody does or brings it, it waits for an owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Since<String>>,
}

/// A board there by its name alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub name: String,
    pub link: String,
}

/// What an entry of the log says of the boards that are not followed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Others {
    /// The connection's id.
    pub connection: String,
    /// The whole workspace is followed from now on, and since when the account is in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole: Option<String>,
    /// Those that changed, by their ids.
    pub boards: BTreeMap<String, Setting<Other>>,
}

/// What an entry of the log says of one board there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Follows {
    /// The connection's id.
    pub connection: String,
    pub tool: String,
    pub workspace: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workspace_name: String,
    /// The board's id there.
    pub board: String,
    pub is: Setting<Followed>,
    /// What the team is told of it from now on, where that is another thing than before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<Told>,
}

/// What a team's owner brings by one press: one board of a workspace, or several that they looked at together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bringing {
    pub team_ref: String,
    /// The connection's id, which is made of the team and the workspace.
    pub connection: String,
    pub tool: &'static str,
    pub workspace: String,
    pub workspace_name: String,
    pub boards: Vec<Brought>,
    /// The workspace, where it was the whole of it that they looked at: what does not come of it they left there.
    pub whole: Option<Whole>,
    /// The highest number that work has here.
    pub above: i64,
    /// Whether the files on its open cards come too; none where that was not asked.
    pub files: Option<bool>,
    /// The people who come with it.
    pub people: Vec<Known>,
}

/// A workspace there with its open boards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Whole {
    /// When the server's account was added to it, empty where the tool does not say.
    pub added: String,
    pub boards: Vec<Named>,
}

/// One of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brought {
    /// The board's id there.
    pub board: String,
    pub name: String,
    pub link: String,
    pub goes: BTreeMap<String, String>,
    /// The names of the lists that are made for it, by their keys, until it is here.
    pub made: BTreeMap<String, String>,
    /// Whether they come in place of the lists that the board here began with.
    pub instead: bool,
    /// The lists there that hold nothing and stay there, by their ids.
    pub empty: BTreeSet<String>,
    pub words: BTreeSet<String>,
    /// When the server's account was added to it there, empty where the tool does not say.
    pub added: String,
    pub space: Option<Space>,
}

impl Connection {
    /// Whether a board there is the only one that the team follows, or would be. Then its cards keep their numbers here.
    #[must_use]
    pub fn is_alone(&self, board: &str) -> bool {
        self.boards.keys().all(|other| other == board)
    }

    /// Whether no board's cards keep the numbers that they have there.
    #[must_use]
    pub fn is_all_anew(&self) -> bool {
        self.boards.values().all(|board| board.anew)
    }
}

impl Team {
    /// The connection to a tool, with its id: a team has one of each.
    #[must_use]
    pub fn connected(&self, tool: &str) -> Option<(&str, &Connection)> {
        let mut all = self.connections.iter();
        all.find(|(_, one)| one.tool == tool)
            .map(|(id, one)| (id.as_str(), one))
    }

    /// Whether the server may write the board for a connection and a board there now.
    #[must_use]
    pub fn follows(&self, connection: &str, board: &str) -> Option<&Followed> {
        self.connections.get(connection)?.boards.get(board)
    }

    pub(crate) fn follow(&mut self, says: &Follows) {
        if let Some(told) = &says.told {
            self.told.insert(says.board.clone(), told.clone());
            while let Some((with, board)) = self.told_too_long_ago() {
                self.told.retain(|id, told| match &with {
                    Some(_) => told.with != with,
                    None => told.with.is_some() || *id != board,
                });
            }
        }
        match says.is.after() {
            Some(followed) => {
                let connection = self
                    .connections
                    .entry(says.connection.clone())
                    .or_insert_with(|| Connection {
                        tool: says.tool.clone(),
                        workspace: says.workspace.clone(),
                        workspace_name: String::new(),
                        boards: BTreeMap::new(),
                        whole: None,
                        others: BTreeMap::new(),
                    });
                connection.workspace_name.clone_from(&says.workspace_name);
                connection.others.remove(&says.board);
                connection.boards.insert(says.board.clone(), followed);
            }
            None => {
                if let Some(connection) = self.connections.get_mut(&says.connection) {
                    let gone = connection.boards.remove(&says.board);
                    if let Some(gone) = gone.as_ref().filter(|_| connection.whole.is_some()) {
                        // Whoever let go of it does not wait to be asked for it.
                        let at = says.told.as_ref().map_or(gone.since, |told| told.at);
                        let left = Since {
                            is: gone.let_go_by.clone(),
                            since: at,
                        };
                        let other = Other {
                            name: gone.name.clone(),
                            link: gone.link.clone(),
                            since: at,
                            left: Some(left),
                        };
                        connection.others.insert(says.board.clone(), other);
                    }
                    let wrote = gone.map(|gone| gone.wrote).filter(|wrote| !wrote.is_empty());
                    if let Some(wrote) = wrote {
                        // Another team that follows it may not have read yet what was written for this one.
                        let had = self.wrote.entry(of_board(&says.tool, &says.board)).or_default();
                        had.extend(wrote);
                        keep_last(had);
                    }
                    while self.wrote.len() > MOST_BOARDS {
                        let ended = |wrote: &[Wrote]| wrote.last().map(|one| one.until);
                        let oldest = self.wrote.iter().min_by_key(|(_, wrote)| ended(wrote));
                        let Some(oldest) = oldest.map(|(board, _)| board.clone()) else {
                            break;
                        };
                        self.wrote.remove(&oldest);
                    }
                    if connection.boards.is_empty() {
                        self.connections.remove(&says.connection);
                    }
                }
            }
        }
    }

    /// What was told longest ago where there is more of it than is kept: what came by one press, or one board.
    fn told_too_long_ago(&self) -> Option<(Option<With>, String)> {
        let mut all: BTreeMap<(Option<&With>, &str), Timestamp> = BTreeMap::new();
        for (board, told) in &self.told {
            let with = told.with.as_ref();
            let at = all
                .entry((with, if with.is_some() { "" } else { board }))
                .or_insert(told.at);
            *at = told.at.max(*at);
        }
        if all.len() <= MOST_TOLD {
            return None;
        }
        let oldest = all.into_iter().min_by_key(|(_, at)| *at);
        oldest.map(|((with, board), _)| (with.cloned(), board.to_owned()))
    }

    pub(crate) fn has_others(&mut self, says: &Others) {
        let Some(connection) = self.connections.get_mut(&says.connection) else {
            return;
        };
        if says.whole.is_some() {
            connection.whole.clone_from(&says.whole);
        }
        for (id, is) in &says.boards {
            match is.after() {
                Some(other) => _ = connection.others.insert(id.clone(), other),
                None => _ = connection.others.remove(id),
            }
        }
    }

    /// The entry that says which boards there are beside those that are followed; none where nothing is another.
    fn says_others(
        &self,
        connection: &str,
        whole: Option<&String>,
        boards: BTreeMap<String, Setting<Other>>,
    ) -> Option<Event> {
        let was = self
            .connections
            .get(connection)
            .and_then(|had| had.whole.as_ref());
        let whole = whole.filter(|whole| was != Some(*whole)).cloned();
        (!boards.is_empty() || whole.is_some()).then(|| Event::TeamSet {
            team_ref: self.team_ref.clone(),
            picture: None,
            trial: None,
            follows: None,
            others: Some(Box::new(Others {
                connection: connection.to_owned(),
                whole,
                boards,
            })),
        })
    }

    /// The entry that says how far the server is with a board there; none where it is so already, or nothing is followed.
    fn says(&self, connection: &str, board: &str, is: Option<Followed>, told: Option<Told>) -> Option<Event> {
        let had = self.connections.get(connection)?;
        if is.as_ref() == Some(had.boards.get(board)?) {
            return None;
        }
        Some(Event::TeamSet {
            team_ref: self.team_ref.clone(),
            picture: None,
            trial: None,
            follows: Some(Box::new(Follows {
                connection: connection.to_owned(),
                tool: had.tool.clone(),
                workspace: had.workspace.clone(),
                workspace_name: had.workspace_name.clone(),
                board: board.to_owned(),
                is: Setting::of(is.as_ref()),
                told,
            })),
            others: None,
        })
    }
}

/// The owner of the team, asking for something of the connection to another tool that is on for them: their person.
fn owner<'a>(
    state: &'a State,
    browser: Option<&str>,
    (team_ref, tool): (&str, &str),
    now: Timestamp,
) -> Result<(&'a Team, String), Error> {
    let person_id = crate::access::owner(state, browser, team_ref, now)?;
    let team = &state.teams[team_ref];
    if team.is_on(of_tool(tool), &person_id) {
        Ok((team, person_id))
    } else {
        Err(Error::not_on())
    }
}

/// A team's owner brings boards of another tool by one press: the team follows them from now on, and everybody who comes with them is
/// known. The answer says how far they are, and has the person of each by their id there. Of those that are on their way or here it
/// changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` while the team follows another tool, for boards of another
/// workspace than the one that is connected, for one that is being let go of, and for more boards than a team follows.
pub fn bring(
    state: &mut State,
    browser: Option<&str>,
    bringing: &Bringing,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (&bringing.team_ref, bringing.tool), now)?;
    if let Some(other) = { team.connections.values() }.find(|one| one.tool != bringing.tool) {
        let (this, other) = (of_tool(bringing.tool).title, of_tool(&other.tool).title);
        return Err(Error::conflict(
            &format!(
                "{this} cannot come here as well. A team can follow only one tool, and yours follows {other}."
            ),
            "another_tool",
        ));
    }
    let had = team.connected(bringing.tool);
    if let Some((id, had)) = had
        && id != bringing.connection
    {
        let name = if had.workspace_name.is_empty() {
            "another workspace"
        } else {
            &had.workspace_name
        };
        return Err(Error::conflict(
            &format!(
                "This team follows {name} already, and it can follow one workspace. Let go of its boards first."
            ),
            "another_workspace",
        ));
    }
    let followed = had.map(|(_, had)| &had.boards);
    let is = |board: &Brought| followed?.get(&board.board).map(|board| board.is);
    if bringing
        .boards
        .iter()
        .any(|board| is(board) == Some(Stage::Leaving))
    {
        return Err(Error::conflict(
            "This board is being let go of. Bring it again in a moment.",
            "leaving",
        ));
    }
    let comes: Vec<&Brought> = { bringing.boards.iter() }
        .filter(|board| is(board).is_none())
        .collect();
    if comes.is_empty() {
        let is = bringing.boards.iter().find_map(is);
        return Ok(Outcome::read(json!({"is": is})));
    }
    let most = most_boards(bringing.tool);
    if followed.map_or(0, BTreeMap::len) + comes.len() > most {
        let says = match bringing.tool == JIRA.name {
            true => {
                format!("A team can follow {most} spaces of Jira. Let go of one before you bring another.")
            }
            false => "This team follows as many boards as it can.".to_owned(),
        };
        return Err(Error::conflict(&says, "too_many_boards"));
    }
    let said = Since {
        is: by.clone(),
        since: now,
    };
    let (mut events, people) = known_elsewhere(team, &bringing.people, now, entropy);
    let is_alone = comes.len() == 1 && followed.is_none_or(BTreeMap::is_empty);
    events.extend(comes.iter().map(|board| Event::TeamSet {
        team_ref: bringing.team_ref.clone(),
        picture: None,
        trial: None,
        follows: Some(Box::new(Follows {
            connection: bringing.connection.clone(),
            tool: bringing.tool.to_owned(),
            workspace: bringing.workspace.clone(),
            workspace_name: bringing.workspace_name.clone(),
            board: board.board.clone(),
            is: Setting::To(Followed {
                name: board.name.clone(),
                link: board.link.clone(),
                by: by.clone(),
                since: now,
                goes: board.goes.clone(),
                made: board.made.clone(),
                instead: board.instead,
                empty: board.empty.clone(),
                words: board.words.clone(),
                added: board.added.clone(),
                above: Some(bringing.above),
                anew: !is_alone,
                together: comes.len() > 1,
                is: Stage::Arriving,
                files: match bringing.files {
                    None => FilesCome::Unsaid,
                    Some(true) => FilesCome::Yes(said.clone()),
                    Some(false) => FilesCome::No(said.clone()),
                },
                space: board.space.clone(),
                ..Followed::default()
            }),
            told: None,
        })),
        others: None,
    }));
    if let Some(whole) = &bringing.whole {
        let others = had.map(|(_, had)| &had.others);
        let comes = |id: &String| bringing.boards.iter().any(|board| board.board == *id);
        let left = { whole.boards.iter() }
            .filter(|one| !comes(&one.id) && followed.is_none_or(|all| !all.contains_key(&one.id)));
        let left = left.take(MOST_BOARDS).filter_map(|one| {
            let had = others.and_then(|others| others.get(&one.id));
            if had.is_some_and(|had| had.left.is_some()) {
                return None;
            }
            let other = Other {
                name: one.name.clone(),
                link: one.link.clone(),
                since: had.map_or(now, |had| had.since),
                left: Some(said.clone()),
            };
            Some((one.id.clone(), Setting::To(other)))
        });
        events.extend(team.says_others(&bringing.connection, Some(&whole.added), left.collect()));
    }
    Ok(crate::access::outcome(
        state,
        events,
        json!({"is": Stage::Arriving, "people": people}),
        now,
    ))
}

/// A team's owner leaves boards there that wait for them. Of one that does not, it changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not.
pub fn leave(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool): (&str, &str),
    boards: &BTreeSet<String>,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (team_ref, tool), now)?;
    let event = team.connected(tool).and_then(|(connection, had)| {
        let wait = { had.others.iter() }.filter(|(id, one)| boards.contains(*id) && one.left.is_none());
        let left = wait.map(|(id, one)| {
            let left = Some(Since {
                is: by.clone(),
                since: now,
            });
            (id.clone(), Setting::To(Other { left, ..one.clone() }))
        });
        team.says_others(connection, None, left.collect())
    });
    let events = event.into_iter().collect();
    Ok(crate::access::outcome(state, events, json!({"left": true}), now))
}

/// Which open boards there are in a workspace that a team brought as a whole. One that was not there before waits for an owner, and one
/// that is there no more is forgotten: opened again, it waits as a new one does.
pub fn sees(
    state: &mut State,
    (team_ref, connection): (&str, &str),
    boards: &[Named],
    now: Timestamp,
) -> Outcome {
    let event = state.teams.get(team_ref).and_then(|team| {
        let had = team
            .connections
            .get(connection)
            .filter(|had| had.whole.is_some())?;
        let mut room = MOST_BOARDS;
        let mut changed: BTreeMap<String, Setting<Other>> = BTreeMap::new();
        let mut there: BTreeSet<&str> = BTreeSet::new();
        for one in boards.iter().filter(|one| !had.boards.contains_key(&one.id)) {
            if room == 0 {
                break;
            }
            room -= 1;
            there.insert(&one.id);
            let was = had.others.get(&one.id);
            let other = Other {
                name: one.name.clone(),
                link: one.link.clone(),
                since: was.map_or(now, |was| was.since),
                left: was.and_then(|was| was.left.clone()),
            };
            if was != Some(&other) {
                changed.insert(one.id.clone(), Setting::To(other));
            }
        }
        let gone = had.others.keys().filter(|id| !there.contains(id.as_str()));
        changed.extend(gone.map(|id| (id.clone(), Setting::Gone)));
        team.says_others(connection, None, changed)
    });
    let events = event.into_iter().collect();
    crate::access::outcome(state, events, json!({"seen": true}), now)
}

/// A team's owner lets go of a board there. Its work stays, and the server tells it that it is followed no more. Of one that is
/// not followed, or is being let go of, it changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not.
pub fn let_go(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (team_ref, tool), now)?;
    let connection = team.connected(tool).map(|(id, _)| id.to_owned());
    let event = connection.and_then(|connection| {
        let followed = team
            .follows(&connection, board)
            .filter(|board| board.is != Stage::Leaving)?;
        let leaving = Followed {
            let_go_by: by,
            is: Stage::Leaving,
            ..followed.clone().writes_no_more(now)
        };
        team.says(&connection, board, Some(leaving), None)
    });
    let events = event.into_iter().collect();
    Ok(crate::access::outcome(
        state,
        events,
        json!({"let_go": true}),
        now,
    ))
}

/// A team's owner has the server stop reading a board there for a while, or go on. Of one that is not here, or stands so already, it
/// changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not.
pub fn pause(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    is_paused: bool,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (team_ref, tool), now)?;
    let event = team.connected(tool).and_then(|(connection, had)| {
        let followed = had.boards.get(board).filter(|board| board.is == Stage::Here)?;
        if followed.paused.is_some() == is_paused {
            return None;
        }
        let then = Followed {
            paused: is_paused.then_some(Since { is: by, since: now }),
            went_on: if is_paused { followed.went_on } else { Some(now) },
            ..followed.clone()
        };
        team.says(connection, board, Some(then), None)
    });
    let events = event.into_iter().collect();
    let result = json!({"paused": is_paused});
    Ok(crate::access::outcome(state, events, result, now))
}

/// The other teams of this server that follow a board there, each with its connection and how it follows it.
fn others<'a>(
    state: &'a State,
    team_ref: &'a str,
    tool: &'a str,
    board: &'a str,
) -> impl Iterator<Item = (&'a Team, &'a str, &'a Followed)> {
    let others = state.teams.values().filter(move |team| team.team_ref != team_ref);
    others.filter_map(move |team| {
        let (connection, had) = team.connected(tool)?;
        Some((team, connection, had.boards.get(board)?))
    })
}

/// Whether anything can go there for a team that said yes: not while its board is cut off, or the team has the tool off.
fn is_writing(team: &Team, tool: &str, followed: &Followed) -> bool {
    let is_here = followed.is != Stage::Leaving && followed.cut.is_none();
    followed.writes.is_some() && is_here && team.trials.contains_key(tool)
}

/// Whether another team of this server writes to a board there: only one does.
#[must_use]
pub fn is_written_by_another(state: &State, team_ref: &str, tool: &str, board: &str) -> bool {
    others(state, team_ref, tool, board).any(|(team, _, followed)| is_writing(team, tool, followed))
}

/// From when until when, if it ended, the server's account wrote to a board there for another team of this server, also for one that
/// let go of it since. What it did there then is no doing of this team's. Right after a time in which it wrote for this one, a time
/// begins with [`BETWEEN_TWO`] seconds in which nothing went, and those are left out.
#[must_use]
pub fn written_for_others(
    state: &State,
    team_ref: &str,
    tool: &str,
    board: &str,
) -> Vec<(Timestamp, Option<Timestamp>)> {
    let of = of_board(tool, board);
    let wrote = |team: &Team| -> Vec<(Timestamp, Option<Timestamp>)> {
        let followed = team.connected(tool).and_then(|(_, had)| had.boards.get(board));
        let before = team.wrote.get(&of).into_iter().flatten();
        let before = before.chain(followed.iter().flat_map(|one| &one.wrote));
        let now = followed.and_then(|one| one.writes.as_ref());
        before
            .map(|one| (one.since, Some(one.until)))
            .chain(now.map(|one| (one.since, None)))
            .collect()
    };
    let its: Vec<Timestamp> = { state.teams.get(team_ref).into_iter() }
        .flat_map(&wrote)
        .filter_map(|(_, until)| until)
        .collect();
    let others = state.teams.values().filter(|team| team.team_ref != team_ref);
    let begins = |since: Timestamp| {
        let right_before = its.iter().filter(|until| **until <= since);
        let after = right_before.map(|until| until.plus_seconds(BETWEEN_TWO)).max();
        after.map_or(since, |after| after.max(since))
    };
    let all = others.flat_map(&wrote);
    all.map(|(since, until)| (begins(since), until))
        .filter(|(since, until)| until.is_none_or(|until| *since <= until))
        .collect()
}

/// The entries that have the files added here go to those of `boards` that they can go to, by the act of an owner who had their names in
/// front of them, and to no other by a yes from before.
pub(crate) fn give_to(team: &Team, boards: &BTreeSet<String>, by: &str, now: Timestamp) -> Vec<Event> {
    let all = team.connections.iter().flat_map(|(connection, had)| {
        let its = had.boards.iter().map(move |(id, board)| (connection, id, board));
        its.filter(|(_, id, board)| board.gives.is_some() || boards.contains(*id) && board.may_give())
    });
    let events = all.filter_map(|(connection, id, board)| {
        let is_named = boards.contains(id) && board.may_give();
        let then = Followed {
            gives: is_named.then(|| Since {
                is: by.to_owned(),
                since: now,
            }),
            ..board.clone()
        };
        team.says(connection, id, Some(then), None)
    });
    events.collect()
}

/// A team's owner has what is changed here go to a board there too, or no more. Of one that stands so already it changes nothing. The
/// files that are added here go too where the owner was told so: `with_files`. `stands` is since when the server's account is on that
/// board by now, where the tool says: taken off after that, the yes ends. A space of Jira needs `ends`, and another choice of them alone
/// leaves the yes as it is.
///
/// That no more goes there an owner says also while the tool is off for the team, or for the whole server: what is changed here waits then
/// under the yes, and would go once it is on again.
///
/// # Errors
/// `not_member` or `not_owner` for whoever may not, and `not_on` to have it go where the tool is off; `conflict` for a board that is not
/// here, and where another team of this server writes to it; `invalid_input` for a space without an end, or with one that is not what the
/// owner said it is.
pub fn write_back(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    ((is_on, with_files), stands, ends): ((bool, bool), Option<&str>, Option<&EndsGoTo>),
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = if is_on {
        owner(state, browser, (team_ref, tool), now)?
    } else {
        let person_id = crate::access::owner(state, browser, team_ref, now)?;
        (&state.teams[team_ref], person_id)
    };
    let had = team.connected(tool).and_then(|(connection, had)| {
        let followed = had.boards.get(board).filter(|board| board.is == Stage::Here)?;
        Some((connection, followed))
    });
    let Some((connection, followed)) = had else {
        return Err(Error::conflict(
            "This team does not follow that board any more. Bring it again.",
            "not_followed",
        ));
    };
    if is_on && followed.writes.is_none() && is_written_by_another(state, team_ref, tool, board) {
        return Err(Error::conflict(
            "Another team on this server writes to that board already, and only one can. This one goes on reading it.",
            "another_team_writes",
        ));
    }
    let mut space = followed.space.clone();
    if let Some(space) = space.as_mut().filter(|_| is_on) {
        let is_so = |ends: &&EndsGoTo| {
            let is_dropped = |id: &String| id.is_empty() || space.dropped.contains(id);
            !is_dropped(&ends.done) && ends.dropped.as_ref().is_none_or(is_dropped)
        };
        let ends = ends.filter(is_so);
        let ends =
            ends.ok_or_else(|| Error::refused_value("done_to", "a status that ends work in this space"))?;
        (space.done_to, space.dropped_to) = (Some(ends.done.clone()), ends.dropped.clone());
        // Where new work goes there already and nobody knows as what any more, its owner says that by itself.
        let proposed = ends.new_as.clone().filter(|_| followed.new_work.is_none());
        space.new_as = space.new_as.take().or(proposed);
    }
    let mut events = Vec::new();
    if followed.writes.is_some() && is_on && followed.space != space {
        let then = Followed {
            space,
            ..followed.clone()
        };
        events.extend(team.says(connection, board, Some(then), None));
    } else if followed.writes.is_some() != is_on {
        let mut then = followed.clone().writes_no_more(now);
        then.space = space;
        let said = Since { is: by, since: now };
        then.writes = is_on.then(|| said.clone());
        if let Some(stands) = stands.filter(|stands| is_on && !stands.is_empty()) {
            stands.clone_into(&mut then.added);
        }
        then.gives = (with_files && team.trials.contains_key(FILES.name) && then.may_give()).then_some(said);
        events.extend(team.says(connection, board, Some(then), None));
        // The yes of a team for which nothing can go there ends here, so that there are never two once its board is read again.
        let asleep = others(state, team_ref, tool, board).filter(|_| is_on);
        events.extend(asleep.filter_map(|(team, connection, followed)| {
            let then = followed.clone().writes_no_more(now);
            team.says(connection, board, Some(then), None)
        }));
    }
    let result = json!({"writes": is_on});
    Ok(crate::access::outcome(state, events, result, now))
}

/// An owner of the team has new work go to a board there too, or no more; with neither said it stays as it is, whoever said it meanwhile. Of
/// one that stands so already it changes nothing. `new_as`: the id of the type that it gets from now on, also where somebody puts it there by
/// itself, in a tool that has several.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` for a board that is not here, for one that nothing that is
/// changed here goes to.
pub fn new_work(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    (is_on, new_as): (Option<bool>, Option<&str>),
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (team_ref, tool), now)?;
    let had = team.connected(tool).and_then(|(connection, had)| {
        let followed = had.boards.get(board).filter(|board| board.is == Stage::Here)?;
        Some((connection, followed))
    });
    let Some((connection, followed)) = had else {
        return Err(Error::conflict(
            "This team does not follow that board any more. Bring it again.",
            "not_followed",
        ));
    };
    let is_on = is_on.unwrap_or(followed.new_work.is_some());
    if (is_on || new_as.is_some()) && followed.writes.is_none() {
        return Err(Error::conflict(
            "Nothing that is changed here goes to that board. Turn that on first.",
            "not_written",
        ));
    }
    let mut events = Vec::new();
    // A work item has one card, so another board gives it up.
    let others = { team.connections.iter() }
        .flat_map(|(connection, had)| had.boards.iter().map(move |(id, one)| (connection, id, one)))
        .filter(|(_, id, one)| is_on && *id != board && one.new_work.is_some());
    for (connection, id, one) in others {
        let then = Followed {
            new_work: None,
            ..one.clone()
        };
        events.extend(team.says(connection, id, Some(then), None));
    }
    let mut then = followed.clone();
    if followed.new_work.is_some() != is_on {
        then.new_work = is_on.then_some(Since { is: by, since: now });
    }
    if let Some((space, new_as)) = then.space.as_mut().zip(new_as) {
        space.new_as = Some(new_as.to_owned());
    }
    if then != *followed {
        events.extend(team.says(connection, board, Some(then), None));
    }
    let result = json!({"new_work": is_on});
    Ok(crate::access::outcome(state, events, result, now))
}

/// An owner of the team has the files of a board there come, or stay, or has it in front of them that they will come. Of one that
/// stands so already, and of one that somebody spoke for when it is only seen, it changes nothing.
/// Right before an owner has the files go that are added here: those on the team's board whose dates lie `ahead` are from before that, and go
/// to none of the boards that they go to by it. Where files go by a yes that stands, that one goes on.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` for too many of them.
pub fn were_before(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool): (&str, &str),
    ahead: &BTreeSet<String>,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, _) = owner(state, browser, (team_ref, tool), now)?;
    if ahead.len() > MOST_BEFORE {
        return Err(Error::conflict(
            "More than 1,000 files on this team's board say that they were added later than now. Look at the clocks of the \
             machines that added them. Nothing was changed.",
            "clocks_ahead",
        ));
    }
    let has_files = team.trials.contains_key(FILES.name);
    let mut events = Vec::new();
    if let Some((connection, had)) = team.connected(tool) {
        for (id, board) in &had.boards {
            if !has_files || board.gives.is_none() {
                let then = Followed {
                    before: ahead.clone(),
                    ..board.clone()
                };
                events.extend(team.says(connection, id, Some(then), None));
            }
        }
    }
    Ok(crate::access::outcome(state, events, json!({}), now))
}

/// An owner of the team has the files of a board there come, or stay, or has it in front of them that they will come, or has those that
/// are added here go there. Of one that stands so already, and of one that somebody spoke for when it is only seen, it changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` for a board that is not followed any more.
pub fn files_come(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    says: FilesSay,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (team_ref, tool), now)?;
    let followed = team.connected(tool).and_then(|(connection, had)| {
        let followed = had.boards.get(board).filter(|board| board.is != Stage::Leaving)?;
        Some((connection, followed))
    });
    let Some((connection, followed)) = followed else {
        return Err(Error::conflict(
            "This team does not follow that board any more. Bring it again.",
            "not_followed",
        ));
    };
    let said = Since { is: by, since: now };
    let has_come = |files: &FilesCome| matches!(files, FilesCome::Yes(_));
    let files = match (says, &followed.files) {
        (FilesSay::Seen, FilesCome::Unsaid) => Some(FilesCome::Seen(now)),
        (FilesSay::Seen | FilesSay::Go, _) | (FilesSay::Come(false), FilesCome::No(_)) => None,
        (FilesSay::Come(true) | FilesSay::Both, files) if has_come(files) => None,
        (FilesSay::Come(true) | FilesSay::Both, _) => Some(FilesCome::Yes(said.clone())),
        (FilesSay::Come(false), _) => Some(FilesCome::No(said.clone())),
    };
    let mut then = followed.clone();
    if let Some(files) = files {
        then.files = files;
    }
    then.gives = match says {
        FilesSay::Come(false) => None,
        FilesSay::Both | FilesSay::Go if then.may_give() => then.gives.or(Some(said)),
        _ => then.gives,
    };
    let event = team.says(connection, board, Some(then), None);
    let events = event.into_iter().collect();
    Ok(crate::access::outcome(
        state,
        events,
        json!({"board": board}),
        now,
    ))
}

/// An owner of the team has the archived cards of a board there come too: `of` more of them, beside `had` that are here. Of those that are on
/// their way already it changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` for a board that is not followed any more, or not read now, and
/// for none.
pub fn bring_past(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    (had, of): (usize, usize),
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, (team_ref, tool), now)?;
    let followed = team.connected(tool).and_then(|(connection, had)| {
        let followed = had.boards.get(board).filter(|board| board.is == Stage::Here)?;
        Some((connection, followed))
    });
    let Some((connection, followed)) = followed else {
        return Err(Error::conflict(
            "This team does not follow that board any more. Bring it again.",
            "not_followed",
        ));
    };
    if followed.paused.is_some() || followed.at_work(tool).cut.is_some() {
        return Err(Error::conflict(
            "That board is not read now. Its archived cards can come once it goes on.",
            "not_read",
        ));
    }
    let event = match followed.past_that_comes() {
        Some(_) => None,
        // Whoever found them on their way asks for none, and they are here by now.
        None if of == 0 => {
            return Err(Error::conflict(
                "The archived cards that were on their way are here by now.",
                "other_number",
            ));
        }
        None => {
            let then = Followed {
                past: Some(Past {
                    by,
                    since: now,
                    had,
                    of,
                    ..Past::default()
                }),
                ..followed.clone()
            };
            team.says(connection, board, Some(then), None)
        }
    };
    let events = event.into_iter().collect();
    Ok(crate::access::outcome(
        state,
        events,
        json!({"board": board}),
        now,
    ))
}

/// The archived cards that somebody asked for have come, so many of them, but for those that could not be read. Nothing changes when none
/// are on their way.
pub fn past_came(
    state: &mut State,
    (team_ref, connection, board): (&str, &str, &str),
    (items, unread): (usize, usize),
    now: Timestamp,
) -> Outcome {
    let event = state.teams.get(team_ref).and_then(|team| {
        let followed = team.follows(connection, board)?;
        let past = Past {
            came: Some(now),
            items,
            unread,
            ..followed.past_that_comes()?.clone()
        };
        let then = Followed {
            past: Some(past),
            ..followed.clone()
        };
        team.says(connection, board, Some(then), None)
    });
    let events = event.into_iter().collect();
    crate::access::outcome(state, events, json!({"came": items}), now)
}

/// A team's owner takes back a board that the server's account was taken off and added to again, which was then at `added`. Whether the
/// board is shown to this team is asked before. `whole` is since when the account is in the workspace by then, where the whole of it is
/// the team's: a later board there waits for its owners again.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` for a board that is not followed any more.
pub fn take_again(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, board): (&str, &str, &str),
    (added, whole): (&str, Option<&String>),
    now: Timestamp,
) -> Result<Outcome, Error> {
    let (team, _) = owner(state, browser, (team_ref, tool), now)?;
    let had = team.connected(tool).and_then(|(connection, had)| {
        let followed = had.boards.get(board).filter(|board| board.is == Stage::Here)?;
        Some((connection, followed, had.whole.is_some()))
    });
    let Some((connection, followed, is_whole)) = had else {
        return Err(Error::conflict(
            "This team does not follow that board any more. Bring it again.",
            "not_followed",
        ));
    };
    if followed.has_lost_its_way(tool) {
        return Err(Error::conflict(
            "Brigade does not know any more how this space is to be read. Let go of it and bring it again.",
            "way_lost",
        ));
    }
    let event = match &followed.cut {
        Some(cut) if cut.is.is_for_the_owner() => {
            let then = Followed {
                added: added.to_owned(),
                cut: None,
                went_on: Some(now),
                // Other people can be on it by now, so whether what is written here goes there is asked anew.
                ..followed.clone().writes_no_more(now)
            };
            team.says(connection, board, Some(then), None)
        }
        _ => None,
    };
    let whole = whole.filter(|_| is_whole);
    let whole = whole.and_then(|whole| team.says_others(connection, Some(whole), BTreeMap::new()));
    let events = event.into_iter().chain(whole).collect();
    Ok(crate::access::outcome(
        state,
        events,
        json!({"is": Stage::Here}),
        now,
    ))
}

/// An owner of the team says who somebody there is here, after their board came: a person of the team, or with no id nobody of it. The work
/// that the cards gave them goes with it, which the server sees to beside this. Of whoever is that person already it changes nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `invalid_input` for a person who is not in the team; `conflict` for
/// somebody whom the team does not know from there, while a board comes or is let go of, and when the team has no room for a person more.
pub fn is_here(
    state: &mut State,
    browser: Option<&str>,
    (team_ref, tool, member): (&str, &str, &str),
    person_id: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let (team, _) = owner(state, browser, (team_ref, tool), now)?;
    let boards = team.connected(tool).map(|(_, had)| &had.boards);
    let mut stages = boards
        .into_iter()
        .flat_map(BTreeMap::values)
        .map(|board| board.is);
    let is_there = stages.clone().next().is_some();
    if !is_there || stages.any(|is| is != Stage::Here) {
        return Err(Error::conflict(
            "Who somebody there is can be changed once every board of the team is here.",
            "not_here",
        ));
    }
    let people = &team.people;
    let mut persons = people.persons.values().flat_map(|person| &person.elsewhere);
    let Some(known) = persons.find(|known| known.is(tool, member)) else {
        return Err(Error::conflict(
            "Brigade does not know that person from there any more. Open the page again.",
            "not_known",
        ));
    };
    let gone = team.gone();
    let is_of_the_team = |id: &str| {
        let person = people.persons.get(people.now(id));
        person.is_some_and(|person| !person.not_here) && !gone.iter().any(|gone| gone == people.now(id))
    };
    if !person_id.is_empty() && !is_of_the_team(person_id) {
        return Err(Error::conflict(
            "That person is not in the team any more. Choose somebody else.",
            "no_such_person",
        ));
    }
    let is = people.persons.get(people.now(person_id));
    if is.is_some_and(|is| {
        is.elsewhere.len() >= MAX_TOOLS_OF_PERSON && !is.elsewhere.iter().any(|one| one.is(tool, member))
    }) {
        return Err(Error::conflict(
            "That person is as many people elsewhere as one can be.",
            "too_many_people",
        ));
    }
    let said = Known {
        elsewhere: known.clone(),
        name: if known.shown.is_empty() {
            &known.name
        } else {
            &known.shown
        }
        .clone(),
        is: Some(person_id.to_owned()),
    };
    let (events, people) = known_elsewhere(team, &[said], now, entropy);
    let Some(is) = people.get(member) else {
        return Err(Error::conflict(
            "This team has as many people as it can.",
            "too_many_people",
        ));
    };
    let result = json!({"person_id": is});
    Ok(crate::access::outcome(state, events, result, now))
}

/// What the server found out about a board that is here, or that one on its way cannot be read any more. Nothing changes when it is neither. The
/// answer says whether it is from now on that the account is not on it.
pub fn found(
    state: &mut State,
    (team_ref, connection, board): (&str, &str, &str),
    found: &Found,
    now: Timestamp,
) -> Outcome {
    let mut is_from_now_on = false;
    let event = state.teams.get(team_ref).and_then(|team| {
        let is_cut_alone = found.name.is_none() && found.goes.is_none();
        let followed = team
            .follows(connection, board)
            .filter(|board| board.is == Stage::Here || board.is == Stage::Arriving && is_cut_alone)?;
        let mut then = followed.clone();
        if let Some(name) = &found.name {
            then.name.clone_from(name);
        }
        if let Some(goes) = &found.goes {
            then.goes.clone_from(goes);
        }
        if let Some(cut) = found.cut
            && then.cut.as_ref().map(|had| had.is) != cut
        {
            // Since when it is not read stays, when it is only for another reason.
            let since = then.cut.as_ref().map_or(now, |had| had.since);
            // One that was added again and is shut once more is so for a second time, and what was shown in between counts no more.
            is_from_now_on = cut == Some(Cut::TakenOff);
            then.cut = cut.map(|is| Since { is, since });
            if cut.is_none() {
                then.went_on = Some(now);
            }
        }

        team.says(connection, board, Some(then), None)
    });
    let events = event.into_iter().collect();
    let said = json!({"found": true, "is_cut_now": is_from_now_on});
    crate::access::outcome(state, events, said, now)
}

/// Whoever is new on a board there that is here becomes known on the team's board, as nobody of the team: only its owner says that
/// somebody of there is one of them. Whoever is known already is who they are. The answer has the person of each by their id there.
pub fn meet(
    state: &mut State,
    (team_ref, connection, board): (&str, &str, &str),
    people: &[Known],
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Outcome {
    let team = state.teams.get(team_ref);
    let team = team.filter(|team| {
        team.follows(connection, board)
            .is_some_and(|board| board.is == Stage::Here)
    });
    let (events, people) = team.map_or_else(Default::default, |team| {
        let is_known = |one: &Known| {
            let mut persons = team.people.persons.values();
            let is = |person: &crate::people::Person| {
                let mut of = person.elsewhere.iter();
                of.any(|of| of.is(&one.elsewhere.tool, &one.elsewhere.id))
            };
            persons.any(is)
        };
        let said = people.iter().map(|one| Known {
            is: (!is_known(one)).then(String::new),
            ..one.clone()
        });
        known_elsewhere(team, &said.collect::<Vec<_>>(), now, entropy)
    });
    crate::access::outcome(state, events, json!({"people": people}), now)
}

/// The server is through with what it did for a board there: what came is here, with the lists that it went to, or what was let go of
/// is gone. `items` is how many work items are here from it. Nothing changes when the owner said something else meanwhile.
pub fn done(
    state: &mut State,
    (team_ref, connection, board): (&str, &str, &str),
    was: Stage,
    (goes, items): (BTreeMap<String, String>, usize),
    now: Timestamp,
) -> Outcome {
    let event = state.teams.get(team_ref).and_then(|team| {
        let followed = team.follows(connection, board).filter(|board| board.is == was)?;
        let is = (was == Stage::Arriving).then(|| Followed {
            is: Stage::Here,
            goes,
            made: BTreeMap::new(),
            instead: false,
            empty: BTreeSet::new(),
            ..followed.clone()
        });
        let had = team.told.get(board).map(|told| told.is);
        // Of one that was let go of before anything of it came, nobody has heard, and there is nothing to tell.
        let has_come = items > 0 || matches!(had, Some(Happened::Came | Happened::CameAgain));
        let connected = team.connections.get(connection)?;
        let told = Told {
            tool: connected.tool.clone(),
            name: followed.name.clone(),
            is: match (was, had) {
                (Stage::Leaving, _) => Happened::LetGo,
                (_, Some(Happened::LetGo)) => Happened::CameAgain,
                _ => Happened::Came,
            },
            by: match was {
                Stage::Leaving if !followed.let_go_by.is_empty() => followed.let_go_by.clone(),
                _ => followed.by.clone(),
            },
            at: now,
            items,
            with: (was == Stage::Arriving && followed.together).then(|| With {
                workspace: connected.workspace_name.clone(),
                since: followed.since,
            }),
        };
        let told = (was == Stage::Arriving || has_come).then_some(told);
        team.says(connection, board, is, told)
    });
    let is_done = event.is_some();
    crate::access::outcome(state, event.into_iter().collect(), json!({"done": is_done}), now)
}
