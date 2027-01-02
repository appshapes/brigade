//! The features in trial, and for whom a team's owner turned each of them on.
//!
//! A feature in trial is one that the app has and shows to nobody, until a team's owner turns it on for the whole team or for
//! people they choose. A switch says what the app shows somebody, and protects nothing: what a member may read and change is the
//! same with it on and off.
//!
//! [`TRIALS`] is the one list of them. A feature that leaves its trial leaves this list, and the compiler then names each place that asked
//! for it. What a team has of one that is not in the list any more is passed over.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::Error;
use crate::people::People;
use crate::state::Team;

/// One feature in trial.
#[derive(Debug, PartialEq, Eq)]
pub struct Trial {
    /// What a request and the log call it.
    pub name: &'static str,
    /// What the app calls it.
    pub title: &'static str,
    /// What it shows, and to whom, in one sentence for the team's owner.
    pub says: &'static str,
    /// Whether it is on for a whole team or for nobody: what it does is on everybody's board.
    pub is_whole: bool,
}

/// The board's work along the hours of a day (work item 752).
pub const TIMELINE: Trial = Trial {
    name: "timeline",
    title: "Timeline",
    says: "A page with the board’s work along the hours of a day. It shows only what everybody can read on the board.",
    is_whole: false,
};

/// A team's board from Trello (work item 754). It is offered only where the server has an account at Trello.
pub const TRELLO: Trial = Trial {
    name: "trello",
    title: "Trello",
    says: "A board of yours on Trello comes here with its cards, comments and people. You see how it will look before anything changes. Begin on Home while the board is empty, or on the page Lists. After that, what changes there changes here too. Nothing goes back to Trello until you allow it for a board.",
    is_whole: true,
};

/// A team's space from Jira (work item 754). It is offered only where the server has an account at Jira.
pub const JIRA: Trial = Trial {
    name: "jira",
    title: "Jira",
    says: "A space of yours in Jira comes here with its work items, comments and people. You see how it will look before anything changes. Begin on Home while the board is empty, or on the page Lists. After that, what changes there changes here too. Nothing goes back to Jira until you allow it for a space.",
    is_whole: true,
};

/// Files on work items (roadmap item 780). It is offered only where the server keeps files.
pub const FILES: Trial = Trial {
    name: "files",
    title: "Files",
    says: "Pictures and other files stand on a work item. Everybody in the team can open and add them. A session whose Brigade plugin is older than 0.77.0 sees none and does not say so: have the team update first.",
    is_whole: true,
};

/// Every feature in trial, in the order in which the owner is shown them.
pub const TRIALS: [&Trial; 4] = [&TIMELINE, &TRELLO, &JIRA, &FILES];

/// For whom one is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum For {
    /// Everybody who is in the team, or will be.
    Everybody,
    /// These persons, by the ids they had when they were chosen, and nobody who comes later. Never none: that is off.
    People(BTreeSet<String>),
}

/// The feature of that name.
///
/// # Errors
/// `invalid_input` for a name that is none's.
pub fn named(name: &str) -> Result<&'static Trial, Error> {
    let mut all = TRIALS.into_iter();
    all.find(|trial| trial.name == name)
        .ok_or_else(|| Error::refused_value("name", "a feature that is in trial"))
}

/// What an owner turns on for their team to have that tool. One with no switch of its own goes with Trello's.
pub(crate) fn of_tool(tool: &str) -> &'static Trial {
    if tool == JIRA.name { &JIRA } else { &TRELLO }
}

impl Team {
    /// Whether somebody is in the team now: not removed, and there with an account or an installation.
    fn has_person(&self, person_id: &str) -> bool {
        let person_id = self.people.now(person_id);
        let is_there = |principal_ref: &String| self.active(principal_ref);
        let mut ties = self.people.ties.iter();
        self.people.persons.contains_key(person_id)
            && !self.removed_persons().contains(person_id)
            && (self.has_account(person_id)
                || ties.any(|(of, tie)| self.people.now(&tie.person_id) == person_id && is_there(of)))
    }

    /// Whether the feature is on for a person.
    #[must_use]
    pub fn is_on(&self, trial: &Trial, person_id: &str) -> bool {
        match self.trials.get(trial.name) {
            None => false,
            Some(For::Everybody) => true,
            Some(For::People(_)) if trial.is_whole => false,
            Some(For::People(chosen)) => {
                let person_id = self.people.now(person_id);
                chosen.iter().any(|id| self.people.now(id) == person_id)
            }
        }
    }

