//! The rules of the Brigade Board, a second time.
//!
//! The first is `internal/harness/workitem`, in Go, which every member's machine runs over the board's folder.
//! A server that keeps a team's board makes the same board of the same files, and writes the same files for the
//! same acts, so what changes in one changes in the other in the same commit. `tests/cases.rs` holds the two
//! together (ADR 0055): the cases beside the Go package, and in `make server-test` 1,500 random ones.
//!
//! - [`Board`] is what a team's change files add up to.
//! - [`write::Author`] makes the change file of an act, and [`act`] judges those of a person in the board's app.
//! - [`view`] is what the board's app reads of a board.
//! - [`change`] reads one file, and [`text`] has the rules every string of it goes through.
//!
//! The crate does no I/O and reads no clock: the caller hands it the files, the time and the randomness.

pub mod act;
pub mod board;
pub mod change;
pub mod changed;
pub mod decisions;
pub mod elsewhere;
pub mod files;
pub mod given;
pub mod goesto;
pub mod item;
mod json;
pub mod lists;
pub mod marks;
pub mod notes;
pub mod people;
pub mod place;
pub mod projects;
pub mod releases;
pub mod sayings;
pub mod stands;
mod tables;
pub mod text;
pub mod time;
pub mod versions;
pub mod view;
pub mod write;

pub use board::Board;
