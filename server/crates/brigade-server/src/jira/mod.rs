//! Jira, as this server reads it: with an account of its own.
//!
//! - [`check`] tells the operator what is right and what is not.

pub mod check;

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
