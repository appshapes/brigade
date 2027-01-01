//! Who may open the board in a browser: the links, whom an account is, and everything that ends either. Every test
//! also holds that the log alone gives the same state.

use std::collections::BTreeSet;

use brigade_core::access::{
    Act, Identity, Invitation, MAX_LINKS, MAX_NOTES_AWAY, MAX_STAR_BYTES, MAX_STARS, SignIn, act, look,
    refuse, sign_in,
};
use brigade_core::people::{Confirmation, Parted};
use brigade_core::trials::{For, TIMELINE, TRIALS};
use brigade_core::{Outcome, remove_team, take_back};

use super::*;

/// What the server keeps of a link: a member's command is given the whole of it, and an act of the app's its secret.
fn secret_of(answer: &Value) -> String {
    match answer.get("link").and_then(Value::as_str) {
        Some(link) => sha256_hex(
            link.strip_prefix("https://brigade.example.com/app/join#")
                .unwrap(),
        ),
        None => sha256_hex(&text(answer, "link_secret")),
    }
}

pub(crate) fn reason(error: &Error) -> &str {
    error.details.get("reason").map_or("", String::as_str)
}

impl Rig {
    pub(crate) fn of_member(&mut self, who: &Member, path: &str, mut body: Value) -> Result<Value, Error> {
        body["team_ref"] = json!(self.team);
        self.call(Some(&who.credential), path, &body)
    }

    pub(crate) fn took(&mut self, outcome: Outcome) -> Value {
        self.log.extend(outcome.entry.into_iter().chain(outcome.more));
        outcome.result
    }

    /// The installation's own link, as its hash; none when it needs none.
    pub(crate) fn open(&mut self, who: &Member) -> Option<String> {
        let answer = self.of_member(who, "/v1/board/open", json!({})).unwrap();
        answer.get("link").map(|_| secret_of(&answer))
    }

    fn invite(&mut self, who: &Member, name: &str) -> String {
        let answer = self.of_member(who, "/v1/board/invite", json!({"name": name}));
        secret_of(&answer.unwrap())
    }

    /// Signs an account of that name in, in a browser of the same name.
    pub(crate) fn sign_in(&mut self, account: &str, link: Option<&str>) -> Result<Value, Error> {
        self.signs(account, link, None)
    }

    fn signs(&mut self, account: &str, link: Option<&str>, added_to: Option<&str>) -> Result<Value, Error> {
        let who = SignIn {
            identity: Identity::new("google", account, account, &format!("{account}@example.com")),
            link: link.map(str::to_owned),
            added_to: added_to.map(str::to_owned),
            had: None,
            browser: format!("browser of {account}"),
        };
        let now = self.now();
        let outcome = sign_in(&mut self.state, &who, now, &mut self.entropy)?;
        Ok(self.took(outcome))
    }

    pub(crate) fn act(&mut self, account: &str, what: &Act) -> Result<Value, Error> {
        let (now, browser) = (self.now(), format!("browser of {account}"));
        let outcome = act(&mut self.state, Some(&browser), what, now, &mut self.entropy)?;
        Ok(self.took(outcome))
    }

    /// The person an account is in the team, when it is let in.
    pub(crate) fn person_of(&mut self, account: &str) -> Option<String> {
        let me = self.act(account, &Act::Me).ok()?;
        let teams = me["teams"].as_array().unwrap();
        teams.first().map(|team| text(team, "person_id"))
    }

    /// Whether no browser is of anybody whom a team lets in.
    fn is_nobody_in(&self) -> bool {
        let is_in = |account: &str| {
            self.state
                .teams
                .values()
                .any(|team| team.let_in(account).is_some())
        };
        !self
            .state
            .browsers
            .values()
            .any(|browser| is_in(&browser.account))
    }

    /// Signs an account in once more, by the link of another installation.
    pub(crate) fn signs_again(&mut self, account: &str, link: &str) {
        self.signs(account, Some(link), None).unwrap();
    }

    fn invite_by(&mut self, account: &str, name: &str) -> String {
        let asked = Invitation {
            name: name.to_owned(),
            person_id: String::new(),
        };
        let answer = self.act(account, &Act::Invite(self.team.clone(), asked));
        secret_of(&answer.unwrap())
    }

    /// Lets a new person in, invited by a member.
    pub(crate) fn lets_in(&mut self, who: &Member, name: &str) -> String {
        let link = self.invite(who, name);
        self.sign_in(name, Some(&link)).unwrap();
        self.person_of(name).unwrap()
    }

    pub(crate) fn revoke(&mut self, owner: &Member, what: Value) -> Value {
        self.of_member(owner, "/v1/team/revoke-member", what).unwrap()
    }

    pub(crate) fn rotate(&mut self, owner: &Member) {
        let rotated = self.of_member(owner, "/v1/team/rotate-secret", json!({}));
        self.secret = text(&rotated.unwrap(), "join_secret");
    }

    fn is_dead(&self, link: &str) -> bool {
        match look(&self.state, link, self.now()) {
            Ok(_) => false,
            Err(error) => {
                assert_eq!(error.code, Code::Conflict);
                // With a team that the operator removed goes what was known of its links.
                let known = self.state.teams.contains_key(&self.team);
                let is = ["link_used", "link_over"].contains(&reason(&error));
                assert_eq!(is, known, "{error}");
                true
            }
        }
    }

    /// One person of the owner's list.
    fn listed(&mut self, owner: &Member, person_id: &str) -> Value {
        let people = self.people(owner);
        let mut people = people["people"].as_array().unwrap().iter();
        people
            .find(|person| person["person_id"] == person_id)
            .cloned()
            .unwrap_or_default()
    }
}

/// A team that began here with its board, whose owner is Dana, and Sam beside her.
pub(crate) fn with_a_board() -> (Rig, Member, Member) {
    let (mut rig, dana) = Rig::new("dana");
    let sam = rig.join("sam");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "dana", None, Some("sam"))]);
    rig.clock = 300;
    (rig, dana, sam)
}

#[test]
fn an_invitation_lets_one_new_person_in_once() {
    let (mut rig, dana, sam) = with_a_board();
    let link = rig.invite(&sam, "Kim Lee");
    let page = look(&rig.state, &link, rig.now()).unwrap();
    assert_eq!(
        (&page["name"], &page["by"]["name"]),
        (&json!("Kim Lee"), &json!("sam"))
    );
    assert_eq!(page.get("installation"), None);
    // An account nobody knows is let in by the link and by nothing else.
    let error = rig.sign_in("kim", None).unwrap_err();
    assert_eq!(reason(&error), "unknown_account");
    assert!(rig.state.browsers.is_empty());
    let entries = rig.log.len();
    assert_eq!(rig.sign_in("kim", Some(&link)).unwrap()["let_in"], true);
    assert_eq!(rig.log.len(), entries + 1, "a sign-in is one entry");
    let kim = rig.person_of("kim").unwrap();
    // The board knows her by her name, and by nothing of the account.
    assert_eq!(rig.board().people.now(&kim).unwrap().name, "Kim Lee");
    assert!(rig.files().iter().all(|file| !file.content.contains("kim@")));
    // The link is spent, for her and for anyone.
    assert!(rig.is_dead(&link));
    for account in ["kim", "somebody"] {
        assert_eq!(
            reason(&rig.sign_in(account, Some(&link)).unwrap_err()),
            "link_used"
        );
    }
    // She signs in again with no link.
    assert_eq!(rig.sign_in("kim", None).unwrap()["let_in"], false);
    let listed = rig.listed(&dana, &kim);
    let account = &listed["accounts"][0];
    assert_eq!(
        (&account["address"], &account["invited_by"]["name"]),
        (&json!("kim@example.com"), &json!("sam"))
    );
    rig.done();
}

/// The server says of a link that it was used or that it is over, and not which of the ways it is over: for 30 days, on a
/// server that was started again too, and then as of one that never was.
#[test]
fn a_link_that_let_somebody_in_and_one_that_is_over_are_told_apart_for_a_while() {
    let (mut rig, _, sam) = with_a_board();
    let used = rig.invite(&sam, "Kim");
    rig.sign_in("kim", Some(&used)).unwrap();
    let ran_out = rig.invite(&sam, "Lee");
    rig.clock += 7 * 24 * 60 * 60;
    let withdrawn = rig.invite(&sam, "Max");
    let named = json!({"invitation_id": &withdrawn[..8]});
    rig.of_member(&sam, "/v1/board/withdraw", named).unwrap();
    let why = |rig: &Rig, link: &str| reason(&look(&rig.state, link, rig.now()).unwrap_err()).to_owned();
    let of = [
        (&used, "link_used"),
        (&ran_out, "link_over"),
        (&withdrawn, "link_over"),
    ];
    for (link, said) in of {
        assert_eq!(why(&rig, link), said);
    }
    assert_eq!(why(&rig, &"0".repeat(64)), "link_ended");
    // Nothing of whom a link was for is kept with it.
    let kept = serde_json::to_value(&rig.state.teams[&rig.team].access.spent).unwrap();
    let words: std::collections::BTreeSet<String> = kept
        .as_object()
        .unwrap()
        .values()
        .flat_map(|spent| spent.as_object().unwrap().keys().cloned())
        .collect();
    assert!(
        words.iter().all(|word| word == "used" || word == "until"),
        "{words:?}"
    );
    let again: State = serde_json::from_str(&serde_json::to_string(&rig.state).unwrap()).unwrap();
    rig.state = again;
    rig.clock += 30 * 24 * 60 * 60 - 1;
    assert_eq!(why(&rig, &withdrawn), "link_over");
    rig.clock += 1;
    for link in [&used, &ran_out, &withdrawn] {
        assert_eq!(why(&rig, link), "link_ended");
    }
    let own = rig.open(&sam).unwrap();
    assert!(!rig.is_dead(&own));
    // They are gone from what the server keeps, and not only from what it says.
    let spent = &rig.state.teams[&rig.team].access.spent;
    assert!(spent.is_empty(), "{spent:?}");
    rig.done();
}

#[test]
fn a_link_ends_by_its_time_and_by_its_makers_or_the_owners_word() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.join("kim");
    let own = rig.open(&sam).unwrap();
    let link = rig.invite(&sam, "Lee");
    rig.clock += 5 * 60;
    assert!(rig.is_dead(&own));
    assert_eq!(reason(&rig.sign_in("sam", Some(&own)).unwrap_err()), "link_over");
    rig.clock += 7 * 24 * 60 * 60 - 5 * 60 - 1;
    assert!(!rig.is_dead(&link));
    rig.clock += 1;
    assert!(rig.is_dead(&link));
    assert_eq!(reason(&rig.sign_in("lee", Some(&link)).unwrap_err()), "link_over");
    // Withdrawn by whoever made it, by the owner, and by nobody else.
    let (first, second) = (rig.invite(&sam, "Lee"), rig.invite(&sam, "Max"));
    let named = |link: &str| json!({"invitation_id": &link[..8]});
    let refused = rig.of_member(&kim, "/v1/board/withdraw", named(&first));
    assert_eq!(refused.unwrap_err().code, Code::InvalidInput);
    let shown = rig.people(&dana);
    assert_eq!(shown["invitations"].as_array().unwrap().len(), 2);
    rig.of_member(&sam, "/v1/board/withdraw", named(&first)).unwrap();
    rig.of_member(&dana, "/v1/board/withdraw", named(&second))
        .unwrap();
    assert!(rig.is_dead(&first) && rig.is_dead(&second));
    assert_eq!(rig.people(&dana).get("invitations"), None);
    // An installation has one own link at a time.
    let (first, second) = (rig.open(&sam).unwrap(), rig.open(&sam).unwrap());
    assert!(rig.is_dead(&first) && !rig.is_dead(&second));
    rig.done();
}

#[test]
fn a_members_own_link_names_the_installation_and_a_no_spends_it() {
    let (mut rig, _, sam) = with_a_board();
    let link = rig.open(&sam).unwrap();
    let page = look(&rig.state, &link, rig.now()).unwrap();
    assert_eq!(page["installation"]["human_label"], "sam");
    assert_eq!(
        page["installation"]["joined_at"],
        Timestamp((DAY + 100) * 1_000_000_000).rfc3339()
    );
    // The colleague it was sent to says that it is not theirs.
    let now = rig.now();
    let outcome = refuse(&mut rig.state, &link, now).unwrap();
    rig.took(outcome);
    assert!(rig.is_dead(&link));
    assert_eq!(
        reason(&rig.sign_in("colleague", Some(&link)).unwrap_err()),
        "link_over"
    );
    assert!(!rig.state.teams[&rig.team].people.ties[&sam.principal].confirmed);
    // And she needs no other once hers was opened.
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert_eq!(rig.person_of("sam"), rig.person(&sam));
    assert!(rig.state.teams[&rig.team].people.ties[&sam.principal].confirmed);
    assert_eq!(rig.open(&sam), None);
    rig.done();
}

#[test]
fn of_two_people_with_one_label_the_owner_parts_the_one_who_signed_in_first() {
    let (mut rig, owner) = Rig::new("owner");
    let (wrong, dana) = (rig.join("dana"), rig.join("dana"));
    rig.clock = 200;
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    let id = rig.person(&dana).unwrap();
    assert_eq!(rig.person(&wrong).as_ref(), Some(&id));
    rig.clock = 300;
    let link = rig.open(&wrong).unwrap();
    rig.sign_in("wrong", Some(&link)).unwrap();
    assert_eq!(rig.person_of("wrong").as_ref(), Some(&id));
    // The second one is somebody else, and gets in at once.
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let second = rig.person_of("dana").unwrap();
    assert_ne!(second, id);
    assert_eq!(rig.person(&dana).as_ref(), Some(&second));
    // What the label does from now on is nobody's in particular.
    rig.push(&owner, vec![item(2, 350, "dana", None, None)]);
    assert_eq!(found(&rig.board(), 2).created_by_id, "");
    // The owner parts the first: the account goes with the installation, and so does the browser.
    rig.clock = 400;
    let body = json!({"principal_ref": wrong.principal});
    let parted = rig.of_member(&owner, "/v1/board/part", body).unwrap();
    assert_eq!(rig.person_of("wrong"), Some(text(&parted, "person_id")));
    assert_eq!(rig.listed(&owner, &id).get("accounts"), None);
    // And joins the second to the person she is, with all there was before.
    let body = json!({"into": id, "person_id": second});
    rig.of_member(&owner, "/v1/board/join", body).unwrap();
    assert_eq!(rig.person_of("dana").as_ref(), Some(&id));
    rig.done();
}

#[test]
fn one_human_with_two_labels_is_one_person_when_the_owner_says_what_the_sign_in_did() {
    let (mut rig, dana) = Rig::new("dana");
    let (laptop, desktop) = (rig.join("sam"), rig.join("sam@desk"));
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "sam@desk", None, None)]);
    let (sam, other) = (rig.person(&laptop).unwrap(), rig.person(&desktop).unwrap());
    let link = rig.open(&laptop).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let link = rig.open(&desktop).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    // The machine is theirs from now on. That what it did before is too waits for the owner, by itself.
    assert_eq!(rig.person(&desktop).as_ref(), Some(&sam));
    assert_eq!(found(&rig.board(), 1).created_by_id, other);
    rig.confirm(&dana, json!({"all": true}));
    let lines = waiting(&rig.people(&dana));
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (&lines[0]["person_id"], &lines[0]["into"], &lines[0]["apart"]),
        (&json!(other), &json!(sam), &json!(true))
    );
    rig.confirm(&dana, json!({"lines": [lines[0]["line"]]}));
    assert_eq!(found(&rig.board(), 1).created_by_id, sam);
    assert!(waiting(&rig.people(&dana)).is_empty());
    // One that has an account of its own is joined by the owner alone.
    let phone = rig.join("sam@phone");
    let link = rig.open(&phone).unwrap();
    rig.sign_in("other", Some(&link)).unwrap();
    let error = rig.signs("sam", None, Some("browser of other")).unwrap_err();
    assert_eq!(reason(&error), "account_taken");
    let (into, person_id) = (sam.clone(), rig.person_of("other").unwrap());
    let body = json!({"into": into, "person_id": person_id});
    rig.of_member(&dana, "/v1/board/join", body).unwrap();
    assert_eq!(rig.person_of("other"), Some(sam));
    rig.done();
}

#[test]
fn a_label_taken_from_somebody_gives_neither_their_account_nor_their_past() {
    for leaves in [false, true] {
        let (mut rig, owner) = Rig::new("owner");
        let (dana, mallory) = (rig.join("dana"), rig.join("mallory"));
        rig.clock = 200;
        rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
        let (danas, mallorys) = (rig.person(&dana).unwrap(), rig.person(&mallory).unwrap());
        rig.clock = 300;
        if leaves {
            rig.leave(&dana);
        }
        rig.join_again(&mallory, "dana");
        let link = rig.open(&mallory).unwrap();
        rig.sign_in("mallory", Some(&link)).unwrap();
        assert_eq!(rig.person_of("mallory"), Some(mallorys));
        assert_eq!(found(&rig.board(), 1).created_by_id, danas);
        if leaves {
            rig.done();
            continue;
        }
        let link = rig.open(&dana).unwrap();
        rig.sign_in("dana", Some(&link)).unwrap();
        assert_eq!(rig.person_of("dana"), Some(danas));
        rig.done();
    }
}

#[test]
fn a_new_installation_with_a_label_somebody_gave_up_signs_in_as_a_new_person() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    rig.join_again(&sam, "samuel");
    let new = rig.join("sam");
    assert_eq!(rig.person(&new), None);
    let link = rig.open(&new).unwrap();
    rig.sign_in("new", Some(&link)).unwrap();
    let person = rig.person_of("new").unwrap();
    assert_ne!(person, sams);
    // The owner is asked whether it is who the label says, by itself; and the word makes them one.
    let lines = waiting(&rig.people(&dana));
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (&lines[0]["person_id"], &lines[0]["into"], &lines[0]["apart"]),
        (&json!(person), &json!(sams), &json!(true))
    );
    rig.confirm(&dana, json!({"all": true}));
    assert_eq!(rig.person_of("new"), Some(person));
    rig.confirm(&dana, json!({"lines": [lines[0]["line"]]}));
    assert_eq!(rig.person_of("new"), Some(sams));
    rig.done();
}

#[test]
fn the_first_to_arrive_in_a_team_that_moved_in_signs_in_as_a_new_person() {
    let mut rig = Rig::moving();
    let first = rig.join("mallory");
    rig.clock = 200;
    rig.push(&first, vec![item(1, 150, "dana", None, None)]);
    let second = rig.join("dana");
    let link = rig.open(&second).unwrap();
    rig.sign_in("second", Some(&link)).unwrap();
    let person = rig.person_of("second").unwrap();
    let danas = id_of_label(&rig.team, "dana");
    assert_ne!(person, danas);
    assert_eq!(found(&rig.board(), 1).created_by_id, danas);
    let lines = waiting(&rig.people(&first));
    assert!(
        lines
            .iter()
            .any(|line| line["person_id"] == *person && line["into"] == *danas)
    );
    rig.done();
}

