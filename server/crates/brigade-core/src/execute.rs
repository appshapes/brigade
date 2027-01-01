//! `answer`: one request against the state.
//!
//! A request is checked against the state as it stands at `now`. When it is accepted, the records it makes
//! are applied to the state and handed back with the answer as one entry of the log; the caller appends
//! the entry and syncs it before it sends the answer, and ends the process if the append fails, so the
//! state is never ahead of the log. A request that is refused, or that changes nothing, makes no entry.
//!
//! Every rule here is one of BAP/1's section 4.5, which the contract hands to the server. The filesystem
//! adapter (`internal/adapters/fs`) is the worked example they were written against, and the stand-in
//! server (`internal/adapters/rest/stub`) the order a request is checked in.
//!
//! Six changes are the operator's own, made from the command line with no request. [`import_team`] takes
//! in a team that exists on another backend, with the join secret it has there, [`set_owner`] names the
//! owner of a team, [`take_back`] takes a team from whoever holds it, [`remove_team`] removes a team with
//! everything the server holds of it, and [`open_move`] and [`close_move`] open and close the move of a
//! team's members from another backend. Each makes its entry as a request does, and the caller appends
//! and syncs that entry in the same way.
//!
//! Three of them a request asks for as well (the contract's section 3b). `/v1/team/take-in` takes a team
//! in for whoever presents its join secret and may create a team here, and makes that caller its owner in
//! the entry that takes it in; `/v1/team/open-move` and `/v1/team/close-move` open and close a move for
//! the team's owner. Naming an owner, taking a team back and removing a team stay the operator's alone:
//! [`answer`] has no path to any of the three.
//!
//! A team that leaves this server for another backend has that recorded here by its owner, by request
//! alone (the contract's section 3c): `/v1/team/move` records where the team went and the move ticket
//! that admits a member there, or clears the record, and `/v1/team/moved` answers it to every active
//! member, whose session follows the team on it. The record changes nothing else: the team, its members
//! and its sessions are as they were, and nothing is refused for it. The operator has no command that
//! writes it, and two that end it: [`take_back`], which takes a team from whoever holds it and clears
//! the record, and [`remove_team`], with which the record goes as everything of the team does.
//!
//! A take-in needs no credential, and the credential of the owner it makes rides its answer. When that
//! answer is lost, nobody holds the credential, and the same request made again would join as a stranger.
//! So a take-in may carry a retry key that its client minted and keeps: the server keeps the key's hash
//! with the record that makes the owner, and the request made again with the team's join secret and that
//! key is answered for the principal the first one made, with a new credential in the place of the lost
//! one. The key ends with the first record that principal's own request makes, with its credential, and
//! with a rotation of the team's join secret ([`State::apply`]).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::access::{self, Account, LetIn, Maker};
use crate::attempts::JoinFailures;
use crate::board::{self, BEGINNING, Mark, pack};
use crate::error::Error;
use crate::hash::{Entropy, new_credential, new_ref, same, sha256_hex};
use crate::json::Document;
use crate::limits;
use crate::owners::{self, Word};
use crate::people;
use crate::record::{
    AcceptedMessage, Entry, Event, Idempotency, KeptTicket, Record, SessionChanges, SessionFacts,
};
use crate::state::{EndedUnread, Session, State, Team};
use crate::time::Timestamp;
use crate::wire::{
    Ack, Command, Heartbeat, JOIN_SECRET_PREFIX, JoinSecret, Receive, Registration, Revocation, Send,
    SessionList, TeamCreate, TeamJoin, TeamMove, TeamMoved, TeamOpenMove, TeamRevoke, TeamTakeIn,
    TeamTransfer, check_team_name,
};

/// What this server carries beyond the contract's required surface, as `/v1/info` and the answer to a
/// registration name it: the endpoints of the contract's sections 3a, 3b, 3c, 3d and 3e.
const CAPABILITIES: [&str; 7] = [
    "team.admin",
    "team.take_in",
    "team.move",
    "board.exchange",
    "board.people",
    "board.owners",
    "board.describe",
];

/// What a server carries beyond the required surface: with an address for its app, people sign in to it there (section
/// 3f), and one that keeps files gives them out (section 3g).
#[must_use]
pub fn capabilities(app: Option<&str>, keeps_files: bool) -> Vec<&'static str> {
    let also = [("board.app", app.is_some()), ("board.files", keeps_files)];
    let also = also.into_iter().filter(|(_, is_here)| *is_here);
    CAPABILITIES
        .into_iter()
        .chain(also.map(|(name, _)| name))
        .collect()
}

/// One request as it arrived.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The SHA-256 of the credential the request presented, when it presented one.
    pub caller: Option<&'a str>,
    /// Whether the caller may put a team on the server, by creating one or by taking one in: the server
    /// asks for no creation token, or the request presented the right one (the contract's sections 3
    /// and 3b).
    pub may_create: bool,
    /// Whether the caller may come to own a team by this request: by a join of a team that has no owner,
    /// one the operator took in from another backend (the contract's section 3a), or by taking a team in
    /// itself (section 3b). A member's request over HTTP may; a gateway, which joins inside the server,
    /// never does.
    pub may_own: bool,
    /// What the gateway carries whose own join this is. No request from outside says it.
    pub carries: Option<people::Carries>,
    /// The address of the server's app, where the operator set up who signs in to it.
    pub app: Option<&'a str>,
    /// Whether the server keeps the files of work items.
    pub keeps_files: bool,
    /// The path of the request.
    pub path: &'a str,
    /// The body of the request.
    pub body: &'a [u8],
}

/// The answer to a request and the entry it made.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The `result` of the answer's envelope.
    pub result: Value,
    /// The entry to append and sync before the answer is sent, when the request changed something. Its
    /// records are already applied to the state.
    pub entry: Option<Entry>,
    /// The entries after it, which say who is who by now ([`crate::people`]). They are appended with it.
    pub more: Vec<Entry>,
}

impl Outcome {
    /// An answer that changed nothing.
    #[must_use]
    pub fn read(result: Value) -> Self {
        Self {
            result,
            entry: None,
            more: Vec::new(),
        }
    }
}

/// Answers one request, from its path and its body.
///
/// The request is checked in the order the stand-in server checks one: the path, the body's size, that the
/// body is one JSON object, the credential, the creation token, the membership of the team the request
/// names or, for an administration request, that the caller owns it, and then its shape and the rules.
/// Nothing of the body is read beyond its members' names until the credential is known, so a request
/// costs the server its bytes and no more, whoever sent it.
///
/// `now` is the caller's one reading of the clock for this request, and `entropy` the source of every new
/// identifier.
///
/// # Errors
/// The failure to answer with, as BAP/1's section 4.6 and the contract's sections 1 and 3 name it. The
/// state is unchanged.
pub fn answer(
    state: &mut State,
    failures: &mut JoinFailures,
    request: Request<'_>,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    if !Command::known_path(request.path) {
        return Err(Error::no_such_endpoint());
    }
    if request.body.len() > limits::MAX_REQUEST_BYTES {
        return Err(Error::body_too_long());
    }
    let document = Document::parse(request.body)?;
    let principal_ref = request.caller.and_then(|hash| state.principal_of(hash));
    if principal_ref.is_none() && !Command::open_path(request.path) {
        return Err(Error::unknown_credential());
    }
    if Command::creation_path(request.path) && !request.may_create {
        return Err(Error::create_refused());
    }
    if Command::team_scoped_path(request.path) {
        let team_ref = document.named_required_text("team_ref")?;
        member_team(state, &team_ref, principal_ref.unwrap_or_default())?;
    }
    if Command::administration_path(request.path) {
        let team_ref = document.named_required_text("team_ref")?;
        owned_team(state, &team_ref, principal_ref.unwrap_or_default())?;
    }
    if request.app.is_none() && Command::app_path(request.path) {
        return Err(Error::conflict(
            "nobody can sign in to an app of this server: whoever runs it sets that up",
            "app_not_set_up",
        ));
    }
    let command = Command::read(request.path, &document)?;
    let mut outcome = execute(
        state,
        failures,
        request.caller,
        request.may_own,
        &command,
        now,
        entropy,
    )?;
    if let (Some(carries), Command::TeamJoin(asked)) = (request.carries, &command) {
        outcome = as_gateway(
            state,
            asked.join_secret.team_ref(),
            outcome,
            carries,
            now,
            entropy,
        );
    }
    if let Some(app) = request.app {
        access::say_link(&mut outcome.result, app);
        match command {
            Command::BoardOpen(_) => outcome.result["app_url"] = json!(format!("{app}/app/")),
            Command::SessionRegister(_) => {
                outcome.result["server_capabilities"] = json!(capabilities(request.app, request.keeps_files));
            }
            _ => {}
        }
    }
    Ok(outcome)
}

/// Answers one request that was already read. `may_own` is the request's own
/// ([`Request::may_own`]), and only a join and a take-in read it.
///
/// # Errors
/// The failure to answer with. The state is unchanged.
pub fn execute(
    state: &mut State,
    failures: &mut JoinFailures,
    caller: Option<&str>,
    may_own: bool,
    command: &Command,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    match command {
        Command::TeamCreate(request) => team_create(state, caller, request, now, entropy),
        Command::TeamJoin(request) => team_join(state, failures, caller, may_own, request, now, entropy),
        Command::TeamLeave(team_ref) => {
            let left = team_leave(state, caller, team_ref, now)?;
            Ok(without_gateways(state, team_ref, left, now, entropy))
        }
        Command::TeamMembers(team_ref) => team_members(state, caller, team_ref, now),
        Command::TeamRotateSecret(team_ref) => team_rotate_secret(state, caller, team_ref, now, entropy),
        Command::TeamRevokeMember(request) => {
            let revoked = team_revoke_member(state, caller, request, now)?;
            Ok(without_gateways(state, &request.team_ref, revoked, now, entropy))
        }
        Command::TeamTransfer(request) => team_transfer(state, caller, request, now),
        Command::TeamTakeIn(request) => team_take_in(state, failures, caller, may_own, request, now, entropy),
        Command::TeamOpenMove(request) => team_open_move(state, caller, request, now, entropy),
        Command::TeamCloseMove(team_ref) => team_close_move(state, caller, team_ref, now),
        Command::TeamMove(request) => team_move(state, caller, request, now),
        Command::TeamMoved(request) => team_moved(state, caller, request),
        Command::BoardPeople(team_ref) => board_people(state, caller, team_ref, now),
        Command::BoardConfirm(team_ref, request) => {
            board_confirm(state, caller, team_ref, request, now, entropy)
        }
        Command::BoardJoin {
            team_ref,
            into,
            person_id,
        } => board_join(state, caller, team_ref, (into, person_id), now, entropy),
        Command::BoardPart { team_ref, parted } => board_part(state, caller, team_ref, parted, now, entropy),
        Command::BoardOwner { team_ref, asked } => {
            let owner = authenticate(state, caller)?;
            owned_team(state, team_ref, &owner)?;
            owners::set(state, team_ref, &Maker::Installation(owner), asked, now)
        }
        Command::BoardName(team_ref, asked) | Command::BoardDescribe(team_ref, asked) => {
            let by = Maker::Installation(member_of(state, caller, team_ref)?);
            let mut outcome = access::name(state, team_ref, &by, asked, now, entropy)?;
            // Each answers what it is of, and the app, which may ask for both, is told both.
            let other = if asked.name.is_some() { "says" } else { "name" };
            if let Value::Object(result) = &mut outcome.result {
                result.remove(other);
            }
            Ok(outcome)
        }
        Command::BoardOpen(team_ref) => {
            let principal_ref = member_of(state, caller, team_ref)?;
            access::open(state, team_ref, &principal_ref, now, entropy)
        }
        Command::BoardInvite(team_ref, asked) => {
            let maker = Maker::Installation(member_of(state, caller, team_ref)?);
            access::invite(state, team_ref, maker, asked, now, entropy)
        }
        Command::BoardWithdraw {
            team_ref,
            invitation_id,
        } => {
            let maker = Maker::Installation(member_of(state, caller, team_ref)?);
            access::withdraw(state, team_ref, &maker, invitation_id, now)
        }
        Command::BoardRemove { team_ref, person_id } => {
            let maker = Maker::Installation(member_of(state, caller, team_ref)?);
            let removed = access::remove(state, team_ref, &maker, person_id, now)?;
            Ok(without_gateways(state, team_ref, removed, now, entropy))
        }
        Command::SessionRegister(request) => session_register(state, caller, request, now, entropy),
        Command::SessionHeartbeat(request) => session_heartbeat(state, caller, request, now),
        Command::SessionList(request) => session_list(state, caller, request, now),
        Command::SessionClose(session_id) => session_close(state, caller, session_id, now),
        Command::MessageSend(request) => message_send(state, caller, request, now, entropy),
        Command::MessageReceive(request) => message_receive(state, caller, request, now),
        Command::MessageAck(request) => message_ack(state, caller, request, now),
        Command::CredentialRevoke => credential_revoke(state, caller, now),
    }
}

