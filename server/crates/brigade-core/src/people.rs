//! The people of a team, once its board is on the server: who each installation of a member is (the contract's
//! section 3e).
//!
//! An installation is what the rest of the contract calls a principal. A person has an id that never changes, a
//! name, and the labels it goes by or went by. A **tie** is the server's word that an installation is a person. The
//! rules are these:
//!
//! - The server makes the persons at the team's first push, one for each different label, and ties each to the
//!   installations that have its label at that moment, unless a member who left had the label too.
//! - From then on a label ties an installation only when nobody has it or ever had it. Any other waits for the
//!   team's owner, and from the time it joined a change that carries the label alone is nobody's in particular.
//! - In a team that came from another backend a label ties nobody but the owner's own installation, until the owner
//!   says that the move is done.
//! - What a tied installation's label did before that installation joined waits for the owner too.
//!
//! A gateway that the server runs is no person. The team has an **entry** for each kind of it, among the persons because the board
//! names it in the same places, and what makes it one is its id, which the server computes from the team and the kind
//! ([`id_of_gateway`]). The server makes the entry and ties the installation that it runs to it, whatever that was before
//! ([`gateways`]). No label, file, sign-in or word of an owner makes anybody a gateway, or a gateway anybody.
//!
//! What everyone may read, a person's name, labels and whom it turned out to be, the server writes into the board as
//! change files under `people/`. Any member's machine can write such a file, so what a file says never changes a
//! tie, nor the name or the labels of a person who has one, and the server writes its own word over it. While a team
//! is moving in, the persons that only its files know are taken over as names, for the owner to confirm. Whom a file
//! says a person turned out to be is kept as a claim, which the owner is shown and nothing goes by.
//!
//! Each function here reads the team as it stands and hands back the events that make it another, the files among
//! them. Nothing is changed until those are applied.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::change::{Change as Read, MAX_SEQ, VERSION, clean_label, valid_id};
use brigade_board::elsewhere::{MAX_TOOLS_OF_PERSON, nth_there, numbered_there, tool_name, with_behind};
use brigade_board::people as board;
use brigade_board::text::{carries_credential, line, without_case};
use brigade_board::time::Instant;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::access::{Account, Ground, Invited, Maker};
use crate::board::Change;
use crate::error::Error;
use crate::hash::{Entropy, hex, sha256_hex};
use crate::json::Document;
use crate::owners::Word;
use crate::record::Event;
use crate::state::Team;
use crate::time::Timestamp;

/// The most persons a team has, which is what a reader of the board takes.
pub const MAX_PEOPLE: usize = board::MAX_PEOPLE;

/// The most persons there are before a label or a file that only the board carries makes no more: the rest is kept for the
/// installations.
pub const MOST_FROM_THE_BOARD: usize = MAX_PEOPLE / 2;

/// The most lines the owner is shown at once. What the whole list confirms comes first, and what is left out comes
/// when those are confirmed.
pub const MAX_LINES: usize = 2 * MAX_PEOPLE;

/// How long an owner is told that the server set a gateway apart from somebody: 30 days.
const APART_TOLD_SECONDS: i64 = 30 * 24 * 60 * 60;

/// How much of an installation's reference is its name when it has no label, as the roster shows it.
const SHORT_REFERENCE: usize = 8;

/// A label a person goes by or went by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    /// The label, cleaned as the board's readers clean it.
    pub label: String,
    /// From when a change that carries the label alone is the person's; absent for always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Timestamp>,
    /// From when it is nobody's in particular.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_from: Option<Timestamp>,
    /// The time of the first change on the board that carries the label alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<Timestamp>,
    /// Whether the person was shown by it, and did not wait for the owner then, before they took another: they may be
    /// again, whoever else goes by it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
}

/// The most names a person had before that are kept.
const MOST_FORMER_NAMES: usize = 32;

/// The name that somebody of the team gave a person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Called {
    /// The name.
    pub name: String,
    /// Who gave it, by the person's id; empty for an installation that nobody has said the person of.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// When.
    pub at: Timestamp,
}

/// What a gateway of the server's own carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Carries {
    Email,
    Slack,
    MsTeams,
}

impl Carries {
    /// Every kind there is.
    pub const ALL: [Self; 3] = [Self::Email, Self::Slack, Self::MsTeams];

    /// As a file of the board and an answer say it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Email => "email",
            Self::Slack => "slack",
            Self::MsTeams => "msteams",
        }
    }

    /// What the board shows for it where nobody gave it a name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Email => "Email",
            Self::Slack => "Slack",
            Self::MsTeams => "Microsoft Teams",
        }
    }

    /// What the page People says of it where nobody described it.
    #[must_use]
    pub fn says(self) -> &'static str {
        match self {
            Self::Email => "A gateway, not a person: carries email between people and sessions",
            Self::Slack => "A gateway, not a person: carries Slack messages between people and sessions",
            Self::MsTeams => "A gateway, not a person: carries Teams messages between people and sessions",
        }
    }
}

/// What the entry of a gateway has beside a person's fields. That it is one says its id alone ([`id_of_gateway`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gateway {
    /// What it carries.
    pub carries: Carries,
    /// The words that stood on the board for it when the server last said so: a later server may have others, and writes them then.
    pub says: String,
    /// Whether the server has no such gateway for the team any more. What was written while it was there keeps its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended: bool,
    /// The installations that it is or was, by the server's own word. Any other one there is somebody's.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub own: BTreeSet<String>,
    /// Who was one with it by mistake until the server set the two apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apart: Option<Apart>,
}

/// What the server says of its gateways in one team, by their installations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gateways {
    /// Those that run.
    pub running: BTreeMap<String, Carries>,
    /// Those that it had, whether they run or not.
    pub had: BTreeMap<String, Carries>,
    /// Whether these are all there are: where the team had another, that one is no more.
    pub all: bool,
}

impl Gateways {
    /// Whether it says anything of the gateway of that kind.
    fn is_of(&self, carries: Carries) -> bool {
        self.all || self.running.values().any(|of| *of == carries)
    }
}

impl Gateway {
    fn new(carries: Carries, ended: bool) -> Self {
        Self {
            carries,
            says: carries.says().to_owned(),
            ended,
            own: BTreeSet::new(),
            apart: None,
        }
    }
}

/// That the server set a gateway apart from people whom an owner had joined with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Apart {
    /// Who stands alone again.
    pub persons: Vec<String>,
    /// When.
    pub at: Timestamp,
}

impl Apart {
    /// Whether an owner is still told of it.
    fn is_news(&self, now: Timestamp) -> bool {
        now < self.at.plus_seconds(APART_TOLD_SECONDS)
    }
}

/// A person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// The name of a person that nobody gave another: the label they joined with last, or what an invitation says.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The name that is shown in its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub called: Option<Called>,
    /// The names they had before that are no label of theirs, the last one last: nobody else is given one of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was_called: Vec<String>,
    /// The names that nobody has confirmed as theirs: those that only files of a team that moved in say they had, which any
    /// member can write, and those that an installation waits with while nothing else of them means them any more. Whoever
    /// comes with one waits for the owner, and it keeps nobody from the name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was_read: Vec<String>,
    /// The labels, the first one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
    /// The person this one turned out to be.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub into: String,
    /// The person this one may turn out to be, which waits for the owner: whom a file of a team that moved in says it
    /// is, who goes by the label of an installation that signed in before the owner said whose it is, or whose account
    /// signed in from the one installation that this one was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// Whether the owner has not said who they are: they signed in from an installation that waited for that, or came by
    /// an invitation in a colleague's name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// Whether the owner has said of them that they are somebody of their own: they wait no more for a name of theirs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub known: bool,
    /// Whom the owner is asked of somebody who waits: they stay the question when they go by another name later.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub asked: BTreeSet<String>,
    /// Who they are in other tools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<board::PersonElsewhere>,
    /// Whether they are known from there alone: they can be given work, and nobody has let them in yet. It ends with the
    /// first installation or account that is theirs, whichever way that comes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_here: bool,
    /// The name in their last file on the board, where something behind it tells them from others of that name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub apart: String,
    /// What they or an owner wrote of what they do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<Called>,
    /// What the entry of a gateway has, and no person: it is on none but those that [`id_of_gateway`] names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<Gateway>,
    /// The number of the last file of the person on the board.
    pub sequence: i64,
    /// The number of the last file that a team moving in brought for the person.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub brought: i64,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(number: &i64) -> bool {
    *number == 0
}

/// That an installation is a person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tie {
    /// The person's id.
    pub person_id: String,
    /// Whether the team's owner said so, or a sign-in did. A tie that only a label made is not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

/// The people of a team.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct People {
    /// Whether the persons were made. A server that ended while it made them makes the rest at its next start.
    pub made: bool,
    /// Every person, by id.
    pub persons: BTreeMap<String, Person>,
    /// The ties, by installation.
    pub ties: BTreeMap<String, Tie>,
    /// What each installation that waits for the owner writes in place of a person's id. Nobody on the board has it until
    /// the installation is somebody, and from then on it leads to them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub waiting: BTreeMap<String, String>,
    /// The number of the last file the board has under an id that is no person yet: a person made with that id goes on
    /// from there, or the file would be read for the server's word.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numbers: BTreeMap<String, i64>,
}

impl Label {
    fn is(&self, key: &str) -> bool {
        without_case(&self.label) == key
    }
}

impl Person {
    fn label(&self, key: &str) -> Option<&Label> {
        self.labels.iter().find(|label| label.is(key))
    }

    /// Keeps a name that is theirs no more, the last one last.
    fn had(&mut self, name: String) {
        self.was_called
            .retain(|had| without_case(had) != without_case(&name));
        if self.was_called.len() >= MOST_FORMER_NAMES {
            self.was_called.remove(0);
        }
        self.was_called.push(name);
    }

    /// The name to show: what somebody gave them, or their label.
    #[must_use]
    pub fn shown_name(&self) -> &str {
        self.given_name().unwrap_or(&self.name)
    }

    /// The name that somebody gave them.
    fn given_name(&self) -> Option<&str> {
        self.called.as_ref().map(|called| called.name.as_str())
    }

    /// What the page People says of them: what somebody wrote, or what a gateway is.
    #[must_use]
    pub fn shown_says(&self) -> &str {
        let written = self.says.as_ref().map(|says| says.name.as_str());
        let gateway = self.gateway.as_ref().filter(|gateway| !gateway.ended);
        let of_gateway = || gateway.map(|gateway| gateway.says.as_str());
        written.or_else(of_gateway).unwrap_or_default()
    }

    /// Whether they were led to that entry for good: an owner said that they were the gateway, or it is an id that the gateway wrote
    /// with. Whoever an owner joined with it on an older server has no such mark, and nothing else makes one.
    fn is_handed_to(&self, entry: &str) -> bool {
        self.into == entry && self.said == entry
    }

    /// The person as its file states it, and as every reader of a board reads that back.
    fn shown(&self) -> board::Person {
        board::Person {
            id: String::new(),
            name: self.shown_name().to_owned(),
            named: self.called.as_ref().map(|called| board::Named {
                label: self.name.clone(),
                by_id: called.by.clone(),
                at: Some(instant(called.at)),
            }),
            labels: self
                .labels
                .iter()
                .map(|label| board::PersonLabel {
                    label: label.label.clone(),
                    from: label.from.map(instant),
                    shared_from: label.shared_from.map(instant),
                })
                .collect(),
            into: self.into.clone(),
            waits: self.waits,
            elsewhere: self.elsewhere.clone(),
            not_here: self.not_here,
            says: self
                .says
                .as_ref()
                .map(|says| says.name.clone())
                .unwrap_or_default(),
            gateway: self.gateway.as_ref().map(|gateway| board::Gateway {
                kind: gateway.carries.as_str().to_owned(),
                name: self.name.clone(),
                says: gateway.says.clone(),
                ended: gateway.ended,
            }),
        }
    }

    /// Takes in who somebody is in another tool, once each.
    fn is_also(&mut self, elsewhere: Vec<board::PersonElsewhere>) {
        for mut one in elsewhere {
            let had = self.elsewhere.iter().position(|had| had.is(&one.tool, &one.id));
            if let Some(at) = had {
                // The number that they got here, which the tool knows nothing of.
                if one.name.is_empty() && nth_there(&one.tool, &self.elsewhere[at].name).is_some() {
                    one.name.clone_from(&self.elsewhere[at].name);
                }
                self.elsewhere[at] = one;
            } else if self.elsewhere.len() < MAX_TOOLS_OF_PERSON {
                self.elsewhere.push(one);
            }
        }
    }

    /// The owner has said who they are.
    fn settled(&mut self) {
        self.said.clear();
        self.asked.clear();
        self.waits = false;
    }

    /// Whether they have the name, or had it on this server, as a label or not.
    fn has_had(&self, name: &str) -> bool {
        let key = without_case(name);
        let shown = [self.given_name().unwrap_or(&self.name), &self.name];
        let mut names = shown
            .into_iter()
            .chain(self.was_called.iter().map(String::as_str));
        names.any(|had| without_case(had) == key) || self.label(&key).is_some()
    }

    /// The same, or as a file says.
    fn is_theirs(&self, name: &str) -> bool {
        self.has_had(name)
            || self
                .was_read
                .iter()
                .any(|had| without_case(had) == without_case(name))
    }
}

impl People {
    /// Whether there is nothing in it, as in a team whose board is not on the server.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Who the person of that id is by now.
    #[must_use]
    pub fn now<'a>(&'a self, id: &'a str) -> &'a str {
        let mut at = id;
        for _ in 0..self.persons.len() {
            match self.persons.get(at) {
                Some(person) if self.persons.contains_key(&person.into) => at = &person.into,
                _ => return at,
            }
        }
        id
    }

    /// The person, and everybody who turned out to be them.
    fn all_of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Person> {
        let theirs =
            move |of: &String, person: &Person| of == id || !person.into.is_empty() && self.now(of) == id;
        let persons = self.persons.iter().filter(move |(of, person)| theirs(of, person));
        persons.map(|(_, person)| person)
    }

    /// What stands in place of the label for one who was given a name, without case: the name, and the name with a label
    /// beside it, as a line has it that says whose word something is. It is so with each label they have, and with those of
    /// everybody who turned out to be them: they may go by any of them again.
    fn given_keys(&self, id: &str) -> Vec<String> {
        let given = self.persons.get(id).and_then(Person::given_name);
        given.map(|given| self.keys_as(id, given)).unwrap_or_default()
    }

    /// The same for a name that they may be given.
    fn keys_as(&self, id: &str, name: &str) -> Vec<String> {
        self.keys_of(id, &[name])
    }

    /// The same for several names, by one walk over everybody.
    fn keys_of(&self, id: &str, names: &[&str]) -> Vec<String> {
        if names.is_empty() {
            return Vec::new();
        }
        let labels = self.all_of(id).flat_map(|person| {
            let labels = person.labels.iter().map(|label| &label.label);
            labels.chain([&person.name])
        });
        let labels: BTreeSet<&String> = labels.collect();
        let shown = names.iter().flat_map(|name| {
            let whole = labels.iter().map(|label| shown_whole(name, label));
            whole.chain([(*name).to_owned()]).collect::<Vec<_>>()
        });
        shown.map(|shown| without_case(&clean_label(&shown))).collect()
    }

    /// The names of the person that are no label of theirs, or were none, without case: an invitation gives one, and so does
    /// a colleague. The board's app shows a name that is an address by what is before its at sign, and one that a colleague
    /// gave with a label beside it.
    fn name_keys(&self, id: &str) -> Vec<String> {
        let Some(person) = self.persons.get(id) else {
            return Vec::new();
        };
        let names = [&person.name]
            .into_iter()
            .map(String::as_str)
            .chain(person.given_name())
            .chain(person.was_called.iter().map(String::as_str))
            .chain(person.was_read.iter().map(String::as_str));
        let had = names
            .flat_map(|name| [Some(without_case(name)), short_key(name)])
            .flatten();
        let was: Vec<&str> = person
            .was_called
            .iter()
            .chain(&person.was_read)
            .map(String::as_str)
            .collect();
        had.chain(self.keys_of(self.now(id), &was)).collect()
    }

    /// Whether that is one of them.
    fn is_name_key(&self, id: &str, key: &str) -> bool {
        let Some(person) = self.persons.get(id) else {
            return false;
        };
        let names = [person.name.as_str()].into_iter().chain(person.given_name());
        let had = person
            .was_called
            .iter()
            .chain(&person.was_read)
            .map(String::as_str);
        let mut all = names.chain(had.clone());
        if all.any(|name| without_case(name) == key || short_key(name).is_some_and(|short| short == key)) {
            return true;
        }
        // Only a name with a label beside it takes everybody who turned out to be them.
        let of_whole = |name: &&str| key.starts_with(&format!("{} (", without_case(name)));
        let whole: Vec<&str> = had.filter(of_whole).collect();
        self.keys_of(self.now(id), &whole).iter().any(|had| had == key)
    }