#[test]
fn two_members_with_no_label_are_two_persons_with_an_account_each() {
    let (mut rig, dana, _) = with_a_board();
    let (first, second) = (rig.join(""), rig.join(""));
    for (who, account) in [(&first, "first"), (&second, "second")] {
        let link = rig.open(who).unwrap();
        rig.sign_in(account, Some(&link)).unwrap();
        assert_eq!(rig.person_of(account), rig.person(who));
    }
    assert_ne!(rig.person_of("first"), rig.person_of("second"));
    assert_eq!(rig.people(&dana)["people"].as_array().unwrap().len(), 4);
    // One of them says yes to the link of a third, and the owner takes it back.
    let third = rig.join("");
    let link = rig.open(&third).unwrap();
    rig.sign_in("first", Some(&link)).unwrap();
    assert_eq!(waiting(&rig.people(&dana)).len(), 1);
    let part = json!({"principal_ref": third.principal});
    rig.of_member(&dana, "/v1/board/part", part).unwrap();
    assert!(waiting(&rig.people(&dana)).is_empty());
    assert_eq!(rig.person_of("first"), rig.person(&first));
    rig.done();
}

#[test]
fn an_address_is_shown_and_decides_nothing() {
    let (mut rig, dana, _) = with_a_board();
    let kim = rig.lets_in(&dana, "kim");
    let mut who = SignIn {
        identity: Identity::new("google", "kim", "Kim Lee", "kim.lee@example.org"),
        browser: "another".to_owned(),
        had: Some("browser of kim".to_owned()),
        ..SignIn::default()
    };
    let now = rig.now();
    let outcome = sign_in(&mut rig.state, &who, now, &mut rig.entropy).unwrap();
    rig.took(outcome);
    let account = &rig.listed(&dana, &kim)["accounts"][0];
    assert_eq!(account["address"], "kim.lee@example.org");
    assert_eq!(
        rig.state.browsers.len(),
        1,
        "the browser has its new cookie alone"
    );
    // Somebody else with that address, and the same key at another provider, are nobody.
    for (provider, key) in [("google", "somebody"), ("microsoft", "kim")] {
        who.identity = Identity::new(provider, key, "Kim Lee", "kim.lee@example.org");
        let error = sign_in(&mut rig.state, &who, now, &mut rig.entropy).unwrap_err();
        assert_eq!(reason(&error), "unknown_account");
    }
    rig.done();
}

#[test]
fn a_link_is_dead_after_each_act_that_ends_its_makers_membership() {
    type Ends = fn(&mut Rig, &Member, &Member);
    let acts: [(&str, Ends); 8] = [
        ("they leave", |rig, _, sam| rig.leave(sam)),
        ("the owner revokes them", |rig, dana, sam| {
            rig.revoke(dana, json!({"principal_ref": sam.principal}));
        }),
        ("the owner bans them", |rig, dana, sam| {
            rig.revoke(dana, json!({"principal_ref": sam.principal, "ban": true}));
        }),
        ("the owner sweeps their secret", |rig, dana, _| {
            rig.rotate(dana);
            rig.revoke(dana, json!({"joined_secret_version_lte": 1}));
        }),
        ("the owner removes the person", |rig, dana, sam| {
            let person_id = rig.person(sam).unwrap();
            let removed = rig.of_member(dana, "/v1/board/remove", json!({"person_id": person_id}));
            assert_eq!(
                removed.unwrap()["installations"][0]["principal_ref"],
                *sam.principal
            );
        }),
        ("the operator takes the team back", |rig, _, _| {
            let now = rig.now();
            let outcome = take_back(&mut rig.state, &rig.team, now, &mut rig.entropy).unwrap();
            rig.took(outcome);
        }),
        ("the operator removes the team", |rig, _, _| {
            let now = rig.now();
            let outcome = remove_team(&mut rig.state, &rig.team, now).unwrap();
            rig.took(outcome);
        }),
        ("their credential is revoked", |rig, _, sam| {
            rig.ask(Some(&sam.credential), "/v1/credential/revoke", json!({}));
        }),
    ];
    for (what, ends) in acts {
        let (mut rig, dana, sam) = with_a_board();
        let link = rig.open(&sam).unwrap();
        rig.sign_in("sam", Some(&link)).unwrap();
        let by_the_command = rig.invite(&sam, "Kim");
        let in_the_app = rig.invite_by("sam", "Lee");
        rig.clock += 10;
        ends(&mut rig, &dana, &sam);
        assert!(rig.is_dead(&by_the_command), "{what}");
        // A credential is not a membership: whoever signed in is in still.
        let is_in = what == "their credential is revoked";
        assert_eq!(rig.person_of("sam").is_some(), is_in, "{what}");
        assert_eq!(rig.is_dead(&in_the_app), !is_in, "{what}");
        assert_eq!(rig.is_nobody_in(), !is_in, "{what}");
        // Whoever is out of a team that is there still is told so, and its name with it.
        let left = rig
            .act("sam", &Act::Me)
            .ok()
            .map(|me| me["left"][0]["team_name"].clone());
        let told =
            (!is_in && !rig.state.teams.is_empty()).then(|| json!(rig.state.teams[&rig.team].team_name));
        assert_eq!(left.filter(|name| !name.is_null()), told, "{what}");
        rig.done();
    }
}

#[test]
fn a_member_who_comes_back_brings_no_link_from_before() {
    let (mut rig, dana, sam) = with_a_board();
    let link = rig.invite(&sam, "Kim");
    rig.revoke(&dana, json!({"principal_ref": sam.principal}));
    rig.join_again(&sam, "sam");
    assert!(rig.is_dead(&link));
    rig.done();
}

#[test]
fn a_chain_of_invitations_is_swept_by_the_secret_it_began_with_and_the_owners_is_not() {
    let (mut rig, dana, sam) = with_a_board();
    // Dana's chain, and Sam's: three people deep each, and a link nobody opened at the end.
    let mut open = Vec::new();
    for (who, names) in [(&dana, ["d1", "d2", "d3"]), (&sam, ["s1", "s2", "s3"])] {
        rig.lets_in(who, names[0]);
        for pair in names.windows(2) {
            let link = rig.invite_by(pair[0], pair[1]);
            rig.sign_in(pair[1], Some(&link)).unwrap();
        }
        open.push(rig.invite_by(names[2], "nobody yet"));
    }
    // The end of Sam's chain has Brigade too by now, with the new secret.
    rig.rotate(&dana);
    let late = rig.join("s3");
    let link = rig.open(&late).unwrap();
    rig.sign_in("s3", Some(&link)).unwrap();
    let newer = rig.invite_by("s3", "later");
    let swept = rig.revoke(&dana, json!({"joined_secret_version_lte": 1}));
    assert_eq!(swept["revoked"], 1);
    let out: Vec<(String, String)> = swept["let_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| (text(line, "name"), text(&line["invited_by"], "name")))
        .collect();
    assert_eq!(out.len(), 2, "{out:?}");
    for pair in [("s1", "sam"), ("s2", "s1")] {
        assert!(out.contains(&(pair.0.to_owned(), pair.1.to_owned())), "{out:?}");
    }
    for account in ["d1", "d2", "d3", "s3"] {
        assert!(rig.person_of(account).is_some(), "{account} is in");
    }
    for account in ["s1", "s2"] {
        assert_eq!(rig.person_of(account), None, "{account} is out");
    }
    assert!(!rig.is_dead(&open[0]));
    assert!(rig.is_dead(&open[1]) && !rig.is_dead(&newer));
    // The sweep reaches an invited person after everyone who came in with the secret has left.
    let kim = rig.join("kim");
    rig.lets_in(&kim, "k1");
    rig.leave(&kim);
    assert!(
        rig.person_of("k1").is_some(),
        "whom a member invited stays when they leave"
    );
    rig.leave(&late);
    let swept = rig.revoke(&dana, json!({"joined_secret_version_lte": 2}));
    assert_eq!(
        (&swept["revoked"], &swept["let_out"][0]["name"]),
        (&json!(0), &json!("k1"))
    );
    rig.done();
}

#[test]
fn an_account_goes_with_the_last_installation_and_not_before() {
    let (mut rig, dana, sam) = with_a_board();
    let second = rig.join("sam@desk");
    for who in [&sam, &second] {
        let link = rig.open(who).unwrap();
        rig.sign_in("sam", Some(&link)).unwrap();
    }
    rig.lets_in(&sam, "kim");
    let revoked = rig.revoke(&dana, json!({"principal_ref": sam.principal}));
    assert_eq!(revoked.get("let_out"), None);
    assert!(rig.person_of("sam").is_some());
    let revoked = rig.revoke(&dana, json!({"principal_ref": second.principal}));
    assert_eq!(revoked["let_out"][0]["name"], "sam");
    assert_eq!(rig.person_of("sam"), None);
    assert_eq!(reason(&rig.sign_in("sam", None).unwrap_err()), "left_team");
    // Whom she invited stays, and the owner still reads who that was.
    let kim = rig.person_of("kim").unwrap();
    assert_eq!(
        rig.listed(&dana, &kim)["accounts"][0]["invited_by"]["name"],
        "sam"
    );
    rig.done();
}

#[test]
fn a_machine_that_only_has_the_label_keeps_nobody_in() {
    let (mut rig, dana) = Rig::new("dana");
    let (first, second) = (rig.join("sam"), rig.join("sam"));
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "sam", None, None)]);
    let sam = rig.person(&second);
    let link = rig.open(&first).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    rig.revoke(&dana, json!({"principal_ref": first.principal}));
    assert_eq!(rig.person_of("sam"), None);
    // The other machine opens the app for the same person again.
    let link = rig.open(&second).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert_eq!(rig.person_of("sam"), sam);
    rig.done();
}

#[test]
fn whom_the_owner_removed_is_out_until_the_owner_lets_them_in_again() {
    let (mut rig, dana, sam) = with_a_board();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let sams = rig.person(&sam).unwrap();
    let kim = rig.lets_in(&sam, "kim");
    // Nobody but the owner removes anyone, and not the owner themself.
    let body = json!({"person_id": sams});
    assert_eq!(
        rig.of_member(&sam, "/v1/board/remove", body.clone())
            .unwrap_err()
            .code,
        Code::Unauthorized
    );
    let act = Act::Remove(rig.team.clone(), kim.clone());
    assert_eq!(rig.act("sam", &act).unwrap_err().code, Code::Unauthorized);
    let own = json!({"person_id": rig.person(&dana)});
    let error = rig.of_member(&dana, "/v1/board/remove", own).unwrap_err();
    assert_eq!(refused(&error), (Code::InvalidInput, "person_id"));
    rig.of_member(&dana, "/v1/board/remove", body.clone()).unwrap();
    assert_eq!(rig.person_of("sam"), None);
    assert!(rig.person_of("kim").is_some(), "whom they invited stays");
    assert_eq!(rig.listed(&dana, &sams)["removed"], true);
    // Their installation is a member still, and makes no link for anyone.
    assert_eq!(
        reason(&rig.of_member(&sam, "/v1/board/open", json!({})).unwrap_err()),
        "person_removed"
    );
    let invited = rig.of_member(&sam, "/v1/board/invite", json!({"name": "Lee"}));
    assert_eq!(reason(&invited.unwrap_err()), "person_removed");
    // Being joined to somebody else does not let them in.
    let entries = rig.log.len();
    assert_eq!(
        rig.of_member(&dana, "/v1/board/remove", body.clone()).unwrap()["changed"],
        false
    );
    assert_eq!(rig.log.len(), entries);
    rig.of_member(&dana, "/v1/board/join", json!({"into": kim, "person_id": sams}))
        .unwrap();
    assert_eq!(rig.person_of("kim"), None);
    // The owner's link for the person does, and nobody else makes one.
    let named = json!({"person_id": kim});
    let refused = rig.of_member(&sam, "/v1/board/invite", named.clone());
    assert_eq!(reason(&refused.unwrap_err()), "person_removed");
    let link = secret_of(&rig.of_member(&dana, "/v1/board/invite", named.clone()).unwrap());
    rig.sign_in("sam", Some(&link)).unwrap();
    assert_eq!(rig.person_of("sam"), Some(kim));
    assert!(rig.open(&sam).is_none());
    let error = rig.of_member(&dana, "/v1/board/invite", named).unwrap_err();
    assert_eq!(reason(&error), "has_account");
    rig.done();
}

#[test]
fn only_the_owner_makes_a_link_for_a_person_the_board_names() {
    let (mut rig, dana, sam) = with_a_board();
    rig.push(&dana, vec![item(2, 250, "kim", None, None)]);
    let kim = json!({"person_id": id_of_label(&rig.team, "kim")});
    let refused = rig.of_member(&sam, "/v1/board/invite", kim.clone());
    assert_eq!(refused.unwrap_err().code, Code::Unauthorized);
    let link = secret_of(&rig.of_member(&dana, "/v1/board/invite", kim).unwrap());
    assert_eq!(look(&rig.state, &link, rig.now()).unwrap()["name"], "kim");
    // It is the owner's word, so it ends when somebody else owns the team.
    let other = secret_of(
        &rig.of_member(&dana, "/v1/board/invite", json!({"name": "Lee"}))
            .unwrap(),
    );
    let to = json!({"principal_ref": sam.principal});
    rig.of_member(&dana, "/v1/team/transfer", to).unwrap();
    assert!(rig.is_dead(&link) && !rig.is_dead(&other));
    rig.done();
}

#[test]
fn somebody_who_is_in_already_spends_nobodys_link() {
    let (mut rig, dana, sam) = with_a_board();
    rig.lets_in(&dana, "kim");
    let link = rig.invite(&sam, "Lee");
    let answer = rig.sign_in("kim", Some(&link)).unwrap();
    assert_eq!(
        (&answer["let_in"], &answer["already_in"]),
        (&json!(false), &json!(true))
    );
    assert!(!rig.is_dead(&link));
    rig.done();
}

#[test]
fn a_second_account_is_the_same_person_in_every_team() {
    let (mut rig, dana, _) = with_a_board();
    let kim = rig.lets_in(&dana, "kim");
    assert_eq!(
        rig.signs("kim@work", None, Some("browser of kim")).unwrap()["added"],
        true
    );
    assert_eq!(rig.sign_in("kim@work", None).unwrap()["let_in"], false);
    assert_eq!(rig.person_of("kim@work"), Some(kim.clone()));
    // It came by the same invitation, so it ends with it.
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": kim}))
        .unwrap();
    assert!(rig.is_nobody_in());
    for account in ["kim", "kim@work"] {
        assert_eq!(reason(&rig.sign_in(account, None).unwrap_err()), "left_team");
    }
    // A browser that is let in nowhere adds nothing, and neither does one that is not signed in.
    assert!(rig.signs("lee", None, Some("browser of kim")).is_err());
    assert_eq!(rig.person_of("lee"), None);
    let error = rig.signs("lee", None, Some("browser of nobody")).unwrap_err();
    assert_eq!(error.code, Code::Unauthenticated);
    rig.done();
}

#[test]
fn a_browser_is_signed_in_for_thirty_days_or_until_it_signs_out() {
    let (mut rig, dana, _) = with_a_board();
    rig.lets_in(&dana, "kim");
    let who = |browser: &str| SignIn {
        identity: Identity::new("google", "kim", "", ""),
        browser: browser.to_owned(),
        ..SignIn::default()
    };
    for browser in ["second", "third"] {
        let now = rig.now();
        let outcome = sign_in(&mut rig.state, &who(browser), now, &mut rig.entropy).unwrap();
        rig.took(outcome);
    }
    rig.act("kim", &Act::SignOut { everywhere: false }).unwrap();
    assert_eq!(rig.state.browsers.len(), 2);
    assert!(rig.act("kim", &Act::Me).is_err());
    rig.sign_in("kim", None).unwrap();
    rig.act("kim", &Act::SignOut { everywhere: true }).unwrap();
    assert!(rig.state.browsers.is_empty());
    rig.sign_in("kim", None).unwrap();
    rig.clock += 30 * 24 * 60 * 60 - 1;
    assert!(rig.act("kim", &Act::Me).is_ok());
    rig.clock += 1;
    assert_eq!(rig.act("kim", &Act::Me).unwrap_err().code, Code::Unauthenticated);
    rig.done();
}

#[test]
fn a_team_forgets_after_thirty_days_who_was_in_it() {
    let (mut rig, dana, _) = with_a_board();
    let kim = rig.lets_in(&dana, "kim");
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": kim}))
        .unwrap();
    // Nothing of them is there but the hash of the account.
    let access = serde_json::to_value(&rig.state.teams[&rig.team].access).unwrap();
    assert_eq!(access["left"].as_object().unwrap().len(), 1);
    assert_eq!(access.get("accounts"), None);
    rig.clock += 30 * 24 * 60 * 60 - 1;
    assert_eq!(reason(&rig.sign_in("kim", None).unwrap_err()), "left_team");
    rig.clock += 1;
    assert_eq!(reason(&rig.sign_in("kim", None).unwrap_err()), "unknown_account");
    // The hash is gone from what the server keeps, and not only from what it says.
    rig.open(&dana).unwrap();
    assert!(rig.state.teams[&rig.team].access.left.is_empty());
    rig.done();
}

#[test]
fn the_owner_in_the_app_is_whom_the_owners_installation_is_tied_to_for_certain() {
    let (mut rig, dana) = Rig::new("dana");
    let same_label = rig.join("dana");
    let sam = rig.join("sam");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    let link = rig.open(&same_label).unwrap();
    rig.sign_in("other dana", Some(&link)).unwrap();
    let is_owner = |rig: &mut Rig, account: &str| {
        let me = rig.act(account, &Act::Me).unwrap();
        me["teams"][0]["owner"] == true
    };
    assert!(!is_owner(&mut rig, "other dana"));
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    assert!(is_owner(&mut rig, "dana") && !is_owner(&mut rig, "other dana"));
    let act = Act::Remove(rig.team.clone(), rig.person(&sam).unwrap());
    assert!(rig.act("other dana", &act).is_err());
    assert_eq!(rig.act("dana", &act).unwrap()["changed"], true);
    rig.done();
}

