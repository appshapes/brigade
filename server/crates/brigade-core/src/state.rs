//! The state of a server: what its records add up to.
//!
//! The state is held in memory and written in a snapshot, whole but for the one member that is read off the
//! rest whenever a state is read ([`Principal::retry_key_in`]). [`State::apply`] is the only thing that
//! changes it. It cannot fail, reads no clock and draws nothing, so a restart and a standby that apply the
//! same records in the same order hold the same state.
//!
//! Retention (BAP/1 4.5.9) and the send budgets (4.5.12) are functions of record times, so the sweep is
//! part of applying a record and needs no record of its own.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::access::{Access, Browser, Maker};
use crate::board::{Mark, Pieces};
use crate::connections::{Connection, Told, Wrote};
use crate::error::PROTOCOL_VERSION;
use crate::limits;
use crate::owners::{Owners, Whom};
use crate::people::People;
use crate::picture::Picture;
use crate::record::{
    AcceptedMessage, Entry, Event, KeptTicket, Record, SessionChanges, SessionFacts, Switch,
};
use crate::time::Timestamp;
use crate::trials::For;

/// How often applying records sweeps what retention has let go, in seconds of record time.
const SWEEP_INTERVAL_SECONDS: i64 = 60;

/// The longest window a send budget counts over, in seconds.
const LONGEST_RATE_WINDOW_SECONDS: i64 = 3600;

/// The version of the join secret a team is created or taken in with. A rotation counts on from it.
pub const FIRST_SECRET_VERSION: u32 = 1;

/// What a snapshot written before teams counted their secrets reads as: every team had its first secret
/// then, and every member had joined with it.
fn first_secret_version() -> u32 {
    FIRST_SECRET_VERSION
}

/// Everything a server knows.
///
/// A state is read through `Written`, member for member, and what is derived from what was written is
/// derived there: whatever reads a state, a snapshot or a test, reads a whole one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct State {
    /// Every principal the server has created, by its reference.
    pub principals: BTreeMap<String, Principal>,
    /// The principal each known credential names, by the credential's SHA-256.
    pub credentials: BTreeMap<String, String>,
    /// Every team, by its reference.
    pub teams: BTreeMap<String, Team>,
    /// The team each session is in, by the session's id.
    pub session_teams: BTreeMap<String, String>,
    /// Every browser that is signed in to the board's app, by the SHA-256 of its cookie. There is none without an
    /// account that a team with a board let in.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub browsers: BTreeMap<String, Browser>,
    /// The record time of the last sweep.
    pub swept_at: Timestamp,
    /// The latest time any record carried. The next record is never stamped earlier, whatever the machine's
    /// clock did while the server was down.
    pub latest_at: Timestamp,
    /// The number of the last entry of the log that was applied. Entries are numbered from one with no gap,
    /// so a log that skipped or repeated one is refused instead of believed.
    pub entries: u64,
    /// The change of a board whose pieces are being applied. It is in no snapshot: a snapshot is never taken
    /// between the entries of one request, and what a server that ended there left becomes no change.
    #[serde(skip_serializing)]
    pub pieces: Pieces,
}

/// A state as it was written: the members of [`State`], as a snapshot holds them.
#[derive(Deserialize)]
struct Written {
    principals: BTreeMap<String, Principal>,
    credentials: BTreeMap<String, String>,
    teams: BTreeMap<String, Team>,
    session_teams: BTreeMap<String, String>,
    #[serde(default)]
    browsers: BTreeMap<String, Browser>,
    swept_at: Timestamp,
    latest_at: Timestamp,
    entries: u64,
}

impl From<Written> for State {
    fn from(written: Written) -> Self {
        let Written {
            principals,
            credentials,
            teams,
            session_teams,
            browsers,
            swept_at,
            latest_at,
            entries,
        } = written;
        let mut state = Self {
            principals,
            credentials,
            teams,
            session_teams,
            browsers,
            swept_at,
            latest_at,
            entries,
            pieces: Pieces::default(),
        };
        state.find_the_ways_back();
        state
    }
}

/// The server's record of one member's installation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    /// When its first credential was issued.
    pub created_at: Timestamp,
    /// The record times of the teams it created, oldest first, none of them older than an hour when the
    /// newest was added: what the bound on a principal's teams counts. A snapshot written before the bound has none, and reads as a principal
    /// that created none in that hour, and a principal that created none is written as it was before.
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub teams_created_at: VecDeque<Timestamp>,
    /// The record times of the sessions it opened, over all its teams, oldest first, none of them older
    /// than an hour when the newest was added: what the bound on a principal's sessions counts. A resume
    /// opens none.
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub sessions_opened_at: VecDeque<Timestamp>,
    /// The team that keeps a retry key for this principal, when one does: the team whose
    /// [`Team::take_in_retry`] names it, and empty for every other principal. It is the way from a record
    /// that this principal's own request makes to the key that record ends, with no look at every team.
    ///
    /// It is no fact of its own. What a team keeps is the one fact of a key, and this is read off it:
    /// [`State::apply`] keeps the two in step, a snapshot holds the team's member alone, and a state that
    /// is read has this member from the teams it read (`State::find_the_ways_back`). So it is never
    /// written, and what a snapshot of an earlier build holds under its name is not read: a principal is
    /// written as it was before there were retry keys.
    #[serde(skip)]
    pub retry_key_in: String,
}

