//! Who may open a team's board in a browser (the contract's section 3f): the links that let a person in, the
//! accounts that signed in with one, and the browsers that are signed in.
//!
//! An account is one at Google or at Microsoft. The server knows it by a hash, and keeps the name and the address
//! that the provider gave to show them; nothing is decided by either. The rules are these:
//!
//! - A link lets one person in, once. An **own link** is made by an installation for itself and lives minutes. An
//!   **invitation** lets a new person in and lives days. Only the team's owner makes one for a person that the board
//!   already names, because it gives that person's past to whoever opens it.
//! - A link stands on its maker's word: whatever ends the maker's access ends the links they made.
//! - An account is let in for as long as the invitation it came by stands, or its person has an active installation
//!   that a sign-in or the owner tied to them. A tie that only a label made is not enough: it may be somebody else's.
//! - An invitation carries the version of the join secret that its maker carries, and names the installation the
//!   chain began at. So a revocation by secret version ends everyone whom the holder of a leaked secret let in,
//!   however long the chain is, and leaves out whoever the owner's own installation let in.
//! - A person the owner removed is out, every link for them ends, and their installations make none, until the
//!   owner lets them in again. Somebody else can invite the same human as a new person, with none of the past.
//!   Whoever owns the team is never out: a person who becomes the owner is let in again by that.
//! - A link for a person who has an account opens nothing: one person has one way in at a time.
//!
//! What ends by any of this ends in [`Team::prune_access`] when the record that ends it is applied, so no request
//! has to remember it.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::change::clean_label;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::board::pack;
use crate::error::Error;
use crate::execute::{Outcome, confirm_people, join_people, part_people, settled};
use crate::hash::{Entropy, new_credential, sha256_hex};
use crate::json::Document;
use crate::owners::{self, Word};
use crate::people;
use crate::picture::Picture;
use crate::record::{Event, Setting, Switch};
use crate::state::{State, Team};
use crate::time::Timestamp;
use crate::trials::{self, For, Trial};

/// How long an installation's own link lives, in seconds.
pub const OWN_LINK_SECONDS: i64 = 5 * 60;

/// How long an invitation lives, in seconds.
pub const INVITATION_SECONDS: i64 = 7 * 24 * 60 * 60;

/// How long a browser stays signed in, in seconds.
pub const BROWSER_SECONDS: i64 = 30 * 24 * 60 * 60;

/// The most invitations of a team that nobody has opened yet. An own link is not counted: each installation has one
/// at most, and what others invite keeps no member from opening the app.
pub const MAX_LINKS: usize = 500;

/// The most that one person stars in a team.
pub const MAX_STARS: usize = 50;

/// The longest star, in bytes: the address of a filtered board in letters that an address writes in more bytes.
pub const MAX_STAR_BYTES: usize = 2048;

/// What the app says once to somebody new, and a person puts away: the welcome, and what makes the app quick.
pub const SAID_ONCE: [&str; 4] = ["welcome", "menu", "keys", "stars"];

/// How many comments that are for a person they have put away in a team, the last ones: with more, the first is on
/// their Home again.
pub const MAX_NOTES_AWAY: usize = 2000;

/// What the root of an owner's word begins with when no installation of theirs is known, before the person's id.
const OWNERS: &str = "owner ";

/// How much of a link's hash is its name.
const LINK_ID_CHARS: usize = 8;

/// How long after its end the server still knows a link, to say of it that it was used or is over: 30 days.
pub const SPENT_SECONDS: i64 = 30 * 24 * 60 * 60;

/// How many of those a team has at most; the one that ended first goes first.
const MAX_SPENT: usize = 1000;

/// The most characters of a name or an address that are kept of what a provider says of an account.
const MAX_SHOWN_CHARS: usize = 254;

/// Who made a link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Maker {
    /// An installation, with the command.
    Installation(String),
    /// Somebody in the app, by their account.
    Account(String),
}

/// Whose word an invitation stands on in the end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ground {
    /// The installation the chain of invitations began at.
    pub root: String,
    /// The version of the join secret the chain carries.
    pub version: u32,
}

/// A link that nobody has opened yet. It is known by the hash of its secret, and named by the start of that hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    /// The installation it is for, when it is an installation's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub installation: String,
    /// The person it is for, when the owner named one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person_id: String,
    /// The name of whom it is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Who made it.
    pub maker: Maker,
    /// Whose word that is.
    pub ground: Ground,
    /// When it ends.
    pub ends_at: Timestamp,
}

/// The invitation an account came by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invited {
    /// Who made it.
    pub by: Maker,
    /// The person that was, or "" when nobody knew: what is shown once the maker is gone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by_person: String,
    /// Whose word it stands on.
    pub ground: Ground,
}

/// An account that is let in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Whose it is.
    pub person_id: String,
    /// The provider's name.
    pub provider: String,
    /// The name the provider last gave.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The address the provider last gave.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// When it was let in.
    pub since: Timestamp,
    /// The installations whose own links it came by, those that are its person's still; none for one that was invited.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub through: BTreeSet<String>,
    /// The invitation it came by, while that stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited: Option<Invited>,
}

/// A link that lets nobody in any more: how that came, for whoever opens it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spent {
    /// Whether it let somebody in. One that did not ran out, or was taken back: the server does not say which.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub used: bool,
    /// When the server forgets it.
    pub until: Timestamp,
}

impl Access {
    /// Ends the links that `ends` names.
    pub(crate) fn end_links(&mut self, at: Timestamp, ends: impl Fn(&str, &Link) -> bool) {
        let links = self.links.iter();
        let over: Vec<String> = links
            .filter(|(hash, link)| ends(hash, link))
            .map(|(hash, _)| hash.clone())
            .collect();
        for hash in over {
            self.links.remove(&hash);
            self.spend(&hash, false, at);
        }
    }

    /// Keeps of a link that it is over, and whether it was used.
    pub(crate) fn spend(&mut self, hash: &str, used: bool, at: Timestamp) {
        let until = at.plus_seconds(SPENT_SECONDS);
        let spent = self.spent.entry(hash.to_owned()).or_insert(Spent { used, until });
        spent.used |= used;
        while self.spent.len() > MAX_SPENT {
            let first = self.spent.iter().min_by_key(|(_, spent)| spent.until);
            let Some(hash) = first.map(|(hash, _)| hash.clone()) else {
                break;
            };
            self.spent.remove(&hash);
        }
    }
}

/// Who may open a team's board in a browser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// The links, by the hash of their secrets.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, Link>,
    /// The links that let nobody in any more, by the hash of their secrets, and nothing else of them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub spent: BTreeMap<String, Spent>,
    /// The accounts, by their hash.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub accounts: BTreeMap<String, Account>,
    /// The accounts that were let in and are not any more, by their hash, with when the server forgets that, and nothing
    /// else of them. Such an account is told that it is not in the team any more, and nothing of what the team has.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub left: BTreeMap<String, Timestamp>,
    /// What each person starred, in their own order, by the id the person had then. Only they are shown it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stars: BTreeMap<String, Vec<String>>,
    /// What each person put away of what is said once, by the id the person had then. Only they are shown it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub put_away: BTreeMap<String, BTreeSet<String>>,
    /// Which comments that are for them each person put away, the last one last, by the id the person had then: a
    /// work item's id and the comment's version, and nothing of what it says. Only they are shown it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes_away: BTreeMap<String, Vec<String>>,
    /// The persons the owner removed.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub removed: BTreeSet<String>,
}

/// A browser that is signed in, known by the hash of its cookie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Browser {
    /// The account it signed in with.
    pub account: String,
    /// When it has to sign in again.
    pub ends_at: Timestamp,
}

/// Somebody who is let in, and who invited them.
pub(crate) struct LetIn {
    person_id: String,
    invited_by: Option<Value>,
}

impl Ground {
    /// Whether a revocation of that secret version and those below it ends what stands on this. The installation that
    /// is spared is the owner's, and none is when the operator takes the team back.
    fn is_swept(&self, max_version: u32, except: &str) -> bool {
        self.version <= max_version && (except.is_empty() || self.root != except)
    }
}

impl Access {
    /// Whether there is nothing in it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Team {
    /// Whether the owner removed that person, or one that turned out to be them.
    pub(crate) fn is_removed(&self, person_id: &str) -> bool {
        let person_id = self.people.now(person_id);
        let mut removed = self.access.removed.iter();
        removed.any(|id| self.people.now(id) == person_id)
    }

    /// The active installations that a sign-in or the owner tied to the person.
    pub(crate) fn confirmed_installations(&self, person_id: &str) -> impl Iterator<Item = &str> {
        let person_id = self.people.now(person_id).to_owned();
        let ties = self.people.ties.iter();
        ties.filter(move |(principal_ref, tie)| {
            tie.confirmed && self.people.now(&tie.person_id) == person_id && self.active(principal_ref)
        })
        .map(|(principal_ref, _)| principal_ref.as_str())
    }

