//! The board's people: who the labels in its changes stand for.
//!
//! A person has an id that never changes, a name to show and the labels it goes by, each with the time from which a
//! change that carries the label alone is that person's, and the time from which it is nobody's in particular. The
//! Go side's `people.go` says why; like all of a board, a person's file is a claim, for display.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::change::{Change, clean_label, valid_id};
pub use crate::elsewhere::PersonElsewhere;
use crate::elsewhere::Theirs;
use crate::json::{Malformed, Members};
use crate::stands::Wait;
use crate::text::{cut, line, same_without_case, without_case};
use crate::time::Instant;

pub const MAX_PEOPLE: usize = 1000;
pub const MAX_PERSON_LABELS: usize = 32;

/// One label of a person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PersonLabel {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Instant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_from: Option<Instant>,
}

/// That the name of a person was given to them: the label it stands in front of, who gave it, by the person's id, and
/// when.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Named {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Instant>,
}

/// What a gateway is, for a person that is one: nobody who reads, but what carries messages to and from people elsewhere. The server
/// says so of the gateways that it runs itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Gateway {
    /// What it carries: `email`, `slack` or `msteams`.
    pub kind: String,
    /// What it is called where nobody gave it a name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What is said of it where nobody described it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub says: String,
    /// Whether the server has it no more.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ended: bool,
}

impl Gateway {
    /// Cleans one, or answers none where it does not say what it is.
    fn clean(self) -> Option<Self> {
        let is_kind =
            |all: &str| !all.is_empty() && all.len() <= 32 && all.bytes().all(|one| one.is_ascii_lowercase());
        is_kind(&self.kind).then(|| Self {
            name: clean_label(&self.name),
            says: clean_says(&self.says),
            kind: self.kind,
            ended: self.ended,
        })
    }
}

/// The most characters of what is said of a person.
pub const MAX_SAYS: usize = 80;

/// What is said of a person, on one line and no longer than it may be.
#[must_use]
pub fn clean_says(text: &str) -> String {
    cut(line(text), MAX_SAYS)
}

/// One person as its latest change states it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Person {
    /// The name of the person's directory; a change says it as its `item`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<PersonLabel>,
    /// The person this one turned out to be.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub into: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named: Option<Named>,
    /// Whether the team's owner has not said who they are: they signed in to the board's app while they waited for that.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// Who they are in other tools, and whether they are known from there alone: nobody has let them in, so they can be given
    /// work and can be asked nothing ([`crate::elsewhere`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<PersonElsewhere>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_here: bool,
    /// What they or an owner of the team wrote of what they do.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub says: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gateway: Option<Gateway>,
}

/// What the board's app shows of an address: what is before its first at sign that begins it not. Any other name as it is.
#[must_use]
pub fn short_of(name: &str) -> &str {
    let name = name.trim();
    let after = name.chars().next().map_or(0, char::len_utf8);
    match name[after..].find('@') {
        Some(at) => name[..after + at].trim(),
        None => name,
    }
}

/// Whether two labels name one member: the same without case, and not empty.
#[must_use]
pub fn same_member(a: &str, b: &str) -> bool {
    !a.is_empty() && same_without_case(a, b)
}

impl Person {
    pub(crate) fn read(members: &Members<'_>) -> Result<Self, Malformed> {
        let labels = members.objects("labels")?;
        Ok(Self {
            id: String::new(),
            name: members.text("name")?,
            labels: labels
                .iter()
                .map(|label| {
                    Ok(PersonLabel {
                        label: label.text("label")?,
                        from: label.time("from")?,
                        shared_from: label.time("shared_from")?,
                    })
                })
                .collect::<Result<_, _>>()?,
            into: members.text("into")?,
            named: members
                .get::<Members<'_>>("named")?
                .map(|named| {
                    Ok(Named {
                        label: named.text("label")?,
                        by_id: named.text("by_id")?,
                        at: named.time("at")?,
                    })
                })
                .transpose()?,
            waits: members.get("waits")?.unwrap_or_default(),
            elsewhere: members
                .objects("elsewhere")?
                .iter()
                .map(PersonElsewhere::read)
                .collect::<Result<_, _>>()?,
            not_here: members.get("not_here")?.unwrap_or_default(),
            says: members.text("says")?,
            gateway: members
                .get::<Members<'_>>("gateway")?
                .map(|gateway| {
                    Ok(Gateway {
                        kind: gateway.text("kind")?,
                        name: gateway.text("name")?,
                        says: gateway.text("says")?,
                        ended: gateway.get("ended")?.unwrap_or_default(),
                    })
                })
                .transpose()?,
        })
    }