/// One team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    /// The team's reference.
    pub team_ref: String,
    /// The team's display name.
    pub team_name: String,
    /// The SHA-256 of the whole join secret the team has now. The secret itself is never kept.
    pub join_secret_hash: String,
    /// The installation that owns the team by itself: the principal that created it, until a transfer or the server's operator
    /// names another. The owners are more ([`crate::owners`]), and where none of them has an installation this is
    /// [`crate::owners::NOBODYS`]. Empty for a team that has no owner: one that was taken in from another backend, or that the
    /// operator took back, until its first member joins. The name is the one a snapshot has always had
    /// for it.
    pub created_by: String,
    /// The other owners, who are persons, and what was said of any of them. A build before 0.76.0 drops it, and has the one owner
    /// that `created_by` names: the snapshot has no format of its own for it ([`crate::owners`]).
    #[serde(default, skip_serializing_if = "Owners::is_empty")]
    pub owners: Owners,
    /// When the team was created.
    pub created_at: Timestamp,
    /// The team's count of join secrets: one for the secret it was created or taken in with, and one more
    /// with every rotation.
    #[serde(default = "first_secret_version")]
    pub secret_version: u32,
    /// The ticket of the team's move from another backend, from the day the operator opens the move until
    /// the move is closed. A team that is not moving has none, and a snapshot written before there were
    /// moves reads as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_ticket: Option<MoveTicket>,
    /// The take-in that gave the team its owner, when that request carried a retry key: what its client
    /// repeats the request with when the answer was lost. It is here from that take-in until the first
    /// record that the owner's own request makes, with its credential: from then on the owner holds the
    /// credential, and the key has nothing left to stand in for. A rotation of the team's join secret
    /// and another owner end it as well ([`State::apply`]). A team that was not taken in so has none. A
    /// snapshot written before there were retry keys reads as none, and a build that does not know the
    /// member drops it: it answers no take-in at all. This member is the one fact of a key that a
    /// snapshot holds: the way from the owner back to it is read off it ([`Principal::retry_key_in`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take_in_retry: Option<TakeInRetry>,
    /// Where the team went, when its owner recorded on this server that it moved to another backend
    /// (BAP/1 4.4.10, the contract's section 3c): what an active member's session follows the team on.
    /// A team that did not move has none. The record changes nothing else of the team. A snapshot written
    /// before servers kept such a record reads as none; one that holds it names a format of its own,
    /// which a build that does not know the member passes over (the server's `snapshot` module).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<MovedTo>,
    /// How far the team's board goes, once a member pushed a change of it (the contract's section 3d). The
    /// changes themselves are in the file it names. A snapshot that holds it names a format of its own, which a
    /// build that does not know the member passes over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Mark>,
    /// Whether a label ties a new installation to its person: from the start in a team that began here, and once
    /// its owner says that everyone has moved in in any other. A snapshot written before there were people reads
    /// as a team that is moving in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled: bool,
    /// Who the team's installations are, once it has a board here. No snapshot has any without a board.
    #[serde(default, skip_serializing_if = "People::is_empty")]
    pub people: People,
    /// Who may open its board in a browser. No snapshot has any without a board.
    #[serde(default, skip_serializing_if = "Access::is_empty")]
    pub access: Access,
    /// The picture its owner chose for it. A build before 0.75.0 drops it, and shows the app's own mark: the snapshot has
    /// no format of its own for it, so that such a build still starts on the directory (ADR 0119).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// For whom its owner turned on each feature in trial, by the feature's name; one that is not here is off. A build that
    /// does not know the member drops it, and has none on.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trials: BTreeMap<String, For>,
    /// The boards of another tool that it follows, by the connection's id. A build before 0.76.0 drops them and follows none:
    /// the work stays, and the owner brings the board anew.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub connections: BTreeMap<String, Connection>,
    /// What happened last to the boards of another tool that came here or were let go of, by their ids there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub told: BTreeMap<String, Told>,
    /// When the server's account wrote for this team to boards that it has let go of since.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wrote: BTreeMap<String, Vec<Wrote>>,
    /// Every membership the team has had, by principal.
    pub members: BTreeMap<String, Member>,
    /// Every session the team still holds, by id.
    pub sessions: BTreeMap<String, Session>,
}

/// The ticket of a team's move: a second secret a join is let in with, for a time, and that never makes an
/// owner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveTicket {
    /// The SHA-256 of the whole ticket. The ticket itself is never kept.
    pub hash: String,
    /// When the ticket stops admitting. It stays here after that, admitting nobody, until the move is
    /// closed or another is opened: the end is a time, and no record marks it.
    pub ends_at: Timestamp,
}

/// The record of where a team went: the backend its owner named, as the team's file names it there, and
/// the move ticket that backend admits a member with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedTo {
    /// The adapter of the backend the team went to.
    pub adapter: String,
    /// The url of that backend.
    pub url: String,
    /// The pin of that backend's certificate; empty when its team file carries none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub certificate: String,
    /// The move ticket, whole: an active member is handed it. It prints as nothing of itself.
    pub ticket: KeptTicket,
    /// When the record was made, or made again.
    pub recorded_at: Timestamp,
}

/// What a team keeps of the take-in that gave it its owner, for the request made again: the hash of the
/// key that request carried, and the principal it made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeInRetry {
    /// The SHA-256 of the retry key. The key itself is never kept.
    pub key_hash: String,
    /// The principal the take-in made, which a repeat of it is answered for. It owns the team for as
    /// long as the team keeps the key: a team that gets another owner keeps none.
    pub principal_ref: String,
}

/// One principal's membership of one team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// The member's label: unverified text. Empty when it has none.
    pub human_label: String,
    /// Whether the membership is active. One that was left or revoked is kept, so a rejoin is the same
    /// member.
    pub active: bool,
    /// When the principal first joined.
    pub joined_at: Timestamp,
    /// The version of the join secret the principal last joined with. It is a record of how the member
    /// got in, and is read only when the owner revokes by version.
    #[serde(default = "first_secret_version")]
    pub joined_secret_version: u32,
    /// Whether the team's owner banned the principal: its membership is not active, and its join is
    /// refused as a wrong secret is, until the owner revokes it without a ban.
    #[serde(default)]
    pub banned: bool,
    /// When each of the principal's sessions sent, within the longest budget window.
    pub sent_at: VecDeque<Timestamp>,
    /// The messages of its sessions that ended unread and that it has not been told of, the longest ended first
    /// ([`EndedUnread`]). A build that does not know the member drops it, and its members are told what they were
    /// told before: nothing. So it has no snapshot format of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended_unread: Vec<EndedUnread>,
}

/// What is left of a message that its recipient never acknowledged in the time an unread one is kept: what its
/// sender is told of it (BAP/1 4.5.9), and never the text or the summary.
///
/// It is the sending member's and not the sending session's, because that session may have ended by then: another
/// session of the same member is told instead. It goes once a session of the member's acknowledged it, and after
/// [`limits::RETENTION_ENDED_UNREAD_SECONDS`] in any case.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedUnread {
    /// The message's id.
    pub message_id: String,
    /// The session that wrote it.
    pub sender_session_id: String,
    /// That session's name when the message was accepted.
    pub sender_session_name: String,
    /// The session it was for.
    pub recipient_session_id: String,
    /// That session's last name.
    pub recipient_session_name: String,
    /// The label of the member whose session that was; empty when it had none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub recipient_human_label: String,
    /// When the message was accepted.
    pub created_at: Timestamp,
    /// When it was let go of.
    pub ended_at: Timestamp,
}

/// One session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// The session's id.
    pub session_id: String,
    /// The principal that owns it.
    pub principal_ref: String,
    /// What its harness last reported.
    pub facts: SessionFacts,
    /// When its sentence became the one it is. The contract says nothing of it: it is for the board's app. None without a
    /// sentence, and for one that a snapshot holds from before the server kept it: nobody knows that one's time any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub described_at: Option<Timestamp>,
    /// When its lease runs out.
    pub lease_until: Timestamp,
    /// When it last registered, renewed its lease or sent.
    pub last_seen_at: Timestamp,
    /// When it was first registered.
    pub created_at: Timestamp,
    /// When it was closed, if it is.
    pub closed_at: Option<Timestamp>,
    /// The number of the last message accepted for it. A cursor is this number (the contract's section 4).
    pub last_sequence: u64,
    /// Its unacknowledged messages, by the order they were accepted in.
    pub pending: BTreeMap<u64, Message>,
    /// Its acknowledged messages, until retention lets them go.
    pub acked: BTreeMap<u64, Message>,
    /// The number of each message it still holds, by message id.
    pub sequences: BTreeMap<String, u64>,
    /// What each idempotency key it used was first used for.
    pub idempotency: BTreeMap<String, IdempotencyEntry>,
    /// When it sent, within the longest budget window.
    pub sent_at: VecDeque<Timestamp>,
}

/// What a session of a member's says of its work, for the people of the board's app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sentence {
    /// The person of the board that the member is; none for one who waits for the owner's word.
    pub person_id: Option<String>,
    /// The label of the membership.
    pub label: String,
    pub text: String,
    /// When it became this one, when that is known.
    pub at: Option<Timestamp>,
    /// Until when its session is on the roster when nothing more is heard of it.
    pub until: Timestamp,
}