    /// Whether the person is shown so, goes by it or has it as a label, without case.
    fn reads_as(&self, id: &str, key: &str) -> bool {
        let person = &self.persons[id];
        without_case(&person.name) == key
            || person.label(key).is_some()
            || self.given_keys(id).iter().any(|had| had == key)
    }

    /// The label that a person goes by now, which is their name for one who was given none.
    #[must_use]
    pub fn label_of(&self, id: &str) -> &str {
        self.persons.get(self.now(id)).map_or("", |person| &person.name)
    }

    /// The person an installation is, when it is tied to one.
    #[must_use]
    pub fn person_of(&self, principal_ref: &str) -> Option<&str> {
        self.ties.get(principal_ref).map(|tie| self.now(&tie.person_id))
    }

    /// What an installation that waits for the owner writes in place of a person's id.
    #[must_use]
    pub fn waiting_id_of(&self, principal_ref: &str) -> Option<&str> {
        self.waiting.get(principal_ref).map(String::as_str)
    }

    fn is_waiting_id(&self, id: &str) -> bool {
        self.waiting.values().any(|waiting| waiting == id)
    }
}

/// What the board's app shows of a label that is an address, without case: what is before its first at sign.
fn short_key(label: &str) -> Option<String> {
    let (short, _) = label.split_once('@')?;
    Some(without_case(&clean_label(short))).filter(|short| !short.is_empty())
}

/// Whether a name is that without case, or an address of which the app makes that.
fn reads_as(name: &str, short: &str) -> bool {
    without_case(name) == short || short_key(name).is_some_and(|key| key == short)
}

/// A given name with the label beside it.
fn shown_whole(name: &str, label: &str) -> String {
    format!("{name} ({label})")
}

/// The time as a board's change has it.
#[must_use]
pub fn instant(at: Timestamp) -> Instant {
    Instant {
        seconds: at.0.div_euclid(1_000_000_000),
        nanos: u32::try_from(at.0.rem_euclid(1_000_000_000)).unwrap_or(0),
    }
}

fn timestamp(at: Instant) -> Timestamp {
    Timestamp(
        at.seconds
            .saturating_mul(1_000_000_000)
            .saturating_add(i64::from(at.nanos)),
    )
}

fn random_id(entropy: &mut dyn Entropy) -> String {
    let mut random = [0; 8];
    entropy.fill(&mut random);
    hex(&random)
}

/// The id of the person a label stands for. It is made from the label, so half a board, another server and a second
/// making all give the same person.
#[must_use]
pub fn id_of_label(team_ref: &str, label: &str) -> String {
    let mut id = sha256_hex(&format!("brigade person\n{team_ref}\n{}", without_case(label)));
    id.truncate(16);
    id
}

/// The id of the entry that a team has for its gateway of that kind. The server makes the entry, and nothing else says of
/// anybody that they are a gateway: whoever has this id is one, and nobody else ever is.
#[must_use]
pub fn id_of_gateway(team_ref: &str, carries: Carries) -> String {
    let mut id = sha256_hex(&format!("brigade gateway\n{team_ref}\n{}", carries.as_str()));
    id.truncate(16);
    id
}

/// What the gateway carries whose entry that id is, and nothing for a person's.
#[must_use]
pub fn gateway_of(team_ref: &str, id: &str) -> Option<Carries> {
    let mut all = Carries::ALL.into_iter();
    all.find(|carries| id_of_gateway(team_ref, *carries) == id)
}

/// Whether somebody is a gateway by now.
#[must_use]
pub fn is_gateway(team: &Team, person_id: &str) -> bool {
    gateway_of(&team.team_ref, team.people.now(person_id)).is_some()
}

/// What an owner is told who takes a gateway for a person.
pub(crate) fn is_a_gateway() -> Error {
    Error::conflict(
        "this is a gateway of the server and no person: it can be joined with nobody, be parted from nothing, be no owner and be invited by nobody",
        "is_a_gateway",
    )
}

/// What changes of a board say of people: the labels they carry with no id beside them, and the persons' files.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    /// By the label without case: the label, and the time of the first change that carries it.
    labels: BTreeMap<String, (String, Timestamp)>,
    /// The last file of each person, with its number.
    people: BTreeMap<String, (i64, Option<board::Person>)>,
    /// The names that the files of each person show, by the number of the file: only its last one says the name of now.
    names: BTreeMap<String, BTreeMap<i64, String>>,
}

impl Seen {
    /// Reads one more change. One that no reader of a board takes says nothing.
    pub fn take(&mut self, change: &Change) {
        let mut parts = change.path.split('/');
        let (id, name) = match (parts.next(), parts.next(), parts.next()) {
            (Some("lists" | "roadmap"), Some(name), None) => ("", name),
            (Some("items" | "people"), Some(id), Some(name)) if valid_id(id) => (id, name),
            _ => return,
        };
        let Some(read) = Read::read(id, name, change.content.as_bytes()) else {
            return;
        };
        if change.path.starts_with("people/") {
            // A name that somebody waited with was nobody's word that it is theirs.
            if let Some(person) = read.person.as_ref().filter(|person| !person.waits) {
                let names = self.names.entry(id.to_owned()).or_default();
                names.insert(read.seq, person.name.clone());
            }
            let last = self.people.entry(id.to_owned()).or_default();
            if read.seq >= last.0 {
                let person = read.person.map(|person| *person).or_else(|| last.1.take());
                *last = (read.seq, person);
            }
            return;
        }
        // Whoever wrote in another tool is nobody of the team by that, and neither is whom such a change names.
        if read.theirs.is_some() {
            return;
        }
        let at = timestamp(read.at);
        if read.by_id.is_empty() {
            self.label(&read.by, at);
        }
        if let Some(set) = &read.set
            && set.assignee_id.is_none()
        {
            self.label(set.assignee.as_deref().unwrap_or_default(), at);
        }
    }

    fn label(&mut self, label: &str, at: Timestamp) {
        if !label.is_empty() {
            let had = self.labels.entry(without_case(label));
            let had = had.or_insert_with(|| (label.to_owned(), at));
            had.1 = had.1.min(at);
        }
    }
}

/// An installation as the rules read it.
struct Installation {
    label: String,
    key: String,
    joined_at: Timestamp,
    active: bool,
}

/// An installation that joined, joined again under another label, or registered a session.
#[derive(Clone, Copy, Debug)]
pub struct Arrival<'a> {
    /// The installation.
    pub principal_ref: &'a str,
    /// The label its membership has from now on, "" for none.
    pub label: &'a str,
    /// Whether its own request gave it that label now.
    pub relabelled: bool,
    /// Whether it is the owner's.
    pub owner: bool,
}

/// The team's people while a request changes them.
struct Work<'a> {
    team: &'a Team,
    installations: BTreeMap<String, Installation>,
    people: People,
    /// The ids of the team's gateways, whether they have an entry or not. No name and no label leads to one of them.
    entries: [(String, Carries); 3],
    /// The persons that have a label themselves, those that turned out to be another included, by the label without
    /// case. A full board has thousands of labels, and a push may carry as many.
    holders: BTreeMap<String, BTreeSet<String>>,
    /// The persons that the board's app shows by what is before the at sign of a label of theirs, by that without case.
    short: BTreeMap<String, BTreeSet<String>>,
    /// The persons that may have a name with no label to it, or had one, by that without case: [`People::name_keys`] says
    /// which of them do.
    names: BTreeMap<String, BTreeSet<String>>,
    /// What the board has of each person: a person that is another than here has a file to be written.
    written: BTreeMap<String, board::Person>,
    /// The persons whose file is written again though nothing of it changed: the board may have another word.
    again: BTreeSet<String>,
    /// The ids that somebody waits with and under which a file on the board says who they are, with its number: only the
    /// owner says that.
    forged: BTreeMap<String, i64>,
    /// Whether a person more has room past the most that a team has: a gateway, and whoever it is set apart from, always has.
    is_beyond: bool,
    /// Whose an account is, and whether a person is an owner, where setting somebody apart from a gateway has changed it already: two
    /// gateways that were joined with each other are taken apart one after the other.
    moved: BTreeMap<String, String>,
    owning: BTreeMap<String, bool>,
    now: Timestamp,
}

impl<'a> Work<'a> {
    fn new(team: &'a Team, now: Timestamp) -> Self {
        let installations = team
            .members
            .iter()
            .map(|(principal_ref, member)| {
                let installation = Installation::new(&member.human_label, member.joined_at, member.active);
                (principal_ref.clone(), installation)
            })
            .collect();
        let entries = Carries::ALL.map(|carries| (id_of_gateway(&team.team_ref, carries), carries));
        let persons = &team.people.persons;
        let mut holders: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut short: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (id, person) in persons {
            for label in &person.labels {
                if let Some(key) = short_key(&label.label) {
                    short.entry(key).or_default().insert(id.clone());
                }
                let key = without_case(&label.label);
                holders.entry(key).or_default().insert(id.clone());
            }
            // Whoever arrives with a name that was given to somebody waits for the owner, as with a label of theirs.
            let given = team.people.given_keys(id);
            for key in given
                .into_iter()
                .filter(|_| !entries.iter().any(|(of, _)| of == id))
            {
                holders.entry(key).or_default().insert(id.clone());
            }
        }
        let mut work = Self {
            entries,
            holders,
            short,
            names: BTreeMap::new(),
            team,
            installations,
            people: team.people.clone(),
            written: persons
                .iter()
                .map(|(id, person)| {
                    let mut written = person.shown();
                    if !person.apart.is_empty() {
                        written.name.clone_from(&person.apart);
                    }
                    (id.clone(), written)
                })
                .collect(),
            again: BTreeSet::new(),
            is_beyond: false,
            moved: BTreeMap::new(),
            owning: BTreeMap::new(),
            forged: BTreeMap::new(),
            now,
        };
        persons.keys().for_each(|id| work.names(id));
        work
    }

    /// Whether that is the entry of a gateway.
    fn is_entry(&self, id: &str) -> bool {
        self.entries.iter().any(|(entry, _)| entry == id)
    }

    /// Has a person be found by the names they have with no label to them.
    fn names(&mut self, id: &str) {
        if self.is_entry(id) {
            return;
        }
        for key in self.people.name_keys(id) {
            self.names.entry(key).or_default().insert(id.to_owned());
        }
    }

    /// Keeps a name that the person had, unless they have it still.
    fn had(&mut self, id: &str, name: &str) {
        if let Some(person) = self.people.persons.get_mut(id)
            && !name.is_empty()
            && !person.has_had(name)
        {
            person.had(name.to_owned());
            self.names(id);
        }
    }

    /// The same of a name that a file says they had. It takes the place of no other.
    fn had_by_file(&mut self, id: &str, name: &str) {
        if let Some(person) = self.people.persons.get_mut(id)
            && !name.is_empty()
            && !person.waits
            && !person.is_theirs(name)
            && person.was_read.len() < MOST_FORMER_NAMES
        {
            person.was_read.push(name.to_owned());
            self.names(id);
        }
    }

    /// Everybody a name can mean to who reads the board: who goes by it, whom the board's app shows by it, who was invited
    /// so, and who was called so before.
    fn meant(&self, key: &str) -> BTreeSet<&str> {
        let labelled = [self.holders.get(key), self.short.get(key)];
        let named = self.names.get(key).into_iter().flatten();
        let named = named.filter(|id| self.people.is_name_key(id, key));
        let all = labelled.into_iter().flatten().flatten().chain(named);
        let all = all.map(|id| self.people.now(id));
        all.filter(|id| !self.is_entry(id)).collect()
    }

    /// Who goes by the label, everyone once: a gateway too, by the label of the person it was before it had its entry.
    fn called(&self, key: &str) -> BTreeSet<String> {
        let holders = self.holders.get(key).into_iter().flatten();
        holders.map(|id| self.people.now(id).to_owned()).collect()
    }

    /// Who goes by the label, and whom the board's app shows by it.
    fn reads(&self, key: &str) -> BTreeSet<String> {
        let mut reads = self.called(key);
        let short = self.short.get(key).into_iter().flatten();
        reads.extend(short.map(|id| self.people.now(id).to_owned()));
        reads.retain(|id| !self.is_entry(id));
        reads
    }

    /// Whether the label they go by now is that, or an address of which the app makes that.
    fn is_shown_as(&self, id: &str, short: &str) -> bool {
        let shown = self.people.label_of(id);
        let mut labels = self.people.all_of(id).flat_map(|person| &person.labels);
        reads_as(shown, short) && labels.any(|label| label.is(&without_case(shown)))
    }

    /// The same, and of an address also whom only a name makes what the app shows of it.
    fn can_mean(&self, key: &str) -> BTreeSet<&str> {
        // The app shows an address by what is before its at sign. Where somebody goes by that label now it shows it whole. It
        // knows of no name that somebody only had or was invited by, and of no label they went by before.
        let of_short = short_key(key).map_or_else(BTreeSet::new, |short| {
            let mut of_short = self.meant(&short);
            if of_short.iter().any(|id| self.is_shown_as(id, &short)) {
                return BTreeSet::new();
            }
            of_short.retain(|id| {
                let mut persons = self.people.all_of(id);
                persons.any(|person| {
                    person.has_had(&short) || person.labels.iter().any(|one| reads_as(&one.label, &short))
                })
            });
            of_short
        });
        self.meant(key).into_iter().chain(of_short).collect()
    }

    /// Whom the owner is asked of an installation with that label: whoever goes by it or is shown so, and whoever was only
    /// invited by it or had it as a name. Those of them who wait themselves are among them only where nobody else is.
    fn asked_of(&self, key: &str) -> BTreeSet<String> {
        let mut asked = self.reads(key);
        let (waiting, known): (BTreeSet<_>, BTreeSet<_>) = self
            .can_mean(key)
            .into_iter()
            .partition(|id| self.people.persons[*id].waits);
        asked.extend(known.into_iter().map(str::to_owned));
        if asked.is_empty() {
            asked.extend(waiting.into_iter().map(str::to_owned));
        }
        asked
    }

    /// The same of one that waits already: with an address it goes on waiting when what the app shows of it is a label by now.
    fn asked_still(&self, key: &str) -> BTreeSet<String> {
        let asked = self.asked_of(key);
        match short_key(key) {
            Some(short) if asked.is_empty() => self.meant(&short).into_iter().map(str::to_owned).collect(),
            _ => asked,
        }
    }

    /// The same of each installation that waits, by its label: the owner's own waits for nobody whom only a name makes them.
    fn asked_of_each(&self) -> BTreeMap<&String, BTreeSet<String>> {
        let mut by_label: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let waiting = self.installations.iter().filter(|(principal_ref, of)| {
            of.active && !of.key.is_empty() && !self.people.ties.contains_key(*principal_ref)
        });
        let asked = waiting.map(|(principal_ref, of)| {
            let asked = if self.team.owner() == Some(principal_ref) {
                self.reads(&of.key)
            } else {
                let asked = by_label
                    .entry(&of.key)
                    .or_insert_with(|| self.asked_still(&of.key));
                asked.clone()
            };
            (principal_ref, asked)
        });
        asked.collect()
    }

    /// Whether somebody else than that person goes by the label, or an installation that is nobody yet has it.
    fn is_shared(&self, id: &str, key: &str) -> bool {
        self.called(key).iter().any(|of| of != id) || self.waits(key)
    }

    /// Whether an installation with that label waits for the owner, or did when it left.
    fn waits(&self, key: &str) -> bool {
        let mut installations = self.installations.iter();
        installations
            .any(|(principal_ref, of)| of.key == key && !self.people.ties.contains_key(principal_ref))
    }

    /// Changes what a person is shown by, and has them hold what stands in place of their label now.
    fn rename(&mut self, id: &str, change: impl FnOnce(&mut Person)) {
        let had = self.people.given_keys(id);
        let Some(person) = self.people.persons.get_mut(id) else {
            return;
        };
        change(person);
        if self.is_entry(id) {
            return;
        }
        self.names(id);
        let given = self.people.given_keys(id);
        let labels: Vec<String> = self.people.persons[id]
            .labels
            .iter()
            .map(|label| without_case(&label.label))
            .collect();
        for key in had {
            if !given.contains(&key)
                && !labels.contains(&key)
                && let Some(holders) = self.holders.get_mut(&key)
            {
                holders.remove(id);
                if holders.is_empty() {
                    self.holders.remove(&key);
                }
            }
        }
        for key in given {
            self.holders.entry(key).or_default().insert(id.to_owned());
        }
    }

    /// Whether somebody else is shown so, by a name they were given: nobody is shown by that as their label.
    fn is_given(&self, id: &str, key: &str) -> bool {
        let mut holders = self.holders.get(key).into_iter().flatten();
        holders.any(|of| self.people.now(of) != id && self.people.given_keys(of).iter().any(|had| had == key))
    }