/// The owner settles in the app what they settle with the command, and nobody else does: the server asks at each act
/// whether the account is the owner's then.
#[test]
fn the_owner_says_in_the_app_who_is_who() {
    let (mut rig, dana, sam) = with_a_board();
    let of_the_board = ["kim", "pat"].into_iter().zip(2..);
    rig.push(
        &dana,
        of_the_board
            .map(|(who, n)| item(n, 250, who, None, None))
            .collect(),
    );
    let laptop = rig.join("sam");
    rig.join("pat");
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let lee = rig.lets_in(&dana, "lee");
    let team = rig.team.clone();
    let kim = id_of_label(&team, "kim");
    let all = Confirmation {
        all: true,
        move_done: true,
        ..Confirmation::default()
    };
    let acts = [
        Act::Confirm(team.clone(), all.clone()),
        Act::Join(team.clone(), lee.clone(), kim.clone()),
        Act::Part(team.clone(), Parted::Installation(laptop.principal.clone())),
        Act::Part(team.clone(), Parted::Person(lee.clone())),
    ];
    let entries = rig.log.len();
    for act in &acts {
        let refused = rig.act("lee", act).unwrap_err();
        assert_eq!(
            (refused.code, reason(&refused)),
            (Code::Unauthorized, "not_owner")
        );
    }
    assert_eq!(rig.log.len(), entries);

    // The list and what is done with it are the command's, line for line.
    let listed = rig.act("dana", &Act::People(team.clone())).unwrap();
    assert_eq!(listed["waiting"], rig.people(&dana)["waiting"]);
    let waited = listed["waiting"].as_array().unwrap().iter();
    let plain: Vec<&Value> = waited.filter(|line| line["apart"] == false).collect();
    let confirmed = rig.act("dana", &acts[0]).unwrap();
    assert_eq!(
        confirmed["confirmed"]
            .as_array()
            .unwrap()
            .iter()
            .collect::<Vec<_>>(),
        plain
    );
    assert!(!plain.is_empty());
    assert_eq!(confirmed["move_done"], true);
    assert_eq!(confirmed["waiting"], rig.people(&dana)["waiting"]);
    let one = Confirmation {
        lines: vec!["00000000".into()],
        ..Confirmation::default()
    };
    let error = rig.act("dana", &Act::Confirm(team.clone(), one)).unwrap_err();
    assert_eq!(error.details["field"], "lines");

    assert_eq!(rig.act("dana", &acts[1]).unwrap()["person_id"], json!(lee));
    let error = rig.act("dana", &acts[1]).unwrap_err();
    assert_eq!(error.details["field"], "person_id");
    let sams = rig.person(&sam);
    let parted = rig.act("dana", &acts[2]).unwrap();
    assert_eq!(rig.person(&laptop).as_deref(), parted["person_id"].as_str());
    assert_ne!(rig.person(&laptop), sams);

    // Whoever owned the team until now does not settle it any more, in or out of the app.
    let to = json!({"principal_ref": sam.principal});
    rig.of_member(&dana, "/v1/team/transfer", to).unwrap();
    assert_eq!(reason(&rig.act("dana", &acts[0]).unwrap_err()), "not_owner");
    let danas = rig.person(&dana).unwrap();
    rig.of_member(&sam, "/v1/board/remove", json!({"person_id": danas}))
        .unwrap();
    let entries = rig.log.len();
    for act in &acts {
        assert!(rig.act("dana", act).is_err());
    }
    assert_eq!(rig.log.len(), entries);
    rig.done();
}

#[test]
fn a_team_with_no_board_here_makes_no_link() {
    let (mut rig, dana) = Rig::new("dana");
    let opened = rig.of_member(&dana, "/v1/board/open", json!({}));
    let invited = rig.of_member(&dana, "/v1/board/invite", json!({"name": "Lee"}));
    for refused in [opened, invited] {
        assert_eq!(reason(&refused.unwrap_err()), "no_board");
    }
    rig.done();
}

pub(crate) fn invites_as(rig: &mut Rig, owner: &Member, person_id: &str) -> String {
    let answer = rig.of_member(owner, "/v1/board/invite", json!({"person_id": person_id}));
    secret_of(&answer.unwrap())
}

#[test]
fn a_link_for_a_person_is_worth_nothing_once_they_have_an_account_or_are_removed() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    // Two links for one person let one account in.
    let (one, two) = (
        invites_as(&mut rig, &dana, &sams),
        invites_as(&mut rig, &dana, &sams),
    );
    rig.sign_in("sam", Some(&one)).unwrap();
    assert!(rig.is_dead(&two));
    let error = rig.sign_in("mallory", Some(&two)).unwrap_err();
    assert_eq!(reason(&error), "link_over");
    assert_eq!(rig.people(&dana).get("invitations"), None);
    // One that was made and not opened does not outlive the removal either, nor a second one.
    let body = json!({"person_id": sams});
    rig.of_member(&dana, "/v1/board/remove", body.clone()).unwrap();
    let link = invites_as(&mut rig, &dana, &sams);
    let again = rig.of_member(&dana, "/v1/board/remove", body).unwrap();
    assert_eq!(again["changed"], true);
    assert!(rig.is_dead(&link));
    assert_eq!(rig.listed(&dana, &sams)["removed"], true);
    rig.done();
}

#[test]
fn a_team_that_is_taken_back_when_everybody_left_lets_nobody_stay_in_the_app() {
    let (mut rig, dana, sam) = with_a_board();
    rig.lets_in(&sam, "kim");
    let (theirs, kims) = (rig.invite(&dana, "Lee"), rig.invite_by("kim", "Max"));
    rig.leave(&sam);
    rig.leave(&dana);
    assert!(rig.person_of("kim").is_some());
    let (now, team) = (rig.now(), rig.team.clone());
    let outcome = brigade_core::take_back(&mut rig.state, &team, now, &mut rig.entropy).unwrap();
    assert_eq!(rig.took(outcome)["revoked"], 0);
    assert_eq!(rig.person_of("kim"), None);
    assert!(rig.is_dead(&theirs) && rig.is_dead(&kims));
    assert!(rig.is_nobody_in());
    rig.done();
}

#[test]
fn a_sign_in_that_writes_a_joined_person_again_is_kept() {
    let (mut rig, owner) = Rig::new("owner");
    let (first, _) = (rig.join("dana"), rig.join("dana"));
    rig.clock = 200;
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    let danas = rig.person(&first).unwrap();
    rig.clock = 300;
    let third = rig.join("dana");
    let link = rig.open(&third).unwrap();
    rig.sign_in("third", Some(&link)).unwrap();
    let body = json!({"into": danas, "person_id": rig.person_of("third")});
    rig.of_member(&owner, "/v1/board/join", body).unwrap();
    rig.clock = 400;
    let link = rig.open(&first).unwrap();
    assert_eq!(rig.sign_in("first", Some(&link)).unwrap()["let_in"], true);
    assert!(rig.person_of("first").is_some());
    assert_eq!(rig.person_of("first"), rig.person(&first));
    rig.done();
}

#[test]
fn whoever_owns_the_team_is_not_out() {
    // The owner turns out to be somebody they removed.
    let (mut rig, dana, sam) = with_a_board();
    let (danas, sams) = (rig.person(&dana).unwrap(), rig.person(&sam).unwrap());
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": sams}))
        .unwrap();
    rig.of_member(&dana, "/v1/board/join", json!({"into": danas, "person_id": sams}))
        .unwrap();
    assert_eq!(rig.person_of("dana"), Some(danas));
    rig.invite(&dana, "Lee");
    rig.done();
    // And somebody who was removed becomes the owner.
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": sams}))
        .unwrap();
    rig.of_member(
        &dana,
        "/v1/team/transfer",
        json!({"principal_ref": sam.principal}),
    )
    .unwrap();
    assert!(rig.open(&sam).is_some());
    rig.done();
}

#[test]
fn a_machine_that_is_parted_takes_no_account_that_came_by_another_too() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let desk = rig.join("sam@desk");
    for machine in [&sam, &desk] {
        let link = rig.open(machine).unwrap();
        rig.sign_in("sam", Some(&link)).unwrap();
    }
    rig.revoke(&dana, json!({"principal_ref": sam.principal}));
    rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": sam.principal}))
        .unwrap();
    assert_eq!(rig.person_of("sam"), Some(sams));
    // Somebody who was invited is that still when a machine of theirs came later.
    let kim = rig.lets_in(&dana, "kim");
    let kims = rig.join("kim@desk");
    let link = rig.open(&kims).unwrap();
    rig.sign_in("kim", Some(&link)).unwrap();
    rig.leave(&kims);
    assert_eq!(rig.person_of("kim"), Some(kim));
    rig.done();
}

#[test]
fn what_others_invite_keeps_no_member_out() {
    let (mut rig, dana, sam) = with_a_board();
    for n in 0..MAX_LINKS {
        rig.invite(&sam, &format!("n{n}"));
    }
    let refused = rig.of_member(&dana, "/v1/board/invite", json!({"name": "Lee"}));
    assert_eq!(reason(&refused.unwrap_err()), "too_many_links");
    assert!(rig.open(&dana).is_some());
    rig.done();
}

pub(crate) fn person_file(id: &str, at: i64, name: &str, labels: &[&str]) -> Change {
    let time = Timestamp((DAY + at) * 1_000_000_000).rfc3339();
    let labels: Vec<Value> = labels.iter().map(|label| json!({"label": label})).collect();
    let content = json!({"v": 1, "item": id, "seq": 50, "at": time, "by": "mallory",
                         "person": {"name": name, "labels": labels}});
    Change {
        path: format!("people/{id}/000000050-{:013}-00000050.json", (DAY + at) * 1000),
        content: content.to_string(),
    }
}

#[test]
fn a_file_says_nothing_of_a_person_who_is_let_in() {
    let mut rig = Rig::moving();
    let (owner, mallory) = (rig.join("dana"), rig.join("mallory"));
    let danas = id_of_label(&rig.team, "dana");
    rig.clock = 200;
    // The arriving board knows Dana by a second label, so the owner waits as anybody does.
    let old = person_file(&danas, 150, "dana", &["dana", "dana@old"]);
    rig.push(&owner, vec![old, item(1, 150, "dana", None, None)]);
    assert_eq!(rig.person(&owner), None);
    let leader = rig.lets_in(&owner, "Lee");
    let second = rig.lets_in(&mallory, "m");
    rig.clock = 300;
    // Mallory names the leader anew, and gives their own second account the label the owner takes next.
    let forged = vec![
        person_file(&leader, 290, "Puppet", &[]),
        person_file(&second, 290, "Dana Reed", &["Dana Reed"]),
    ];
    rig.push(&mallory, forged);
    assert_eq!(rig.listed(&owner, &leader)["name"], "Lee");
    assert_eq!(rig.board().people.now(&leader).unwrap().name, "Lee");
    rig.clock = 400;
    rig.join_again(&owner, "Dana Reed");
    assert_ne!(rig.person(&owner).as_ref(), Some(&second));
    assert_eq!(rig.act("m", &Act::Me).unwrap()["teams"][0]["owner"], false);
    rig.done();
}

/// Bob, who is in, says yes on the page of Kim's link. The owner parts her machine from him and joins it to her: each
/// is who they were, with all they did.
#[test]
fn a_yes_to_a_colleagues_link_is_taken_back_whole() {
    let (mut rig, dana, bob) = with_a_board();
    let kim = rig.join("kim");
    let (bobs, kims) = (rig.person(&bob).unwrap(), rig.person(&kim).unwrap());
    rig.push(
        &dana,
        vec![item(2, 310, "sam", None, None), item(3, 320, "kim", None, None)],
    );
    rig.clock = 400;
    let theirs = |rig: &Rig| {
        let board = rig.board();
        [2, 3].map(|n| found(&board, n).created_by_id.clone())
    };
    for machine in [&bob, &kim] {
        let link = rig.open(machine).unwrap();
        rig.sign_in("bob", Some(&link)).unwrap();
    }
    // The yes gives the machine and nothing of what Kim did; and no confirmation of the whole list gives it.
    assert_eq!(rig.person(&kim).as_ref(), Some(&bobs));
    assert_eq!(theirs(&rig), [bobs.clone(), kims.clone()]);
    rig.confirm(&dana, json!({"all": true}));
    let lines = waiting(&rig.people(&dana));
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (&lines[0]["person_id"], &lines[0]["into"]),
        (&json!(kims), &json!(bobs))
    );
    let part = json!({"principal_ref": kim.principal});
    let parted = rig.of_member(&dana, "/v1/board/part", part).unwrap();
    assert!(waiting(&rig.people(&dana)).is_empty(), "the line went with it");
    assert_eq!(rig.person_of("bob").as_ref(), Some(&bobs));
    let join = json!({"into": kims, "person_id": parted["person_id"]});
    rig.of_member(&dana, "/v1/board/join", join).unwrap();
    let link = rig.open(&kim).unwrap();
    rig.sign_in("kim", Some(&link)).unwrap();
    assert_eq!(rig.person_of("kim").as_ref(), Some(&kims));
    assert!(rig.open(&bob).is_none());
    assert_eq!(theirs(&rig), [bobs, kims]);
    rig.done();
}

/// The same when Bob had no account: he is let in as Kim. The owner removes that person and invites her as herself.
#[test]
fn a_colleague_who_was_let_in_as_somebody_else_is_put_right() {
    let (mut rig, dana, bob) = with_a_board();
    let kim = rig.join("kim");
    let (bobs, kims) = (rig.person(&bob).unwrap(), rig.person(&kim).unwrap());
    rig.push(
        &dana,
        vec![item(2, 310, "sam", None, None), item(3, 320, "kim", None, None)],
    );
    let link = rig.open(&kim).unwrap();
    rig.sign_in("bob", Some(&link)).unwrap();
    assert_eq!(rig.person_of("bob").as_ref(), Some(&kims));
    let remove = json!({"person_id": kims});
    rig.of_member(&dana, "/v1/board/remove", remove).unwrap();
    assert_eq!(rig.person_of("bob"), None);
    let link = invites_as(&mut rig, &dana, &kims);
    rig.sign_in("kim", Some(&link)).unwrap();
    let link = rig.open(&bob).unwrap();
    rig.sign_in("bob", Some(&link)).unwrap();
    assert_eq!(rig.person_of("kim").as_ref(), Some(&kims));
    assert_eq!(rig.person_of("bob").as_ref(), Some(&bobs));
    let board = rig.board();
    assert_eq!(
        [2, 3].map(|n| found(&board, n).created_by_id.clone()),
        [bobs, kims]
    );
    rig.done();
}

/// A person whom the owner removed turns out to be another, and neither has an installation: both are out by the join.
#[test]
fn a_removal_puts_the_joined_person_out_at_once() {
    let (mut rig, dana, _) = with_a_board();
    let (kim, lee) = (rig.lets_in(&dana, "kim"), rig.lets_in(&dana, "lee"));
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": lee}))
        .unwrap();
    rig.of_member(&dana, "/v1/board/join", json!({"into": kim, "person_id": lee}))
        .unwrap();
    assert_eq!(rig.person_of("kim"), None);
    assert_eq!(rig.listed(&dana, &kim).get("accounts"), None);
    let link = invites_as(&mut rig, &dana, &kim);
    rig.sign_in("kim", Some(&link)).unwrap();
    assert_eq!(rig.person_of("kim"), Some(kim));
    rig.done();
}

/// Somebody took Sam's label and signed in before him. The owner has a line for each of the two.
#[test]
fn each_newcomer_with_one_label_has_a_line_for_the_owner() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let mut came = Vec::new();
    for account in ["wrong", "right"] {
        let new = rig.join("sam");
        let link = rig.open(&new).unwrap();
        rig.sign_in(account, Some(&link)).unwrap();
        came.push(rig.person_of(account).unwrap());
    }
    let lines = waiting(&rig.people(&dana));
    for person in &came {
        let line = lines.iter().find(|line| line["person_id"] == json!(person));
        let line = line.unwrap_or_else(|| panic!("no line for {person}: {lines:?}"));
        assert_eq!((&line["into"], &line["apart"]), (&json!(sams), &json!(true)));
    }
    // Parting the installation they may be takes neither line back.
    let part = json!({"principal_ref": sam.principal});
    rig.of_member(&dana, "/v1/board/part", part).unwrap();
    assert_eq!(waiting(&rig.people(&dana)).len(), 2);
    let right = lines
        .iter()
        .find(|line| line["person_id"] == json!(came[1]))
        .unwrap();
    rig.confirm(&dana, json!({"lines": [right["line"]]}));
    assert_eq!(rig.person_of("right"), Some(sams));
    assert_eq!(rig.person_of("wrong"), Some(came[0].clone()));
    rig.done();
}

#[test]
fn an_installation_the_owner_confirmed_is_not_another_accounts() {
    let (mut rig, dana, sam) = with_a_board();
    let desk = rig.join("sam@desk");
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let own = rig.open(&desk).unwrap();
    let sams = rig.person(&sam).unwrap();
    let join = json!({"into": sams, "person_id": rig.person(&desk)});
    rig.of_member(&dana, "/v1/board/join", join).unwrap();
    let error = rig.sign_in("mallory", Some(&own)).unwrap_err();
    assert_eq!(reason(&error), "other_account");
    assert_eq!(rig.person(&desk), Some(sams));
    rig.done();
}

#[test]
fn an_invited_account_never_goes_with_a_machine() {
    let (mut rig, dana, _) = with_a_board();
    let kim = rig.lets_in(&dana, "kim");
    let desk = rig.join("kim@desk");
    let link = rig.open(&desk).unwrap();
    rig.sign_in("kim", Some(&link)).unwrap();
    rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": desk.principal}))
        .unwrap();
    assert_eq!(rig.person_of("kim"), Some(kim));
    rig.done();
}

/// Sam's account came by his first machine; the owner said that the second is his too.
fn sam_and_his_desk() -> (Rig, Member, Member, Member) {
    let (mut rig, dana, sam) = with_a_board();
    let desk = rig.join("sam@desk");
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let join = json!({"into": rig.person(&sam), "person_id": rig.person(&desk)});
    rig.of_member(&dana, "/v1/board/join", join).unwrap();
    rig.confirm(&dana, json!({"all": true}));
    assert_eq!(rig.person(&sam), rig.person(&desk));
    (rig, dana, sam, desk)
}

#[test]
fn an_account_goes_with_the_machine_it_came_by_and_with_the_last_one() {
    for first_left in [false, true] {
        let (mut rig, dana, sam, desk) = sam_and_his_desk();
        if first_left {
            rig.leave(&sam);
        }
        let parted = if first_left { &desk } else { &sam };
        let part = json!({"principal_ref": parted.principal});
        let new = rig.of_member(&dana, "/v1/board/part", part).unwrap();
        assert_eq!(
            rig.person_of("sam"),
            Some(text(&new, "person_id")),
            "{first_left}"
        );
        rig.done();
    }
}

#[test]
fn the_owners_link_from_the_app_stands_on_the_owners_own_installation() {
    let (mut rig, dana, _) = with_a_board();
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    rig.rotate(&dana);
    let desk = rig.join("dana@desk");
    let link = rig.open(&desk).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let invitation = rig.invite_by("dana", "Lee");
    rig.revoke(&dana, json!({"joined_secret_version_lte": 2}));
    assert!(!rig.is_dead(&invitation));
    rig.done();
}

#[test]
fn an_own_link_is_no_invitation_and_an_invitation_that_ended_is_none() {
    let (mut rig, dana, sam) = with_a_board();
    rig.open(&sam).unwrap();
    assert_eq!(rig.people(&dana).get("invitations"), None);
    for n in 0..MAX_LINKS {
        rig.invite(&sam, &format!("n{n}"));
    }
    rig.clock += 7 * 24 * 60 * 60;
    assert_eq!(rig.people(&dana).get("invitations"), None);
    rig.done();
}