/// One message a session received.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The message as it was accepted.
    pub accepted: AcceptedMessage,
    /// When it was accepted.
    pub created_at: Timestamp,
    /// When its recipient acknowledged it, if it has.
    pub acked_at: Option<Timestamp>,
}

/// What an idempotency key was first used for, with the whole answer of that send: a repeated send is
/// answered with the original response, and the message it names may be gone by then (BAP/1 4.5.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdempotencyEntry {
    /// The hash of the recipient, the body, the summary and the message answered.
    pub fingerprint: String,
    /// The message the first send made.
    pub message_id: String,
    /// Its recipient.
    pub recipient_session_id: String,
    /// Its hop count.
    pub hop_count: u32,
    /// When it was accepted.
    pub created_at: Timestamp,
}

impl Member {
    fn new(human_label: String, joined_at: Timestamp, joined_secret_version: u32) -> Self {
        Self {
            human_label,
            active: true,
            joined_at,
            joined_secret_version,
            banned: false,
            sent_at: VecDeque::new(),
            ended_unread: Vec::new(),
        }
    }
}

impl Session {
    /// The state of BAP/1 4.5.8, computed when it is read: `offline` when the session is closed or its
    /// lease has run out, `active` when the lease is valid and the harness last reported `busy`, `idle`
    /// otherwise. Nothing stores it, so it cannot go stale.
    #[must_use]
    pub fn state(&self, now: Timestamp) -> &'static str {
        if self.offline(now) {
            "offline"
        } else if self.facts.activity == "busy" {
            "active"
        } else {
            "idle"
        }
    }

    /// Whether the session is closed or its lease has run out.
    #[must_use]
    pub fn offline(&self, now: Timestamp) -> bool {
        self.closed_at.is_some() || now > self.lease_until
    }

    /// Whether retention still holds the session at `now` (BAP/1 4.5.9): it has not been offline for
    /// longer than a closed session is kept, or a message waits in it that is younger than an unread one is
    /// kept. So whoever writes to a session that is off has the whole time of an unread message, whenever it
    /// went off (work item 731). The sweep lets go of the rest when a record next runs it; a request is
    /// judged as if it already had.
    #[must_use]
    pub fn retained(&self, now: Timestamp) -> bool {
        !self.over(now) || self.awaited(now)
    }

    /// Whether the session has been off for longer than a closed one is kept. One that is still there then is there
    /// for the messages that wait in it, and says nothing of its work any more.
    fn over(&self, now: Timestamp) -> bool {
        let since = self.closed_at.unwrap_or(self.lease_until);
        self.offline(now) && since < now.minus_seconds(limits::RETENTION_CLOSED_SESSION_SECONDS)
    }

    /// Whether a message waits in the session at `now` that is not yet as old as an unread one is kept. The
    /// last one accepted is the youngest.
    fn awaited(&self, now: Timestamp) -> bool {
        let horizon = now.minus_seconds(limits::RETENTION_UNACKED_MESSAGE_SECONDS);
        self.pending
            .last_key_value()
            .is_some_and(|(_, message)| message.created_at >= horizon)
    }

    /// A message the session received and still holds, pending or acknowledged.
    #[must_use]
    pub fn received(&self, message_id: &str) -> Option<&Message> {
        let sequence = self.sequences.get(message_id)?;
        self.pending.get(sequence).or_else(|| self.acked.get(sequence))
    }

    fn renew(&mut self, at: Timestamp) {
        self.last_seen_at = at;
        self.lease_until = at.plus_seconds(self.facts.lease_seconds);
    }

    /// The session's sentence about its work; empty when it says none.
    #[must_use]
    pub fn sentence(&self) -> &str {
        self.facts.session_description.as_deref().unwrap_or("").trim()
    }

    /// Its sentence was `had` until `at`. One that is written again as it stood is as old as it was: a watcher that starts
    /// again registers with the sentence it finds.
    fn described(&mut self, had: &str, at: Timestamp) {
        let now = self.sentence();
        if now != had {
            self.described_at = (!now.is_empty()).then_some(at);
        }
    }

    fn change(&mut self, changes: &SessionChanges) {
        let facts = &mut self.facts;
        if let Some(activity) = &changes.activity {
            facts.activity.clone_from(activity);
        }
        if let Some(name) = &changes.session_name {
            facts.session_name.clone_from(name);
        }
        if let Some(description) = &changes.session_description {
            facts.session_description = Some(description.clone());
        }
        if let Some(inbound) = &changes.inbound {
            facts.inbound.clone_from(inbound);
        }
        if let Some(seconds) = changes.lease_seconds {
            facts.lease_seconds = seconds;
        }
        // A harness never clears these four: it leaves them out and what is stored stands (BAP/1 4.4.4).
        if let Some(model) = &changes.model {
            facts.model = Some(model.clone());
        }
        if let Some(tokens) = changes.context_used_tokens {
            facts.context_used_tokens = Some(tokens);
        }
        if let Some(version) = &changes.brigade_version {
            facts.brigade_version = Some(version.clone());
        }
        if let Some(peer) = &changes.sync_peer {
            facts.sync_peer = Some(peer.clone());
        }
    }
}

impl Message {
    /// The message as the envelope of BAP/1 4.4.5.
    #[must_use]
    pub fn envelope(&self) -> Value {
        let accepted = &self.accepted;
        let mut sender = Map::new();
        sender.insert("principal_ref".into(), json!(accepted.sender_principal_ref));
        if !accepted.sender_human_label.is_empty() {
            sender.insert("human_label".into(), json!(accepted.sender_human_label));
        }
        sender.insert("session_id".into(), json!(accepted.sender_session_id));
        sender.insert("session_name".into(), json!(accepted.sender_session_name));
        let mut envelope = Map::new();
        envelope.insert("protocol_version".into(), json!(PROTOCOL_VERSION));
        envelope.insert("kind".into(), json!("text"));
        envelope.insert("message_id".into(), json!(accepted.message_id));
        envelope.insert("team_ref".into(), json!(accepted.team_ref));
        envelope.insert("sender".into(), Value::Object(sender));
        envelope.insert(
            "recipient_session_id".into(),
            json!(accepted.recipient_session_id),
        );
        if !accepted.summary.is_empty() {
            envelope.insert("summary".into(), json!(accepted.summary));
        }
        envelope.insert("body".into(), json!(accepted.body));
        envelope.insert("reply_to".into(), json!(accepted.reply_to));
        envelope.insert("hop_count".into(), json!(accepted.hop_count));
        envelope.insert("created_at".into(), json!(self.created_at.rfc3339()));
        envelope.insert("delivery_state".into(), json!("accepted"));
        Value::Object(envelope)
    }
}

impl EndedUnread {
    /// Of a message to `session`, whose member has that label, that is let go of at `ended_at`.
    fn of(message: &Message, session: &Session, label: &str, ended_at: Timestamp) -> Self {
        let accepted = &message.accepted;
        Self {
            message_id: accepted.message_id.clone(),
            sender_session_id: accepted.sender_session_id.clone(),
            sender_session_name: accepted.sender_session_name.clone(),
            recipient_session_id: session.session_id.clone(),
            recipient_session_name: session.facts.session_name.clone(),
            recipient_human_label: label.to_owned(),
            created_at: message.created_at,
            ended_at,
        }
    }

