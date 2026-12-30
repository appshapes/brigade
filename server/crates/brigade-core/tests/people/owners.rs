//! Who owns a team: several persons, all equal, and never none. Every test also holds that the log alone gives the same
//! state.

use brigade_core::access::Act;
use brigade_core::owners::{Asked, NOBODYS};
use brigade_core::people::Parted;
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

/// Whether an installation can do what an owner alone can.
fn has_place(rig: &mut Rig, who: &Member) -> bool {
    rig.of_member(who, "/v1/board/people", json!({})).is_ok()
}

fn sets(rig: &mut Rig, by: &Member, person_id: &str, owner: bool) -> Value {
    let asked = json!({"person_id": person_id, "owner": owner});
    rig.of_member(by, "/v1/board/owner", asked).unwrap()
}

/// Another installation, from which somebody signs in who has an account already.
fn another(rig: &mut Rig, label: &str, account: &str) -> Member {
    let who = rig.join(label);
    let link = rig.open(&who).unwrap();
    rig.sign_in(account, Some(&link)).unwrap();
    who
}

/// Dana's team, in which two installations had the label sam when its board began.
fn twins() -> (Rig, Member, Member) {
    let (mut rig, dana) = Rig::new("dana");
    rig.join("sam");
    let twin = rig.join("sam");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    (rig, dana, twin)
}

#[test]
fn whoever_has_an_owners_label_and_signs_in_is_somebody_of_their_own() {
    let (mut rig, dana, twin) = twins();
    let new = rig.join("sam");
    let line = waiting(&rig.people(&dana))[0]["line"].clone();
    rig.confirm(&dana, json!({"lines": [line]}));
    let sams = rig.person(&new).unwrap();
    assert_eq!(sets(&mut rig, &dana, &sams, true)["changed"], true);
    assert!(has_place(&mut rig, &new) && !has_place(&mut rig, &twin));
    let eves = rig.opens(&twin, "eve");
    assert_ne!(eves, sams);
    assert!(!has_place(&mut rig, &twin) && !rig.is_owner("eve"));
    // An owner is asked whether they are one, and reads what a yes gives.
    let people = rig.people(&dana);
    let asked = waiting(&people);
    let one = asked
        .iter()
        .find(|line| line["person_id"] == json!(eves))
        .unwrap();
    assert_eq!((&one["into"], &one["apart"]), (&json!(sams), &json!(true)));
    rig.done();
}

#[test]
fn an_owner_does_not_put_out_another_who_only_has_their_label() {
    let (mut rig, dana) = Rig::new("dana");
    let twin = rig.join("dana");
    rig.clock = 200;
    rig.push(&dana, vec![item(1, 150, "dana", None, None)]);
    let twins = rig.opens(&twin, "twin");
    assert_eq!(sets(&mut rig, &dana, &twins, true)["changed"], true);
    let ban = json!({"principal_ref": dana.principal, "ban": true});
    let refused = rig.of_member(&twin, "/v1/team/revoke-member", ban).unwrap_err();
    assert_eq!(refused.code, Code::InvalidInput);
    assert!(has_place(&mut rig, &dana));
    rig.done();
}

#[test]
fn an_installation_that_is_parted_from_an_owner_owns_nothing() {
    let (mut rig, [(dana, danas), (sam, sams), _]) = three();
    sets(&mut rig, &dana, &sams, true);
    let other = another(&mut rig, "other", "sam");
    sets(&mut rig, &other, &danas, false);
    // The one that a server from before this would take for the owner is parted, and the other takes its place there.
    let stands_in = |rig: &Rig| rig.state.teams[&rig.team].created_by.clone();
    let (parted, stays) = if stands_in(&rig) == sam.principal {
        (sam, other)
    } else {
        (other, sam)
    };
    assert_eq!(rig.state.teams[&rig.team].owner(), None);
    let part = json!({"principal_ref": parted.principal});
    rig.of_member(&stays, "/v1/board/part", part).unwrap();
    assert!(!has_place(&mut rig, &parted) && has_place(&mut rig, &stays));
    assert_eq!(stands_in(&rig), stays.principal);
    // The last that an owner has is not taken for somebody else's.
    let part = json!({"principal_ref": stays.principal});
    let had = rig.is_owner("sam");
    let answer = rig.of_member(&stays, "/v1/board/part", part);
    assert!(had == rig.is_owner("sam") || answer.is_ok());
    assert!(has_place(&mut rig, &stays) || rig.is_owner("sam"));
    rig.done();
}

#[test]
fn a_team_keeps_an_owner_when_their_last_installation_is_parted() {
    let (mut rig, [(dana, _), ..]) = three();
    let other = another(&mut rig, "other", "dana");
    rig.leave(&dana);
    let part = json!({"principal_ref": other.principal});
    let refused = rig.of_member(&other, "/v1/board/part", part).unwrap_err();
    assert_eq!(reason(&refused), "last_owner");
    assert!(has_place(&mut rig, &other) && rig.is_owner("dana"));
    rig.done();
}