    /// Whether the label can mean somebody else, who may wait themselves, and the person was never shown by it.
    fn is_of_another(&self, id: &str, key: &str) -> bool {
        let was_shown = |person: &Person| {
            without_case(&person.name) == key || person.label(key).is_some_and(|label| label.shown)
        };
        self.can_mean(key).iter().any(|of| *of != id) && !self.people.all_of(id).any(was_shown)
    }

    /// Whether somebody else reads as that name with that label beside it.
    fn is_whole_of_another(&self, id: &str, name: &str, label: &str) -> bool {
        let whole = without_case(&clean_label(&shown_whole(name, label)));
        let mut persons = self.people.persons.keys();
        persons.any(|of| self.people.now(of) != id && self.people.reads_as(of, &whole))
    }

    /// Whether the board may show the person by that label, alone or beside the name they were given: it is not what a
    /// colleague is shown by, and the two together are nobody else's.
    fn may_show(&self, id: &str, label: &str) -> bool {
        let given = self.people.persons.get(id).and_then(Person::given_name);
        !self.is_given(id, &without_case(label))
            && !given.is_some_and(|given| self.is_whole_of_another(id, given, label))
    }

    /// Has whoever waits go on waiting with a name that nobody has any more, and an installation that never had anybody to wait
    /// for arrive again.
    fn wait_for_nobody(&mut self, entropy: &mut dyn Entropy) {
        // A person who waits, too, when there is nobody left that they could be. While a team moves in, those may still come.
        if self.team.settled {
            let persons = self.people.persons.iter();
            let waiting = persons.filter(|(id, person)| {
                person.waits && person.into.is_empty() && self.could_be(id).is_empty()
            });
            let waiting: Vec<String> = waiting.map(|(id, _)| id.clone()).collect();
            for id in waiting {
                if let Some(person) = self.people.persons.get_mut(&id) {
                    person.settled();
                }
            }
        }
        let of_nobody = self
            .asked_of_each()
            .into_iter()
            .filter(|(_, asked)| asked.is_empty());
        let mut waiting: Vec<_> = of_nobody
            .map(|(principal_ref, _)| {
                let of = &self.installations[principal_ref];
                (of.joined_at, principal_ref.clone(), of.label.clone())
            })
            .collect();
        waiting.sort();
        if waiting.is_empty() {
            return;
        }
        // Whoever waited until now goes on: the name stays a name of those whom the owner was asked about, whatever became of
        // it. The owner's own waits for nobody whom only that makes them.
        let before = Self::new(self.team, self.now);
        let asked = before.asked_of_each();
        waiting.retain(|(_, principal_ref, label)| {
            let is_owner = self.team.owner() == Some(principal_ref);
            let had = before.installations.get(principal_ref);
            let is_same = had.is_some_and(|had| had.key == without_case(label));
            let asked = asked
                .get(principal_ref)
                .filter(|asked| is_same && !is_owner && !asked.is_empty());
            for id in asked.into_iter().flatten() {
                let id = self.people.now(id).to_owned();
                if let Some(person) = self.people.persons.get_mut(&id) {
                    if !person.is_theirs(label) {
                        person.was_read.push(label.clone());
                    }
                    self.names(&id);
                }
            }
            asked.is_none()
        });
        for (joined_at, principal_ref, label) in waiting {
            let who = Arrival {
                principal_ref: &principal_ref,
                label: &label,
                relabelled: false,
                owner: self.team.owner() == Some(&principal_ref),
            };
            self.arrive(who, joined_at, entropy);
        }
    }

    fn holds(&mut self, id: &str, label: &str) {
        let given = self.people.given_keys(id);
        if let Some(key) = short_key(label) {
            self.short.entry(key).or_default().insert(id.to_owned());
        }
        for key in given.into_iter().chain([without_case(label)]) {
            self.holders.entry(key).or_default().insert(id.to_owned());
        }
        self.names(id);
    }

    /// Gives a new person an id: the label's own where it is free, else a random one.
    fn add(&mut self, id: String, person: Person, entropy: &mut dyn Entropy) -> Option<String> {
        if self.people.persons.len() >= MAX_PEOPLE && !self.is_beyond {
            return None;
        }
        let mut id = id;
        while id.is_empty() || self.people.persons.contains_key(&id) {
            id = random_id(entropy);
        }
        for label in &person.labels {
            self.holds(&id, &label.label);
        }
        let sequence = self.people.numbers.remove(&id).unwrap_or_default();
        let person = Person { sequence, ..person };
        self.people.persons.insert(id.clone(), person);
        self.names(&id);
        Some(id)
    }

    /// The person a label stands for, which nobody has yet.
    fn add_label(
        &mut self,
        label: &str,
        from: Option<Timestamp>,
        entropy: &mut dyn Entropy,
    ) -> Option<String> {
        let person = Person {
            name: label.to_owned(),
            labels: vec![Label {
                label: label.to_owned(),
                from,
                ..Label::default()
            }],
            ..Person::default()
        };
        self.add(id_of_label(&self.team.team_ref, label), person, entropy)
    }

    /// Says that an installation is a person. What it wrote while it waited reads as theirs: the id it wrote with is one
    /// that turned out to be them, unless the person has it.
    fn tie(&mut self, principal_ref: &str, person_id: &str, confirmed: bool) {
        if let Some(waiting) = self.people.waiting.remove(principal_ref)
            && waiting != person_id
            && !self.people.persons.contains_key(&waiting)
            && (self.people.persons.len() < MAX_PEOPLE || self.is_beyond)
        {
            let person = Person {
                name: self.people.label_of(person_id).to_owned(),
                into: person_id.to_owned(),
                sequence: self.people.numbers.remove(&waiting).unwrap_or_default(),
                ..Person::default()
            };
            self.people.persons.insert(waiting, person);
        }
        let tie = Tie {
            person_id: person_id.to_owned(),
            confirmed,
        };
        self.people.ties.insert(principal_ref.to_owned(), tie);
    }

    fn each_label(&mut self, key: &str, change: &dyn Fn(&mut Label)) {
        for id in self.holders.get(key).into_iter().flatten() {
            if let Some(person) = self.people.persons.get_mut(id) {
                let labels = person.labels.iter_mut();
                labels.filter(|label| label.is(key)).for_each(change);
            }
        }
    }

    /// Somebody else has the label since then, as far as anyone knows.
    fn share(&mut self, key: &str, since: Timestamp) {
        self.each_label(key, &|label| {
            label.shared_from.get_or_insert(since);
        });
    }

    /// The label is one person's again when only one goes by it and every installation that has it is tied.
    fn settle(&mut self, key: &str) {
        if self.called(key).len() == 1 && !self.waits(key) {
            self.each_label(key, &|label| label.shared_from = None);
        }
    }

    /// Says who an installation is, by the rules of the module.
    fn arrive(&mut self, who: Arrival<'_>, since: Timestamp, entropy: &mut dyn Entropy) {
        if self.is_on_an_entry(who.principal_ref) {
            return self.comes_off(who.principal_ref, entropy);
        }
        let label = clean_label(who.label);
        let key = without_case(&label);
        // The owner's own waits for nobody whom only a name makes them.
        let called = if who.owner {
            self.reads(&key)
        } else if self.people.waiting.contains_key(who.principal_ref) && !who.relabelled {
            self.asked_still(&key)
        } else {
            self.asked_of(&key)
        };
        if let Some(id) = self.people.person_of(who.principal_ref).map(str::to_owned) {
            let known = self.goes_by(&id, &key);
            if label.is_empty() || known && !who.relabelled {
                return;
            }
            if !known {
                let shared_from = self.is_shared(&id, &key).then_some(since);
                if shared_from.is_some() {
                    self.share(&key, since);
                }
                if let Some(person) = self.people.persons.get_mut(&id)
                    && person.labels.len() < board::MAX_PERSON_LABELS
                {
                    person.labels.push(Label {
                        label: label.clone(),
                        from: Some(since),
                        shared_from,
                        ..Label::default()
                    });
                    self.holds(&id, &label);
                }
            }
            // What a colleague goes by is a label of theirs too from now on, and they are not shown by it.
            if self.may_show(&id, &label) && !self.is_of_another(&id, &key) {
                let had = self.people.persons[&id].name.clone();
                self.rename(&id, |person| {
                    let was = without_case(&person.name);
                    let had = person.labels.iter_mut().filter(|label| label.is(&was));
                    had.for_each(|label| label.shown |= !person.waits);
                    person.name = label;
                });
                // Who was invited by a name goes by a label now, and the name stays theirs, unless it was never said to be.
                if !self.people.persons[&id].waits {
                    self.had(&id, &had);
                }
            }
            return;
        }
        if label.is_empty() {
            let name = who.principal_ref.chars().take(SHORT_REFERENCE).collect();
            let person = Person {
                name,
                ..Person::default()
            };
            if let Some(id) = self.add(String::new(), person, entropy) {
                self.tie(who.principal_ref, &id, false);
            }
            return;
        }
        let moving = !self.team.settled;
        if called.is_empty() {
            let own = !moving || who.owner;
            let id = self.add_label(&label, own.then_some(since), entropy);
            // It was a gateway's before it had an entry, and what the label alone did from then on can be either's.
            if self.called(&key).len() > 1 {
                self.share(&key, since);
            }
            match id {
                Some(id) if own => self.tie(who.principal_ref, &id, moving),
                _ => self.share(&key, since),
            }
        } else if moving && who.owner && called.len() == 1 && called.iter().all(|id| self.is_only(id, &key)) {
            // The server knows its owner; what the label did before the owner's installation joined waits.
            for id in called {
                self.tie(who.principal_ref, &id, true);
            }
            self.each_label(&key, &|label| {
                label.from.get_or_insert(since);
            });
        } else {
            self.share(&key, since);
        }
    }

    /// Whether the person is nobody but who has that label, as far as anyone knows: a file may have said otherwise.
    fn is_only(&self, id: &str, key: &str) -> bool {
        let person = &self.people.persons[id];
        let labels = matches!(&person.labels[..], [label] if label.is(key) && label.shared_from.is_none());
        labels && without_case(&person.name) == key && person.said.is_empty() && !self.is_somebody(id)
    }

    /// Whether the person has the label, or one who turned out to be them: a name that they were given is none.
    fn goes_by(&self, id: &str, key: &str) -> bool {
        let mut holders = self.holders.get(key).into_iter().flatten();
        holders.any(|of| self.people.now(of) == id && self.people.persons[of].label(key).is_some())
    }

    /// Whether some installation is that person.
    fn is_tied(&self, id: &str) -> bool {
        let mut ties = self.people.ties.values();
        ties.any(|tie| self.people.now(&tie.person_id) == id)
    }

    /// Whether the person is nothing but one label: nobody signed in as them, is invited as them or knows them from another
    /// tool, and they own nothing. It is asked in one place alone, of whom an owner joins with a gateway.
    fn is_label_alone(&self, id: &str, key: &str) -> bool {
        let person = &self.people.persons[id];
        let mut links = self.team.access.links.values();
        self.has_one_label(id, key)
            && person.elsewhere.is_empty()
            && !person.not_here
            && self.accounts_of(id).next().is_none()
            && !links.any(|link| link.person_id == id)
            && !self.is_an_owner(id)
    }

    fn has_one_label(&self, id: &str, key: &str) -> bool {
        !key.is_empty() && matches!(&self.people.persons[id].labels[..], [label] if label.is(key))
    }

    /// Whether there is somebody at that id: a label, an account, an invitation or an owner's place. One that has none of them is an id
    /// that somebody wrote with while they waited.
    fn has_own(&self, id: &str) -> bool {
        let mut links = self.team.access.links.values();
        !self.people.persons[id].labels.is_empty()
            || self.accounts_of(id).next().is_some()
            || links.any(|link| link.person_id == id)
            || self.is_an_owner(id)
    }

    fn accounts_of<'b>(&'b self, id: &'b str) -> impl Iterator<Item = (&'a String, &'a Account)> + 'b {
        self.team.access.accounts.iter().filter(move |(account, access)| {
            let moved = self.moved.get(*account);
            moved.unwrap_or(&access.person_id) == id
        })
    }

    fn let_in(&self, access: &Account, person_id: &str, account: &str) -> Event {
        Event::AccountLetIn {
            team_ref: self.team.team_ref.clone(),
            account: account.to_owned(),
            access: Account {
                person_id: person_id.to_owned(),
                ..access.clone()
            },
        }
    }

    /// The accounts of whoever stood at an entry, or it at them, each as whose it is from now on. One that came by a computer's
    /// own link ends when that computer is somebody else's, with the stars and the invitations of whose it is, and the people and the
    /// computers are written one after another. So it stands as an invited one does while they are, which is the first of the two,
    /// and as itself after that.
    fn accounts_through(&self) -> (Vec<Event>, Vec<Event>) {
        let was = &self.team.people;
        let there: BTreeSet<&str> = self.entries.iter().map(|(id, _)| was.now(id)).collect();
        let accounts = self.team.access.accounts.iter();
        let theirs = accounts.filter(|(_, access)| there.contains(was.now(&access.person_id)));
        let of = |(account, access): (&String, &Account)| {
            let whose = self.moved.get(account).unwrap_or(&access.person_id);
            let nobodys = Invited {
                by: Maker::Installation(String::new()),
                by_person: String::new(),
                ground: Ground {
                    root: String::new(),
                    version: 0,
                },
            };
            let held = Account {
                invited: Some(access.invited.clone().unwrap_or(nobodys)),
                ..access.clone()
            };
            (
                self.let_in(&held, whose, account),
                self.let_in(access, whose, account),
            )
        };
        theirs.map(of).unzip()
    }

    fn owns(&self, person_id: &str, is: bool) -> Event {
        Event::TeamOwnerSet {
            team_ref: self.team.team_ref.clone(),
            person_id: person_id.to_owned(),
            called: String::new(),
            is,
            by: Word::default(),
        }
    }

    fn is_an_owner(&self, id: &str) -> bool {
        let is_one = self.owning.get(id).copied();
        is_one.unwrap_or_else(|| self.team.owners.persons.contains_key(id))
    }

    /// Whether an id is one that somebody with that label wrote with while they waited, and nothing says that it was ever anybody else.
    fn is_nobody(&self, id: &str, key: &str) -> bool {
        let person = &self.people.persons[id];
        let is_plain = person.elsewhere.is_empty() && person.called.is_none() && !person.not_here;
        is_plain && !self.has_own(id) && without_case(&person.name) == key
    }

    /// The same of an id and of all those that turned out to be it.
    fn has_anything(&self, id: &str) -> bool {
        let mut persons = self.people.persons.keys();
        persons.any(|of| self.leads_to(of, id) && self.has_own(of))
    }

    /// Whether the way from one id to whom it is by now goes over the other, which can be the same.
    fn leads_to(&self, id: &str, over: &str) -> bool {
        let mut at = id;
        for _ in 0..=self.people.persons.len() {
            if at == over {
                return true;
            }
            match self.people.persons.get(at) {
                Some(person) if !person.into.is_empty() => at = &person.into,
                _ => return false,
            }
        }
        false
    }

    /// Whom somebody joined with that person, other than those whom the server led there itself.
    fn joined_with(&self, id: &str) -> Vec<String> {
        let persons = self.people.persons.iter();
        let led = persons.filter(|(of, person)| {
            let is_led = person.into == id && !person.is_handed_to(id);
            is_led && of.as_str() != id && !self.is_entry(of) && self.has_anything(of)
        });
        led.map(|(of, _)| of.clone()).collect()
    }

    /// Takes the entries that were joined with each other apart, before anybody is set apart from one of them: whoever was joined with
    /// the inner one was from then on the one person that the outer one was, and is looked for there. Their computers, their name and
    /// what is known of them from elsewhere went there with the join.
    fn part_entries(&mut self, apart: &mut Vec<Event>) {
        let into_another = |work: &Self, id: &str| {
            let into = work.people.persons.get(id).map(|person| person.into.clone());
            into.filter(|into| work.is_entry(into))
        };
        let mut joined: Vec<(String, String)> = Vec::new();
        for (id, _) in self.entries.clone() {
            let mut outer: Option<String> = None;
            while let Some(into) = into_another(self, outer.as_ref().unwrap_or(&id)) {
                outer = Some(into);
            }
            joined.extend(outer.map(|outer| (id.clone(), outer)));
        }
        for (id, outer) in joined {
            let of_it =
                self.people.persons.iter().filter(|(of, person)| {
                    person.into == id && !person.is_handed_to(&id) && !self.is_entry(of)
                });
            let of_it: Vec<String> = of_it.map(|(of, _)| of.clone()).collect();
            for one in of_it {
                self.rename(&one, |person| outer.clone_into(&mut person.into));
                self.again.insert(one);
            }
            let mut labels = Vec::new();
            self.rename(&id, |person| {
                person.into.clear();
                person.settled();
                labels = std::mem::take(&mut person.labels);
            });
            // An owner's place and an account stand under the id that they were given to, which is no way to whom it is by now.
            let accounts: Vec<_> = self.accounts_of(&id).collect();
            for account in accounts.into_iter().map(|(account, _)| account.clone()) {
                self.moved.insert(account, outer.clone());
            }
            if self.is_an_owner(&id) {
                apart.extend([self.owns(&outer, true), self.owns(&id, false)]);
                self.owning.extend([(outer.clone(), true), (id.clone(), false)]);
            }
            self.rename(&outer, |person| {
                for label in labels {
                    let has_it = { person.labels.iter() }.any(|had| had.is(&without_case(&label.label)));
                    if !has_it && person.labels.len() < board::MAX_PERSON_LABELS {
                        person.labels.push(label);
                    }
                }
            });
            self.again.insert(id);
        }
    }

