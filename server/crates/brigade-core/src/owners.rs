//! Who owns a team (work item 773, ADR 0129).
//!
//! An owner is a person of the board: what they sign in with has the owner's place, and so has every installation that is
//! theirs for certain. Owners are equal, and none of them is the first. Beside them the installation that made the team, or
//! that it was handed to, is one by itself ([`Team::created_by`]), because it can own a team while nobody has said whose it
//! is. Whom it is confirmed to be is an owner with it. A label makes nobody an owner.
//!
//! A server from before this reads `created_by` alone, and takes a team where it is empty for one that whoever joins next owns.
//! So it is empty only where a team has no owner at all: when the installation loses its place, that of another owner stands in
//! for it, and where no owner has one, [`NOBODYS`]. Such a one is there for that server alone and is no owner by itself here
//! ([`Owners::stands_in`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::access::Maker;
use crate::error::Error;
use crate::execute::Outcome;
use crate::json::Document;
use crate::people::Parted;
use crate::record::Event;
use crate::state::{State, Team};
use crate::time::Timestamp;

/// What stands in `created_by` of a team whose owners have no installation: no principal has such a reference.
pub const NOBODYS: &str = "-";

/// How many of the last changes a team keeps to tell its owners of.
const MOST_TOLD: usize = 10;

/// Whose word it was: a person, or an installation that is nobody yet, by its label. Neither is whoever runs the server.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    /// The person, by the id they had then.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person_id: String,
    /// The label of an installation that was nobody yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// Since when somebody is an owner, and by whose word.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Since {
    /// When.
    pub at: Timestamp,
    /// Whose word it was.
    pub by: Word,
}

/// Somebody became an owner, or is none any more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    /// Its number: what somebody has seen goes up to one.
    pub nth: u64,
    /// Whom it is about, by the id they had then; none for an installation that is nobody yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person_id: String,
    /// What they are called there where that is not the person's name now: whoever turned out to be an owner, or an installation.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Whether they are an owner now.
    pub is: bool,
    /// Whose word it was.
    pub by: Word,
    /// When.
    pub at: Timestamp,
}

/// The owners of a team beside the installation that made it, and what was said of any of them. A build before 0.76.0 drops it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owners {
    /// The persons who were made owners, by the id they had then.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub persons: BTreeMap<String, Since>,
    /// Since when the installation is one, when it did not make the team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installation: Option<Since>,
    /// The installation in `created_by` is there for a server from before this: it owns nothing by itself, and is another one
    /// as soon as it is no owner's any more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stands_in: bool,
    /// The last changes, the last of them last, one for each whom it is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<Told>,
    /// Up to which of them each person has seen it, by the id they had then.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seen: BTreeMap<String, u64>,
    /// How many there were in all.
    #[serde(default, skip_serializing_if = "is_none_yet")]
    pub count: u64,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // Serde hands it a reference.
fn is_none_yet(count: &u64) -> bool {
    *count == 0
}

impl Owners {
    /// Whether there is nothing in it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Whom a word about an owner is about.
#[derive(Clone, Copy, Debug)]
pub enum Whom<'a> {
    /// A person, and what they were called when somebody else turned out to be them.
    Person(&'a str, &'a str),
    /// The installation that owns the team while it is nobody.
    Installation,
}

impl Team {
    /// Whether the team has an owner at all. One that has none is owned by the first member whose join may own it.
    #[must_use]
    pub fn has_owner(&self) -> bool {
        !self.created_by.is_empty() || !self.owners.persons.is_empty()
    }

    /// Whether a person is an owner: they were made one, or the installation that owns the team is theirs for certain.
    #[must_use]
    pub fn is_owner_person(&self, person_id: &str) -> bool {
        let person_id = self.people.now(person_id);
        let ties = &self.people.ties;
        let is_theirs = || {
            let tie = self.owner().and_then(|owner| ties.get(owner));
            tie.is_some_and(|tie| tie.confirmed && self.people.now(&tie.person_id) == person_id)
        };
        self.is_named(person_id) || is_theirs()
    }