    pub(crate) fn sanitize(&mut self) {
        self.name = clean_label(&self.name);
        for mut label in std::mem::take(&mut self.labels) {
            label.label = clean_label(&label.label);
            if !label.label.is_empty() && self.labels.len() < MAX_PERSON_LABELS && !self.goes_by(&label.label)
            {
                self.labels.push(label);
            }
        }
        if !valid_id(&self.into) {
            self.into.clear();
        }
        self.elsewhere = PersonElsewhere::clean(std::mem::take(&mut self.elsewhere));
        self.says = clean_says(&self.says);
        self.gateway = self.gateway.take().and_then(Gateway::clean);
        if let Some(named) = &mut self.named {
            named.label = clean_label(&named.label);
            if !valid_id(&named.by_id) {
                named.by_id.clear();
            }
        }
    }

    /// The label they go by now, which is their name for one who was given none.
    #[must_use]
    pub fn label(&self) -> &str {
        match &self.named {
            Some(named) if !named.label.is_empty() => &named.label,
            // What a gateway is called by itself is no label of anybody.
            None if self.gateway.is_some() => self.labels.last().map_or(&self.name, |had| &had.label),
            _ => &self.name,
        }
    }

    #[must_use]
    pub fn goes_by(&self, label: &str) -> bool {
        self.labels.iter().any(|had| same_member(&had.label, label))
    }
}

/// Whom a label or an id stands for at one time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    /// What to show: the person's name of now, or the label.
    pub name: String,
    /// The person's id; empty for a label that is no one person's.
    pub id: String,
    /// The people such a label may stand for, by id: a filter by one of them finds it.
    pub may_be: Vec<String>,
}

/// One person's claim to a label.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Claim {
    who: String,
    from: Option<Instant>,
    shared_from: Option<Instant>,
}

/// Every person of a board, those who are another by now included.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct People {
    all: BTreeMap<String, Person>,
    /// When the board had each of them first.
    came: BTreeMap<String, Instant>,
    /// What each label stands for, by the label without case.
    claims: BTreeMap<String, Vec<Claim>>,
    /// Each name that a change gave a person, whatever they are called by now, with the id of that person's directory.
    names: BTreeSet<(String, String)>,
    /// Who somebody of another tool is here, by the tool and their id there.
    there: BTreeMap<(String, String), String>,
}

