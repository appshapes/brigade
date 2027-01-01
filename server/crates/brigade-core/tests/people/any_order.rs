//! Who owns a team after anything in any order: members come, leave, sign in and are put out, persons are joined and
//! parted, and owners are made and unmade, by whoever tries. After each act three things hold: nobody has an owner's
//! place without a word that gives it, a team keeps an owner who can act, and a server from before several owners finds
//! nobody in `created_by` who is none.
//!
//! The acts are drawn from a number, so a team that fails is the same team the next time. `ANY_ORDER_TEAMS` says how many
//! there are.

use std::collections::BTreeSet;

use brigade_core::access::{Act, Identity, Invitation};
use brigade_core::owners::Asked;
use brigade_core::people::{Confirmation, Parted, listing};

use super::access::with_a_board;
use super::*;

const ACCOUNTS: [&str; 4] = ["ann", "ben", "cas", "dee"];
const LABELS: [&str; 4] = ["dana", "sam", "kim", "lee"];
const TEAMS: u64 = 300;
const ACTS: usize = 60;
const MOST_MEMBERS: usize = 8;

pub(super) struct Any(pub(super) u64);

impl Any {
    pub(super) fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % end
    }

    pub(super) fn of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }

    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }
}

fn of_member(who: &Member) -> String {
    format!("the installation {}", who.principal)
}

fn of_account(name: &str) -> String {
    format!("the account {name}")
}

/// The link that an answer has: there is none for whoever needs none.
fn link_in(answer: &Value) -> Option<String> {
    let link = answer.get("link")?.as_str().unwrap();
    Some(sha256_hex(link.split_once('#').unwrap().1))
}

/// Who has an owner's place: active installations, and accounts that are let in.
fn owners(rig: &Rig) -> BTreeSet<String> {
    let team = &rig.state.teams[&rig.team];
    let members = team.members.keys();
    let members = members.filter(|of| team.active(of) && team.is_owner_installation(of));
    let accounts = ACCOUNTS.into_iter().filter(|name| {
        let account = Identity::new("google", name, name, "").account;
        let let_in = team.let_in(&account);
        let_in.is_some_and(|account| team.is_owner_person(&account.person_id))
    });
    members
        .map(|of| format!("the installation {of}"))
        .chain(accounts.map(of_account))
        .collect()
}

/// Who may have an owner's place after an act that had it not before.
enum May {
    /// These alone.
    Only(Vec<String>),
    /// Whoever an owner's word gives it to, when an owner asked.
    ByAnOwner,
    /// Whoever turns out to be at an owner's installation, or signs in from their own as an owner.
    BySigningIn,
}

struct Done {
    what: String,
    answer: Result<Value, Error>,
    may: May,
    /// Whether whoever asked was an owner.
    by_owner: bool,
    /// The last owner may leave a team.
    leaves: bool,
}