#[test]
fn an_owners_installation_that_was_put_out_owns_nothing_when_it_comes_back() {
    let (mut rig, [(dana, danas), ..]) = three();
    let laptop = another(&mut rig, "laptop", "dana");
    assert!(has_place(&mut rig, &laptop));
    let revoke = json!({"principal_ref": laptop.principal});
    rig.of_member(&dana, "/v1/team/revoke-member", revoke).unwrap();
    rig.join_again(&laptop, "laptop");
    assert!(!has_place(&mut rig, &laptop));
    // It has it again once the owner signs in from it.
    let link = rig.open(&laptop).unwrap();
    rig.sign_in("dana", Some(&link)).unwrap();
    assert_eq!(rig.person(&laptop).unwrap(), danas);
    assert!(has_place(&mut rig, &laptop));
    rig.done();
}

#[test]
fn a_new_installation_of_an_owner_stands_in_for_a_server_from_before() {
    let (mut rig, [(dana, danas), (sam, sams), _]) = three();
    sets(&mut rig, &dana, &sams, true);
    rig.leave(&sam);
    rig.act("sam", &owner(&rig, &danas, false)).unwrap();
    assert_eq!(rig.state.teams[&rig.team].created_by, NOBODYS);
    let new = another(&mut rig, "new", "sam");
    assert_eq!(rig.state.teams[&rig.team].created_by, new.principal);
    rig.leave(&new);
    assert_eq!(rig.state.teams[&rig.team].created_by, NOBODYS);
    rig.done();
}

#[test]
fn whoever_made_the_team_has_done_so_after_a_join_as_well() {
    let (mut rig, [(dana, danas), (_, sams), _]) = three();
    let since = |rig: &mut Rig| {
        let people = rig.people(&dana);
        let mut people = people["people"].as_array().unwrap().iter();
        people.find(|person| person["person_id"] == json!(danas)).unwrap()["owner_since"].clone()
    };
    let before = since(&mut rig);
    assert_eq!(before["made"], true);
    rig.clock += 5000;
    let join = json!({"into": danas, "person_id": sams});
    rig.of_member(&dana, "/v1/board/join", join).unwrap();
    assert_eq!(since(&mut rig), before);
    rig.done();
}

#[test]
fn the_owners_are_told_whom_a_join_with_the_installation_that_owns_the_team_made_one() {
    let (mut rig, dana, sam) = with_a_board();
    let kim = rig.join("kim");
    let (sams, kims) = (rig.opens(&sam, "sam"), rig.opens(&kim, "kim"));
    sets(&mut rig, &dana, &kims, true);
    let danas = rig.person(&dana).unwrap();
    let join = json!({"into": sams, "person_id": danas});
    rig.of_member(&dana, "/v1/board/join", join).unwrap();
    assert!(rig.is_owner("sam"));
    assert_eq!(rig.told_owners("kim").last(), Some(&said("sam", true, "sam")));
    rig.done();
}

/// The installation that a server from before several owners takes for the only owner.
fn known_before(rig: &Rig) -> &str {
    &rig.state.teams[&rig.team].created_by
}

#[test]
fn a_server_from_before_never_finds_an_owner_who_is_none() {
    let (mut rig, [(_, danas), (sam, sams), (kim, kims)]) = three();
    rig.act("dana", &owner(&rig, &sams, true)).unwrap();
    rig.act("dana", &owner(&rig, &kims, true)).unwrap();
    rig.act("sam", &owner(&rig, &danas, false)).unwrap();
    let is_sams = known_before(&rig) == sam.principal;
    assert!(is_sams || known_before(&rig) == kim.principal);
    let (out, by, stays) = if is_sams {
        (&sams, "kim", &kim)
    } else {
        (&kims, "sam", &sam)
    };
    rig.act(by, &owner(&rig, out, false)).unwrap();
    assert_eq!(known_before(&rig), stays.principal);
    rig.done();
}

#[test]
fn a_server_from_before_finds_an_owner_who_comes_and_one_who_is_left() {
    // Nobody stands in, and somebody with a computer becomes an owner.
    let (mut rig, [(_, danas), (sam, sams), (kim, kims)]) = three();
    rig.act("dana", &owner(&rig, &sams, true)).unwrap();
    rig.leave(&sam);
    rig.act("sam", &owner(&rig, &danas, false)).unwrap();
    assert_eq!(known_before(&rig), NOBODYS);
    rig.act("sam", &owner(&rig, &kims, true)).unwrap();
    assert_eq!(known_before(&rig), kim.principal);
    rig.done();
    // Whoever made the team leaves, and stays an owner.
    let (mut rig, [(dana, danas), (sam, sams), _]) = three();
    rig.act("dana", &owner(&rig, &sams, true)).unwrap();
    rig.leave(&dana);
    assert_eq!(known_before(&rig), sam.principal);
    assert!(rig.is_owner("dana") && rig.state.teams[&rig.team].is_owner_person(&danas));
    // Nobody is told of what nobody said.
    assert_eq!(rig.told_owners("sam"), [said("sam", true, "dana")]);
    rig.done();
}

