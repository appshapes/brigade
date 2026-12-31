//! The gateways' own bookkeeping, in `<data>/gateway/state.json`.
//!
//! A gateway is an ordinary member of a team (the plan's section 4.6), so everything a team knows about it is
//! in the ordered log like any member's. What is kept here is what only the gateway knows: the credential it
//! was given when it joined and the session it registered, the rows that make a person's reply routable (which
//! Brigade message a Slack thread or a mail belongs to), and the ids of the deliveries of a provider that the
//! gateway is done with, so that a delivery made twice is carried once.
//!
//! It is one file, written whole beside its name and moved into place after every change. A team's gateway
//! carries a few messages a minute at most, and the rows are swept after ninety days, so the file stays small.
//! It holds a credential, so it is private to the server's user, like the key beside the log.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use brigade_core::Timestamp;
use brigade_core::people::Carries;
use brigade_gateway::msteams as rules;
use brigade_gateway::providers::msteams::{ChannelKind, Listed};
use serde::{Deserialize, Serialize};

/// The format this build writes and the only one it reads.
const FORMAT: u32 = 1;

/// How long a thread row and a received id are kept: ninety days, as the Edge Functions keep them.
const KEPT_SECONDS: i64 = 90 * 24 * 60 * 60;

/// How long what the Teams gateway keeps of people outlasts the day it was turned off: thirty days (work item 748).
const KEPT_WHILE_OFF_SECONDS: i64 = 30 * 24 * 60 * 60;

/// The Slack and mail gateways' file.
pub const STATE: &str = "state.json";

/// Which gateway a row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The mail gateway.
    Email,
    /// The Slack gateway.
    Slack,
    /// The Microsoft Teams gateway. Its rows are never in `state.json` ([`Store::open_named`]).
    MsTeams,
}

impl From<Kind> for Carries {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Email => Self::Email,
            Kind::Slack => Self::Slack,
            Kind::MsTeams => Self::MsTeams,
        }
    }
}

/// Which way a carried message went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// From a person to a session.
    In,
    /// From a session to a person.
    Out,
}

/// A gateway's membership of one team. It holds the gateway's credential, so what it prints of itself
/// leaves the credential out.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    /// The team.
    pub team_ref: String,
    /// Which gateway.
    pub kind: Kind,
    /// The team's name, as the join answered it.
    pub team_name: String,
    /// The credential the server issued to the gateway when it joined.
    pub credential: String,
    /// The gateway's principal in the team.
    pub principal_ref: String,
    /// The session it registered last; empty until it has registered one.
    pub session_id: String,
}

impl std::fmt::Debug for Membership {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Membership")
            .field("team_ref", &self.team_ref)
            .field("kind", &self.kind)
            .field("team_name", &self.team_name)
            .field("credential", &"[redacted]")
            .field("principal_ref", &self.principal_ref)
            .field("session_id", &self.session_id)
            .finish()
    }
}

/// One carried message: what makes a reply to it routable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    /// The Brigade message the row describes.
    pub brigade_message_id: String,
    /// The team it was carried for.
    pub team_ref: String,
    /// Which gateway carried it.
    pub kind: Kind,
    /// Which way it went.
    pub direction: Direction,
    /// The session: the recipient of a message that came in, the sender of one that went out.
    pub session_id: String,
    /// The person's side: a mail address, or a Slack channel's id.
    pub address: String,
    /// For mail, the person's Message-ID on a mail that came in. For Slack, the thread's root timestamp.
    pub thread_id: Option<String>,
    /// The provider's own id of the carried message: a mail provider's id, a Slack event id or a posted
    /// message's timestamp.
    pub provider_id: Option<String>,
    /// For mail, the subject a reply repeats. For Slack, an excerpt.
    pub subject: Option<String>,
    /// For Slack, the person's user id, which a reply into their thread mentions.
    pub actor: Option<String>,
    /// When the row was written.
    pub created_at: Timestamp,
}

/// Where a person is reached on Microsoft Teams: what Microsoft said once, when they added the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The person's id in the directory, in lower case.
    pub person: String,
    /// The id Teams gives the person for the bot.
    pub user: String,
    /// The name beside them.
    pub name: String,
    /// Their chat with the bot.
    pub conversation: String,
    /// The address of Microsoft's service for that chat.
    pub service_url: String,
    /// Their email address and the name they sign in with, in lower case.
    pub addresses: Vec<String>,
    /// When Microsoft last said that they are in this chat, and who they are; none until it has. Until then nothing of
    /// a session's is posted there: whoever added the app for somebody else is named beside that person's chat.
    pub looked_up_at: Option<Timestamp>,
    /// The chat's other id, which a post into one of its threads takes; none until a request has named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<String>,
    /// What the person has still to be told of Brigade itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub greeting: Option<Greeting>,
}

