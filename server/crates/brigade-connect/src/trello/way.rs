//! The way in: which boards the server's account was added to, by whom, and whose board one is.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use brigade_board::change::MAX_LABEL;
use brigade_board::time::Instant;
use serde::Deserialize;

use super::{Member, TRELLO, or_none};
use crate::arrive::{name_of, person_name};

/// The longest name of a board or of a workspace that is shown.
const MOST_NAME: usize = 120;

members!(Account { id: String, name = "fullName": String, username: String });
members!(OfAccount {
    id: String,
    name: String,
    link = "shortUrl": String,
    workspace = "idOrganization": String,
    organization: super::Workspace,
    maker = "idMemberCreator": String,
    lists: Vec<OfList>,
    closed: bool,
    active = "dateLastActivity": String,
    members = "memberships": Vec<Rank>,
    prefs: Prefs,
});
members!(Prefs { sees = "permissionLevel": String, joins = "selfJoin": bool });
members!(OfMember { id: String, boards: Vec<OfAccount>, workspaces = "organizations": Vec<OfWorkspace> });
members!(OfWorkspace {
    id: String,
    name = "displayName": String,
    link = "url": String,
    maker = "idMemberCreator": String,
    has = "premiumFeatures": Vec<String>,
    members = "memberships": Vec<Rank>,
});
members!(OfList {
    id: String,
    name: String,
    closed: bool,
    pos: f64
});
members!(OfBoard {
    id: String,
    name: String
});
members!(Entry {
    is = "type": String,
    date: String,
    by = "idMemberCreator": String,
    creator = "memberCreator": Member,
    data: What,
});
members!(What {
    member = "idMemberAdded": String,
    list: OfBoard,
    old: Old,
});
members!(Old { name: Option<String> });
members!(Rank { member = "idMember": String, is = "memberType": String, deactivated: bool });
members!(Token { permissions: Vec<Permission>, ends = "dateExpires": String });
members!(Permission { of = "modelType": String, read: bool, write: bool });
members!(Of { id: String });
members!(OfCall { id: String, board = "idModel": String, calls = "callbackURL": String, active: bool });
members!(Call {
    action: Told,
    model: Of
});
members!(Told { data: OfWhat });
members!(OfWhat { board: Of, card: Of });

/// That Trello calls an address for a board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calls {
    pub id: String,
    pub board: String,
    pub calls: String,
    /// It stops after a month of calls that nobody answered.
    pub is_active: bool,
}

/// Where Trello calls, and for what.
#[must_use]
pub fn calls(text: &str) -> Option<Vec<Calls>> {
    let all: Vec<OfCall> = parsed(text)?;
    let all = all.into_iter().filter(|one| super::asks::is_id(&one.id));
    let one = |one: OfCall| Calls {
        id: one.id,
        board: one.board,
        calls: one.calls,
        is_active: one.active,
    };
    Some(all.map(one).collect())
}

/// Of which board a call is, and of which card where it is of one.
#[must_use]
pub fn called(text: &str) -> Option<(String, Option<String>)> {
    let of: Call = parsed(text)?;
    let is_id = |id: &String| super::asks::is_id(id);
    // One that is told of a card's move to another board has that one in it.
    let board = Some(of.model.id)
        .filter(is_id)
        .or(Some(of.action.data.board.id).filter(is_id))?;
    Some((board, Some(of.action.data.card.id).filter(is_id)))
}

/// The account that a key and a token are of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub username: String,
}

/// A workspace that the account is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub link: String,
    /// The ids of those who look after it.
    pub admins: BTreeSet<String>,
    /// How many people are in it, the account among them.
    pub members: usize,
    /// Whether nothing is paid for it. Everybody in such a one looks after it, and nobody can change that.
    pub is_free: bool,
}