/// Takes in a team that already exists elsewhere, under `team_name`, keeping its join secret.
///
/// A join checks the hash of the whole secret against the team the secret names, so the team is here once
/// one `team.created` record carries the reference inside the secret, the name and that hash. Its members
/// then join with the secret they already have, as they would join a team that was created here. The team
/// is taken in with no member and no principal: nobody here created it, so the record names no creator.
///
/// Taking in a team that is here under the same secret changes nothing and makes no entry; the answer then
/// carries the name the team has. The answer is `team_ref`, `team_name` and `imported`, and neither it nor
/// a refusal holds any part of the secret.
///
/// # Errors
/// `invalid_input` when `join_secret` is not a join secret or `team_name` breaks the rule a created team's
/// name is held to; `conflict` when a team of that reference is here under another join secret. The state is
/// unchanged.
pub fn import_team(
    state: &mut State,
    team_name: &str,
    join_secret: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let join_secret = JoinSecret::parse(join_secret)?;
    check_team_name(team_name)?;
    let team_ref = join_secret.team_ref();
    let join_secret_hash = sha256_hex(join_secret.expose());
    if let Some(team) = state.teams.get(team_ref) {
        if !same(&team.join_secret_hash, &join_secret_hash) {
            return Err(other_join_secret());
        }
        return Ok(Outcome::read(
            json!({"team_ref": team_ref, "team_name": team.team_name, "imported": false}),
        ));
    }
    let created = Event::TeamCreated {
        team_ref: team_ref.to_owned(),
        team_name: team_name.to_owned(),
        join_secret_hash,
        created_by: String::new(),
        taken_in: false,
        began_here: false,
    };
    let entry = commit(state, now, vec![created]);
    Ok(Outcome {
        result: json!({"team_ref": team_ref, "team_name": team_name, "imported": true}),
        entry,
        more: Vec::new(),
    })
}

/// Names the owner of a team, for the server's operator: the principal becomes the team's owner whoever
/// owned it before, and whether or not anyone did.
///
/// It is how a team that was taken in gets the owner its admin should be when someone else joined first,
/// and how a team whose owner lost its credential gets another. The principal must be an active member of
/// the team, as the one a transfer names must be. Naming the principal that already owns the team changes
/// nothing and makes no entry. The answer is `team_ref`, `team_name`, `principal_ref`, the member's
/// `human_label` and `changed`, and `no_owners_any_more`, the names of those who owned the team until now, when there
/// were any: whoever the operator names owns it alone, because the operator is asked where owners are gone or at odds.
///
/// # Errors
/// `not_found` when the server holds no team of that reference; `invalid_input` naming `principal_ref`
/// when the principal is not an active member of the team. The state is unchanged.
pub fn set_owner(
    state: &mut State,
    team_ref: &str,
    principal_ref: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let team = state.teams.get(team_ref).ok_or_else(Error::no_such_team)?;
    if !team.active(principal_ref) {
        return Err(not_an_active_member());
    }
    if people::is_gateways(team, principal_ref) {
        return Err(people::is_a_gateway());
    }
    let changed = team.owner() != Some(principal_ref) || !team.owners.persons.is_empty();
    let were = team.owner_names();
    let mut result = json!({
        "team_ref": team.team_ref,
        "team_name": team.team_name,
        "principal_ref": principal_ref,
        "human_label": team.label(principal_ref),
        "changed": changed,
    });
    let entry = if changed {
        let owned = Event::TeamOwnerChanged {
            team_ref: team_ref.to_owned(),
            principal_ref: principal_ref.to_owned(),
            by: Some(Word::default()),
        };
        commit(state, now, vec![owned])
    } else {
        None
    };
    // They own the team alone from now on: whoever did beside them, or before, is said.
    let are = state.teams[team_ref].owner_names();
    let no_more: Vec<&String> = were.iter().filter(|name| !are.contains(name)).collect();
    if !no_more.is_empty() {
        result["no_owners_any_more"] = json!(no_more);
    }
    Ok(Outcome {
        result,
        entry,
        more: Vec::new(),
    })
}

/// Takes a team back from whoever holds it, for the server's operator.
///
/// The first member to join a team that has no owner owns it, and naming another owner takes an active
/// member. So whoever held a leaked join secret, joined first, rotated the secret and revoked everyone
/// else would leave the operator nothing to name and the team's admin no way in. This is the way back,
/// and it is one entry, so the log holds all of it or none:
///
/// - the team has a new join secret, minted as a rotation mints one, and its count of secrets is one more,
///   and a move of the team that is open is closed, as a rotation closes it;
/// - the record of where the team went, when its owner made one, is cleared: whoever held the team could
///   have recorded a move to a server of their own, and every member that comes back would follow it;
/// - every active membership ends and its open sessions are closed, with nobody spared, while a banned
///   member stays banned and a member that left stays as it was;
/// - the team has no owner, so the first member to join it with the new secret over HTTP owns it, as on a
///   team that was just taken in.
///
/// The answer is `team_ref`, `team_name`, `secret_version`, `join_secret`, `revoked` and
/// `sessions_closed`, and `move_cleared: true` when a record of where the team went was cleared: a team
/// that had none is answered as it always was. Its `join_secret` is the one place the new secret is: the caller writes it to the
/// operator's file and nowhere else.
///
/// # Errors
/// `not_found` when the server holds no team of that reference. The state is unchanged.
pub fn take_back(
    state: &mut State,
    team_ref: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = state.teams.get(team_ref).ok_or_else(Error::no_such_team)?;
    let join_secret = new_join_secret(team, entropy);
    let secret_version = team.secret_version.saturating_add(1);
    // Every version a member can have joined with, and no principal left out.
    let everyone = team.joined_up_to(u32::MAX, "", false);
    let revoked = everyone.len();
    let sessions_closed = team.open_sessions(|member| everyone.contains(member), now);
    let owned = team.has_owner();
    let moving = team.move_ticket.is_some();
    let moved = team.moved_to.is_some();
    let team_name = team.team_name.clone();
    let mut events = vec![Event::TeamSecretRotated {
        team_ref: team_ref.to_owned(),
        join_secret_hash: sha256_hex(&join_secret),
        secret_version,
    }];
    // A team that is taken back opens to its new secret and to nothing else: the ticket of a move could
    // be in the hands that the team is taken from.
    if moving {
        events.push(Event::TeamMoveClosed {
            team_ref: team_ref.to_owned(),
            by_owner: false,
        });
    }
    // And it says nothing of a move from now on: the record of where the team went is its owner's word,
    // and the owner is who the team is taken from.
    if moved {
        events.push(Event::TeamMoveCleared {
            team_ref: team_ref.to_owned(),
        });
    }
    // Whom a member let in to the app may be there still when every member has left.
    if revoked > 0 || team.sweeps_access(u32::MAX, "", false) {
        events.push(Event::MembersRevokedByVersion {
            team_ref: team_ref.to_owned(),
            max_version: u32::MAX,
            except: String::new(),
            owners_stay: false,
        });
    }
    if owned {
        events.push(Event::TeamOwnerChanged {
            team_ref: team_ref.to_owned(),
            principal_ref: String::new(),
            by: None,
        });
    }
    let entry = commit(state, now, events);
    let mut result = json!({
        "team_ref": team_ref,
        "team_name": team_name,
        "secret_version": secret_version,
        "join_secret": join_secret,
        "revoked": revoked,
        "sessions_closed": sessions_closed,
    });
    if moved {
        result["move_cleared"] = json!(true);
    }
    Ok(Outcome {
        result,
        entry,
        more: Vec::new(),
    })
}

/// Removes a team from the server, for the server's operator, with everything the server holds of it.
///
/// A team's reference is public: every committed team file carries it. So on a server that asks for no
/// creation token, anyone can take in a team under a reference that is not theirs, with a join secret of
/// their own invention, and the team whose reference it is then finds it taken: its own take-in is
/// refused as a `conflict`. Taking that team back would not help, because it gives the team a new secret,
/// and the team whose reference it is comes in under the secret its members hold. The server cannot tell
/// which of the two is the team: it cannot ask the backend the team lives on. Its operator can, and this
/// is the operator's way to free the reference. It is one entry of one record, so the log holds all of it
/// or none:
///
/// - the team is gone, with everything the state held of it: its name, the hash of its join secret, its
///   owner, every membership it ever had, active, left, revoked or banned, every session with the
///   messages it held, the ticket of its move, the record of where it went and the retry key it kept;
/// - the reference is free: a take-in under it is answered as on a server that never held the team, and
///   whoever takes it in owns it;
/// - the principals that were its members stay, with their credentials. They are the server's and not the
///   team's: a principal may be a member of other teams, and those are untouched. A principal that is a
///   member of nothing any more is answered what any caller is answered about a team that does not
///   exist.
///
/// Nothing brings the team back. The answer is `team_ref`, `team_name` and `members`, the number of its
/// active members, which is what its roster showed; `owner`, the owner's principal, and `owner_label`, the
/// label the roster showed for it, when the team had an owner; and `move_recorded: true` when a record of
/// where the team went was removed with it.
///
/// # Errors
/// `not_found` when the server holds no team of that reference. The state is unchanged.
pub fn remove_team(state: &mut State, team_ref: &str, now: Timestamp) -> Result<Outcome, Error> {
    let team = state.teams.get(team_ref).ok_or_else(Error::no_such_team)?;
    let members = team.members.values().filter(|member| member.active).count();
    let mut result = json!({
        "team_ref": team.team_ref,
        "team_name": team.team_name,
        "members": members,
    });
    if let Some(owner) = team.owner() {
        result["owner"] = json!(owner);
        result["owner_label"] = json!(team.label(owner));
    }
    if team.has_owner() && team.only_owner().is_none() {
        result["owners"] = json!(team.owner_names());
    }
    if team.moved_to.is_some() {
        result["move_recorded"] = json!(true);
    }
    let removed = Event::TeamRemoved {
        team_ref: team_ref.to_owned(),
    };
    let entry = commit(state, now, vec![removed]);
    Ok(Outcome {
        result,
        entry,
        more: Vec::new(),
    })
}