    /// Sets a gateway's entry apart from everybody who was joined with it on an older server, and says who that is:
    /// whoever it was joined into, or the first who was joined into it, or a new person where only a computer or an account came
    /// to it. All that is a person's goes to them, but for the installations `but`. A name that somebody was given while the
    /// two were one is neither's: nothing says whose it was.
    fn set_apart(
        &mut self,
        id: &str,
        but: &BTreeSet<&str>,
        apart: &mut Vec<Event>,
        entropy: &mut dyn Entropy,
    ) -> Vec<String> {
        let team = self.team;
        let into = Some(self.people.now(id).to_owned()).filter(|into| into != id);
        let led = self.joined_with(id);
        // One that left and that nobody confirmed can be an old one of the gateway's. If it comes back it is somebody's ([`Self::comes_off`]).
        let ties = self.people.ties.iter().filter(|(principal_ref, tie)| {
            let is_somebodys = tie.confirmed || team.active(principal_ref);
            self.is_at(&tie.person_id, id) && !but.contains(principal_ref.as_str()) && is_somebodys
        });
        let mut ties: Vec<String> = ties.map(|(principal_ref, _)| principal_ref.clone()).collect();
        ties.sort_by_key(|principal_ref| !team.active(principal_ref));
        let accounts: Vec<_> = self.accounts_of(id).collect();
        let is_owner = self.is_an_owner(id);
        let Some(person) = self.people.persons.get_mut(id) else {
            return Vec::new();
        };
        let (elsewhere, not_here) = (std::mem::take(&mut person.elsewhere), person.not_here);
        person.into.clear();
        person.settled();
        person.not_here = false;
        let labels = std::mem::take(&mut person.labels);
        if !led.is_empty() {
            person.called = None;
            person.says = None;
        }
        let called = person.name.clone();
        self.again.insert(id.to_owned());
        let links = { team.access.links.iter() }.filter(|(_, link)| link.person_id == id);
        apart.extend(links.map(|(hash, _)| Event::LinkEnded {
            team_ref: team.team_ref.clone(),
            link_hash: hash.clone(),
            used: false,
        }));
        let of_account = accounts.first().map(|(_, account)| {
            let name = clean_label(&account.name);
            if name.is_empty() {
                clean_label(&account.address)
            } else {
                name
            }
        });
        let who = into.clone().or_else(|| led.first().cloned()).or_else(|| {
            if let Some(principal_ref) = ties.first().filter(|of| team.active(of)) {
                return self.new_person_of(principal_ref, entropy).ok();
            }
            let of_tool = || elsewhere.first().map(|one| one.shown.clone());
            let person = Person {
                name: of_account.clone().or_else(of_tool)?,
                not_here,
                ..Person::default()
            };
            self.add(String::new(), person, entropy)
        });
        let wrote = self.people.persons.iter().filter(|(of, person)| {
            person.into == id && !person.is_handed_to(id) && !self.is_entry(of) && !self.has_anything(of)
        });
        let wrote: Vec<String> = wrote.map(|(of, _)| of.clone()).collect();
        let Some(who) = who else {
            // Nobody is behind it: a computer that left is no person by itself. Whoever was led there without an owner's word on a
            // server from after this stands alone, with the work that has their id.
            for principal_ref in &ties {
                self.tie(principal_ref, id, false);
            }
            for one in &wrote {
                self.rename(one, |person| person.into.clear());
                self.again.insert(one.clone());
            }
            if is_owner {
                apart.push(self.owns(id, false));
                self.owning.insert(id.to_owned(), false);
            }
            return wrote;
        };
        // An id that somebody wrote with while they waited says nothing of whose it was. What was done while the two were one stays the
        // person's, and so does this. What the gateway wrote with while it waited has the server's own mark.
        for one in led.iter().chain(&wrote).filter(|one| **one != who) {
            self.rename(one, |person| who.clone_into(&mut person.into));
            self.again.insert(one.clone());
        }
        self.rename(&who, |person| {
            if person.into == id {
                person.into.clear();
            }
            for label in labels {
                let is_new = !person
                    .labels
                    .iter()
                    .any(|had| had.is(&without_case(&label.label)));
                if is_new && person.labels.len() < board::MAX_PERSON_LABELS {
                    person.labels.push(label);
                }
            }
            person.is_also(elsewhere);
            // Whoever waited when they were joined was shown by the other one's name from then on.
            if without_case(&person.name) == without_case(&called) {
                let label = person.labels.last().map(|label| label.label.clone());
                let name = label.or(of_account).filter(|name| !name.is_empty());
                person.name = name.unwrap_or_else(|| who.chars().take(SHORT_REFERENCE).collect());
            }
        });
        let labels: Vec<String> = { self.people.persons[&who].labels.iter() }
            .map(|label| label.label.clone())
            .collect();
        labels.iter().for_each(|label| self.holds(&who, label));
        for principal_ref in &ties {
            self.tie(principal_ref, &who, true);
        }
        for account in accounts.into_iter().map(|(account, _)| account.clone()) {
            self.moved.insert(account, who.clone());
        }
        if is_owner {
            apart.extend([self.owns(&who, true), self.owns(id, false)]);
            self.owning.extend([(who.clone(), true), (id.to_owned(), false)]);
        }
        self.again.insert(who.clone());
        vec![who]
    }

    /// Whether an entry has something of a person's: an owner joined the two on a server from before there were entries.
    fn is_mixed(&self, id: &str, own: &BTreeSet<&str>) -> bool {
        let person = &self.people.persons[id];
        let mut ties = self.people.ties.iter();
        !person.into.is_empty()
            || self.has_own(id)
            || self
                .people
                .persons
                .iter()
                .any(|(of, person)| person.into == id && !person.is_handed_to(id) && !self.is_entry(of))
            || !person.elsewhere.is_empty()
            || person.not_here
            || person.waits
            || ties.any(|(of, tie)| {
                let is_somebodys = tie.confirmed || self.team.active(of);
                self.is_at(&tie.person_id, id) && is_somebodys && !own.contains(of.as_str())
            })
            || !self.joined_with(id).is_empty()
    }

    /// Whether what stands at the one id stands at the entry, by the server's word: it is the entry, or was handed over to it.
    fn is_at(&self, of: &str, id: &str) -> bool {
        let persons = &self.people.persons;
        of == id || persons.get(of).is_some_and(|person| person.is_handed_to(id))
    }

    /// Whether an installation is a gateway's, as far as its tie says.
    fn is_on_an_entry(&self, principal_ref: &str) -> bool {
        let person = self.people.person_of(principal_ref);
        person.is_some_and(|id| self.is_entry(id))
    }

    /// An installation on an entry is in the team again. When the server never said that it is the gateway, somebody joined with it: it
    /// is a person of its own from now on, whatever an owner or an older server had said of it while it was away.
    fn comes_off(&mut self, principal_ref: &str, entropy: &mut dyn Entropy) {
        let entry = self.people.person_of(principal_ref);
        let gateway = entry.and_then(|id| self.people.persons[id].gateway.as_ref());
        if gateway.is_some_and(|gateway| gateway.own.contains(principal_ref)) {
            return;
        }
        self.is_beyond = true;
        if self.new_person_of(principal_ref, entropy).is_ok()
            && let Some(tie) = self.people.ties.get_mut(principal_ref)
        {
            tie.confirmed = false;
        }
        self.is_beyond = false;
    }

    /// Whether an owner can say of somebody that they were the gateway of that entry: one that joined anew on a server from before there
    /// were entries is a person beside it. Nobody is behind them: none of their installations is in the team, nobody signs in as them, is
    /// invited as them or was put out of the app, and they own nothing. The label makes nobody a gateway here. It is asked on top of that,
    /// because all of it holds as well for a colleague whose computer left. An owner who gave them a name has said that they are
    /// somebody, and is asked no more while they have it.
    fn was_gateway(&self, entry: &str, id: &str) -> bool {
        self.people.persons[id].called.is_none() && self.was_but_for_name(entry, id)
    }

    /// The same of whoever has a name from an owner, which may have been meant for the gateway.
    fn was_but_for_name(&self, entry: &str, id: &str) -> bool {
        let gateway = self
            .people
            .persons
            .get(entry)
            .and_then(|person| person.gateway.as_ref());
        let own = gateway.into_iter().flat_map(|gateway| &gateway.own);
        let keys: BTreeSet<&str> = own
            .filter_map(|of| self.installations.get(of))
            .map(|of| of.key.as_str())
            .collect();
        let is_alone = |of: &str| keys.iter().any(|key| self.is_label_alone(of, key));
        let mut theirs = self
            .people
            .ties
            .iter()
            .filter(|(_, tie)| self.people.now(&tie.person_id) == id);
        let persons = self.people.persons.keys();
        let mut all = persons.filter(|of| self.people.now(of) == id);
        self.is_entry(entry)
            && !self.is_entry(id)
            && !self.team.is_removed(id)
            // The computer that owns the team can have left, and owns it still.
            && !self.team.is_shown_as_owner(id)
            && all.all(|of| is_alone(of) || keys.iter().any(|key| self.is_nobody(of, key)))
            && !theirs.any(|(of, _)| self.team.active(of))
    }

    /// An owner says that somebody was that gateway: they are it from now on, with what they wrote.
    fn is_gateways(&mut self, entry: &str, id: &str) {
        // What it wrote with while it waited, on the server that the team came from, is nobody by itself and says so of them.
        let key = without_case(
            self.people.persons[id]
                .labels
                .first()
                .map_or("", |had| had.label.as_str()),
        );
        let persons = self.people.persons.keys();
        let wrote = persons.filter(|of| {
            self.is_said(of) == Some(id)
                && self.is_nobody(of, &key)
                && !self.has_anything(of)
                && !self.is_tied(of)
        });
        let wrote: Vec<String> = wrote.cloned().collect();
        for one in wrote {
            self.lead_to(&one, entry);
        }
        let ties = self.people.ties.iter();
        let theirs = ties.filter(|(_, tie)| self.people.now(&tie.person_id) == id);
        let theirs: Vec<String> = theirs.map(|(of, _)| of.clone()).collect();
        self.lead_to(id, entry);
        for principal_ref in theirs {
            self.tie(&principal_ref, entry, false);
        }
        self.again.insert(entry.to_owned());
    }

    /// Has a person be an entry for good, by the server's word or an owner's.
    fn lead_to(&mut self, id: &str, entry: &str) {
        self.rename(id, |person| {
            person.settled();
            entry.clone_into(&mut person.into);
            entry.clone_into(&mut person.said);
        });
        self.again.insert(id.to_owned());
    }

    /// Makes the entry of a gateway that has none, and says with whom its installations stood until now. The entry begins empty: the
    /// server knows where a computer stands today and not where it stood, so whoever it was keeps all of it until an owner says that they
    /// were the gateway ([`Self::was_gateway`]).
    fn make_entry(
        &mut self,
        id: &str,
        carries: Carries,
        own: &BTreeSet<&str>,
        entropy: &mut dyn Entropy,
    ) -> Vec<String> {
        if own.is_empty() || self.people.persons.contains_key(id) {
            return Vec::new();
        }
        let person = Person {
            name: carries.name().to_owned(),
            gateway: Some(Gateway::new(carries, false)),
            ..Person::default()
        };
        if self.add(id.to_owned(), person, entropy).is_none() {
            return Vec::new();
        }
        let was = own.iter().filter_map(|of| self.people.person_of(of));
        was.map(str::to_owned).collect()
    }

    /// Has the server's own installations be the entry's, whosever they were until now. It is no more certain than for whoever joins with
    /// a label of their own: nobody has said it for the owner's place.
    fn run_by(&mut self, id: &str, own: &BTreeSet<&str>) {
        if !self.people.persons.contains_key(id) {
            return;
        }
        for principal_ref in own {
            let tie = self.people.ties.get(*principal_ref);
            if tie.is_some_and(|tie| tie.person_id == id && !tie.confirmed) {
                continue;
            }
            let waiting = self.people.waiting.get(*principal_ref).cloned();
            self.tie(principal_ref, id, false);
            if let Some(person) = waiting.and_then(|waiting| self.people.persons.get_mut(&waiting)) {
                id.clone_into(&mut person.said);
            }
        }
    }

    /// Whether the server knows by itself that somebody is that person, or who is to be: by an installation, an
    /// account, a link that lets them in, or the owner's word that they are out. No file says another thing of them.
    fn is_somebody(&self, id: &str) -> bool {
        let access = &self.team.access;
        let accounts = access.accounts.values().map(|account| &account.person_id);
        let links = access.links.values().map(|link| &link.person_id);
        let mut known = accounts.chain(links).chain(&access.removed);
        self.is_tied(id) || known.any(|of| self.people.now(of) == id)
    }

    /// Takes over what the files of a team that is moving in say of a person: all of it where the person is nobody
    /// the server knows, and else the claim alone.
    fn bring(&mut self, id: &str, sequence: i64, brought: &board::Person) {
        let room = self.people.persons.len() < MOST_FROM_THE_BOARD;
        // The server gave that id out for somebody who waits, and only the owner says who they are.
        let is_given = self.people.is_waiting_id(id);
        // And a gateway's entry is the server's own word, which no file has. An id that a gateway wrote with on the server that the team
        // leaves is nobody either: the work keeps the label that it was done with.
        let has_nothing =
            brought.labels.is_empty() && brought.named.is_none() && brought.elsewhere.is_empty();
        let has_nothing = has_nothing && !brought.not_here;
        let is_gateways =
            self.is_entry(&brought.into) && has_nothing && !self.people.persons.contains_key(id);
        if is_given
            || is_gateways
            || self.is_entry(id)
            || self.people.now(id) != id
            || !room && !self.people.persons.contains_key(id)
        {
            return;
        }
        let known = self.is_somebody(id);
        if !self.people.persons.contains_key(id) {
            let sequence = self.people.numbers.remove(id).unwrap_or_default();
            let person = Person {
                sequence,
                ..Person::default()
            };
            self.people.persons.insert(id.to_owned(), person);
        }
        let Some(person) = self.people.persons.get_mut(id) else {
            return;
        };
        let later = sequence > person.brought;
        person.brought = person.brought.max(sequence);
        // Nor does one bring back what the owner has answered here.
        if later && !person.known {
            // That somebody waits is for the owner to end, and for no later file.
            if !person.waits || !brought.into.is_empty() {
                person.said.clone_from(&brought.into);
            }
            person.waits |= brought.waits && !known;
        }
        if later {
            person.is_also(brought.elsewhere.clone());
            // One who was known by their work was here. Somebody who is not can have the labels of one they turned out to be.
            person.not_here &= brought.not_here && !known;
            person.not_here |= brought.not_here && !known && person.labels.is_empty();
        }
        if known {
            return;
        }
        if later || person.name.is_empty() {
            // What told them apart from another of the name there is no part of it.
            let from = brought.elsewhere.first().filter(|_| brought.not_here);
            let plain = |name: &str| {
                let Some(from) = from.filter(|from| from.shown != name && !from.name.ends_with(name)) else {
                    return name.to_owned();
                };
                let behind = [from.name.as_str(), tool_name(&from.tool)];
                if !from.shown.is_empty()
                    && behind
                        .iter()
                        .any(|behind| with_behind(&from.shown, behind) == name)
                {
                    return from.shown.clone();
                }
                let mut plain = behind.iter().filter(|behind| !behind.is_empty());
                let plain = plain.find_map(|behind| name.strip_suffix(&format!(" ({behind})")));
                plain.unwrap_or(name).to_owned()
            };
            let called = brought.named.as_ref().map(|named| Called {
                name: plain(&brought.name),
                by: named.by_id.clone(),
                at: named.at.map_or(self.now, timestamp),
            });
            let had = self.people.persons[id].shown_name().to_owned();
            let says = (!brought.says.is_empty()).then(|| Called {
                name: brought.says.clone(),
                by: String::new(),
                at: self.now,
            });
            self.rename(id, |person| {
                person.name = plain(brought.label());
                person.called = called;
                person.says = says;
            });
            self.had_by_file(id, &had);
        }
        let Some(person) = self.people.persons.get_mut(id) else {
            return;
        };
        for theirs in &brought.labels {
            let room = person.labels.len() < board::MAX_PERSON_LABELS;
            let (from, shared_from) = (theirs.from.map(timestamp), theirs.shared_from.map(timestamp));
            let key = without_case(&theirs.label);
            match person.labels.iter_mut().find(|label| label.is(&key)) {
                Some(label) if later => {
                    label.from = from;
                    label.shared_from = label.shared_from.or(shared_from);
                }
                Some(_) => {}
                None if room => person.labels.push(Label {
                    label: theirs.label.clone(),
                    from,
                    shared_from,
                    ..Label::default()
                }),
                None => {}
            }
        }
        let labels: Vec<String> = person.labels.iter().map(|label| label.label.clone()).collect();
        for label in labels {
            self.holds(id, &label);
        }
    }