    /// The `EndedUnread` of BAP/1 4.4.9.
    #[must_use]
    pub fn record(&self) -> Value {
        let mut record = json!({
            "message_id": self.message_id,
            "sender_session_id": self.sender_session_id,
            "sender_session_name": self.sender_session_name,
            "recipient_session_id": self.recipient_session_id,
            "recipient_session_name": self.recipient_session_name,
            "created_at": self.created_at.rfc3339(),
        });
        if !self.recipient_human_label.is_empty() {
            record["recipient_human_label"] = json!(self.recipient_human_label);
        }
        record
    }
}

impl Team {
    /// What a session of a member's is told of the messages that ended unread: of its own, and of those of the
    /// member's sessions that are off or gone, which nobody else would hear of.
    pub fn ended_unread<'a>(
        &'a self,
        session: &'a Session,
        now: Timestamp,
    ) -> impl Iterator<Item = &'a EndedUnread> {
        let on = move |id: &str| self.sessions.get(id).is_some_and(|sender| !sender.offline(now));
        self.members
            .get(&session.principal_ref)
            .into_iter()
            .flat_map(|member| &member.ended_unread)
            .filter(move |ended| {
                ended.sender_session_id == session.session_id || !on(&ended.sender_session_id)
            })
    }

    /// Whether the principal is an active member.
    #[must_use]
    pub fn active(&self, principal_ref: &str) -> bool {
        self.members
            .get(principal_ref)
            .is_some_and(|member| member.active)
    }

    /// The label of a principal's membership; empty when it has none.
    #[must_use]
    pub fn label(&self, principal_ref: &str) -> &str {
        self.members
            .get(principal_ref)
            .map_or("", |member| member.human_label.as_str())
    }

    /// The installation that owns the team by itself; `None` for a team that was taken in or taken back and has no owner yet, and
    /// for one whose owners are persons alone, for whom one can stand in ([`Owners::stands_in`]). Whether somebody is an owner is asked of [`crate::owners`].
    #[must_use]
    pub fn owner(&self) -> Option<&str> {
        Some(self.created_by.as_str()).filter(|owner| !owner.is_empty() && !self.owners.stands_in)
    }

    /// The principals a revocation by secret version ends the membership of: every active member that
    /// joined with a secret of `max_version` or a lower one, other than `except` and, with `owners_stay`, than
    /// every installation that is an owner's. A banned member is not
    /// active, so it is never one of them.
    ///
    /// The request counts them with this and the record is applied with it, so the answer and the state
    /// cannot disagree.
    #[must_use]
    pub fn joined_up_to(&self, max_version: u32, except: &str, owners_stay: bool) -> BTreeSet<&str> {
        self.members
            .iter()
            .filter(|(principal_ref, member)| {
                member.active
                    && member.joined_secret_version <= max_version
                    && principal_ref.as_str() != except
                    && !(owners_stay && self.is_owner_installation(principal_ref))
            })
            .map(|(principal_ref, _)| principal_ref.as_str())
            .collect()
    }

    /// How many sessions of the principals `of` picks are open and still held at `now`: what ending their
    /// memberships closes.
    #[must_use]
    pub fn open_sessions(&self, of: impl Fn(&str) -> bool, now: Timestamp) -> usize {
        self.sessions
            .values()
            .filter(|session| session.closed_at.is_none() && session.retained(now))
            .filter(|session| of(&session.principal_ref))
            .count()
    }

    /// Ends the memberships of the principals `of` picks, as of `at`: they are no longer active, and
    /// their open sessions are closed. It is one pass over the members and one over the sessions, however
    /// many memberships end. A principal with no membership has none made for it.
    ///
    /// A session retention has let go of by `at`, and that no sweep has taken yet, is left as it is: a
    /// close stamped `at` would have retention hold it again for as long as a session that was closed
    /// today, with the messages it held. So what is closed here is what [`Team::open_sessions`] counts.
    fn end_memberships(&mut self, of: impl Fn(&str) -> bool, at: Timestamp) {
        for (principal_ref, member) in &mut self.members {
            if of(principal_ref) {
                member.active = false;
            }
        }
        for session in self.sessions.values_mut() {
            if session.closed_at.is_none() && session.retained(at) && of(&session.principal_ref) {
                session.closed_at = Some(at);
            }
        }
    }

    /// What the sessions of the active members say of their work at `now`, in the order of the sessions' ids, with an empty
    /// sentence for one that says nothing. A session that is closed or whose lease has run out is not there, and a gateway is
    /// nobody's. One of an installation that waits for the owner, or of a person who was removed, has no person.
    #[must_use]
    pub fn sentences(&self, now: Timestamp) -> Vec<Sentence> {
        let said = self.sessions.values().filter(|session| {
            !session.offline(now)
                && !session.facts.harness.starts_with("gateway-")
                && self.active(&session.principal_ref)
        });
        let removed = self.removed_persons();
        let person_of = |principal_ref: &str| {
            self.people
                .person_of(principal_ref)
                .filter(|id| !removed.contains(*id))
        };
        said.map(|session| Sentence {
            person_id: person_of(&session.principal_ref).map(str::to_owned),
            label: self.label(&session.principal_ref).to_owned(),
            text: session.sentence().to_owned(),
            at: session.described_at,
            until: session.lease_until,
        })
        .collect()
    }

    /// A session as the record of BAP/1 4.4.3. The label is the membership's when it is read, so a label
    /// that changed shows everywhere at once.
    #[must_use]
    pub fn session_record(&self, session: &Session, now: Timestamp, is_self: bool) -> Map<String, Value> {
        let facts = &session.facts;
        let mut record = Map::new();
        record.insert("session_id".into(), json!(session.session_id));
        record.insert("session_name".into(), json!(facts.session_name));
        let sentence = facts.session_description.as_ref().filter(|_| !session.over(now));
        record.insert("session_description".into(), json!(sentence));
        record.insert("principal_ref".into(), json!(session.principal_ref));
        let label = self.label(&session.principal_ref);
        if !label.is_empty() {
            record.insert("human_label".into(), json!(label));
        }
        record.insert("state".into(), json!(session.state(now)));
        record.insert("activity".into(), json!(facts.activity));
        record.insert("inbound".into(), json!(facts.inbound));
        record.insert("last_seen_at".into(), json!(session.last_seen_at.rfc3339()));
        record.insert("lease_until".into(), json!(session.lease_until.rfc3339()));
        record.insert("harness".into(), json!(facts.harness));
        record.insert("harness_version".into(), json!(facts.harness_version));
        record.insert("workspace_label".into(), json!(facts.workspace_label));
        // The four facts a harness may never have reported are left out until it does (BAP/1 4.4.3).
        if let Some(model) = &facts.model {
            record.insert("model".into(), json!(model));
        }
        if let Some(tokens) = facts.context_used_tokens {
            record.insert("context_used_tokens".into(), json!(tokens));
        }
        if let Some(version) = &facts.brigade_version {
            record.insert("brigade_version".into(), json!(version));
        }
        if let Some(peer) = &facts.sync_peer {
            record.insert("sync_peer".into(), json!(peer));
        }
        record.insert("created_at".into(), json!(session.created_at.rfc3339()));
        record.insert("is_self".into(), json!(is_self));
        record
    }

    fn adopt_label(&mut self, principal_ref: &str, offered: Option<&String>) {
        // The registration's label is the harness's default. It fills a membership that has none and never
        // replaces one that is there, whatever a later registration says (BAP/1 4.4.2).
        if let (Some(member), Some(offered)) = (self.members.get_mut(principal_ref), offered)
            && member.human_label.is_empty()
        {
            member.human_label.clone_from(offered);
        }
    }
}