/// How many days a move ticket admits for when the request, or the operator, names no number.
pub const MOVE_TICKET_DEFAULT_DAYS: u32 = 30;

/// The most days a move ticket admits for.
pub const MOVE_TICKET_MAX_DAYS: u32 = 365;

/// Opens the move of a team's members from another backend, for the server's operator. The team's owner
/// opens one by request, which is answered by this after the owner is checked.
///
/// A team that was taken in keeps its join secret, and no member's machine keeps that secret: a member
/// that is to follow the team here with no command of its own needs something else to join with. That is
/// the move ticket, a second join secret of the team for `days` days. It is minted as a join secret is, so
/// a join carries it as it carries the secret, and the server keeps its hash and its end. A join it lets
/// in is a join in everything but one: it never makes the team's owner, so the team's admin owns the team
/// before a ticket is handed out, by taking the team in or by joining with the secret itself, first.
///
/// A team has one move at most. Opening one for a team that has one, ended or not, puts the new ticket
/// in its place, and the ticket before it admits nobody from then on: it is how a ticket whose file was
/// lost is replaced. The answer is `team_ref`, `team_name`, `ticket`, `ends_at` and `replaced`. Its
/// `ticket` is the one place the ticket is: the caller writes it to the operator's file and nowhere else.
///
/// # Errors
/// `not_found` when the server holds no team of that reference; `invalid_input` when `days` is not from
/// one to [`MOVE_TICKET_MAX_DAYS`]. The state is unchanged.
pub fn open_move(
    state: &mut State,
    team_ref: &str,
    days: u32,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    open_a_move(state, team_ref, days, false, now, entropy)
}

/// Opens a team's move. `by_owner` says whose it is: the request of the team's owner, which the record
/// then says, or the operator's command.
fn open_a_move(
    state: &mut State,
    team_ref: &str,
    days: u32,
    by_owner: bool,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = state.teams.get(team_ref).ok_or_else(Error::no_such_team)?;
    if !(1..=MOVE_TICKET_MAX_DAYS).contains(&days) {
        return Err(Error::out_of_range(
            "ticket_days",
            1,
            i64::from(MOVE_TICKET_MAX_DAYS),
        ));
    }
    let ticket = new_join_secret(team, entropy);
    // The end is a whole second, so that the time the operator is told is the time the record holds.
    let ends_at = now.plus_seconds(i64::from(days) * 86_400);
    let ends_at = Timestamp(ends_at.0 - ends_at.0.rem_euclid(1_000_000_000));
    let replaced = team.move_ticket.is_some();
    let team_name = team.team_name.clone();
    let opened = Event::TeamMoveOpened {
        team_ref: team_ref.to_owned(),
        ticket_hash: sha256_hex(&ticket),
        ends_at,
        by_owner,
    };
    let entry = commit(state, now, vec![opened]);
    Ok(Outcome {
        result: json!({
            "team_ref": team_ref,
            "team_name": team_name,
            "ticket": ticket,
            "ends_at": ends_at.rfc3339(),
            "replaced": replaced,
        }),
        entry,
        more: Vec::new(),
    })
}

/// Closes the move of a team, for the server's operator, and for the team's owner by request once the
/// owner is checked: its ticket admits nobody from now on, whether or not it had ended. Every member that
/// came in with it stays a member.
///
/// A team with no move is left as it is and makes no entry. The answer is `team_ref`, `team_name` and
/// `closed`.
///
/// # Errors
/// `not_found` when the server holds no team of that reference. The state is unchanged.
pub fn close_move(state: &mut State, team_ref: &str, now: Timestamp) -> Result<Outcome, Error> {
    close_a_move(state, team_ref, false, now)
}

/// Closes a team's move. `by_owner` says whose it is, as for [`open_a_move`].
fn close_a_move(state: &mut State, team_ref: &str, by_owner: bool, now: Timestamp) -> Result<Outcome, Error> {
    let team = state.teams.get(team_ref).ok_or_else(Error::no_such_team)?;
    let closed = team.move_ticket.is_some();
    let result = json!({"team_ref": team.team_ref, "team_name": team.team_name, "closed": closed});
    let entry = if closed {
        let closed = Event::TeamMoveClosed {
            team_ref: team_ref.to_owned(),
            by_owner,
        };
        commit(state, now, vec![closed])
    } else {
        None
    };
    Ok(Outcome {
        result,
        entry,
        more: Vec::new(),
    })
}

/// Whether `presented`, the SHA-256 of what a join carried, is the hash of the team's move ticket, and the
/// ticket has not ended at `now`.
///
/// The hashes are compared whether or not the ticket has ended, so a ticket past its end costs what one
/// that admits costs, and is told what any wrong secret is told.
fn ticket_admits(team: &Team, presented: &str, now: Timestamp) -> bool {
    team.move_ticket
        .as_ref()
        .is_some_and(|ticket| same(&ticket.hash, presented) & (now < ticket.ends_at))
}

/// A new join secret for a team that has one already: minted as a created team's is, around the reference
/// the team has. The reference is what a member's files and the team file key by, and it never changes.
fn new_join_secret(team: &Team, entropy: &mut dyn Entropy) -> String {
    format!("{JOIN_SECRET_PREFIX}{}.{}", team.team_ref, new_ref(entropy))
}

/// The refusal of a team that is to be taken in while the server holds a team of its reference under
/// another join secret. The operator's command and the request are told the same, and nothing of either
/// secret is in it.
fn other_join_secret() -> Error {
    Error::conflict(
        "a team of that reference is here under another join secret",
        "other_join_secret",
    )
}

/// The refusal of a principal that is to own a team and is not an active member of it. It is one answer
/// for a membership that was revoked and for a principal the team never had (BAP/1 4.4.10).
fn not_an_active_member() -> Error {
    Error::refused_value("principal_ref", "an active member of this team")
}

/// Makes the records of one request, applies them, and numbers them as the log's next entry.
fn commit(state: &mut State, now: Timestamp, events: Vec<Event>) -> Option<Entry> {
    if events.is_empty() {
        return None;
    }
    let records: Vec<Record> = events.into_iter().map(|event| Record::new(now, event)).collect();
    Some(state.enter(records))
}

/// The principal a request acts for: the one its credential names.
fn authenticate(state: &State, caller: Option<&str>) -> Result<String, Error> {
    caller
        .and_then(|hash| state.principal_of(hash))
        .map(str::to_owned)
        .ok_or_else(Error::unknown_credential)
}

/// The principal a create or a join acts for: the one a known credential names, else a new one whose
/// credential rides the result (the contract's section 3).
fn principal_or_new(
    state: &State,
    caller: Option<&str>,
    entropy: &mut dyn Entropy,
    events: &mut Vec<Event>,
) -> (String, Option<String>) {
    if let Some(principal_ref) = caller.and_then(|hash| state.principal_of(hash)) {
        return (principal_ref.to_owned(), None);
    }
    let principal_ref = new_ref(entropy);
    let credential = new_credential(entropy);
    events.push(Event::CredentialIssued {
        principal_ref: principal_ref.clone(),
        credential_hash: sha256_hex(&credential),
    });
    (principal_ref, Some(credential))
}

/// The principal a take-in made, when a request is that take-in made again (the contract's section 3b):
/// it carries the join secret the team has now, and the key whose hash the team keeps.
///
/// The ticket of a move is not the team's join secret and repeats nothing. A team keeps no key once its
/// owner has made a request of its own, with its credential, that left a record, nor once its secret was
/// rotated ([`State::apply`]): the same request is then the join of a new principal. The secret and the
/// key are both compared whatever the first says. A request with no key, and a team that keeps none, is
/// no repeat.
fn repeated_take_in(team: &Team, join_secret: &JoinSecret, key_hash: Option<&str>) -> Option<String> {
    let kept = team.take_in_retry.as_ref()?;
    let key_hash = key_hash?;
    let by_secret = same(&team.join_secret_hash, &sha256_hex(join_secret.expose()));
    let by_key = same(&kept.key_hash, key_hash);
    (by_secret & by_key).then(|| kept.principal_ref.clone())
}

/// A new credential for a principal the server has, in the place of every credential that names it: the
/// records that make those unknown, then the record that issues the new one. The answer that carried the
/// old credential was lost, so nobody holds it; whoever does holds nothing from this entry on.
fn reissue_credential(
    state: &State,
    principal_ref: &str,
    entropy: &mut dyn Entropy,
    events: &mut Vec<Event>,
) -> String {
    events.extend(
        state
            .credentials
            .iter()
            .filter(|(_, named)| named.as_str() == principal_ref)
            .map(|(credential_hash, _)| Event::CredentialRevoked {
                credential_hash: credential_hash.clone(),
            }),
    );
    let credential = new_credential(entropy);
    events.push(Event::CredentialIssued {
        principal_ref: principal_ref.to_owned(),
        credential_hash: sha256_hex(&credential),
    });
    credential
}

/// The team a request names, when the caller is an active member of it. The refusal is one answer for a
/// team that does not exist, a membership that never was and one that was revoked (BAP/1 4.5.7).
fn member_team<'a>(state: &'a State, team_ref: &str, principal_ref: &str) -> Result<&'a Team, Error> {
    state
        .teams
        .get(team_ref)
        .filter(|team| team.active(principal_ref))
        .ok_or_else(Error::not_member)
}

/// The caller, when it is an active member of that team.
fn member_of(state: &State, caller: Option<&str>, team_ref: &str) -> Result<String, Error> {
    let principal_ref = authenticate(state, caller)?;
    member_team(state, team_ref, &principal_ref)?;
    Ok(principal_ref)
}

/// Adds to an answer whom the act let out of the board's app, when it let anyone out.
fn say_let_out(result: &mut Value, state: &State, team_ref: &str, before: &[LetIn]) {
    let out = state.teams.get(team_ref).map(|team| team.let_out(before));
    if let Some(out) = out.filter(|out| !out.is_empty()) {
        result["let_out"] = json!(out);
    }
}