/// A board that the account sees: it is on it, or in its workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub id: String,
    pub name: String,
    pub link: String,
    /// The id of its workspace and its name, both empty where it is in none.
    pub workspace: String,
    pub workspace_name: String,
    /// Whether the account made it itself, or Trello made it for the account: such a one is nobody's.
    pub is_own: bool,
    /// Its open lists: the id and the name of each, as it stands there.
    pub lists: Vec<(String, String)>,
    pub is_closed: bool,
    /// Whether the account is among the board's own members. What it may see besides, it sees through its workspace.
    pub is_on: bool,
    /// Whether it can change things there: as one of its members who may, or because everybody in the workspace may.
    pub can_change: bool,
    /// Who is on it, by their ids, and whether everybody in its workspace can read it too, or anybody at all.
    pub members: BTreeSet<String>,
    pub readers: Readers,
    /// What is another when something on it was changed: when that was, and how its lists stand, which no time says.
    pub as_it_is: String,
}

/// Who can read a board beside its own members.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readers {
    Nobody,
    Workspace,
    Anybody,
}

/// How the account came onto a board, or into a workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Added {
    By(String, Instant),
    /// It went there by itself.
    Itself,
    /// The board's history does not say.
    Unknown,
}

impl Added {
    /// Whether the account stands on the board as it did then: whoever added it can have another name by now.
    #[must_use]
    pub fn is_same(&self, then: &Self) -> bool {
        match (self, then) {
            (Self::By(_, at), Self::By(_, then)) => at == then,
            _ => self == then,
        }
    }
}

/// What a token may do on the boards that its account is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
    pub reads: bool,
    pub writes: bool,
    /// When it ends, for one that does.
    pub ends: Option<Instant>,
}

fn parsed<'de, T: Deserialize<'de>>(text: &'de str) -> Option<T> {
    serde_json::from_str(text).ok()
}

/// Whose key and token were taken; none for an answer that does not say.
#[must_use]
pub fn account(text: &str) -> Option<Own> {
    let of: Account = parsed(text)?;
    super::asks::is_id(&of.id).then(|| Own {
        name: name_of(&of.name, MAX_LABEL, &of.username),
        id: of.id,
        username: of.username,
    })
}

#[must_use]
pub fn allowance(text: &str) -> Option<Allowance> {
    let of: Token = parsed(text)?;
    let may = |does: fn(&Permission) -> bool| of.permissions.iter().any(|one| one.of == "Board" && does(one));
    Some(Allowance {
        reads: may(|one| one.read),
        writes: may(|one| one.write),
        ends: Instant::parse(&of.ends),
    })
}

/// Of a board as it is, all that no time says: its name, and how its lists stand. None for an answer that does not say.
#[must_use]
pub fn its_lists(text: &str) -> Option<String> {
    parsed(text).as_ref().map(lists_of)
}

/// The same of what [`Seen::as_it_is`] says.
#[must_use]
pub fn lists_in(as_it_is: &str) -> &str {
    as_it_is.split_once('\n').map_or("", |(_, lists)| lists)
}

fn as_it_is(of: &OfAccount) -> String {
    format!("{}\n{}", of.active, lists_of(of))
}

fn lists_of(of: &OfAccount) -> String {
    let mut lists: Vec<&OfList> = of.lists.iter().collect();
    lists.sort_by(|a, b| a.id.cmp(&b.id));
    let mut is = of.name.clone();
    for list in lists {
        let _ = write!(is, "\n{} {} {} {}", list.id, list.closed, list.pos, list.name);
    }
    is
}

/// The boards that the account is on, and the workspaces that it is in. None of either is among them that it made itself, or that
/// Trello made for it.
#[must_use]
pub fn boards(text: &str, account: &str) -> Option<(Vec<Seen>, Vec<Workspace>)> {
    let of: OfMember = parsed(text)?;
    if !super::asks::is_id(&of.id) {
        return None;
    }
    let theirs = |one: &OfWorkspace| super::asks::is_id(&one.id) && one.maker != account;
    let workspaces = of.workspaces.into_iter().filter(theirs).map(|one| Workspace {
        name: name_of(&one.name, MOST_NAME, TRELLO.name),
        link: one.link,
        members: there(&one.members).count(),
        admins: there(&one.members)
            .filter(|rank| rank.is == "admin")
            .map(|rank| rank.member.clone())
            .collect(),
        is_free: one.has.iter().any(|has| has == "isFree"),
        id: one.id,
    });
    Some((seen(of.boards, account), workspaces.collect()))
}