    /// Whether that person was made an owner.
    fn is_named(&self, person_id: &str) -> bool {
        self.owners
            .persons
            .keys()
            .any(|id| self.people.now(id) == person_id)
    }

    /// The person whom the installation that owns the team is, or goes by the label of; none while it waits.
    fn person_of_installation(&self) -> Option<&str> {
        self.owner().and_then(|owner| self.people.person_of(owner))
    }

    /// Whether the board says of a person that they own the team. It does of whoever only has the label of the installation that
    /// owns it as well, though nothing that they sign in with has the owner's place before somebody says that it is theirs.
    #[must_use]
    pub fn is_shown_as_owner(&self, person_id: &str) -> bool {
        let person_id = self.people.now(person_id);
        self.is_named(person_id) || self.person_of_installation() == Some(person_id)
    }

    /// Whether an installation has the owner's place: it is the one that owns the team, or an owner's for certain. Whether it is an
    /// active member is another question.
    #[must_use]
    pub fn is_owner_installation(&self, principal_ref: &str) -> bool {
        let tie = self.people.ties.get(principal_ref);
        self.owner() == Some(principal_ref)
            || tie.is_some_and(|tie| tie.confirmed && self.is_owner_person(&tie.person_id))
    }

    /// The installation that owns the team, when nobody and nothing beside it has an owner's place.
    #[must_use]
    pub fn only_owner(&self) -> Option<&str> {
        let owner = self.owner().filter(|_| self.owners.persons.is_empty())?;
        let mut others = self.members.keys().filter(|of| *of != owner);
        (!others.any(|of| self.active(of) && self.is_owner_installation(of))).then_some(owner)
    }

    /// Whether somebody can do what an owner does now: with an installation that is an active member, or signed in to the app.
    pub(crate) fn can_act(&self, person_id: &str) -> bool {
        self.has_account(person_id) && !self.is_removed(person_id)
            || self.confirmed_installations(person_id).next().is_some()
    }

    /// Whether anybody but that one is an owner who can act.
    fn is_another_left(&self, but: Whom<'_>) -> bool {
        let but = match but {
            Whom::Person(person_id, _) => Some(self.people.now(person_id)),
            Whom::Installation => None,
        };
        let person = self.person_of_installation();
        let by_installation = self.owner().is_some_and(|owner| self.active(owner))
            && if person.is_some() {
                person != but
            } else {
                but.is_some()
            };
        let theirs = person.filter(|person_id| self.is_owner_person(person_id));
        let mut persons = self
            .owners
            .persons
            .keys()
            .map(|id| self.people.now(id))
            .chain(theirs);
        by_installation || persons.any(|id| Some(id) != but && self.can_act(id))
    }

    /// Finds the installation of an owner that stands in for the one that owned the team, where none owns it by itself: anew
    /// whenever somebody comes or goes, or is somebody else than was thought.
    pub(crate) fn finds_stand_in(&mut self) {
        if !self.owners.stands_in {
            return;
        }
        let mut theirs = self.people.ties.iter().filter(|(principal_ref, tie)| {
            tie.confirmed && self.active(principal_ref) && self.is_named(self.people.now(&tie.person_id))
        });
        let found = theirs.next().map(|(principal_ref, _)| principal_ref.clone());
        self.created_by = found.unwrap_or_else(|| NOBODYS.to_owned());
    }

    /// Whether the team would be left with nobody who can act for it when that installation is somebody else's than the person's
    /// whose it was, and who loses with it the accounts that came by it.
    pub(crate) fn is_last_without(&self, person_id: &str, principal_ref: &str) -> bool {
        let person_id = self.people.now(person_id);
        let mut installations = self.confirmed_installations(person_id);
        let gone = self.accounts_with(principal_ref);
        let mut accounts = self.access.accounts.iter();
        let is_left = accounts.any(|(hash, account)| {
            self.people.now(&account.person_id) == person_id && gone.iter().all(|(of, _)| of != hash)
        });
        self.is_owner_person(person_id)
            && !is_left
            && !installations.any(|of| of != principal_ref)
            && !self.is_another_left(Whom::Person(person_id, ""))
    }

