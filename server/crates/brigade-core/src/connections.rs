//! Which boards of another tool a team follows: what its owner connected, and how far that is.
//!
//! The server alone writes a team's board for a connection, and only while this says that the board there is followed. What
//! is on the board of it, the work items and the people, says itself where it is from; this says what the server goes on
//! with.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::Error;
use crate::execute::Outcome;
use crate::hash::Entropy;
use crate::people::{Known, known_elsewhere};
use crate::record::{Event, Setting};
use crate::state::{State, Team};
use crate::time::Timestamp;
use crate::trials::TRELLO;

/// How many boards there one team follows.
pub const MOST_BOARDS: usize = 100;

/// Of how many boards the team is told what happened to them last: more are never in sight at once.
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
    /// The person who let go of it, once somebody did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub let_go_by: String,
    #[serde(default)]
    pub is: Stage,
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

/// A board that a team's owner brings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bringing {
    pub team_ref: String,
    /// The connection's id, which is made of the team and the workspace.
    pub connection: String,
    pub tool: &'static str,
    pub workspace: String,
    pub workspace_name: String,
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
    /// The people who come with it.
    pub people: Vec<Known>,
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
            while self.told.len() > MOST_TOLD {
                let oldest = self.told.iter().min_by_key(|(_, told)| told.at);
                let Some(oldest) = oldest.map(|(board, _)| board.clone()) else {
                    break;
                };
                self.told.remove(&oldest);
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
                    });
                connection.workspace_name.clone_from(&says.workspace_name);
                connection.boards.insert(says.board.clone(), followed);
            }
            None => {
                if let Some(connection) = self.connections.get_mut(&says.connection) {
                    connection.boards.remove(&says.board);
                    if connection.boards.is_empty() {
                        self.connections.remove(&says.connection);
                    }
                }
            }
        }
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
        })
    }
}

/// The owner of the team, asking for something of the connection to another tool that is on for them: their person.
fn owner<'a>(
    state: &'a State,
    browser: Option<&str>,
    team_ref: &str,
    now: Timestamp,
) -> Result<(&'a Team, String), Error> {
    let person_id = crate::access::owner(state, browser, team_ref, now)?;
    let team = &state.teams[team_ref];
    if team.is_on(&TRELLO, &person_id) {
        Ok((team, person_id))
    } else {
        Err(Error::not_on())
    }
}

/// A team's owner brings a board of another tool: the team follows it from now on, and everybody who comes with it is known.
/// The answer says how far it is, and has the person of each by their id there. Of a board that is on its way or here it changes
/// nothing.
///
/// # Errors
/// `not_member`, `not_owner` or `not_on` for whoever may not; `conflict` for a board of another workspace than the one that is
/// connected, for one that is being let go of, and for more boards than a team follows.
pub fn bring(
    state: &mut State,
    browser: Option<&str>,
    bringing: &Bringing,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let (team, by) = owner(state, browser, &bringing.team_ref, now)?;
    if let Some((id, had)) = team.connected(bringing.tool) {
        if id != bringing.connection {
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
        match had.boards.get(&bringing.board).map(|board| board.is) {
            Some(Stage::Leaving) => {
                return Err(Error::conflict(
                    "This board is being let go of. Bring it again in a moment.",
                    "leaving",
                ));
            }
            Some(is) => return Ok(Outcome::read(json!({"is": is}))),
            None if had.boards.len() >= MOST_BOARDS => {
                return Err(Error::conflict(
                    "This team follows as many boards as it can.",
                    "too_many_boards",
                ));
            }
            None => {}
        }
    }
    let (mut events, people) = known_elsewhere(team, &bringing.people, now, entropy);
    events.push(Event::TeamSet {
        team_ref: bringing.team_ref.clone(),
        picture: None,
        trial: None,
        follows: Some(Box::new(Follows {
            connection: bringing.connection.clone(),
            tool: bringing.tool.to_owned(),
            workspace: bringing.workspace.clone(),
            workspace_name: bringing.workspace_name.clone(),
            board: bringing.board.clone(),
            is: Setting::To(Followed {
                name: bringing.name.clone(),
                link: bringing.link.clone(),
                by,
                since: now,
                goes: bringing.goes.clone(),
                made: bringing.made.clone(),
                instead: bringing.instead,
                empty: bringing.empty.clone(),
                words: bringing.words.clone(),
                added: bringing.added.clone(),
                let_go_by: String::new(),
                is: Stage::Arriving,
            }),
            told: None,
        })),
    });
    Ok(crate::access::outcome(
        state,
        events,
        json!({"is": Stage::Arriving, "people": people}),
        now,
    ))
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
    let (team, by) = owner(state, browser, team_ref, now)?;
    let connection = team.connected(tool).map(|(id, _)| id.to_owned());
    let event = connection.and_then(|connection| {
        let followed = team
            .follows(&connection, board)
            .filter(|board| board.is != Stage::Leaving)?;
        let leaving = Followed {
            let_go_by: by,
            is: Stage::Leaving,
            ..followed.clone()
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
        let told = Told {
            tool: team.connections.get(connection)?.tool.clone(),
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
        };
        let told = (was == Stage::Arriving || has_come).then_some(told);
        team.says(connection, board, is, told)
    });
    let is_done = event.is_some();
    crate::access::outcome(state, event.into_iter().collect(), json!({"done": is_done}), now)
}