/// The boards of a workspace that the account is in. A private one that nobody added it to is not among them, though whoever looks
/// after a workspace can be shown those as well: what decides is who is on the board.
#[must_use]
pub fn boards_of(text: &str, account: &str) -> Option<Vec<Seen>> {
    Some(seen(parsed(text)?, account))
}

/// One board as the account sees it: none where it is private and the account is not on it, whatever Trello shows it there.
#[must_use]
pub fn one(text: &str, account: &str) -> Option<Option<Seen>> {
    Some(seen(vec![parsed(text)?], account).pop())
}

fn there(ranks: &[Rank]) -> impl Iterator<Item = &Rank> {
    ranks.iter().filter(|rank| !rank.deactivated)
}

fn seen(all: Vec<OfAccount>, account: &str) -> Vec<Seen> {
    let boards = all.into_iter().filter(|of| super::asks::is_id(&of.id));
    let boards = boards.map(|of| {
        let its = there(&of.members).find(|rank| rank.member == account);
        let readers = match of.prefs.sees.as_str() {
            "public" => Readers::Anybody,
            "org" | "enterprise" => Readers::Workspace,
            _ => Readers::Nobody,
        };
        Seen {
            is_closed: of.closed,
            as_it_is: as_it_is(&of),
            name: name_of(&of.name, MOST_NAME, TRELLO.name),
            workspace_name: name_of(&of.organization.name, MOST_NAME, ""),
            is_own: of.maker == account,
            is_on: its.is_some(),
            can_change: its.map_or(readers != Readers::Nobody && of.prefs.joins, |its| {
                its.is != "observer"
            }),
            members: there(&of.members).map(|rank| rank.member.clone()).collect(),
            readers,
            link: of.link,
            workspace: of.workspace,
            lists: of
                .lists
                .into_iter()
                .filter(|list| !list.closed)
                .map(|list| (list.id, list.name))
                .collect(),
            id: of.id,
        }
    });
    boards
        .filter(|board| board.is_on || board.readers != Readers::Nobody)
        .collect()
}

/// How the account came onto a board, or into a workspace: the last time counts, because it can have been taken off between.
#[must_use]
pub fn added(text: &str, account: &str) -> Option<Added> {
    let all: Vec<Entry> = parsed(text)?;
    let adds = ["addMemberToBoard", "addMemberToOrganization"];
    let last = all
        .into_iter()
        .find(|entry| adds.contains(&entry.is.as_str()) && entry.data.member == account);
    Some(match last {
        None => Added::Unknown,
        Some(entry) if entry.by == account => Added::Itself,
        Some(entry) => match Instant::parse(&entry.date) {
            Some(at) => Added::By(person_name(&entry.creator.into(), TRELLO), at),
            None => Added::Unknown,
        },
    })
}

/// What the end of a word is made of: no letter that looks like another or like a digit.
pub const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Whether a list's name has the form of our words, one that was given to any team at any time: letters and digits with hyphens,
/// and at the end four of [`LETTERS`], a digit and a letter in turn, as in `ferry-7Q2K`. However it was typed. Names that people
/// give their own lists, such as "Sprint-24Q4" or "Roadmap-FY26", do not end like that.
#[must_use]
pub fn has_our_form(name: &str) -> bool {
    let Some((team, end)) = name.trim().rsplit_once('-') else {
        return false;
    };
    let is_team = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    let ends = |(nth, byte): (usize, u8)| {
        LETTERS.contains(&byte.to_ascii_uppercase()) && byte.is_ascii_digit() == (nth % 2 == 0)
    };
    !team.is_empty() && team.bytes().all(is_team) && end.len() == 4 && end.bytes().enumerate().all(ends)
}

/// The word for a team: its name, and four signs by chance, a digit and a letter in turn.
#[must_use]
pub fn word(team: &str, chance: [u8; 4]) -> String {
    let (digits, letters) = LETTERS.split_at(8);
    let end = chance.iter().enumerate().map(|(nth, byte)| {
        let of = if nth % 2 == 0 { digits } else { letters };
        char::from(of[usize::from(*byte) % of.len()])
    });
    format!("{team}-{}", end.collect::<String>())
}