#[test]
fn whoever_invited_from_a_machine_withdraws_in_the_app() {
    let (mut rig, _, sam) = with_a_board();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    let made = rig
        .of_member(&sam, "/v1/board/invite", json!({"name": "Lee"}))
        .unwrap();
    let act = Act::Withdraw(rig.team.clone(), text(&made, "invitation_id"));
    rig.act("sam", &act).unwrap();
    assert!(rig.is_dead(&secret_of(&made)));
    rig.done();
}

#[test]
fn a_yes_makes_no_line_for_a_person_somebody_else_is() {
    // Kim has an account, by the owner's invitation.
    let (mut rig, dana, bob) = with_a_board();
    let kim = rig.join("kim");
    let kims = rig.person(&kim).unwrap();
    let link = rig.open(&bob).unwrap();
    rig.sign_in("bob", Some(&link)).unwrap();
    let link = invites_as(&mut rig, &dana, &kims);
    rig.sign_in("kim", Some(&link)).unwrap();
    let link = rig.open(&kim).unwrap();
    rig.sign_in("bob", Some(&link)).unwrap();
    assert!(
        !waiting(&rig.people(&dana))
            .iter()
            .any(|line| line["person_id"] == json!(kims))
    );
    rig.done();
    // Kim has another machine.
    let (mut rig, dana) = Rig::new("dana");
    let (bob, kim, _other) = (rig.join("bob"), rig.join("kim"), rig.join("kim"));
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "kim", None, None)]);
    let kims = rig.person(&kim).unwrap();
    for machine in [&bob, &kim] {
        let link = rig.open(machine).unwrap();
        rig.sign_in("bob", Some(&link)).unwrap();
    }
    assert!(
        !waiting(&rig.people(&dana))
            .iter()
            .any(|line| line["person_id"] == json!(kims))
    );
    rig.done();
}

#[test]
fn parting_one_machine_takes_back_its_line_alone() {
    let (mut rig, dana, bob) = with_a_board();
    let (kim, lee) = (rig.join("kim"), rig.join("lee"));
    let lees = rig.person(&lee).unwrap();
    for machine in [&bob, &kim, &lee] {
        let link = rig.open(machine).unwrap();
        rig.sign_in("bob", Some(&link)).unwrap();
    }
    assert_eq!(waiting(&rig.people(&dana)).len(), 2);
    rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": kim.principal}))
        .unwrap();
    let lines = waiting(&rig.people(&dana));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["person_id"], json!(lees));
    rig.done();
}

#[test]
fn a_link_for_a_person_who_was_joined_is_the_other_ones() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.join("kim");
    let (sams, kims) = (rig.person(&sam).unwrap(), rig.person(&kim).unwrap());
    rig.of_member(&dana, "/v1/board/join", json!({"into": sams, "person_id": kims}))
        .unwrap();
    let made = rig
        .of_member(&dana, "/v1/board/invite", json!({"person_id": kims}))
        .unwrap();
    assert_eq!(made["person_id"], json!(sams));
    rig.done();
}

#[test]
fn what_a_person_starred_is_theirs_alone_in_their_own_order_and_goes_with_them() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.lets_in(&sam, "kim");
    rig.lets_in(&sam, "lou");
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    let put = |star: &str, place| Act::Star(team.clone(), star.to_owned(), place);
    let stars = |answer: &Value| answer["stars"].clone();
    let mine =
        |rig: &mut Rig, account: &str| rig.act(account, &Act::Me).unwrap()["teams"][0]["stars"].clone();
    assert_eq!(mine(&mut rig, "kim"), json!([]));
    for star in ["board/1", "board?tag=web", "roadmap/2"] {
        rig.act("kim", &put(star, Some(0))).unwrap();
    }
    assert_eq!(
        mine(&mut rig, "kim"),
        json!(["roadmap/2", "board?tag=web", "board/1"])
    );
    // To another place, behind the last too; and what stands there already writes nothing.
    let moved = rig.act("kim", &put("roadmap/2", Some(1))).unwrap();
    assert_eq!(stars(&moved), json!(["board?tag=web", "roadmap/2", "board/1"]));
    let moved = rig.act("kim", &put("board?tag=web", Some(50))).unwrap();
    assert_eq!(stars(&moved), json!(["roadmap/2", "board/1", "board?tag=web"]));
    let entries = rig.log.len();
    rig.act("kim", &put("board?tag=web", Some(2))).unwrap();
    rig.act("kim", &put("board/9", None)).unwrap();
    assert_eq!(rig.log.len(), entries);
    let less = rig.act("kim", &put("board/1", None)).unwrap();
    assert_eq!(stars(&less), json!(["roadmap/2", "board?tag=web"]));
    // Nobody else is shown them, and no file of the board has them.
    for other in ["lou", "dana"] {
        assert_eq!(mine(&mut rig, other), json!([]));
        let people = rig.act(other, &Act::People(team.clone())).unwrap();
        assert!(!people.to_string().contains("tag=web"));
    }
    assert!(rig.files().iter().all(|file| !file.content.contains("tag=web")));
    // Whoever is let in no more leaves none, everybody else keeps theirs, and there are none when they come back.
    rig.act("lou", &put("board/7", Some(0))).unwrap();
    rig.act("dana", &Act::Remove(team.clone(), kim.clone())).unwrap();
    assert_eq!(rig.state.teams[&team].access.stars.len(), 1);
    assert_eq!(mine(&mut rig, "lou"), json!(["board/7"]));
    assert_eq!(
        rig.act("kim", &put("board/1", Some(0))).unwrap_err().code,
        Code::Unauthorized
    );
    let back = invites_as(&mut rig, &dana, &kim);
    rig.sign_in("kim", Some(&back)).unwrap();
    assert_eq!(mine(&mut rig, "kim"), json!([]));
    rig.done();
}

#[test]
fn a_comment_a_person_put_away_stays_away_for_them_alone_until_they_take_it_back() {
    let (mut rig, dana, sam) = with_a_board();
    let ids = ["kim", "lou"].map(|name| rig.lets_in(&sam, name));
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    let note = |n: usize| format!("00000000000000a1 {n:08x}");
    let put = |note: &str, back: bool| Act::NoteAway(team.clone(), note.to_owned(), back);
    let mine =
        |rig: &mut Rig, account: &str| rig.act(account, &Act::Me).unwrap()["teams"][0]["notes_away"].clone();
    assert_eq!(mine(&mut rig, "kim"), json!([]));
    rig.act("kim", &put(&note(2), false)).unwrap();
    let answer = rig.act("kim", &put(&note(1), false)).unwrap();
    assert_eq!(answer["notes_away"], json!([note(2), note(1)]));
    // What is so already writes nothing.
    let entries = rig.log.len();
    rig.act("kim", &put(&note(2), false)).unwrap();
    rig.act("kim", &put(&note(3), true)).unwrap();
    assert_eq!(rig.log.len(), entries);
    let answer = rig.act("kim", &put(&note(2), true)).unwrap();
    assert_eq!(answer["notes_away"], json!([note(1)]));
    for what in [
        "",
        "00000000000000a1",
        "00000000000000a1 ",
        "00000000000000A1 00000001",
        "00000000000000a1 00000001 ",
        "00000000000000a1  0000001",
    ] {
        assert_eq!(
            reason(&rig.act("kim", &put(what, false)).unwrap_err()),
            "invalid_value"
        );
    }
    for other in ["lou", "dana"] {
        assert_eq!(mine(&mut rig, other), json!([]));
        let people = rig.act(other, &Act::People(team.clone())).unwrap();
        assert!(!people.to_string().contains("notes_away"));
    }
    assert!(
        rig.files()
            .iter()
            .all(|file| !file.content.contains("notes_away"))
    );
    // Two who turn out to be one have away what either put away, and one of them takes it back for both.
    rig.act("lou", &put(&note(4), false)).unwrap();
    rig.act("dana", &Act::Join(team.clone(), ids[1].clone(), ids[0].clone()))
        .unwrap();
    assert_eq!(mine(&mut rig, "kim"), json!([note(4), note(1)]));
    rig.act("lou", &put(&note(1), true)).unwrap();
    assert_eq!(mine(&mut rig, "kim"), json!([note(4)]));
    // The last ones are kept.
    let all = MAX_NOTES_AWAY;
    for n in 10..10 + all {
        rig.act("kim", &put(&note(n), false)).unwrap();
    }
    let kept = mine(&mut rig, "kim");
    let kept = kept.as_array().unwrap();
    assert_eq!(
        (kept.len(), &kept[0], &kept[all - 1]),
        (all, &json!(note(10)), &json!(note(9 + all)))
    );
    // Whoever is let in no more leaves none, and is somebody new when they come back.
    rig.act("dana", &Act::Remove(team.clone(), ids[1].clone()))
        .unwrap();
    assert!(rig.state.teams[&team].access.notes_away.is_empty());
    let back = invites_as(&mut rig, &dana, &ids[1]);
    rig.sign_in("lou", Some(&back)).unwrap();
    assert_eq!(mine(&mut rig, "lou"), json!([]));
    rig.done();
}

#[test]
fn what_a_person_put_away_stays_away_for_them_alone_and_ends_with_them() {
    let (mut rig, dana, sam) = with_a_board();
    let ids = ["kim", "lou"].map(|name| rig.lets_in(&sam, name));
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    let put = |what: &str| Act::PutAway(team.clone(), what.to_owned());
    let mine =
        |rig: &mut Rig, account: &str| rig.act(account, &Act::Me).unwrap()["teams"][0]["put_away"].clone();
    assert_eq!(mine(&mut rig, "kim"), json!([]));
    rig.act("kim", &put("welcome")).unwrap();
    let answer = rig.act("kim", &put("menu")).unwrap();
    assert_eq!(answer["put_away"], json!(["menu", "welcome"]));
    // What is away already writes nothing, and only what the app says once can be put away.
    let entries = rig.log.len();
    rig.act("kim", &put("menu")).unwrap();
    assert_eq!(rig.log.len(), entries);
    for what in ["", "Menu", "everything"] {
        assert_eq!(reason(&rig.act("kim", &put(what)).unwrap_err()), "invalid_value");
    }
    for other in ["lou", "dana"] {
        assert_eq!(mine(&mut rig, other), json!([]));
        let people = rig.act(other, &Act::People(team.clone())).unwrap();
        assert!(!people.to_string().contains("put_away"));
    }
    assert!(rig.files().iter().all(|file| !file.content.contains("put_away")));
    // Two who turn out to be one have away what either put away, whichever of them stays.
    rig.act("lou", &put("stars")).unwrap();
    rig.act("dana", &Act::Join(team.clone(), ids[1].clone(), ids[0].clone()))
        .unwrap();
    rig.act("lou", &put("keys")).unwrap();
    for account in ["kim", "lou"] {
        assert_eq!(
            mine(&mut rig, account),
            json!(["keys", "menu", "stars", "welcome"])
        );
    }
    // Whoever is let in no more leaves nothing, and is somebody new when they come back.
    rig.act("dana", &Act::Remove(team.clone(), ids[1].clone()))
        .unwrap();
    assert!(rig.state.teams[&team].access.put_away.is_empty());
    let back = invites_as(&mut rig, &dana, &ids[1]);
    rig.sign_in("lou", Some(&back)).unwrap();
    assert_eq!(mine(&mut rig, "lou"), json!([]));
    rig.done();
}

/// The switch of the timeline, set by the team's owner.
fn switch(team: &str, is: Option<For>) -> Act {
    Act::Trial(team.to_owned(), TIMELINE.name.to_owned(), is, BTreeSet::new())
}

fn people(ids: &[&String]) -> Option<For> {
    Some(For::People(ids.iter().map(|id| (*id).clone()).collect()))
}

/// What an account is told is on for it; null when nothing is.
fn is_on(rig: &mut Rig, account: &str) -> Value {
    rig.act(account, &Act::Me).unwrap()["teams"][0]["trials"].clone()
}

#[test]
fn a_feature_in_trial_is_on_for_whom_the_owner_says_and_nobody_else_hears_of_it() {
    let (mut rig, dana, sam) = with_a_board();
    let ids = ["kim", "lou"].map(|name| rig.lets_in(&sam, name));
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    let owner = rig.person(&dana).unwrap();
    let (everybody, some) = (json!({"timeline": "everybody"}), json!({"timeline": "some"}));
    let shown = rig.act("dana", &Act::Trials(team.clone())).unwrap();
    assert_eq!(shown["trials"].as_array().unwrap().len(), TRIALS.len());
    assert_eq!(
        shown["trials"][0],
        json!({"name": TIMELINE.name, "title": TIMELINE.title, "says": TIMELINE.says, "is": "off"})
    );
    for account in ["dana", "kim", "lou"] {
        assert_eq!(is_on(&mut rig, account), Value::Null);
    }

    // For everybody it is on for somebody who comes later too.
    rig.act("dana", &switch(&team, Some(For::Everybody))).unwrap();
    let max = rig.lets_in(&sam, "max");
    for account in ["dana", "kim", "lou", "max"] {
        assert_eq!(is_on(&mut rig, account), everybody);
    }

    // For chosen people it is on for them alone, and nobody but the owner reads who they are.
    let answer = rig.act("dana", &switch(&team, people(&[&ids[0]]))).unwrap();
    assert_eq!(
        (&answer["trials"][0]["is"], &answer["trials"][0]["people"]),
        (&json!("some"), &json!([ids[0]]))
    );
    assert_eq!(is_on(&mut rig, "kim"), some);
    for account in ["dana", "lou", "max"] {
        assert_eq!(is_on(&mut rig, account), Value::Null);
    }
    let _ = rig.lets_in(&sam, "ada");
    assert_eq!(is_on(&mut rig, "ada"), Value::Null);
    let of_the_team = rig.act("kim", &Act::People(team.clone())).unwrap();
    assert!(!of_the_team.to_string().contains("timeline"));

    // The same again writes nothing. The owner can be the only one, and nobody chosen is off.
    let entries = rig.log.len();
    rig.act("dana", &switch(&team, people(&[&ids[0]]))).unwrap();
    assert_eq!(rig.log.len(), entries);
    rig.act("dana", &switch(&team, people(&[&owner]))).unwrap();
    assert_eq!(is_on(&mut rig, "dana"), some);
    assert_eq!(is_on(&mut rig, "kim"), Value::Null);
    let answer = rig.act("dana", &switch(&team, people(&[]))).unwrap();
    assert_eq!(answer["trials"][0]["is"], "off");
    assert!(rig.state.teams[&team].trials.is_empty());

    // Nobody else reads or sets it, and nothing else is taken.
    for asked in [
        Act::Trials(team.clone()),
        switch(&team, Some(For::Everybody)),
        switch(&team, None),
    ] {
        assert_eq!(reason(&rig.act("kim", &asked).unwrap_err()), "not_owner");
        assert_eq!(rig.act("nobody", &asked).unwrap_err().code, Code::Unauthenticated);
    }
    let elsewhere = switch("another-team", None);
    assert_eq!(rig.act("dana", &elsewhere).unwrap_err().code, Code::Unauthorized);
    let unknown = Act::Trial(
        team.clone(),
        "no such feature".into(),
        Some(For::Everybody),
        BTreeSet::new(),
    );
    assert_eq!(reason(&rig.act("dana", &unknown).unwrap_err()), "invalid_value");
    let nobodys = switch(&team, people(&[&max, &"nobody".to_owned()]));
    assert_eq!(reason(&rig.act("dana", &nobodys).unwrap_err()), "invalid_value");
    assert!(rig.state.teams[&team].trials.is_empty());
    rig.done();
}

#[test]
fn whoever_is_out_of_the_team_is_off_the_list_and_a_list_with_nobody_left_is_off() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.lets_in(&sam, "kim");
    let lee = rig.join("lee");
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    // Somebody with no account yet can be chosen: they have it when they sign in.
    let lees = rig.person(&lee).unwrap();
    rig.act("dana", &switch(&team, people(&[&kim, &lees]))).unwrap();
    rig.act("dana", &Act::Remove(team.clone(), kim.clone())).unwrap();
    let shown = rig.act("dana", &Act::Trials(team.clone())).unwrap();
    assert_eq!(shown["trials"][0]["people"], json!([lees]));
    let link = rig.open(&lee).unwrap();
    rig.sign_in("lee", Some(&link)).unwrap();
    assert_eq!(is_on(&mut rig, "lee"), json!({"timeline": "some"}));

    // One who comes back is not chosen, and is not to be until they are back.
    let gone = switch(&team, people(&[&kim]));
    assert_eq!(reason(&rig.act("dana", &gone).unwrap_err()), "invalid_value");
    let back = invites_as(&mut rig, &dana, &kim);
    rig.sign_in("kim", Some(&back)).unwrap();
    assert_eq!(is_on(&mut rig, "kim"), Value::Null);

    // The last one of the list leaves by a command.
    rig.leave(&lee);
    let shown = rig.act("dana", &Act::Trials(team.clone())).unwrap();
    assert_eq!(shown["trials"][0]["is"], "off");
    assert!(rig.state.teams[&team].trials.is_empty());

    // On for everybody, nobody's end changes it.
    rig.act("dana", &switch(&team, Some(For::Everybody))).unwrap();
    rig.act("dana", &Act::Remove(team.clone(), kim)).unwrap();
    assert_eq!(is_on(&mut rig, "dana"), json!({"timeline": "everybody"}));
    rig.done();
}

#[test]
fn two_people_who_are_one_are_chosen_when_either_was() {
    // Whichever of the two stays, and whichever was chosen.
    for (stays, chosen) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let (mut rig, dana, sam) = with_a_board();
        let ids = ["kim", "lou"].map(|name| rig.lets_in(&sam, name));
        let link = rig.open(&dana).unwrap();
        rig.sign_in("dana", Some(&link)).unwrap();
        let team = rig.team.clone();
        rig.act("dana", &switch(&team, people(&[&ids[chosen]]))).unwrap();
        let joined = Act::Join(team.clone(), ids[stays].clone(), ids[1 - stays].clone());
        rig.act("dana", &joined).unwrap();
        for account in ["kim", "lou"] {
            assert_eq!(is_on(&mut rig, account), json!({"timeline": "some"}));
        }
        let shown = rig.act("dana", &Act::Trials(team.clone())).unwrap();
        assert_eq!(shown["trials"][0]["people"], json!([ids[stays]]));
        // Both ids are one name on the list.
        let both = rig
            .act("dana", &switch(&team, people(&[&ids[0], &ids[1]])))
            .unwrap();
        assert_eq!(both["trials"][0]["people"], json!([ids[stays]]));
        rig.done();
    }
}

#[test]
fn a_new_owner_has_the_switches_as_they_stand() {
    let (mut rig, dana, sam) = with_a_board();
    for who in [&dana, &sam] {
        let link = rig.open(who).unwrap();
        let name = if who.principal == dana.principal {
            "dana"
        } else {
            "sam"
        };
        rig.sign_in(name, Some(&link)).unwrap();
    }
    let team = rig.team.clone();
    let danas = rig.person(&dana).unwrap();
    rig.act("dana", &switch(&team, people(&[&danas]))).unwrap();
    let to = json!({"principal_ref": sam.principal});
    rig.owner(&dana, "/v1/team/transfer", to).unwrap();
    let shown = rig.act("sam", &Act::Trials(team.clone())).unwrap();
    assert_eq!(shown["trials"][0]["people"], json!([danas]));
    assert_eq!(is_on(&mut rig, "dana"), json!({"timeline": "some"}));
    assert_eq!(is_on(&mut rig, "sam"), Value::Null);
    let asked = switch(&team, None);
    assert_eq!(reason(&rig.act("dana", &asked).unwrap_err()), "not_owner");
    rig.act("sam", &asked).unwrap();
    assert_eq!(is_on(&mut rig, "dana"), Value::Null);
    rig.done();
}