    /// Takes what a push, or a whole board, says of people.
    fn see(&mut self, seen: &Seen, entropy: &mut dyn Entropy) {
        for (id, (sequence, person)) in &seen.people {
            if let Some(person) = person
                && !self.team.settled
            {
                self.bring(id, *sequence, person);
            }
            let is_open = !self.team.settled && !self.is_entry(id);
            if is_open && self.people.persons.contains_key(id) && !self.is_somebody(id) {
                for name in seen.names.get(id).into_iter().flat_map(BTreeMap::values) {
                    self.had_by_file(id, name);
                }
            }
            if person.is_some() && self.people.is_waiting_id(id) {
                self.forged.insert(id.clone(), *sequence);
            }
            if let Some(known) = self.people.persons.get_mut(id) {
                if let Some(person) = person
                    && *sequence >= known.sequence
                {
                    // This is what the board says of the person now; the server's word follows if it is another.
                    self.written.insert(id.clone(), person.clone());
                }
                known.sequence = known.sequence.max(*sequence);
            } else if self.people.numbers.contains_key(id) || self.people.numbers.len() < MAX_PEOPLE {
                let number = self.people.numbers.entry(id.clone()).or_default();
                *number = (*number).max(*sequence);
            }
        }
        for (key, (label, at)) in &seen.labels {
            // What can mean a colleague is no person of its own, or the owner would be asked whether it is itself. A board
            // that moves in may have had both. Nor is what an installation waits with.
            let is_new = !self.holders.contains_key(key);
            let is_meant = is_new && self.team.settled && (self.waits(key) || !self.asked_of(key).is_empty());
            if is_new && !is_meant && self.people.persons.len() < MOST_FROM_THE_BOARD {
                self.add_label(label, None, entropy);
            }
            self.each_label(key, &|label| {
                label.first = Some(label.first.map_or(*at, |first| first.min(*at)));
            });
        }
    }

    /// Has every label that an installation waits with be nobody's in particular from the time it joined.
    fn wait(&mut self) {
        let waiting: Vec<(String, Timestamp)> = self
            .installations
            .iter()
            .filter(|(principal_ref, of)| of.active && !self.people.ties.contains_key(*principal_ref))
            .map(|(_, of)| (of.key.clone(), of.joined_at))
            .collect();
        for (key, joined_at) in waiting.into_iter().filter(|(key, _)| !key.is_empty()) {
            self.share(&key, joined_at);
        }
    }

    /// Makes the persons of a team whose board is on the server from now on.
    fn make(&mut self, seen: &Seen, entropy: &mut dyn Entropy) {
        let mut labels: BTreeMap<String, (String, Vec<String>, Timestamp, bool)> = BTreeMap::new();
        for (principal_ref, of) in self.installations.iter().filter(|(_, of)| !of.key.is_empty()) {
            let group = labels.entry(of.key.clone());
            let group = group.or_insert_with(|| (of.label.clone(), Vec::new(), Timestamp(i64::MAX), false));
            if of.active {
                group.1.push(principal_ref.clone());
                group.2 = group.2.min(of.joined_at);
            } else {
                group.3 = true;
            }
        }
        if !self.team.settled {
            self.see(seen, entropy);
        }
        for (key, (label, installations, since, left)) in labels {
            // A label that somebody else had too is nobody's word, nor is any in a team that is moving in.
            let ties = self.team.settled && !left && !installations.is_empty();
            // In a settled team only a making that a server did not end has left a person here already.
            let id = match self.called(&key).first() {
                Some(id) => Some(id.clone()),
                // Whom a file names so is the one that the owner is asked about.
                None if !self.team.settled && !self.asked_of(&key).is_empty() => None,
                None => self.add_label(&label, ties.then_some(since), entropy),
            };
            for principal_ref in installations.iter().filter(|_| ties) {
                if let Some(id) = &id {
                    self.tie(principal_ref, id, false);
                }
            }
            for principal_ref in &installations {
                let owner = self.team.owner() == Some(principal_ref);
                if owner && !self.team.settled {
                    let joined_at = self.installations[principal_ref].joined_at;
                    let who = Arrival {
                        principal_ref,
                        label: &label,
                        relabelled: false,
                        owner,
                    };
                    self.arrive(who, joined_at, entropy);
                }
            }
        }
        self.wait();
        self.see(seen, entropy);
        self.people.made = true;
    }

    /// Keeps whom the owner is asked of each person who waits.
    fn ask(&mut self) {
        let persons = self.people.persons.iter();
        let waiting = persons.filter(|(_, person)| person.waits && person.into.is_empty());
        let asked: Vec<(String, BTreeSet<String>)> = waiting
            .map(|(id, _)| {
                (
                    id.clone(),
                    self.could_be(id).into_iter().map(str::to_owned).collect(),
                )
            })
            .collect();
        for (id, asked) in asked {
            if let Some(person) = self.people.persons.get_mut(&id) {
                person.asked = asked;
            }
        }
    }

    /// The events that make the team's people what they are here. The files are `by` the member whose own request
    /// this is, or by nobody.
    fn events(mut self, by: &str, entropy: &mut dyn Entropy) -> Vec<Event> {
        let team_ref = self.team.team_ref.clone();
        let before = &self.team.people;
        let mut events = Vec::new();
        self.ask();
        for (principal_ref, of) in &self.installations {
            let waits = of.active && !of.key.is_empty() && !self.people.ties.contains_key(principal_ref);
            if waits && !self.people.waiting.contains_key(principal_ref) {
                let waiting_id = random_id(entropy);
                self.people
                    .waiting
                    .insert(principal_ref.clone(), waiting_id.clone());
                events.push(Event::PersonAwaited {
                    team_ref: team_ref.clone(),
                    principal_ref: principal_ref.clone(),
                    waiting_id,
                });
            }
        }
        // Where a file says who somebody is who waits, the server's own says after it that nobody has said so.
        for (id, number) in std::mem::take(&mut self.forged) {
            let mut waiting = self.people.waiting.iter();
            let Some((principal_ref, _)) = waiting.find(|(_, waiting)| **waiting == id) else {
                continue;
            };
            let number = self
                .people
                .numbers
                .get(&id)
                .map_or(number, |had| number.max(*had));
            if number >= MAX_SEQ {
                continue;
            }
            let label = self.installations.get(principal_ref).map(|of| of.label.clone());
            let nobody = board::Person {
                name: label.unwrap_or_default(),
                waits: true,
                ..board::Person::default()
            };
            events.push(Event::BoardChanged {
                team_ref: team_ref.clone(),
                principal_ref: by.to_owned(),
                changes: vec![file(&id, number + 1, nobody, self.now, entropy)],
            });
            self.people.numbers.insert(id, number + 1);
        }
        // Whoever turned out to be somebody who waits, waits as they do: another server reads the two apart until its owner
        // has spoken.
        let waits = |id: &String, person: &Person| {
            !person.into.is_empty() && self.people.persons[self.people.now(id)].waits != person.waits
        };
        let others = self
            .people
            .persons
            .iter()
            .filter(|(id, person)| waits(id, person));
        let others: Vec<String> = others.map(|(id, _)| id.clone()).collect();
        for id in others {
            if let Some(person) = self.people.persons.get_mut(&id) {
                person.waits = !person.waits;
            }
        }
        let not_here = self.people.persons.iter().filter(|(_, person)| person.not_here);
        let here: Vec<String> = not_here
            .filter(|(id, _)| self.is_tied(id) || self.team.has_account(id))
            .map(|(id, _)| id.clone())
            .collect();
        for id in here {
            if let Some(person) = self.people.persons.get_mut(&id) {
                person.not_here = false;
            }
        }
        let of_two = self.told_apart();
        for (id, person) in &mut self.people.persons {
            let mut shown = person.shown();
            if let Some(name) = of_two.get(id) {
                shown.name.clone_from(name);
            }
            let same = self.written.get(id) == Some(&shown) && !self.again.contains(id);
            let file = if same || person.sequence >= MAX_SEQ {
                None
            } else {
                person.sequence += 1;
                person.apart = of_two.get(id).cloned().unwrap_or_default();
                Some(file(id, person.sequence, shown, self.now, entropy))
            };
            if before.persons.get(id) != Some(person) {
                events.push(Event::PersonWritten {
                    team_ref: team_ref.clone(),
                    person_id: id.clone(),
                    person: person.clone(),
                });
            }
            if let Some(file) = file {
                events.push(Event::BoardChanged {
                    team_ref: team_ref.clone(),
                    principal_ref: by.to_owned(),
                    changes: vec![file],
                });
            }
        }
        for (id, number) in &self.people.numbers {
            if before.numbers.get(id) != Some(number) {
                events.push(Event::PersonNumbered {
                    team_ref: team_ref.clone(),
                    person_id: id.clone(),
                    sequence: *number,
                });
            }
        }
        for (principal_ref, tie) in &self.people.ties {
            if before.ties.get(principal_ref) != Some(tie) {
                events.push(Event::PersonTied {
                    team_ref: team_ref.clone(),
                    principal_ref: principal_ref.clone(),
                    tie: tie.clone(),
                });
            }
        }
        if self.people.made && !before.made {
            events.push(Event::PeopleMade { team_ref });
        }
        events
    }

    /// Makes a new person of an installation, with its label and none of the past.
    fn new_person_of(&mut self, principal_ref: &str, entropy: &mut dyn Entropy) -> Result<String, Error> {
        let Some(of) = self.installations.get(principal_ref) else {
            return Err(Error::refused_value(
                "principal_ref",
                "an installation of the team",
            ));
        };
        let (label, key) = (of.label.clone(), of.key.clone());
        let waits = !self.people.ties.contains_key(principal_ref);
        // Where nobody has it as a label it is this one's from now on: what it was used for before, nothing says whose it was.
        let is_alone = self.called(&key).is_empty() && {
            let mut others = self.installations.iter().filter(|(of, _)| *of != principal_ref);
            !others.any(|(of, installation)| installation.key == key && !self.people.ties.contains_key(of))
        };
        // One that waits had the label to itself from the time the label was anybody's.
        let persons = self.people.persons.values();
        let shared = persons.filter_map(|person| person.label(&key));
        let since = shared.filter_map(|label| label.shared_from).min();
        let since = since.filter(|_| waits).unwrap_or(self.now);
        self.share(&key, since);
        let mut person = Person {
            name: label.clone(),
            labels: vec![Label {
                label,
                from: Some(since),
                shared_from: (!is_alone).then_some(since),
                ..Label::default()
            }],
            ..Person::default()
        };
        if key.is_empty() {
            person.labels.clear();
        }
        // What a colleague is shown by is a label like another, and shows nobody else.
        if key.is_empty() || self.is_given("", &key) {
            person.name = principal_ref.chars().take(SHORT_REFERENCE).collect();
        }
        // What it wrote while it waited is that person's.
        let waiting = self.people.waiting.get(principal_ref).cloned();
        let id = self
            .add(waiting.unwrap_or_default(), person, entropy)
            .ok_or_else(full)?;
        self.tie(principal_ref, &id, true);
        Ok(id)
    }

    /// Takes back that whom an installation's label had made is the person it is: a sign-in from it said so. A person
    /// that has an installation of its own said so by itself, and goes on waiting for the owner.
    fn unsay(&mut self, principal_ref: &str) {
        let was = self.people.person_of(principal_ref).map(str::to_owned);
        let (Some(was), Some(of)) = (was, self.installations.get(principal_ref)) else {
            return;
        };
        let persons = self.people.persons.iter();
        let same = persons.filter(|(id, person)| {
            let of_label = person.label(&of.key).is_some() || of.key.is_empty() && person.labels.is_empty();
            of_label && !self.is_tied(id) && self.is_said(id) == Some(was.as_str())
        });
        let same: Vec<String> = same.map(|(id, _)| id.clone()).collect();
        for id in same {
            if let Some(person) = self.people.persons.get_mut(&id) {
                person.said.clear();
            }
        }
    }

    /// The person an installation is, when they wait for the owner.
    fn who_waits(&self, principal_ref: &str) -> Option<String> {
        let id = self.people.person_of(principal_ref)?;
        let person = &self.people.persons[id];
        // A server before this one does not say that they do. It has a line for them all the same, and they are neither one
        // whom a label made nor one whom a board brought: of those a line says another thing.
        let of_label = |label: &Label| id_of_label(&self.team.team_ref, &label.label) == id;
        let unsaid = self.is_said(id).is_some() && person.brought == 0 && !person.labels.iter().any(of_label);
        (person.waits || unsaid).then(|| id.to_owned())
    }

    /// The owner says that a person is somebody of their own.
    fn stands(&mut self, id: &str) {
        if let Some(person) = self.people.persons.get_mut(id) {
            person.settled();
            person.known = true;
        }
        // After a server that did not know of it, the board can say that they wait where this one does not.
        self.again.insert(id.to_owned());
    }

    /// Makes one person another, in all it did and with all its installations.
    fn join(&mut self, into: &str, person_id: &str) {
        let answers = self.could_be(into).contains(person_id);
        let label = self.people.label_of(into).to_owned();
        // Whoever is known by the very name that is asked about is the answer, whoever else has it too.
        let is_known = !self.people.persons[person_id].waits
            && (self.is_tied(person_id) || self.team.has_account(person_id))
            && without_case(self.people.label_of(person_id)) == without_case(&label);
        let is_theirs: Vec<String> = self
            .people
            .ties
            .iter()
            .filter(|(_, tie)| self.people.now(&tie.person_id) == person_id)
            .map(|(principal_ref, _)| principal_ref.clone())
            .collect();
        let (mut called, mut says) = (None, None);
        self.rename(person_id, |person| {
            into.clone_into(&mut person.into);
            if person.waits {
                // Nobody had said that the name was theirs, so the one they are does not have it from them.
                person.name = label;
                person.labels.iter_mut().for_each(|label| label.shown = false);
            }
            person.settled();
            called = person.called.take();
            says = person.says.take();
        });
        if let Some(person) = self.people.persons.get_mut(into) {
            person.says = person.says.take().or(says);
        }
        // What was theirs in another tool is the other one's now. Who is not here yet stays so, unless one of the two is or was.
        let left = left_untied(self.team);
        let was_here = [into, person_id]
            .iter()
            .any(|id| self.is_tied(id) || self.team.has_account(id) || left.contains(*id));
        let away = self.people.persons.get_mut(person_id).map(|person| {
            let not_here = std::mem::take(&mut person.not_here);
            (std::mem::take(&mut person.elsewhere), not_here)
        });
        if let Some((elsewhere, not_here)) = away
            && let Some(person) = self.people.persons.get_mut(into)
        {
            person.is_also(elsewhere);
            person.not_here = (person.not_here || not_here) && !was_here;
        }
        let moves = called.as_ref().is_some_and(|called| {
            let is_free = self
                .people
                .persons
                .get(into)
                .is_some_and(|person| person.called.is_none());
            // The person who is joined is one of them already.
            let mut labels = self.people.all_of(into).flat_map(|person| {
                let labels = person.labels.iter().map(|label| &label.label);
                labels.chain([&person.name])
            });
            is_free && !labels.any(|label| self.is_whole_of_another(into, &called.name, label))
        });
        if moves {
            self.rename(into, |person| person.called = called);
        } else if let Some(called) = called
            && let Some(person) = self.people.persons.get_mut(into)
        {
            // It was a name of theirs, and is given to nobody else.
            person.had(called.name);
        }
        // Or it is, when nobody is left that they could be. Else it was about somebody else.
        if answers
            && (is_known || self.could_be(into).is_empty())
            && let Some(person) = self.people.persons.get_mut(into)
        {
            person.settled();
            person.known = true;
        }
        // The name they have stands in place of the other one's labels too from now on.
        self.rename(into, |_| ());
        // A file of either could keep the board's readers from taking the two for one.
        self.again.extend([into.to_owned(), person_id.to_owned()]);
        for principal_ref in is_theirs {
            self.tie(&principal_ref, into, true);
        }
    }

