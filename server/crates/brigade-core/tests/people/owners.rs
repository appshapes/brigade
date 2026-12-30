//! Who owns a team: several persons, all equal, and never none. Every test also holds that the log alone gives the same
//! state.

use brigade_core::access::Act;
use brigade_core::owners::{Asked, NOBODYS};
use brigade_core::{set_owner, take_back};

use super::access::{reason, with_a_board};
use super::*;

/// Whom an owner of the app makes an owner, or none any more.
fn owner(rig: &Rig, person_id: &str, owner: bool) -> Act {
    let asked = Asked {
        person_id: person_id.to_owned(),
        principal_ref: String::new(),
        owner,
    };
    Act::Owner(rig.team.clone(), asked)
}

impl Rig {
    /// Lets a member in by the link of their own installation.
    fn opens(&mut self, who: &Member, account: &str) -> String {
        let link = self.open(who).unwrap();
        self.sign_in(account, Some(&link)).unwrap();
        self.person(who).unwrap()
    }

    fn is_owner(&mut self, account: &str) -> bool {
        let me = self.act(account, &Act::Me).unwrap();
        me["teams"][0]["owner"] == true
    }

    /// What somebody is told of the owners: whom it is about, whether they are one now, and by whom.
    fn told_owners(&mut self, account: &str) -> Vec<(String, bool, String)> {
        let me = self.act(account, &Act::Me).unwrap();
        let told = me["teams"][0]["owners_told"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let name = |said: &Value| said["name"].as_str().unwrap_or_default().to_owned();
        let one = |said: &Value| (name(said), said["is"] == true, name(&said["by"]));
        told.iter().map(one).collect()
    }

    /// The names of the owners, as an owner's list has them.
    fn owners(&mut self, who: &Member) -> Vec<String> {
        let people = self.people(who);
        let people = people["people"].as_array().unwrap().iter();
        people
            .filter(|person| person["owner"] == true)
            .map(|person| text(person, "name"))
            .collect()
    }
}

/// Dana's team, with Sam and Kim, and each of them signed in.
fn three() -> (Rig, [(Member, String); 3]) {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.join("kim");
    let of = [(dana, "dana"), (sam, "sam"), (kim, "kim")].map(|(who, account)| {
        let id = rig.opens(&who, account);
        (who, id)
    });
    (rig, of)
}

fn said(name: &str, is: bool, by: &str) -> (String, bool, String) {
    (name.to_owned(), is, by.to_owned())
}

#[test]
fn an_owner_makes_another_who_does_all_that_the_first_does() {
    let (mut rig, [(dana, danas), (sam, sams), (_, kims)]) = three();
    let to_sam = owner(&rig, &sams, true);
    // Nobody but an owner makes one, themselves included.
    assert_eq!(reason(&rig.act("sam", &to_sam).unwrap_err()), "not_owner");
    assert_eq!(rig.act("dana", &to_sam).unwrap()["changed"], true);
    let entries = rig.log.len();
    assert_eq!(rig.act("dana", &to_sam).unwrap()["changed"], false);
    assert_eq!(rig.log.len(), entries, "the same again writes nothing");
    assert!(rig.is_owner("dana") && rig.is_owner("sam") && !rig.is_owner("kim"));
    assert_eq!(rig.owners(&dana), ["dana", "sam"]);
    // By the installation as by the app.
    rig.of_member(&sam, "/v1/team/rotate-secret", json!({})).unwrap();
    let to_kim = json!({"person_id": kims, "owner": true});
    rig.of_member(&sam, "/v1/board/owner", to_kim).unwrap();
    assert!(rig.is_owner("kim"));
    // And the first is an owner as the others are.
    let no_more = owner(&rig, &danas, false);
    rig.act("kim", &no_more).unwrap();
    assert!(!rig.is_owner("dana"));
    let refused = rig.of_member(&dana, "/v1/team/rotate-secret", json!({}));
    assert_eq!(refused.unwrap_err().code, Code::Unauthorized);
    assert_eq!(rig.owners(&sam), ["kim", "sam"]);
    rig.done();
}

#[test]
fn a_team_keeps_an_owner_who_can_act() {
    let (mut rig, [(_, danas), (sam, sams), _]) = three();
    let no_dana = owner(&rig, &danas, false);
    let error = rig.act("dana", &no_dana).unwrap_err();
    assert_eq!((error.code, reason(&error)), (Code::Conflict, "last_owner"));
    let to_sam = owner(&rig, &sams, true);
    rig.act("dana", &to_sam).unwrap();
    // Sam leaves with the installation, and is signed in to the app still.
    rig.leave(&sam);
    rig.act("dana", &no_dana).unwrap();
    assert!(rig.is_owner("sam"));
    let no_sam = owner(&rig, &sams, false);
    assert_eq!(reason(&rig.act("sam", &no_sam).unwrap_err()), "last_owner");
    rig.done();
}

#[test]
fn an_owner_who_can_do_nothing_does_not_count() {
    let (mut rig, dana, sam) = with_a_board();
    let danas = rig.opens(&dana, "dana");
    let sams = rig.opens(&sam, "sam");
    let act = owner(&rig, &sams, true);
    rig.act("dana", &act).unwrap();
    rig.act("sam", &Act::SignOut { everywhere: true }).unwrap();
    // A browser that signed out signs in again: whoever has an account can act.
    let act = owner(&rig, &danas, false);
    rig.act("dana", &act).unwrap();
    assert_eq!(rig.state.teams[&rig.team].owner_names(), ["sam"]);
    rig.done();
}

#[test]
fn whoever_nobody_knows_for_certain_is_made_no_owner() {
    let (mut rig, dana, sam) = with_a_board();
    let sams = rig.person(&sam).unwrap();
    let body = |id: &str| json!({"person_id": id, "owner": true});
    // Sam has the label and nothing more: anybody can take it.
    let error = rig.of_member(&dana, "/v1/board/owner", body(&sams)).unwrap_err();
    assert_eq!((error.code, reason(&error)), (Code::Conflict, "not_known_yet"));
    let error = rig
        .of_member(&dana, "/v1/board/owner", body("00000000000000bb"))
        .unwrap_err();
    assert_eq!(refused(&error), (Code::InvalidInput, "person_id"));
    rig.opens(&sam, "sam");
    rig.of_member(&dana, "/v1/board/owner", body(&sams)).unwrap();
    // Another machine with the label of an owner has nothing of theirs.
    let other = rig.join("sam");
    let refused = rig.of_member(&other, "/v1/team/rotate-secret", json!({}));
    assert_eq!(refused.unwrap_err().code, Code::Unauthorized);
    rig.done();
}

#[test]
fn the_other_owners_and_whom_it_is_about_are_told_once() {
    let (mut rig, [(_, danas), (_, sams), (_, kims)]) = three();
    let act = owner(&rig, &sams, true);
    rig.act("dana", &act).unwrap();
    assert_eq!(rig.told_owners("sam"), [said("sam", true, "dana")]);
    assert!(
        rig.told_owners("dana").is_empty(),
        "whoever did it is not told of it"
    );
    assert!(rig.told_owners("kim").is_empty());
    // Kim is told of herself, and not of what was before her; Dana of Kim.
    let act = owner(&rig, &kims, true);
    rig.act("sam", &act).unwrap();
    assert_eq!(rig.told_owners("kim"), [said("kim", true, "sam")]);
    assert_eq!(rig.told_owners("dana"), [said("kim", true, "sam")]);
    let nth = rig.act("dana", &Act::Me).unwrap()["teams"][0]["owners_told"][0]["nth"].clone();
    let seen = Act::OwnersSeen(rig.team.clone(), nth.as_u64().unwrap());
    assert_eq!(rig.act("dana", &seen).unwrap()["owners_told"], json!([]));
    let entries = rig.log.len();
    rig.act("dana", &seen).unwrap();
    assert_eq!(rig.log.len(), entries);
    assert_eq!(rig.told_owners("kim").len(), 1, "it was hers alone");
    // No further than there is something: what comes next is told.
    rig.act("dana", &Act::OwnersSeen(rig.team.clone(), 999)).unwrap();
    // Whoever is none any more is told as well, and of nothing else.
    let act = owner(&rig, &sams, false);
    rig.act("kim", &act).unwrap();
    assert_eq!(rig.told_owners("dana"), [said("sam", false, "kim")]);
    assert_eq!(rig.told_owners("sam"), [said("sam", false, "kim")]);
    // Giving it up tells the others.
    let act = owner(&rig, &danas, false);
    rig.act("dana", &act).unwrap();
    assert!(rig.told_owners("dana").is_empty());
    assert_eq!(
        rig.told_owners("kim").last().unwrap(),
        &said("dana", false, "dana")
    );
    rig.done();
}

#[test]
fn nobody_removes_or_revokes_another_owner() {
    let (mut rig, [(dana, danas), (sam, sams), _]) = three();
    let act = owner(&rig, &sams, true);
    rig.act("dana", &act).unwrap();
    for (who, id) in [("dana", &sams), ("sam", &danas)] {
        let error = rig
            .act(who, &Act::Remove(rig.team.clone(), id.clone()))
            .unwrap_err();
        assert_eq!(refused(&error), (Code::InvalidInput, "person_id"));
    }
    let revoke = json!({"principal_ref": dana.principal});
    let error = rig
        .of_member(&sam, "/v1/team/revoke-member", revoke.clone())
        .unwrap_err();
    assert_eq!(refused(&error), (Code::InvalidInput, "principal_ref"));
    // In two steps it is done.
    let act = owner(&rig, &danas, false);
    rig.act("sam", &act).unwrap();
    rig.of_member(&sam, "/v1/team/revoke-member", revoke).unwrap();
    rig.done();
}

#[test]
fn an_owners_other_computer_is_theirs_to_put_out() {
    let (mut rig, dana, _) = with_a_board();
    let second = rig.join("dana");
    let danas = rig.opens(&dana, "dana");
    let link = rig.open(&second).unwrap();
    rig.act("dana", &Act::Me).unwrap();
    rig.signs_again("dana", &link);
    assert_eq!(rig.person(&second), Some(danas));
    // The second one does the owner's work, and puts out the first, which made the team.
    let revoke = json!({"principal_ref": dana.principal});
    rig.of_member(&second, "/v1/team/revoke-member", revoke).unwrap();
    assert!(rig.is_owner("dana"));
    assert_eq!(rig.state.teams[&rig.team].created_by, second.principal);
    rig.of_member(&second, "/v1/team/rotate-secret", json!({}))
        .unwrap();
    rig.done();
}

#[test]
fn an_owner_stands_on_nobodys_invitation() {
    let (mut rig, dana, sam) = with_a_board();
    rig.opens(&dana, "dana");
    // Kim came with no computer, by Sam's link.
    let kims = rig.lets_in(&sam, "Kim");
    let act = owner(&rig, &kims, true);
    rig.act("dana", &act).unwrap();
    rig.revoke(&dana, json!({"principal_ref": sam.principal}));
    assert!(rig.is_owner("Kim"));
    // And a sweep of everybody who came with the first secrets spares every owner, however they came.
    rig.rotate(&dana);
    let sweep = json!({"joined_secret_version_lte": 1});
    rig.of_member(&dana, "/v1/team/revoke-member", sweep).unwrap();
    assert!(rig.is_owner("Kim") && rig.is_owner("dana"));
    // The last one with a computer gives it up: a server from before several owners reads that somebody owns the team.
    let danas = rig.person(&dana).unwrap();
    let act = owner(&rig, &danas, false);
    rig.act("Kim", &act).unwrap();
    assert_eq!(rig.state.teams[&rig.team].created_by, NOBODYS);
    assert_eq!(rig.state.teams[&rig.team].owner(), None);
    let late = rig.join("late");
    assert!(!rig.state.teams[&rig.team].is_owner_installation(&late.principal));
    assert!(rig.is_owner("Kim"));
    rig.done();
}

#[test]
fn a_transfer_gives_the_place_of_whoever_hands_it_over() {
    let (mut rig, [(dana, _), (sam, sams), (kim, _)]) = three();
    let act = owner(&rig, &sams, true);
    rig.act("dana", &act).unwrap();
    // Sam hands theirs to Kim: Dana made the team and stays.
    let to = json!({"principal_ref": kim.principal});
    rig.of_member(&sam, "/v1/team/transfer", to).unwrap();
    assert!(rig.is_owner("dana") && rig.is_owner("kim") && !rig.is_owner("sam"));
    assert_eq!(rig.owners(&dana), ["dana", "kim"]);
    rig.done();
}

#[test]
fn whoever_runs_the_server_names_the_only_owner() {
    let (mut rig, [(_, danas), (_, sams), (kim, _)]) = three();
    let act = owner(&rig, &sams, true);
    rig.act("dana", &act).unwrap();
    let (team, now) = (rig.team.clone(), rig.now());
    let outcome = set_owner(&mut rig.state, &team, &kim.principal, now).unwrap();
    rig.took(outcome);
    assert!(!rig.is_owner("dana") && !rig.is_owner("sam") && rig.is_owner("kim"));
    assert_eq!(rig.told_owners("dana").last().unwrap(), &said("dana", false, ""));
    // A team that is taken back has none, and tells nobody of who was one.
    let outcome = take_back(&mut rig.state, &team, now, &mut rig.entropy).unwrap();
    rig.took(outcome);
    let team = &rig.state.teams[&rig.team];
    assert!(!team.has_owner() && team.owners.is_empty());
    assert!(!team.is_owner_person(&danas) && !team.is_owner_person(&sams));
    rig.done();
}

#[test]
fn a_team_that_is_taken_back_lets_no_owner_stay() {
    let (mut rig, dana, sam) = with_a_board();
    rig.opens(&dana, "dana");
    let kims = rig.lets_in(&sam, "Kim");
    let act = owner(&rig, &kims, true);
    rig.act("dana", &act).unwrap();
    let (team, now) = (rig.team.clone(), rig.now());
    let outcome = take_back(&mut rig.state, &team, now, &mut rig.entropy).unwrap();
    let taken = rig.took(outcome);
    // Kim has no computer in the team, and nothing but the owner's place would keep her in.
    for account in ["dana", "Kim"] {
        assert_eq!(rig.person_of(account), None);
    }
    rig.secret = text(&taken, "join_secret");
    let first = rig.join("first");
    assert_eq!(rig.state.teams[&team].owner(), Some(first.principal.as_str()));
    rig.done();
}

#[test]
fn two_who_are_one_own_the_team_when_either_did() {
    let (mut rig, [(dana, _), (_, sams), (kim, kims)]) = three();
    let act = owner(&rig, &sams, true);
    rig.act("dana", &act).unwrap();
    let seen = Act::OwnersSeen(rig.team.clone(), 999);
    rig.act("sam", &seen).unwrap();
    let body = json!({"into": sams, "person_id": kims});
    rig.of_member(&dana, "/v1/board/join", body).unwrap();
    assert!(rig.is_owner("kim") && rig.is_owner("sam"));
    // Whose computer it was does an owner's work now, so the others are told whom that let in.
    assert_eq!(rig.told_owners("sam"), [said("kim", true, "dana")]);
    rig.of_member(&kim, "/v1/team/rotate-secret", json!({})).unwrap();
    rig.done();
}

#[test]
fn a_computer_that_owns_with_nobodys_name_gives_way_to_an_owner() {
    // Nobody has said whose the computer is that made the team: it signs in to nothing, and goes by its label.
    let (mut rig, dana, sam) = with_a_board();
    let other = rig.join("dana");
    let sams = rig.opens(&sam, "sam");
    assert!(rig.state.teams[&rig.team].is_owner_installation(&dana.principal));
    assert!(!rig.state.teams[&rig.team].is_owner_installation(&other.principal));
    let body = json!({"person_id": sams, "owner": true});
    rig.of_member(&dana, "/v1/board/owner", body).unwrap();
    let danas = rig.person(&dana).unwrap();
    // Everybody reads that Dana owns it, and Sam takes that away from the computer by the name it goes by.
    assert_eq!(rig.owners(&sam), ["dana", "sam"]);
    let act = owner(&rig, &danas, false);
    rig.act("sam", &act).unwrap();
    assert_eq!(rig.owners(&sam), ["sam"]);
    assert_eq!(rig.state.teams[&rig.team].created_by, sam.principal);
    let refused = rig.of_member(&dana, "/v1/team/rotate-secret", json!({}));
    assert_eq!(refused.unwrap_err().code, Code::Unauthorized);
    rig.done();
}

/// A yes to the whole list gives nobody an owner's place: a computer that says it is an owner's wants a yes of its own.
#[test]
fn a_yes_to_the_whole_list_gives_nobody_an_owners_place() {
    let (mut rig, [(dana, _), (sam, sams), _]) = three();
    rig.act("dana", &owner(&rig, &sams, true)).unwrap();
    let (danas_new, kims_new) = (rig.join("dana"), rig.join("kim"));
    let line_of = |rig: &mut Rig, who: &Member| {
        let lines = waiting(&rig.people(&dana));
        let line = lines
            .iter()
            .find(|line| line["principal_ref"] == json!(who.principal));
        line.cloned().unwrap()
    };
    assert_eq!(line_of(&mut rig, &danas_new)["apart"], json!(true));
    let line = text(&line_of(&mut rig, &danas_new), "line");
    rig.confirm(&sam, json!({"all": true}));
    assert!(!rig.state.teams[&rig.team].is_owner_installation(&danas_new.principal));
    rig.confirm(&sam, json!({"lines": [line]}));
    assert!(rig.state.teams[&rig.team].is_owner_installation(&danas_new.principal));
    assert!(!rig.state.teams[&rig.team].is_owner_installation(&kims_new.principal));
    rig.done();
}