/// Does one thing that somebody could, whether they may or not.
#[allow(clippy::too_many_lines)] // One arm for each thing.
fn act(rig: &mut Rig, any: &mut Any, all: &mut Vec<Member>, had: &BTreeSet<String>, nth: usize) -> Done {
    let (who, other, account) = (any.of(all), any.of(all), any.of(&ACCOUNTS));
    let persons: Vec<String> = rig.state.teams[&rig.team]
        .people
        .persons
        .keys()
        .cloned()
        .collect();
    let (one, into) = (any.of(&persons), any.of(&persons));
    let (in_the_app, yes) = (any.one_in(2), !any.one_in(3));
    let by = if in_the_app {
        of_account(account)
    } else {
        of_member(&who)
    };
    let by_owner = had.contains(&by);
    let team = rig.team.clone();
    let mut leaves = false;
    let mut may = May::Only(Vec::new());
    let (what, answer) = match any.below(17) {
        0 | 1 if all.len() < MOST_MEMBERS => {
            let label = any.of(&LABELS);
            all.push(rig.join(label));
            (format!("{label} joins"), Ok(Value::Null))
        }
        0 | 1 => {
            let label = any.of(&LABELS);
            // The owner who left with all that they had is one again.
            may = May::Only(vec![of_member(&who)]);
            let body = json!({"join_secret": rig.secret, "human_label": label});
            let answer = rig.call(Some(&who.credential), "/v1/team/join", &body);
            (format!("{} joins again as {label}", of_member(&who)), answer)
        }
        2 => {
            leaves = true;
            let answer = rig.of_member(&who, "/v1/team/leave", json!({}));
            (format!("{} leaves", of_member(&who)), answer)
        }
        3 | 4 => {
            let body = json!({"principal_ref": other.principal, "ban": any.one_in(4)});
            let answer = rig.of_member(&who, "/v1/team/revoke-member", body);
            (
                format!("{} puts out {}", of_member(&who), of_member(&other)),
                answer,
            )
        }
        5 if yes => {
            let answer = rig.of_member(&who, "/v1/team/rotate-secret", json!({}));
            if let Ok(answer) = &answer {
                rig.secret = text(answer, "join_secret");
            }
            (format!("{} changes the secret", of_member(&who)), answer)
        }
        5 => {
            let version = rig.state.teams[&team].secret_version;
            let body = json!({"joined_secret_version_lte": version});
            let answer = rig.of_member(&who, "/v1/team/revoke-member", body);
            (
                format!("{} puts out all up to {version}", of_member(&who)),
                answer,
            )
        }
        6 | 7 => {
            let list = listing(&rig.state.teams[&team], rig.now());
            let lines = list["waiting"].as_array().unwrap();
            let line = (yes && !lines.is_empty()).then(|| any.of(lines));
            if line.is_some() {
                may = May::ByAnOwner;
            }
            let asked = Confirmation {
                lines: line.iter().map(|line| text(line, "line")).collect(),
                all: line.is_none(),
                move_done: false,
            };
            let what = format!(
                "{by} says yes to {}",
                line.unwrap_or_else(|| json!("the whole list"))
            );
            let body = json!({"lines": asked.lines, "all": asked.all});
            let answer = if in_the_app {
                rig.act(account, &Act::Confirm(team, asked))
            } else {
                rig.of_member(&who, "/v1/board/confirm", body)
            };
            (what, answer)
        }
        8 => {
            may = May::ByAnOwner;
            let what = format!("{by} says that {one} is {into}");
            let answer = if in_the_app {
                rig.act(account, &Act::Join(team, into, one))
            } else {
                rig.of_member(&who, "/v1/board/join", json!({"into": into, "person_id": one}))
            };
            (what, answer)
        }
        9 => {
            let part = Act::Part(team, Parted::Installation(other.principal.clone()));
            let answer = if in_the_app {
                rig.act(account, &part)
            } else {
                rig.of_member(&who, "/v1/board/part", json!({"principal_ref": other.principal}))
            };
            (format!("{by} parts {}", of_member(&other)), answer)
        }
        10 | 11 => {
            if had.contains(&of_member(&who)) || had.contains(&of_account(account)) {
                may = May::BySigningIn;
            }
            let link = rig.of_member(&who, "/v1/board/open", json!({}));
            let answer = link.and_then(|answer| match link_in(&answer) {
                Some(link) => rig.sign_in(account, Some(&link)),
                None => Ok(answer),
            });
            (format!("{account} signs in from {}", of_member(&who)), answer)
        }
        12 => {
            let (name, person_id) = if yes {
                (format!("new {nth}"), String::new())
            } else {
                (String::new(), one)
            };
            let guest = any.of(&ACCOUNTS);
            let what = format!("{by} invites {name}{person_id}, and {guest} comes");
            // An owner lets somebody in as an owner who has not signed in yet.
            let is_owners = !person_id.is_empty() && rig.state.teams[&team].is_owner_person(&person_id);
            if by_owner && is_owners {
                may = May::Only(vec![of_account(guest)]);
            }
            let link = if in_the_app {
                let made = rig.act(account, &Act::Invite(team, Invitation { name, person_id }));
                made.map(|answer| Some(sha256_hex(&text(&answer, "link_secret"))))
            } else {
                let body = if yes {
                    json!({"name": name})
                } else {
                    json!({"person_id": person_id})
                };
                let made = rig.of_member(&who, "/v1/board/invite", body);
                made.map(|answer| link_in(&answer))
            };
            (what, link.and_then(|link| rig.sign_in(guest, link.as_deref())))
        }
        13 => {
            may = May::ByAnOwner;
            let body = json!({"principal_ref": other.principal});
            let answer = rig.of_member(&who, "/v1/team/transfer", body);
            let what = format!("{} hands the team to {}", of_member(&who), of_member(&other));
            return Done {
                what,
                answer,
                may,
                by_owner: had.contains(&of_member(&who)),
                leaves,
            };
        }
        14 | 15 => {
            if yes {
                may = May::ByAnOwner;
            }
            let what = format!("{by} says of {one} that they are an owner: {yes}");
            let asked = Asked {
                person_id: one.clone(),
                principal_ref: String::new(),
                owner: yes,
            };
            let answer = if in_the_app {
                rig.act(account, &Act::Owner(team, asked))
            } else {
                rig.of_member(&who, "/v1/board/owner", json!({"person_id": one, "owner": yes}))
            };
            (what, answer)
        }
        _ => {
            let what = format!("{by} removes {one}");
            let answer = if in_the_app {
                rig.act(account, &Act::Remove(team, one))
            } else {
                rig.of_member(&who, "/v1/board/remove", json!({"person_id": one}))
            };
            (what, answer)
        }
    };
    Done {
        what,
        answer,
        may,
        by_owner,
        leaves,
    }
}