    /// Whether that installation may make a link.
    fn installation_stands(&self, principal_ref: &str) -> bool {
        let removed = |person_id| self.is_removed(person_id);
        self.active(principal_ref) && !self.people.person_of(principal_ref).is_some_and(removed)
    }

    fn account_stands(&self, account: &Account) -> bool {
        !self.is_removed(&account.person_id)
            && (account.invited.is_some()
                // An owner's place does not hang on whoever invited them.
                || self.is_owner_person(&account.person_id)
                || self.confirmed_installations(&account.person_id).next().is_some())
    }

    /// The account of that hash, when it is let in.
    #[must_use]
    pub fn let_in(&self, account: &str) -> Option<&Account> {
        let account = self.access.accounts.get(account)?;
        self.account_stands(account).then_some(account)
    }

    /// The person an account is, by now.
    fn person_of_account(&self, account: &str) -> Option<&str> {
        self.let_in(account)
            .map(|account| self.people.now(&account.person_id))
    }

    pub(crate) fn has_account(&self, person_id: &str) -> bool {
        let person_id = self.people.now(person_id);
        let mut accounts = self.access.accounts.values();
        accounts.any(|account| self.people.now(&account.person_id) == person_id)
    }

    /// What a person starred. Two who turned out to be one have the stars of both, with nothing twice.
    fn stars(&self, person_id: &str) -> Vec<String> {
        self.kept(&self.access.stars, person_id)
    }

    /// Which comments that are for them a person put away. Of two who turned out to be one, what either did.
    fn notes_away(&self, person_id: &str) -> Vec<String> {
        self.kept(&self.access.notes_away, person_id)
    }

    /// What a person keeps, in order: their own, then that of whoever turned out to be them, with nothing twice.
    fn kept(&self, all: &BTreeMap<String, Vec<String>>, person_id: &str) -> Vec<String> {
        let person_id = self.people.now(person_id);
        let mut theirs: Vec<_> = all
            .iter()
            .filter(|(id, _)| self.people.now(id) == person_id)
            .collect();
        theirs.sort_by_key(|(id, _)| id.as_str() != person_id);
        let mut seen = BTreeSet::new();
        let all = theirs.into_iter().flat_map(|(_, kept)| kept);
        all.filter(|one| seen.insert(one.as_str())).cloned().collect()
    }

    /// Puts a star at a place among a person's others, or takes it away.
    pub(crate) fn put_star(&mut self, person_id: &str, star: &str, place: Option<usize>) {
        let person_id = self.people.now(person_id).to_owned();
        let stars = placed(self.stars(&person_id), star, place);
        let people = &self.people;
        self.access.stars.retain(|id, _| people.now(id) != person_id);
        if !stars.is_empty() {
            self.access.stars.insert(person_id, stars);
        }
    }

    /// What a person put away. Of two who turned out to be one, what either did.
    fn put_away(&self, person_id: &str) -> BTreeSet<&str> {
        let person_id = self.people.now(person_id);
        let theirs = self.access.put_away.iter();
        let theirs = theirs.filter(|(id, _)| self.people.now(id) == person_id);
        theirs
            .flat_map(|(_, all)| all.iter().map(String::as_str))
            .collect()
    }

    /// Puts away one of what is said once.
    pub(crate) fn put_one_away(&mut self, person_id: &str, what: &str) {
        let person_id = self.people.now(person_id).to_owned();
        let all = self.access.put_away.entry(person_id).or_default();
        all.insert(what.to_owned());
    }

    /// Puts away a comment that is for a person, or takes it back.
    pub(crate) fn put_note_away(&mut self, person_id: &str, note: &str, back: bool) {
        let person_id = self.people.now(person_id).to_owned();
        let notes = noted(self.notes_away(&person_id), note, back);
        let people = &self.people;
        self.access.notes_away.retain(|id, _| people.now(id) != person_id);
        if !notes.is_empty() {
            self.access.notes_away.insert(person_id, notes);
        }
    }

    /// Whether a link for that person waits to be opened.
    fn has_link(&self, person_id: &str) -> bool {
        let person_id = self.people.now(person_id);
        let mut links = self.access.links.values();
        links.any(|link| !link.person_id.is_empty() && self.people.now(&link.person_id) == person_id)
    }

    /// Ends every link that was made for a person.
    pub(crate) fn end_links_for(&mut self, person_id: &str, at: Timestamp) {
        let people = &self.people;
        let person_id = people.now(person_id);
        let theirs = |link: &Link| !link.person_id.is_empty() && people.now(&link.person_id) == person_id;
        self.access.end_links(at, |_, link| theirs(link));
    }

    /// The person a maker is; none for an installation that waits for the owner.
    pub(crate) fn person_of_maker(&self, maker: &Maker) -> Option<&str> {
        match maker {
            Maker::Installation(principal_ref) => self.people.person_of(principal_ref),
            Maker::Account(account) => self.person_of_account(account),
        }
    }

    /// Whether the maker has an owner's place in the team ([`crate::owners`]). A person who only has an owner's label has not.
    fn is_owner(&self, maker: &Maker) -> bool {
        match maker {
            Maker::Installation(principal_ref) => self.is_owner_installation(principal_ref),
            Maker::Account(account) => {
                let account = self.let_in(account);
                account.is_some_and(|account| self.is_owner_person(&account.person_id))
            }
        }
    }

    fn maker_stands(&self, maker: &Maker) -> bool {
        match maker {
            Maker::Installation(principal_ref) => self.installation_stands(principal_ref),
            Maker::Account(account) => self.let_in(account).is_some(),
        }
    }

    fn link_stands(&self, link: &Link) -> bool {
        self.maker_stands(&link.maker)
            && (link.person_id.is_empty() || self.is_owner(&link.maker) && !self.has_account(&link.person_id))
    }

    /// Whose word a link by that maker stands on: the owner's where it can, and else that of the newest secret.
    fn ground(&self, maker: &Maker) -> Ground {
        let of = |principal_ref: &str| Ground {
            root: principal_ref.to_owned(),
            version: self
                .members
                .get(principal_ref)
                .map_or(0, |member| member.joined_secret_version),
        };
        match maker {
            Maker::Installation(principal_ref) => of(principal_ref),
            Maker::Account(account) => {
                let account = self.let_in(account);
                let installed = account
                    .into_iter()
                    .flat_map(|account| self.confirmed_installations(&account.person_id).map(of));
                let invited = account.and_then(|account| account.invited.as_ref());
                // An owner without an installation stands on nobody else's.
                let own = account.filter(|account| self.is_owner_person(&account.person_id));
                let own = own.map(|account| Ground {
                    root: format!("{OWNERS}{}", self.people.now(&account.person_id)),
                    version: self.secret_version,
                });
                installed
                    .chain(invited.map(|invited| invited.ground.clone()))
                    .chain(own)
                    .max_by_key(|ground| {
                        (
                            self.is_owners(&ground.root),
                            !ground.root.starts_with(OWNERS),
                            ground.version,
                        )
                    })
                    .unwrap_or(Ground {
                        root: String::new(),
                        version: 0,
                    })
            }
        }
    }

    /// Whether what stands on that root stands on an owner's word.
    fn is_owners(&self, root: &str) -> bool {
        match root.strip_prefix(OWNERS) {
            Some(person_id) => self.is_owner_person(person_id),
            None => self.is_owner_installation(root),
        }
    }

    /// Lets go of what stands on nothing any more. It says whether an account went.
    pub(crate) fn prune_access(&mut self, at: Timestamp) -> bool {
        let removed = self.access.removed.iter();
        let owners: Vec<String> = removed.filter(|id| self.is_shown_as_owner(id)).cloned().collect();
        for id in owners {
            self.access.removed.remove(&id);
        }
        // Stars, and what was put away, are somebody's who has an account, so with none there are none.
        if self.access.accounts.is_empty() && self.access.links.is_empty() {
            return false;
        }
        let mut access = std::mem::take(&mut self.access);
        // The rules read the team, so it has its access while they do.
        self.access.clone_from(&access);
        let until = at.plus_seconds(SPENT_SECONDS);
        let left = &mut access.left;
        let before = access.accounts.len();
        access.accounts.retain(|hash, account| {
            let stands = self.account_stands(account);
            if !stands {
                left.insert(hash.clone(), until);
            }
            stands
        });
        while left.len() > MAX_SPENT {
            let first = left.iter().min_by_key(|(_, until)| **until);
            let Some(hash) = first.map(|(hash, _)| hash.clone()) else {
                break;
            };
            left.remove(&hash);
        }
        self.access.accounts.clone_from(&access.accounts);
        access.end_links(at, |_, link| !self.link_stands(link));
        let gone = access.accounts.len() < before;
        access.stars.retain(|person_id, _| self.has_account(person_id));
        access.put_away.retain(|person_id, _| self.has_account(person_id));
        access
            .notes_away
            .retain(|person_id, _| self.has_account(person_id));
        self.access = access;
        gone
    }