    /// An installation that was put out, or left, is in the team again. Whoever holds it may be anybody by now, and its person
    /// may be an owner now or later, so it is theirs for certain once they sign in from it, or an owner says so, where they can
    /// do without it until then.
    pub(crate) fn comes_back(&mut self, principal_ref: &str) {
        let tie = self.people.ties.get(principal_ref).filter(|tie| tie.confirmed);
        let is_in_doubt = tie.is_some_and(|tie| {
            self.owner() != Some(principal_ref) && !self.active(principal_ref) && self.can_act(&tie.person_id)
        });
        if is_in_doubt && let Some(tie) = self.people.ties.get_mut(principal_ref) {
            tie.confirmed = false;
        }
    }

    /// Keeps what was said of an owner, for the others and for whom it is about.
    fn tell_of(&mut self, (person_id, label): (&str, &str), is: bool, by: &Word, at: Timestamp) {
        let nth = self.owners.count + 1;
        self.owners.count = nth;
        let told = Told {
            nth,
            person_id: person_id.to_owned(),
            label: label.to_owned(),
            is,
            by: by.clone(),
            at,
        };
        let people = &self.people;
        let is_of_them =
            |had: &Told| people.now(&had.person_id) == people.now(person_id) && had.label == label;
        self.owners.told.retain(|had| !is_of_them(had));
        self.owners.told.push(told);
        let over = self.owners.told.len().saturating_sub(MOST_TOLD);
        self.owners.told.drain(..over);
    }

    /// Makes a person an owner, or takes that away from them or from the installation that is nobody yet.
    pub(crate) fn set_owner(&mut self, whom: Whom<'_>, is: bool, by: &Word, at: Timestamp) {
        match whom {
            Whom::Person(person_id, called) => {
                let person_id = self.people.now(person_id).to_owned();
                // Whoever was one by the installation that owns the team is one by themselves from now on: that is no news.
                let was_one = self.is_owner_person(&person_id);
                if is {
                    if !was_one {
                        // What was said before they were one is not for them.
                        self.owners.seen.insert(person_id.clone(), self.owners.count);
                    }
                    if !self.is_named(&person_id) {
                        // Whoever owns it by the installation that made it has done so since then.
                        let had = self.is_owner_person(&person_id).then(|| self.installation_from());
                        let since = had.flatten().unwrap_or(Since { at, by: by.clone() });
                        self.owners.persons.insert(person_id.clone(), since);
                    }
                } else {
                    let people = &self.people;
                    self.owners.persons.retain(|id, _| people.now(id) != person_id);
                    if self.person_of_installation() == Some(person_id.as_str()) {
                        self.leaves_installation();
                    }
                }
                if !(is && was_one && *by == Word::default()) {
                    self.tell_of((&person_id, called), is, by, at);
                }
            }
            Whom::Installation => {
                let label = self
                    .owner()
                    .map(|owner| self.label(owner))
                    .unwrap_or_default()
                    .to_owned();
                self.leaves_installation();
                self.tell_of(("", &label), false, by, at);
            }
        }
        // Whoever stands in may be no owner any more, and whoever is one now may be the first with an installation.
        self.finds_stand_in();
    }

    /// When the installation that owns the team has left, and an owner has another one in the team, that one stands in for a server
    /// from before this, and whose it was is an owner still. One that is nobody's for certain stays what it is.
    pub(crate) fn has_left(&mut self, at: Timestamp) {
        let Some(owner) = self
            .owner()
            .filter(|owner| !self.active(owner))
            .map(str::to_owned)
        else {
            return;
        };
        let is_theirs = self.people.ties.get(&owner).is_some_and(|tie| tie.confirmed);
        let is_another = |of: &String| self.active(of) && self.is_owner_installation(of);
        if is_theirs && self.members.keys().any(is_another) {
            self.puts_out(&owner, at);
        }
    }

    /// The installation that owns the team owns it no more.
    fn leaves_installation(&mut self) {
        self.owners.installation = None;
        self.owners.stands_in = !self.owners.persons.is_empty();
        self.created_by.clear();
        self.finds_stand_in();
    }