    /// The names of those who are not here yet and whose name means somebody else too. Where the other is known from the same
    /// tool as well, each has the name they sign in with there behind it, which is one person's alone; else the tool, until the
    /// owner says whether the two are one.
    fn told_apart(&self) -> BTreeMap<String, String> {
        let mut names = BTreeMap::new();
        let mut there: BTreeMap<(&str, String), BTreeSet<&str>> = BTreeMap::new();
        for (id, person) in &self.people.persons {
            for of in &person.elsewhere {
                let of = (of.tool.as_str(), without_case(&of.shown));
                there.entry(of).or_default().insert(self.people.now(id));
            }
        }
        for (id, person) in self.people.persons.iter().filter(|(_, person)| person.not_here) {
            let name = person.shown_name();
            let Some(from) = person.elsewhere.first() else {
                continue;
            };
            let key = without_case(name);
            // Somebody who joined under that name waits for the owner, and is asked by it meanwhile. It is read from who was
            // given an id to wait with, which a file says no sooner than this does.
            let mut waiting = self
                .people
                .waiting
                .keys()
                .filter(|of| !self.people.ties.contains_key(*of));
            let is_awaited = waiting.any(|of| self.installations.get(of).is_some_and(|of| of.key == key));
            let can_mean = self.can_mean(&key);
            let mut others = can_mean.iter().filter(|of| *of != id);
            let is_from_there = |of: &str| {
                let mut elsewhere = self.people.persons[of].elsewhere.iter();
                elsewhere.any(|of| of.tool == from.tool)
            };
            let alike = there.get(&(from.tool.as_str(), key));
            let is_alike_there = alike.is_some_and(|alike| alike.iter().any(|of| of != id))
                || others.clone().any(|of| is_from_there(of));
            if is_alike_there && !from.name.is_empty() {
                names.insert(id.clone(), with_behind(name, &from.name));
            } else if is_alike_there || is_awaited || others.next().is_some() {
                names.insert(id.clone(), with_behind(name, tool_name(&from.tool)));
            }
        }
        names
    }

    /// Those whom a tool shows by one name, and for whom it has no name to sign in with, get a number each: first whoever was known from
    /// there before, then `new`, by their ids there and in this order.
    fn number(&mut self, new: &[String]) {
        /// Where in `new` somebody is, the person, and where in what is known of them from elsewhere.
        type At = (Option<usize>, String, usize);
        let mut alike: BTreeMap<(String, String), Vec<At>> = BTreeMap::new();
        for (id, person) in &self.people.persons {
            for (at, of) in person.elsewhere.iter().enumerate() {
                if of.name.is_empty() || nth_there(&of.tool, &of.name).is_some() {
                    let nth = new.iter().position(|id| *id == of.id);
                    let key = (of.tool.clone(), without_case(&of.shown));
                    alike.entry(key).or_default().push((nth, id.clone(), at));
                }
            }
        }
        for ((tool, _), mut all) in alike.into_iter().filter(|(_, all)| all.len() > 1) {
            all.sort();
            let name = |(_, id, at): &At| self.people.persons[id].elsewhere[*at].name.clone();
            let had: Vec<String> = all.iter().map(name).collect();
            let had: Vec<&str> = had.iter().map(String::as_str).collect();
            for ((_, id, at), name) in all.iter().zip(numbered_there(&tool, &had)) {
                if let Some(person) = self.people.persons.get_mut(id) {
                    person.elsewhere[*at].name = name;
                }
            }
        }
    }

    /// Whom a file says the person is, when that is another person of the team.
    fn is_said(&self, id: &str) -> Option<&str> {
        let said = &self.people.persons[id].said;
        let said = self
            .people
            .persons
            .contains_key(said)
            .then(|| self.people.now(said))?;
        (self.people.now(id) == id && said != id && !self.is_entry(said)).then_some(said)
    }

    /// Whom the owner is asked of a person: whom something says they are, and of one who waits, where nothing says which, each
    /// that a label or the name of theirs can mean, or could when they were asked about. Others who wait are among them only where there is nobody else.
    fn could_be(&self, id: &str) -> BTreeSet<&str> {
        let person = &self.people.persons[id];
        let said = self.is_said(id);
        if said.is_some() || !person.waits || self.people.now(id) != id {
            return said.into_iter().collect();
        }
        let labels = person.labels.iter().map(|label| &label.label);
        let keys = labels.chain([&person.name]).map(|label| without_case(label));
        let asked = person.asked.iter().map(|of| self.people.now(of));
        let others = keys.flat_map(|key| self.can_mean(&key)).chain(asked);
        let others = others.filter(|of| *of != id && !self.is_entry(of));
        let (waiting, known): (BTreeSet<_>, BTreeSet<_>) =
            others.partition(|of| self.people.persons[*of].waits);
        if known.is_empty() { waiting } else { known }
    }

    /// What a person calls themselves: the label of their installation where the board shows them by the start of its reference,
    /// because the label is what a colleague is shown by.
    fn typed_by(&self, id: &str) -> &str {
        let person = &self.people.persons[id];
        let is_reference = |(principal_ref, tie): &(&String, &Tie)| {
            self.people.now(&tie.person_id) == id
                && person.name.len() == SHORT_REFERENCE
                && principal_ref.starts_with(&person.name)
        };
        let label = self
            .people
            .ties
            .iter()
            .find(is_reference)
            .and(person.labels.first());
        label.map_or(&person.name, |label| &label.label)
    }

    /// Whether a word that an installation is that person's gives the owner's place to something that has none: the installation
    /// of an owner, or a person who has more here than the installation that owns the team. Where that installation is all they
    /// have, as after a move, nothing comes to it.
    fn gives_owners_place(&self, principal_ref: &str, person_id: &str) -> bool {
        let (person, installation) = (
            self.team.is_owner_person(person_id),
            self.team.is_owner_installation(principal_ref),
        );
        person && !installation || installation && !person && self.team.can_act(person_id)
    }

    /// What waits for an owner: first what a confirmation of the whole list takes, and then the installations. A line that
    /// would give somebody an owner's place is never taken with the whole list.
    fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut installed: BTreeMap<&str, usize> = BTreeMap::new();
        for of in self.installations.values().filter(|of| of.active) {
            *installed.entry(&of.key).or_default() += 1;
        }
        // By label, how many persons go by it, and from when the first of them has it.
        let mut called: BTreeMap<&str, (usize, Option<Timestamp>)> = BTreeMap::new();
        for (key, holders) in &self.holders {
            let theirs = holders.iter().filter_map(|id| self.people.persons[id].label(key));
            let first = theirs.map(|label| label.from).min().flatten();
            called.insert(key, (self.called(key).len(), first));
        }
        // How many labels each person has, those of the persons that turned out to be them included.
        let mut labels: BTreeMap<&str, usize> = BTreeMap::new();
        for (key, holders) in &self.holders {
            let goes_by = |id: &&String| self.people.persons[*id].label(key).is_some();
            let of: BTreeSet<&str> = holders
                .iter()
                .filter(goes_by)
                .map(|id| self.people.now(id))
                .collect();
            of.into_iter().for_each(|id| *labels.entry(id).or_default() += 1);
        }
        for (principal_ref, called) in self.asked_of_each() {
            let of = &self.installations[principal_ref];
            for id in &called {
                lines.push(Line {
                    apart: installed[of.key.as_str()] > 1
                        || called.len() > 1
                        || !self.goes_by(id, &of.key)
                        || labels.get(id.as_str()).is_some_and(|labels| *labels > 1)
                        || self.is_said(id).is_some()
                        || self.gives_owners_place(principal_ref, id),
                    ..Line::new(principal_ref, id, &of.label, of.joined_at)
                });
            }
        }
        for id in self.people.persons.keys() {
            // A person that is another cannot be parted again, so each such line is confirmed by itself.
            for into in self.could_be(id) {
                lines.push(Line {
                    apart: true,
                    // Its key names both, so that it is no key of the label's past.
                    key: Line::new(into, id, "", Timestamp(0)).key,
                    into: into.to_owned(),
                    ..Line::new("", id, self.typed_by(id), Timestamp(0))
                });
            }
        }
        let mut pasts = BTreeSet::new();
        for (id, person) in &self.people.persons {
            for label in &person.labels {
                let key = without_case(&label.label);
                let (Some(from), Some(first)) = (label.from, label.first) else {
                    continue;
                };
                let (called, earliest) = called[key.as_str()];
                let id = self.people.now(id);
                let theirs = earliest.is_some_and(|earliest| first < earliest);
                if first < from && theirs && pasts.insert((id, key.clone())) {
                    lines.push(Line {
                        apart: installed
                            .get(key.as_str())
                            .is_some_and(|installed| *installed > 1)
                            || called > 1
                            || labels.get(id).is_some_and(|labels| *labels > 1),
                        ..Line::new("", id, &label.label, from)
                    });
                }
            }
        }
        lines.sort_by_key(|line| (line.apart, line.principal_ref.is_empty(), line.into.is_empty()));
        lines
    }
}

impl Installation {
    fn new(label: &str, joined_at: Timestamp, active: bool) -> Self {
        let label = clean_label(label);
        Self {
            key: without_case(&label),
            label,
            joined_at,
            active,
        }
    }
}

/// The change file that states a person.
fn file(id: &str, sequence: i64, person: board::Person, now: Timestamp, entropy: &mut dyn Entropy) -> Change {
    let at = instant(now);
    let change = Read {
        v: VERSION,
        item: id.to_owned(),
        seq: sequence,
        at,
        person: Some(Box::new(person)),
        ..Read::default()
    };
    let mut random = [0; 4];
    entropy.fill(&mut random);
    let mut content = serde_json::to_string(&change).unwrap_or_default();
    content.push('\n');
    Change {
        path: format!(
            "people/{id}/{sequence:09}-{:013}-{}.json",
            at.millis(),
            hex(&random)
        ),
        content,
    }
}

/// One thing that waits for the owner: that an installation is a person, that a person is another, as a file of a
/// team that moved in says, or that what a label did before a person had it was that person's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// What names it: the same for as long as it waits.
    pub key: String,
    /// The installation; empty for the two others.
    pub principal_ref: String,
    /// The person that this one is; empty for the two others.
    pub into: String,
    /// The person.
    pub person_id: String,
    /// The label.
    pub label: String,
    /// When the installation joined, or until when the past goes.
    pub at: Timestamp,
    /// Whether a confirmation of the whole list leaves it out.
    pub apart: bool,
}

impl Line {
    fn new(principal_ref: &str, person_id: &str, label: &str, at: Timestamp) -> Self {
        let mut key = sha256_hex(&format!("{principal_ref}\n{person_id}\n{}", without_case(label)));
        key.truncate(8);
        Self {
            key,
            principal_ref: principal_ref.to_owned(),
            into: String::new(),
            person_id: person_id.to_owned(),
            label: label.to_owned(),
            at,
            apart: false,
        }
    }
}

/// What an installation that arrives changes about the team's people. A team whose board is not on the server has
/// none, and nothing is asked of it.
#[must_use]
pub fn arrive(team: &Team, who: Arrival<'_>, now: Timestamp, entropy: &mut dyn Entropy) -> Vec<Event> {
    let key = without_case(&clean_label(who.label));
    let person = team.people.person_of(who.principal_ref);
    let person = person.and_then(|id| team.people.persons.get(id));
    let known = person.is_some_and(|person| person.label(&key).is_some());
    if !team.people.made || known && !who.relabelled {
        return Vec::new();
    }
    let mut work = Work::new(team, now);
    let of = work.installations.entry(who.principal_ref.to_owned());
    let of = of.or_insert_with(|| Installation::new("", now, true));
    let label = Installation::new(who.label, of.joined_at, true);
    *of = label;
    if who.relabelled {
        // The team has the new label already, so nothing else shows that who is told apart by it was not until now.
        let persons = work.people.persons.iter();
        let named = persons.filter(|(_, person)| person.not_here && without_case(person.shown_name()) == key);
        work.again = named.map(|(id, _)| id.clone()).collect();
    }
    work.arrive(who, now, entropy);
    work.wait_for_nobody(entropy);
    work.events("", entropy)
}

/// What a push changes about them; its first one makes them.
#[must_use]
pub fn push(team: &Team, seen: &Seen, now: Timestamp, entropy: &mut dyn Entropy) -> Vec<Event> {
    let mut work = Work::new(team, now);
    if team.people.made {
        work.see(seen, entropy);
        work.wait_for_nobody(entropy);
        work.wait();
    } else {
        work.make(seen, entropy);
    }
    work.events("", entropy)
}

/// Everybody whom an installation that is in the team and waits for the owner can be, by what the owner is asked of it.
pub(crate) fn may_be_here(team: &Team) -> BTreeSet<String> {
    let mut active = team.members.iter().filter(|(_, member)| member.active);
    if active.all(|(principal_ref, _)| team.people.ties.contains_key(principal_ref)) {
        return BTreeSet::new();
    }
    let work = Work::new(team, Timestamp(0));
    work.asked_of_each().into_values().flatten().collect()
}

/// Everybody who goes by the label of an installation that is in the team no more and that nobody was said to be.
pub(crate) fn left_untied(team: &Team) -> BTreeSet<String> {
    let members = team.members.iter();
    let left = members.filter(|(of, member)| !member.active && !team.people.ties.contains_key(*of));
    let labels: BTreeSet<String> = left
        .map(|(_, member)| without_case(&clean_label(&member.human_label)))
        .collect();
    let persons = team.people.persons.iter();
    let theirs = persons.filter(|(_, person)| {
        let mut own = person.labels.iter();
        own.any(|label| labels.contains(&without_case(&label.label)))
    });
    theirs.map(|(id, _)| team.people.now(id).to_owned()).collect()
}

/// A person that somebody invited: a name, and nothing done yet. In a name that means somebody already they wait for the
/// owner, as an installation that joins so does. The other half of the answer is their id.
///
/// # Errors
/// `conflict` when the team can have no more persons.
pub fn invited(
    team: &Team,
    name: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<(Vec<Event>, String), Error> {
    let mut work = Work::new(team, now);
    let person = Person {
        name: name.to_owned(),
        waits: !work.can_mean(&without_case(name)).is_empty(),
        ..Person::default()
    };
    let id = work.add(String::new(), person, entropy).ok_or_else(full)?;
    Ok((work.events("", entropy), id))
}

/// Somebody as another tool knows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The tool's word, their id there and the name they sign in with.
    pub elsewhere: board::PersonElsewhere,
    /// The name they are shown by there.
    pub name: String,
    /// The person of the team who they are by the owner's word, empty for nobody of it; none where nothing was said, and they are
    /// who they were.
    pub is: Option<String>,
}