    /// Ends every invitation, opened or not, that a secret of that version or a lower one let in, other than those
    /// of the installation that is spared, and with `owners_stay` of every owner.
    pub(crate) fn sweep_access(&mut self, max_version: u32, except: &str, owners_stay: bool, at: Timestamp) {
        let grounds = self.access.links.values().map(|link| &link.ground);
        let invited = self
            .access
            .accounts
            .values()
            .filter_map(|account| account.invited.as_ref());
        let grounds = grounds.chain(invited.map(|invited| &invited.ground));
        let stay = grounds.filter(|ground| owners_stay && self.is_owners(&ground.root));
        let stay: BTreeSet<String> = stay.map(|ground| ground.root.clone()).collect();
        let swept = |ground: &Ground| ground.is_swept(max_version, except) && !stay.contains(&ground.root);
        self.access.end_links(at, |_, link| swept(&link.ground));
        for account in self.access.accounts.values_mut() {
            if account
                .invited
                .as_ref()
                .is_some_and(|invited| swept(&invited.ground))
            {
                account.invited = None;
            }
        }
    }

    /// The name that a person is shown with.
    pub(crate) fn person_name(&self, person_id: &str) -> &str {
        let person = self.people.persons.get(self.people.now(person_id));
        person.map_or("", |person| person.shown_name())
    }

    /// Who invited an account, as answers say it.
    fn inviter(&self, account: &Account) -> Option<Value> {
        let invited = account.invited.as_ref()?;
        let person_id = self.person_of_maker(&invited.by).unwrap_or(&invited.by_person);
        Some(self.said_of(person_id, &invited.by))
    }

    /// A maker, as answers say it: the person, or for an installation that waits for the owner its label.
    fn said_of(&self, person_id: &str, maker: &Maker) -> Value {
        match maker {
            _ if !person_id.is_empty() => {
                json!({"person_id": self.people.now(person_id), "name": self.person_name(person_id)})
            }
            Maker::Installation(principal_ref) => json!({"name": self.label(principal_ref)}),
            Maker::Account(_) => json!({"name": ""}),
        }
    }

    /// What the owner is shown of accounts, by person.
    pub(crate) fn accounts_shown(&self) -> BTreeMap<&str, Vec<Value>> {
        let mut shown: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for account in self.access.accounts.values() {
            let mut line = Map::new();
            line.insert("provider".into(), json!(account.provider));
            line.insert("name".into(), json!(account.name));
            line.insert("address".into(), json!(account.address));
            line.insert("since".into(), json!(account.since.rfc3339()));
            if let Some(by) = self.inviter(account) {
                line.insert("invited_by".into(), by);
            }
            let of_person = shown.entry(self.people.now(&account.person_id)).or_default();
            of_person.push(Value::Object(line));
        }
        shown
    }

    /// The persons the owner removed, by the ids they have now.
    pub(crate) fn removed_persons(&self) -> BTreeSet<&str> {
        let removed = self.access.removed.iter();
        removed.map(|id| self.people.now(id)).collect()
    }

    /// The persons who could read the board and can no more: nobody is signed in as them, and no computer that is in the
    /// team is theirs, or may be when the owner says so. Such is whoever the owner removed, a member who left, and whomever
    /// a revocation put out. Whoever was never here is not: the board names somebody who joins next week as well, and a
    /// team that moves in those who have not come yet.
    ///
    /// Whoever reads the board may know that much, because the app offers them nobody whom nothing reaches. How it came
    /// about is told to the owner alone.
    #[must_use]
    pub fn gone(&self) -> Vec<String> {
        let now = |person_id: &str| self.people.now(person_id).to_owned();
        let accounts = self.access.accounts.values();
        let accounts = accounts.map(|account| now(&account.person_id));
        let ties = self.people.ties.iter();
        let active = ties.filter(|(principal_ref, _)| self.active(principal_ref));
        let here: BTreeSet<String> = accounts
            .chain(active.map(|(_, tie)| now(&tie.person_id)))
            .collect();
        let had_computer = self.people.ties.values().map(|tie| now(&tie.person_id));
        let removed = self.removed_persons().into_iter().map(str::to_owned);
        let mut were = people::left_untied(self);
        were.extend(had_computer.chain(removed));
        let persons = self.people.persons.iter();
        let mut gone: Vec<String> = persons
            .filter(|(id, _)| self.people.now(id) == id.as_str() && !here.contains(*id))
            // Somebody with no label came by an invitation: here, unless a team that is moving in brought them.
            .filter(|(id, person)| {
                let was_invited = person.labels.is_empty() && !person.not_here;
                were.contains(*id) || (was_invited && (self.settled || person.brought == 0))
            })
            .map(|(id, _)| id.clone())
            .collect();
        if !gone.is_empty() {
            // Somebody who joined again from another computer waits there for the owner, and reads the board meanwhile.
            let may_be = people::may_be_here(self);
            gone.retain(|id| !may_be.contains(id));
        }
        // A gateway is nobody whom something can be given to or asked of, whether the server has it still or not.
        let gateways = self.people.persons.iter();
        let gateways = gateways.filter(|(id, _)| people::gateway_of(&self.team_ref, id).is_some());
        let gateways: Vec<String> = gateways.map(|(id, _)| id.clone()).collect();
        gone.retain(|id| !gateways.contains(id));
        gone.extend(gateways);
        gone.sort();
        gone
    }

    /// The invitations nobody has opened yet, for the owner.
    pub(crate) fn invitations_shown(&self, now: Timestamp) -> Vec<Value> {
        let open = self.access.links.iter();
        open.filter(|(_, link)| link.installation.is_empty() && link.ends_at > now)
            .map(|(hash, link)| {
                let by = self.person_of_maker(&link.maker).unwrap_or_default();
                let mut line = Map::new();
                line.insert("invitation_id".into(), json!(link_id(hash)));
                line.insert("name".into(), json!(link.name));
                if !link.person_id.is_empty() {
                    line.insert("person_id".into(), json!(self.people.now(&link.person_id)));
                }
                line.insert("by".into(), self.said_of(by, &link.maker));
                line.insert("ends_at".into(), json!(link.ends_at.rfc3339()));
                Value::Object(line)
            })
            .collect()
    }

    /// Everyone who is let in, for [`Self::let_out`].
    pub(crate) fn all_let_in(&self) -> Vec<LetIn> {
        let accounts = self.access.accounts.values();
        accounts
            .map(|account| LetIn {
                person_id: self.people.now(&account.person_id).to_owned(),
                invited_by: self.inviter(account),
            })
            .collect()
    }

    /// Whom an act let out of the app, given who was in before it: each with who had invited them.
    pub(crate) fn let_out(&self, before: &[LetIn]) -> Vec<Value> {
        let mut out: BTreeMap<&str, Value> = BTreeMap::new();
        for LetIn {
            person_id,
            invited_by,
        } in before
        {
            if self.has_account(person_id) {
                continue;
            }
            let mut line = json!({"person_id": person_id, "name": self.person_name(person_id)});
            if let Some(by) = invited_by {
                line["invited_by"] = by.clone();
            }
            out.insert(person_id, line);
        }
        out.into_values().collect()
    }

    /// Whether a revocation by secret version ends an invitation, opened or not. With `owners_stay` it ends none of an owner's.
    pub(crate) fn sweeps_access(&self, max_version: u32, except: &str, owners_stay: bool) -> bool {
        let links = self.access.links.values().map(|link| &link.ground);
        let accounts = self
            .access
            .accounts
            .values()
            .filter_map(|account| account.invited.as_ref());
        let mut grounds = links.chain(accounts.map(|invited| &invited.ground));
        grounds.any(|ground| {
            ground.is_swept(max_version, except) && !(owners_stay && self.is_owners(&ground.root))
        })
    }

    /// The accounts that go with an installation when the owner parts it from its person: those that came by its own
    /// link and by no other that is the person's still, and those that nothing else would let in.
    pub(crate) fn accounts_with(&self, principal_ref: &str) -> Vec<(String, Account)> {
        let Some(person_id) = self.people.person_of(principal_ref) else {
            return Vec::new();
        };
        let alone = self
            .confirmed_installations(person_id)
            .all(|of| of == principal_ref);
        let goes = |through: &BTreeSet<String>| {
            let mut others = through.iter().filter(|of| *of != principal_ref);
            through.contains(principal_ref) && !others.any(|of| self.people.person_of(of) == Some(person_id))
        };
        let accounts = self.access.accounts.iter();
        accounts
            .filter(|(_, account)| {
                self.people.now(&account.person_id) == person_id
                    && account.invited.is_none()
                    && (alone || goes(&account.through))
            })
            .map(|(key, account)| (key.clone(), account.clone()))
            .collect()
    }
}