    /// The team is handed to an installation: by an owner, whose place it takes and beside whom the others stay, or by whoever
    /// runs the server, and then it is the only one. Without a word it is the first to join a team that had no owner, or a
    /// record from before there were several.
    pub(crate) fn hand_to(&mut self, principal_ref: &str, by: Option<&Word>, at: Timestamp) {
        if principal_ref.is_empty() {
            // Whoever runs the server took the team back: nobody who comes is told of what was before.
            self.created_by.clear();
            self.owners = Owners::default();
            return;
        }
        let had = self.person_of_installation().map(str::to_owned);
        let is_by_operator = by.is_none_or(|by| *by == Word::default());
        if is_by_operator {
            let mut were: Vec<String> = self
                .owners
                .persons
                .keys()
                .map(|id| self.people.now(id).to_owned())
                .collect();
            were.extend(had);
            were.sort();
            were.dedup();
            self.owners.persons.clear();
            self.takes_installation(principal_ref, by, at);
            for person_id in were {
                if by.is_some() && !self.is_shown_as_owner(&person_id) {
                    self.tell_of((&person_id, ""), false, &Word::default(), at);
                }
            }
        } else if let Some(by) = by {
            let from = self.people.now(&by.person_id).to_owned();
            // Whoever owned the team by the installation that gives way, and is not who hands it over, goes on as a person.
            if let Some(had) =
                had.filter(|had| *had != from && self.is_owner_person(had) && !self.is_named(had))
            {
                let since = self.installation_from().unwrap_or(Since {
                    at,
                    by: Word::default(),
                });
                self.owners.persons.insert(had, since);
            }
            let people = &self.people;
            self.owners
                .persons
                .retain(|id, _| from.is_empty() || people.now(id) != from);
            self.takes_installation(principal_ref, Some(by), at);
            if !from.is_empty() && !self.is_shown_as_owner(&from) {
                self.tell_of((&from, ""), false, by, at);
            }
        }
    }

    fn takes_installation(&mut self, principal_ref: &str, by: Option<&Word>, at: Timestamp) {
        let was_one = self.is_owner_installation(principal_ref);
        principal_ref.clone_into(&mut self.created_by);
        self.owners.stands_in = false;
        self.owners.installation = by.map(|by| Since { at, by: by.clone() });
        let Some(by) = by.filter(|_| !was_one) else {
            return;
        };
        let person = self
            .people
            .person_of(principal_ref)
            .unwrap_or_default()
            .to_owned();
        let label = if person.is_empty() {
            self.label(principal_ref).to_owned()
        } else {
            String::new()
        };
        if !person.is_empty() {
            self.owners.seen.insert(person.clone(), self.owners.count);
        }
        self.tell_of((&person, &label), true, by, at);
    }

    /// When an installation that owns the team is put out, by an owner whose own it is as well, the owner stays one.
    pub(crate) fn puts_out(&mut self, principal_ref: &str, at: Timestamp) {
        if self.owner() != Some(principal_ref) {
            return;
        }
        let person = self.person_of_installation().map(str::to_owned);
        let person = person.filter(|person_id| self.is_owner_person(person_id));
        if let Some(person_id) = person.filter(|person_id| !self.is_named(person_id)) {
            let since = self.installation_from().unwrap_or(Since {
                at,
                by: Word::default(),
            });
            self.owners.persons.insert(person_id, since);
        }
        if !self.owners.persons.is_empty() {
            self.leaves_installation();
        }
    }

    /// Since when the installation that owns the team is an owner, when nobody's word made it one: from the team's first day.
    fn since_the_start(&self) -> Option<Since> {
        let member = self.members.get(self.owner()?)?;
        (member.joined_at == self.created_at).then(|| Since {
            at: self.created_at,
            by: Word::default(),
        })
    }

    /// Whose word something is that somebody does.
    #[must_use]
    pub fn word_of(&self, maker: &Maker) -> Word {
        let person_id = self.person_of_maker(maker).unwrap_or_default().to_owned();
        let label = match maker {
            Maker::Installation(principal_ref) if person_id.is_empty() => {
                self.label(principal_ref).to_owned()
            }
            _ => String::new(),
        };
        Word { person_id, label }
    }