impl State {
    /// The principal a credential's hash names, when the server knows the credential.
    #[must_use]
    pub fn principal_of(&self, credential_hash: &str) -> Option<&str> {
        self.credentials.get(credential_hash).map(String::as_str)
    }

    /// The team a session is in, and the session.
    #[must_use]
    pub fn session(&self, session_id: &str) -> Option<(&Team, &Session)> {
        let team = self.teams.get(self.session_teams.get(session_id)?)?;
        Some((team, team.sessions.get(session_id)?))
    }

    fn session_mut(&mut self, team_ref: &str, session_id: &str) -> Option<&mut Session> {
        self.teams.get_mut(team_ref)?.sessions.get_mut(session_id)
    }

    /// Names, on each principal that a team keeps a retry key for, the team that keeps it: the way back
    /// from a record of the principal's own to the key that record ends ([`Principal::retry_key_in`]).
    ///
    /// It is read off what the teams keep, whenever a state is read, and what a snapshot says of it is
    /// not read at all (the member is skipped). So a state never holds a key with no way back to it, a
    /// way back to no key, or two that disagree, whatever wrote the snapshot: the first of those is a key
    /// that its owner's own record could not end. A principal has one team that keeps its key. Where a
    /// snapshot has more than one team keep a key for a principal, as no record leaves it, the last of
    /// them in the order of their references keeps it and the others keep none, as their joins applied
    /// in that order would have it.
    fn find_the_ways_back(&mut self) {
        let mut kept_in: BTreeMap<String, String> = BTreeMap::new();
        for (team_ref, team) in &self.teams {
            if let Some(kept) = &team.take_in_retry {
                kept_in.insert(kept.principal_ref.clone(), team_ref.clone());
            }
        }
        for (team_ref, team) in &mut self.teams {
            if team
                .take_in_retry
                .as_ref()
                .is_some_and(|kept| kept_in.get(&kept.principal_ref) != Some(team_ref))
            {
                team.take_in_retry = None;
            }
        }
        for (principal_ref, team_ref) in kept_in {
            if let Some(principal) = self.principals.get_mut(&principal_ref) {
                principal.retry_key_in = team_ref;
            }
        }
    }

    /// The team keeps the hash of a retry key for the principal a take-in made its owner, in the place
    /// of whatever it kept before.
    fn keep_retry_key(&mut self, team_ref: &str, key_hash: &str, principal_ref: &str) {
        self.end_retry_key_of_team(team_ref);
        self.end_retry_key_of(principal_ref);
        if let Some(team) = self.teams.get_mut(team_ref) {
            team.take_in_retry = Some(TakeInRetry {
                key_hash: key_hash.to_owned(),
                principal_ref: principal_ref.to_owned(),
            });
            if let Some(principal) = self.principals.get_mut(principal_ref) {
                team_ref.clone_into(&mut principal.retry_key_in);
            }
        }
    }

    /// The team keeps no retry key from now on: its join secret was rotated, it has another owner, or
    /// its owner did what only an owner is answered for.
    fn end_retry_key_of_team(&mut self, team_ref: &str) {
        if let Some(kept) = self
            .teams
            .get_mut(team_ref)
            .and_then(|team| team.take_in_retry.take())
            && let Some(principal) = self.principals.get_mut(&kept.principal_ref)
        {
            principal.retry_key_in.clear();
        }
    }

    /// No team keeps a retry key for the principal from now on: a request of its own, made with its
    /// credential, left a record, so it holds the credential the key stood in for.
    fn end_retry_key_of(&mut self, principal_ref: &str) {
        let Some(principal) = self.principals.get_mut(principal_ref) else {
            return;
        };
        if principal.retry_key_in.is_empty() {
            return;
        }
        let team_ref = std::mem::take(&mut principal.retry_key_in);
        if let Some(team) = self.teams.get_mut(&team_ref)
            && team
                .take_in_retry
                .as_ref()
                .is_some_and(|kept| kept.principal_ref == principal_ref)
        {
            team.take_in_retry = None;
        }
    }

    /// Applies the records of one request and makes the entry that holds them, the next one of the log.
    pub fn enter(&mut self, records: Vec<Record>) -> Entry {
        for record in &records {
            self.apply(record);
        }
        self.entries += 1;
        Entry {
            sequence: self.entries,
            records,
        }
    }

    /// Applies one more record of the entry that was made last, before it is in the log.
    pub fn go_on(&mut self, entry: &mut Entry, record: Record) {
        debug_assert_eq!(entry.sequence, self.entries);
        self.apply(&record);
        entry.records.push(record);
    }

    /// Applies the next entry of the log: the records one request made.
    ///
    /// # Errors
    /// When the entry is not the one after the last applied. The log was read wrongly, or is not this
    /// state's log, and nothing of the entry is applied.
    pub fn replay(&mut self, entry: &Entry) -> Result<(), String> {
        if entry.sequence != self.entries + 1 {
            return Err(format!(
                "entry {} of the log follows entry {}: an entry was skipped or repeated",
                entry.sequence, self.entries
            ));
        }
        for record in &entry.records {
            self.apply(record);
        }
        self.entries = entry.sequence;
        Ok(())
    }