impl State {
    /// Lets go of what stands on nothing any more in a team, and of the browsers whose account is in no team.
    pub(crate) fn prune_access(&mut self, team_ref: &str, at: Timestamp) {
        let Some(team) = self.teams.get_mut(team_ref) else {
            return;
        };
        let gone = team.prune_access(at);
        // Whose account went just now may be in the team no more.
        team.prune_trials();
        if gone {
            self.prune_browsers();
        }
    }

    /// A browser stays signed in while a team knows its account, and while one says that it was in it: that one is told so,
    /// and is let in nowhere.
    pub(crate) fn prune_browsers(&mut self) {
        let teams = &self.teams;
        self.browsers.retain(|_, browser| {
            let mut teams = teams.values();
            teams.any(|Team { access, .. }| {
                access.accounts.contains_key(&browser.account) || access.left.contains_key(&browser.account)
            })
        });
    }

    /// The teams that the account was let in to, and is not any more.
    fn left_by(&self, account: &str, now: Timestamp) -> impl Iterator<Item = &Team> {
        let teams = self.teams.values();
        teams.filter(move |team| team.access.left.get(account).is_some_and(|until| *until > now))
    }

    /// The account a browser is signed in with.
    fn browser(&self, browser: Option<&str>, now: Timestamp) -> Option<&str> {
        let browser = self.browsers.get(browser?)?;
        (browser.ends_at > now).then_some(browser.account.as_str())
    }

    /// The team and the link of that hash, when it still lets somebody in.
    fn link(&self, hash: &str, now: Timestamp) -> Result<(&Team, &Link), Error> {
        self.teams
            .values()
            .find_map(|team| team.access.links.get(hash).map(|link| (team, link)))
            .filter(|(team, link)| link.ends_at > now && team.link_stands(link))
            .ok_or_else(|| self.link_ended(hash, now))
    }

    /// Why a link lets nobody in, as far as the server still knows it.
    fn link_ended(&self, hash: &str, now: Timestamp) -> Error {
        let mut teams = self.teams.values();
        let spent = teams.find_map(|team| {
            let ran_out = || team.access.links.contains_key(hash).then_some(false);
            let known = team.access.spent.get(hash).filter(|spent| spent.until > now);
            known.map(|spent| spent.used).or_else(ran_out)
        });
        match spent {
            Some(true) => Error::conflict("this link was used: it lets one person in, once", "link_used"),
            Some(false) => Error::conflict(
                "this link is over: it ran out, or was taken back. Ask for a new one",
                "link_over",
            ),
            None => Error::conflict(
                "this link lets nobody in: it was used, it ended, or whoever made it withdrew it or is no longer let \
                 in. Ask for a new one",
                "link_ended",
            ),
        }
    }
}

/// The name of a link: what `withdraw` takes.
fn link_id(hash: &str) -> &str {
    &hash[..LINK_ID_CHARS.min(hash.len())]
}

fn removed() -> Error {
    Error::conflict(
        "an owner of the team removed this person from the board's app, and only an owner lets them in again",
        "person_removed",
    )
}

fn not_signed_in() -> Error {
    Error {
        message: "sign in first".to_owned(),
        ..Error::unknown_credential()
    }
}

/// A name or an address of a provider's, as one short line.
fn shown(text: &str) -> String {
    clean_label(&text.chars().take(MAX_SHOWN_CHARS).collect::<String>())
}

/// What an invitation is asked for with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invitation {
    /// The name of a new person.
    pub name: String,
    /// Or a person the board already names.
    pub person_id: String,
}

impl Invitation {
    /// Reads one: a name, or the id of a person.
    ///
    /// # Errors
    /// `invalid_input` when it has neither, or both, or a name that is none.
    pub fn read(document: &Document) -> Result<Self, Error> {
        let person_id = document.named_text("person_id")?.unwrap_or_default();
        let name = document.named_text("name")?.unwrap_or_default();
        if person_id.is_empty() == name.is_empty() {
            return Err(if name.is_empty() {
                Error::required("name")
            } else {
                Error::invalid_value("person_id", "a person or the name of a new one, and not both")
            });
        }
        let cleaned = clean_label(&name);
        if person_id.is_empty() && cleaned.is_empty() {
            return Err(Error::invalid_value(
                "name",
                "a name with something to read in it",
            ));
        }
        Ok(Self {
            name: cleaned,
            person_id,
        })
    }
}

/// The stars with one of them at a place, or without it. A place behind the last is the last.
fn placed(mut stars: Vec<String>, star: &str, place: Option<usize>) -> Vec<String> {
    stars.retain(|other| other != star);
    if let Some(place) = place {
        stars.insert(place.min(stars.len()), star.to_owned());
    }
    stars
}

/// The comments a person put away, with one more behind the others, or without it.
fn noted(mut notes: Vec<String>, note: &str, back: bool) -> Vec<String> {
    let had = notes.iter().position(|other| other == note);
    match (had, back) {
        (Some(at), true) => drop(notes.remove(at)),
        (None, false) => {
            notes.push(note.to_owned());
            notes.drain(..notes.len().saturating_sub(MAX_NOTES_AWAY));
        }
        _ => {}
    }
    notes
}

/// Whether a text names a comment: the work item's id and the comment's version. Whether there is such a comment is
/// the board's to know.
fn check_note(note: &str) -> Result<(), Error> {
    let named = note.split_once(' ').is_some_and(|(item, version)| {
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        item.len() == 16 && version.len() == 8 && item.bytes().chain(version.bytes()).all(hex)
    });
    if named {
        return Ok(());
    }
    Err(Error::invalid_value(
        "note",
        "a work item's id and the version of a comment on it",
    ))
}

/// Whether a text can be a star: an address within the team, as the app writes it. What it leads to is the app's to
/// know.
fn check_star(star: &str) -> Result<(), Error> {
    if star.len() > MAX_STAR_BYTES {
        return Err(Error::too_long("star", MAX_STAR_BYTES, star.len(), "bytes"));
    }
    if star.is_empty() || !star.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(Error::invalid_value("star", "an address within the team's board"));
    }
    Ok(())
}

/// The outcome of events that are applied now.
pub(crate) fn outcome(state: &mut State, events: Vec<Event>, result: Value, now: Timestamp) -> Outcome {
    let mut more = pack(state, events, now).into_iter();
    Outcome {
        result,
        entry: more.next(),
        more: more.collect(),
    }
}

fn team<'a>(state: &'a State, team_ref: &str) -> Result<&'a Team, Error> {
    state.teams.get(team_ref).ok_or_else(Error::not_member)
}

/// Makes a link, and hands back its secret, which is nowhere else, with its hash.
fn make(link: Link, team_ref: &str, entropy: &mut dyn Entropy) -> (String, String, Event) {
    let secret = new_credential(entropy);
    let hash = sha256_hex(&secret);
    let event = Event::LinkMade {
        team_ref: team_ref.to_owned(),
        link_hash: hash.clone(),
        link,
    };
    (secret, hash, event)
}

/// Writes the secret of a link that was made into the whole link, for a server whose app is at `address`. It stands
/// after the `#`, so that no request for the page has it.
pub fn say_link(result: &mut Value, address: &str) {
    if let Some(answer) = result.as_object_mut()
        && let Some(Value::String(secret)) = answer.remove("link_secret")
    {
        answer.insert("link".into(), json!(format!("{address}/app/join#{secret}")));
    }
}

/// `/v1/board/open`: whether the installation's member needs a link to open the app, and the link when they do.
///
/// # Errors
/// `conflict` when the owner removed the person, or the team's board is not here.
pub fn open(
    state: &mut State,
    team_ref: &str,
    principal_ref: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = team(state, team_ref)?;
    if !team.people.made {
        return Err(Error::no_board());
    }
    if !team.installation_stands(principal_ref) {
        return Err(removed());
    }
    let mut result = json!({"team_ref": team_ref});
    let tie = team.people.ties.get(principal_ref);
    if tie.is_some_and(|tie| tie.confirmed && team.has_account(&tie.person_id)) {
        return Ok(outcome(state, Vec::new(), result, now));
    }
    let maker = Maker::Installation(principal_ref.to_owned());
    let link = Link {
        installation: principal_ref.to_owned(),
        person_id: String::new(),
        name: String::new(),
        ground: team.ground(&maker),
        maker,
        ends_at: now.plus_seconds(OWN_LINK_SECONDS),
    };
    // The installation's link from before is worth nothing from now on.
    let mut events: Vec<Event> = team
        .access
        .links
        .iter()
        .filter(|(_, link)| link.installation == principal_ref)
        .map(|(hash, _)| ended(team_ref, hash))
        .collect();
    result["ends_at"] = json!(link.ends_at.rfc3339());
    let (secret, _, made) = make(link, team_ref, entropy);
    result["link_secret"] = json!(secret);
    events.push(made);
    Ok(outcome(state, events, result, now))
}