/// A Teams team that added the app, and what the gateway knows of its channels. Who is in it is not kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    /// Its id, which is its first channel's as well.
    pub id: String,
    /// Its id in the directory; none until Microsoft has said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Its name; empty until Microsoft has said it.
    pub name: String,
    /// The address of Microsoft's service for it.
    pub service_url: String,
    /// Its channels, as far as Microsoft has said them.
    pub channels: Vec<Channel>,
    /// When its channels were last read; none when they are to be read again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed_at: Option<Timestamp>,
    /// What the team has still to be told of Brigade itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub greeting: Option<Greeting>,
    /// The id Teams gives whoever added the app, for the bot; kept until the team was greeted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
}

/// A channel of a Teams team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    /// Its id.
    pub id: String,
    /// Its name; empty until Microsoft has said it.
    pub name: String,
    /// What kind it is; none until Microsoft has said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ChannelKind>,
}

impl Channel {
    /// Whether the gateway carries messages there: people of another organization can be in a shared channel, and one of
    /// a kind that is not known may be one.
    #[must_use]
    pub fn is_served(&self) -> bool {
        matches!(self.kind, Some(ChannelKind::Standard | ChannelKind::Private))
    }
}

/// What Teams calls a team's first channel in English unless whoever made the team chose another name. The list of a team's
/// channels has no name for it.
pub const FIRST_CHANNEL: &str = "General";

impl Team {
    /// A channel's name with the team's before it, as a line `to:` takes it.
    #[must_use]
    pub fn name_of(&self, channel: &Channel) -> String {
        if self.name.is_empty() {
            return format!("#{}", self.called(channel));
        }
        format!("#{}/{}", self.name, self.called(channel))
    }

    /// A channel's name alone. The first one goes by the name it most often has until Microsoft has said its own.
    #[must_use]
    pub fn called<'a>(&self, channel: &'a Channel) -> &'a str {
        if channel.name.is_empty() && channel.id == self.id {
            FIRST_CHANNEL
        } else {
            &channel.name
        }
    }

    fn learn(&mut self, channel: Channel) {
        match self.channels.iter_mut().find(|known| known.id == channel.id) {
            Some(known) => {
                if !channel.name.is_empty() {
                    known.name = channel.name;
                }
                known.kind = channel.kind.or(known.kind);
            }
            None => self.channels.push(channel),
        }
    }
}

/// What a person who has the app has still to be told of Brigade itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Greeting {
    /// They added the app: a greeting of its own.
    Due,
    /// Somebody added it for them: a line on the first message a session writes to them, and nothing before it.
    First,
}

impl Place {
    /// A place as a request of Microsoft's says it, of whom nothing else is known yet.
    #[must_use]
    pub fn new(said: rules::Place, greeting: Option<Greeting>) -> Self {
        Self {
            person: said.person,
            user: said.user,
            name: said.name,
            conversation: said.conversation,
            service_url: said.service_url,
            addresses: Vec::new(),
            looked_up_at: None,
            threads: said.threads,
            greeting,
        }
    }

    /// The place as the rules read it.
    #[must_use]
    pub fn said(&self) -> rules::Place {
        rules::Place {
            person: self.person.clone(),
            user: self.user.clone(),
            name: self.name.clone(),
            conversation: self.conversation.clone(),
            service_url: self.service_url.clone(),
            threads: self.threads.clone(),
        }
    }

    /// Whether it is the same person in the same chat.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        (&self.person, &self.user, &self.conversation) == (&other.person, &other.user, &other.conversation)
    }
}

/// What a provider delivered already.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Received {
    id: String,
    at: Timestamp,
}

/// The file's content.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Content {
    format: u32,
    memberships: Vec<Membership>,
    threads: Vec<Thread>,
    received: Vec<Received>,
    /// Microsoft Teams' alone, so `state.json` never has the member and an earlier server reads that file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    places: Vec<Place>,
    /// The Teams teams that added the app, in the same file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    teams: Vec<Team>,
    /// Since when the gateway is turned off, as far as this server has seen it; none while it is on, and none when
    /// nothing of people is left here. It is Microsoft Teams' alone, and a server that does not know it reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    off_since: Option<Timestamp>,
}

/// What a look at the file of a gateway that is turned off came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffSince {
    /// It holds nothing of people.
    NothingKept,
    /// It is seen to be off for the first time; what it keeps goes at `until`.
    Begins {
        /// When that is.
        until: Timestamp,
    },
    /// It is off, and its thirty days are not over.
    Runs,
    /// They are over, and what it kept is gone.
    Over {
        /// How many people it knew.
        people: usize,
        /// How many Teams teams it knew.
        teams: usize,
    },
}

/// The gateways' bookkeeping, held in memory and written through on every change.
pub struct Store {
    path: PathBuf,
    content: Content,
}

impl Store {
    /// Opens the Slack and mail gateways' store under `data`, empty when there is none yet.
    ///
    /// # Errors
    /// [`Store::open_named`]'s.
    pub fn open(data: &Path) -> Result<Self, String> {
        Self::open_named(data, STATE)
    }