#[test]
fn an_owner_keeps_the_team_when_they_part_the_installation_that_made_it() {
    for in_the_app in [false, true] {
        let (mut rig, [(dana, danas), (_, sams), _]) = three();
        rig.act("dana", &owner(&rig, &sams, true)).unwrap();
        let new = another(&mut rig, "new", "dana");
        if in_the_app {
            let part = Act::Part(rig.team.clone(), Parted::Installation(dana.principal.clone()));
            rig.act("dana", &part).unwrap();
        } else {
            let part = json!({"principal_ref": dana.principal});
            rig.of_member(&new, "/v1/board/part", part).unwrap();
        }
        assert!(has_place(&mut rig, &new) && !has_place(&mut rig, &dana));
        assert_eq!(rig.person(&new).unwrap(), danas);
        // The other owner reads whose word took it from the one that was parted.
        assert_eq!(rig.told_owners("sam").last(), Some(&said("dana", false, "dana")));
        rig.done();
    }
}

#[test]
fn an_owner_keeps_the_team_when_they_part_the_installation_that_made_it_and_left() {
    let (mut rig, dana, _) = with_a_board();
    rig.opens(&dana, "dana");
    let new = another(&mut rig, "new", "dana");
    rig.leave(&dana);
    let part = json!({"principal_ref": dana.principal});
    rig.of_member(&new, "/v1/board/part", part).unwrap();
    assert!(has_place(&mut rig, &new));
    rig.done();
}

#[test]
fn the_last_owners_only_installation_is_nobody_elses_by_a_sign_in() {
    // What the page says the owner can do then: another account, or the two persons made one, whichever way round.
    for way in [
        "another account",
        "the owner is the other",
        "the other is the owner",
    ] {
        let (mut rig, dana, _) = with_a_board();
        let danas = rig.opens(&dana, "dana");
        rig.lets_in(&dana, "Sam W");
        let new = rig.join("sam");
        let line = line_of(&mut rig, &dana, &new);
        rig.confirm(&dana, json!({"lines": [line]}));
        let sams = rig.person(&new).unwrap();
        rig.act("dana", &owner(&rig, &sams, true)).unwrap();
        rig.act("dana", &owner(&rig, &danas, false)).unwrap();
        let link = rig.open(&new).unwrap();
        let refused = rig.sign_in("Sam W", Some(&link)).unwrap_err();
        assert_eq!(reason(&refused), "is_two_persons");
        assert!(has_place(&mut rig, &new) && !rig.is_owner("Sam W"));
        let samw = rig.person_of("Sam W").unwrap();
        let (account, join) = match way {
            "another account" => ("sam", None),
            "the owner is the other" => ("Sam W", Some(json!({"into": samw, "person_id": sams}))),
            _ => ("Sam W", Some(json!({"into": sams, "person_id": samw}))),
        };
        if let Some(join) = join {
            rig.of_member(&new, "/v1/board/join", join).unwrap();
            assert!(has_place(&mut rig, &new), "{way}");
        }
        let link = rig.open(&new);
        if let Some(link) = link {
            rig.sign_in(account, Some(&link)).unwrap();
        }
        assert!(rig.is_owner(account) && has_place(&mut rig, &new), "{way}");
        rig.done();
    }
}

#[test]
fn whoever_signs_in_from_an_owners_installation_takes_the_ownership_from_nobody() {
    let mut rig = Rig::moving();
    let (dana, sam) = (rig.join("dana"), rig.join("sam"));
    rig.push(&dana, vec![item(1, 50, "dana", None, None)]);
    rig.confirm(&dana, json!({"all": true, "move_done": true}));
    let new = rig.join("dana");
    let line = line_of(&mut rig, &dana, &new);
    rig.confirm(&dana, json!({"lines": [line]}));
    assert!(has_place(&mut rig, &dana) && has_place(&mut rig, &new));
    rig.lets_in(&sam, "Kim");
    let link = rig.open(&dana).unwrap();
    rig.sign_in("Kim", Some(&link)).unwrap();
    assert!(has_place(&mut rig, &new));
    rig.done();
}

#[test]
fn an_installation_that_was_put_out_waits_for_a_sign_in_also_when_the_ownership_comes_after_it() {
    let (mut rig, [(dana, _), (_, sams), _]) = three();
    rig.act("dana", &owner(&rig, &sams, true)).unwrap();
    let laptop = another(&mut rig, "laptop", "sam");
    rig.act("dana", &owner(&rig, &sams, false)).unwrap();
    let revoke = json!({"principal_ref": laptop.principal});
    rig.of_member(&dana, "/v1/team/revoke-member", revoke).unwrap();
    rig.join_again(&laptop, "laptop");
    rig.act("dana", &owner(&rig, &sams, true)).unwrap();
    assert!(!has_place(&mut rig, &laptop));
    let link = rig.open(&laptop).unwrap();
    rig.sign_in("sam", Some(&link)).unwrap();
    assert!(has_place(&mut rig, &laptop));
    rig.done();
}