fn ended(team_ref: &str, hash: &str) -> Event {
    Event::LinkEnded {
        team_ref: team_ref.to_owned(),
        link_hash: hash.to_owned(),
        used: false,
    }
}

fn too_many_links() -> Error {
    Error::conflict(
        "the team has as many open invitations as one may have: withdraw one, or wait until one ends",
        "too_many_links",
    )
}

/// Makes an invitation.
///
/// # Errors
/// `conflict` when the maker was removed, the board is not here or the person has an account; `unauthorized` when
/// somebody else than the owner names a person; `invalid_input` when the person is none of the team's.
pub fn invite(
    state: &mut State,
    team_ref: &str,
    maker: Maker,
    asked: &Invitation,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = team(state, team_ref)?;
    if !team.people.made {
        return Err(Error::no_board());
    }
    if !team.maker_stands(&maker) {
        return Err(removed());
    }
    let mut name = asked.name.clone();
    let mut person_id = String::new();
    let mut waits = false;
    if asked.person_id.is_empty() {
        waits = people::is_meant(team, &name, now);
    } else {
        if !team.is_owner(&maker) {
            return Err(Error::not_member());
        }
        if !team.people.persons.contains_key(&asked.person_id) {
            return Err(Error::refused_value("person_id", "a person of the team"));
        }
        team.people.now(&asked.person_id).clone_into(&mut person_id);
        if people::is_gateway(team, &person_id) {
            return Err(people::is_a_gateway());
        }
        if team.has_account(&person_id) {
            return Err(Error::conflict(
                "that person has signed in already and needs no link",
                "has_account",
            ));
        }
        team.person_name(&person_id).clone_into(&mut name);
    }
    let links = team.access.links.values();
    let open = links.filter(|link| link.installation.is_empty() && link.ends_at > now);
    if open.count() >= MAX_LINKS {
        return Err(too_many_links());
    }
    let link = Link {
        installation: String::new(),
        person_id: person_id.clone(),
        name: name.clone(),
        ground: team.ground(&maker),
        maker,
        ends_at: now.plus_seconds(INVITATION_SECONDS),
    };
    let ends_at = link.ends_at.rfc3339();
    let (secret, hash, made) = make(link, team_ref, entropy);
    let mut result = json!({
        "team_ref": team_ref,
        "invitation_id": link_id(&hash),
        "name": name,
        "link_secret": secret,
        "ends_at": ends_at,
    });
    if !person_id.is_empty() {
        result["person_id"] = json!(person_id);
    }
    if waits {
        result["waits"] = json!(true);
    }
    Ok(outcome(state, vec![made], result, now))
}

/// Gives a person the name they are shown with: the person themselves, or the team's owner (ADR 0091).
///
/// # Errors
/// `unauthorized` when it is neither; what [`people::name`] refuses.
pub fn name(
    state: &mut State,
    team_ref: &str,
    by: &Maker,
    asked: &people::Naming,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = team(state, team_ref)?;
    let by_person = team.person_of_maker(by).unwrap_or_default().to_owned();
    // Whoever asks and names nobody means themselves.
    let person_id = match asked.person_id.as_str() {
        "" if by_person.is_empty() => {
            return Err(Error::conflict(
                "nobody on the board is known as you yet: an owner of the team says who you are",
                "nobody_yet",
            ));
        }
        "" => &by_person,
        named => named,
    };
    let is_own = !by_person.is_empty() && team.people.now(person_id) == by_person;
    if !is_own && !team.is_owner(by) {
        return Err(Error::not_yours());
    }
    let installation = match by {
        Maker::Installation(principal_ref) => principal_ref,
        Maker::Account(_) => "",
    };
    let asked = people::Naming {
        person_id: person_id.to_owned(),
        ..asked.clone()
    };
    let person_id = asked.person_id.as_str();
    let by = (installation, by_person.as_str(), team.is_owner(by));
    let events = people::name(team, by, &asked, now, entropy)?;
    let shown = |state: &State| {
        let people = &state.teams[team_ref].people;
        let person = &people.persons[people.now(person_id)];
        [person.shown_name().to_owned(), person.shown_says().to_owned()]
    };
    let had = shown(state);
    let mut outcome = settled(state, events, Value::Null, now);
    let is = shown(state);
    let person_id = state.teams[team_ref].people.now(person_id);
    let [name, says] = &is;
    outcome.result = json!({
        "team_ref": team_ref,
        "person_id": person_id,
        "name": name,
        "says": says,
        "changed": is != had,
    });
    Ok(outcome)
}

/// Says which installations of a team are gateways of the server's own ([`people::gateways`]). No request reaches it.
#[must_use]
pub fn gateways(
    state: &mut State,
    team_ref: &str,
    said: &people::Gateways,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Outcome {
    let team = state.teams.get(team_ref);
    let events = team.map(|team| people::gateways(team, said, now, entropy));
    settled(state, events.unwrap_or_default(), Value::Null, now)
}

/// Withdraws an invitation that nobody has opened: its maker, or the team's owner.
///
/// # Errors
/// `invalid_input` when none of that name waits, or it is somebody else's and the caller is not the team's owner.
pub fn withdraw(
    state: &mut State,
    team_ref: &str,
    by: &Maker,
    invitation_id: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let team = team(state, team_ref)?;
    let theirs = |link: &Link| {
        link.maker == *by
            || team.is_owner(by)
            || team
                .person_of_maker(by)
                .is_some_and(|person| team.person_of_maker(&link.maker) == Some(person))
    };
    let mut links = team.access.links.iter();
    let (hash, link) = links
        .find(|(hash, link)| {
            link.installation.is_empty()
                && link_id(hash) == invitation_id
                && link.ends_at > now
                && theirs(link)
        })
        .ok_or_else(|| {
            Error::refused_value("invitation_id", "an invitation of yours that nobody has opened")
        })?;
    let result = json!({"team_ref": team_ref, "invitation_id": invitation_id, "name": link.name});
    let events = vec![ended(team_ref, hash)];
    Ok(outcome(state, events, result, now))
}

/// The owner removes a person from the app: their accounts, the browsers signed in with them and the links they made
/// end. It says which of their installations are members still, because it ends none of them.
///
/// # Errors
/// `unauthorized` when the caller is not the owner; `invalid_input` when the person is none of the team's, or is the
/// owner.
pub fn remove(
    state: &mut State,
    team_ref: &str,
    by: &Maker,
    person_id: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let team = team(state, team_ref)?;
    if !team.is_owner(by) {
        return Err(Error::not_member());
    }
    if !team.people.persons.contains_key(person_id) {
        return Err(Error::refused_value("person_id", "a person of the team"));
    }
    let person_id = team.people.now(person_id).to_owned();
    if team.is_shown_as_owner(&person_id) {
        return Err(Error::refused_value(
            "person_id",
            "a person who does not own the team: take the ownership away from them first",
        ));
    }
    let installations: Vec<Value> = team
        .people
        .ties
        .iter()
        .filter(|(principal_ref, tie)| {
            team.people.now(&tie.person_id) == person_id && team.active(principal_ref)
        })
        .map(|(principal_ref, _)| {
            let mut line = json!({"principal_ref": principal_ref});
            if !team.label(principal_ref).is_empty() {
                line["human_label"] = json!(team.label(principal_ref));
            }
            line
        })
        .collect();
    // One who was let in again with a link that nobody has opened is out already, and the link ends.
    let changed = !team.is_removed(&person_id) || team.has_link(&person_id);
    let result = json!({
        "team_ref": team_ref,
        "person_id": person_id,
        "name": team.person_name(&person_id),
        "changed": changed,
        "installations": installations,
    });
    let events = changed.then(|| Event::PersonRemoved {
        team_ref: team_ref.to_owned(),
        person_id,
    });
    Ok(outcome(state, events.into_iter().collect(), result, now))
}

/// What the page of a link says before anyone signs in: whose team, who made it, and for an installation's own link
/// which installation, so that its member can say whether it is theirs.
///
/// # Errors
/// `conflict` when the link lets nobody in.
pub fn look(state: &State, link_hash: &str, now: Timestamp) -> Result<Value, Error> {
    let (team, link) = state.link(link_hash, now)?;
    let mut result = json!({"team_name": team.team_name, "ends_at": link.ends_at.rfc3339()});
    if let Some(member) = team.members.get(&link.installation) {
        result["installation"] = json!({
            "human_label": member.human_label,
            "principal_ref": link.installation,
            "joined_at": member.joined_at.rfc3339(),
        });
    } else {
        let by = team.person_of_maker(&link.maker).unwrap_or_default();
        result["name"] = json!(link.name);
        result["by"] = team.said_of(by, &link.maker);
        // Whoever opens the link knows nobody here yet, so they are told when the team's owner has not said who that is.
        let known = team.people.persons.get(team.people.now(by));
        if team.people.made && known.is_none_or(|person| person.waits) {
            result["by"]["waits"] = json!(true);
        }
    }
    Ok(result)
}

/// Spends a link whose reader says that it is not theirs.
///
/// # Errors
/// `conflict` when the link lets nobody in anyway.
pub fn refuse(state: &mut State, link_hash: &str, now: Timestamp) -> Result<Outcome, Error> {
    let (team, _) = state.link(link_hash, now)?;
    let events = vec![ended(&team.team_ref, link_hash)];
    Ok(outcome(state, events, json!({"refused": true}), now))
}

/// An account as a provider's token states it, already checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    /// The hash of the provider's name and the account's key there.
    pub account: String,
    /// The provider's name.
    pub provider: String,
    /// The name to show.
    pub name: String,
    /// The address to show.
    pub address: String,
}

