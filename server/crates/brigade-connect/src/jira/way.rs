//! The way in: where the server's account gets a pass, whose it is, and what it may do.

use brigade_board::text::line;
use serde::Deserialize;

use crate::trello::or_none;

/// Where an id and its secret are given a pass.
pub const PASSES_AT: &str = "auth.atlassian.com";
/// Where every site answers whoever has a pass: never at its own address.
pub const AT: &str = "api.atlassian.com";

/// What a site tells everybody at its own address: its id.
pub const SITE: &str = "/_edge/tenant_info";
pub const PASS: &str = "/oauth/token";

/// The rights that an id can have. They are chosen when it is made.
pub const READS_WORK: &str = "read:jira-work";
pub const READS_PEOPLE: &str = "read:jira-user";
pub const WRITES_WORK: &str = "write:jira-work";

members!(Site { id = "cloudId": String });
members!(Given { pass = "access_token": String, may = "scope": String, lasts = "expires_in": u64 });
members!(Refusal { error: String });
members!(Account { id = "accountId": String, name = "displayName": String, address = "emailAddress": String });

/// A pass, which is good for an hour, and the rights that it has.
pub struct Pass {
    pub pass: String,
    /// For how many seconds Jira takes it.
    pub lasts: u64,
    may: String,
}

impl Pass {
    #[must_use]
    pub fn may(&self, right: &str) -> bool {
        self.may.split_whitespace().any(|one| one == right)
    }
}

/// The server's account there.
pub struct Own {
    pub id: String,
    pub name: String,
    /// What people let it into a space by.
    pub address: String,
}

/// The id of a site; none for an answer that has none. It goes into addresses, so it is nothing else either.
#[must_use]
pub fn site(text: &str) -> Option<String> {
    let of: Site = serde_json::from_str(text).ok()?;
    let is_id = of.id.len() == 36 && of.id.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-');
    is_id.then_some(of.id)
}

#[must_use]
pub fn pass(text: &str) -> Option<Pass> {
    let of: Given = serde_json::from_str(text).ok()?;
    // It goes into a header.
    let is_one = !of.pass.is_empty() && of.pass.bytes().all(|byte| byte.is_ascii_graphic());
    is_one.then_some(Pass {
        pass: of.pass,
        lasts: of.lasts,
        may: of.may,
    })
}

/// What is wrong when no pass is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// Nobody has that id.
    Id,
    Secret,
    /// One of them: it does not say which.
    Either,
}

/// The same by the one word of the answer that says it.
#[must_use]
pub fn wrong(text: &str) -> Wrong {
    let of: Refusal = serde_json::from_str(text).unwrap_or_default();
    match of.error.as_str() {
        "invalid_client" => Wrong::Id,
        "access_denied" => Wrong::Secret,
        _ => Wrong::Either,
    }
}

/// Where a site says whose a pass is.
pub const WHOSE: &str = "/rest/api/3/myself";

/// What every path at a site begins with.
#[must_use]
pub fn at(site: &str) -> String {
    format!("/ex/jira/{site}")
}

#[must_use]
pub fn account(text: &str) -> Option<Own> {
    let of: Account = serde_json::from_str(text).ok()?;
    let (name, address) = (line(&of.name), line(&of.address));
    let is_one = !of.id.is_empty() && !name.is_empty() && !address.is_empty();
    is_one.then_some(Own {
        id: of.id,
        name,
        address,
    })
}
