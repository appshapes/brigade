//! Jira, as this server reads it: with an account of its own.
//!
//! - [`calls`] signs in and asks, and says in one word what became of a question that was not answered.
//! - [`reading`] reads one space whole, in as many answers as it takes.
//! - [`check`] tells the operator what is right and what is not.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no page asks Jira yet, and the check only signs in")
)]
mod calls;
pub mod check;
#[cfg_attr(not(test), expect(dead_code, reason = "no page reads a space yet"))]
mod reading;
#[cfg(test)]
mod tests;

use crate::gateway::config::Secret;

/// What the operator set up.
pub struct Setting {
    /// Where people open it, such as `strait-ferries.atlassian.net`.
    pub site: String,
    pub client_id: String,
    pub client_secret: Secret,
    /// Where a stand-in for all of it answers, on this machine: for a test.
    pub at: Option<String>,
}