impl Identity {
    /// An account of `provider`, whose own unchanging key for it is `key`.
    #[must_use]
    pub fn new(provider: &str, key: &str, name: &str, address: &str) -> Self {
        Self {
            account: sha256_hex(&format!("brigade account\n{provider}\n{key}")),
            provider: provider.to_owned(),
            name: shown(name),
            address: shown(address),
        }
    }
}

/// A sign-in that a provider vouched for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignIn {
    /// Who.
    pub identity: Identity,
    /// The hash of the link they opened, when they came with one.
    pub link: Option<String>,
    /// The hash of the cookie of a browser that is signed in, whose person this account is another one of.
    pub added_to: Option<String>,
    /// The hash of the cookie the browser had, which ends with this sign-in.
    pub had: Option<String>,
    /// The hash of the cookie it gets.
    pub browser: String,
}

/// Signs somebody in, by the rules of the module. The answer says what came of the link.
///
/// # Errors
/// `conflict` when the link lets nobody in, the account is nobody's here and there is no link, or an account that is
/// to be added is somebody already.
pub fn sign_in(
    state: &mut State,
    who: &SignIn,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    if let Some(browser) = &who.added_to {
        return add_account(state, who, browser, now);
    }
    let mut events = Vec::new();
    let mut result = json!({"let_in": false});
    // The team this sign-in lets the account in to, whose record of it is new.
    let mut through = "";
    if let Some(hash) = &who.link {
        let (team, link) = state.link(hash, now)?;
        let known = team.person_of_account(&who.identity.account);
        if link.installation.is_empty() && known.is_some() {
            // Nobody is let in by it, so it goes on waiting for whom it is for.
            result["already_in"] = json!(true);
        } else {
            let own = !link.installation.is_empty();
            let (mut made, person_id) = if own {
                own_link(team, link, known, now, entropy)?
            } else if link.person_id.is_empty() {
                people::invited(team, &link.name, now, entropy)?
            } else {
                let person_id = team.people.now(&link.person_id).to_owned();
                (people::comes(team, &person_id, now, entropy), person_id)
            };
            // An account that comes by an own link comes through that installation too.
            if known.is_none() || own {
                let had = team.let_in(&who.identity.account);
                let before = had.into_iter().flat_map(|had| &had.through);
                let mut machines: BTreeSet<String> = before
                    .filter(|of| team.people.person_of(of) == Some(person_id.as_str()))
                    .cloned()
                    .collect();
                machines.extend(own.then(|| link.installation.clone()));
                let let_in = Event::AccountLetIn {
                    team_ref: team.team_ref.clone(),
                    account: who.identity.account.clone(),
                    access: Account {
                        person_id,
                        provider: who.identity.provider.clone(),
                        name: who.identity.name.clone(),
                        address: who.identity.address.clone(),
                        since: had.map_or(now, |had| had.since),
                        through: machines,
                        invited: had.map_or_else(
                            || {
                                (!own).then(|| Invited {
                                    by: link.maker.clone(),
                                    by_person: team
                                        .person_of_maker(&link.maker)
                                        .unwrap_or_default()
                                        .to_owned(),
                                    ground: link.ground.clone(),
                                })
                            },
                            |had| had.invited.clone(),
                        ),
                    },
                };
                through = team.team_ref.as_str();
                // It stands on the tie, and what comes before the tie may let go of what stands on nothing.
                let tie = made
                    .iter()
                    .position(|event| matches!(event, Event::PersonTied { .. }));
                made.insert(tie.unwrap_or(made.len()), let_in);
            }
            events.extend(made);
            events.push(Event::LinkEnded {
                team_ref: team.team_ref.clone(),
                link_hash: hash.clone(),
                used: true,
            });
            result = json!({"let_in": true, "team_ref": team.team_ref, "team_name": team.team_name});
        }
    }
    let let_in = result["let_in"] == true;
    let mut teams = state.teams.values();
    if !let_in && !teams.any(|team| team.let_in(&who.identity.account).is_some()) {
        let left = state.left_by(&who.identity.account, now);
        let names: Vec<&str> = left.map(|team| team.team_name.as_str()).collect();
        if !names.is_empty() {
            let error = Error::conflict("this account is not in the team any more", "left_team");
            return Err(error.with("team_name", names.join(", ")));
        }
        return Err(Error::conflict(
            "this account is in no team here: ask somebody in the team for a link",
            "unknown_account",
        ));
    }
    events.extend(refreshed(state, &who.identity, through));
    events.push(Event::BrowserSignedIn {
        browser_hash: who.browser.clone(),
        account: who.identity.account.clone(),
        ends_at: now.plus_seconds(BROWSER_SECONDS),
        had: who.had.clone().unwrap_or_default(),
    });
    Ok(outcome(state, events, result, now))
}

/// An installation's own link was opened: who its member is from now on.
fn own_link(
    team: &Team,
    link: &Link,
    known: Option<&str>,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<(Vec<Event>, String), Error> {
    let principal_ref = &link.installation;
    let tie = team.people.ties.get(principal_ref);
    let theirs = tie.map(|tie| team.people.now(&tie.person_id));
    if let Some(person_id) = known {
        // The account says who the installation is. Whom a label made of it may be the same, which the owner says.
        let alone = theirs.filter(|theirs| *theirs != person_id && !team.has_account(theirs));
        let mut events = people::signed_in(team, principal_ref, person_id, alone, now, entropy);
        let is_owning = team.owner() == Some(principal_ref.as_str());
        if let Some(whose) = theirs.filter(|theirs| *theirs != person_id && team.is_owner_person(theirs)) {
            if is_owning {
                // Whose computer it was until now is an owner still: nobody took that from them.
                let stays = Event::TeamOwnerSet {
                    team_ref: team.team_ref.clone(),
                    person_id: whose.to_owned(),
                    called: String::new(),
                    is: true,
                    by: Word::default(),
                };
                events.insert(0, stays);
            } else if team.is_last_without(whose, principal_ref) {
                return Err(Error::conflict(
                    "this installation is all that makes its person an owner of the team, and nobody else is one who can act: say \
                     first that the account's person and that one are the same, or sign in with another account",
                    "is_two_persons",
                ));
            }
        }
        return Ok((events, person_id.to_owned()));
    }
    match theirs {
        // A label alone gives nobody an owner's place: whoever signs in from there is somebody of their own, and an owner is asked.
        Some(person_id)
            if !team.has_account(person_id)
                && (!team.is_owner_person(person_id) || team.is_owner_installation(principal_ref)) =>
        {
            let events = people::signed_in(team, principal_ref, person_id, None, now, entropy);
            Ok((events, person_id.to_owned()))
        }
        Some(_) if tie.is_some_and(|tie| tie.confirmed) => Err(Error::conflict(
            "this installation's person signs in with another account: sign in with that one, or ask an owner of the team",
            "other_account",
        )),
        _ => people::stands_alone(team, principal_ref, now, entropy),
    }
}

/// What a provider says of an account now, in every other team that knows it.
fn refreshed(state: &State, identity: &Identity, except: &str) -> Vec<Event> {
    let teams = state.teams.values().filter(|team| team.team_ref != except);
    teams
        .filter_map(|team| {
            let account = team.access.accounts.get(&identity.account)?;
            let same = account.name == identity.name && account.address == identity.address;
            (!same).then(|| Event::AccountLetIn {
                team_ref: team.team_ref.clone(),
                account: identity.account.clone(),
                access: Account {
                    name: identity.name.clone(),
                    address: identity.address.clone(),
                    ..account.clone()
                },
            })
        })
        .collect()
}

/// Gives whoever is signed in another account, in each of their teams.
fn add_account(state: &mut State, who: &SignIn, browser: &str, now: Timestamp) -> Result<Outcome, Error> {
    let signed_in = state.browser(Some(browser), now).ok_or_else(not_signed_in)?;
    let mut events = Vec::new();
    for team in state.teams.values() {
        let Some(account) = team.let_in(signed_in) else {
            continue;
        };
        if team.access.accounts.contains_key(&who.identity.account) {
            continue;
        }
        events.push(Event::AccountLetIn {
            team_ref: team.team_ref.clone(),
            account: who.identity.account.clone(),
            access: Account {
                provider: who.identity.provider.clone(),
                name: who.identity.name.clone(),
                address: who.identity.address.clone(),
                since: now,
                ..account.clone()
            },
        });
    }
    if events.is_empty() {
        return Err(Error::conflict(
            "this account is in the team already. If it is another person's there who is you too, ask the team's \
             owner to join the two",
            "account_taken",
        ));
    }
    Ok(outcome(state, events, json!({"added": true}), now))
}

/// Which acts a browser asks for, beside those of a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Who am I, and in which teams.
    Me,
    /// The same, with the pictures of the teams that the page does not have yet.
    MeWith(Pictures),
    /// Sign this browser out, or every one of the person's.
    SignOut {
        /// Every one.
        everywhere: bool,
    },
    /// Make an invitation.
    Invite(String, Invitation),
    /// Withdraw one.
    Withdraw(String, String),
    /// Remove a person.
    Remove(String, String),
    /// Put a star at a place among the person's others, or take it away: the team, the star and the place.
    Star(String, String, Option<usize>),
    /// Put away one of what the app says once: the team, and which.
    PutAway(String, String),
    /// Put away a comment that is for the person, or take it back: the team, the comment and whether it comes back.
    NoteAway(String, String, bool),
    /// Set the team's own picture, or take it away.
    Picture(String, Option<Picture>),
    /// To bring a board from another tool, which is in trial: the team's name, whether it is the one team of the server, and whether it has
    /// files on.
    WayIn(&'static Trial, String),
    /// Which features are in trial, and for whom each is on.
    Trials(String),
    /// Make somebody an owner, or take that away.
    Owner(String, owners::Asked),
    /// Say that what the person is told of the owners was seen: the team, and up to which change.
    OwnersSeen(String, u64),
    /// Turn one on or off: the team, its name and for whom it is on, and the boards of another tool that whoever does it was told of, by
    /// their ids there: from now on what the feature is about goes to each of these.
    Trial(String, String, Option<For>, BTreeSet<String>),
    /// Who is in the team.
    People(String),
    /// Give a person the name they are shown with.
    Name(String, people::Naming),
    /// Confirm who is who.
    Confirm(String, people::Confirmation),
    /// One person turns out to be another: the one who stays, and the one who is that one.
    Join(String, String, String),
    /// An installation is a new person from now on, or a person is somebody of their own.
    Part(String, people::Parted),
}

/// Which pictures a page is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pictures {
    /// The hashes of those it has.
    pub had: Vec<String>,
    /// The one team whose picture it shows now; none for every team's.
    pub of: Option<String>,
}

