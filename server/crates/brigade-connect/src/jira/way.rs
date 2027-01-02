//! The way in: where the server's account gets a pass, whose it is, and what it may do.

use std::collections::BTreeSet;

use brigade_board::text::line;
use serde::Deserialize;

use super::asks::Id;
use crate::trello::or_none;
use crate::trello::way::has_our_form;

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
/// The order of work is in another part of Jira, which takes a right of its own beside that one.
pub const RANKS_WORK: &str = "write:issue:jira-software";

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
members!(Rights {
    permissions: Permissions
});
members!(Permissions {
    administers = "ADMINISTER_PROJECTS": Right,
    edits = "EDIT_ISSUES": Right,
    comments = "ADD_COMMENTS": Right,
    moves = "TRANSITION_ISSUES": Right,
    ranks = "SCHEDULE_ISSUES": Right,
    assigns = "ASSIGN_ISSUES": Right,
    makes = "CREATE_ISSUES": Right,
});
members!(Right { has = "havePermission": bool });

/// A space that has the code that a team was given, in its description or in its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// It stays when the key changes.
    pub id: Id,
    pub key: String,
    /// Without the code.
    pub name: String,
    /// Whether the code is in the name alone.
    pub is_in_name: bool,
}

/// What a code of ours is made of.
fn is_of_code(one: char) -> bool {
    one.is_ascii_alphanumeric() || one == '-'
}

/// Whether the code stands in a text, by itself and however it was typed.
fn has(text: &str, code: &str) -> bool {
    { text.split(|one| !is_of_code(one)) }.any(|word| word.eq_ignore_ascii_case(code))
}

/// A space's name without a code of ours, whichever team was given it and whenever: a space that a team manages itself has no description, so
/// the code goes behind its name for a while. It is cut by the bounds by which it is found. A name that was nothing else is the key.
#[must_use]
pub fn name(name: &str, key: &str) -> String {
    let all = line(name);
    let parts = { all.split_inclusive(|one| !is_of_code(one)) }.map(|part| {
        let word = part.trim_end_matches(|one| !is_of_code(one));
        if has_our_form(word) {
            &part[word.len()..]
        } else {
            part
        }
    });
    let own = parts.collect::<String>();
    if own == all {
        return all;
    }
    // What stood around the code: "Ferry app (ferry-7Q2K)", "Ferry app - ferry-7Q2K".
    let own = line(&own.replace("()", "").replace("[]", "").replace("（）", ""));
    let own = own.trim_matches([' ', '-', '–', '—', ':', ',', '|', '/']);
    if own.is_empty() { key } else { own }.to_owned()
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

/// How a space is named in which a code is looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// By what somebody typed: a [`key`].
    Key(String),
    /// One that is here already. Its key can be another by now.
    Space(Id),
}

impl Named {
    fn is(&self, one: &OfSpace) -> bool {
        match self {
            Self::Key(key) => one.key == *key,
            Self::Space(id) => one.id.parse() == Ok(*id),
        }
    }
}

/// The space that was named when its description or its name has the code, and else none, whatever the reason is: nobody is to learn here which
/// spaces there are. The outer one is none for what is no answer of Jira's.
#[must_use]
pub fn with_code(text: &str, named: &Named, code: &str) -> Option<Option<Shown>> {
    let of: Spaces = serde_json::from_str(text).ok()?;
    let Some(one) = of.values.into_iter().find(|one| named.is(one)) else {
        return Some(None);
    };
    let is_in_name = !has(&one.text, code);
    if is_in_name && !has(&one.name, code) {
        return Some(None);
    }
    Some(Some(Shown {
        id: one.id.parse().ok()?,
        name: name(&one.name, &one.key),
        key: one.key,
        is_in_name,
    }))
}

/// What the account may do in a space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum May {
    /// It has the rights of an admin.
    Administer,
    /// It may change work there: that is all of it or nothing, because a role can allow comments alone, and nobody is asked for a role twice.
    Change,
    /// It may put it in an order, and say who has it. Without these the rest goes all the same.
    Rank,
    Assign,
    /// It may make new work.
    Make,
}