/// What is wrong with the team now, if anything.
fn fault(rig: &Rig, had: &BTreeSet<String>, done: &Done) -> Option<String> {
    let has = owners(rig);
    if done
        .answer
        .as_ref()
        .is_err_and(|error| error.code == Code::Internal)
    {
        return Some("the server broke".into());
    }
    let is_given = |one: &String| match &done.may {
        May::Only(these) => these.contains(one),
        May::ByAnOwner => done.by_owner,
        May::BySigningIn => true,
    };
    if let Some(one) = has.difference(had).find(|one| !is_given(one)) {
        return Some(format!("{one} got an owner's place"));
    }
    if !had.is_empty() && has.is_empty() && !done.leaves {
        return Some("no owner is left who can act".into());
    }
    let team = &rig.state.teams[&rig.team];
    let before = &team.created_by;
    if team.active(before) && !team.is_owner_installation(before) {
        return Some(format!("a server from before takes {before} for the owner"));
    }
    let is_nobodys = team
        .owner()
        .is_some_and(|owner| !team.people.ties.get(owner).is_some_and(|tie| tie.confirmed));
    let has_installation = has.iter().any(|one| one.starts_with("the installation"));
    (has_installation && !team.active(before) && !is_nobodys)
        .then(|| "a server from before finds no owner, and one has an installation".into())
}

#[test]
fn a_team_has_the_owners_that_somebody_named_after_anything_in_any_order() {
    let teams = std::env::var("ANY_ORDER_TEAMS").ok();
    let teams = teams.map_or(TEAMS, |teams| teams.parse().unwrap());
    let mut did = 0;
    for seed in 1..=teams {
        let mut any = Any(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut rig, dana, sam) = with_a_board();
        let mut all = vec![dana, sam];
        let mut said = Vec::new();
        for nth in 0..ACTS {
            rig.clock += 5;
            let had = owners(&rig);
            if had.is_empty() {
                break;
            }
            let done = act(&mut rig, &mut any, &mut all, &had, nth);
            did += usize::from(done.answer.is_ok());
            let refused = done.answer.as_ref().err().map(|error| &error.message);
            said.push(format!("{} {}", done.what, refused.map_or("", |_| "(refused)")));
            if let Some(fault) = fault(&rig, &had, &done) {
                panic!("team {seed}: {fault}\nhad: {had:#?}\n{}", said.join("\n"));
            }
        }
        rig.done();
    }
    assert!(did > 0, "nothing was done");
}
