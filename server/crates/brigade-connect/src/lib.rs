//! What the work of another tool becomes on the Brigade Board (`.context/plans/trello-sync.md`).
//!
//! - [`trello`] reads what Trello answers, and [`jira`] what Jira does. Each is the one module that has a word of its
//!   tool's shapes in it: another tool is another module beside them.
//! - [`source`] is what such a module gives: boards with lists, people, cards and comments, whatever tool they are of.
//! - [`arrive()`] says what becomes of a source on a team's board: which list goes where, who is who, each work item with
//!   its comments, and by name everything that does not come, or not whole. [`Arrival::board`] makes the board of it
//!   with the writer that writes it, so what a person is shown is what comes.
//! - [`follow()`] says what changed at a board that is here since it was read last, as changes of the team's board.
//! - [`attached`] says what becomes of the links and the files on a card.
//! - [`back`] says what was changed here and is to be changed there, where the team's owner turned that on.
//! - [`copies`] finds what somebody copied from there by a script before its board came, and says what is tied of it.
//! - [`tells`] is what a tool's module makes its requests by, for what is to be changed there.
//! - [`numbers`] says which numbers work has meanwhile, so that no number is two things.
//! - [`past()`] brings the cards that were archived there before their board came, once its owner asks for them.
//! - [`releases`] says what a release of another tool becomes here, with its project and under which name.
//! - [`whose`] holds that a card has one work item, whoever writes it.
//! - [`apart`] keeps a fault over one text at that text.
//! - [`withheld`] finds the passwords and the keys that a text from there is not to bring along.
//!
//! The crate does no I/O and reads no clock, and draws nothing at random: the same input gives the same bytes. Every
//! text here is somebody else's. What is left out of one is never in an error, in what is said of it or in a log.

pub mod apart;
pub mod arrive;
pub mod attached;
pub mod back;
pub mod copies;
pub mod follow;
pub mod jira;
mod lists;
pub mod made;
pub mod numbers;
pub mod past;
pub mod releases;
pub mod right;
pub mod source;
pub mod tells;
pub mod trello;
pub mod whose;
pub mod withheld;

pub use arrive::{Answers, Arrival, Shown, arrive, arrive_among, connection_of, let_go};
pub use follow::{Awaited, Changes, Following, Print, Prints, follow};
pub use past::past;