    fn word_said(&self, by: &Word) -> Value {
        if by.person_id.is_empty() {
            if by.label.is_empty() {
                Value::Null
            } else {
                json!({"name": by.label})
            }
        } else {
            json!({"person_id": self.people.now(&by.person_id), "name": self.person_name(&by.person_id)})
        }
    }

    /// Since when a person is an owner and by whose word, as far as that is known.
    pub(crate) fn owner_since(&self, person_id: &str) -> Value {
        let person_id = self.people.now(person_id);
        let mut named = self
            .owners
            .persons
            .iter()
            .filter(|(id, _)| self.people.now(id) == person_id);
        match named.next() {
            Some((_, since)) => self.since_said(since),
            None if self.person_of_installation() == Some(person_id) => self.installation_since(),
            None => Value::Null,
        }
    }

    /// Since when the installation that owns the team is an owner, as far as that is known.
    fn installation_from(&self) -> Option<Since> {
        let since = self.owners.installation.clone();
        since.or_else(|| self.since_the_start())
    }

    fn installation_since(&self) -> Value {
        self.installation_from()
            .map_or(Value::Null, |since| self.since_said(&since))
    }

    fn since_said(&self, since: &Since) -> Value {
        let mut said = json!({"at": since.at.rfc3339()});
        if since.at == self.created_at && since.by == Word::default() {
            said["made"] = json!(true);
        }
        let by = self.word_said(&since.by);
        if !by.is_null() {
            said["by"] = by;
        }
        said
    }

    /// The installation that owns the team while nobody has said whose it is.
    pub(crate) fn owner_that_waits(&self) -> Option<Value> {
        let owner = self
            .owner()
            .filter(|owner| self.people.person_of(owner).is_none())?;
        let mut said = json!({"principal_ref": owner, "human_label": self.label(owner)});
        let since = self.installation_since();
        if !since.is_null() {
            said["since"] = since;
        }
        Some(said)
    }

    /// What a person is told of the owners: what somebody else said of them, and to an owner of any other as well.
    pub(crate) fn told_of_owners(&self, person_id: &str) -> Vec<Value> {
        let person_id = self.people.now(person_id);
        let seen = self
            .owners
            .seen
            .iter()
            .filter(|(id, _)| self.people.now(id) == person_id);
        let seen = seen.map(|(_, nth)| *nth).max().unwrap_or(0);
        let is_owner = self.is_owner_person(person_id);
        let is_them = |id: &str| !id.is_empty() && self.people.now(id) == person_id;
        let told = self
            .owners
            .told
            .iter()
            .filter(|told| told.nth > seen && !is_them(&told.by.person_id));
        let told = told.filter(|told| is_owner || is_them(&told.person_id));
        told.map(|told| {
            let mut said = json!({"nth": told.nth, "is": told.is, "at": told.at.rfc3339()});
            // Whoever turned out to be somebody else is told of by what they were called.
            if told.person_id.is_empty() {
                said["waits"] = json!(true);
            }
            if told.label.is_empty() {
                said["person_id"] = json!(self.people.now(&told.person_id));
            }
            let name = if told.label.is_empty() {
                self.person_name(&told.person_id)
            } else {
                &told.label
            };
            said["name"] = json!(name);
            let by = self.word_said(&told.by);
            if !by.is_null() {
                said["by"] = by;
            }
            said
        })
        .collect()
    }

    /// The owners, by their names or labels, in the order of the names: what the operator is told of who was one.
    #[must_use]
    pub fn owner_names(&self) -> Vec<String> {
        let mut persons: Vec<&str> = self.owners.persons.keys().map(|id| self.people.now(id)).collect();
        persons.extend(self.person_of_installation());
        persons.sort_unstable();
        persons.dedup();
        let mut names: Vec<String> = persons
            .into_iter()
            .map(|id| self.person_name(id).to_owned())
            .collect();
        if let Some(owner) = self
            .owner()
            .filter(|owner| self.people.person_of(owner).is_none())
        {
            names.push(self.label(owner).to_owned());
        }
        names.sort();
        names
    }
}

/// Whom somebody asks to make an owner, or to be none any more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The person, or for one that is nobody yet the installation that owns the team.
    pub person_id: String,
    /// The installation, when no person is named.
    pub principal_ref: String,
    /// Whether they are an owner from now on.
    pub owner: bool,
}