/// The team an administration request names, when the caller is its owner and an active member of it.
///
/// The refusal is the one answer [`member_team`] gives, for a team that does not exist, a caller that is
/// not an active member, an active member that is not the owner, an owner that left, and a team that was
/// taken in and has no owner yet: nothing in it says whether the team exists or who owns it (the
/// contract's section 3a).
fn owned_team<'a>(state: &'a State, team_ref: &str, principal_ref: &str) -> Result<&'a Team, Error> {
    member_team(state, team_ref, principal_ref)
        .ok()
        .filter(|team| team.is_owner_installation(principal_ref))
        .ok_or_else(Error::not_member)
}

/// The session a request names, when the caller owns it and is still an active member of its team.
///
/// The owner of a session whose membership has ended is `unauthorized`: that is what ends a running watch
/// of a member who left (the contract's section 4). For any other id, an unknown one, a foreign team's and
/// a not-owned one alike, a caller that is an active member of some team is told the uniform `not_found`
/// (BAP/1 4.5.6, 4.5.7), and a caller that is a member of none is told `unauthorized`, as it is told for
/// everything else: the reference refuses a caller with no team before it looks at the id.
fn owned_session<'a>(
    state: &'a State,
    principal_ref: &str,
    session_id: &str,
    now: Timestamp,
) -> Result<(&'a Team, &'a Session), Error> {
    let owned = state
        .session(session_id)
        .filter(|(_, session)| session.principal_ref == principal_ref && session.retained(now));
    match owned {
        Some((team, session)) if team.active(principal_ref) => Ok((team, session)),
        Some(_) => Err(Error::not_member()),
        None if state.teams.values().any(|team| team.active(principal_ref)) => Err(Error::not_found()),
        None => Err(Error::not_member()),
    }
}

fn with_credential(mut result: Map<String, Value>, credential: Option<String>) -> Value {
    if let Some(credential) = credential {
        result.insert("credential".into(), json!(credential));
    }
    Value::Object(result)
}

/// Whether the caller may put one more team on the server at `now`, by creating it or by taking it in.
///
/// A principal the server knows adds a bounded number of teams in an hour. A caller with no credential it
/// knows is a new principal, which has added none: what holds a stranger is a limit by address, and that
/// is the proxy's in front of the server.
///
/// # Errors
/// `rate_limited` with the reason `team_create` for a principal that has added as many as it may.
fn may_add_a_team(state: &State, caller: Option<&str>, now: Timestamp) -> Result<(), Error> {
    let Some(principal) = caller
        .and_then(|hash| state.principal_of(hash))
        .and_then(|principal_ref| state.principals.get(principal_ref))
    else {
        return Ok(());
    };
    within_budget(
        principal.teams_created_at.iter(),
        now,
        limits::PRINCIPAL_RATE_WINDOW_SECONDS,
        limits::TEAMS_CREATED_PER_HOUR,
        "team_create",
    )
}

fn team_create(
    state: &mut State,
    caller: Option<&str>,
    request: &TeamCreate,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    may_add_a_team(state, caller, now)?;
    let mut events = Vec::new();
    let (principal_ref, credential) = principal_or_new(state, caller, entropy, &mut events);
    let team_ref = new_ref(entropy);
    let join_secret = format!("{JOIN_SECRET_PREFIX}{team_ref}.{}", new_ref(entropy));
    events.push(Event::TeamCreated {
        team_ref: team_ref.clone(),
        team_name: request.team_name.clone(),
        join_secret_hash: sha256_hex(&join_secret),
        created_by: principal_ref.clone(),
        taken_in: false,
        began_here: true,
    });
    events.push(Event::MemberJoined {
        team_ref: team_ref.clone(),
        principal_ref: principal_ref.clone(),
        human_label: request.human_label.clone(),
        by_move_ticket: false,
        retry_key_hash: String::new(),
    });
    let entry = commit(state, now, events);
    let mut result = Map::new();
    result.insert("team_ref".into(), json!(team_ref));
    result.insert("team_name".into(), json!(request.team_name));
    result.insert("join_secret".into(), json!(join_secret));
    result.insert("principal_ref".into(), json!(principal_ref));
    Ok(Outcome {
        result: with_credential(result, credential),
        entry,
        more: Vec::new(),
    })
}

fn team_join(
    state: &mut State,
    failures: &mut JoinFailures,
    caller: Option<&str>,
    may_own: bool,
    request: &TeamJoin,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let joiner = Joiner {
        caller,
        may_own,
        repeats: None,
        key_hash: None,
    };
    join(state, failures, joiner, request, now, entropy)
}

/// Who asks for a join, and what a take-in adds to the join it is answered as when the server holds the
/// team (the contract's section 3b). A `/v1/team/join` adds neither of the last two.
struct Joiner<'a> {
    /// The SHA-256 of the credential the request presented, when it presented one.
    caller: Option<&'a str>,
    /// Whether the join may make its caller the owner of a team that has none ([`Request::may_own`]).
    may_own: bool,
    /// The principal a take-in with a retry key made, when this request is that take-in made again
    /// ([`repeated_take_in`]): the join is that principal's, and it is given a new credential in the
    /// place of every one that names it.
    repeats: Option<String>,
    /// The SHA-256 of the retry key this request carries, when it carries one: kept with the member's
    /// record when the join makes a principal and makes it the team's owner.
    key_hash: Option<String>,
}

/// A join, and the join a take-in of a team that is here is answered as.
fn join(
    state: &mut State,
    failures: &mut JoinFailures,
    joiner: Joiner<'_>,
    request: &TeamJoin,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let Joiner {
        caller,
        may_own,
        repeats,
        key_hash,
    } = joiner;
    // The principal the credential names, when the server knows the credential.
    let known = caller
        .and_then(|hash| state.principal_of(hash))
        .map(str::to_owned);
    // The joins a principal fails are bounded: after as many as it may fail in the window, its next is
    // refused here, before the secret is looked at, the right one included. What is counted is a member's
    // join by a principal the server knows. A caller with no credential it knows has no principal until its
    // join succeeds, and a take-in made again is such a caller: its secret and its key were both right
    // before it was known for who it is. And a gateway's join, which is made inside the server and is the
    // one that may not own, is not counted: a gateway that was put out tries again each minute with the
    // file its operator keeps, and is let in the minute that file is right.
    let counted = may_own.then(|| known.clone()).flatten();
    if let Some(principal_ref) = &counted {
        failures.admit(principal_ref, now)?;
    }
    // The principal the join is for, when it is one the server has: the credential's, or the one a
    // take-in made, for that take-in made again.
    let repeated = repeats.is_some();
    let acting = repeats.or(known);
    // The hash is taken before the team is looked up, so a wrong secret and an unknown team cost the same.
    // A secret the team had before a rotation is a wrong secret: only the hash of the one it has is kept.
    let presented = sha256_hex(request.join_secret.expose());
    // A team opens to its join secret, and while it is moving here from another backend to its move
    // ticket, until the ticket ends. What was presented is held against both, whichever it is, and a
    // ticket that has ended, one whose move was closed, one that another took the place of and one of
    // another team are each a wrong secret, with the answer a wrong secret has.
    let admitted = state.teams.get(request.join_secret.team_ref()).and_then(|team| {
        let by_secret = same(&team.join_secret_hash, &presented);
        let by_ticket = ticket_admits(team, &presented, now);
        (by_secret | by_ticket).then_some((team, !by_secret))
    });
    let Some((team, by_move_ticket)) = admitted else {
        return Err(failures.rejected(counted.as_deref(), now));
    };
    // A banned principal is told what a wrong secret is told, although its secret is right, and nothing
    // is made for it, a credential in the place of a lost one included. A caller with no credential the
    // server knows is a new principal, which nobody banned: the ban is on the principal, and the secret
    // is what keeps a stranger out.
    let banned = acting
        .as_ref()
        .and_then(|principal_ref| team.members.get(principal_ref))
        .is_some_and(|member| member.banned);
    if banned {
        return Err(failures.rejected(counted.as_deref(), now));
    }
    // The join is let in, and what its principal failed before it is forgotten.
    if let Some(principal_ref) = &counted {
        failures.succeeded(principal_ref);
    }
    let (team_ref, team_name) = (team.team_ref.clone(), team.team_name.clone());
    // A team that was taken in has no owner, because nobody here created it. The first member whose join
    // may own it does, in the entry that makes it a member: there is no moment at which the team has that
    // member and still no owner. A join by the move ticket never owns, as a gateway's never does: the
    // ticket is read by every member of the team on the backend it leaves, and the team's admin joins
    // with the secret itself.
    let owns = !team.has_owner() && may_own && !by_move_ticket;
    let mut events = Vec::new();
    let (principal_ref, credential, made) = match acting {
        // The take-in made again: the credential its lost answer carried admits nobody from this entry
        // on, and the new one is in this answer.
        Some(principal_ref) if repeated => {
            let credential = reissue_credential(state, &principal_ref, entropy, &mut events);
            (principal_ref, Some(credential), false)
        }
        Some(principal_ref) => (principal_ref, None, false),
        None => {
            let (principal_ref, credential) = principal_or_new(state, None, entropy, &mut events);
            (principal_ref, credential, true)
        }
    };
    let rejoined = state.teams[&team_ref].members.contains_key(&principal_ref);
    // The key of a take-in is kept where the request made a principal and made it the team's owner: that
    // is the owner whose credential nobody holds when the answer is lost. The take-in made again keeps
    // it once more: its entry makes the credential before it unknown, which ends a key, and its own
    // answer may be lost as the first was. Any other join keeps none, so no later take-in can put
    // another key in the place of the owner's, and the join of a caller the server knows, which carries
    // none, ends the key a team keeps for that caller.
    let retry_key_hash = key_hash
        .filter(|_| (made && owns) || repeated)
        .unwrap_or_default();
    events.push(Event::MemberJoined {
        team_ref: team_ref.clone(),
        principal_ref: principal_ref.clone(),
        human_label: request.human_label.clone(),
        by_move_ticket,
        retry_key_hash,
    });
    if owns {
        events.push(Event::TeamOwnerChanged {
            team_ref: team_ref.clone(),
            principal_ref: principal_ref.clone(),
            by: None,
        });
    }
    let label = request.human_label.clone();
    let relabelled = !label.is_empty() && label != state.teams[&team_ref].label(&principal_ref);
    let entry = commit(state, now, events);
    // A gateway is nobody whom its label could make: the server says which one it is, right after it joined.
    let more = if may_own {
        arrive(state, &team_ref, &principal_ref, relabelled, now, entropy)
    } else {
        Vec::new()
    };
    let mut result = Map::new();
    result.insert("team_ref".into(), json!(team_ref));
    result.insert("team_name".into(), json!(team_name));
    result.insert("principal_ref".into(), json!(principal_ref));
    result.insert("rejoined".into(), json!(rejoined));
    Ok(Outcome {
        result: with_credential(result, credential),
        entry,
        more,
    })
}