impl People {
    /// The people of the changes of each one's directory, in the fold's order.
    pub(crate) fn fold<'a>(directories: impl Iterator<Item = (&'a String, Vec<&'a Change>)>) -> Self {
        let mut came = BTreeMap::new();
        let mut names = BTreeSet::new();
        let all: BTreeMap<String, Person> = directories
            .filter_map(|(id, changes)| {
                let last = changes.iter().rev().find_map(|change| change.person.clone())?;
                let each = changes.iter().filter_map(|change| change.person.as_ref());
                names.extend(each.map(|person| (person.name.clone(), id.clone())));
                came.extend(
                    changes
                        .iter()
                        .map(|change| change.at)
                        .min()
                        .map(|at| (id.clone(), at)),
                );
                Some((
                    id.clone(),
                    Person {
                        id: id.clone(),
                        ..*last
                    },
                ))
            })
            .collect();
        let mut people = Self {
            all,
            came,
            claims: BTreeMap::new(),
            names,
            there: BTreeMap::new(),
        };
        let mut there = BTreeMap::new();
        let mut claims: BTreeMap<String, Vec<Claim>> = BTreeMap::new();
        for who in people.all.values() {
            let now = people.now(&who.id).map_or(&who.id, |now| &now.id);
            for one in &who.elsewhere {
                there
                    .entry((one.tool.clone(), one.id.clone()))
                    .or_insert_with(|| now.clone());
            }
            for had in &who.labels {
                claims.entry(without_case(&had.label)).or_default().push(Claim {
                    who: now.clone(),
                    from: had.from,
                    shared_from: had.shared_from,
                });
            }
        }
        people.claims = claims;
        people.there = there;
        people
    }

    /// Who the person with that id is by now: the one its `into` leads to. A chain that comes back on itself leads
    /// nowhere, and one that names a person the board does not have ends before it.
    #[must_use]
    pub fn now(&self, id: &str) -> Option<&Person> {
        let who = self.all.get(id)?;
        let mut at = who;
        for _ in 0..self.all.len() {
            match self.all.get(&at.into) {
                Some(next) => at = next,
                None => return Some(at),
            }
        }
        Some(who)
    }

    /// The id of the person here whom whoever did that in another tool is matched with. It makes nothing theirs that was
    /// written there: it says alone that it is no news to them.
    #[must_use]
    pub fn is_there(&self, theirs: &Theirs) -> Option<&str> {
        let key = (theirs.tool.clone(), theirs.by.clone());
        self.there.get(&key).map(String::as_str)
    }

    /// What the board knows of whoever has that id in another tool.
    #[must_use]
    pub fn known_there(&self, tool: &str, id: &str) -> Option<&PersonElsewhere> {
        let mut all = self.everyone().flat_map(|who| &who.elsewhere);
        all.find(|there| there.is(tool, id))
    }

    /// When the board had a person first, who has these ids, and by which of them.
    pub fn came<'a>(&self, ids: impl Iterator<Item = &'a str>) -> Option<(Instant, &'a str)> {
        ids.filter_map(|id| Some((*self.came.get(id)?, id))).min()
    }

    /// Everyone who is nobody else by now, by id.
    pub fn everyone(&self) -> impl Iterator<Item = &Person> {
        self.all
            .values()
            .filter(|who| self.now(&who.id).is_some_and(|now| now.id == who.id))
    }

    /// The people a name or a label stands for now: those shown by it, and those who go by it. What a gateway is called by itself
    /// stands for it only where nobody else has that name.
    #[must_use]
    pub fn called(&self, name: &str) -> Vec<&Person> {
        let is_shown = |who: &Person| same_member(&who.name, name);
        let is_word = |who: &Person| who.gateway.is_none() || who.named.is_some();
        let found = self.which(|who| who.goes_by(name) || is_shown(who) && is_word(who));
        if found.is_empty() {
            self.which(is_shown)
        } else {
            found
        }
    }

    fn which(&self, is: impl Fn(&Person) -> bool) -> Vec<&Person> {
        let mut found: Vec<&Person> = self
            .all
            .values()
            .filter(|who| is(who))
            .filter_map(|who| self.now(&who.id))
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found.dedup_by(|a, b| a.id == b.id);
        found
    }

    /// The label that somebody goes by now, who is shown by that name and has that id: the name itself for one who was given
    /// none.
    #[must_use]
    pub fn label_now(&self, who: &Who) -> String {
        match self.now(&who.id) {
            Some(person) if person.named.is_some() && same_member(&person.name, &who.name) => person.label(),
            _ => &who.name,
        }
        .to_owned()
    }

    /// What an app may show of a name, a label or an address, without case, by everybody who has it or had it: the name, and of
    /// an address what is before its at sign.
    #[must_use]
    pub fn in_short(&self) -> BTreeMap<String, BTreeSet<&str>> {
        let mut had: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for (label, claims) in &self.claims {
            let who = claims.iter().map(|claim| claim.who.as_str());
            had.entry(short_of(label).to_owned()).or_default().extend(who);
        }
        for (name, id) in &self.names {
            let (short, who) = (without_case(short_of(name)), self.now(id));
            had.entry(short)
                .or_default()
                .extend(who.map(|who| who.id.as_str()));
        }
        had
    }

    /// Each id whose person is somebody else by now, and who that is.
    pub fn former(&self) -> impl Iterator<Item = (&str, &str)> {
        let ids = self.all.keys();
        ids.filter_map(|id| Some((id.as_str(), self.now(id)?.id.as_str())))
            .filter(|(id, now)| id != now)
    }

    /// The same waits, each member under the name and the id it has now, as said at that moment.
    pub(crate) fn name_each(&self, waits: &[Wait], at: Instant) -> Vec<Wait> {
        let named = waits.iter().map(|wait| {
            if wait.member.is_empty() {
                return wait.clone();
            }
            let who = self.who(&wait.member, &wait.member_id, at);
            Wait {
                member: who.name,
                member_id: who.id,
                ..wait.clone()
            }
        });
        named.collect()
    }

    /// Reads a change's label and ids of whoever wrote it. The id that they waited with leads to their person once the
    /// team's owner has said who they are. Until then they are nobody, whoever has their label: a team can have moved
    /// since, and there the label alone reads as somebody's.
    pub(crate) fn writer(&self, label: &str, id: &str, waiting: &str, at: Instant) -> Who {
        if !id.is_empty() || waiting.is_empty() {
            return self.who(label, id, at);
        }
        if self.now(waiting).is_some() {
            return self.who(label, waiting, at);
        }
        Who {
            name: label.to_owned(),
            ..Who::default()
        }
    }

    /// Who a change is by.
    pub(crate) fn by(&self, change: &Change) -> Who {
        // Whoever wrote it in another tool is nobody here by their name.
        if change.theirs.is_some() {
            return Who {
                name: change.by.clone(),
                ..Who::default()
            };
        }
        self.writer(&change.by, &change.by_id, &change.waiting_id, change.at)
    }

    /// Reads a change's label and id at the time of the change. An id the board has nobody for yet stays that id,
    /// under the label.
    #[must_use]
    pub fn who(&self, label: &str, id: &str, at: Instant) -> Who {
        let person = |who: &Person| Who {
            name: if who.name.is_empty() { label } else { &who.name }.to_owned(),
            id: who.id.clone(),
            may_be: Vec::new(),
        };
        if !id.is_empty() {
            return self.now(id).map_or_else(
                || Who {
                    name: label.to_owned(),
                    id: id.to_owned(),
                    may_be: Vec::new(),
                },
                person,
            );
        }
        let claims = self
            .claims
            .get(&without_case(label))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let begun: Vec<&Claim> = claims
            .iter()
            .filter(|claim| claim.from.is_none_or(|from| at >= from))
            .collect();
        let mut alone = begun
            .iter()
            .filter(|claim| claim.shared_from.is_none_or(|shared| at < shared));
        if let Some(first) = alone.next()
            && alone.all(|claim| claim.who == first.who)
            && let Some(who) = self.now(&first.who)
        {
            return person(who);
        }
        let mut may_be: Vec<String> = begun.iter().map(|claim| claim.who.clone()).collect();
        if may_be.is_empty() {
            // From before anybody's time: the first to have had the label.
            let first = claims.iter().map(|claim| claim.from).min();
            may_be = claims
                .iter()
                .filter(|claim| Some(claim.from) == first)
                .map(|claim| claim.who.clone())
                .collect();
        }
        may_be.sort();
        may_be.dedup();
        Who {
            name: label.to_owned(),
            id: String::new(),
            may_be,
        }
    }
}