#[test]
fn a_switch_that_this_server_does_not_know_is_passed_over() {
    let (mut rig, dana, _) = with_a_board();
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    let trials = &mut rig.state.teams.get_mut(&team).unwrap().trials;
    trials.insert("a later one".into(), For::Everybody);
    assert_eq!(is_on(&mut rig, "dana"), Value::Null);
    let shown = rig.act("dana", &Act::Trials(team)).unwrap();
    assert!(!shown.to_string().contains("a later one"), "{shown}");
}

#[test]
fn two_people_who_are_one_have_the_stars_of_both() {
    // Whose stay in front is the word of the one who stays, whichever of the two ids sorts first.
    for stays in [0, 1] {
        let (mut rig, dana, sam) = with_a_board();
        let ids = ["kim", "lou"].map(|name| rig.lets_in(&sam, name));
        let max = rig.lets_in(&sam, "max");
        let link = rig.open(&dana).unwrap();
        rig.sign_in("dana", Some(&link)).unwrap();
        let team = rig.team.clone();
        let put = |star: &str, place| Act::Star(team.clone(), star.to_owned(), place);
        for (account, star) in [("kim", "a"), ("kim", "both"), ("lou", "b"), ("lou", "both")] {
            rig.act(account, &put(star, Some(9))).unwrap();
        }
        let joined = Act::Join(team.clone(), ids[stays].clone(), ids[1 - stays].clone());
        rig.act("dana", &joined).unwrap();
        // Another person's end takes nothing of theirs, though the two lists still stand under two ids.
        rig.act("dana", &Act::Remove(team.clone(), max)).unwrap();
        for account in ["kim", "lou"] {
            assert_eq!(
                rig.act(account, &Act::Me).unwrap()["teams"][0]["stars"],
                [json!(["a", "both", "b"]), json!(["b", "both", "a"])][stays]
            );
        }
        let answer = rig.act("lou", &put("both", None)).unwrap();
        assert_eq!(answer["stars"], [json!(["a", "b"]), json!(["b", "a"])][stays]);
        assert_eq!(rig.state.teams[&team].access.stars.len(), 1);
        rig.done();
    }
}

#[test]
fn two_who_are_one_keep_all_they_starred_and_star_no_more_until_there_is_room() {
    let (mut rig, dana, sam) = with_a_board();
    let [kim, lou] = ["kim", "lou"].map(|name| rig.lets_in(&sam, name));
    let link = rig.open(&dana).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    let team = rig.team.clone();
    let put = |star: &str, place| Act::Star(team.clone(), star.to_owned(), place);
    for account in ["kim", "lou"] {
        for nth in 0..MAX_STARS {
            rig.act(account, &put(&format!("{account}/{nth}"), Some(nth)))
                .unwrap();
        }
    }
    rig.act("dana", &Act::Join(team.clone(), kim, lou)).unwrap();
    // The one that stands at the front is moved behind all the others.
    let moved = rig.act("kim", &put("kim/0", Some(2 * MAX_STARS))).unwrap();
    let stars = moved["stars"].as_array().unwrap();
    assert_eq!(
        (stars.len(), stars.last()),
        (2 * MAX_STARS, Some(&json!("kim/0")))
    );
    assert_eq!(
        reason(&rig.act("lou", &put("one/more", Some(0))).unwrap_err()),
        "too_many_stars"
    );
    rig.done();
}

#[test]
fn a_person_stars_no_more_than_the_side_bar_holds() {
    let (mut rig, _, sam) = with_a_board();
    rig.lets_in(&sam, "kim");
    let team = rig.team.clone();
    let put = |star: &str| Act::Star(team.clone(), star.to_owned(), Some(0));
    for nth in 0..MAX_STARS {
        rig.act("kim", &put(&format!("board/{nth}"))).unwrap();
    }
    assert_eq!(
        reason(&rig.act("kim", &put("board/one-more")).unwrap_err()),
        "too_many_stars"
    );
    // One of them can still be moved, and room is made by taking one away.
    rig.act("kim", &put("board/0")).unwrap();
    rig.act("kim", &Act::Star(team.clone(), "board/1".into(), None))
        .unwrap();
    rig.act("kim", &put("board/one-more")).unwrap();
    for (star, why) in [
        (String::new(), "invalid_value"),
        ("board?words=two words".into(), "invalid_value"),
        ("board/\u{e9}".into(), "invalid_value"),
        ("b".repeat(MAX_STAR_BYTES + 1), "too_long"),
    ] {
        assert_eq!(reason(&rig.act("kim", &put(&star)).unwrap_err()), why);
    }
    rig.done();
}

#[test]
fn whoever_signs_in_while_they_wait_goes_on_waiting_for_the_owner() {
    for word in ["yes", "somebody new", "joined", "none"] {
        let (mut rig, dana, sam) = with_a_board();
        let sams = rig.person(&sam).unwrap();
        let second = rig.join("sam");
        let id = rig.waits_with(&second).unwrap();
        rig.push(&second, vec![item_of_waiting(2, 310, "sam", &id)]);
        let link = rig.open(&second).unwrap();
        rig.sign_in("mallory", Some(&link)).unwrap();
        // They have a person, with the id they wrote with, and nobody has said who that is.
        assert_eq!(rig.person_of("mallory"), Some(id.clone()));
        assert_eq!((maker(&rig, 2).1, waits(&rig, &id)), (id.clone(), true));
        assert!(!waits(&rig, &sams));
        // What they invite somebody to says so.
        let link = rig.invite(&second, "Kim");
        let page = look(&rig.state, &link, rig.now()).unwrap();
        assert_eq!(page["by"]["waits"], json!(true));
        let link = rig.invite(&sam, "Kim");
        let page = look(&rig.state, &link, rig.now()).unwrap();
        assert_eq!(page["by"].get("waits"), None);
        // Another label does not end it, and neither does the whole list.
        rig.confirm(&dana, json!({"all": true}));
        let line = text(&waiting(&rig.people(&dana))[0], "line");
        let part = json!({"principal_ref": second.principal});
        match word {
            "yes" => drop(rig.confirm(&dana, json!({"lines": [line]}))),
            "somebody new" => {
                let answered = rig.of_member(&dana, "/v1/board/part", part.clone()).unwrap();
                assert_eq!(answered["person_id"], json!(id), "they are who they are already");
            }
            "joined" => {
                let body = json!({"into": sams, "person_id": id});
                rig.of_member(&dana, "/v1/board/join", body).unwrap();
            }
            _ => {
                rig.join_again(&second, "samuel");
                assert!(waits(&rig, &id));
                rig.done();
                continue;
            }
        }
        let is = if word == "somebody new" { &id } else { &sams };
        assert_eq!((&maker(&rig, 2).1, waits(&rig, is)), (is, false), "{word}");
        assert_eq!(rig.person_of("mallory").as_ref(), Some(is));
        assert!(waiting(&rig.people(&dana)).is_empty());
        // From then on the word parts, as of anybody.
        if word == "somebody new" {
            let answered = rig.of_member(&dana, "/v1/board/part", part).unwrap();
            assert_ne!(answered["person_id"], json!(id));
        }
        rig.done();
    }
}

#[test]
fn one_who_could_be_either_of_two_is_shown_to_the_owner_as_each() {
    let (mut rig, dana, sam) = with_a_board();
    // The owner says of a second Sam that he is another one.
    let other = rig.join("sam");
    let part = |who: &Member| json!({"principal_ref": who.principal});
    rig.of_member(&dana, "/v1/board/part", part(&other)).unwrap();
    let third = rig.join("sam");
    let link = rig.open(&third).unwrap();
    rig.sign_in("third", Some(&link)).unwrap();
    let person = rig.person_of("third").unwrap();
    assert!(waits(&rig, &person));
    let lines = waiting(&rig.people(&dana));
    let mut could_be: Vec<_> = lines.iter().map(|line| text(line, "into")).collect();
    could_be.sort();
    let mut both = [rig.person(&sam).unwrap(), rig.person(&other).unwrap()];
    both.sort();
    assert_eq!(could_be, both);
    assert!(
        lines
            .iter()
            .all(|line| line["person_id"] == *person && line["apart"] == true)
    );
    // Nobody is both of them.
    let keys: Vec<_> = lines.iter().map(|line| text(line, "line")).collect();
    let error = rig
        .of_member(&dana, "/v1/board/confirm", json!({"lines": keys}))
        .unwrap_err();
    assert_eq!(refused(&error).0, Code::InvalidInput);
    rig.confirm(&dana, json!({"lines": [keys[0]]}));
    assert!(waiting(&rig.people(&dana)).is_empty());
    assert_eq!(rig.person_of("third"), Some(text(&lines[0], "into")));
    rig.done();
}

/// Whether somebody else's name stands unmarked under what the one who waits wrote.
fn is_marked(rig: &Rig, n: u32) -> bool {
    let (_, id) = maker(rig, n);
    id.is_empty() || waits(rig, &id)
}

/// A team in which a second Bob waits, who has written work item 2.
fn one_writes_who_waits() -> (Rig, Member, Member, Member, String) {
    let (mut rig, dana, bob, second) = one_waits();
    let id = rig.waits_with(&second).unwrap();
    rig.push(&second, vec![item_of_waiting(2, 310, "bob", &id)]);
    assert!(is_marked(&rig, 2));
    (rig, dana, bob, second, id)
}

impl Rig {
    fn signs_in(&mut self, who: &Member, account: &str) {
        let link = self.open(who).unwrap();
        self.sign_in(account, Some(&link)).unwrap();
    }

    fn parts(&mut self, owner: &Member, who: &Member) -> String {
        let part = json!({"principal_ref": who.principal});
        let answered = self.of_member(owner, "/v1/board/part", part).unwrap();
        text(&answered, "person_id")
    }
}

#[test]
fn nobody_who_waits_ends_it_by_an_invitation_of_their_own() {
    let (mut rig, dana, bob, second, _) = one_writes_who_waits();
    let link = rig.invite(&second, "bob");
    rig.sign_in("mallory", Some(&link)).unwrap();
    rig.signs_in(&second, "mallory");
    assert!(is_marked(&rig, 2));
    let lines = waiting(&rig.people(&dana));
    let person = rig.person_of("mallory").unwrap();
    assert_eq!(
        (lines.len(), &lines[0]["person_id"], &lines[0]["into"]),
        (1, &json!(person), &json!(rig.person(&bob)))
    );
    assert_eq!(rig.parts(&dana, &second), person);
    assert!(!is_marked(&rig, 2));
    assert!(waiting(&rig.people(&dana)).is_empty());
    rig.done();
}

#[test]
fn whoever_was_invited_and_is_the_one_their_machine_says_is_asked_about_once() {
    let (mut rig, dana, sam) = with_a_board();
    let link = rig.invite(&dana, "sam");
    rig.sign_in("sam", Some(&link)).unwrap();
    rig.signs_in(&sam, "sam");
    let lines = waiting(&rig.people(&dana));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let sams = rig.person_of("sam").unwrap();
    assert!(!waits(&rig, &sams));
    rig.done();
}

#[test]
fn nobody_who_waits_ends_it_by_another_label_and_back() {
    let (mut rig, dana, _, second, _) = one_writes_who_waits();
    rig.join_again(&second, "robert");
    assert_eq!(maker(&rig, 2).0, "robert");
    rig.join_again(&second, "bob");
    assert_eq!(maker(&rig, 2).0, "robert", "a colleague goes by the other one");
    assert!(waiting(&rig.people(&dana)).is_empty());
    rig.done();
}

#[test]
fn a_word_about_somebody_else_ends_nothing() {
    let (mut rig, dana, _, second, id) = one_writes_who_waits();
    rig.signs_in(&second, "mallory");
    let other = rig.join("robert");
    rig.signs_in(&other, "mallory");
    let lines = waiting(&rig.people(&dana));
    let about_robert = lines.iter().find(|line| line["into"] == *id).unwrap();
    rig.confirm(&dana, json!({"lines": [about_robert["line"]]}));
    assert!(is_marked(&rig, 2));
    let lines = waiting(&rig.people(&dana));
    assert_eq!((lines.len(), &lines[0]["person_id"]), (1, &json!(id)));
    // When it is the colleague who turns out to be them, nothing is left to ask.
    let into = lines[0]["into"].clone();
    rig.of_member(&dana, "/v1/board/join", json!({"into": id, "person_id": into}))
        .unwrap();
    assert!(!is_marked(&rig, 2));
    assert!(waiting(&rig.people(&dana)).is_empty());
    rig.done();
}

#[test]
fn somebody_new_with_two_machines_stays_one_person() {
    let (mut rig, dana, _, second, id) = one_writes_who_waits();
    rig.signs_in(&second, "bob the new");
    let laptop = rig.join("bob");
    rig.signs_in(&laptop, "bob the new");
    assert_eq!(rig.parts(&dana, &laptop), id);
    assert_eq!(
        (rig.person(&second), rig.person(&laptop)),
        (Some(id.clone()), Some(id.clone()))
    );
    assert!(!is_marked(&rig, 2));
    assert!(waiting(&rig.people(&dana)).is_empty());
    // Once more, and the one machine is somebody else's.
    assert_ne!(rig.parts(&dana, &laptop), id);
    rig.done();
}

#[test]
fn somebody_new_is_said_after_a_server_that_did_not_know_who_waits() {
    let (mut rig, dana, _, second, id) = one_writes_who_waits();
    rig.signs_in(&second, "mallory");
    // What a server from before keeps of it. The board has the file that says they wait.
    let people = &mut rig.state.teams.get_mut(&rig.team).unwrap().people;
    people
        .persons
        .values_mut()
        .for_each(|person| person.waits = false);
    let last = |rig: &Rig| {
        let start = format!("people/{id}/");
        let mut files: Vec<_> = rig
            .files()
            .into_iter()
            .filter(|file| file.path.starts_with(&start))
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.pop().unwrap().content
    };
    assert!(last(&rig).contains("\"waits\":true"));
    assert_eq!(rig.parts(&dana, &second), id);
    assert!(!last(&rig).contains("waits"));
    assert_eq!(rig.person_of("mallory"), Some(id.clone()));
}

#[test]
fn no_word_of_the_owner_and_no_file_has_a_known_person_wait() {
    // The owner says that a second machine is the one whom the label made, while the sign-in's line waits.
    let (mut rig, dana, sam) = with_a_board();
    let old = rig.person(&sam).unwrap();
    let link = rig.invite(&dana, "sam");
    rig.sign_in("sam", Some(&link)).unwrap();
    rig.signs_in(&sam, "sam");
    rig.join("sam");
    let lines = waiting(&rig.people(&dana));
    let of_desk = |line: &&Value| line["person_id"] == *old && line.get("principal_ref").is_some();
    let line = lines.iter().find(of_desk).unwrap();
    rig.confirm(&dana, json!({"lines": [line["line"]]}));
    rig.push(&dana, vec![item(5, 340, "dana", None, None)]);
    assert!(!waits(&rig, &old));
    rig.done();

    // A member's file says that the owner is that member, in a team that moves in.
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let sam = rig.join("sam");
    rig.push(&dana, vec![item(1, 50, "sam", None, None)]);
    let owner = rig.person(&dana).unwrap();
    let sams = text(&waiting(&rig.people(&dana))[0], "person_id");
    let file = json!({"name": "dana", "labels": [{"label": "dana"}], "into": sams});
    rig.push(&sam, vec![claim(&owner, 50, file)]);
    rig.push(&sam, vec![item(6, 70, "sam", None, None)]);
    assert!(!waits(&rig, &owner));
    let line = line_of(&mut rig, &dana, &sam);
    rig.confirm(&dana, json!({"lines": [line]}));
    rig.confirm(&dana, json!({"move_done": true}));
    rig.join_again(&sam, "dana");
    let team = &rig.state.teams[&rig.team].people;
    assert_eq!((team.label_of(&sams), team.label_of(&owner)), ("sam", "dana"));
    rig.done();
}

#[test]
fn whoever_was_shown_by_a_label_can_go_back_to_it() {
    let (mut rig, dana, bob, second) = one_waits();
    rig.parts(&dana, &second);
    for who in [&bob, &second] {
        let id = rig.person(who).unwrap();
        rig.join_again(who, "robert the other");
        rig.join_again(who, "bob");
        assert_eq!(rig.state.teams[&rig.team].people.label_of(&id), "bob");
    }
    // Neither a member with no label nor one invited by another name was ever shown by it.
    let nameless = rig.join("");
    let link = rig.invite(&dana, "carl");
    rig.sign_in("carl", Some(&link)).unwrap();
    let third = rig.join("bob");
    rig.signs_in(&third, "carl");
    for who in [&nameless, &third] {
        let id = rig.person(who).unwrap();
        for label in ["bob", "another", "bob"] {
            rig.join_again(who, label);
            assert_ne!(rig.state.teams[&rig.team].people.label_of(&id), "bob");
        }
        rig.join_again(who, "");
    }
    rig.done();
}

fn shown_by(rig: &Rig, id: &str) -> String {
    rig.state.teams[&rig.team].people.label_of(id).to_owned()
}

#[test]
fn nobody_has_the_label_from_a_person_who_waited_and_turned_out_to_be_them() {
    for between in [None, Some("robert")] {
        let (mut rig, dana, _, second, id) = one_writes_who_waits();
        let known = rig.join("mallory");
        let mallory = rig.person(&known).unwrap();
        rig.signs_in(&second, "mallory");
        if let Some(label) = between {
            rig.join_again(&second, label);
        }
        rig.of_member(&dana, "/v1/board/join", json!({"into": mallory, "person_id": id}))
            .unwrap();
        for who in [&known, &second] {
            rig.join_again(who, "carl");
            rig.join_again(who, "bob");
            assert_eq!(shown_by(&rig, &mallory), "carl");
        }
        rig.done();
    }
}

#[test]
fn that_two_machines_are_one_persons_does_not_say_that_they_are_no_colleague() {
    let (mut rig, dana, bob, second, id) = one_writes_who_waits();
    let known = rig.join("mallory");
    let mallory = rig.person(&known).unwrap();
    rig.join_again(&known, "bob");
    rig.join_again(&known, "mallory");
    rig.signs_in(&second, "mallory");
    rig.signs_in(&known, "mallory");
    let lines = waiting(&rig.people(&dana));
    let of_both = |line: &&Value| line["person_id"] == *mallory && line["into"] == *id;
    let line = lines.iter().find(of_both).unwrap();
    rig.confirm(&dana, json!({"lines": [line["line"]]}));
    assert!(is_marked(&rig, 2));
    let lines = waiting(&rig.people(&dana));
    assert_eq!(
        (lines.len(), &lines[0]["person_id"], &lines[0]["into"]),
        (1, &json!(id), &json!(rig.person(&bob)))
    );
    rig.done();
}