/// Answers a browser that is signed in.
///
/// # Errors
/// `unauthorized` when it is not signed in; `not_member` when its account is not let in to the team it names; and
/// what the act is refused with.
pub fn act(
    state: &mut State,
    browser: Option<&str>,
    act: &Act,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let account = state.browser(browser, now).ok_or_else(not_signed_in)?.to_owned();
    let maker = Maker::Account(account.clone());
    let of_team = |state: &State, team_ref: &str| match state.teams.get(team_ref) {
        Some(team) if team.let_in(&account).is_some() => Ok(()),
        _ => Err(Error::not_member()),
    };
    // Asked of the state this act changes, so an owner of a moment ago changes nothing.
    let of_owner = |state: &State, team_ref: &str| {
        of_team(state, team_ref)?;
        let owner = state.teams[team_ref].is_owner(&maker);
        if owner { Ok(()) } else { Err(Error::not_owner()) }
    };
    match act {
        Act::Me => {
            let result = me(state, &account, None, now);
            Ok(outcome(state, Vec::new(), result, now))
        }
        Act::MeWith(pictures) => {
            let result = me(state, &account, Some(pictures), now);
            Ok(outcome(state, Vec::new(), result, now))
        }
        Act::Picture(team_ref, picture) => {
            of_owner(state, team_ref)?;
            let changed = (state.teams[team_ref].picture != *picture).then(|| Event::TeamSet {
                team_ref: team_ref.clone(),
                picture: Some(Setting::of(picture.as_ref())),
                trial: None,
                follows: None,
                others: None,
            });
            let mut result = json!({"team_ref": team_ref});
            if let Some(picture) = picture {
                result["picture"] = json!({"hash": picture.hash});
            }
            Ok(outcome(state, changed.into_iter().collect(), result, now))
        }
        Act::WayIn(tool, team_ref) => {
            of_owner(state, team_ref)?;
            let team = &state.teams[team_ref];
            if team.trials.get(tool.name) != Some(&For::Everybody) {
                return Err(Error::not_on());
            }
            let connected = team.connected(tool.name).map(|(_, had)| had);
            let boards: Vec<&String> = { connected.iter() }.flat_map(|had| had.boards.keys()).collect();
            let here = { connected.iter() }.flat_map(|had| &had.boards);
            let here = here.map(|(id, its)| json!({"id": id, "name": its.name, "link": its.link}));
            let whole = connected.and_then(|had| {
                let added = had.whole.as_ref()?;
                Some(json!({"workspace": had.workspace, "added": added}))
            });
            Ok(Outcome::read(json!({
                "team_name": team.team_name, "is_only": state.teams.len() == 1,
                "has_files": team.trials.contains_key(trials::FILES.name), "whole": whole, "boards": boards,
                "here": Vec::from_iter(here), "most": crate::connections::most_boards(tool.name),
            })))
        }
        Act::Trials(team_ref) => {
            of_owner(state, team_ref)?;
            Ok(Outcome::read(state.teams[team_ref].switches()))
        }
        Act::Trial(team_ref, name, is, goes_to) => {
            of_owner(state, team_ref)?;
            let trial = trials::named(name)?;
            let team = &state.teams[team_ref];
            let is = match is {
                Some(For::People(_)) if trial.is_whole => {
                    return Err(Error::invalid_value("is", "off, everybody"));
                }
                Some(For::People(chosen)) => team.choose(chosen)?,
                is => is.clone(),
            };
            let changed = (team.trials.get(trial.name) != is.as_ref()).then(|| Event::TeamSet {
                team_ref: team_ref.clone(),
                picture: None,
                trial: Some(Switch {
                    name: trial.name.to_owned(),
                    is: Setting::of(is.as_ref()),
                }),
                follows: None,
                others: None,
            });
            let mut events: Vec<Event> = changed.into_iter().collect();
            if !events.is_empty()
                && is.is_some()
                && trial.name == trials::FILES.name
                && let Some(by) = team.person_of_account(&account)
            {
                events.extend(crate::connections::give_to(team, goes_to, by, now));
            }
            let mut outcome = outcome(state, events, Value::Null, now);
            outcome.result = state.teams[team_ref].switches();
            Ok(outcome)
        }
        Act::Owner(team_ref, asked) => {
            of_owner(state, team_ref)?;
            owners::set(state, team_ref, &maker, asked, now)
        }
        Act::OwnersSeen(team_ref, nth) => {
            let team = team(state, team_ref)?;
            let person_id = team
                .person_of_account(&account)
                .ok_or_else(Error::not_member)?
                .to_owned();
            // No further than there is something, so that nobody has seen what comes next.
            let nth = team.owners.count.min(*nth);
            let is_new = team
                .told_of_owners(&person_id)
                .iter()
                .any(|told| told["nth"].as_u64() <= Some(nth));
            let seen = is_new.then(|| Event::TeamOwnersSeen {
                team_ref: team_ref.clone(),
                person_id: person_id.clone(),
                nth,
            });
            let mut outcome = outcome(state, seen.into_iter().collect(), Value::Null, now);
            outcome.result = json!({"team_ref": team_ref, "owners_told": state.teams[team_ref].told_of_owners(&person_id)});
            Ok(outcome)
        }
        Act::SignOut { everywhere } => {
            let events = if *everywhere {
                let signed_out = |account| Event::BrowserSignedOut {
                    browser_hash: String::new(),
                    account,
                };
                all_of(state, account).into_iter().map(signed_out).collect()
            } else {
                vec![Event::BrowserSignedOut {
                    browser_hash: browser.unwrap_or_default().to_owned(),
                    account: String::new(),
                }]
            };
            Ok(outcome(state, events, json!({"signed_out": true}), now))
        }
        Act::Invite(team_ref, asked) => {
            of_team(state, team_ref)?;
            invite(state, team_ref, maker, asked, now, entropy)
        }
        Act::Withdraw(team_ref, invitation_id) => {
            of_team(state, team_ref)?;
            withdraw(state, team_ref, &maker, invitation_id, now)
        }
        Act::Remove(team_ref, person_id) => {
            of_owner(state, team_ref)?;
            remove(state, team_ref, &maker, person_id, now)
        }
        Act::Star(team_ref, star, place) => {
            check_star(star)?;
            let team = team(state, team_ref)?;
            let person_id = team.person_of_account(&account).ok_or_else(Error::not_member)?;
            let had = team.stars(person_id);
            let stars = placed(had.clone(), star, *place);
            if stars.len() > MAX_STARS.max(had.len()) {
                return Err(Error::conflict(
                    "the person has starred as much as they can",
                    "too_many_stars",
                ));
            }
            let changed = (stars != had).then(|| Event::PersonStarred {
                team_ref: team_ref.clone(),
                person_id: person_id.to_owned(),
                star: star.clone(),
                place: *place,
            });
            let result = json!({"team_ref": team_ref, "stars": stars});
            Ok(outcome(state, changed.into_iter().collect(), result, now))
        }
        Act::PutAway(team_ref, what) => {
            if !SAID_ONCE.contains(&what.as_str()) {
                return Err(Error::invalid_value("what", "one of what the app says once"));
            }
            let team = team(state, team_ref)?;
            let person_id = team.person_of_account(&account).ok_or_else(Error::not_member)?;
            let mut all = team.put_away(person_id);
            let changed = all.insert(what).then(|| Event::PersonPutAway {
                team_ref: team_ref.clone(),
                person_id: person_id.to_owned(),
                what: what.clone(),
            });
            let result = json!({"team_ref": team_ref, "put_away": all});
            Ok(outcome(state, changed.into_iter().collect(), result, now))
        }
        Act::NoteAway(team_ref, note, back) => {
            check_note(note)?;
            let team = team(state, team_ref)?;
            let person_id = team.person_of_account(&account).ok_or_else(Error::not_member)?;
            let had = team.notes_away(person_id);
            let notes = noted(had.clone(), note, *back);
            let changed = (notes != had).then(|| Event::PersonPutNoteAway {
                team_ref: team_ref.clone(),
                person_id: person_id.to_owned(),
                note: note.clone(),
                back: *back,
            });
            let result = json!({"team_ref": team_ref, "notes_away": notes});
            Ok(outcome(state, changed.into_iter().collect(), result, now))
        }
        Act::People(team_ref) => {
            of_team(state, team_ref)?;
            Ok(Outcome::read(everybody(&state.teams[team_ref], &maker, now)))
        }
        Act::Name(team_ref, asked) => {
            of_team(state, team_ref)?;
            name(state, team_ref, &maker, asked, now, entropy)
        }
        Act::Confirm(team_ref, asked) => {
            of_owner(state, team_ref)?;
            let mut outcome = confirm_people(state, (team_ref, &maker), asked, now, entropy)?;
            let mut result = everybody(&state.teams[team_ref], &maker, now);
            result["confirmed"] = outcome.result["confirmed"].take();
            outcome.result = result;
            Ok(outcome)
        }
        Act::Join(team_ref, into, person_id) => {
            of_owner(state, team_ref)?;
            join_people(state, (team_ref, &maker), (into, person_id), now, entropy)
        }
        Act::Part(team_ref, parted) => {
            of_owner(state, team_ref)?;
            part_people(state, (team_ref, &maker), parted, now, entropy)
        }
    }
}