#[must_use]
pub fn rights(text: &str) -> Option<BTreeSet<May>> {
    let Rights { permissions: may } = serde_json::from_str(text).ok()?;
    let all = [
        (May::Administer, may.administers.has),
        (May::Change, may.edits.has && may.comments.has && may.moves.has),
        (May::Rank, may.ranks.has),
        (May::Assign, may.assigns.has),
        (May::Make, may.makes.has),
    ];
    Some(
        { all.into_iter() }
            .filter(|(_, has)| *has)
            .map(|(may, _)| may)
            .collect(),
    )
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
            with_code(&of.to_string(), &ferry_by_key(), "ferry-7Q2K").unwrap()
        };
        let ferry = Shown {
            id: 10041,
            key: "FERRY".to_owned(),
            name: "Ferry app".to_owned(),
            is_in_name: false,
        };
        for has in ["ferry-7Q2K", "Boats.\r\nFERRY-7q2k", "For us (ferry-7Q2K)."] {
            assert_eq!(found("FERRY", has).as_ref(), Some(&ferry), "{has}");
        }
        for has_not in ["", "ferry-7Q2", "ferry-7Q2K9", "the-ferry-7Q2K", "ferry 7Q2K"] {
            assert_eq!(found("FERRY", has_not), None, "{has_not}");
        }
        assert_eq!(found("QUAY", "ferry-7Q2K"), None);
        assert_eq!(
            with_code(r#"{"values": []}"#, &ferry_by_key(), "ferry-7Q2K"),
            Some(None)
        );
        assert_eq!(with_code("<html>", &ferry_by_key(), "ferry-7Q2K"), None);
    }

    fn ferry_by_key() -> Named {
        Named::Key("FERRY".to_owned())
    }

    #[test]
    fn a_space_that_is_here_is_found_by_its_id_whatever_its_key_is_by_now() {
        let of = r#"{"values": [{"id": "10041", "key": "BOATS", "name": "Ferry app", "description": "ferry-7Q2K"}]}"#;
        let found = |named: &Named| with_code(of, named, "ferry-7Q2K").unwrap().map(|one| one.key);
        assert_eq!(found(&Named::Space(10041)).as_deref(), Some("BOATS"));
        assert_eq!(found(&Named::Space(10042)), None);
        assert_eq!(found(&ferry_by_key()), None);
    }

    #[test]
    fn a_code_in_the_name_counts_too_and_is_no_part_of_it() {
        let found = |name: &str, description: &str| {
            let of = serde_json::json!({"values": [{
                "id": "10041", "key": "FERRY", "name": name, "description": description,
            }]});
            let found = with_code(&of.to_string(), &ferry_by_key(), "ferry-7Q2K").unwrap();
            found.map(|one| (one.name, one.is_in_name))
        };
        let ferry = |is_in_name| Some(("Ferry app".to_owned(), is_in_name));
        for name in [
            "Ferry app ferry-7Q2K",
            "Ferry app  FERRY-7q2k",
            "Ferry app (ferry-7Q2K)",
            "Ferry app - ferry-7Q2K",
            "Ferry app/ferry-7Q2K",
            "ferry-7Q2K: Ferry app",
        ] {
            assert_eq!(found(name, ""), ferry(true), "{name}");
            // The description says it first, and the name is without it all the same.
            assert_eq!(found(name, "ferry-7Q2K"), ferry(false), "{name}");
        }
        // One of before is no code of theirs, and no part of the name either.
        assert_eq!(found("Ferry app ferry-4M7X", "ferry-7Q2K"), ferry(false));
        for has_not in ["Ferry app ferry-4M7X", "Ferry app-ferry-7Q2K"] {
            assert_eq!(found(has_not, ""), None, "{has_not}");
        }
        assert_eq!(found("ferry-7Q2K", ""), Some(("FERRY".to_owned(), true)));
        assert_eq!(super::name("フェリーferry-7Q2K", "FERRY"), "フェリー");
        for own in ["Ferry app -", "Roadmap-FY26", "Sprint-24Q4 (two)"] {
            assert_eq!(super::name(own, "FERRY"), own);
        }
    }
}