/// The persons that those of another tool are, by their ids there. Whoever has none yet is a new one, who is not here yet
/// and goes by no label, so that nobody who joins under their name becomes them without the owner's word. Whoever the team
/// has no room for is left out.
pub fn known_elsewhere(
    team: &Team,
    all: &[Known],
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> (Vec<Event>, BTreeMap<String, String>) {
    let mut work = Work::new(team, now);
    let mut are = BTreeMap::new();
    let mut new = Vec::new();
    for one in all {
        let Some(elsewhere) = board::PersonElsewhere::clean(vec![one.elsewhere.clone()]).pop() else {
            continue;
        };
        let name = clean_label(&one.name);
        let name = if name.is_empty() {
            elsewhere.name.clone()
        } else {
            name
        };
        if name.is_empty() {
            continue;
        }
        let elsewhere = board::PersonElsewhere {
            shown: name.clone(),
            ..elsewhere
        };
        let mut persons = work.people.persons.iter();
        let had = persons.find(|(_, person)| {
            let mut of = person.elsewhere.iter();
            of.any(|of| of.is(&elsewhere.tool, &elsewhere.id))
        });
        if had.is_none() {
            new.push(elsewhere.id.as_str().to_owned());
        }
        let mut had = had.map(|(id, _)| work.people.now(id).to_owned());
        let said = one.is.as_ref().filter(|is| work.people.persons.contains_key(*is));
        let said = said.map(|is| work.people.now(is).to_owned());
        let said = said.filter(|is| !work.is_entry(is));
        // One person here can be so many there, and whoever comes after that is left as they are.
        let has_room = |is: &String| {
            let had = &work.people.persons[is].elsewhere;
            had.len() < MAX_TOOLS_OF_PERSON || had.iter().any(|of| of.is(&elsewhere.tool, &elsewhere.id))
        };
        let said = said.filter(has_room);
        let is_nobody = one.is.as_ref().is_some_and(String::is_empty);
        // Whoever was known from there alone, and turns out to be somebody of the team, brings what was given to them.
        if let (Some(from), Some(into)) = (&had, &said)
            && from != into
            && let Some(person) = work.people.persons.get(from)
            && person.not_here
            && person.elsewhere.len() == 1
        {
            work.join(into, from);
            had = Some(into.clone());
        }
        if let Some(person) = had.as_ref().and_then(|had| work.people.persons.get_mut(had))
            && (said.is_some() && said != had || is_nobody && !person.not_here)
        {
            person
                .elsewhere
                .retain(|of| !of.is(&elsewhere.tool, &elsewhere.id));
            had = None;
        }
        let id = match said.or(had) {
            Some(id) => id,
            None if work.people.persons.len() < MOST_FROM_THE_BOARD => {
                let person = Person {
                    name: name.clone(),
                    not_here: true,
                    ..Person::default()
                };
                let Some(id) = work.add(String::new(), person, entropy) else {
                    continue;
                };
                id
            }
            None => continue,
        };
        let there = elsewhere.id.clone();
        // Two of there who are one here go by the name of the first.
        let person = &work.people.persons[&id];
        let first = person.elsewhere.first();
        let is_first = first.is_none_or(|first| first.is(&elsewhere.tool, &elsewhere.id));
        if person.not_here && is_first && person.name != name {
            work.rename(&id, |person| person.name = name);
        }
        if let Some(person) = work.people.persons.get_mut(&id) {
            person.is_also(vec![elsewhere]);
        }
        are.insert(there, id);
    }
    work.number(&new);
    (work.events("", entropy), are)
}

/// Somebody signs in as a person who was not here yet, if they were not.
pub(crate) fn comes(team: &Team, person_id: &str, now: Timestamp, entropy: &mut dyn Entropy) -> Vec<Event> {
    let mut work = Work::new(team, now);
    match work.people.persons.get_mut(person_id) {
        Some(person) if person.not_here => person.not_here = false,
        _ => return Vec::new(),
    }
    work.events("", entropy)
}

/// Whether the name means somebody of the team already: whoever is invited so waits for the owner.
#[must_use]
pub fn is_meant(team: &Team, name: &str, now: Timestamp) -> bool {
    !Work::new(team, now).can_mean(&without_case(name)).is_empty()
}

/// A name for a person, or what is said of them, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    /// The person; empty for whoever asks.
    pub person_id: String,
    /// The name, empty to take the one they have from them; none where only `says` was asked for.
    pub name: Option<String>,
    /// What is said of them, empty to take it from them; none to leave it.
    pub says: Option<String>,
}

impl Naming {
    /// Reads what is said of somebody, and a name with it where there is one: the app's window has both.
    ///
    /// # Errors
    /// What the two below refuse.
    pub fn read(document: &Document) -> Result<Self, Error> {
        let said = Self::read_says(document)?;
        if document.named_text("name")?.is_none() {
            return Ok(said);
        }
        Ok(Self {
            says: said.says,
            ..Self::read_name(document)?
        })
    }

    /// Reads a name. None at all takes the one they have from them.
    ///
    /// # Errors
    /// `invalid_input` when it has nothing to read in it.
    pub fn read_name(document: &Document) -> Result<Self, Error> {
        let asked = document.named_text("name")?.unwrap_or_default();
        let name = clean_label(&asked);
        if name.is_empty() && !asked.is_empty() {
            let refused = Error::refused_value("name", "a name with something to read in it");
            return Err(refused.with("reason", "nothing_to_read"));
        }
        Ok(Self {
            person_id: document.named_text("person_id")?.unwrap_or_default(),
            name: Some(name),
            says: None,
        })
    }

    /// Reads what is said of somebody. An empty one takes it from them, and it has to be there.
    ///
    /// # Errors
    /// `invalid_input` when it has nothing to read in it, is too long or has a credential's form.
    pub fn read_says(document: &Document) -> Result<Self, Error> {
        let asked = document
            .named_text("says")?
            .ok_or_else(|| Error::required("says"))?;
        let says = line(&asked);
        let count = says.chars().count();
        if count > board::MAX_SAYS {
            return Err(Error::too_long("says", board::MAX_SAYS, count, "codepoints"));
        }
        if says.is_empty() && !asked.trim().is_empty() {
            let refused = Error::refused_value("says", "a description with something to read in it");
            return Err(refused.with("reason", "nothing_to_read"));
        }
        if carries_credential(&says) {
            return Err(Error::secret_shaped("says"));
        }
        Ok(Self {
            person_id: document.named_text("person_id")?.unwrap_or_default(),
            name: None,
            says: Some(says),
        })
    }
}