/// `/v1/team/take-in`: a team that exists on another backend is taken in for the caller, who presents the
/// join secret it has there (the contract's section 3b).
///
/// A server that does not hold the team takes it in as [`import_team`] does, under the reference inside
/// the secret and with the secret's hash, and in the same entry the caller becomes a member and the
/// team's owner. Nobody here can check who administered the team on the backend it leaves, so the rule
/// is the one a creation has: whoever puts the team on the server owns it there. A caller that may not
/// own, a gateway, takes the team in with no owner, as the operator does.
///
/// A server that holds the team is asked for a join, and answers it by the rules a join has: the join
/// secret and an open move ticket admit, a team with no owner is owned by the first caller whose join may
/// own, and a failed one is counted against the principal as a failed join is. What a join refuses for
/// its secret is told here as a `conflict`, because the reference is taken: the server holds a team of it
/// under another join secret. A principal the team banned reads the same.
///
/// The answer is `team_ref`, `team_name`, `principal_ref`, `taken_in` and `owner`, with the credential of
/// a principal that is new. It is safe to repeat: the second request finds the team here and is a join.
///
/// A request that carried a retry key, made a principal and made it the team's owner, by taking the team
/// in or by the join of a team that had no owner, is one its client can make again when the answer was
/// lost: the hash of the key is kept with the record that makes the member. The same request again, with
/// the team's join secret, that key and no credential the server knows, is the join of that principal and
/// not of a new one, and its answer carries a new credential, in the place of every credential that named
/// the principal ([`repeated_take_in`]). It can be made again as often as its answer is lost, and no
/// longer than that: the first record that principal's own request makes ends the key. A wrong key, no
/// key and a key that has ended are the join of a new principal, as before, and nothing in the answer
/// says whether the team keeps a key.
fn team_take_in(
    state: &mut State,
    failures: &mut JoinFailures,
    caller: Option<&str>,
    may_own: bool,
    request: &TeamTakeIn,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team_ref = request.join_secret.team_ref().to_owned();
    // The key is hashed before the team is looked at, whether or not the team keeps one.
    let key_hash = request.retry_key.as_ref().map(|key| sha256_hex(key.expose()));
    if let Some(team) = state.teams.get(&team_ref) {
        let join_request = TeamJoin {
            join_secret: request.join_secret.clone(),
            human_label: request.human_label.clone(),
        };
        // A caller the server knows is the principal its credential names, whatever key it carries.
        let known = caller.is_some_and(|hash| state.principal_of(hash).is_some());
        let repeats = if known {
            None
        } else {
            repeated_take_in(team, &request.join_secret, key_hash.as_deref())
        };
        let joiner = Joiner {
            caller,
            may_own,
            repeats,
            key_hash,
        };
        let rejected = Error::secret_rejected();
        let joined = join(state, failures, joiner, &join_request, now, entropy).map_err(|refused| {
            if refused == rejected {
                other_join_secret()
            } else {
                refused
            }
        })?;
        let Value::Object(mut result) = joined.result else {
            return Err(Error::internal("a join answered no result"));
        };
        // The answer says what a take-in is asked: whether the team was taken in now, and whether the
        // caller owns it. Whether the membership was there before is the join's own to say.
        result.remove("rejoined");
        let owner = result
            .get("principal_ref")
            .and_then(Value::as_str)
            .is_some_and(|principal_ref| state.teams[&team_ref].is_owner_installation(principal_ref));
        result.insert("taken_in".into(), json!(false));
        result.insert("owner".into(), json!(owner));
        return Ok(Outcome {
            result: Value::Object(result),
            entry: joined.entry,
            more: joined.more,
        });
    }
    // A team that is taken in is one more team on the server, and counts against the principal that
    // takes it in as one it created does.
    may_add_a_team(state, caller, now)?;
    let mut events = Vec::new();
    let (principal_ref, credential) = principal_or_new(state, caller, entropy, &mut events);
    events.push(Event::TeamCreated {
        team_ref: team_ref.clone(),
        team_name: request.team_name.clone(),
        join_secret_hash: sha256_hex(request.join_secret.expose()),
        // The team has its owner in the record that makes it: there is no moment at which it is here
        // and anyone else could take that place by joining first.
        created_by: if may_own {
            principal_ref.clone()
        } else {
            String::new()
        },
        taken_in: true,
        began_here: false,
    });
    events.push(Event::MemberJoined {
        team_ref: team_ref.clone(),
        principal_ref: principal_ref.clone(),
        human_label: request.human_label.clone(),
        by_move_ticket: false,
        // The key is kept where the request made the owner and the owner's credential: a caller the
        // server knew holds its credential still, and a caller that may not own made no owner.
        retry_key_hash: key_hash
            .filter(|_| may_own && credential.is_some())
            .unwrap_or_default(),
    });
    let entry = commit(state, now, events);
    let mut result = Map::new();
    result.insert("team_ref".into(), json!(team_ref));
    result.insert("team_name".into(), json!(request.team_name));
    result.insert("principal_ref".into(), json!(principal_ref));
    result.insert("taken_in".into(), json!(true));
    result.insert("owner".into(), json!(may_own));
    Ok(Outcome {
        result: with_credential(result, credential),
        entry,
        more: Vec::new(),
    })
}

/// `/v1/team/open-move`: the team's owner opens the move of the team's members, as the operator's
/// [`open_move`] does and with its answer. The answer's `ticket` is the one place the ticket is.
fn team_open_move(
    state: &mut State,
    caller: Option<&str>,
    request: &TeamOpenMove,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    owned_team(state, &request.team_ref, &principal_ref)?;
    open_a_move(state, &request.team_ref, request.ticket_days, true, now, entropy)
}

/// `/v1/team/close-move`: the team's owner closes the move of the team, as the operator's [`close_move`]
/// does and with its answer.
fn team_close_move(
    state: &mut State,
    caller: Option<&str>,
    team_ref: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    owned_team(state, team_ref, &principal_ref)?;
    close_a_move(state, team_ref, true, now)
}

/// What `/v1/team/move` and `/v1/team/moved` answer for a team: BAP/1 4.4.10's result, `team_ref` and
/// `moved`, and for a recorded move where the team went and when that was recorded. `certificate` is there
/// when the record has one. The ticket is in the answer only when `with_ticket` says so.
fn moved_result(team: &Team, with_ticket: bool) -> Value {
    let mut result = Map::new();
    result.insert("team_ref".into(), json!(team.team_ref));
    result.insert("moved".into(), json!(team.moved_to.is_some()));
    if let Some(moved) = &team.moved_to {
        result.insert("adapter".into(), json!(moved.adapter));
        result.insert("url".into(), json!(moved.url));
        if !moved.certificate.is_empty() {
            result.insert("certificate".into(), json!(moved.certificate));
        }
        result.insert("recorded_at".into(), json!(moved.recorded_at.rfc3339()));
        if with_ticket {
            result.insert("ticket".into(), json!(moved.ticket.expose()));
        }
    }
    Value::Object(result)
}

/// `/v1/team/move`: the team's owner records on this server where the team went, with the move ticket
/// the backend it went to made, or clears that record (the contract's section 3c; BAP/1 4.4.10).
///
/// A second record takes the place of the first. Clearing a team that has no record changes nothing and
/// makes no entry. Neither changes anything else of the team: nobody is put out and nothing is refused
/// from then on, so a member that has not followed yet still reaches the team here, and reads the record.
/// The answer never carries the ticket.
fn team_move(
    state: &mut State,
    caller: Option<&str>,
    request: &TeamMove,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let (team_ref, event) = match request {
        TeamMove::Clear { team_ref } => {
            let team = owned_team(state, team_ref, &principal_ref)?;
            let cleared = team.moved_to.is_some().then(|| Event::TeamMoveCleared {
                team_ref: team_ref.clone(),
            });
            (team_ref, cleared)
        }
        TeamMove::Record {
            team_ref,
            adapter,
            url,
            certificate,
            ticket,
        } => {
            owned_team(state, team_ref, &principal_ref)?;
            let recorded = Event::TeamMoveRecorded {
                team_ref: team_ref.clone(),
                adapter: adapter.clone(),
                url: url.clone(),
                certificate: certificate.clone(),
                ticket: KeptTicket::new(ticket.expose()),
            };
            (team_ref, Some(recorded))
        }
    };
    let entry = commit(state, now, event.into_iter().collect());
    let team = state.teams.get(team_ref).ok_or_else(Error::not_member)?;
    Ok(Outcome {
        result: moved_result(team, false),
        entry,
        more: Vec::new(),
    })
}

/// `/v1/team/moved`: an active member reads whether the team's owner recorded here that the team went to
/// another backend, and where (the contract's section 3c; BAP/1 4.4.10). The answer carries the ticket
/// only when the request asks for it: the member's adapter asks when it has a file to write it to.
fn team_moved(state: &State, caller: Option<&str>, request: &TeamMoved) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let team = member_team(state, &request.team_ref, &principal_ref)?;
    Ok(Outcome::read(moved_result(team, request.with_ticket)))
}