impl Asked {
    /// Reads whom a request names, and whether they are an owner from now on.
    ///
    /// # Errors
    /// `invalid_input` when it names nobody, or a person and an installation, or does not say which.
    pub fn read(document: &Document) -> Result<Self, Error> {
        let (person_id, principal_ref) = match Parted::read(document)? {
            Parted::Person(person_id) => (person_id, String::new()),
            Parted::Installation(principal_ref) => (String::new(), principal_ref),
        };
        let owner = document
            .named_boolean("owner")?
            .ok_or_else(|| Error::required("owner"))?;
        Ok(Self {
            person_id,
            principal_ref,
            owner,
        })
    }
}

/// Makes a person an owner of the team, or takes that away: from another without asking them, or from whoever asks. The caller has
/// made sure that an owner asks.
///
/// # Errors
/// `invalid_input` when it is nobody of the team; `conflict` for somebody who cannot be one yet (`not_known_yet`) and for the last
/// owner who can act (`last_owner`).
pub fn set(
    state: &mut State,
    team_ref: &str,
    by: &Maker,
    asked: &Asked,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let team = state.teams.get(team_ref).ok_or_else(Error::not_member)?;
    let word = team.word_of(by);
    if asked.person_id.is_empty() {
        let waits = team
            .owner()
            .filter(|owner| team.people.person_of(owner).is_none());
        let is_it = waits == Some(asked.principal_ref.as_str());
        if asked.owner && !is_it || !team.members.contains_key(&asked.principal_ref) {
            return Err(Error::refused_value("person_id", "a person of the team"));
        }
        let is_over = is_it && !asked.owner;
        if is_over && !team.is_another_left(Whom::Installation) {
            return Err(last_owner());
        }
        let result = json!({
            "team_ref": team_ref, "principal_ref": asked.principal_ref, "name": team.label(&asked.principal_ref),
            "owner": asked.owner, "changed": is_over,
        });
        let event = is_over.then(|| Event::TeamOwnerSet {
            team_ref: team_ref.to_owned(),
            person_id: String::new(),
            called: String::new(),
            is: false,
            by: word,
        });
        return Ok(crate::access::outcome(
            state,
            event.into_iter().collect(),
            result,
            now,
        ));
    }
    if !team.people.persons.contains_key(&asked.person_id) {
        return Err(Error::refused_value("person_id", "a person of the team"));
    }
    let person_id = team.people.now(&asked.person_id).to_owned();
    let is_one = if asked.owner {
        // Whose computer owns the team by its label alone is one as far as they can be, and stays it.
        team.is_owner_person(&person_id) || team.is_shown_as_owner(&person_id) && !team.can_act(&person_id)
    } else {
        team.is_shown_as_owner(&person_id)
    };
    let changed = is_one != asked.owner;
    if changed && asked.owner {
        if team.people.persons[&person_id].gateway.is_some() {
            return Err(Error::refused_value(
                "person_id",
                "a person: that one is a gateway",
            ));
        }
        if team.is_removed(&person_id) || team.people.persons[&person_id].waits || !team.can_act(&person_id) {
            return Err(Error::conflict(
                "an owner is somebody who is signed in to the board, or has a computer that is theirs for certain, and whose name is confirmed",
                "not_known_yet",
            ));
        }
    } else if changed && !team.is_another_left(Whom::Person(&person_id, "")) {
        return Err(last_owner());
    }
    let result = json!({
        "team_ref": team_ref, "person_id": person_id, "name": team.person_name(&person_id), "owner": asked.owner,
        "changed": changed,
    });
    let event = changed.then(|| Event::TeamOwnerSet {
        team_ref: team_ref.to_owned(),
        person_id,
        called: String::new(),
        is: asked.owner,
        by: word,
    });
    Ok(crate::access::outcome(
        state,
        event.into_iter().collect(),
        result,
        now,
    ))
}

pub(crate) fn last_owner() -> Error {
    Error::conflict(
        "a team keeps at least one owner: make somebody else one first",
        "last_owner",
    )
}