#[test]
fn whoever_turns_out_to_be_the_known_colleague_waits_no_more_whoever_else_has_the_name() {
    for is_settled in [false, true] {
        let (mut rig, dana, bob, second, id) = one_writes_who_waits();
        let third = rig.join("bob");
        rig.signs_in(&third, "another");
        if is_settled {
            rig.parts(&dana, &third);
        }
        rig.signs_in(&second, "bob");
        assert!(is_marked(&rig, 2));
        let known = rig.person(&bob).unwrap();
        rig.of_member(&dana, "/v1/board/join", json!({"into": id, "person_id": known}))
            .unwrap();
        assert!(!is_marked(&rig, 2));
        let other = rig.person(&third).unwrap();
        assert_eq!(waits(&rig, &other), !is_settled);
        let lines = waiting(&rig.people(&dana));
        assert!(lines.iter().all(|line| line["person_id"] != *id), "{lines:?}");
        rig.done();
    }
}

/// The board's app shows an address by what is before its at sign.
#[test]
fn whoever_reads_as_what_the_app_makes_of_a_colleagues_address_waits() {
    let (mut rig, dana) = Rig::new("dana");
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    let bob = rig.join("bob@example.com");
    let bobs = rig.person(&bob).unwrap();
    // Another address, and another name, are nobody else's.
    let (elsewhere, bobby) = (rig.join("bob@elsewhere.com"), rig.join("bobby"));
    let elsewheres = rig.person(&elsewhere).unwrap();
    assert!(rig.person(&bobby).is_some());
    assert!(waiting(&rig.people(&dana)).is_empty());
    // With two of them a line for each.
    let second = rig.join("BOB");
    assert_eq!(rig.person(&second), None);
    let id = rig.waits_with(&second).unwrap();
    rig.push(&second, vec![item_of_waiting(2, 310, "BOB", &id)]);
    assert!(is_marked(&rig, 2));
    let lines = waiting(&rig.people(&dana));
    let mut asked: Vec<String> = lines.iter().map(|line| text(line, "person_id")).collect();
    asked.sort();
    let mut both = vec![bobs.clone(), elsewheres];
    both.sort();
    assert_eq!(asked, both);
    assert!(lines.iter().all(|line| line["apart"] == json!(true)));
    // A sign-in does not end it, and the owner's word does.
    rig.signs_in(&second, "mallory");
    assert!(is_marked(&rig, 2));
    assert_eq!(waiting(&rig.people(&dana)).len(), 2);
    assert_eq!(rig.parts(&dana, &second), id);
    assert!(!is_marked(&rig, 2));
    assert!(waiting(&rig.people(&dana)).is_empty());
    // Whoever is known already is not shown by it, and Bob himself is.
    rig.join_again(&bobby, "bob");
    let bobbys = rig.person(&bobby).unwrap();
    assert_eq!(shown_by(&rig, &bobbys), "bobby");
    rig.done();

    let (mut rig, dana) = Rig::new("dana");
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    let (bob, carl) = (rig.join("bob@example.com"), rig.join("carl"));
    let [bobs, carls] = [&bob, &carl].map(|who| rig.person(who).unwrap());
    let named = |rig: &mut Rig, id: &str| {
        let body = json!({"person_id": id, "name": "Bob"});
        rig.owner(&dana, "/v1/board/name", body).is_ok()
    };
    assert!(!named(&mut rig, &carls));
    rig.join_again(&bob, "bob");
    assert_eq!(shown_by(&rig, &bobs), "bob");
    rig.join_again(&bob, "bob@example.com");
    assert!(named(&mut rig, &bobs));
    rig.done();

    // Nobody takes it for themselves, whatever labels they took: the owner alone gives it to one of two.
    let (mut rig, dana) = Rig::new("dana");
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    rig.join("bob@example.com");
    let (eve, other) = (rig.join("eve"), rig.join("bob@elsewhere.com"));
    let me = |rig: &mut Rig, who: &Member| {
        let id = rig.person(who).unwrap();
        let body = json!({"person_id": id, "name": "bob"});
        rig.of_member(who, "/v1/board/name", body).is_ok()
    };
    for label in ["bob@example.com", "bob@elsewhere.com", "eve"] {
        rig.join_again(&eve, label);
        assert!(!me(&mut rig, &eve), "{label}");
    }
    assert!(!me(&mut rig, &other));
    let others = rig.person(&other).unwrap();
    let body = json!({"person_id": others, "name": "bob"});
    rig.owner(&dana, "/v1/board/name", body).unwrap();
    rig.done();
}

/// The files of a team, taken in by another server on which only the owner is yet.
fn moved(old: &Rig) -> (Rig, Member) {
    let mut rig = Rig::moving();
    rig.clock = 1000;
    let dana = rig.join("dana");
    rig.push(&dana, old.files());
    (rig, dana)
}

#[test]
fn whoever_turned_out_to_be_one_who_waits_is_marked_after_a_move_too() {
    // Two machines and one account: the second one's id leads to the person of the first, of whom nobody has spoken.
    let (mut old, owner, _, second, _) = one_writes_who_waits();
    let laptop = old.join("bob");
    let id = old.waits_with(&laptop).unwrap();
    old.push(&laptop, vec![item_of_waiting(3, 320, "bob", &id)]);
    old.signs_in(&second, "mallory");
    old.signs_in(&laptop, "mallory");
    assert!(is_marked(&old, 3));
    let (mut rig, dana) = moved(&old);
    assert!(is_marked(&rig, 2) && is_marked(&rig, 3));
    rig.confirm(&dana, json!({"move_done": true}));
    assert!(is_marked(&rig, 2) && is_marked(&rig, 3));
    rig.done();

    // Once the owner has said who they are, the file that leads to them says no more that they wait.
    old.parts(&owner, &second);
    assert!(!is_marked(&old, 3));
    let start = format!("people/{id}/");
    let files = old.files();
    let mut files: Vec<_> = files
        .iter()
        .filter(|file| file.path.starts_with(&start))
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    assert!(!files.last().unwrap().content.contains("waits"));
    old.done();
}

#[test]
fn no_file_that_has_everybody_wait_ends_it() {
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let bob = rig.join("bob");
    rig.push(&dana, vec![item(1, 50, "bob", None, None)]);
    let bobs = text(&waiting(&rig.people(&dana))[0], "person_id");
    let mallory = rig.join("bob");
    let id = rig.waits_with(&mallory).unwrap();
    rig.push(&mallory, vec![item_of_waiting(2, 60, "bob", &id)]);
    let file = json!({"name": "bob", "labels": [{"label": "bob"}], "waits": true});
    let files = [bobs.as_str(), "00000000000000ee"].map(|of| claim(of, 50, file.clone()));
    rig.push(&mallory, files.to_vec());
    rig.signs_in(&mallory, "mallory");
    rig.confirm(&dana, json!({"move_done": true}));
    rig.push(&dana, vec![item(6, 70, "dana", None, None)]);
    assert!(is_marked(&rig, 2));
    // The real one is confirmed as ever, and the owner can say of the other that they are somebody new.
    let lines = waiting(&rig.people(&dana));
    let of_bob = |line: &&Value| {
        line["person_id"] == *bobs && line.get("principal_ref") == Some(&json!(bob.principal))
    };
    let line = lines.iter().find(of_bob).unwrap();
    rig.confirm(&dana, json!({"lines": [line["line"]]}));
    assert!(!waits(&rig, &bobs));
    assert!(is_marked(&rig, 2));
    rig.parts(&dana, &mallory);
    assert!(!is_marked(&rig, 2));
    rig.done();
}

#[test]
fn the_colleague_who_turns_out_to_be_the_one_who_waits_ends_it_while_a_team_moves_in() {
    let mut rig = Rig::moving();
    let dana = rig.join("dana");
    let bob = rig.join("bob");
    rig.push(&dana, vec![item(1, 50, "bob", None, None)]);
    rig.signs_in(&bob, "bob");
    let id = rig.person(&bob).unwrap();
    assert!(waits(&rig, &id));
    let lines = waiting(&rig.people(&dana));
    let line = lines.iter().find(|line| line.get("into").is_some()).unwrap();
    rig.of_member(
        &dana,
        "/v1/board/join",
        json!({"into": id, "person_id": line["into"]}),
    )
    .unwrap();
    assert!(!waits(&rig, &id));
    rig.done();
}

#[test]
fn no_file_ends_it_in_a_team_that_moves_in() {
    let (mut old, _, _, second, id) = one_writes_who_waits();
    old.signs_in(&second, "mallory");
    let files = old.files();
    let mut rig = Rig::moving();
    rig.clock = 1000;
    let dana = rig.join("dana");
    rig.push(&dana, files);
    assert!(is_marked(&rig, 2));
    let mallory = rig.join("bob");
    let file = json!({"name": "bob", "labels": [{"label": "bob"}]});
    rig.push(&mallory, vec![claim(&id, 40, file)]);
    assert!(is_marked(&rig, 2));
    rig.confirm(&dana, json!({"move_done": true}));
    assert!(is_marked(&rig, 2));
    let lines = waiting(&rig.people(&dana));
    let line = lines
        .iter()
        .find(|line| line["person_id"] == *id && line.get("into").is_some());
    rig.confirm(&dana, json!({"lines": [line.unwrap()["line"]]}));
    assert!(!is_marked(&rig, 2));
    rig.done();
}

impl Rig {
    /// Lets somebody in whom a member invites by that name, with an account of its own, and says whether the member was
    /// told that they wait.
    fn lets_in_as(&mut self, who: &Member, name: &str, account: &str) -> (String, bool) {
        let answer = self.of_member(who, "/v1/board/invite", json!({"name": name}));
        let answer = answer.unwrap();
        self.sign_in(account, Some(&secret_of(&answer))).unwrap();
        (self.person_of(account).unwrap(), answer.get("waits").is_some())
    }

    /// Whom the owner is asked of that person.
    fn asked_of(&mut self, owner: &Member, person_id: &str) -> Vec<String> {
        let lines = waiting(&self.people(owner));
        let of = lines.iter().filter(|line| line["person_id"] == person_id);
        of.map(|line| text(line, "into")).collect()
    }

    fn says_new(&mut self, owner: &Member, person_id: &str) -> Result<Value, Error> {
        self.of_member(owner, "/v1/board/part", json!({"person_id": person_id}))
    }
}

#[test]
fn whoever_is_invited_under_a_colleagues_name_waits_for_the_owner() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.join("kim@example.com");
    let kims = rig.person(&kim).unwrap();
    for name in ["Rob", "Robin"] {
        rig.of_member(&kim, "/v1/board/name", json!({"name": name}))
            .unwrap();
    }
    let lou = rig.join("lou");
    let lous = rig.person(&lou).unwrap();
    rig.join_again(&lou, "louise");
    let (max, told) = rig.lets_in_as(&sam, "Max", "max");
    assert!(!told && !waits(&rig, &max), "nobody has that name");
    // A label, what the app shows of one, a given name with and without the label, one from before, and an invited one's.
    let names = [
        ("SAM", rig.person(&sam).unwrap()),
        ("kim@example.com", kims.clone()),
        ("kim", kims.clone()),
        ("robin", kims.clone()),
        ("Robin (kim@example.com)", kims.clone()),
        ("rob", kims),
        ("lou", lous),
        ("max", max),
    ];
    for (n, (name, is)) in names.into_iter().enumerate() {
        // The owner's own invitation is no exception: whoever opens a link first is let in by it.
        let who = if n % 2 == 0 { &sam } else { &dana };
        let (person, told) = rig.lets_in_as(who, name, &format!("m{n}"));
        assert!(told && waits(&rig, &person), "{name}");
        assert!(!waits(&rig, &is), "{name}");
        // The owner has the names of those before, whom the test joins into her.
        assert!(rig.asked_of(&dana, &person).contains(&is), "{name}");
        rig.says_new(&dana, &person).unwrap();
        assert!(!waits(&rig, &person), "{name}");
        // The next one of that name could be either, so this one is made the owner's.
        let again = json!({"person_id": person});
        rig.of_member(
            &dana,
            "/v1/board/join",
            json!({"into": rig.person(&dana).unwrap(), "person_id": person}),
        )
        .unwrap();
        assert!(
            rig.of_member(&dana, "/v1/board/part", again).is_err(),
            "that is for good"
        );
    }
    rig.done();
}

#[test]
fn the_owner_says_who_somebody_is_who_was_invited_under_a_colleagues_name() {
    for word in ["yes", "somebody new"] {
        let (mut rig, dana, sam) = with_a_board();
        let sams = rig.person(&sam).unwrap();
        let (second, _) = rig.lets_in_as(&sam, "Sam", "second");
        let lines = waiting(&rig.people(&dana));
        assert_eq!((lines.len(), &lines[0]["apart"]), (1, &json!(true)));
        // The whole list leaves them out.
        rig.confirm(&dana, json!({"all": true}));
        assert!(waits(&rig, &second));
        if word == "yes" {
            rig.confirm(&dana, json!({"lines": [lines[0]["line"]]}));
            assert_eq!(rig.person_of("second"), Some(sams));
        } else {
            let answered = rig.says_new(&dana, &second).unwrap();
            assert_eq!(answered["person_id"], json!(second));
            assert_eq!(answered.get("principal_ref"), None);
            assert_eq!(rig.person_of("second"), Some(second.clone()));
            assert!(!waits(&rig, &second));
            // Said once more it changes nothing, and a machine of theirs does not bring the question back.
            let files = rig.files().len();
            rig.says_new(&dana, &second).unwrap();
            assert_eq!(rig.files().len(), files);
            let desk = rig.join("second@desk");
            rig.signs_in(&desk, "second");
            assert_eq!(rig.person(&desk), Some(second.clone()));
            assert!(!waits(&rig, &second));
        }
        // What the label of a second machine did is a question about that label, and none about them.
        assert!(rig.asked_of(&dana, &second).is_empty());
        rig.done();
    }
}

#[test]
fn only_the_owner_says_of_a_person_that_they_are_nobody_else() {
    let (mut rig, dana, sam) = with_a_board();
    let (second, _) = rig.lets_in_as(&sam, "Sam", "second");
    assert_eq!(rig.says_new(&sam, &second).unwrap_err().code, Code::Unauthorized);
    let act = Act::Part(rig.team.clone(), Parted::Person(second.clone()));
    assert!(rig.act("second", &act).is_err());
    assert!(waits(&rig, &second));
    for (body, field) in [
        (json!({"person_id": "0000000000000000"}), "person_id"),
        (json!({}), "principal_ref"),
        (
            json!({"person_id": second, "principal_ref": sam.principal}),
            "person_id",
        ),
    ] {
        let error = rig.of_member(&dana, "/v1/board/part", body).unwrap_err();
        assert_eq!(refused(&error), (Code::InvalidInput, field));
    }
    // Of somebody who waits for nobody it changes nothing.
    let sams = rig.person(&sam).unwrap();
    rig.says_new(&dana, &sams).unwrap();
    assert_eq!(rig.person(&sam), Some(sams));
    rig.done();
}

#[test]
fn whoever_came_with_a_board_and_never_joins_is_said_to_be_somebody_new() {
    let (mut old, _, sam) = with_a_board();
    let (second, _) = old.lets_in_as(&sam, "Sam", "second");
    let (mut rig, dana) = moved(&old);
    assert!(waits(&rig, &second));
    assert_eq!(rig.asked_of(&dana, &second).len(), 1);
    rig.says_new(&dana, &second).unwrap();
    assert!(!waits(&rig, &second));
    assert!(rig.asked_of(&dana, &second).is_empty());
    // The files of the one before do not bring it back.
    rig.push(&dana, old.files());
    assert!(!waits(&rig, &second));
    rig.done();
}

#[test]
fn who_waits_goes_on_waiting_when_the_name_is_the_colleagues_no_more() {
    // An invited colleague joins with a label and then with another; a given name changes, alone and with a label beside it.
    for (word, name) in [("invited", "Robin"), ("given", "Robin"), ("given", "Robin (kim)")] {
        let (mut rig, dana, sam) = with_a_board();
        let kim = rig.join("kim");
        let theirs = if word == "invited" {
            let (robin, _) = rig.lets_in_as(&dana, "Robin", "robin");
            rig.signs_in(&kim, "robin");
            robin
        } else {
            rig.of_member(&kim, "/v1/board/name", json!({"name": "Robin"}))
                .unwrap();
            rig.person(&kim).unwrap()
        };
        let (second, told) = rig.lets_in_as(&sam, name, "second");
        assert!(told && waits(&rig, &second), "{word} {name}");
        if word == "invited" {
            rig.join_again(&kim, "kim-laptop");
        } else {
            rig.of_member(&kim, "/v1/board/name", json!({"name": "Rob"}))
                .unwrap();
        }
        assert!(waits(&rig, &second), "{word} {name}");
        assert_eq!(rig.asked_of(&dana, &second), [theirs.as_str()], "{word} {name}");
        let (third, told) = rig.lets_in_as(&sam, name, "third");
        assert!(told && waits(&rig, &third), "{word} {name}");
        rig.says_new(&dana, &second).unwrap();
        assert!(!waits(&rig, &second) && waits(&rig, &third), "{word} {name}");
        rig.done();
    }
}

#[test]
fn a_former_name_moves_with_the_board() {
    let (mut old, _, sam) = with_a_board();
    let kim = old.join("kim");
    for name in ["Rob", "Robin"] {
        old.of_member(&kim, "/v1/board/name", json!({"name": name}))
            .unwrap();
    }
    let kims = old.person(&kim).unwrap();
    let (second, _) = old.lets_in_as(&sam, "Rob", "second");
    let (mut rig, dana) = moved(&old);
    assert_eq!(rig.asked_of(&dana, &second), [kims.as_str()]);
    // Nor does a member push it out with others.
    let mallory = rig.join("mallory");
    for seq in 50..90 {
        let file = json!({"name": format!("Junk {seq}")});
        rig.push(&mallory, vec![claim(&kims, seq, file)]);
    }
    assert_eq!(rig.asked_of(&dana, &second), [kims.as_str()]);
    // The same board once more changes nothing.
    let people = rig.state.teams[&rig.team].people.clone();
    rig.push(&dana, old.files());
    assert_eq!(rig.state.teams[&rig.team].people, people);
    rig.confirm(&dana, json!({"move_done": true}));
    rig.push(&dana, vec![item(9, 1500, "dana", None, None)]);
    assert!(waits(&rig, &second));
    assert_eq!(rig.asked_of(&dana, &second), [kims]);
    rig.says_new(&dana, &second).unwrap();
    assert!(!waits(&rig, &second));
    rig.done();
}