/// Whether a list's name is a word that we gave: however it was typed.
#[must_use]
pub fn is_word(name: &str, word: &str) -> bool {
    name.trim().eq_ignore_ascii_case(word)
}

/// Who gave a list its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub name: String,
    pub at: Option<Instant>,
}

/// The member who gave a list this name: whoever did so last. None where the history does not say.
#[must_use]
pub fn who_named(text: &str, list: &str, word: &str) -> Option<Named> {
    let all: Vec<Entry> = parsed(text)?;
    let named = |entry: &Entry| entry.is == "createList" || entry.data.old.name.is_some();
    all.into_iter()
        .find(|entry| entry.data.list.id == list && named(entry))
        .filter(|entry| !entry.by.is_empty() && is_word(&entry.data.list.name, word))
        .map(|entry| Named {
            id: entry.by,
            name: person_name(&entry.creator.into(), TRELLO),
            at: Instant::parse(&entry.date),
        })
}

/// Whether a member is one of those who look after the board.
#[must_use]
pub fn looks_after(text: &str, member: &str) -> bool {
    parsed::<Vec<Rank>>(text)
        .unwrap_or_default()
        .iter()
        .any(|one| one.member == member && one.is == "admin" && !one.deactivated)
}

/// Whether an account is on the board, by what each member may do there.
#[must_use]
pub fn is_on(text: &str, account: &str) -> Option<bool> {
    let all: Vec<Rank> = parsed(text)?;
    Some(all.iter().any(|one| one.member == account && !one.deactivated))
}

/// Whether an account may do no more on a board than look at it.
#[must_use]
pub fn only_looks(text: &str, account: &str) -> Option<bool> {
    let all: Vec<Rank> = parsed(text)?;
    Some(
        all.iter()
            .any(|one| one.member == account && one.is == "observer"),
    )
}