    /// Applies one record. A record that names something the state does not hold changes nothing: the
    /// records of one log always agree with the state they were made against.
    ///
    /// A retry key (the contract's section 3b) is kept by the join that carries its hash, and ended by
    /// the first record that the request of the principal it is kept for makes, with its credential:
    /// from then on that principal holds a credential, and a key that could still take its place would
    /// only be a second way in. Such a record names the principal as the one who acted (a session
    /// opened, a membership left, a join without a key, its credential made unknown), or is one that
    /// only the team's owner is answered for (a member revoked, a move its owner opened or closed, the
    /// record of where the team went, made or cleared), and
    /// the principal a key is kept for is the team's owner for as long as the team keeps it: a team
    /// that gets another owner keeps none, and neither does one whose join secret is rotated. A take-in
    /// made again makes a credential unknown as well, and its join keeps the key again in the same
    /// entry, so an answer that is lost twice is still made again. A record of anybody else, and the
    /// operator's commands that name no owner, end nothing. The operator's removal of a team ends the
    /// key that team kept, as it ends everything else of the team.
    pub fn apply(&mut self, record: &Record) {
        let at = record.at;
        self.latest_at = self.latest_at.max(at);
        match &record.event {
            Event::CredentialIssued {
                principal_ref,
                credential_hash,
            } => {
                self.principals
                    .entry(principal_ref.clone())
                    .or_insert_with(|| Principal {
                        created_at: at,
                        ..Principal::default()
                    });
                self.credentials
                    .insert(credential_hash.clone(), principal_ref.clone());
            }
            Event::CredentialRevoked { credential_hash } => {
                // Whoever made the credential unknown held it, or holds the key: the key ends here, and
                // the join of a take-in made again keeps it once more.
                if let Some(principal_ref) = self.credentials.remove(credential_hash) {
                    self.end_retry_key_of(&principal_ref);
                    // An installation that has no credential left is nobody who could have made a link.
                    if !self.credentials.values().any(|of| *of == principal_ref) {
                        let maker = Maker::Installation(principal_ref);
                        for team in self.teams.values_mut() {
                            team.access.end_links(at, |_, link| link.maker == maker);
                        }
                    }
                }
            }
            Event::TeamCreated {
                team_ref,
                team_name,
                join_secret_hash,
                created_by,
                // A team that was taken in by a request is the team it would be had it been created.
                taken_in: _,
                began_here,
            } => {
                let mut created = false;
                self.teams.entry(team_ref.clone()).or_insert_with(|| {
                    created = true;
                    Team {
                        team_ref: team_ref.clone(),
                        team_name: team_name.clone(),
                        join_secret_hash: join_secret_hash.clone(),
                        created_by: created_by.clone(),
                        owners: Owners::default(),
                        created_at: at,
                        secret_version: FIRST_SECRET_VERSION,
                        move_ticket: None,
                        take_in_retry: None,
                        moved_to: None,
                        board: None,
                        settled: *began_here,
                        people: People::default(),
                        access: Access::default(),
                        picture: None,
                        trials: BTreeMap::new(),
                        connections: BTreeMap::new(),
                        told: BTreeMap::new(),
                        wrote: BTreeMap::new(),
                        members: BTreeMap::new(),
                        sessions: BTreeMap::new(),
                    }
                });
                // The team counts against the principal that created it or took it in, whoever owns it
                // later. A team the operator took in has no creator here, and counts against nobody.
                if created && let Some(principal) = self.principals.get_mut(created_by) {
                    count(&mut principal.teams_created_at, at);
                }
            }
            Event::MemberJoined {
                team_ref,
                principal_ref,
                human_label,
                // A member that came in with the move ticket is the member it would be with the secret.
                by_move_ticket: _,
                retry_key_hash,
            } => {
                if self.teams.contains_key(team_ref) {
                    if retry_key_hash.is_empty() {
                        // A join that carries no key is its principal's own, made with its credential.
                        self.end_retry_key_of(principal_ref);
                    } else {
                        // The take-in that made this member the team's owner carried a key, or is that
                        // take-in made again: the team keeps its hash and the principal, for the
                        // request made again.
                        self.keep_retry_key(team_ref, retry_key_hash, principal_ref);
                    }
                }
                if let Some(team) = self.teams.get_mut(team_ref) {
                    // The secret a join was let in with is the one the team has when the join is recorded,
                    // and a join by the move ticket counts as one with that secret.
                    let secret_version = team.secret_version;
                    team.comes_back(principal_ref);
                    match team.members.get_mut(principal_ref) {
                        Some(member) => {
                            // A banned principal's join is refused before it makes a record, so the ban
                            // is gone only where a record says the member is active again.
                            member.active = true;
                            member.banned = false;
                            member.joined_secret_version = secret_version;
                            if !human_label.is_empty() {
                                member.human_label.clone_from(human_label);
                            }
                        }
                        None => {
                            let member = Member::new(human_label.clone(), at, secret_version);
                            team.members.insert(principal_ref.clone(), member);
                        }
                    }
                }
            }
            Event::MemberLeft {
                team_ref,
                principal_ref,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.end_memberships(|member| member == principal_ref, at);
                    // Leaving is the member's own request.
                    self.end_retry_key_of(principal_ref);
                    self.prune_access(team_ref, at);
                }
            }
            Event::MemberRevoked {
                team_ref,
                principal_ref,
                banned,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.puts_out(principal_ref, at);
                    team.end_memberships(|member| member == principal_ref, at);
                    if let Some(member) = team.members.get_mut(principal_ref) {
                        member.banned = *banned;
                    }
                    // Only the team's owner revokes a member.
                    self.end_retry_key_of_team(team_ref);
                    self.prune_access(team_ref, at);
                }
            }
            Event::MembersRevokedByVersion {
                team_ref,
                max_version,
                except,
                owners_stay,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    // Who is revoked is read from the state the record is applied to, which is the state
                    // the request counted them in: the log's order is the only order there is.
                    let revoked: BTreeSet<String> = team
                        .joined_up_to(*max_version, except, *owners_stay)
                        .into_iter()
                        .map(str::to_owned)
                        .collect();
                    team.end_memberships(|member| revoked.contains(member), at);
                    team.sweep_access(*max_version, except, *owners_stay, at);
                    // The team's owner did this, or the operator who takes the team back.
                    self.end_retry_key_of_team(team_ref);
                    self.prune_access(team_ref, at);
                }
            }
            Event::TeamSecretRotated {
                team_ref,
                join_secret_hash,
                secret_version,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.join_secret_hash.clone_from(join_secret_hash);
                    team.secret_version = *secret_version;
                    // A retry key is honoured for as long as the team has the secret it was taken in
                    // with, at the most: a rotation ends it, as it ends everything that let anyone in
                    // before it.
                    self.end_retry_key_of_team(team_ref);
                }
            }
            Event::TeamOwnerSet {
                team_ref,
                person_id,
                called,
                is,
                by,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    let whom = if person_id.is_empty() {
                        Whom::Installation
                    } else {
                        Whom::Person(person_id, called)
                    };
                    team.set_owner(whom, *is, by, at);
                    // An owner asked for it.
                    self.end_retry_key_of_team(team_ref);
                    self.prune_access(team_ref, at);
                }
            }
            Event::TeamOwnersSeen {
                team_ref,
                person_id,
                nth,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    let person_id = team.people.now(person_id).to_owned();
                    team.owners.seen.insert(person_id, *nth);
                }
            }
            Event::TeamOwnerChanged {
                team_ref,
                principal_ref,
                by,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.hand_to(principal_ref, by.as_ref(), at);
                    // The key is kept for the owner a take-in made. A team that has another owner, by a
                    // transfer of that owner's or by the operator's word, keeps none.
                    if team
                        .take_in_retry
                        .as_ref()
                        .is_some_and(|kept| kept.principal_ref != *principal_ref)
                    {
                        self.end_retry_key_of_team(team_ref);
                    }
                    self.prune_access(team_ref, at);
                }
            }
            Event::TeamMoveOpened {
                team_ref,
                ticket_hash,
                ends_at,
                by_owner,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    // The ticket of a move the team already had is gone with this one in its place.
                    team.move_ticket = Some(MoveTicket {
                        hash: ticket_hash.clone(),
                        ends_at: *ends_at,
                    });
                    // The owner's request is the owner's own. The operator's command is nobody's.
                    if *by_owner {
                        self.end_retry_key_of_team(team_ref);
                    }
                }
            }
            Event::TeamMoveClosed { team_ref, by_owner } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.move_ticket = None;
                    if *by_owner {
                        self.end_retry_key_of_team(team_ref);
                    }
                }
            }
            Event::TeamMoveRecorded {
                team_ref,
                adapter,
                url,
                certificate,
                ticket,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    // The record the team already had is gone with this one in its place.
                    team.moved_to = Some(MovedTo {
                        adapter: adapter.clone(),
                        url: url.clone(),
                        certificate: certificate.clone(),
                        ticket: ticket.clone(),
                        recorded_at: at,
                    });
                    // Only the team's owner is answered the request that records a move.
                    self.end_retry_key_of_team(team_ref);
                }
            }
            Event::TeamMoveCleared { team_ref } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.moved_to = None;
                    // The owner's request, or the operator's take-back, whose rotation ends the key in
                    // the same entry.
                    self.end_retry_key_of_team(team_ref);
                }
            }
            Event::TeamRemoved { team_ref } => {
                if let Some(team) = self.teams.remove(team_ref) {
                    // With the team went everything it held: its memberships, its sessions and their
                    // messages, its move and the record of where it went. No session of its own is in a
                    // team from now on. The principals that were its members stay, and so do their
                    // credentials: they are the server's, and each may be a member of other teams.
                    for session_id in team.sessions.keys() {
                        self.session_teams.remove(session_id);
                    }
                    // The key the team kept went with it, and with it goes the way back to it: a
                    // principal names no team that is not there.
                    if let Some(kept) = &team.take_in_retry
                        && let Some(principal) = self.principals.get_mut(&kept.principal_ref)
                    {
                        principal.retry_key_in.clear();
                    }
                    self.prune_browsers();
                }
            }
            Event::SessionOpened {
                team_ref,
                session_id,
                principal_ref,
                facts,
                human_label,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    let mut session = Session {
                        session_id: session_id.clone(),
                        principal_ref: principal_ref.clone(),
                        facts: facts.clone(),
                        created_at: at,
                        ..Session::default()
                    };
                    session.described("", at);
                    session.renew(at);
                    team.sessions.insert(session_id.clone(), session);
                    team.adopt_label(principal_ref, human_label.as_ref());
                    self.session_teams.insert(session_id.clone(), team_ref.clone());
                    if let Some(principal) = self.principals.get_mut(principal_ref) {
                        count(&mut principal.sessions_opened_at, at);
                    }
                    // A session is registered with its principal's credential.
                    self.end_retry_key_of(principal_ref);
                }
            }
            Event::SessionResumed {
                team_ref,
                session_id,
                facts,
                human_label,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref)
                    && let Some(session) = team.sessions.get_mut(session_id)
                {
                    session.closed_at = None;
                    let had = session.sentence().to_owned();
                    session.facts = facts.clone();
                    session.described(&had, at);
                    session.renew(at);
                    let principal_ref = session.principal_ref.clone();
                    team.adopt_label(&principal_ref, human_label.as_ref());
                }
            }
            Event::SessionHeartbeat {
                team_ref,
                session_id,
                changes,
            } => {
                if let Some(session) = self.session_mut(team_ref, session_id) {
                    let had = changes.session_description.as_ref();
                    let had = had.map(|_| session.sentence().to_owned());
                    session.change(changes);
                    if let Some(had) = had {
                        session.described(&had, at);
                    }
                    session.renew(at);
                }
            }
            Event::SessionClosed { team_ref, session_id } => {
                if let Some(session) = self.session_mut(team_ref, session_id)
                    && session.closed_at.is_none()
                {
                    session.closed_at = Some(at);
                }
            }
            Event::BoardOpened { team_ref, file } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.board = Some(Mark::new(file));
                }
            }
            Event::PersonWritten {
                team_ref,
                person_id,
                person,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.people.numbers.remove(person_id);
                    team.people.persons.insert(person_id.clone(), person.clone());
                    if !person.into.is_empty() {
                        self.prune_access(team_ref, at);
                    }
                }
            }
            Event::PersonAwaited {
                team_ref,
                principal_ref,
                waiting_id,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    let waiting = &mut team.people.waiting;
                    waiting.insert(principal_ref.clone(), waiting_id.clone());
                }
            }
            Event::PersonNumbered {
                team_ref,
                person_id,
                sequence,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.people.numbers.insert(person_id.clone(), *sequence);
                }
            }
            Event::PersonTied {
                team_ref,
                principal_ref,
                tie,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.people.waiting.remove(principal_ref);
                    team.people.ties.insert(principal_ref.clone(), tie.clone());
                    self.prune_access(team_ref, at);
                }
            }
            Event::LinkMade {
                team_ref,
                link_hash,
                link,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.access.links.insert(link_hash.clone(), link.clone());
                }
                // An installation's request is made with its credential.
                if let Maker::Installation(principal_ref) = &link.maker {
                    self.end_retry_key_of(principal_ref);
                }
            }
            Event::LinkEnded {
                team_ref,
                link_hash,
                used,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.access.links.remove(link_hash);
                    team.access.spend(link_hash, *used, at);
                }
            }
            Event::AccountLetIn {
                team_ref,
                account,
                access,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.end_links_for(&access.person_id, at);
                    let people = &team.people;
                    let person_id = people.now(&access.person_id);
                    team.access.removed.retain(|id| people.now(id) != person_id);
                    team.access.accounts.insert(account.clone(), access.clone());
                    team.access.left.remove(account);
                }
            }
            Event::PersonRemoved { team_ref, person_id } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.access.removed.insert(person_id.clone());
                    team.end_links_for(person_id, at);
                    self.prune_access(team_ref, at);
                }
                self.end_retry_key_of_team(team_ref);
            }
            Event::PersonPutAway {
                team_ref,
                person_id,
                what,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.put_one_away(person_id, what);
                }
            }
            Event::PersonPutNoteAway {
                team_ref,
                person_id,
                note,
                back,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.put_note_away(person_id, note, *back);
                }
            }
            Event::TeamSet {
                team_ref,
                picture,
                trial,
                follows,
                others,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    if let Some(picture) = picture {
                        team.picture = picture.after();
                    }
                    if let Some(Switch { name, is }) = trial {
                        match is.after() {
                            Some(is) => team.trials.insert(name.clone(), is),
                            None => team.trials.remove(name),
                        };
                    }
                    if let Some(follows) = follows {
                        team.follow(follows);
                    }
                    if let Some(others) = others {
                        team.has_others(others);
                    }
                }
            }
            Event::PersonStarred {
                team_ref,
                person_id,
                star,
                place,
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.put_star(person_id, star, *place);
                }
            }
            Event::BrowserSignedIn {
                browser_hash,
                account,
                ends_at,
                had,
            } => {
                self.browsers.remove(had);
                let browser = Browser {
                    account: account.clone(),
                    ends_at: *ends_at,
                };
                self.browsers.insert(browser_hash.clone(), browser);
            }
            Event::BrowserSignedOut {
                browser_hash,
                account,
            } => {
                self.browsers.remove(browser_hash);
                self.browsers.retain(|_, browser| browser.account != *account);
            }
            Event::PeopleMade { team_ref } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.people.made = true;
                }
            }
            Event::PeopleSettled {
                team_ref, move_done, ..
            } => {
                if let Some(team) = self.teams.get_mut(team_ref) {
                    team.settled |= move_done;
                }
                self.end_retry_key_of_team(team_ref);
            }
            Event::BoardChanged { principal_ref, .. } | Event::BoardPiece { principal_ref, .. } => {
                let teams = &mut self.teams;
                self.pieces.take(&record.event, &mut |team_ref, change| {
                    if let Some(board) = teams.get_mut(team_ref).and_then(|team| team.board.as_mut()) {
                        board.advance(change);
                    }
                });
                // The member's own request, made with its credential.
                self.end_retry_key_of(principal_ref);
            }
            Event::MessageAccepted { message } => self.accept(message, at),
            Event::MessageAcked {
                team_ref,
                session_id,
                message_ids,
            } => {
                let told_to = self
                    .session_mut(team_ref, session_id)
                    .map(|session| session.principal_ref.clone());
                if let Some(principal_ref) = told_to
                    && let Some(team) = self.teams.get_mut(team_ref)
                    && let Some(member) = team.members.get_mut(&principal_ref)
                {
                    // An id is of a message that waits or of one that ended, never of both.
                    member
                        .ended_unread
                        .retain(|ended| !message_ids.contains(&ended.message_id));
                }
                if let Some(session) = self.session_mut(team_ref, session_id) {
                    for message_id in message_ids {
                        if let Some(sequence) = session.sequences.get(message_id)
                            && let Some(mut message) = session.pending.remove(sequence)
                        {
                            message.acked_at = Some(at);
                            session.acked.insert(*sequence, message);
                        }
                    }
                }
            }
        }
        if let Event::MemberJoined { team_ref, .. }
        | Event::MemberLeft { team_ref, .. }
        | Event::MemberRevoked { team_ref, .. }
        | Event::MembersRevokedByVersion { team_ref, .. }
        | Event::PersonWritten { team_ref, .. }
        | Event::PersonTied { team_ref, .. }
        | Event::TeamOwnerSet { team_ref, .. } = &record.event
            && let Some(team) = self.teams.get_mut(team_ref)
        {
            team.has_left(at);
            team.finds_stand_in();
        }
        if self.swept_at.seconds_until(at) >= SWEEP_INTERVAL_SECONDS {
            self.sweep(at);
        }
    }

    fn accept(&mut self, message: &AcceptedMessage, at: Timestamp) {
        let Some(team) = self.teams.get_mut(&message.team_ref) else {
            return;
        };
        if let Some(recipient) = team.sessions.get_mut(&message.recipient_session_id) {
            recipient.last_sequence += 1;
            let sequence = recipient.last_sequence;
            recipient.sequences.insert(message.message_id.clone(), sequence);
            recipient.pending.insert(
                sequence,
                Message {
                    accepted: message.clone(),
                    created_at: at,
                    acked_at: None,
                },
            );
        }
        if let Some(sender) = team.sessions.get_mut(&message.sender_session_id) {
            sender.last_seen_at = at;
            sender.sent_at.push_back(at);
            if let Some(idempotency) = &message.idempotency {
                sender.idempotency.insert(
                    idempotency.key.clone(),
                    IdempotencyEntry {
                        fingerprint: idempotency.fingerprint.clone(),
                        message_id: message.message_id.clone(),
                        recipient_session_id: message.recipient_session_id.clone(),
                        hop_count: message.hop_count,
                        created_at: at,
                    },
                );
            }
        }
        if let Some(member) = team.members.get_mut(&message.sender_principal_ref) {
            member.sent_at.push_back(at);
        }
    }

    /// Lets go of what retention no longer holds, as of the record time `at` (BAP/1 4.5.9): a session that
    /// has been offline for longer than a closed session is kept and in which no younger message waits, with
    /// what is left of its messages; an acknowledged message
    /// older than acknowledged messages are kept; an unacknowledged one older than the floor, of which the
    /// member that sent it keeps what it is told ([`EndedUnread`]).
    fn sweep(&mut self, at: Timestamp) {
        self.swept_at = at;
        let acked_horizon = at.minus_seconds(limits::RETENTION_ACKED_MESSAGE_SECONDS);
        let unacked_horizon = at.minus_seconds(limits::RETENTION_UNACKED_MESSAGE_SECONDS);
        // A key is kept at least as long as its message can be (4.5.4): unacknowledged for a week, then
        // acknowledged for a day.
        let key_horizon = unacked_horizon.minus_seconds(limits::RETENTION_ACKED_MESSAGE_SECONDS);
        let rate_horizon = at.minus_seconds(LONGEST_RATE_WINDOW_SECONDS);
        let told_horizon = at.minus_seconds(limits::RETENTION_ENDED_UNREAD_SECONDS);
        self.browsers.retain(|_, browser| browser.ends_at > at);
        for team in self.teams.values_mut() {
            team.access.end_links(at, |_, link| link.ends_at <= at);
            team.access.spent.retain(|_, spent| spent.until > at);
            team.access.left.retain(|_, until| *until > at);
            let session_teams = &mut self.session_teams;
            let members = &team.members;
            let mut ended: Vec<(String, EndedUnread)> = Vec::new();
            team.sessions.retain(|session_id, session| {
                let keep = session.retained(at);
                for message in session.pending.values() {
                    if !keep || message.created_at < unacked_horizon {
                        let sender = message.accepted.sender_principal_ref.clone();
                        let label = members
                            .get(&session.principal_ref)
                            .map_or("", |member| &member.human_label);
                        ended.push((sender, EndedUnread::of(message, session, label, at)));
                    }
                }
                if !keep {
                    session_teams.remove(session_id);
                }
                keep
            });
            for session in team.sessions.values_mut() {
                if session.over(at) {
                    session.facts.session_description = None;
                    session.described_at = None;
                }
                session
                    .acked
                    .retain(|_, message| message.acked_at.is_none_or(|acked_at| acked_at >= acked_horizon));
                session
                    .pending
                    .retain(|_, message| message.created_at >= unacked_horizon);
                let (pending, acked) = (&session.pending, &session.acked);
                session
                    .sequences
                    .retain(|_, sequence| pending.contains_key(sequence) || acked.contains_key(sequence));
                session
                    .idempotency
                    .retain(|_, entry| entry.created_at >= key_horizon);
                trim(&mut session.sent_at, rate_horizon);
            }
            // By message, and not by the session it waited in, so that whoever is told reads them in order.
            ended.sort_by(|(_, a), (_, b)| (a.created_at, &a.message_id).cmp(&(b.created_at, &b.message_id)));
            for (sender, ended) in ended {
                if let Some(member) = team.members.get_mut(&sender).filter(|member| member.active) {
                    member.ended_unread.push(ended);
                }
            }
            for member in team.members.values_mut() {
                trim(&mut member.sent_at, rate_horizon);
                member.ended_unread.retain(|ended| ended.ended_at >= told_horizon);
                let over = member.ended_unread.len().saturating_sub(limits::MAX_ENDED_UNREAD);
                member.ended_unread.drain(..over);
            }
        }
    }
}

/// Adds one time to what a principal's bound counts, and lets go of the times that have left its window.
/// A list is trimmed when it is added to and never by the sweep, which would otherwise visit every principal
/// a server ever made: a principal that goes quiet keeps the few times it had, and a bound reads past them.
fn count(times: &mut VecDeque<Timestamp>, at: Timestamp) {
    trim(times, at.minus_seconds(limits::PRINCIPAL_RATE_WINDOW_SECONDS));
    times.push_back(at);
}

/// Drops the times at or before `horizon` from the front of a list that is in time order.
fn trim(times: &mut VecDeque<Timestamp>, horizon: Timestamp) {
    while times.front().is_some_and(|at| *at <= horizon) {
        times.pop_front();
    }
}