    /// Opens a store of that name under `data` when it is there, and makes nothing when it is not.
    ///
    /// # Errors
    /// [`Store::open_named`]'s.
    pub fn open_existing(data: &Path, name: &str) -> Result<Option<Self>, String> {
        if !data.join("gateway").join(name).exists() {
            return Ok(None);
        }
        Self::open_named(data, name).map(Some)
    }

    /// Opens a store of that name under `data`, empty when there is none yet. The Teams gateway has one of its own: a
    /// server from before it refuses a file with a kind it does not know, and would not start on `state.json`.
    ///
    /// # Errors
    /// A sentence for the operator. A file that does not read, or that another format wrote, is refused and
    /// never replaced: it holds the credential a gateway is a member by.
    pub fn open_named(data: &Path, name: &str) -> Result<Self, String> {
        let dir = data.join("gateway");
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|error| format!("{} could not be created: {error}", dir.display()))?;
        let path = dir.join(name);
        let content = match fs::read(&path) {
            Ok(bytes) => {
                let content: Content = serde_json::from_slice(&bytes).map_err(|error| {
                    format!("{} does not read as the gateways' state: {error}", path.display())
                })?;
                if content.format != FORMAT {
                    return Err(format!(
                        "{} was written in a format this server does not read",
                        path.display()
                    ));
                }
                content
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Content {
                format: FORMAT,
                ..Content::default()
            },
            Err(error) => return Err(format!("{} could not be read: {error}", path.display())),
        };
        Ok(Self { path, content })
    }