/// Says of a gateway that joined that it is one, in the entry of the join: there is no moment at which it is a member and may be anybody.
fn as_gateway(
    state: &mut State,
    team_ref: &str,
    mut outcome: Outcome,
    carries: people::Carries,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Outcome {
    let principal_ref = outcome.result["principal_ref"].as_str().unwrap_or_default();
    let said = people::Gateways {
        running: BTreeMap::from([(principal_ref.to_owned(), carries)]),
        ..people::Gateways::default()
    };
    let team = state.teams.get(team_ref);
    let events = team.map(|team| people::gateways(team, &said, now, entropy));
    let events = events.unwrap_or_default();
    match &mut outcome.entry {
        Some(entry) => outcome.more.extend(board::go_on(state, entry, events, now)),
        None => outcome.more.extend(pack(state, events, now)),
    }
    outcome
}

/// Says of a gateway that was put out of the team that it is there no more.
fn without_gateways(
    state: &mut State,
    team_ref: &str,
    mut outcome: Outcome,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Outcome {
    if outcome.entry.is_some() {
        let over = access::gateways(state, team_ref, &people::Gateways::default(), now, entropy);
        outcome.more.extend(over.entry.into_iter().chain(over.more));
    }
    outcome
}

fn team_leave(
    state: &mut State,
    caller: Option<&str>,
    team_ref: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    // Leaving a team the caller is not an active member of is the success it always is, and changes
    // nothing (BAP/1 4.4.10: idempotent).
    let entry = if state
        .teams
        .get(team_ref)
        .is_some_and(|team| team.active(&principal_ref))
    {
        let left = Event::MemberLeft {
            team_ref: team_ref.to_owned(),
            principal_ref: principal_ref.clone(),
        };
        commit(state, now, vec![left])
    } else {
        None
    };
    Ok(Outcome {
        result: json!({"team_ref": team_ref, "principal_ref": principal_ref, "left": true}),
        entry,
        more: Vec::new(),
    })
}

fn team_members(
    state: &State,
    caller: Option<&str>,
    team_ref: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let team = member_team(state, team_ref, &principal_ref)?;
    // The last time any of a member's sessions was seen, in any state, and how many of them are not offline:
    // one pass over the team's sessions, whatever the team's size.
    let mut seen: BTreeMap<&str, (Timestamp, usize)> = BTreeMap::new();
    for session in team.sessions.values().filter(|session| session.retained(now)) {
        let of_member = seen
            .entry(session.principal_ref.as_str())
            .or_insert((session.last_seen_at, 0));
        of_member.0 = of_member.0.max(session.last_seen_at);
        of_member.1 += usize::from(!session.offline(now));
    }
    let members: Vec<Value> = team
        .members
        .iter()
        .filter(|(_, member)| member.active)
        .map(|(member_ref, member)| {
            let of_member = seen.get(member_ref.as_str());
            let mut entry = Map::new();
            entry.insert("principal_ref".into(), json!(member_ref));
            if !member.human_label.is_empty() {
                entry.insert("human_label".into(), json!(member.human_label));
            }
            entry.insert("status".into(), json!("active"));
            entry.insert("joined_at".into(), json!(member.joined_at.rfc3339()));
            entry.insert(
                "joined_secret_version".into(),
                json!(member.joined_secret_version),
            );
            entry.insert(
                "last_seen_at".into(),
                json!(of_member.map(|(last_seen, _)| last_seen.rfc3339())),
            );
            entry.insert(
                "session_count".into(),
                json!(of_member.map_or(0, |(_, count)| *count)),
            );
            Value::Object(entry)
        })
        .collect();
    Ok(Outcome::read(json!({
        "team_ref": team.team_ref,
        "team_name": team.team_name,
        "server_time": now.rfc3339(),
        "members": members,
    })))
}

fn team_rotate_secret(
    state: &mut State,
    caller: Option<&str>,
    team_ref: &str,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let team = owned_team(state, team_ref, &principal_ref)?;
    let join_secret = new_join_secret(team, entropy);
    let secret_version = team.secret_version.saturating_add(1);
    let team_name = team.team_name.clone();
    let moving = team.move_ticket.is_some();
    // No member is touched: the version a member joined with is read only by a revocation that names it.
    let mut events = vec![Event::TeamSecretRotated {
        team_ref: team_ref.to_owned(),
        join_secret_hash: sha256_hex(&join_secret),
        secret_version,
    }];
    // A rotation is how an owner ends everything that let anyone in before it, and a move ticket is one
    // of those things: the move is closed in the rotation's own entry. The operator opens another when
    // the move is to go on.
    if moving {
        events.push(Event::TeamMoveClosed {
            team_ref: team_ref.to_owned(),
            by_owner: false,
        });
    }
    let entry = commit(state, now, events);
    Ok(Outcome {
        result: json!({
            "team_ref": team_ref,
            "team_name": team_name,
            "secret_version": secret_version,
            "rotated_at": now.rfc3339(),
            "join_secret": join_secret,
        }),
        entry,
        more: Vec::new(),
    })
}

fn team_revoke_member(
    state: &mut State,
    caller: Option<&str>,
    request: &TeamRevoke,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let owner = authenticate(state, caller)?;
    let team = owned_team(state, &request.team_ref, &owner)?;
    let team_ref = request.team_ref.clone();
    match &request.whom {
        Revocation::Principal { principal_ref, ban } => {
            // The owner cannot revoke itself: a ban of its own it could never lift, because lifting one
            // takes an owner that is an active member. Leaving is its way out.
            if *principal_ref == owner {
                return Err(Error::refused_value(
                    "principal_ref",
                    "a member other than the caller",
                ));
            }
            // Another owner is put out in two steps: their ownership is taken away first. A computer of the caller's own is not.
            // Two that have one label are not one person's for that alone.
            let whose = |of: &str| {
                let tie = team.people.ties.get(of).filter(|tie| tie.confirmed);
                tie.map(|tie| team.people.now(&tie.person_id))
            };
            let is_own = whose(principal_ref).is_some() && whose(principal_ref) == whose(&owner);
            if team.is_owner_installation(principal_ref) && !is_own {
                return Err(Error::refused_value(
                    "principal_ref",
                    "a member who does not own the team: take the ownership away from them first",
                ));
            }
            // The membership moves unless it is already what was asked for: revoked for a revocation,
            // banned for a ban. A revocation of a banned member is what lifts the ban. A principal the
            // team never had gets no membership made for it, and is no error.
            let changed = team
                .members
                .get(principal_ref)
                .is_some_and(|member| member.active || member.banned != *ban);
            let in_before = team.all_let_in();
            // Only a membership that moves makes a record, and only a record closes a session.
            let (sessions_closed, entry) = if changed {
                let open = team.open_sessions(|member| member == principal_ref, now);
                let revoked = Event::MemberRevoked {
                    team_ref: team_ref.clone(),
                    principal_ref: principal_ref.clone(),
                    banned: *ban,
                };
                (open, commit(state, now, vec![revoked]))
            } else {
                (0, None)
            };
            let mut result = json!({
                "team_ref": team_ref,
                "principal_ref": principal_ref,
                "status": if *ban { "banned" } else { "revoked" },
                "changed": changed,
                "sessions_closed": sessions_closed,
            });
            say_let_out(&mut result, state, &team_ref, &in_before);
            Ok(Outcome {
                result,
                entry,
                more: Vec::new(),
            })
        }
        Revocation::UpToVersion(max_version) => {
            // The owner is left out whatever version it joined with: after one rotation the natural
            // request names version one, which is the owner's own.
            let revoked = team.joined_up_to(*max_version, &owner, true);
            let count = revoked.len();
            let sessions_closed = team.open_sessions(|member| revoked.contains(member), now);
            let in_before = team.all_let_in();
            // Whom such a secret let in to the app may be there still when every member it let in has left.
            let entry = if count == 0 && !team.sweeps_access(*max_version, &owner, true) {
                None
            } else {
                let swept = Event::MembersRevokedByVersion {
                    team_ref: team_ref.clone(),
                    max_version: *max_version,
                    except: owner,
                    owners_stay: true,
                };
                commit(state, now, vec![swept])
            };
            let mut result = json!({
                "team_ref": team_ref,
                "max_version": max_version,
                "revoked": count,
                "sessions_closed": sessions_closed,
            });
            say_let_out(&mut result, state, &team_ref, &in_before);
            Ok(Outcome {
                result,
                entry,
                more: Vec::new(),
            })
        }
    }
}

fn team_transfer(
    state: &mut State,
    caller: Option<&str>,
    request: &TeamTransfer,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let owner = authenticate(state, caller)?;
    let team = owned_team(state, &request.team_ref, &owner)?;
    if !team.active(&request.principal_ref) {
        return Err(not_an_active_member());
    }
    if people::is_gateways(team, &request.principal_ref) {
        return Err(people::is_a_gateway());
    }
    // The owner naming itself is accepted and changes nothing. The owner it was stays a member, and its
    // next administration request is refused as any member's is. The other owners stay owners.
    let entry = if request.principal_ref == owner {
        None
    } else {
        // An installation that owns the team and is nobody yet could not go on as anybody beside the new one.
        let waits = team.owner().filter(|had| *had != owner);
        if waits.is_some_and(|had| !team.people.ties.get(had).is_some_and(|tie| tie.confirmed)) {
            return Err(Error::conflict(
                "a computer that nobody has said whose it is owns the team as well: say whose it is first",
                "owner_waits",
            ));
        }
        let by = team.word_of(&Maker::Installation(owner));
        let owned = Event::TeamOwnerChanged {
            team_ref: request.team_ref.clone(),
            principal_ref: request.principal_ref.clone(),
            by: Some(by),
        };
        commit(state, now, vec![owned])
    };
    Ok(Outcome {
        result: json!({
            "team_ref": request.team_ref,
            "principal_ref": request.principal_ref,
            "transferred": true,
        }),
        entry,
        more: Vec::new(),
    })
}

fn session_register(
    state: &mut State,
    caller: Option<&str>,
    request: &Registration,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let team = member_team(state, &request.team_ref, &principal_ref)?;
    let lease_seconds = request.lease_seconds.unwrap_or(limits::LEASE_DEFAULT_SECONDS);
    let facts = SessionFacts {
        session_name: request.session_name.clone(),
        session_description: request.session_description.clone(),
        activity: request.activity.clone(),
        inbound: request.inbound.clone(),
        lease_seconds,
        harness: request.harness.clone(),
        harness_version: request.harness_version.clone(),
        workspace_label: request.workspace_label.clone(),
        model: request.model.clone(),
        context_used_tokens: request.context_used_tokens,
        brigade_version: request.brigade_version.clone(),
        sync_peer: request.sync_peer.clone(),
    };
    let team_ref = request.team_ref.clone();
    let human_label = request.human_label.clone().filter(|label| !label.is_empty());
    let (session_id, event) = match &request.resume {
        Some(session_id) => {
            // A resume re-opens a closed or expired session the caller owns, in place. One that is open
            // with a valid lease is refused and left as it is: two processes must never drain one inbox
            // (BAP/1 4.5.8).
            let session = team
                .sessions
                .get(session_id)
                .filter(|session| session.principal_ref == principal_ref && session.retained(now))
                .ok_or_else(Error::not_found)?;
            if !session.offline(now) {
                return Err(Error::conflict(
                    "that session is open with a valid lease",
                    "session_live",
                ));
            }
            (
                session_id.clone(),
                Event::SessionResumed {
                    team_ref,
                    session_id: session_id.clone(),
                    facts,
                    human_label,
                },
            )
        }
        None => {
            // A principal opens a bounded number of sessions in an hour, over all its teams. A resume
            // opens none, so a session that comes back is never refused for it.
            if let Some(principal) = state.principals.get(&principal_ref) {
                within_budget(
                    principal.sessions_opened_at.iter(),
                    now,
                    limits::PRINCIPAL_RATE_WINDOW_SECONDS,
                    limits::SESSIONS_OPENED_PER_HOUR,
                    "register_session",
                )?;
            }
            let session_id = new_ref(entropy);
            let opened = Event::SessionOpened {
                team_ref,
                session_id: session_id.clone(),
                principal_ref: principal_ref.clone(),
                facts,
                human_label,
            };
            (session_id, opened)
        }
    };
    let entry = commit(state, now, vec![event]);
    let more = arrive(state, &request.team_ref, &principal_ref, false, now, entropy);
    let team = &state.teams[&request.team_ref];
    let mut result = team.session_record(&team.sessions[&session_id], now, false);
    // Who the caller is on the team's board, once the server knows it.
    if let Some(person_id) = team.people.person_of(&principal_ref) {
        result.insert("person_id".into(), json!(person_id));
    } else if let Some(waiting_id) = team.people.waiting_id_of(&principal_ref) {
        result.insert("waiting_id".into(), json!(waiting_id));
    }
    result.insert("resumed".into(), json!(request.resume.is_some()));
    result.insert("lease_seconds".into(), json!(lease_seconds));
    result.insert("server_time".into(), json!(now.rfc3339()));
    result.insert("server_capabilities".into(), json!(capabilities(None, false)));
    Ok(Outcome {
        result: Value::Object(result),
        entry,
        more,
    })
}

/// What an installation that joined or registered a session changes about the team's people: by itself after the
/// entry that brought it, because the next registration makes up for what a server that ended here left out.
fn arrive(
    state: &mut State,
    team_ref: &str,
    principal_ref: &str,
    relabelled: bool,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Vec<Entry> {
    let Some(team) = state.teams.get(team_ref) else {
        return Vec::new();
    };
    let who = people::Arrival {
        principal_ref,
        label: team.label(principal_ref),
        relabelled,
        owner: team.owner() == Some(principal_ref),
    };
    let events = people::arrive(team, who, now, entropy);
    pack(state, events, now)
}

/// `/v1/board/people`: who is who, and what waits for the owner's word.
fn board_people(
    state: &State,
    caller: Option<&str>,
    team_ref: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let team = owned_team(state, team_ref, &authenticate(state, caller)?)?;
    Ok(Outcome::read(Value::Object(people::listing(team, now))))
}

/// `/v1/board/confirm`: the owner confirms lines of that list, and that everyone has moved in.
fn board_confirm(
    state: &mut State,
    caller: Option<&str>,
    team_ref: &str,
    request: &people::Confirmation,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let owner = authenticate(state, caller)?;
    owned_team(state, team_ref, &owner)?;
    let mut outcome = confirm_people(
        state,
        (team_ref, &Maker::Installation(owner)),
        request,
        now,
        entropy,
    )?;
    let mut result = people::listing(&state.teams[team_ref], now);
    result.insert("confirmed".into(), outcome.result["confirmed"].take());
    outcome.result = Value::Object(result);
    Ok(outcome)
}

/// `/v1/board/join`: one person turns out to be another.
fn board_join(
    state: &mut State,
    caller: Option<&str>,
    team_ref: &str,
    persons: (&str, &str),
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let owner = authenticate(state, caller)?;
    owned_team(state, team_ref, &owner)?;
    join_people(
        state,
        (team_ref, &Maker::Installation(owner)),
        persons,
        now,
        entropy,
    )
}

/// `/v1/board/part`: an installation is a new person from now on, or a person is somebody of their own.
fn board_part(
    state: &mut State,
    caller: Option<&str>,
    team_ref: &str,
    parted: &people::Parted,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let owner = authenticate(state, caller)?;
    owned_team(state, team_ref, &owner)?;
    part_people(
        state,
        (team_ref, &Maker::Installation(owner.clone())),
        parted,
        now,
        entropy,
    )
}

/// Commits what was said of the team's people. The three acts after this one are the owner's alone, and whoever
/// calls them has asked whether it is the owner: `by` is the installation that asks, and nobody for the app.
pub(crate) fn settled(state: &mut State, events: Vec<Event>, result: Value, now: Timestamp) -> Outcome {
    let mut more = pack(state, events, now).into_iter();
    Outcome {
        result,
        entry: more.next(),
        more: more.collect(),
    }
}

/// The installation that asks, and nobody for the app.
fn installation_of(by: &Maker) -> &str {
    match by {
        Maker::Installation(principal_ref) => principal_ref,
        Maker::Account(_) => "",
    }
}

fn becomes_owner(team: &Team, by: &Maker, person_id: &str, called: &str) -> Event {
    Event::TeamOwnerSet {
        team_ref: team.team_ref.clone(),
        person_id: person_id.to_owned(),
        called: called.to_owned(),
        is: true,
        by: team.word_of(by),
    }
}

/// Of two who turn out to be one, and of whom one alone owns the team: whoever they are is an owner, and the others are told who
/// came to it.
fn joins_owner(team: &Team, by: &Maker, into: &str, person_id: &str) -> Option<Event> {
    // The board says of whoever has the label of the installation that owns the team that they own it, and that is what an owner reads
    // who joins the two.
    match (team.is_shown_as_owner(into), team.is_shown_as_owner(person_id)) {
        (true, false) => Some(becomes_owner(team, by, into, team.person_name(person_id))),
        (false, true) => Some(becomes_owner(team, by, into, "")),
        _ => None,
    }
}

pub(crate) fn confirm_people(
    state: &mut State,
    (team_ref, by): (&str, &Maker),
    request: &people::Confirmation,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = &state.teams[team_ref];
    let (mut events, confirmed) = people::confirm(team, installation_of(by), request, now, entropy)?;
    for line in &confirmed {
        if line.into.is_empty() {
            // The installation that owns the team is somebody's from now on, and they are an owner with it.
            if team.owner() == Some(line.principal_ref.as_str()) && !team.is_owner_person(&line.person_id) {
                events.push(becomes_owner(team, by, &line.person_id, ""));
            }
        } else {
            events.extend(joins_owner(team, by, &line.into, &line.person_id));
        }
    }
    let result = json!({"confirmed": people::waiting(&confirmed)});
    Ok(settled(state, events, result, now))
}

pub(crate) fn join_people(
    state: &mut State,
    (team_ref, by): (&str, &Maker),
    (into, person_id): (&str, &str),
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let team = &state.teams[team_ref];
    let mut events = people::join(team, installation_of(by), (into, person_id), now, entropy)?;
    events.extend(joins_owner(team, by, into, person_id));
    let mut outcome = settled(state, events, Value::Null, now);
    let person_id = state.teams[team_ref].people.now(into);
    outcome.result = json!({"team_ref": team_ref, "person_id": person_id});
    Ok(outcome)
}

pub(crate) fn part_people(
    state: &mut State,
    (team_ref, maker): (&str, &Maker),
    parted: &people::Parted,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let by = installation_of(maker);
    let team = &state.teams[team_ref];
    let principal_ref = match parted {
        people::Parted::Installation(principal_ref) => principal_ref,
        people::Parted::Person(person_id) => {
            let events = people::stands(team, by, person_id, now, entropy)?;
            let result = json!({"team_ref": team_ref, "person_id": person_id});
            return Ok(settled(state, events, result, now));
        }
    };
    // The installation that owns the team keeps it when it says itself whose it is not. When somebody else says so, it is no
    // owner's any more, and whose it was is an owner still.
    let is_owning = team.owner() == Some(principal_ref.as_str());
    let whose = team.people.ties.get(principal_ref).filter(|tie| tie.confirmed);
    let whose = whose.map(|tie| team.people.now(&tie.person_id).to_owned());
    let keeps = is_owning && by == principal_ref && team.active(principal_ref);
    let word = team.word_of(maker);
    if let Some(whose) = team.people.person_of(principal_ref)
        && !keeps
        && team.is_last_without(whose, principal_ref)
    {
        return Err(crate::owners::last_owner());
    }
    let stays = whose.filter(|_| is_owning && !keeps);
    let set = |person_id: &str, is: bool, by: Word| Event::TeamOwnerSet {
        team_ref: team_ref.to_owned(),
        person_id: person_id.to_owned(),
        called: String::new(),
        is,
        by,
    };
    let was_owning = stays.is_some();
    let stays = stays.map(|whose| set(&whose, true, Word::default()));
    let (mut events, person_id) = people::part(team, by, principal_ref, now, entropy)?;
    // One who waited is the same person, by themselves from now on.
    let is_other = team.people.person_of(principal_ref) != Some(person_id.as_str());
    let gives_way = (was_owning && is_other).then(|| set(&person_id, false, word));
    // Whoever signed in with this installation's own link goes with it. The accounts are the new person's before the
    // tie is, so that they stand on something throughout.
    let accounts = team.accounts_with(principal_ref);
    let accounts = accounts.into_iter().map(|(account, access)| Event::AccountLetIn {
        team_ref: team_ref.to_owned(),
        account,
        access: Account {
            person_id: person_id.clone(),
            ..access
        },
    });
    let at = events.len() - usize::from(matches!(events.last(), Some(Event::PersonTied { .. })));
    events.splice(at..at, accounts);
    events.splice(0..0, stays);
    events.extend(gives_way);
    let result = json!({"team_ref": team_ref, "principal_ref": principal_ref, "person_id": person_id});
    Ok(settled(state, events, result, now))
}

fn session_heartbeat(
    state: &mut State,
    caller: Option<&str>,
    request: &Heartbeat,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let (team, session) = owned_session(state, &principal_ref, &request.session_id, now)?;
    if session.closed_at.is_some() {
        return Err(Error::conflict("that session is closed", "session_closed"));
    }
    let changes = &request.changes;
    let event = Event::SessionHeartbeat {
        team_ref: team.team_ref.clone(),
        session_id: request.session_id.clone(),
        changes: SessionChanges {
            activity: changes.activity.clone(),
            session_name: changes.session_name.clone(),
            session_description: changes.session_description.clone(),
            inbound: changes.inbound.clone(),
            lease_seconds: changes.lease_seconds,
            model: changes.model.clone(),
            context_used_tokens: changes.context_used_tokens,
            brigade_version: changes.brigade_version.clone(),
            sync_peer: changes.sync_peer.clone(),
        },
    };
    let entry = commit(state, now, vec![event]);
    // The heartbeat just renewed the session, so it is there: nothing after the entry is made may fail,
    // because the state already holds it.
    let (_, session) = state
        .session(&request.session_id)
        .expect("the session a heartbeat just renewed");
    Ok(Outcome {
        result: json!({
            "session_id": session.session_id,
            "state": session.state(now),
            "lease_until": session.lease_until.rfc3339(),
            "server_time": now.rfc3339(),
        }),
        entry,
        more: Vec::new(),
    })
}

fn session_list(
    state: &State,
    caller: Option<&str>,
    request: &SessionList,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let team = member_team(state, &request.team_ref, &principal_ref)?;
    // Only this team's sessions, and only those whose owner is still an active member: a member who left
    // takes its sessions out of the roster with it.
    let sessions: Vec<Value> = team
        .sessions
        .values()
        .filter(|session| team.active(&session.principal_ref) && session.retained(now))
        .filter(|session| request.include_offline || !session.offline(now))
        .map(|session| {
            let is_self = request.session_id.as_deref() == Some(session.session_id.as_str());
            Value::Object(team.session_record(session, now, is_self))
        })
        .collect();
    Ok(Outcome::read(json!({
        "team_ref": team.team_ref,
        "team_name": team.team_name,
        "server_time": now.rfc3339(),
        "sessions": sessions,
        "truncated": false,
    })))
}

fn session_close(
    state: &mut State,
    caller: Option<&str>,
    session_id: &str,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let (team, session) = owned_session(state, &principal_ref, session_id, now)?;
    // Closing a session that is closed changes nothing and is not an error (BAP/1 4.5.8).
    let entry = if session.closed_at.is_none() {
        let closed = Event::SessionClosed {
            team_ref: team.team_ref.clone(),
            session_id: session_id.to_owned(),
        };
        commit(state, now, vec![closed])
    } else {
        None
    };
    Ok(Outcome {
        result: json!({"session_id": session_id, "state": "offline"}),
        entry,
        more: Vec::new(),
    })
}

/// The hop count of a send (BAP/1 4.5.12): one more than the message it answers, which must be one the
/// sender received; or, with no `reply_to`, one more than the most recent message the recipient sent the
/// sender within the implicit reply window, because an unlabelled answer is still an answer; or zero.
fn hop_count(sender: &Session, request: &Send, now: Timestamp) -> Result<u32, Error> {
    let hop = if request.reply_to.is_empty() {
        let window_start = now.minus_seconds(limits::IMPLICIT_REPLY_WINDOW_SECONDS);
        // The highest number is the most recent, which stays exact when two messages share a time.
        sender
            .pending
            .iter()
            .chain(sender.acked.iter())
            .filter(|(_, message)| {
                message.accepted.sender_session_id == request.recipient_session_id
                    && message.created_at > window_start
            })
            .max_by_key(|(sequence, _)| **sequence)
            .map_or(0, |(_, message)| message.accepted.hop_count + 1)
    } else {
        sender
            .received(&request.reply_to)
            .ok_or_else(Error::not_found)?
            .accepted
            .hop_count
            + 1
    };
    if hop > limits::MAX_HOP_COUNT {
        return Err(Error::loop_detected());
    }
    Ok(hop)
}

/// One budget: at most `limit` of what `times` are the times of, in the `window_seconds` before `now`. A
/// send budget counts sends; a principal's counts the teams it created, the sessions it opened or the joins
/// it failed.
pub(crate) fn within_budget<'a>(
    times: impl Iterator<Item = &'a Timestamp>,
    now: Timestamp,
    window_seconds: i64,
    limit: usize,
    reason: &'static str,
) -> Result<(), Error> {
    let window_start = now.minus_seconds(window_seconds);
    let mut count = 0;
    let mut oldest: Option<Timestamp> = None;
    for at in times.filter(|at| **at > window_start) {
        count += 1;
        oldest = Some(oldest.map_or(*at, |oldest| oldest.min(*at)));
    }
    match oldest {
        Some(oldest) if count >= limit => {
            // The budget frees when its oldest send leaves the window.
            let wait = now.millis_until(oldest.plus_seconds(window_seconds));
            Err(Error::rate_limited(reason, u64::try_from(wait).unwrap_or(0)))
        }
        _ => Ok(()),
    }
}

/// The budgets and caps of BAP/1 4.5.12, in the order it fixes: the sender session's, the principal's,
/// then the pair's cap before the recipient's, so that one sender cannot make a recipient read as full for
/// everybody else.
fn within_limits(team: &Team, sender: &Session, recipient: &Session, now: Timestamp) -> Result<(), Error> {
    within_budget(
        sender.sent_at.iter(),
        now,
        60,
        limits::SEND_RATE_PER_MINUTE,
        "send_per_minute",
    )?;
    within_budget(
        sender.sent_at.iter(),
        now,
        3600,
        limits::SEND_RATE_PER_HOUR,
        "send_per_hour",
    )?;
    if let Some(member) = team.members.get(&sender.principal_ref) {
        within_budget(
            member.sent_at.iter(),
            now,
            60,
            limits::PRINCIPAL_SEND_RATE_PER_MINUTE,
            "principal_per_minute",
        )?;
        within_budget(
            member.sent_at.iter(),
            now,
            3600,
            limits::PRINCIPAL_SEND_RATE_PER_HOUR,
            "principal_per_hour",
        )?;
    }
    let from_sender = recipient
        .pending
        .values()
        .filter(|message| message.accepted.sender_session_id == sender.session_id)
        .count();
    if from_sender >= limits::MAX_UNACKED_PER_SENDER_RECIPIENT {
        return Err(Error::rate_limited(
            "sender_quota_for_recipient",
            limits::CAP_RETRY_AFTER_MS,
        ));
    }
    if recipient.pending.len() >= limits::MAX_UNACKED_PER_RECIPIENT {
        return Err(Error::rate_limited(
            "recipient_inbox_full",
            limits::CAP_RETRY_AFTER_MS,
        ));
    }
    Ok(())
}

fn send_response(
    message_id: &str,
    recipient: &str,
    created_at: Timestamp,
    duplicate: bool,
    hop_count: u32,
) -> Value {
    json!({
        "status": "accepted",
        "message_id": message_id,
        "recipient_session_id": recipient,
        "created_at": created_at.rfc3339(),
        "duplicate": duplicate,
        "hop_count": hop_count,
    })
}

fn message_send(
    state: &mut State,
    caller: Option<&str>,
    request: &Send,
    now: Timestamp,
    entropy: &mut dyn Entropy,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let (team, sender) = owned_session(state, &principal_ref, &request.sender_session_id, now)?;
    if sender.closed_at.is_some() {
        return Err(Error::conflict("the sending session is closed", "session_closed"));
    }
    // The recipient is a session of the sender's team whose owner is still an active member. Sending to a
    // closed one is accepted: the message waits for retention or a resume (BAP/1 4.5.8).
    let recipient = team
        .sessions
        .get(&request.recipient_session_id)
        .filter(|recipient| team.active(&recipient.principal_ref) && recipient.retained(now))
        .ok_or_else(Error::not_found)?;
    let fingerprint = sha256_hex(&format!(
        "{}\0{}\0{}\0{}",
        request.recipient_session_id, request.body, request.summary, request.reply_to
    ));
    if let Some(first) = sender
        .idempotency
        .get(&request.idempotency_key)
        .filter(|_| !request.idempotency_key.is_empty())
    {
        // The same key with the same payload is the first send's answer again, and no second message; with
        // another payload it is a conflict (BAP/1 4.5.4).
        if first.fingerprint != fingerprint {
            return Err(Error::conflict(
                "this idempotency key was used for a different message",
                "idempotency_key_reused",
            ));
        }
        let answer = send_response(
            &first.message_id,
            &first.recipient_session_id,
            first.created_at,
            true,
            first.hop_count,
        );
        return Ok(Outcome::read(answer));
    }
    let hop_count = hop_count(sender, request, now)?;
    within_limits(team, sender, recipient, now)?;
    // Every identity member is stamped from the sender's session and membership, never from the request.
    let message = AcceptedMessage {
        message_id: new_ref(entropy),
        team_ref: team.team_ref.clone(),
        sender_principal_ref: sender.principal_ref.clone(),
        sender_human_label: team.label(&sender.principal_ref).to_owned(),
        sender_session_id: sender.session_id.clone(),
        sender_session_name: sender.facts.session_name.clone(),
        recipient_session_id: request.recipient_session_id.clone(),
        summary: request.summary.clone(),
        body: request.body.clone(),
        reply_to: Some(request.reply_to.clone()).filter(|reply_to| !reply_to.is_empty()),
        hop_count,
        idempotency: Some(Idempotency {
            key: request.idempotency_key.clone(),
            fingerprint,
        })
        .filter(|idempotency| !idempotency.key.is_empty()),
    };
    let answer = send_response(
        &message.message_id,
        &message.recipient_session_id,
        now,
        false,
        hop_count,
    );
    let entry = commit(state, now, vec![Event::MessageAccepted { message }]);
    Ok(Outcome {
        result: answer,
        entry,
        more: Vec::new(),
    })
}

/// The cursor of a session whose last accepted message has the number `sequence`: "everything accepted for
/// this session up to now" (the contract's section 4). It names its session by a hash, so one session's
/// cursor is not recognised for another and nothing in it reads back as an id.
fn cursor(session_id: &str, sequence: u64) -> String {
    format!("c1.{}.{sequence}", &sha256_hex(session_id)[..12])
}

/// The number a cursor stands for. One this server did not issue for this session, or one that names a
/// number the session has not reached, is not recognised and is treated as absent.
fn cursor_floor(session: &Session, after: Option<&str>) -> u64 {
    after
        .and_then(|after| after.strip_prefix(&cursor(&session.session_id, 0)[..16]))
        .and_then(|number| number.parse::<u64>().ok())
        .filter(|number| *number <= session.last_sequence)
        .unwrap_or(0)
}

fn message_receive(
    state: &State,
    caller: Option<&str>,
    request: &Receive,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let (team, session) = owned_session(state, &principal_ref, &request.session_id, now)?;
    let floor = cursor_floor(session, request.after.as_deref());
    // Oldest first, and never an acknowledgement: receiving changes nothing.
    let messages: Vec<Value> = session
        .pending
        .range(floor + 1..)
        .take(request.limit)
        .map(|(_, message)| message.envelope())
        .collect();
    let mut result =
        json!({"messages": messages, "cursor": cursor(&session.session_id, session.last_sequence)});
    // At the catch-up and at each drain, and not in every answer of a watch: it is said again until a session of the
    // member's acknowledges it.
    if request.after.is_none() {
        let ended: Vec<Value> = team.ended_unread(session, now).map(EndedUnread::record).collect();
        if !ended.is_empty() {
            result["ended_unread"] = json!(ended);
        }
    }
    // A cursor that is not the board's own now is one the board has moved past, or one of another board: the
    // caller asks for the changes either way.
    if let Some(after) = &request.board_after {
        let now = team
            .board
            .as_ref()
            .map_or_else(|| BEGINNING.to_owned(), Mark::cursor);
        result["board_moved"] = json!(*after != now);
    }
    Ok(Outcome::read(result))
}

fn message_ack(
    state: &mut State,
    caller: Option<&str>,
    request: &Ack,
    now: Timestamp,
) -> Result<Outcome, Error> {
    let principal_ref = authenticate(state, caller)?;
    let (team, session) = owned_session(state, &principal_ref, &request.session_id, now)?;
    // A pending id is acknowledged, an id acknowledged before counts as acknowledged again, and anything
    // else, unknown or another session's, is `unknown` and never an error (BAP/1 4.5.3). So is one that ended unread
    // acknowledged: by a session of the member that sent it, which has told its user.
    let told_of = |message_id: &String| {
        let member = team.members.get(&principal_ref);
        member.is_some_and(|member| {
            member
                .ended_unread
                .iter()
                .any(|ended| ended.message_id == *message_id)
        })
    };
    let (mut acked, mut unknown, mut newly) = (Vec::new(), Vec::new(), Vec::new());
    for message_id in &request.message_ids {
        match session.sequences.get(message_id) {
            Some(sequence) => {
                if session.pending.contains_key(sequence) && !newly.contains(message_id) {
                    newly.push(message_id.clone());
                }
                acked.push(message_id.clone());
            }
            None if told_of(message_id) => {
                if !newly.contains(message_id) {
                    newly.push(message_id.clone());
                }
                acked.push(message_id.clone());
            }
            None => unknown.push(message_id.clone()),
        }
    }
    let entry = if newly.is_empty() {
        None
    } else {
        let event = Event::MessageAcked {
            team_ref: team.team_ref.clone(),
            session_id: request.session_id.clone(),
            message_ids: newly,
        };
        commit(state, now, vec![event])
    };
    Ok(Outcome {
        result: json!({"acked": acked, "unknown": unknown}),
        entry,
        more: Vec::new(),
    })
}

fn credential_revoke(state: &mut State, caller: Option<&str>, now: Timestamp) -> Result<Outcome, Error> {
    authenticate(state, caller)?;
    // The presented credential becomes unknown. The principal's memberships are as they were.
    let credential_hash = caller.unwrap_or_default().to_owned();
    let entry = commit(state, now, vec![Event::CredentialRevoked { credential_hash }]);
    Ok(Outcome {
        result: json!({"revoked": true}),
        entry,
        more: Vec::new(),
    })
}