/// Gives a person a name to be shown with, or with an empty one takes it from them, so that their label is shown again. The same with
/// what is said of them. What is none stays.
/// `by` is the installation that asks, and nobody for the app, `by_person` the person it is, when that is known, and
/// `is_owner` whether it is the team's owner who asks.
///
/// # Errors
/// `invalid_input` when it is nobody of the team, and `conflict` when somebody else on the board has the name or goes by
/// it, or did.
pub fn name(
    team: &Team,
    (by, by_person, is_owner): (&str, &str, bool),
    asked: &Naming,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Vec<Event>, Error> {
    let person_id = asked.person_id.as_str();
    if !team.people.persons.contains_key(person_id) {
        return Err(Error::refused_value("person_id", "a person of the team"));
    }
    let mut work = Work::new(team, now);
    let person_id = team.people.now(person_id);
    if asked.says.as_deref() == Some("") && team.people.persons[person_id].says.is_none() {
        // The board can have a line that this server knows nothing of: one from before 0.77.0 ran on its data in between.
        work.again.insert(person_id.to_owned());
    }
    if let Some(says) = asked.says.as_deref()
        && let Some(person) = work.people.persons.get_mut(person_id)
        && person.says.as_ref().map_or("", |had| &had.name) != says
    {
        // What a gateway is said to be by itself is nobody's word.
        let is_default = person
            .gateway
            .as_ref()
            .is_some_and(|gateway| gateway.says == says);
        person.says = (!says.is_empty() && !is_default).then(|| Called {
            name: says.to_owned(),
            by: by_person.to_owned(),
            at: now,
        });
    }
    let Some(name) = asked.name.as_deref() else {
        return Ok(work.events(by, entropy));
    };
    // The name, and as a line has it that says whose word something is, with each label they may go by again.
    let keys = team.people.keys_as(person_id, name);
    let is_one = |had: &str| keys.contains(&without_case(had));
    // An address is shown by what is before its at sign, unless that is so of two: then nobody is shown by it, and the owner
    // can give it to one of them. Anybody can take such a label, so nobody can say so of themselves.
    let is_short = |label: &String| short_key(label).is_some_and(|short| short == without_case(name));
    let labels_of = |person: &Person| person.labels.iter().any(|label| is_short(&label.label));
    let is_own = is_owner && team.people.all_of(person_id).any(labels_of);
    // Somebody who came in that name of theirs, or is invited so, and of whom the owner has not spoken does not take it from them.
    let is_theirs = team.people.all_of(person_id).any(|person| person.is_theirs(name));
    let has = |id: &str, person: &Person| {
        if is_theirs && team.people.persons[team.people.now(id)].waits {
            return false;
        }
        if !is_own && labels_of(person) {
            return true;
        }
        let labels = person.labels.iter().map(|label| &label.label);
        // What a gateway is called by itself is a name that somebody else can have.
        let own = gateway_of(&team.team_ref, id).is_none().then_some(&person.name);
        let mut had = person.was_called.iter().chain(labels).chain(own);
        had.any(|had| is_one(had)) || team.people.given_keys(id).iter().any(|had| keys.contains(had))
    };
    let mut others = team
        .people
        .persons
        .iter()
        .filter(|(id, _)| team.people.now(id) != person_id);
    let mut links = team.access.links.values();
    let is_invited =
        !is_theirs && links.any(|link| link.person_id.is_empty() && link.ends_at > now && is_one(&link.name));
    if !name.is_empty() && (is_invited || others.any(|(id, person)| has(id, person))) {
        return Err(Error::conflict(
            "somebody else on the board has that name, or goes by it",
            "name_taken",
        ));
    }
    let person = &team.people.persons[person_id];
    if person.shown_name() != name {
        // Their own label is no given name, and neither is what a gateway is called by itself.
        let called = (!name.is_empty() && person.name != name).then(|| Called {
            name: name.to_owned(),
            by: by_person.to_owned(),
            at: now,
        });
        if let Some(was) = &person.called
            && let Some(person) = work.people.persons.get_mut(person_id)
        {
            person.had(was.name.clone());
        }
        work.rename(person_id, |person| person.called = called);
        work.wait_for_nobody(entropy);
    }
    Ok(work.events(by, entropy))
}

/// Says which installations of the team are gateways of the server's own: those in `running`, and of a kind that is not among
/// them, that there is no such gateway any more, where that is `all` there are. Nobody else says so, neither a label nor a session.
#[must_use]
pub fn gateways(team: &Team, said: &Gateways, now: Timestamp, entropy: &mut dyn Entropy) -> Vec<Event> {
    if !team.people.made {
        return Vec::new();
    }
    // The installation that owns the team is a person's, whatever the server runs by it.
    let is_one =
        |principal_ref: &str| team.members.contains_key(principal_ref) && team.owner() != Some(principal_ref);
    let own_of = |carries: Carries| -> BTreeSet<&str> {
        let entry = team.people.persons.get(&id_of_gateway(&team.team_ref, carries));
        let before = entry.and_then(|person| person.gateway.as_ref());
        let before = before.into_iter().flat_map(|gateway| &gateway.own);
        let said = said.running.iter().chain(&said.had);
        let said = said.filter(|(_, of)| **of == carries).map(|(of, _)| of);
        let all = before.chain(said).map(String::as_str);
        all.filter(|principal_ref| is_one(principal_ref)).collect()
    };
    let has_entry = |carries: &Carries| {
        let id = id_of_gateway(&team.team_ref, *carries);
        team.people.persons.contains_key(&id) || own_of(*carries).iter().any(|of| team.active(of))
    };
    if !Carries::ALL.iter().any(has_entry) {
        return Vec::new();
    }
    let mut work = Work::new(team, now);
    work.is_beyond = true;
    let mut apart = Vec::new();
    let entries = work.entries.clone();
    let of_any: BTreeSet<&str> = Carries::ALL.into_iter().flat_map(own_of).collect();
    // Every entry that is missing is made first, so that two gateways that were joined with each other are each their own.
    let mut alone: Vec<Vec<String>> = Vec::new();
    for (id, carries) in &entries {
        let mut own = own_of(*carries);
        if !own.iter().any(|of| team.active(of)) {
            own.clear();
        }
        alone.push(work.make_entry(id, *carries, &own, entropy));
    }
    work.part_entries(&mut apart);
    for ((id, carries), mut alone) in entries.into_iter().zip(alone) {
        let own = own_of(carries);
        // A word about one gateway says nothing of which installations are another's: an older server can have lost that meanwhile.
        if said.is_of(carries) {
            if work.people.persons.contains_key(&id) && work.is_mixed(&id, &of_any) {
                alone.extend(work.set_apart(&id, &of_any, &mut apart, entropy));
            }
            work.run_by(&id, &own);
        }
        let mut running = said.running.iter().filter(|(_, of)| **of == carries);
        let is_running = running.any(|(of, _)| own.contains(of.as_str()) && team.active(of));
        let is_there = is_running || !said.all && own.iter().any(|of| team.active(of));
        if let Some(person) = work.people.persons.get_mut(&id)
            && (said.is_of(carries) || person.gateway.is_some())
        {
            let had = person.gateway.take();
            let was_over = had.as_ref().is_some_and(|gateway| gateway.ended);
            person.gateway = Some(Gateway {
                own: own.into_iter().map(str::to_owned).collect(),
                apart: had.and_then(|had| had.apart),
                // What had ended begins again only where the server runs it.
                ..Gateway::new(carries, !is_there || was_over && !is_running)
            });
            carries.name().clone_into(&mut person.name);
            // Whoever can be what the gateway was, an owner is told so of, with the command, and nothing else.
            alone.retain(|of| !work.was_gateway(&id, of));
            alone.sort();
            alone.dedup();
            let person = work.people.persons.get_mut(&id);
            if let Some(gateway) = person.and_then(|person| person.gateway.as_mut())
                && !alone.is_empty()
            {
                gateway.apart = Some(Apart {
                    persons: alone,
                    at: now,
                });
            }
        }
    }
    if work.people == team.people && apart.is_empty() {
        return Vec::new();
    }
    work.wait_for_nobody(entropy);
    let (held, accounts) = work.accounts_through();
    let mut events = work.events("", entropy);
    events.extend(held);
    events.extend(apart);
    // What stands on an installation's tie is let go of when it loses it: a person is there before anything comes to them, their
    // account and their own computers come first, whoever turned out to be the gateway is led there after that, and an entry is no
    // owner any more when everybody has what is theirs.
    events.sort_by_key(|event| match event {
        Event::PersonWritten { person, .. } if !person.into.is_empty() => {
            4 + i32::from(person.said == person.into)
        }
        Event::TeamOwnerSet { is: false, .. } => 6,
        Event::AccountLetIn { .. } | Event::TeamOwnerSet { .. } | Event::LinkEnded { .. } => 1,
        Event::PersonTied {
            principal_ref, tie, ..
        } if tie.confirmed && team.active(principal_ref) => 2,
        Event::PersonTied { .. } => 3,
        _ => 0,
    });
    events.extend(accounts);
    events
}

/// Who was set apart from a gateway of which team, where that event of that moment says so.
#[must_use]
pub fn set_apart(event: &Event, at: Timestamp) -> Option<(&str, Carries, &[String])> {
    let Event::PersonWritten { team_ref, person, .. } = event else {
        return None;
    };
    let gateway = person.gateway.as_ref()?;
    let apart = gateway.apart.as_ref().filter(|apart| apart.at == at)?;
    Some((team_ref, gateway.carries, &apart.persons))
}

/// A sign-in says for certain that an installation is a person. The person that only its label made of it is `alone`:
/// when nobody else is that one, the owner is shown the two as one, until they say so. The sign-in joins nobody, because
/// a join cannot be undone and whoever signed in may have said yes to a colleague's link.
#[must_use]
pub fn signed_in(
    team: &Team,
    principal_ref: &str,
    person_id: &str,
    alone: Option<&str>,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Vec<Event> {
    let mut work = Work::new(team, now);
    let Some(of) = work.installations.get(principal_ref) else {
        return Vec::new();
    };
    let (label, key, joined_at) = (of.label.clone(), of.key.clone(), of.joined_at);
    // Of whom the owner has said that they are somebody of their own, nobody is asked again, and neither of who had an
    // installation before: it has gone with another account, or left.
    let had_one = team
        .people
        .all_of(person_id)
        .any(|person| !person.labels.is_empty());
    let is_first = !had_one && !work.is_tied(person_id) && !team.people.persons[person_id].known;
    work.tie(principal_ref, person_id, true);
    let alone = alone.filter(|alone| !work.is_tied(alone) && work.is_said(person_id) != Some(alone));
    if let Some(person) = alone.and_then(|alone| work.people.persons.get_mut(alone)) {
        person_id.clone_into(&mut person.said);
    }
    // Somebody was invited in a colleague's name, and nobody has said yet that this is not who joins here. Whom the
    // installation was until now is no such colleague.
    let name = without_case(work.people.label_of(person_id));
    let was = team.people.person_of(principal_ref);
    let mut called = work.can_mean(&name);
    let is_alones = alone.is_some_and(|alone| called.contains(alone));
    called.retain(|id| *id != person_id && Some(*id) != was);
    let one = called.first().map(|id| (*id).to_owned());
    let (called_is_empty, is_one) = (called.is_empty(), called.len() == 1);
    if is_first
        && let Some(one) = one
        && let Some(person) = work.people.persons.get_mut(person_id)
    {
        if person.said.is_empty() && is_one {
            person.said = one;
        }
        person.waits = true;
    }
    // Somebody who was invited in that name and turns out to be at the very machine of the one who has it is asked about
    // once: whether that one is them.
    let is_theirs = is_alones && alone.is_some_and(|alone| !work.people.persons[alone].waits);
    if is_first
        && is_theirs
        && called_is_empty
        && let Some(person) = work.people.persons.get_mut(person_id)
        && person.waits
    {
        person.settled();
    }
    // What the label did until now stays that one's, whatever the owner says.
    let since = if alone.is_some() { now } else { joined_at };
    if !key.is_empty() && !work.goes_by(person_id, &key) {
        let shared_from = work.is_shared(person_id, &key).then_some(since);
        if shared_from.is_some() {
            work.share(&key, since);
        }
        if let Some(person) = work.people.persons.get_mut(person_id)
            && person.labels.len() < board::MAX_PERSON_LABELS
        {
            person.labels.push(Label {
                label: label.clone(),
                from: Some(since),
                shared_from,
                ..Label::default()
            });
            work.holds(person_id, &label);
        }
    }
    if !key.is_empty() {
        work.settle(&key);
    }
    work.events("", entropy)
}

/// A sign-in says that an installation is nobody the team knows: a new person, with its label and none of the past.
/// One that waited for the owner is shown to them as the one person who goes by its label, until they say so. Others
/// who are shown to them already are no second one: each of two newcomers with a label has a line. One that only its
/// label had tied to a person is asked about for that person as well: whoever signed in from it has another account than they.
///
/// # Errors
/// `conflict` when the team can have no more persons.
pub fn stands_alone(
    team: &Team,
    principal_ref: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<(Vec<Event>, String), Error> {
    let mut work = Work::new(team, now);
    let key = work
        .installations
        .get(principal_ref)
        .map_or_else(String::new, |of| of.key.clone());
    let was = team.people.person_of(principal_ref);
    let is_owners = was.is_some() && team.owner() == Some(principal_ref);
    let mut called = if is_owners {
        BTreeSet::new()
    } else {
        work.asked_still(&key)
    };
    called.extend(was.map(str::to_owned));
    let called: Vec<String> = called.into_iter().collect();
    let id = work.new_person_of(principal_ref, entropy)?;
    let settled = |id: &&String| {
        let person = &work.people.persons[*id];
        person.said.is_empty() && !person.waits || !work.is_tied(id)
    };
    let settled: Vec<&String> = called.iter().filter(settled).collect();
    let one = match (&called[..], &settled[..]) {
        ([one], _) => Some(one.clone()),
        (_, [one]) => Some((*one).clone()),
        _ => None,
    };
    if !called.is_empty()
        && let Some(person) = work.people.persons.get_mut(&id)
    {
        person.said = one.unwrap_or_default();
        // The owner is asked whether they are who they were, and is nobody whom they have to confirm.
        person.waits = !is_owners;
        if person.waits {
            // They stay the question, also where none of them has the name as it is any more.
            person.asked = called.into_iter().collect();
        }
    }
    Ok((work.events("", entropy), id))
}

fn full() -> Error {
    Error::conflict("the team has as many people as one may have", "people")
}

fn acted(team: &Team, by: &str, move_done: bool) -> Event {
    Event::PeopleSettled {
        team_ref: team.team_ref.clone(),
        principal_ref: by.to_owned(),
        move_done,
    }
}

/// What the owner confirms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Confirmation {
    /// The lines, by their keys.
    pub lines: Vec<String>,
    /// Every line that does not stand apart.
    pub all: bool,
    /// That everyone has moved in: a new label ties its installation from now on.
    pub move_done: bool,
}

impl Confirmation {
    /// Reads what a request confirms.
    ///
    /// # Errors
    /// `invalid_input` when a member is not what it has to be.
    pub fn read(document: &Document) -> Result<Self, Error> {
        Ok(Self {
            lines: if document.has_value("lines") {
                document.required_ids("lines")?
            } else {
                Vec::new()
            },
            all: document.named_boolean("all")?.unwrap_or(false),
            move_done: document.named_boolean("move_done")?.unwrap_or(false),
        })
    }
}

/// Confirms lines of the list, and hands back which.
///
/// # Errors
/// `invalid_input` when a line is not in the list. Nothing is confirmed then.
pub fn confirm(
    team: &Team,
    by: &str,
    request: &Confirmation,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<(Vec<Event>, Vec<Line>), Error> {
    let mut work = Work::new(team, now);
    let lines = work.lines();
    if !request
        .lines
        .iter()
        .all(|key| lines.iter().any(|line| line.key == *key))
    {
        return Err(Error::refused_value("lines", "lines that wait for an owner"));
    }
    let chosen = |line: &Line| request.lines.contains(&line.key) || request.all && !line.apart;
    let mut confirmed: Vec<Line> = Vec::new();
    let mut claimed = BTreeSet::new();
    let mut joined = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for line in lines.into_iter().filter(chosen) {
        let key = without_case(&line.label);
        if !line.into.is_empty() && !joined.insert(line.person_id.clone()) {
            return Err(Error::refused_value("lines", "one person for each who waits"));
        }
        if line.into.is_empty() {
            let of_label = if line.principal_ref.is_empty() {
                key.as_str()
            } else {
                ""
            };
            if !claimed.insert((line.principal_ref.clone(), of_label.to_owned())) {
                return Err(Error::refused_value(
                    "lines",
                    "one person for each installation, and for what a label did",
                ));
            }
        }
        if !line.into.is_empty() {
            // One of the lines before it may have made the two one, or the one the other.
            let into = work.people.now(&line.into).to_owned();
            if into != line.person_id {
                work.join(&into, &line.person_id);
            }
            let labels = work.people.persons[&line.person_id].labels.iter();
            keys.extend(labels.map(|label| without_case(&label.label)));
        } else if line.principal_ref.is_empty() {
            let holders = work.holders.get(&key).into_iter().flatten();
            for id in holders.filter(|id| team.people.now(id) == line.person_id) {
                if let Some(person) = work.people.persons.get_mut(id) {
                    let past = person.labels.iter_mut().filter(|label| label.is(&key));
                    past.for_each(|label| label.from = None);
                }
            }
        } else {
            let person_id = work.people.now(&line.person_id).to_owned();
            // One that only a board that moved in knows of, and that nobody was here yet, is this one by the owner's word.
            if !work.is_tied(&person_id)
                && work.is_said(&person_id).is_none()
                && let Some(person) = work.people.persons.get_mut(&person_id)
            {
                person.waits = false;
                person.asked.clear();
            }
            work.tie(&line.principal_ref, &person_id, true);
            // It had the name they were given, and is a label of theirs from now on.
            let had_label = work.goes_by(&person_id, &key);
            let is_given = work.people.given_keys(&person_id).contains(&key);
            let had = work.people.persons[&person_id].name.clone();
            if !had_label
                && let Some(person) = work.people.persons.get_mut(&person_id)
                && person.labels.len() < board::MAX_PERSON_LABELS
            {
                // It is theirs alone when it is settled so, below.
                person.labels.push(Label {
                    label: line.label.clone(),
                    from: Some(line.at),
                    shared_from: Some(line.at),
                    ..Label::default()
                });
                work.holds(&person_id, &line.label);
            }
            // Whoever was invited by a name keeps it, as when they sign in from there themselves, and nobody is shown by one
            // that they gave up.
            if !had_label && is_given && work.may_show(&person_id, &line.label) {
                work.rename(&person_id, |person| person.name.clone_from(&line.label));
                work.had(&person_id, &had);
            }
        }
        keys.insert(key);
        confirmed.push(line);
    }
    for key in keys {
        work.settle(&key);
    }
    work.wait_for_nobody(entropy);
    let move_done = request.move_done && !team.settled;
    if confirmed.is_empty() && !move_done {
        return Ok((Vec::new(), confirmed));
    }
    let mut events = vec![acted(team, by, move_done)];
    events.extend(work.events(by, entropy));
    Ok((events, confirmed))
}

/// Joins two persons: `person_id` turns out to be `into`, in all it did and with all its installations.
///
/// # Errors
/// `invalid_input` when either is nobody of the team, or both are one by now.
pub fn join(
    team: &Team,
    by: &str,
    (into, person_id): (&str, &str),
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Vec<Event>, Error> {
    let mut work = Work::new(team, now);
    for (field, id) in [("into", into), ("person_id", person_id)] {
        if !team.people.persons.contains_key(id) {
            return Err(Error::refused_value(field, "a person of the team"));
        }
    }
    let (into, person_id) = (team.people.now(into), team.people.now(person_id));
    if into == person_id {
        return Err(Error::refused_value("person_id", "another person than into"));
    }
    if is_gateway(team, into) || is_gateway(team, person_id) {
        if !work.was_gateway(into, person_id) {
            return Err(is_a_gateway());
        }
        work.is_gateways(into, person_id);
        let mut events = vec![acted(team, by, false)];
        events.extend(work.events(by, entropy));
        return Ok(events);
    }
    work.join(into, person_id);
    let labels = [into, person_id].map(|id| team.people.persons[id].labels.iter());
    for label in labels.into_iter().flatten() {
        work.settle(&without_case(&label.label));
    }
    work.wait_for_nobody(entropy);
    let mut events = vec![acted(team, by, false)];
    events.extend(work.events(by, entropy));
    Ok(events)
}

/// Whether the installation is a gateway of the server's, which can be nobody's and own no team.
pub(crate) fn is_gateways(team: &Team, principal_ref: &str) -> bool {
    let person = team.people.person_of(principal_ref);
    person.is_some_and(|id| is_gateway(team, id))
}

/// Whom the owner says to be somebody of their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parted {
    /// An installation.
    Installation(String),
    /// A person.
    Person(String),
}

impl Parted {
    /// Reads one: an installation or a person.
    ///
    /// # Errors
    /// `invalid_input` when it has neither, or both.
    pub fn read(document: &Document) -> Result<Self, Error> {
        let principal_ref = document.named_text("principal_ref")?.unwrap_or_default();
        let person_id = document.named_text("person_id")?.unwrap_or_default();
        match (principal_ref.is_empty(), person_id.is_empty()) {
            (true, true) => Err(Error::required("principal_ref")),
            (false, true) => Ok(Self::Installation(principal_ref)),
            (true, false) => Ok(Self::Person(person_id)),
            (false, false) => Err(Error::invalid_value(
                "person_id",
                "a person or an installation, and not both",
            )),
        }
    }
}

/// Parts an installation from the person it is, or may be: it is a new person from now on, with its label and none
/// of the past. One that signed in while it waited is that already: the person is nobody that the team knew, and stays who
/// they are, with every installation of theirs. The same word once more parts it.
///
/// # Errors
/// `invalid_input` when it is no installation of the team, or the team can have no more persons.
pub fn part(
    team: &Team,
    by: &str,
    principal_ref: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<(Vec<Event>, String), Error> {
    if { team.people.person_of(principal_ref) }.is_some_and(|id| is_gateway(team, id)) {
        return Err(is_a_gateway());
    }
    let mut work = Work::new(team, now);
    let id = if let Some(id) = work.who_waits(principal_ref) {
        work.stands(&id);
        id
    } else {
        work.unsay(principal_ref);
        work.new_person_of(principal_ref, entropy)?
    };
    let mut events = vec![acted(team, by, false)];
    events.extend(work.events(by, entropy));
    Ok((events, id))
}

/// Says of a person that they are nobody the team knows by another name: somebody of their own, with all they did and
/// every installation of theirs. Of one who is that already it changes nothing.
///
/// # Errors
/// `invalid_input` when it is nobody of the team, or somebody who turned out to be another, which is for good.
pub fn stands(
    team: &Team,
    by: &str,
    person_id: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Vec<Event>, Error> {
    if !team.people.persons.contains_key(person_id) || team.people.now(person_id) != person_id {
        return Err(Error::refused_value(
            "person_id",
            "a person of the team, and none who turned out to be another",
        ));
    }
    if is_gateway(team, person_id) {
        return Err(is_a_gateway());
    }
    let mut work = Work::new(team, now);
    if !work.could_be(person_id).is_empty() || team.people.persons[person_id].waits {
        work.stands(person_id);
    }
    let mut events = vec![acted(team, by, false)];
    events.extend(work.events(by, entropy));
    Ok(events)
}

/// The team's people as the owner is answered them.
#[must_use]
pub fn listing(team: &Team, now: Timestamp) -> Map<String, Value> {
    let work = Work::new(team, now);
    let people = &work.people;
    let mut installations: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for (principal_ref, tie) in &people.ties {
        let Some(of) = work.installations.get(principal_ref) else {
            continue;
        };
        let mut installation = Map::new();
        installation.insert("principal_ref".into(), json!(principal_ref));
        if !of.label.is_empty() {
            installation.insert("human_label".into(), json!(of.label));
        }
        installation.insert("active".into(), json!(of.active));
        installation.insert("confirmed".into(), json!(tie.confirmed));
        let of_person = installations.entry(people.now(&tie.person_id)).or_default();
        of_person.push(Value::Object(installation));
    }
    let mut labels: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, person) in &people.persons {
        let of_person = labels.entry(people.now(id)).or_default();
        for label in &person.labels {
            if !of_person
                .iter()
                .any(|had| without_case(had) == without_case(&label.label))
            {
                of_person.push(&label.label);
            }
        }
    }
    let mut accounts = team.accounts_shown();
    let removed = team.removed_persons();
    let of_two = work.told_apart();
    let everyone: Vec<Value> = people
        .persons
        .iter()
        .filter(|(id, _)| people.now(id) == id.as_str())
        .map(|(id, person)| {
            let mut shown = json!({
                "person_id": id,
                "name": of_two.get(id).map_or_else(|| person.shown_name(), String::as_str),
                "labels": labels.remove(id.as_str()).unwrap_or_default(),
                "installations": installations.remove(id.as_str()).unwrap_or_default(),
            });
            if let Some(called) = &person.called {
                shown["named"] = json!({"by_id": people.now(&called.by), "at": called.at.rfc3339()});
            }
            if let Some(accounts) = accounts.remove(id.as_str()) {
                shown["accounts"] = json!(accounts);
            }
            if let Some(says) = &person.says {
                shown["says"] = json!(says.name);
            }
            if let Some((_, carries)) = work.entries.iter().find(|(entry, _)| entry == id) {
                // An older server keeps the entry and not what it is; the server's next word, within a minute, writes that again.
                let gateway = person.gateway.clone().unwrap_or(Gateway::new(*carries, false));
                shown["gateway"] =
                    json!({"kind": carries.as_str(), "name": person.name, "says": gateway.says});
                if gateway.ended {
                    shown["gateway"]["ended"] = json!(true);
                }
                let before = people.persons.iter();
                let before = before.filter(|(was, _)| people.now(was) == *was && work.was_gateway(id, was));
                let before: Vec<Value> = before
                    .map(|(was, person)| json!({"person_id": was, "name": person.shown_name()}))
                    .collect();
                if !before.is_empty() {
                    shown["gateway"]["before"] = json!(before);
                }
                if let Some(apart) = gateway.apart.filter(|apart| apart.is_news(now)) {
                    // Whoever an owner said since to have been the gateway stands alone no more.
                    let stand: BTreeSet<&str> = apart.persons.iter().map(|of| people.now(of)).collect();
                    let stand = stand.into_iter().filter(|of| of != id);
                    let stand = stand.filter_map(|of| Some((of, people.persons.get(of)?)));
                    let names = stand.map(|(of, person)| {
                        let mut one = json!({"person_id": of, "name": person.shown_name()});
                        if person.called.is_some() && work.was_but_for_name(id, of) {
                            one["named"] = json!(true);
                        }
                        one
                    });
                    let names: Vec<Value> = names.collect();
                    if !names.is_empty() {
                        shown["gateway"]["apart"] = json!({"people": names, "at": apart.at.rfc3339()});
                    }
                }
            }
            if removed.contains(id.as_str()) {
                shown["removed"] = json!(true);
            }
            if team.is_shown_as_owner(id) {
                shown["owner"] = json!(true);
                let since = team.owner_since(id);
                if !since.is_null() {
                    shown["owner_since"] = since;
                }
            }
            shown
        })
        .collect();
    let mut result = Map::new();
    result.insert("team_ref".into(), json!(team.team_ref));
    result.insert("move_done".into(), json!(team.settled));
    result.insert("people".into(), json!(everyone));
    let lines = work.lines();
    result.insert(
        "waiting".into(),
        json!(waiting(&lines[..lines.len().min(MAX_LINES)])),
    );
    if lines.len() > MAX_LINES {
        result.insert("more".into(), json!(true));
    }
    let invitations = team.invitations_shown(now);
    if !invitations.is_empty() {
        result.insert("invitations".into(), json!(invitations));
    }
    if let Some(waits) = team.owner_that_waits() {
        result.insert("owner_waits".into(), waits);
    }
    result
}

/// Lines as an answer carries them.
#[must_use]
pub fn waiting(lines: &[Line]) -> Vec<Value> {
    let line = |line: &Line| {
        let mut result = Map::new();
        result.insert("line".into(), json!(line.key));
        result.insert("person_id".into(), json!(line.person_id));
        result.insert("human_label".into(), json!(line.label));
        if !line.into.is_empty() {
            result.insert("into".into(), json!(line.into));
        } else if line.principal_ref.is_empty() {
            result.insert("before".into(), json!(line.at.rfc3339()));
        } else {
            result.insert("principal_ref".into(), json!(line.principal_ref));
            result.insert("joined_at".into(), json!(line.at.rfc3339()));
        }
        result.insert("apart".into(), json!(line.apart));
        Value::Object(result)
    };
    lines.iter().map(line).collect()
}
