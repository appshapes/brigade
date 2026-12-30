//! The rules of a Brigade backend.
//!
//! A server that implements the backend REST contract (`docs/backend-rest-v1.md`) keeps every rule of
//! BAP/1's section 4.5 that names "the adapter" as an authority: it stamps identity, ids and time, checks
//! ownership and membership, enforces the limits and the quotas, and keeps the leases and the retention.
//! This crate is those rules and nothing else. It does no I/O and reads no clock: the caller hands
//! [`answer`] the request, the time and a source of randomness, and gets back the answer and the entry to make
//! durable before the answer is sent.
//!
//! - [`wire`] reads and checks a request.
//! - [`answer`] answers it against the [`state::State`] and makes its [`record::Entry`] of records.
//! - [`board`] reads the two requests of a team's board and makes the records of a push. The board's changes
//!   are the caller's to keep: the state holds how far they go.
//! - [`access`] says who may open a team's board in a browser: the links, the accounts and the sign-ins.
//! - [`picture`] says what a team's own picture may be, and [`trials`] which features are in trial and for whom one is on.
//! - [`owners`] says who owns a team: persons of the board, and the installation that made it.
//! - [`JoinFailures`] is the one count no record holds, a principal's failed joins: [`answer`] is handed it
//!   beside the state.
//! - [`import_team`] takes in a team that exists elsewhere, [`set_owner`] names a team's owner,
//!   [`take_back`] takes a team from whoever holds it, [`remove_team`] removes a team with everything the
//!   server holds of it, and [`open_move`] and [`close_move`] open and close the move of a team's members
//!   from another backend, for the operator. A request takes a team in for the caller that then owns it,
//!   and opens and closes a move for the team's owner; no request names an owner, takes a team back or
//!   removes one.
//! - [`state::State::apply`] is what a restart and a standby run over the same records.

pub mod access;
pub mod attempts;
pub mod board;
pub mod connections;
pub mod error;
pub mod execute;
pub mod hash;
pub mod json;
pub mod limits;
pub mod owners;
pub mod people;
pub mod picture;
pub mod record;
pub mod state;
pub mod time;
pub mod trials;
pub mod wire;

pub use attempts::JoinFailures;
pub use error::{Code, Error, envelope_error, envelope_ok};
pub use execute::{
    MOVE_TICKET_DEFAULT_DAYS, MOVE_TICKET_MAX_DAYS, Outcome, Request, answer, capabilities, close_move,
    execute, import_team, open_move, remove_team, set_owner, take_back,
};
pub use hash::Entropy;
pub use record::{Entry, Record};
pub use state::State;
pub use time::Timestamp;
pub use wire::Command;