/// Whoever reads a team's board in a browser.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reader {
    /// The person of the board they are.
    pub person_id: String,
    /// The label they go by now, which is what a change of theirs is signed with: a name they were given is shown, and
    /// written into the person's own file alone.
    pub label: String,
    /// The account they signed in with.
    pub account: String,
    /// The team's name.
    pub team_name: String,
}

/// The person of a browser in a team that is theirs.
///
/// # Errors
/// As [`act`]'s, and `not_owner` for anybody else of the team.
pub(crate) fn owner(
    state: &State,
    browser: Option<&str>,
    team_ref: &str,
    now: Timestamp,
) -> Result<String, Error> {
    let reader = reader(state, browser, team_ref, now)?;
    let maker = Maker::Account(reader.account);
    if state.teams[team_ref].is_owner(&maker) {
        Ok(reader.person_id)
    } else {
        Err(Error::not_owner())
    }
}

/// Who a browser is in a team whose board it asks for.
///
/// # Errors
/// As [`act`]'s: it is not signed in, or not let in to that team.
pub fn reader(state: &State, browser: Option<&str>, team_ref: &str, now: Timestamp) -> Result<Reader, Error> {
    let account = state.browser(browser, now).ok_or_else(not_signed_in)?;
    let of_team = |team: &Team| {
        let person_id = team.person_of_account(account)?;
        Some(Reader {
            person_id: person_id.to_owned(),
            label: team.people.label_of(person_id).to_owned(),
            account: account.to_owned(),
            team_name: team.team_name.clone(),
        })
    };
    let reader = state.teams.get(team_ref).and_then(of_team);
    reader.ok_or_else(Error::not_member)
}

/// Who is in the team: everything the owner has to know, and to anyone else who there is, whom they let in
/// themselves and the invitations they made. A colleague's invitation can have the name of somebody who is not in the
/// team yet.
fn everybody(team: &Team, maker: &Maker, now: Timestamp) -> Value {
    let me = team.person_of_maker(maker).unwrap_or_default();
    let mine = |by: &Value| by["person_id"] == *me;
    let mut listed = Value::Object(people::listing(team, now));
    let all = team.is_owner(maker);
    for person in listed["people"].as_array_mut().into_iter().flatten() {
        if !all {
            let theirs = |account: &&Value| mine(&account["invited_by"]);
            let accounts = person["accounts"].as_array().into_iter().flatten();
            let accounts: Vec<Value> = accounts.filter(theirs).cloned().collect();
            *person = json!({"person_id": person["person_id"], "name": person["name"]});
            if !accounts.is_empty() {
                person["accounts"] = json!(accounts);
            }
        }
        if person["person_id"]
            .as_str()
            .is_some_and(|id| team.is_shown_as_owner(id))
        {
            person["owner"] = json!(true);
        }
    }
    if all {
        return listed;
    }
    let mut shown = json!({"team_ref": listed["team_ref"], "people": listed["people"]});
    let open = listed["invitations"].as_array().into_iter().flatten();
    let open: Vec<&Value> = open.filter(|invitation| mine(&invitation["by"])).collect();
    if !open.is_empty() {
        shown["invitations"] = json!(open);
    }
    shown
}

/// The account, and every other one of whom it is in a team.
fn all_of(state: &State, account: String) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for team in state.teams.values() {
        if let Some(person_id) = team.person_of_account(&account) {
            let accounts = team.access.accounts.iter();
            let theirs = accounts.filter(|(_, other)| team.people.now(&other.person_id) == person_id);
            all.extend(theirs.map(|(account, _)| account.clone()));
        }
    }
    all.insert(account);
    all
}

/// Who an account is, in each team it is let in to, and the teams it is not in any more. A team that has a picture says which, and
/// has the whole of it where the page asked for it. Its `id` is told to its own browser alone.
fn me(state: &State, account: &str, pictures: Option<&Pictures>, now: Timestamp) -> Value {
    let maker = Maker::Account(account.to_owned());
    let mut shown = json!({"id": account});
    let mut teams = Vec::new();
    for team in state.teams.values() {
        let Some(of_team) = team.let_in(account) else {
            continue;
        };
        shown = json!({"id": account, "provider": of_team.provider, "name": of_team.name, "address": of_team.address});
        let mut its = json!({
            "team_ref": team.team_ref,
            "team_name": team.team_name,
            "person_id": team.people.now(&of_team.person_id),
            "name": team.person_name(&of_team.person_id),
            "owner": team.is_owner(&maker),
            "stars": team.stars(&of_team.person_id),
            "put_away": team.put_away(&of_team.person_id),
            "notes_away": team.notes_away(&of_team.person_id),
        });
        let told = team.told_of_owners(&of_team.person_id);
        if !told.is_empty() {
            its["owners_told"] = json!(told);
        }
        let trials = team.on_for(&of_team.person_id);
        if !trials.is_empty() {
            its["trials"] = json!(trials);
        }
        if let Some(picture) = &team.picture {
            its["picture"] = json!({"hash": picture.hash});
            let is_wanted = |asked: &Pictures| {
                asked.of.as_ref().is_none_or(|of| *of == team.team_ref) && !asked.had.contains(&picture.hash)
            };
            if pictures.is_some_and(is_wanted) {
                its["picture"]["url"] = json!(picture.url);
            }
        }
        teams.push(its);
    }
    let mut result = json!({"account": shown, "teams": teams});
    let left = state.left_by(account, now);
    let left: Vec<Value> = left
        .map(|team| json!({"team_ref": team.team_ref, "team_name": team.team_name}))
        .collect();
    if !left.is_empty() {
        result["left"] = json!(left);
    }
    result
}