#[test]
fn no_later_file_brings_back_what_the_owner_answered() {
    let (mut old, _, sam) = with_a_board();
    let (second, _) = old.lets_in_as(&sam, "Sam", "second");
    let sams = old.person(&sam).unwrap();
    let (mut rig, dana) = moved(&old);
    rig.says_new(&dana, &second).unwrap();
    let mallory = rig.join("mallory");
    for (seq, file) in [
        (40, json!({"name": "Sam", "waits": true})),
        (41, json!({"name": "Sam", "into": sams})),
    ] {
        rig.push(&mallory, vec![claim(&second, seq, file)]);
        assert!(!waits(&rig, &second));
        assert!(rig.asked_of(&dana, &second).is_empty());
    }
    rig.done();
}

#[test]
fn a_sign_in_answers_no_question_of_the_board_that_moved_in() {
    let (mut old, owner, sam) = with_a_board();
    let kim = old.join("kim");
    let (kims, sams) = (old.person(&kim).unwrap(), old.person(&sam).unwrap());
    let joins = json!({"into": sams, "person_id": kims});
    old.of_member(&owner, "/v1/board/join", joins).unwrap();
    let (mut rig, dana) = moved(&old);
    let link = rig
        .of_member(&dana, "/v1/board/invite", json!({"person_id": kims}))
        .unwrap();
    rig.sign_in("kim", Some(&secret_of(&link))).unwrap();
    rig.confirm(&dana, json!({"move_done": true}));
    let desk = rig.join("kims-desk");
    rig.signs_in(&desk, "kim");
    assert_eq!(rig.asked_of(&dana, &kims), [sams]);
    rig.done();
}

#[test]
fn who_waits_under_a_name_does_not_take_it_from_the_colleague() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.join("kim");
    let names = |rig: &mut Rig, who: &Member, name: &str| {
        rig.of_member(who, "/v1/board/name", json!({"name": name}))
            .map(|_| ())
    };
    names(&mut rig, &kim, "Robin").unwrap();
    let invitation = json!({"name": "robin"});
    let link = rig.of_member(&sam, "/v1/board/invite", invitation).unwrap();
    // While nobody has opened it, and once somebody has.
    names(&mut rig, &kim, "ROBIN").unwrap();
    rig.sign_in("other", Some(&secret_of(&link))).unwrap();
    for name in ["Robin", "", "Robin"] {
        names(&mut rig, &kim, name).unwrap();
    }
    // It is nobody else's to take, and after the owner's word there are two of them.
    assert!(names(&mut rig, &sam, "Robin").is_err());
    let other = rig.person_of("other").unwrap();
    rig.says_new(&dana, &other).unwrap();
    names(&mut rig, &kim, "").unwrap();
    assert!(names(&mut rig, &kim, "Robin").is_err());
    rig.done();
}

#[test]
fn a_file_gives_no_former_name_to_whom_the_server_knows_nor_one_that_was_only_waited_with() {
    let (mut old, owner, sam) = with_a_board();
    let kim = old.join("kim");
    let kims = old.person(&kim).unwrap();
    let (other, _) = old.lets_in_as(&sam, "Sam", "other");
    let joins = json!({"into": kims, "person_id": other});
    old.of_member(&owner, "/v1/board/join", joins).unwrap();
    let (mut rig, dana) = moved(&old);
    let danas = rig.person(&dana).unwrap();
    let mallory = rig.join("mallory");
    for (seq, name) in [(50, "Zoe"), (51, "dana")] {
        rig.push(&mallory, vec![claim(&danas, seq, json!({"name": name}))]);
    }
    rig.confirm(&dana, json!({"move_done": true}));
    let people = &rig.state.teams[&rig.team].people;
    assert!(people.persons.values().all(|person| person.was_called.is_empty()));
    assert!(people.persons[&danas].was_read.is_empty());
    let (zoe, told) = rig.lets_in_as(&dana, "Zoe", "zoe");
    assert!(!told && !waits(&rig, &zoe));
    let (second, told) = rig.lets_in_as(&dana, "Sam", "second");
    assert!(told);
    assert_eq!(rig.asked_of(&dana, &second), [old.person(&sam).unwrap()]);
    rig.done();
}

#[test]
fn a_forged_former_name_is_closed_to_nobody() {
    let (old, _, _) = with_a_board();
    let mut rig = Rig::moving();
    rig.clock = 1000;
    let dana = rig.join("dana");
    rig.join("kim");
    rig.push(&dana, old.files());
    let kims = brigade_core::people::id_of_label(&rig.team, "kim");
    let carl = rig.join("carl");
    for (seq, name) in [(40, "Zoe"), (41, "kim")] {
        let file = json!({"name": name, "labels": [{"label": "kim"}]});
        rig.push(&carl, vec![claim(&kims, seq, file)]);
    }
    rig.confirm(&dana, json!({"all": true, "move_done": true}));
    let zoe = rig.join("zoe@example.com");
    let zoes = rig.person(&zoe).unwrap();
    for who in [&zoe, &dana] {
        for name in ["Zoe", ""] {
            let named = json!({"person_id": zoes, "name": name});
            rig.of_member(who, "/v1/board/name", named).unwrap();
        }
    }
    // It does mark whoever is invited by it.
    let (guest, told) = rig.lets_in_as(&dana, "Zoe", "guest");
    assert!(told && waits(&rig, &guest) && rig.asked_of(&dana, &guest).contains(&kims));
    rig.done();
}

#[test]
fn a_free_label_does_not_end_the_wait_of_somebody_invited() {
    // Of one colleague and of two, from a machine with a label and from one with none.
    for (names, label) in [(1, "zed"), (1, ""), (2, "zed"), (2, "")] {
        let (mut rig, dana, sam) = with_a_board();
        if names == 2 {
            let (first, _) = rig.lets_in_as(&dana, "Sam", "first");
            rig.says_new(&dana, &first).unwrap();
        }
        let (guest, _) = rig.lets_in_as(&sam, "Sam", "guest");
        let desk = rig.join(label);
        rig.signs_in(&desk, "guest");
        rig.join_again(&desk, "zeta");
        assert!(waits(&rig, &guest), "{names} {label}");
        assert!(rig.asked_of(&dana, &guest).len() >= names, "{names} {label}");
        rig.says_new(&dana, &guest).unwrap();
        assert!(!waits(&rig, &guest), "{names} {label}");
        rig.done();
    }
}

impl Rig {
    /// Whom the owner is asked of that installation.
    fn asked_of_machine(&mut self, owner: &Member, who: &Member) -> Vec<String> {
        let lines = waiting(&self.people(owner));
        let of = lines.iter().filter(|line| line["principal_ref"] == who.principal);
        of.map(|line| text(line, "person_id")).collect()
    }
}

#[test]
fn a_machine_waits_under_a_name_that_somebody_was_invited_by() {
    let (mut rig, dana, sam) = with_a_board();
    let (max, _) = rig.lets_in_as(&dana, "Max", "max");
    let (kim, _) = rig.lets_in_as(&sam, "kim@example.com", "kim");
    for (label, person) in [("max", &max), ("KIM", &kim), ("Kim@example.com", &kim)] {
        let machine = rig.join(label);
        assert_eq!(rig.person(&machine), None, "{label}");
        assert!(rig.waits_with(&machine).is_some(), "{label}");
        assert_eq!(
            rig.asked_of_machine(&dana, &machine),
            std::slice::from_ref(person),
            "{label}"
        );
        let line = waiting(&rig.people(&dana)).remove(0);
        assert_eq!(
            line["apart"],
            json!(true),
            "a confirmation of them all takes none on a name alone"
        );
        // Somebody new, with what they wrote while they waited.
        let waited = rig.waits_with(&machine);
        let part = json!({"principal_ref": machine.principal});
        let new = text(
            &rig.of_member(&dana, "/v1/board/part", part).unwrap(),
            "person_id",
        );
        assert_eq!(Some(new), waited);
        assert!(waiting(&rig.people(&dana)).is_empty(), "{label}");
    }
    rig.done();
}

#[test]
fn a_yes_makes_the_machine_that_persons_and_nobody_second() {
    let (mut rig, dana, _) = with_a_board();
    let (max, _) = rig.lets_in_as(&dana, "Max", "max");
    let machine = rig.join("max");
    let waited = rig.waits_with(&machine).unwrap();
    // The third is as a plugin from before the ids that wait writes it.
    let written = item_of_waiting(2, 400, "max", &waited);
    rig.push(&machine, vec![written, item(3, 410, "max", None, None)]);
    assert!(is_marked(&rig, 2) && is_marked(&rig, 3));
    let before = rig.state.teams[&rig.team].people.persons.len();
    let line = line_of(&mut rig, &dana, &machine);
    rig.confirm(&dana, json!({"lines": [line]}));
    assert_eq!(rig.person(&machine), Some(max.clone()));
    let shown = listed(&mut rig, &dana, &max);
    assert_eq!(
        (&shown["name"], &shown["labels"]),
        (&json!("Max"), &json!(["max"]))
    );
    let people = rig.people(&dana);
    let named = people["people"].as_array().unwrap().iter();
    assert_eq!(
        named
            .filter(|person| text(person, "name").eq_ignore_ascii_case("max"))
            .count(),
        1
    );
    assert!(waiting(&people).is_empty());
    assert!(rig.state.teams[&rig.team].people.persons.len() <= before + 1);
    assert_eq!([maker(&rig, 2).1, maker(&rig, 3).1], [max.clone(), max.clone()]);
    // A second machine of theirs waits as with any label.
    let second = rig.join("max");
    assert_eq!(rig.asked_of_machine(&dana, &second), [max]);
    rig.done();
}

#[test]
fn a_machine_goes_on_waiting_when_its_name_is_given_up() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let named = |rig: &mut Rig, who: &Member, name: &str| {
        let body = json!({"person_id": sams, "name": name});
        rig.of_member(who, "/v1/board/name", body).unwrap();
    };
    named(&mut rig, &sam, "Robin");
    let early = rig.join("robin");
    // By a colleague and by the owner, to another name and to none.
    for (who, name) in [(&sam, "Rob"), (&dana, ""), (&dana, "Bert"), (&sam, "")] {
        named(&mut rig, who, name);
        assert_eq!(rig.person(&early), None, "{name}");
        assert_eq!(
            rig.asked_of_machine(&dana, &early),
            std::slice::from_ref(&sams),
            "{name}"
        );
    }
    let late = rig.join("ROBIN");
    assert_eq!(rig.person(&late), None);
    // Nor by as many names as are kept.
    for n in 0..40 {
        named(&mut rig, &sam, &format!("name {n}"));
    }
    assert_eq!(rig.asked_of_machine(&dana, &early), std::slice::from_ref(&sams));
    // They may have it again meanwhile.
    named(&mut rig, &sam, "Robin");
    named(&mut rig, &sam, "");
    // Whose machine it is after all, they are shown as before.
    let line = line_of(&mut rig, &dana, &late);
    rig.confirm(&dana, json!({"lines": [line]}));
    assert_eq!(rig.person(&late), Some(sams.clone()));
    assert_eq!(listed(&mut rig, &dana, &sams)["name"], json!("sam"));
    // And the other is somebody new, by the owner's word alone.
    let part = json!({"principal_ref": early.principal});
    rig.of_member(&dana, "/v1/board/part", part).unwrap();
    assert!(rig.person(&early).is_some_and(|id| id != sams));
    rig.done();
}

#[test]
fn a_member_who_takes_a_name_that_somebody_was_invited_by_is_not_shown_by_it() {
    let (mut rig, dana, sam) = with_a_board();
    rig.lets_in_as(&dana, "Max", "max");
    let sams = rig.person(&sam).unwrap();
    rig.join_again(&sam, "max");
    assert_eq!(listed(&mut rig, &dana, &sams)["name"], json!("sam"));
    rig.done();
}

#[test]
fn the_owner_waits_for_no_name_and_whoever_a_board_brought_is_asked_about() {
    let (mut old, dana, _) = with_a_board();
    let (max, _) = old.lets_in_as(&dana, "Max", "max");
    let mut rig = Rig::moving();
    rig.clock = 1000;
    let owner = rig.join("max");
    rig.push(&owner, old.files());
    assert!(rig.person(&owner).is_some_and(|id| id != max));
    rig.done();

    let mut rig = Rig::moving();
    rig.clock = 1000;
    let owner = rig.join("dana");
    let early = rig.join("max");
    rig.push(&owner, old.files());
    let late = rig.join("Max");
    for machine in [&early, &late] {
        assert_eq!(rig.asked_of_machine(&owner, machine), std::slice::from_ref(&max));
    }
    rig.confirm(&owner, json!({"all": true, "move_done": true}));
    let after = rig.join("MAX");
    for machine in [&early, &late, &after] {
        assert_eq!(rig.person(machine), None);
        assert_eq!(rig.asked_of_machine(&owner, machine), std::slice::from_ref(&max));
    }
    rig.done();
}

#[test]
fn a_name_that_is_an_address_is_also_what_the_app_shows_of_it() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    rig.of_member(&sam, "/v1/board/name", json!({"name": "kim@example.com"}))
        .unwrap();
    let machine = rig.join("Kim");
    assert_eq!(rig.asked_of_machine(&dana, &machine), std::slice::from_ref(&sams));
    let (guest, told) = rig.lets_in_as(&dana, "kim", "guest");
    assert!(told && waits(&rig, &guest));
    rig.done();
}

/// Whatever is done to the names and the people, whoever waits with a machine has a line, and only a word of the owner about
/// that machine ends it.
#[test]
fn no_change_of_names_ends_the_wait_of_a_machine() {
    let names = [
        "sam",
        "Kim",
        "robin",
        "Max",
        "kim@example.com",
        "Robin (sam)",
        "zed",
        "dana",
    ];
    for seed in 1..=120_u64 {
        let mut random = seed;
        let mut one_of = |many: usize| {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(random >> 33).unwrap() % many
        };
        let (mut rig, dana, sam) = with_a_board();
        let mut machines = vec![dana.clone(), sam];
        let mut waited: Vec<String> = Vec::new();
        for step in 0..25 {
            rig.clock += 10;
            let name = names[one_of(names.len())];
            let machine = machines[one_of(machines.len())].clone();
            let persons = rig.state.teams[&rig.team].people.persons.keys();
            let persons: Vec<String> = persons.cloned().collect();
            let (person, other) = (&persons[one_of(persons.len())], &persons[one_of(persons.len())]);
            let mut said_of = Value::Null;
            // A request that is refused changes nothing, which is as good.
            match one_of(8) {
                0 | 1 => machines.push(rig.join(name)),
                2 => {
                    let by = [&dana, &machine][one_of(2)];
                    let name = [name, name, ""][one_of(3)];
                    let named = json!({"person_id": person, "name": name});
                    let _ = rig.of_member(by, "/v1/board/name", named);
                }
                3 => drop(rig.lets_in_as(&dana, name, &format!("account {step}"))),
                4 => {
                    let lines = waiting(&rig.people(&dana));
                    if let Some(line) = lines.get(one_of(lines.len().max(1))) {
                        said_of = line["principal_ref"].clone();
                        let _ = rig.of_member(&dana, "/v1/board/confirm", json!({"lines": [line["line"]]}));
                    }
                }
                5 => {
                    said_of = json!(machine.principal);
                    let _ = rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": said_of}));
                }
                6 => {
                    let both = json!({"into": person, "person_id": other});
                    let _ = rig.of_member(&dana, "/v1/board/join", both);
                }
                _ => rig.push(&machine, vec![item(100 + step, rig.clock, name, None, None)]),
            }
            let lines = waiting(&rig.people(&dana));
            for machine in &machines {
                let waits = rig.person(machine).is_none();
                let has_line = lines
                    .iter()
                    .any(|line| line["principal_ref"] == machine.principal);
                assert_eq!(waits, has_line, "{seed} {step}");
                let had = waited.contains(&machine.principal);
                assert!(waits || !had || said_of == machine.principal, "{seed} {step}");
                waited.retain(|of| *of != machine.principal);
                waited.extend(waits.then(|| machine.principal.clone()));
            }
        }
        rig.done();
    }
}

#[test]
fn whoever_signs_in_while_they_wait_is_asked_about_by_the_name_that_their_computer_gave() {
    let (mut rig, dana, sam) = with_a_board();
    rig.of_member(&sam, "/v1/board/name", json!({"name": "Robin"}))
        .unwrap();
    let machine = rig.join("robin");
    rig.signs_in(&machine, "stranger");
    let person = rig.person(&machine).unwrap();
    // The board shows them by nothing that is the colleague's.
    assert!(
        machine
            .principal
            .starts_with(listed(&mut rig, &dana, &person)["name"].as_str().unwrap())
    );
    let line = waiting(&rig.people(&dana)).remove(0);
    assert_eq!(
        (&line["person_id"], &line["human_label"]),
        (&json!(person), &json!("robin"))
    );
    rig.done();
}

#[test]
fn an_address_that_the_app_shows_as_somebodys_name_waits() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let (max, _) = rig.lets_in_as(&dana, "Max", "max");
    rig.of_member(&sam, "/v1/board/name", json!({"name": "Robin"}))
        .unwrap();
    rig.of_member(&sam, "/v1/board/name", json!({"name": ""}))
        .unwrap();
    // Whoever was invited by their name and installs Brigade has the address of their account as the label.
    for (label, person) in [("max@example.com", &max), ("robin@example.com", &sams)] {
        let machine = rig.join(label);
        assert_eq!(
            rig.asked_of_machine(&dana, &machine),
            std::slice::from_ref(person),
            "{label}"
        );
        // Nor is it a way out for one who waits with the name.
        let other = rig.join(label.split_once('@').unwrap().0);
        rig.join_again(&other, &label.to_uppercase());
        assert_eq!(
            rig.asked_of_machine(&dana, &other),
            std::slice::from_ref(person),
            "{label}"
        );
        let (guest, told) = rig.lets_in_as(&sam, label, label);
        assert!(told && waits(&rig, &guest), "{label}");
        // A yes to the one leaves the question of the other.
        let line = line_of(&mut rig, &dana, &machine);
        rig.confirm(&dana, json!({"lines": [line]}));
        assert_eq!(rig.person(&machine), Some(person.clone()));
        assert_eq!(
            rig.asked_of_machine(&dana, &other),
            std::slice::from_ref(person),
            "{label}"
        );
    }
    // Beside a label the app shows an address whole, and it waits for nobody.
    let known = rig.join("sam@example.com");
    assert!(rig.person(&known).is_some());
    rig.done();
}

#[test]
fn a_name_that_somebody_waits_with_is_kept_beyond_the_limit() {
    let (mut rig, dana, sam) = with_a_board();
    let named = |rig: &mut Rig, name: &str| {
        let named = json!({"name": name});
        rig.of_member(&sam, "/v1/board/name", named).unwrap();
    };
    let sams = rig.person(&sam).unwrap();
    named(&mut rig, "bob@first");
    let bob = rig.join("bob");
    named(&mut rig, "Kim");
    let kim = rig.join("kim");
    for n in 0..100 {
        named(&mut rig, &format!("bob@{n}.example.com"));
    }
    let person = &rig.state.teams[&rig.team].people.persons[&sams];
    assert_eq!((person.was_called.len(), person.was_read.len()), (32, 1));
    for machine in [&bob, &kim] {
        assert_eq!(rig.asked_of_machine(&dana, machine), std::slice::from_ref(&sams));
    }
    rig.done();
}

