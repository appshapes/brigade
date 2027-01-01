//! The way in: where the server's account gets a pass, whose it is, and what it may do.

use brigade_board::text::line;
use serde::Deserialize;

use super::asks::Id;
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
#[derive(Clone)]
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

members!(Spaces { values: Vec<OfSpace> });
members!(OfSpace { id: String, key: String, name: String, text = "description": String });
members!(Plans { applications: Vec<Plan> });
members!(Plan {
    id: String,
    plan: String
});
members!(Rights {
    permissions: Permissions
});
members!(Permissions { administers = "ADMINISTER_PROJECTS": Right, edits = "EDIT_ISSUES": Right });
members!(Right { has = "havePermission": bool });

/// A space whose description has the code that a team was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// It stays when the key changes.
    pub id: Id,
    pub key: String,
    pub name: String,
}

/// A space's key as Jira has it, however it was typed: capitals, digits and `_`, a letter first. An issue's key has it in front of the
/// number. None for what can be no key.
#[must_use]
pub fn key(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let key = { typed.split_once('-') }.map_or(typed, |(key, _)| key);
    let key = key.to_ascii_uppercase();
    let is_of = |byte: u8| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_';
    let is_key = key.starts_with(|first: char| first.is_ascii_uppercase()) && key.bytes().all(is_of);
    (is_key && (2..=255).contains(&key.len())).then_some(key)
}

/// The space of that key when its description has the code, and else none, whatever the reason is: nobody is to learn here which spaces there
/// are. The outer one is none for what is no answer of Jira's.
#[must_use]
pub fn with_code(text: &str, key: &str, code: &str) -> Option<Option<Shown>> {
    let of: Spaces = serde_json::from_str(text).ok()?;
    let is_within = |one: char| one.is_ascii_alphanumeric() || one == '-';
    let has_code =
        |one: &OfSpace| { one.text.split(|one| !is_within(one)) }.any(|word| word.eq_ignore_ascii_case(code));
    let Some(one) = of.values.into_iter().find(|one| one.key == key && has_code(one)) else {
        return Some(None);
    };
    Some(Some(Shown {
        id: one.id.parse().ok()?,
        name: line(&one.name),
        key: one.key,
    }))
}

/// Whether the site is on the plan that costs nothing.
#[must_use]
pub fn is_free(text: &str) -> Option<bool> {
    let of: Plans = serde_json::from_str(text).ok()?;
    let jira = of
        .applications
        .into_iter()
        .find(|one| one.id == "jira-software")?;
    Some(jira.plan == "FREE")
}

/// Whether the account looks after a space, and whether it may change work in it.
#[must_use]
pub fn rights(text: &str) -> Option<(bool, bool)> {
    let of: Rights = serde_json::from_str(text).ok()?;
    Some((of.permissions.administers.has, of.permissions.edits.has))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_found_however_it_was_typed_and_nothing_else_gets_into_a_question() {
        assert_eq!(key(" ferry ").as_deref(), Some("FERRY"));
        assert_eq!(key("Q4_TEAM").as_deref(), Some("Q4_TEAM"));
        assert_eq!(key("FERRY-41").as_deref(), Some("FERRY"));
        let long = "F".repeat(256);
        for no in [
            "",
            "F",
            "4Q",
            "_Q",
            "-41",
            "FERRY&keys=QUAY",
            "FERRY/QUAY",
            "FÄHRE",
            &long,
        ] {
            assert_eq!(key(no), None, "{no}");
        }
    }

    #[test]
    fn a_space_is_there_with_its_code_alone_as_a_word_of_its_own() {
        let found = |key: &str, description: &str| {
            let of = serde_json::json!({"values": [{
                "id": "10041", "key": key, "name": "Ferry app", "description": description,
            }]});
            with_code(&of.to_string(), "FERRY", "ferry-7Q2K").unwrap()
        };
        let ferry = Shown {
            id: 10041,
            key: "FERRY".to_owned(),
            name: "Ferry app".to_owned(),
        };
        for has in ["ferry-7Q2K", "Boats.\r\nFERRY-7q2k", "For us (ferry-7Q2K)."] {
            assert_eq!(found("FERRY", has).as_ref(), Some(&ferry), "{has}");
        }
        for has_not in ["", "ferry-7Q2", "ferry-7Q2K9", "the-ferry-7Q2K", "ferry 7Q2K"] {
            assert_eq!(found("FERRY", has_not), None, "{has_not}");
        }
        assert_eq!(found("QUAY", "ferry-7Q2K"), None);
        assert_eq!(with_code(r#"{"values": []}"#, "FERRY", "ferry-7Q2K"), Some(None));
        assert_eq!(with_code("<html>", "FERRY", "ferry-7Q2K"), None);
    }
}