/// How many things a page has, and the oldest one's id, from which the next page goes on.
#[must_use]
pub fn page(text: &str) -> Option<(usize, Option<String>)> {
    let all: Vec<Of> = parsed(text)?;
    // An id begins with the second in which its thing was made, so the oldest one's is the least.
    Some((all.len(), all.into_iter().map(|of| of.id).min()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const US: &str = "aaaaaaaaaaaaaaaaaaaaaa01";
    const KIM: &str = "aaaaaaaaaaaaaaaaaaaaaa02";
    const LIST: &str = "6b34504e6d0b2f9883bc1368";

    #[test]
    fn a_board_that_somebody_else_made_is_told_from_the_accounts_own() {
        let on = json!([{"idMember": US, "memberType": "normal"}, {"idMember": KIM, "memberType": "admin"}]);
        let board = |maker: &str| {
            json!({"id": "6b3444be92b17fd20739d7ca", "name": " Ferry\napp ", "shortUrl": "https://trello.com/b/x",
                "idOrganization": "cccccccccccccccccccccccc", "organization": {"displayName": "Strait Ferries"},
                "idMemberCreator": maker, "lists": [{"id": LIST, "name": "Ideas"}], "memberships": on,
                "prefs": {"permissionLevel": "private", "selfJoin": true}})
        };
        let nowhere = json!({"id": "6b3444be92b17fd20739d7cb", "name": "", "idOrganization": null, "organization": null,
            "memberships": [{"idMember": US, "memberType": "observer"}]});
        let workspace = |id: &str, maker: Value, has: Value| {
            json!({"id": id, "displayName": "Strait Ferries", "url": "https://trello.com/w/x", "idMemberCreator": maker,
                "premiumFeatures": has, "memberships": on})
        };
        let text = json!({"id": US, "boards": [board(KIM), board(US), nowhere, {"id": "../me"}], "organizations": [
            workspace("cccccccccccccccccccccccc", Value::Null, json!(["isFree"])),
            workspace("dddddddddddddddddddddddd", json!(US), json!([])), workspace("../me", json!(KIM), json!([]))]});
        let (seen, workspaces) = boards(&text.to_string(), US).unwrap();
        assert_eq!(seen.len(), 3, "an id that is none goes into no address");
        assert_eq!((seen[0].name.as_str(), seen[0].is_own), ("Ferry app", false));
        assert_eq!(seen[0].workspace_name, "Strait Ferries");
        assert_eq!(seen[0].lists, [(LIST.to_owned(), "Ideas".to_owned())]);
        assert_eq!(
            (seen[0].is_on, seen[0].can_change, seen[0].members.len()),
            (true, true, 2)
        );
        assert!(seen[1].is_own);
        assert_eq!(
            (seen[2].name.as_str(), seen[2].workspace_name.as_str()),
            ("Trello", "")
        );
        assert!(!seen[2].can_change, "an observer");
        let [only] = &workspaces[..] else {
            panic!("the account's own workspace is nobody's: {workspaces:?}")
        };
        assert_eq!(
            (only.name.as_str(), only.members, only.is_free),
            ("Strait Ferries", 2, true)
        );
        assert_eq!(only.admins, [KIM.to_owned()].into());
        for not in ["", "{}", "[]", "invalid token"] {
            assert_eq!(boards(not, US), None);
        }
    }

    /// Whoever looks after a paid workspace can be shown its private boards. What decides is who is on the board.
    #[test]
    fn a_private_board_that_nobody_added_the_account_to_is_not_seen() {
        let board = |sees: &str, joins: bool, on: &[&str]| {
            let on: Vec<Value> = on
                .iter()
                .map(|who| json!({"idMember": who, "memberType": "normal"}))
                .collect();
            json!({"id": "6b3444be92b17fd20739d7ca", "name": "Ferry app", "memberships": on,
                "prefs": {"permissionLevel": sees, "selfJoin": joins}})
        };
        let sees = |board: Value| {
            let all = boards_of(&json!([board]).to_string(), US).unwrap();
            let alone = one(&board.to_string(), US).unwrap();
            assert_eq!(all.first(), alone.as_ref());
            alone.map(|seen| (seen.is_on, seen.can_change, seen.readers))
        };
        assert_eq!(sees(board("private", true, &[KIM])), None);
        assert_eq!(
            sees(board("", true, &[KIM])),
            None,
            "one that does not say is taken for private"
        );
        assert_eq!(
            sees(board("private", false, &[KIM, US])),
            Some((true, true, Readers::Nobody))
        );
        assert_eq!(
            sees(board("org", true, &[KIM])),
            Some((false, true, Readers::Workspace))
        );
        assert_eq!(
            sees(board("org", false, &[KIM])),
            Some((false, false, Readers::Workspace))
        );
        assert_eq!(
            sees(board("public", false, &[KIM])),
            Some((false, false, Readers::Anybody))
        );
        let gone = json!({"id": "6b3444be92b17fd20739d7ca", "prefs": {"permissionLevel": "private"},
            "memberships": [{"idMember": US, "memberType": "normal", "deactivated": true}]});
        assert_eq!(sees(gone), None);
    }

    #[test]
    fn a_name_that_we_gave_is_told_by_its_form() {
        for ours in ["ferry-7Q2K", " ferry-7q2k ", "brigade-2A3B", "north-gate-2-9Z9Z"] {
            assert!(has_our_form(ours), "{ours}");
        }
        for byte in 0..=u8::MAX {
            assert!(has_our_form(&word("ferry", [byte; 4])), "{byte}");
        }
        assert_eq!(word("ferry", [0; 4]), "ferry-2A2A");
        for not in [
            "Done",
            "Sign-ups",
            "Road-maps",
            "Plan-2345",
            "Week-10B2",
            "Sprint-24Q4",
            "Roadmap-FY26",
            "Release-24H2",
            "To do-7Q2K",
            "-7Q2K",
            "7Q2K",
            "ferry-7Q2",
            "ferry 7Q2K",
            "",
        ] {
            assert!(!has_our_form(not), "{not}");
        }
    }

    #[test]
    fn who_added_the_account_is_the_last_who_did() {
        let entry = |by: &str, name: &str, whom: &str, date: &str| {
            json!({"type": "addMemberToBoard", "date": date, "idMemberCreator": by, "data": {"idMemberAdded": whom},
                "memberCreator": {"id": by, "fullName": name, "username": "kimortiz"}})
        };
        let of = |all: serde_json::Value| added(&all.to_string(), US).unwrap();
        let (new, old) = ("2026-12-30T00:25:22.701Z", "2026-12-29T00:00:00.000Z");
        let by = |name: &str, at: &str| Added::By(name.to_owned(), Instant::parse(at).unwrap());
        assert_eq!(
            of(json!([
                entry(KIM, "Kim Ortiz", US, new),
                entry(KIM, "Sam", US, old)
            ])),
            by("Kim Ortiz", new)
        );
        assert_eq!(of(json!([entry(KIM, "", US, new)])), by("kimortiz", new));
        assert_eq!(
            of(json!([entry(US, "Us", US, new), entry(KIM, "Kim", US, old)])),
            Added::Itself
        );
        assert_eq!(of(json!([entry(KIM, "Kim", KIM, new)])), Added::Unknown);
        assert_eq!(of(json!([entry(KIM, "Kim", US, "")])), Added::Unknown);
    }

    #[test]
    fn a_word_counts_from_whoever_looks_after_the_board() {
        let made = json!({"type": "createList", "idMemberCreator": KIM,
            "data": {"list": {"id": LIST, "name": "Ferry-7q2k "}}});
        let renamed = |by: &str, name: &str| {
            json!({"type": "updateList", "idMemberCreator": by,
                "data": {"list": {"id": LIST, "name": name}, "old": {"name": "Before"}}})
        };
        let moved = json!({"type": "updateList", "idMemberCreator": "x",
            "data": {"list": {"id": LIST, "name": "ferry-7Q2K"}, "old": {"pos": 1}}});
        let of =
            |all: serde_json::Value| who_named(&all.to_string(), LIST, "ferry-7Q2K").map(|named| named.id);
        assert_eq!(of(json!([moved, made])).as_deref(), Some(KIM));
        assert_eq!(
            of(json!([renamed("y", "ferry-7Q2K"), made])).as_deref(),
            Some("y")
        );
        assert_eq!(of(json!([renamed("y", "Else"), made])), None);
        assert_eq!(of(json!([moved])), None, "the history does not reach back so far");

        let ranks = |is: &str, gone: bool| {
            json!([{"idMember": KIM, "memberType": is, "deactivated": gone}]).to_string()
        };
        assert!(looks_after(&ranks("admin", false), KIM));
        assert!(!looks_after(&ranks("admin", false), US));
        assert!(!looks_after(&ranks("normal", false), KIM));
        assert!(!looks_after(&ranks("admin", true), KIM));
        assert!(!looks_after("not found", KIM));
        assert_eq!(is_on(&ranks("normal", false), KIM), Some(true));
        assert_eq!(is_on(&ranks("normal", false), US), Some(false));
        assert_eq!(is_on(&ranks("normal", true), KIM), Some(false));
        assert_eq!(is_on("not found", KIM), None);
    }

    #[test]
    fn a_token_says_what_it_may() {
        let of = |write: bool, ends: serde_json::Value| {
            allowance(
                &json!({"dateExpires": ends, "permissions": [
                    {"modelType": "Board", "read": true, "write": write},
                    {"modelType": "Organization", "read": true, "write": true}]})
                .to_string(),
            )
            .unwrap()
        };
        assert_eq!(
            (of(true, json!(null)).writes, of(true, json!(null)).ends),
            (true, None)
        );
        assert!(!of(false, json!(null)).writes);
        assert!(of(false, json!("2027-01-30T00:00:00.000Z")).ends.is_some());
        assert_eq!(
            page(r#"[{"id":"b"},{"id":"a"}]"#),
            Some((2, Some("a".to_owned())))
        );
        assert_eq!(page("[]"), Some((0, None)));
        assert_eq!(page("no"), None);
        assert_eq!(account(r#"{"id":"x","username":"y"}"#), None);
        assert_eq!(
            account(&json!({"id": US, "username": "brigadesync"}).to_string())
                .unwrap()
                .name,
            "brigadesync"
        );
    }
}