#[test]
fn a_name_that_a_file_gives_somebody_keeps_the_owner_waiting_no_longer_than_it_is_theirs() {
    let mut rig = Rig::moving();
    let owner = rig.join("dana");
    let kims = id_of_label(&rig.team, "kim");
    let named = |seq: u32, name: &str| {
        let named = json!({"label": "kim", "by_id": kims, "at": "2026-12-01T09:00:00Z"});
        claim(
            &kims,
            seq,
            json!({"name": name, "named": named, "labels": [{"label": "kim"}]}),
        )
    };
    rig.push(&owner, vec![named(3, "dana")]);
    let waited = rig.person(&owner).is_none();
    rig.push(&owner, vec![named(4, "Kimmy")]);
    assert!(waited && rig.person(&owner).is_some_and(|id| id != kims));
    rig.done();
}

#[test]
fn many_who_wait_with_one_name_cost_little() {
    let mut rig = Rig::moving();
    let owner = rig.join("dana");
    let files = (0..450).flat_map(|n| {
        let id = format!("{n:016x}");
        [(1, "Max".to_owned()), (2, format!("somebody {n}"))]
            .map(|(seq, name)| claim(&id, seq, json!({"name": name})))
    });
    rig.push(&owner, files.collect());
    // With 200 of them this takes seconds. The way it once was, which walked over everybody for each name of each person, took
    // a minute with half as many, and four times that with these: the limit lies far from both, so that no busy machine
    // turns this red.
    let started = std::time::Instant::now();
    for _ in 0..200 {
        rig.join("max");
    }
    rig.push(&owner, vec![item(1, 150, "dana", None, None)]);
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(60), "{took:?}");
}

/// Sam's computer made Sam, and his account came by an invitation of which the owner said that it was his.
fn sam_with_an_account_from_elsewhere() -> (Rig, Member, Member, String) {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let (guest, _) = rig.lets_in_as(&dana, "sam", "work");
    rig.of_member(&dana, "/v1/board/join", json!({"into": sams, "person_id": guest}))
        .unwrap();
    assert_eq!(
        (rig.person_of("work"), rig.person(&sam)),
        (Some(sams.clone()), Some(sams.clone()))
    );
    (rig, dana, sam, sams)
}

#[test]
fn a_second_account_from_somebodys_own_computer_waits_for_the_owner() {
    for is_yes in [true, false] {
        let (mut rig, dana, sam, sams) = sam_with_an_account_from_elsewhere();
        let link = rig.open(&sam).unwrap();
        rig.sign_in("home", Some(&link)).unwrap();
        let new = rig.person_of("home").unwrap();
        assert!(new != sams && waits(&rig, &new) && !waits(&rig, &sams));
        assert_eq!(rig.asked_of(&dana, &new), std::slice::from_ref(&sams));
        // Whoever signed in is at the computer.
        assert_eq!(rig.person(&sam), Some(new.clone()));
        // No confirmation of the whole list says so, because it cannot be undone.
        rig.confirm(&dana, json!({"all": true}));
        assert!(waits(&rig, &new));
        if is_yes {
            let lines = waiting(&rig.people(&dana));
            let line = lines.iter().find(|line| line["person_id"] == json!(new)).unwrap();
            rig.confirm(&dana, json!({"lines": [line["line"]]}));
            assert_eq!(
                (rig.person_of("home"), rig.person(&sam)),
                (Some(sams.clone()), Some(sams.clone()))
            );
        } else {
            rig.says_new(&dana, &new).unwrap();
            assert_eq!(
                (rig.person_of("home"), rig.person_of("work")),
                (Some(new.clone()), Some(sams.clone()))
            );
        }
        assert!(!waits(&rig, &new) && !waits(&rig, &sams));
        assert!(rig.asked_of(&dana, &new).is_empty());
        rig.done();
    }
}

#[test]
fn a_first_account_by_the_own_link_waits_for_nobody() {
    let (mut rig, dana, sam) = with_a_board();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("work", Some(&link)).unwrap();
    assert_eq!(rig.person_of("work"), rig.person(&sam));
    let sams = rig.person(&sam).unwrap();
    assert!(!waits(&rig, &sams) && rig.asked_of(&dana, &sams).is_empty());
    // The computer has no use for a link after that, and another account of his is added in the app.
    assert_eq!(rig.open(&sam), None);
    rig.signs("home", None, Some("browser of work")).unwrap();
    rig.sign_in("home", None).unwrap();
    assert_eq!(rig.person_of("home"), Some(sams.clone()));
    assert!(!waits(&rig, &sams) && rig.asked_of(&dana, &sams).is_empty());
    rig.done();
}

#[test]
fn a_second_account_from_the_owners_computer_is_asked_about_and_has_no_mark() {
    for is_yes in [true, false] {
        let (mut rig, dana, _) = with_a_board();
        let danas = rig.person(&dana).unwrap();
        let (guest, _) = rig.lets_in_as(&dana, "Dana Reed", "work");
        rig.of_member(
            &dana,
            "/v1/board/join",
            json!({"into": danas, "person_id": guest}),
        )
        .unwrap();
        let link = rig.open(&dana).unwrap();
        rig.sign_in("home", Some(&link)).unwrap();
        let new = rig.person_of("home").unwrap();
        assert!(new != danas && !waits(&rig, &new) && !waits(&rig, &danas));
        assert_eq!(rig.asked_of(&dana, &new), std::slice::from_ref(&danas));
        if is_yes {
            let lines = waiting(&rig.people(&dana));
            let line = lines.iter().find(|line| line["person_id"] == json!(new)).unwrap();
            rig.confirm(&dana, json!({"lines": [line["line"]]}));
            assert_eq!(
                (rig.person_of("home"), rig.person_of("work")),
                (Some(danas.clone()), Some(danas.clone()))
            );
        } else {
            rig.says_new(&dana, &new).unwrap();
            assert_eq!(
                (rig.person_of("home"), rig.person_of("work")),
                (Some(new.clone()), Some(danas.clone()))
            );
        }
        assert!(rig.asked_of(&dana, &new).is_empty());
        rig.done();
    }
}

#[test]
fn a_second_accounts_computer_that_the_owner_parts_is_somebody_new() {
    let (mut rig, dana, sam, sams) = sam_with_an_account_from_elsewhere();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("home", Some(&link)).unwrap();
    let new = rig.person_of("home").unwrap();
    rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": sam.principal}))
        .unwrap();
    let after = rig.person_of("home");
    assert!(after.is_some() && after != Some(sams.clone()) && rig.person(&sam) == after);
    assert_eq!(rig.person_of("work"), Some(sams));
    // They are nobody whom the owner is asked about any more.
    assert!(!waits(&rig, &new) && waiting(&rig.people(&dana)).is_empty());
    rig.done();
}

#[test]
fn an_address_that_waits_for_a_name_waits_on_when_it_signs_in() {
    for is_one in [true, false] {
        let (mut rig, dana, sam) = with_a_board();
        let sams = rig.person(&sam).unwrap();
        let robin = json!({"person_id": sams, "name": "Robin"});
        rig.of_member(&dana, "/v1/board/name", robin).unwrap();
        let guest = rig.join("robin@example.org");
        assert_eq!(rig.person(&guest), None);
        // What the app shows of the address becomes a label of that colleague's, by the owner's word about a computer of
        // theirs, and of somebody new as well: then the owner is asked about each of the two.
        let theirs = rig.join("robin");
        let lines = waiting(&rig.people(&dana));
        let line = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(theirs.principal));
        rig.confirm(&dana, json!({"lines": [line.unwrap()["line"]]}));
        assert_eq!(rig.person(&theirs), Some(sams.clone()));
        let mut asked = vec![sams];
        if !is_one {
            let other = rig.join("robin");
            let part = json!({"principal_ref": other.principal});
            rig.of_member(&dana, "/v1/board/part", part).unwrap();
            asked.extend(rig.person(&other));
        }
        assert_eq!(rig.person(&guest), None);
        let link = rig.open(&guest).unwrap();
        rig.sign_in("somebody", Some(&link)).unwrap();
        let new = rig.person_of("somebody").unwrap();
        let mut is_asked = rig.asked_of(&dana, &new);
        is_asked.sort();
        asked.sort();
        assert!(waits(&rig, &new));
        assert_eq!(is_asked, asked);
        rig.done();
    }
}

#[test]
fn whose_computer_went_with_another_account_is_not_asked_about_in_turn() {
    for is_named_so in [true, false] {
        let (mut rig, dana, sam, sams) = sam_with_an_account_from_elsewhere();
        let link = rig.open(&sam).unwrap();
        rig.sign_in("home", Some(&link)).unwrap();
        let new = rig.person_of("home").unwrap();
        rig.says_new(&dana, &new).unwrap();
        // Sam opens the board from another computer of his, and is who he was.
        let desk = rig.join(if is_named_so { "sam" } else { "sam-desk" });
        let link = rig.open(&desk).unwrap();
        rig.sign_in("work", Some(&link)).unwrap();
        assert_eq!(
            (rig.person_of("work"), rig.person(&desk)),
            (Some(sams.clone()), Some(sams.clone()))
        );
        assert!(
            !waits(&rig, &sams) && rig.asked_of(&dana, &sams).is_empty(),
            "{is_named_so}"
        );
        rig.done();
    }
}

#[test]
fn the_owner_can_join_the_second_account_either_way_round() {
    let (mut rig, dana, sam, sams) = sam_with_an_account_from_elsewhere();
    // Somebody else goes by the name as well.
    let other = rig.join("sam");
    rig.of_member(&dana, "/v1/board/part", json!({"principal_ref": other.principal}))
        .unwrap();
    let link = rig.open(&sam).unwrap();
    rig.sign_in("home", Some(&link)).unwrap();
    let new = rig.person_of("home").unwrap();
    assert!(rig.asked_of(&dana, &new).contains(&sams));
    rig.of_member(&dana, "/v1/board/join", json!({"into": new, "person_id": sams}))
        .unwrap();
    assert_eq!(
        (rig.person_of("home"), rig.person_of("work")),
        (Some(new.clone()), Some(new.clone()))
    );
    assert!(!waits(&rig, &new) && rig.asked_of(&dana, &new).is_empty());
    rig.done();
}

#[test]
fn a_second_account_is_asked_about_for_a_colleague_too_whose_label_the_computer_took() {
    let (mut rig, dana, sam, sams) = sam_with_an_account_from_elsewhere();
    let kim = rig.join("kim");
    let kims = rig.person(&kim).unwrap();
    rig.join_again(&sam, "kim");
    assert_eq!(rig.person(&sam), Some(sams.clone()));
    let link = rig.open(&sam).unwrap();
    rig.sign_in("home", Some(&link)).unwrap();
    let new = rig.person_of("home").unwrap();
    let asked = rig.asked_of(&dana, &new);
    assert!(
        waits(&rig, &new) && asked.contains(&kims) && asked.contains(&sams),
        "{asked:?}"
    );
    rig.done();
}

#[test]
fn an_address_waits_beside_a_label_that_its_owner_is_not_shown_by_any_more() {
    for has_left in [false, true] {
        let (mut rig, dana, _) = with_a_board();
        let robin = rig.join("robin");
        let samuels = rig.person(&robin).unwrap();
        if has_left {
            let desk = rig.join("samuel");
            let into = rig.person(&desk).unwrap();
            let join = json!({"into": into, "person_id": samuels});
            rig.of_member(&dana, "/v1/board/join", join).unwrap();
            rig.leave(&robin);
        } else {
            rig.join_again(&robin, "samuel");
        }
        let guest = rig.join("robin@example.org");
        assert_eq!(rig.person(&guest), None, "{has_left}");
        let lines = waiting(&rig.people(&dana));
        let line = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(guest.principal));
        assert_eq!(line.map(|line| line["apart"].clone()), Some(json!(true)));
        rig.done();
    }
    // Beside somebody who goes by it now, the app shows an address whole.
    let (mut rig, _, _) = with_a_board();
    let robin = rig.join("robin");
    rig.join_again(&robin, "samuel");
    rig.join_again(&robin, "robin");
    let whole = rig.join("robin@example.org");
    assert!(rig.person(&whole).is_some());
    rig.done();
}

#[test]
fn no_session_ends_a_wait() {
    for first in ["session", "push"] {
        let (mut rig, dana, sam) = with_a_board();
        let robin = json!({"person_id": rig.person(&sam), "name": "Robin"});
        rig.of_member(&dana, "/v1/board/name", robin).unwrap();
        let guest = rig.join("robin@example.org");
        // By the owner's word about a computer of Sam's, the name is a label of his.
        let desk = rig.join("robin");
        let lines = waiting(&rig.people(&dana));
        let line = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(desk.principal));
        rig.confirm(&dana, json!({"lines": [line.unwrap()["line"]]}));
        if first == "session" {
            rig.register(&guest, Some("robin@example.org"));
        } else {
            let one = item(7, rig.clock, "robin@example.org", None, None);
            rig.push(&guest, vec![one]);
        }
        let is_apart = |rig: &mut Rig| {
            let lines = waiting(&rig.people(&dana));
            let mut theirs = lines
                .iter()
                .filter(|line| line["principal_ref"] == json!(guest.principal));
            theirs.next().is_some_and(|line| line["apart"] == true)
        };
        assert!(rig.person(&guest).is_none() && is_apart(&mut rig), "{first}");
        rig.confirm(&dana, json!({"all": true}));
        assert!(rig.person(&guest).is_none() && is_apart(&mut rig), "{first}");
        rig.done();
    }
}

#[test]
fn a_member_who_takes_the_name_of_somebody_who_waits_is_shown_by_the_one_before() {
    for name in ["robin", "robin@example.org"] {
        let (mut rig, dana, sam) = with_a_board();
        let sams = rig.person(&sam).unwrap();
        let (first, _) = rig.lets_in_as(&dana, "Sam", "first");
        // Whoever was invited as Robin is Sam's namesake, who waits.
        let (robin, _) = rig.lets_in_as(&dana, "Robin", "robin");
        rig.of_member(
            &dana,
            "/v1/board/join",
            json!({"into": first, "person_id": robin}),
        )
        .unwrap();
        assert!(waits(&rig, &first));
        rig.join_again(&sam, name);
        assert_eq!(
            rig.state.teams[&rig.team].people.persons[&sams].shown_name(),
            "sam",
            "{name}"
        );
        rig.done();
    }
}

/// Whoever could read the board and can no more is gone, however that came about, and is back with any way in.
#[test]
fn who_can_read_the_board_no_more_is_gone() {
    let (mut rig, dana, sam) = with_a_board();
    let gone = |rig: &Rig| rig.state.teams[&rig.team].gone();
    // Work can be somebody's who has not come yet.
    rig.push(&dana, vec![item(2, 250, "dana", None, Some("lee"))]);
    let kim = rig.lets_in(&dana, "kim");
    let sams = rig.person(&sam).unwrap();
    assert_eq!(gone(&rig), Vec::<String>::new());
    // Kim has only the browser, and Sam a computer too: a session there reads the board and the messages.
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": kim}))
        .unwrap();
    assert_eq!(gone(&rig), std::slice::from_ref(&kim));
    let link = rig.open(&sam).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    rig.of_member(&dana, "/v1/board/remove", json!({"person_id": sams}))
        .unwrap();
    assert_eq!(gone(&rig), std::slice::from_ref(&kim));
    rig.leave(&sam);
    let both = BTreeSet::from([kim.clone(), sams]);
    assert_eq!(gone(&rig).into_iter().collect::<BTreeSet<_>>(), both);
    // The owner lets them in again. Until the link is opened nothing reaches them.
    let link = secret_of(
        &rig.of_member(&dana, "/v1/board/invite", json!({"person_id": kim}))
            .unwrap(),
    );
    assert!(gone(&rig).contains(&kim));
    rig.sign_in("kim", Some(&link)).unwrap();
    assert!(!gone(&rig).contains(&kim));
    rig.done();
}

/// A member who leaves with their last computer is gone, and so is whomever a revocation puts out, removed or not.
#[test]
fn who_left_or_was_swept_is_gone_as_well() {
    let (mut rig, dana, sam) = with_a_board();
    let gone = |rig: &Rig| -> BTreeSet<String> { rig.state.teams[&rig.team].gone().into_iter().collect() };
    let sams = rig.person(&sam).unwrap();
    let desk = rig.join("sam@desk");
    let desks = rig.person(&desk).unwrap();
    let kim = rig.lets_in(&sam, "kim");
    rig.leave(&desk);
    assert_eq!(gone(&rig), BTreeSet::from([desks.clone()]));
    rig.rotate(&dana);
    rig.revoke(&dana, json!({"joined_secret_version_lte": 1}));
    assert_eq!(rig.person_of("kim"), None);
    assert_eq!(gone(&rig), BTreeSet::from([desks, sams, kim]));
    rig.done();
}

/// Who joins again from another computer waits there for the owner's word on who they are, and reads the board meanwhile.
#[test]
fn who_waits_with_a_new_computer_is_not_gone() {
    let (mut rig, _, sam) = with_a_board();
    let gone = |rig: &Rig| rig.state.teams[&rig.team].gone();
    let sams = rig.person(&sam).unwrap();
    rig.leave(&sam);
    assert_eq!(gone(&rig), std::slice::from_ref(&sams));
    let again = rig.join("sam");
    assert_eq!(rig.person(&again), None, "the owner has not said who it is");
    assert_eq!(gone(&rig), Vec::<String>::new());
    rig.leave(&again);
    assert_eq!(gone(&rig), [sams]);
    rig.done();
}

/// Whoever left before the board was on the server is gone, though no computer was ever said to be theirs.
#[test]
fn who_left_before_the_board_came_is_gone() {
    let (mut rig, dana) = Rig::new("dana");
    let sam = rig.join("sam");
    rig.leave(&sam);
    rig.clock = 200;
    rig.push(
        &dana,
        vec![
            item(1, 150, "dana", None, Some("sam")),
            item(2, 160, "dana", None, Some("lee")),
        ],
    );
    assert_eq!(rig.state.teams[&rig.team].gone(), [id_of_label(&rig.team, "sam")]);
    rig.done();
}

/// In a team that is moving in, whoever has not come yet is awaited, and whoever came by an invitation here and was put
/// out is gone.
#[test]
fn a_team_that_moves_in_awaits_whom_it_brought_alone() {
    let mut rig = Rig::moving();
    let gone = |rig: &Rig| rig.state.teams[&rig.team].gone();
    let dana = rig.join("dana");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "dana", None, Some("lee"))]);
    let sam = rig.join("sam");
    assert_eq!(gone(&rig), Vec::<String>::new());
    let kim = rig.lets_in(&sam, "kim");
    rig.rotate(&dana);
    rig.revoke(&dana, json!({"joined_secret_version_lte": 1}));
    assert!(gone(&rig).contains(&kim), "{:?}", gone(&rig));
    rig.done();
}