    /// What is on for a person, and whether for everybody. None is said to be off, and who has it is not said.
    pub(crate) fn on_for(&self, person_id: &str) -> BTreeMap<&'static str, &'static str> {
        let theirs = TRIALS.into_iter().filter(|trial| self.is_on(trial, person_id));
        theirs
            .map(|trial| match self.trials.get(trial.name) {
                Some(For::Everybody) => (trial.name, "everybody"),
                _ => (trial.name, "some"),
            })
            .collect()
    }

    /// Every feature in trial, as the team's owner is shown it.
    pub(crate) fn switches(&self) -> Value {
        let shown = TRIALS.into_iter().map(|trial| {
            let mut one = json!({"name": trial.name, "title": trial.title, "says": trial.says});
            let (is, chosen) = match self.trials.get(trial.name) {
                None => ("off", None),
                Some(For::Everybody) => ("everybody", None),
                Some(For::People(_)) if trial.is_whole => ("off", None),
                Some(For::People(chosen)) => ("some", Some(by_now(&self.people, chosen))),
            };
            one["is"] = json!(is);
            if trial.is_whole {
                one["whole"] = json!(true);
            }
            // Where what is changed here goes, and waits to go while it is off.
            if let Some((_, had)) = self.connected(trial.name) {
                let boards = had.boards.iter().filter(|(_, board)| board.goes_there());
                let sends_to: Vec<Value> = boards
                    .map(|(id, board)| json!({"id": id, "name": board.name}))
                    .collect();
                if !sends_to.is_empty() {
                    one["sends_to"] = json!(sends_to);
                }
            }
            // Where files that are added here go, or will once they can be.
            if trial.name == FILES.name {
                let boards = { self.connections.values() }.flat_map(|one| &one.boards);
                let goes_to =
                    boards.filter(|(_, board)| board.may_give() && (is == "off" || board.gives.is_some()));
                let goes_to: Vec<Value> = goes_to
                    .map(|(id, board)| json!({"id": id, "name": board.name}))
                    .collect();
                if !goes_to.is_empty() && self.trials.contains_key(TRELLO.name) {
                    one["goes_to"] = json!(goes_to);
                }
            }
            if let Some(chosen) = chosen {
                one["people"] = json!(chosen);
            }
            one
        });
        json!({"team_ref": self.team_ref, "trials": shown.collect::<Vec<_>>()})
    }

    /// The people an owner chose, each as who they are now; none when nobody was.
    ///
    /// # Errors
    /// `invalid_input` for somebody who is not in the team.
    pub(crate) fn choose(&self, chosen: &BTreeSet<String>) -> Result<Option<For>, Error> {
        if !chosen.iter().all(|id| self.has_person(id)) {
            return Err(Error::refused_value("people", "people who are in the team"));
        }
        let chosen = by_now(&self.people, chosen);
        Ok((!chosen.is_empty()).then_some(For::People(chosen)))
    }

    /// Takes whoever is not in the team any more off every list, so that they are not chosen when they come back. A list with
    /// nobody left is off.
    pub(crate) fn prune_trials(&mut self) {
        let mut trials = std::mem::take(&mut self.trials);
        trials.retain(|_, is| match is {
            For::Everybody => true,
            For::People(chosen) => {
                chosen.retain(|id| self.has_person(id));
                !chosen.is_empty()
            }
        });
        self.trials = trials;
    }
}

/// Takes a feature that this server has nothing for out of an answer: out of what is on for somebody in each of their teams,
/// and out of the owner's switches.
pub fn leave_out(answer: &mut Value, trial: &Trial) {
    if let Some(switches) = answer.get_mut("trials").and_then(Value::as_array_mut) {
        switches.retain(|one| one["name"] != trial.name);
    }
    for team in answer
        .get_mut("teams")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let Some(on) = team.get_mut("trials").and_then(Value::as_object_mut) else {
            continue;
        };
        on.remove(trial.name);
        if on.is_empty()
            && let Some(team) = team.as_object_mut()
        {
            team.remove("trials");
        }
    }
}

/// Who they turned out to be, each once.
fn by_now(people: &People, chosen: &BTreeSet<String>) -> BTreeSet<String> {
    chosen.iter().map(|id| people.now(id).to_owned()).collect()
}