    /// Writes the content beside its name and moves it into place. The directory is synced after the
    /// move, as the file was before it: a power cut then leaves the new content or the old, and never a
    /// name that points at neither.
    fn save(&self) -> Result<(), String> {
        let refused =
            |error: std::io::Error| format!("{} could not be written: {error}", self.path.display());
        let text = serde_json::to_vec(&self.content).map_err(|error| refused(error.into()))?;
        let beside = self.path.with_extension("json.new");
        let _ = fs::remove_file(&beside);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&beside)
            .and_then(|mut file| {
                file.write_all(&text)?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&beside, &self.path))
            .and_then(|()| match self.path.parent() {
                Some(directory) => File::open(directory).and_then(|directory| directory.sync_all()),
                None => Ok(()),
            })
            .map_err(refused)
    }

    /// The gateway's membership of a team, when it has joined.
    #[must_use]
    pub fn membership(&self, team_ref: &str, kind: Kind) -> Option<&Membership> {
        self.content
            .memberships
            .iter()
            .find(|member| member.team_ref == team_ref && member.kind == kind)
    }

    /// Every team a gateway of this kind is a member of, in the order it joined them.
    pub fn memberships(&self, kind: Kind) -> impl Iterator<Item = &Membership> {
        self.content
            .memberships
            .iter()
            .filter(move |member| member.kind == kind)
    }

    /// Records a membership, in place of an earlier one of the same team and kind.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn set_membership(&mut self, membership: Membership) -> Result<(), String> {
        self.content
            .memberships
            .retain(|member| !(member.team_ref == membership.team_ref && member.kind == membership.kind));
        self.content.memberships.push(membership);
        self.save()
    }

    /// Records the session a gateway registered.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn set_session(&mut self, team_ref: &str, kind: Kind, session_id: &str) -> Result<(), String> {
        let Some(member) = self
            .content
            .memberships
            .iter_mut()
            .find(|member| member.team_ref == team_ref && member.kind == kind)
        else {
            return Ok(());
        };
        if member.session_id == session_id {
            return Ok(());
        }
        session_id.clone_into(&mut member.session_id);
        self.save()
    }

    /// Whether a provider's delivery `id` is one the gateway is done with: it was carried, or the person
    /// was given their answer. A delivery of it that comes again is a duplicate.
    #[must_use]
    pub fn delivered(&self, id: &str) -> bool {
        self.content.received.iter().any(|received| received.id == id)
    }

    /// Writes down that the gateway is done with a provider's delivery `id`. A delivery that was dropped
    /// or ignored is never written down: anyone can cause one, and the file would grow with them.
    ///
    /// # Errors
    /// The file could not be written. The delivery is then not remembered as done: the provider is
    /// answered a failure, and the delivery it makes again is gone through in full, which the engine's
    /// idempotency key for it makes safe.
    pub fn record_delivery(&mut self, id: &str, now: Timestamp) -> Result<(), String> {
        if self.delivered(id) {
            return Ok(());
        }
        self.content.received.push(Received {
            id: id.to_owned(),
            at: now,
        });
        self.save().inspect_err(|_| {
            self.content.received.pop();
        })
    }

    /// The Brigade message a provider's delivery became, when a gateway of `kind` carried it in: the row
    /// whose provider id is the delivery's. It is how a delivery that comes again finds the message the
    /// engine already holds for it, when the engine will not say which it is.
    #[must_use]
    pub fn carried_in(&self, kind: Kind, provider_id: &str) -> Option<&Thread> {
        self.newest(|thread| {
            thread.kind == kind
                && thread.direction == Direction::In
                && thread.provider_id.as_deref() == Some(provider_id)
        })
    }

    /// Records a carried message. A row for the same Brigade message is kept as it is.
    ///
    /// # Errors
    /// The file could not be written. The row is still held, and is written with the next change that is:
    /// the message was carried, and a turn that forgot it would carry it again two seconds later.
    pub fn record(&mut self, thread: Thread) -> Result<(), String> {
        if self.thread(&thread.brigade_message_id).is_some() {
            return Ok(());
        }
        self.content.threads.push(thread);
        self.save()
    }

    /// The row of a Brigade message.
    #[must_use]
    pub fn thread(&self, brigade_message_id: &str) -> Option<&Thread> {
        self.content
            .threads
            .iter()
            .find(|thread| thread.brigade_message_id == brigade_message_id)
    }

    /// The newest mail row whose Message-ID is one of `ids`.
    #[must_use]
    pub fn mail_thread(&self, ids: &[String]) -> Option<&Thread> {
        self.newest(|thread| {
            thread.kind == Kind::Email && thread.thread_id.as_ref().is_some_and(|id| ids.contains(id))
        })
    }

    /// The newest Slack row of a thread in a channel.
    #[must_use]
    pub fn slack_thread(&self, channel: &str, root: &str) -> Option<&Thread> {
        self.newest(|thread| {
            thread.kind == Kind::Slack
                && thread.address == channel
                && thread.thread_id.as_deref() == Some(root)
        })
    }

    /// The Teams row of one message in a chat, by the id Teams gave it.
    #[must_use]
    pub fn msteams_message(&self, conversation: &str, message: &str) -> Option<&Thread> {
        self.newest(|thread| {
            thread.kind == Kind::MsTeams
                && thread.address == conversation
                && thread.provider_id.as_deref() == Some(message)
        })
    }

    /// How many sessions have a part in a Teams thread.
    #[must_use]
    pub fn sessions_in_thread(&self, conversation: &str, root: &str) -> usize {
        let of_the_thread = |thread: &&Thread| {
            thread.kind == Kind::MsTeams
                && thread.address == conversation
                && thread.thread_id.as_deref() == Some(root)
        };
        let threads = self.content.threads.iter().filter(of_the_thread);
        let sessions: std::collections::HashSet<&str> =
            threads.map(|thread| thread.session_id.as_str()).collect();
        sessions.len()
    }

    /// The newest Teams row of a thread in a chat.
    #[must_use]
    pub fn msteams_thread(&self, conversation: &str, root: &str) -> Option<&Thread> {
        self.newest(|thread| {
            thread.kind == Kind::MsTeams
                && thread.address == conversation
                && thread.thread_id.as_deref() == Some(root)
        })
    }

    /// Whether a Teams thread is a session's: one wrote in it, or its first message was sent on to one.
    #[must_use]
    pub fn is_a_sessions_thread(&self, conversation: &str, root: &str) -> bool {
        self.content.threads.iter().any(|thread| {
            thread.kind == Kind::MsTeams
                && thread.address == conversation
                && thread.thread_id.as_deref() == Some(root)
                && (thread.direction == Direction::Out || thread.provider_id.as_deref() == Some(root))
        })
    }

    /// The newest message a session wrote in a chat on Teams.
    #[must_use]
    pub fn last_of_a_session(&self, conversation: &str) -> Option<&Thread> {
        self.newest(|thread| {
            thread.kind == Kind::MsTeams
                && thread.direction == Direction::Out
                && thread.address == conversation
        })
    }

    /// Every person's place.
    #[must_use]
    pub fn places(&self) -> &[Place] {
        &self.content.places
    }

    /// Writes down a chat as one where a person is reached. Another chat of theirs stays beside it until Microsoft has
    /// said which is theirs, and nothing is posted in one before that. A person who writes again in the same chat is the
    /// same one, and keeps what Microsoft said of them. Who is new is greeted as `place` says. Microsoft tells twice that
    /// the app was added, and where one of the two says that somebody else did it, that one is believed. The file is
    /// written only when something changed.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn learn(&mut self, place: Place) -> Result<(), String> {
        let places = &mut self.content.places;
        let Some(known) = places.iter_mut().find(|known| known.is_same(&place)) else {
            places
                .retain(|known| (&known.person, &known.conversation) != (&place.person, &place.conversation));
            places.push(place);
            return self.save();
        };
        let learned = Place {
            name: if place.name.is_empty() {
                known.name.clone()
            } else {
                place.name.clone()
            },
            addresses: known.addresses.clone(),
            looked_up_at: known.looked_up_at,
            threads: place.threads.clone().or_else(|| known.threads.clone()),
            greeting: match (known.greeting, place.greeting) {
                (Some(Greeting::Due), Some(Greeting::First)) => Some(Greeting::First),
                (still, _) => still,
            },
            ..place
        };
        if *known == learned {
            return Ok(());
        }
        *known = learned;
        self.save()
    }

    /// Writes down that Microsoft says that a place is its person's, what they are called and by which addresses they are
    /// known. No other chat is theirs then.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn identify(
        &mut self,
        place: &Place,
        name: &str,
        addresses: Vec<String>,
        now: Timestamp,
    ) -> Result<(), String> {
        let places = &mut self.content.places;
        let Some(known) = places.iter_mut().find(|known| known.is_same(place)) else {
            return Ok(());
        };
        // Who adds the app is told of without a name; who writes to it, with one.
        if !name.is_empty() {
            name.clone_into(&mut known.name);
        }
        known.addresses = addresses;
        known.looked_up_at = Some(now);
        places.retain(|known| known.person != place.person || known.is_same(place));
        self.save()
    }

    /// Writes down that a person was told what Brigade is.
    ///
    /// # Errors
    /// The file could not be written. The person is held as greeted all the same.
    pub fn greeted(&mut self, place: &Place) -> Result<(), String> {
        let places = &mut self.content.places;
        let known = places.iter_mut().find(|known| known.is_same(place));
        match known.and_then(|known| known.greeting.take()) {
            Some(_) => self.save(),
            None => Ok(()),
        }
    }

    /// Lets go of a place that is not its person's. Whoever else is reached in that chat keeps theirs.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn disown(&mut self, place: &Place) -> Result<(), String> {
        self.content.places.retain(|known| !known.is_same(place));
        self.save()
    }

    /// Lets go of every place in a chat that the app is gone from, with all that was kept there.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn forget(&mut self, conversation: &str) -> Result<(), String> {
        let before = self.content.places.len();
        self.content
            .places
            .retain(|place| place.conversation != conversation);
        if before == self.content.places.len() {
            return Ok(());
        }
        self.save()
    }

    /// Every Teams team that added the app.
    #[must_use]
    pub fn teams(&self) -> &[Team] {
        &self.content.teams
    }

    /// Writes down a Teams team as one that has the app, with what a request said of it. Who is new is greeted as `greeting`
    /// says, and where the request does not say that the app was added, a session's first message tells the team what the bot is. Of two requests that say it was added, one that says that an administrator did it is believed.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn learn_team(
        &mut self,
        said: rules::TeamsTeam,
        greeting: Option<Greeting>,
        by: Option<String>,
    ) -> Result<(), String> {
        let teams = &mut self.content.teams;
        let Some(known) = teams.iter_mut().find(|team| team.id == said.id) else {
            teams.push(Team {
                id: said.id,
                group: said.group,
                name: said.name,
                service_url: said.service_url,
                channels: Vec::new(),
                listed_at: None,
                added_by: by.filter(|_| greeting == Some(Greeting::Due)),
                greeting: greeting.or(Some(Greeting::First)),
            });
            return self.save();
        };
        let before = known.clone();
        known.service_url = said.service_url;
        known.group = said.group.or(known.group.take());
        if !said.name.is_empty() {
            known.name = said.name;
        }
        if (known.greeting, greeting) == (Some(Greeting::Due), Some(Greeting::First)) {
            known.greeting = greeting;
            known.added_by = None;
        }
        if *known == before {
            return Ok(());
        }
        self.save()
    }

    /// Writes down that a Teams team's channels are to be read again.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn team_changed(&mut self, id: &str) -> Result<(), String> {
        let team = self.content.teams.iter_mut().find(|team| team.id == id);
        match team.and_then(|team| team.listed_at.take()) {
            Some(_) => self.save(),
            None => Ok(()),
        }
    }

    /// Writes down what Microsoft says a Teams team is called. An empty name leaves the one that is known.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn name_team(&mut self, id: &str, name: &str, group: Option<String>) -> Result<(), String> {
        let Some(team) = self.content.teams.iter_mut().find(|team| team.id == id) else {
            return Ok(());
        };
        let before = team.clone();
        if !name.is_empty() {
            name.clone_into(&mut team.name);
        }
        team.group = group.or(team.group.take());
        if *team == before {
            return Ok(());
        }
        self.save()
    }

    /// Writes down the channels of a Teams team, as Microsoft lists them now: each one's id and name. One that is no more
    /// goes, if it was a standard one: the list may not have the others.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn list_channels(&mut self, id: &str, listed: Vec<Listed>, now: Timestamp) -> Result<(), String> {
        let Some(team) = self.content.teams.iter_mut().find(|team| team.id == id) else {
            return Ok(());
        };
        team.channels.retain(|known| {
            known.kind != Some(ChannelKind::Standard) || listed.iter().any(|channel| channel.id == known.id)
        });
        for channel in listed {
            // The list has the word for the first channel, whose id is the team's. What Microsoft Graph said of its kind stays.
            let has_a_kind = |known: &Channel| known.id == channel.id && known.kind.is_some();
            let is_first = channel.is_standard && channel.id == team.id;
            let is_said = is_first && !team.channels.iter().any(has_a_kind);
            team.learn(Channel {
                name: channel.name,
                kind: is_said.then_some(ChannelKind::Standard),
                id: channel.id,
            });
        }
        team.listed_at = Some(now);
        self.save()
    }

    /// Writes down one channel of a Teams team, with its kind.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn learn_channel(&mut self, id: &str, channel: Channel) -> Result<(), String> {
        let Some(team) = self.content.teams.iter_mut().find(|team| team.id == id) else {
            return Ok(());
        };
        let before = team.clone();
        team.learn(channel);
        if *team == before {
            return Ok(());
        }
        self.save()
    }

    /// Lets go of one channel, which the bot cannot write in any more, and has the others of its team read again.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn forget_channel(&mut self, id: &str) -> Result<(), String> {
        for team in &mut self.content.teams {
            if team.channels.iter().any(|channel| channel.id == id) {
                team.channels.retain(|channel| channel.id != id);
                team.listed_at = None;
            }
        }
        self.save()
    }

    /// Writes down that a Teams team was told what Brigade is.
    ///
    /// # Errors
    /// The file could not be written. The team is held as greeted all the same.
    pub fn team_greeted(&mut self, id: &str) -> Result<(), String> {
        let Some(team) = self.content.teams.iter_mut().find(|team| team.id == id) else {
            return Ok(());
        };
        team.added_by = None;
        match team.greeting.take() {
            Some(_) => self.save(),
            None => Ok(()),
        }
    }

    /// Lets go of a Teams team that the app is gone from, with all that was kept of it.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn forget_team(&mut self, id: &str) -> Result<(), String> {
        let before = self.content.teams.len();
        self.content.teams.retain(|team| team.id != id);
        if before == self.content.teams.len() {
            return Ok(());
        }
        self.save()
    }

    /// The newest row that `wanted` accepts: the last one written among those with the latest time.
    fn newest(&self, wanted: impl Fn(&Thread) -> bool) -> Option<&Thread> {
        self.content
            .threads
            .iter()
            .filter(|thread| wanted(thread))
            .max_by_key(|thread| thread.created_at)
    }

    /// Lets go of the rows and the received ids that are older than ninety days.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn sweep(&mut self, now: Timestamp) -> Result<(), String> {
        let oldest = now.minus_seconds(KEPT_SECONDS);
        let before = (self.content.threads.len(), self.content.received.len());
        self.content.threads.retain(|thread| thread.created_at >= oldest);
        self.content.received.retain(|received| received.at >= oldest);
        if before == (self.content.threads.len(), self.content.received.len()) {
            return Ok(());
        }
        self.save()
    }

    /// Writes down that the gateway is on: the thirty days of a later turning off are counted from there.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn on(&mut self) -> Result<(), String> {
        if self.content.off_since.take().is_none() {
            return Ok(());
        }
        self.save()
    }

    /// The newest time in the store that is not still to come.
    fn newest_before(&self, now: Timestamp) -> Option<Timestamp> {
        let kept = &self.content;
        let carried = kept.threads.iter().map(|thread| thread.created_at);
        let received = kept.received.iter().map(|received| received.at);
        let people = kept.places.iter().filter_map(|place| place.looked_up_at);
        let teams = kept.teams.iter().filter_map(|team| team.listed_at);
        let all = carried.chain(received).chain(people).chain(teams);
        all.filter(|at| *at <= now).max()
    }

    /// Looks at the store of a gateway that is turned off: from the first look on it has thirty days, and then
    /// everything in it that is about people and Teams teams goes. The memberships stay, which name no person.
    ///
    /// # Errors
    /// The file could not be written; the next look does it again.
    pub fn off(&mut self, now: Timestamp) -> Result<OffSince, String> {
        let kept = &self.content;
        let (people, teams) = (kept.places.len(), kept.teams.len());
        if people + teams + kept.threads.len() + kept.received.len() == 0 {
            return Ok(OffSince::NothingKept);
        }
        // A day that is still to come was written by a clock that was wrong: it would keep the rows for longer. So was one
        // from before the newest thing in the file, which the gateway wrote while it was on: a machine that starts before
        // it knows the time writes such a day, and the thirty days would be over as soon as it does.
        let newest = self.newest_before(now);
        let Some(since) = kept
            .off_since
            .filter(|since| newest <= Some(*since) && *since <= now)
        else {
            self.content.off_since = Some(now);
            self.save()?;
            return Ok(OffSince::Begins {
                until: now.plus_seconds(KEPT_WHILE_OFF_SECONDS),
            });
        };
        if now < since.plus_seconds(KEPT_WHILE_OFF_SECONDS) {
            return Ok(OffSince::Runs);
        }
        self.content = Content {
            format: FORMAT,
            memberships: std::mem::take(&mut self.content.memberships),
            ..Content::default()
        };
        self.save()?;
        Ok(OffSince::Over { people, teams })
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("brigade-gateway-state-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(seconds: i64) -> Timestamp {
        Timestamp(seconds * 1_000_000_000)
    }

    fn thread(
        message: &str,
        kind: Kind,
        direction: Direction,
        address: &str,
        root: Option<&str>,
        when: i64,
    ) -> Thread {
        Thread {
            brigade_message_id: message.to_owned(),
            team_ref: "team".to_owned(),
            kind,
            direction,
            session_id: "session".to_owned(),
            address: address.to_owned(),
            thread_id: root.map(str::to_owned),
            provider_id: None,
            subject: None,
            actor: None,
            created_at: at(when),
        }
    }

    #[test]
    fn a_persons_chat_is_the_one_microsoft_said_is_theirs() {
        let mut store = Store::open(&scratch("places")).unwrap();
        let place = |person: &str, conversation: &str| Place {
            person: person.to_owned(),
            user: format!("29:{person}"),
            name: String::new(),
            conversation: conversation.to_owned(),
            service_url: String::new(),
            addresses: Vec::new(),
            looked_up_at: None,
            threads: None,
            greeting: None,
        };
        let are = |store: &Store| -> Vec<(String, String, bool)> {
            let one = |p: &Place| (p.person.clone(), p.conversation.clone(), p.looked_up_at.is_some());
            store.places().iter().map(one).collect()
        };
        let is = |person: &str, chat: &str, known: bool| (person.to_owned(), chat.to_owned(), known);
        for (person, chat) in [("dana", "a:dana"), ("pat", "a:pat")] {
            store.learn(place(person, chat)).unwrap();
            store
                .identify(&place(person, chat), "", Vec::new(), at(1))
                .unwrap();
        }
        // An administrator, Pat, adds the app for Dana, and is named beside Dana's chat. Neither loses their own.
        store.learn(place("pat", "a:dana")).unwrap();
        let both = [is("dana", "a:dana", true), is("pat", "a:pat", true)];
        assert_eq!(
            are(&store),
            [both.as_slice(), &[is("pat", "a:dana", false)]].concat()
        );
        store.disown(&place("pat", "a:dana")).unwrap();
        assert_eq!(are(&store), both);
        // Pat adds it again and has a new chat: the old one is let go of once Microsoft has said that it is theirs.
        store.learn(place("pat", "a:new")).unwrap();
        assert_eq!(are(&store).len(), 3);
        store
            .identify(&place("pat", "a:new"), "", Vec::new(), at(2))
            .unwrap();
        assert_eq!(
            are(&store),
            [is("dana", "a:dana", true), is("pat", "a:new", true)]
        );
        // A name that Microsoft gave stays when it gives none the next time.
        for name in ["Pat", ""] {
            store
                .identify(&place("pat", "a:new"), name, Vec::new(), at(3))
                .unwrap();
        }
        assert_eq!(store.places()[1].name, "Pat");
        // A chat that the app is gone from is nobody's.
        store.forget("a:dana").unwrap();
        assert_eq!(are(&store), [is("pat", "a:new", true)]);
    }

    #[test]
    fn what_is_recorded_is_there_after_a_restart_and_private() {
        let data = scratch("restart");
        let mut store = Store::open(&data).unwrap();
        store
            .set_membership(Membership {
                team_ref: "team".to_owned(),
                kind: Kind::Slack,
                team_name: "ops".to_owned(),
                credential: "c".repeat(32),
                principal_ref: "p".to_owned(),
                session_id: String::new(),
            })
            .unwrap();
        store.set_session("team", Kind::Slack, "s1").unwrap();
        store
            .record(thread("m1", Kind::Slack, Direction::Out, "C1", Some("10.1"), 100))
            .unwrap();
        store.record_delivery("slack:E1", at(100)).unwrap();

        let again = Store::open(&data).unwrap();
        assert_eq!(again.membership("team", Kind::Slack).unwrap().session_id, "s1");
        assert!(again.membership("team", Kind::Email).is_none());
        assert_eq!(again.memberships(Kind::Slack).count(), 1);
        assert_eq!(again.thread("m1").unwrap().address, "C1");
        assert!(again.delivered("slack:E1"));
        assert!(!again.delivered("slack:E2"));
        // What a membership prints of itself is everything but the credential.
        let printed = format!("{:?}", again.membership("team", Kind::Slack).unwrap());
        assert!(
            printed.contains("ops") && printed.contains("[redacted]"),
            "{printed}"
        );
        assert!(!printed.contains(&"c".repeat(32)), "{printed}");

        let file = data.join("gateway").join("state.json");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(data.join("gateway")).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn the_newest_row_of_a_thread_is_the_one_found() {
        let data = scratch("newest");
        let mut store = Store::open(&data).unwrap();
        store
            .record(thread(
                "out",
                Kind::Slack,
                Direction::Out,
                "C1",
                Some("10.1"),
                100,
            ))
            .unwrap();
        store
            .record(thread("in", Kind::Slack, Direction::In, "C1", Some("10.1"), 200))
            .unwrap();
        store
            .record(thread(
                "other",
                Kind::Slack,
                Direction::Out,
                "C2",
                Some("10.1"),
                300,
            ))
            .unwrap();
        store
            .record(thread(
                "mail",
                Kind::Email,
                Direction::In,
                "a@example.com",
                Some("<1@example.com>"),
                400,
            ))
            .unwrap();
        assert_eq!(store.slack_thread("C1", "10.1").unwrap().brigade_message_id, "in");
        assert!(store.slack_thread("C1", "10.2").is_none());
        // A Slack row is never the answer to a mail's Message-ID, and the other way round.
        assert_eq!(
            store
                .mail_thread(&["<1@example.com>".to_owned()])
                .unwrap()
                .brigade_message_id,
            "mail"
        );
        assert!(store.mail_thread(&["10.1".to_owned()]).is_none());
        // A second row for one Brigade message changes nothing.
        store
            .record(thread(
                "out",
                Kind::Slack,
                Direction::Out,
                "C9",
                Some("99.9"),
                500,
            ))
            .unwrap();
        assert_eq!(store.thread("out").unwrap().address, "C1");
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn rows_older_than_ninety_days_are_let_go_of() {
        let data = scratch("sweep");
        let mut store = Store::open(&data).unwrap();
        store
            .record(thread(
                "old",
                Kind::Email,
                Direction::Out,
                "a@example.com",
                None,
                0,
            ))
            .unwrap();
        store
            .record(thread(
                "new",
                Kind::Email,
                Direction::Out,
                "a@example.com",
                None,
                KEPT_SECONDS,
            ))
            .unwrap();
        store.record_delivery("old", at(0)).unwrap();
        store.record_delivery("new", at(KEPT_SECONDS)).unwrap();
        store.sweep(at(KEPT_SECONDS + 1)).unwrap();
        assert!(store.thread("old").is_none());
        assert!(store.thread("new").is_some());
        assert!(!store.delivered("old"));
        assert!(store.delivered("new"));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_delivery_that_could_not_be_written_down_is_not_done_with_and_a_carried_message_stays_carried() {
        let data = scratch("unwritten");
        let mut store = Store::open(&data).unwrap();
        // Something that is not a file stands where the store writes beside its name, whoever runs the test.
        let beside = data.join("gateway").join("state.json.new");
        fs::create_dir_all(beside.join("in-the-way")).unwrap();
        assert!(
            store
                .record_delivery("slack:E1", at(100))
                .unwrap_err()
                .contains("could not be written")
        );
        assert!(!store.delivered("slack:E1"));
        let posted = thread("m1", Kind::Slack, Direction::Out, "C1", Some("10.1"), 100);
        assert!(store.record(posted).is_err());
        // What was posted is known to be posted, though the file does not say so yet.
        assert!(store.thread("m1").is_some());
        assert!(Store::open(&data).unwrap().thread("m1").is_none());

        fs::remove_dir_all(&beside).unwrap();
        // The provider delivers again, the delivery is done with this time, and the row is written with it.
        store.record_delivery("slack:E1", at(101)).unwrap();
        // Writing down what is written down already is nothing.
        store.record_delivery("slack:E1", at(102)).unwrap();
        let reopened = Store::open(&data).unwrap();
        assert!(reopened.delivered("slack:E1") && reopened.thread("m1").is_some());
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn what_a_delivery_became_is_found_by_the_providers_id_for_it() {
        let data = scratch("became");
        let mut store = Store::open(&data).unwrap();
        // The row a gateway of that kind wrote for a message that came in, and no other.
        let mut carried = thread("m1", Kind::Slack, Direction::In, "D1", Some("10.1"), 100);
        carried.provider_id = Some("E1".to_owned());
        let mut posted = thread("m2", Kind::Slack, Direction::Out, "D1", Some("10.1"), 200);
        posted.provider_id = Some("E1".to_owned());
        store.record(carried).unwrap();
        store.record(posted).unwrap();
        assert_eq!(
            store.carried_in(Kind::Slack, "E1").unwrap().brigade_message_id,
            "m1"
        );
        assert!(store.carried_in(Kind::Email, "E1").is_none());
        assert!(store.carried_in(Kind::Slack, "E2").is_none());
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_file_that_does_not_read_is_refused_and_kept() {
        let data = scratch("refused");
        fs::create_dir_all(data.join("gateway")).unwrap();
        let file = data.join("gateway").join("state.json");
        fs::write(&file, b"not json").unwrap();
        assert!(Store::open(&data).err().unwrap().contains("does not read"));
        fs::write(
            &file,
            br#"{"format":2,"memberships":[],"threads":[],"received":[]}"#,
        )
        .unwrap();
        assert!(Store::open(&data).err().unwrap().contains("format"));
        assert!(fs::read(&file).unwrap().starts_with(b"{\"format\":2"));
        let _ = fs::remove_dir_all(&data);
    }
}
