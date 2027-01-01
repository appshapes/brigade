use brigade_connect::Answers;
use brigade_connect::arrive::{Here, Numbered, arrive};
use brigade_connect::trello::{Answered, read};

use super::*;
use crate::gateway::config::Secret;
use crate::gateway::trello::{ACCOUNT, DANA, KEY, KIM, Mood, SECRET, TOKEN, Trello as StandIn};

const ADDRESS: &str = "https://board.example.com";
/// Ends a hang and proves nothing: what is waited for so long comes at once.
const WAITS: Duration = Duration::from_secs(60);

pub fn setting(at: &StandIn) -> Setting {
    Setting {
        mail_address: "brigade@ferry.example".to_owned(),
        key: Secret::of(KEY),
        token: Secret::of(TOKEN),
        at: at.stand_in.url.clone(),
        secret: Some(Secret::of(SECRET)),
        address: ADDRESS.to_owned(),
    }
}

fn started() -> (StandIn, Arc<Trello>) {
    let at = StandIn::start();
    let trello = Arc::new(Trello::new(setting(&at)));
    (at, trello)
}

fn asking(team_ref: &'static str, is_alone: bool) -> Asking<'static> {
    Asking {
        team_ref,
        team_name: "Strait Ferries, Ltd",
        is_alone,
        follows: None,
    }
}

/// The way in after Trello was asked again, as after the ten seconds between two times.
async fn way(trello: &Arc<Trello>, of: Asking<'_>) -> Value {
    trello.state().asked = None;
    way_in(trello, of, false, "").await
}

async fn way_in(trello: &Arc<Trello>, of: Asking<'_>, is_another: bool, had: &str) -> Value {
    trello.look_for(of, is_another, had).await.unwrap();
    trello.said(of)
}

fn names(way: &Value) -> Vec<&str> {
    let boards = way["boards"].as_array().unwrap().iter();
    boards.map(|board| board["name"].as_str().unwrap()).collect()
}

async fn read_of(trello: &Arc<Trello>, of: Asking<'_>, board: &str) -> Arc<Reading> {
    match trello.look(of, &[board.to_owned()], WAITS).await.unwrap() {
        Looked::Read(mut together) => together.readings.remove(0),
        Looked::Still(cards) => panic!("still reading, {cards} cards"),
    }
}

/// Waits until a question with this in its address was asked.
async fn is_asked(at: &StandIn, question: &str) {
    let asked = async {
        while at.count(question) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(WAITS, asked).await.expect("it is asked");
}

fn message(looked: Result<Looked, Error>) -> String {
    looked.err().map(|error| error.message).unwrap_or_default()
}

const WORKSPACE: &str = "cccccccccccccccccccccccc";

/// The account is in a workspace: what everybody there can see is there for the team, and a private board once it is added to that.
#[tokio::test]
async fn in_a_workspace_the_boards_are_there_that_everybody_in_it_can_see() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let (open, shut, private) = at.with(|there| {
        there.writes = true;
        there.add_to_workspace(KIM, &[KIM]);
        let open = there.in_workspace("ferry-app", "Ferry app", true);
        let shut = there.in_workspace("no-work", "Quays and signs", false);
        let private = there.in_workspace("no-work", "Pay", false);
        there.boards.get_mut(&private).unwrap()["prefs"]["permissionLevel"] = json!("private");
        (open, shut, private)
    });
    let seen = way(&trello, ferry).await;
    let mut boards = seen["boards"].as_array().unwrap().clone();
    boards.sort_by_key(|one| one["id"].to_string());
    let [first, second] = &boards[..] else {
        panic!("{boards:?}")
    };
    let of_all = (first["of"].as_str(), first["by"].as_str());
    assert_eq!(of_all, (Some(WORKSPACE), Some("Kim Ortiz")));
    assert_eq!(second["id"], shut.as_str());
    let [only] = &seen["workspaces"].as_array().unwrap()[..] else {
        panic!("{seen}")
    };
    assert_eq!(
        (
            only["name"].as_str(),
            only["by"].as_str(),
            &only["members"],
            &only["is_admin"]
        ),
        (Some("Strait Ferries"), Some("Kim Ortiz"), &json!(1), &Value::Null)
    );
    assert!(
        message(trello.look(ferry, std::slice::from_ref(&private), WAITS).await).contains("does not see")
    );
    assert_eq!(at.count(&private), 0, "nothing is asked of it");

    // It is read and followed for as long as the account is in the workspace.
    let reading = read_of(&trello, ferry, &open).await;
    assert_eq!(reading.added, only["at"].as_str().unwrap());
    assert_eq!(trello.bars(&open).await, Ok(None));
    assert_eq!(trello.bars(&shut).await, Ok(Some(looks::Bar::Board)));
    let of = ("ferry".to_owned(), open.clone());
    let on = async || trello.read_on(&of, BTreeSet::new(), &reading.added).await;
    assert!(on().await.unwrap().is_some());

    // Added to the board too, so that it can change things there, it is the same board still.
    at.with(|there| {
        for board in [&open, &private] {
            let on = there.boards.get_mut(board).unwrap()["memberships"].as_array_mut();
            on.unwrap()
                .push(json!({"idMember": ACCOUNT, "memberType": "normal"}));
            there.add_again(board, DANA);
        }
    });
    assert!(on().await.unwrap().is_some());
    let seen = way(&trello, ferry).await;
    assert_eq!(seen["boards"].as_array().unwrap().len(), 3);
    let pay = { seen["boards"].as_array().unwrap().iter() }.find(|one| one["id"] == private.as_str());
    let pay = pay.unwrap();
    assert_eq!(
        (pay["by"].as_str(), &pay["of"]),
        (Some("Dana Whitfield"), &Value::Null)
    );

    // An owner who says yes now says it for the board that it is on. Taken off that, it sees the board by its workspace still, as the same
    // board for whoever said nothing, and as another for them.
    let by_itself = trello.stands(&open, &reading.added).await.unwrap().unwrap();
    assert_ne!(by_itself, reading.added);
    let on_it = async || trello.read_on(&of, BTreeSet::new(), &by_itself).await;
    assert!(on_it().await.unwrap().is_some());
    at.with(|there| {
        let on = there.boards.get_mut(&open).unwrap()["memberships"].as_array_mut();
        on.unwrap().retain(|one| one["idMember"] != ACCOUNT);
    });
    assert!(on().await.unwrap().is_some());
    assert!(on_it().await.unwrap().is_none());
    assert_eq!(trello.stands(&open, &by_itself).await, Ok(None));

    // Taken out of the workspace, it reads only what it is on.
    at.with(|there| {
        there.workspaces.clear();
        for entry in there.history.get_mut(&open).unwrap() {
            if entry["type"] == "addMemberToBoard" {
                entry["type"] = json!("addMemberToCard");
            }
        }
    });
    assert_eq!(on().await.err(), Some(Trouble::Gone));
    assert_eq!(trello.is_on(&open).await, Ok(false));
    assert_eq!(names(&way(&trello, ferry).await), ["Pay"]);
}

/// Where the account looks after a workspace, somebody who does too can make it an ordinary member, but not on a free one.
#[tokio::test]
async fn that_it_looks_after_the_workspace_is_said_only_where_it_can_be_changed() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    at.with(|there| there.in_workspace("no-work", "Quays", true));
    for (admins, has, is_said) in [
        (&[KIM][..], json!([]), false),
        (&[KIM, ACCOUNT], json!([]), true),
        (&[KIM, ACCOUNT], json!(["isFree"]), false),
        (&[ACCOUNT], json!([]), false),
    ] {
        at.with(|there| there.add_to_workspace(KIM, admins)["premiumFeatures"] = has);
        let seen = way(&trello, ferry).await;
        assert_eq!(seen["workspaces"][0]["is_admin"] == true, is_said, "{admins:?}");
    }
}

/// With several teams a list with a word shows whose the whole workspace is where its maker looks after that, and otherwise whose the
/// one board is.
#[tokio::test]
async fn a_word_shows_a_whole_workspace_to_whoever_looks_after_it() {
    let (at, trello) = started();
    let (ferry, harbour) = (asking("ferry", false), asking("harbour", false));
    let (open, other) = at.with(|there| {
        there.add_to_workspace(KIM, &[KIM]);
        let open = there.in_workspace("ferry-app", "Ferry app", true);
        let other = there.in_workspace("no-work", "Quays and signs", true);
        let private = there.add("no-work", "Pay", DANA);
        there.boards.get_mut(&private).unwrap()["prefs"]["permissionLevel"] = json!("private");
        there.boards.get_mut(&other).unwrap()["memberships"] =
            json!([{"idMember": DANA, "memberType": "admin"}]);
        (open, other)
    });
    let word = async |of| way(&trello, of).await["word"].as_str().unwrap().to_owned();
    let (first, second) = (word(ferry).await, word(harbour).await);
    assert_eq!(names(&way(&trello, ferry).await), [""; 0]);

    // Dana looks after that one board.
    at.with(|there| there.list(&other, &second, DANA));
    let seen = way(&trello, harbour).await;
    assert_eq!(
        (names(&seen), &seen["workspaces"]),
        (vec!["Quays and signs"], &Value::Null)
    );
    assert_eq!(seen["boards"][0]["by"], "Kim Ortiz");

    // Kim looks after the workspace. The private board is somebody else's, as far as anybody showed.
    at.with(|there| there.list(&open, &first, KIM));
    let seen = way(&trello, ferry).await;
    let mut all = names(&seen);
    all.sort_unstable();
    assert_eq!(all, ["Ferry app", "Quays and signs"]);
    assert_eq!(seen["workspaces"][0]["id"], WORKSPACE);
    assert_eq!(names(&way(&trello, harbour).await), ["Quays and signs"]);

    // Once Kim is on the private one too, Kim sees it anyway.
    at.with(|there| {
        let pay = there
            .boards
            .values_mut()
            .find(|one| one["name"] == "Pay")
            .unwrap();
        let on = pay["memberships"].as_array_mut().unwrap();
        on.push(json!({"idMember": KIM, "memberType": "normal"}));
    });
    assert_eq!(names(&way(&trello, ferry).await).len(), 3);

    // Taken out and added again, it is to be shown anew.
    at.with(|there| _ = there.add_to_workspace(DANA, &[KIM]));
    goes_by(&trello, FRESH);
    assert_eq!(names(&way(&trello, ferry).await), [""; 0]);
}

/// A workspace that does not answer keeps the boards that were seen of it, and no other one waits.
#[tokio::test]
async fn a_workspace_that_does_not_answer_loses_no_board() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| {
        there.add_to_workspace(KIM, &[KIM]);
        there.in_workspace("ferry-app", "Ferry app", true)
    });
    assert!(trello.pulses().await.unwrap().contains_key(&board));
    at.with(|there| {
        there.mood.fails = Some(format!("organizations/{WORKSPACE}/boards"));
        there.add("no-work", "Quays", DANA);
    });
    goes_by(&trello, FRESH);
    assert_eq!(trello.pulses().await.unwrap().len(), 2);
    assert_eq!(names(&way(&trello, ferry).await).len(), 2);
}

/// A board that a team follows is read anew only while the account is on it as it was: nothing of the board is asked for
/// otherwise, also where anybody can read it.
#[tokio::test]
async fn a_followed_board_is_read_on_only_as_long_as_the_account_stays_on_it() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    way(&trello, ferry).await;
    let reading = read_of(&trello, ferry, &board).await;
    let of = ("ferry".to_owned(), board.clone());
    let on = async || trello.read_on(&of, BTreeSet::new(), &reading.added).await;
    let cards = || at.count(&format!("boards/{board}/cards"));
    let whole = on().await.unwrap().unwrap();
    assert_eq!(whole.source, reading.source);

    let before = cards();
    at.with(|there| there.add_again(&board, KIM));
    assert!(on().await.unwrap().is_none());
    at.with(|there| there.boards.get_mut(&board).unwrap()["memberships"] = json!([]));
    assert_eq!(on().await.err(), Some(Trouble::Gone));
    at.with(|there| there.boards.clear());
    assert_eq!(on().await.err(), Some(Trouble::Gone));
    assert_eq!(cards(), before);
}

/// Moves what is known into the past, as if time had gone by.
pub fn goes_by(trello: &Trello, time: Duration) {
    let mut state = trello.state();
    let back = |at: &mut Instant| *at = at.checked_sub(time).unwrap();
    state.seen.iter_mut().for_each(back);
    state.asked.iter_mut().for_each(back);
    state.known.values_mut().for_each(|known| back(&mut known.at));
    state.words.values_mut().for_each(|word| back(&mut word.ends));
    state.readings.iter_mut().for_each(|one| back(&mut one.touched));
    state.failed.values_mut().for_each(|(_, at)| back(at));
}

/// Of boards that are looked at together one that cannot be read is named, and the page that goes on asking for the others has it asked for
/// once.
#[tokio::test]
async fn one_of_several_that_cannot_be_read_is_named_and_read_once() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let mut both = at.with(|there| {
        ["Ferry app", "Quays"]
            .map(|name| there.add("no-work", name, KIM))
            .to_vec()
    });
    both.sort();
    let [first, second] = [0, 1].map(|nth| format!("boards/{}/cards/visible", both[nth]));
    at.with(|there| {
        there.mood.fails = Some(first.clone());
        there.mood.holds = Some(second.clone());
    });
    let soon = Duration::from_millis(20);
    let asks = async || trello.look(ferry, &both, soon).await.unwrap();
    while at.count(&second) == 0 {
        assert!(matches!(asks().await, Looked::Still(_)));
    }
    let asked = at.count(&first);
    for _ in 0..3 {
        assert!(matches!(asks().await, Looked::Still(_)));
    }
    at.with(|there| there.mood.holds = None);
    let Looked::Read(read) = trello.look(ferry, &both, WAITS).await.unwrap() else {
        panic!("it is read")
    };
    assert_eq!(at.count(&first), asked);
    assert_eq!(
        (read.readings.len(), read.readings[0].board.as_str()),
        (1, both[1].as_str())
    );
    let [left] = &read.unread[..] else {
        panic!("one is left")
    };
    assert_eq!(
        (left.id.as_str(), left.why),
        (both[0].as_str(), WhyUnread::Unreadable)
    );

    // Whoever looks again has it read anew.
    at.with(|there| there.mood.fails = None);
    let Looked::Read(read) = trello.look(ferry, &both, WAITS).await.unwrap() else {
        panic!("it is read")
    };
    assert_eq!((read.readings.len(), read.unread.len()), (2, 0));
}

/// Trello was asked for the boards just now.
pub fn just_asked(trello: &Trello) {
    trello.state().asked = Some(Instant::now());
}

/// The same as [`goes_by`], there too.
pub fn time_passes(trello: &Trello, time: Duration) {
    goes_by(trello, time);
    trello.calls.goes_by(time);
}

#[tokio::test]
async fn a_board_shows_up_with_who_added_the_account_and_none_that_nobody_added_it_to() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let none = way(&trello, ferry).await;
    assert_eq!(names(&none), [""; 0]);
    assert_eq!(
        (none["mail_address"].as_str(), &none["word"]),
        (Some("brigade@ferry.example"), &Value::Null)
    );
    assert_eq!(none["seen_seconds"], 0);

    let (first, own) = at.with(|there| {
        let first = there.add("ferry-app", "Ferry app", KIM);
        let own = there.add("no-work", "My Trello board", ACCOUNT);
        there.boards.get_mut(&own).unwrap()["idMemberCreator"] = json!(ACCOUNT);
        there.add("no-work", "It went there by itself", ACCOUNT);
        there.add("no-work", "Quays and signs", DANA);
        (first, own)
    });
    let seen = way(&trello, ferry).await;
    assert_eq!(
        names(&seen),
        ["Quays and signs", "Ferry app"],
        "the last one added is the first"
    );
    let board = &seen["boards"][1];
    assert_eq!(
        (board["by"].as_str(), board["workspace"].as_str()),
        (Some("Kim Ortiz"), Some("Strait Ferries"))
    );
    let added = at.with(|there| {
        let mut all = there.history[&first].iter();
        let added = all.find(|one| one["type"] == "addMemberToBoard").unwrap();
        added["date"].as_str().unwrap().to_owned()
    });
    // To the second.
    assert_eq!(board["at"].as_str().unwrap()[..19], added[..19]);
    assert!(
        matches!(trello.look(ferry, std::slice::from_ref(&own), WAITS).await, Err(error) if error.message.contains("does not see"))
    );

    // It is asked no more often than Trello allows, however many pages are open.
    let asked = at.count("boards=all");
    for _ in 0..5 {
        way_in(&trello, ferry, false, "").await;
    }
    assert_eq!(at.count("boards=all"), asked);

    // A history that does not say who it was.
    at.with(|there| {
        there
            .history
            .get_mut(&first)
            .unwrap()
            .retain(|entry| entry["type"] != "addMemberToBoard")
    });
    goes_by(&trello, FRESH);
    let seen = way(&trello, ferry).await;
    let board = &seen["boards"][1];
    assert_eq!(
        (board["name"].as_str(), &board["by"]),
        (Some("Ferry app"), &Value::Null)
    );
}

#[tokio::test]
async fn where_several_teams_have_it_a_word_shows_whose_the_board_is() {
    let (at, trello) = started();
    let (ferry, harbour) = (asking("ferry", false), asking("harbour", false));
    let board = at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    // The one team of a server sees it at once, and no more once there is a second.
    assert_eq!(names(&way(&trello, asking("ferry", true)).await), ["Ferry app"]);
    let reading = read_of(&trello, asking("ferry", true), &board).await;
    let first = way(&trello, ferry).await;
    assert_eq!(names(&first), [""; 0]);
    assert!(
        trello.reading(ferry, &reading.id).is_none(),
        "what was read is not shown any more either"
    );
    assert!(message(trello.look(ferry, std::slice::from_ref(&board), WAITS).await).contains("does not see"));
    let word = first["word"].as_str().unwrap().to_owned();
    assert!(
        word.starts_with("strait-ferries-l-") && word.len() == 21,
        "{word}"
    );
    let others = way(&trello, harbour).await["word"].as_str().unwrap().to_owned();
    assert_ne!(word, others);
    assert_eq!(
        way(&trello, ferry).await["word"],
        json!(word),
        "it stays the same"
    );

    // Whoever does not look after the board shows nothing, and no board is named.
    let list = at.with(|there| there.list(&board, &word, DANA));
    let seen = way(&trello, ferry).await;
    assert_eq!((names(&seen).len(), &seen["is_strangers"]), (0, &json!(true)));
    assert!(!seen.to_string().contains("Ferry app"), "{seen}");
    at.with(|there| {
        there.boards.get_mut(&board).unwrap()["lists"]
            .as_array_mut()
            .unwrap()
            .pop();
    });
    assert_eq!(way(&trello, ferry).await["is_strangers"], Value::Null);

    let made = at.with(|there| there.list(&board, &format!(" {} ", word.to_lowercase()), KIM));
    let seen = way(&trello, ferry).await;
    assert_eq!((names(&seen), &seen["word"]), (vec!["Ferry app"], &Value::Null));
    assert_eq!(
        names(&way(&trello, harbour).await),
        [""; 0],
        "no other team hears of it"
    );
    at.with(|there| there.list(&board, "harbour-7Q2K", DANA));
    let reading = read_of(&trello, ferry, &board).await;
    assert_eq!(reading.words, BTreeSet::from([made]));
    assert!(
        reading.source.boards[0]
            .lists
            .iter()
            .all(|one| one.id != list && !one.name.contains(&word))
    );
    // Those that have our form are no lists of the board, also one that did not count, and the look says that they are there.
    let ours: BTreeSet<&str> = reading.source.boards[0]
        .ours
        .iter()
        .map(|name| name.trim())
        .collect();
    assert_eq!(
        ours,
        BTreeSet::from(["harbour-7Q2K", word.to_lowercase().as_str()])
    );
    assert!(trello.reading(harbour, &reading.id).is_none());
    assert!(
        message(trello.look(harbour, std::slice::from_ref(&board), WAITS).await).contains("does not see")
    );

    // Another board has a word of its own, and one board can be two teams'.
    let next = way_in(&trello, ferry, true, "").await["word"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(next, word);
    at.with(|there| there.list(&board, &others, KIM));
    assert_eq!(names(&way(&trello, harbour).await), ["Ferry app"]);
    assert_eq!(names(&way(&trello, ferry).await), ["Ferry app"]);

    // One that ended before it showed a board is another for the page that has it, and one that did is not.
    goes_by(&trello, WORD_LASTS);
    assert_eq!(way_in(&trello, ferry, false, &word).await["word"], Value::Null);
    let after = way_in(&trello, ferry, false, &next).await["word"].clone();
    assert!(after.is_string() && after != json!(next), "{after}");
    let next = after.as_str().unwrap().to_owned();
    assert_eq!(
        way_in(&trello, ferry, false, &next).await["word"],
        after,
        "it stays"
    );

    // Taken off and added again it is to be shown anew, also when nobody looked in between.
    at.with(|there| there.add_again(&board, KIM));
    goes_by(&trello, FRESH);
    assert_eq!(names(&way(&trello, ferry).await), [""; 0]);
    assert!(trello.reading(ferry, &reading.id).is_none());

    goes_by(&trello, WORD_LASTS);
    assert_ne!(
        way(&trello, ferry).await["word"],
        json!(next),
        "a word is good for an hour"
    );
}

#[tokio::test]
async fn a_board_stays_its_teams_when_that_is_gone_and_when_a_person_has_another_name() {
    let (at, trello) = started();
    let (ferry, harbour) = (asking("ferry", false), asking("harbour", false));
    let board = at.with(|there| there.add("ferry-app", "The harbour's own", KIM));
    let word = way(&trello, harbour).await["word"].as_str().unwrap().to_owned();
    at.with(|there| there.list(&board, &word, KIM));
    assert_eq!(names(&way(&trello, harbour).await), ["The harbour's own"]);

    // Harbour is taken off the server, and Ferry is the one team there.
    let alone = asking("ferry", true);
    let next = at.with(|there| there.add("no-work", "Quays and signs", KIM));
    assert_eq!(names(&way(&trello, alone).await), ["Quays and signs"]);
    assert!(message(trello.look(alone, std::slice::from_ref(&board), WAITS).await).contains("does not see"));
    read_of(&trello, alone, &next).await;
    assert_eq!(names(&way(&trello, ferry).await), [""; 0]);

    // Kim is called otherwise at Trello now.
    at.with(|there| {
        for entry in there.history.get_mut(&board).unwrap() {
            entry["memberCreator"]["fullName"] = json!("Kim Ortiz-Lund");
        }
    });
    goes_by(&trello, FRESH);
    let seen = way(&trello, harbour).await;
    assert_eq!(names(&seen), ["The harbour's own"]);
    assert_eq!(seen["boards"][0]["by"], "Kim Ortiz-Lund");
}

#[tokio::test]
async fn a_board_that_trello_does_not_answer_well_for_hides_no_other() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    at.with(|there| {
        let bad = there.add("no-work", "A history of another kind", KIM);
        let entry = json!({"id": "6b4f00000000000000000000", "type": "addMemberToBoard", "data": 7});
        there.history.get_mut(&bad).unwrap().insert(0, entry);
        there.add("ferry-app", "Ferry app", KIM);
    });
    let seen = way(&trello, ferry).await;
    assert_eq!(
        (names(&seen), &seen["trouble"]),
        (vec!["Ferry app"], &Value::Null)
    );
}

#[tokio::test]
async fn many_lists_with_one_teams_word_keep_no_other_team_waiting() {
    let (at, trello) = started();
    let (ferry, harbour) = (asking("ferry", false), asking("harbour", false));
    let word = |way: Value| way["word"].as_str().unwrap().to_owned();
    let theirs = word(way(&trello, ferry).await);
    let ours = word(way(&trello, harbour).await);
    let board = at.with(|there| {
        let theirs_is = there.add("ferry-app", "Ferry app", KIM);
        for _ in 0..12 {
            there.list(&theirs_is, &theirs, DANA);
        }
        there.list(&theirs_is, &theirs, KIM);
        let board = there.add("ferry-app", "Harbour app", KIM);
        there.list(&board, &ours, KIM);
        board
    });
    assert_eq!(way(&trello, harbour).await["boards"][0]["id"], json!(board));
    // And the one list of thirteen that counts has its turn.
    for _ in 0..6 {
        way(&trello, ferry).await;
    }
    assert_eq!(names(&way(&trello, ferry).await), ["Ferry app"]);
}

#[tokio::test]
async fn whoever_asks_while_it_is_asked_waits_for_the_same_answer() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    let question = format!("boards/{board}/cards/visible");
    let one = std::slice::from_ref(&board);
    let holds = |is: bool| at.with(|there| there.mood.holds = is.then(|| question.clone()));
    holds(true);
    let (first, second) = tokio::join!(trello.look(ferry, one, WAITS), async {
        is_asked(&at, &question).await;
        // The second waits before the answer goes: what is named first here runs first.
        tokio::join!(trello.look(ferry, one, WAITS), async { holds(false) }).0
    });
    assert!(matches!(first.unwrap(), Looked::Read(_)));
    assert!(matches!(second.unwrap(), Looked::Read(_)));
    assert_eq!(at.count(&question), 1);

    // One that came while nobody waited is there for whoever asks next.
    holds(true);
    let looked = trello.look(ferry, one, Duration::from_millis(10)).await;
    assert!(matches!(looked.unwrap(), Looked::Still(_)));
    holds(false);
    let coming = || trello.state().coming.values().next().cloned();
    if let Some(mut coming) = coming() {
        coming.done.wait_for(Option::is_some).await.unwrap();
    }
    read_of(&trello, ferry, &board).await;
    assert_eq!(at.count(&question), 2);
}

#[tokio::test]
async fn a_history_that_there_is_no_room_for_keeps_no_card_away() {
    let (at, trello) = started();
    let board = at.with(|there| {
        let board = there.add("ferry-app", "Ferry app", KIM);
        let long = json!({"id": "6b4f00000000000000000000", "type": "commentCard", "data": {"text": "x".repeat(2 << 20)}});
        there.history.get_mut(&board).unwrap().insert(0, long);
        board
    });
    let whole = reading::whole_in(&trello.calls, &board, &AtomicUsize::new(0), 2 << 20).await;
    let source = whole.unwrap().source(ACCOUNT, &BTreeSet::new()).unwrap();
    assert_eq!(source.boards[0].cards.len(), 49);
    let whole = reading::whole_in(&trello.calls, &board, &AtomicUsize::new(0), 1 << 10).await;
    assert!(matches!(whole, Err(Trouble::TooLarge)));
}

#[tokio::test]
async fn a_board_is_read_whole_and_as_it_is_read_from_one_answer() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    for directory in [
        "ferry-app",
        "order-and-archived",
        "dates-ticks-files",
        "no-place",
        "people",
        "a-public-board",
    ] {
        let board = at.with(|there| {
            there.boards.clear();
            there.add(directory, "One", KIM)
        });
        way(&trello, ferry).await;
        let reading = read_of(&trello, ferry, &board).await;
        let (text, actions) = at.with(|there| {
            (
                there.boards[&board].to_string(),
                Value::Array(there.history[&board].clone()).to_string(),
            )
        });
        let once = read(
            &[Answered {
                board: &text,
                actions: &[&actions],
                ..Answered::default()
            }],
            ACCOUNT,
        )
        .unwrap();
        let team = brigade_board::Board::default();
        let comes = |source: &Source| {
            let here = Here {
                board: &team,
                people: &[],
                known: None,
                connection: "c",
                read_at: reading.read_at,
                numbers: Numbered::Kept,
            };
            arrive(source, &here, &Answers::default())
        };
        assert_eq!(comes(&reading.source), comes(&once), "{directory}");
    }
}

/// A board of many cards, each with a comment.
fn large(at: &StandIn, count: usize) -> String {
    at.with(|there| {
        let id = there.add("no-work", "Large", KIM);
        let list = there.boards[&id]["lists"][0]["id"].clone();
        let cards = (0..count).map(|nth| {
            json!({"id": format!("6b41{nth:020x}"), "idShort": nth + 1, "name": format!("Card {nth}"), "idList": list,
                "pos": nth, "closed": false, "badges": {"comments": 1}})
        });
        there.boards.get_mut(&id).unwrap()["cards"] = cards.collect();
        let notes = (0..count).map(|nth| {
            json!({"id": format!("6b42{nth:020x}"), "type": "commentCard", "date": "2026-12-30T10:00:00.000Z",
                "idMemberCreator": KIM, "data": {"text": "Seen", "card": {"id": format!("6b41{nth:020x}")}}})
        });
        there.history.get_mut(&id).unwrap().extend(notes);
        id
    })
}

#[tokio::test]
async fn a_large_board_comes_in_pages_and_in_smaller_ones_where_an_answer_is_too_long() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = large(&at, 2300);
    way(&trello, ferry).await;
    let whole = |reading: &Reading| {
        let of = &reading.source.boards[0];
        (of.cards.len(), of.notes.len())
    };
    assert_eq!(whole(&*read_of(&trello, ferry, &board).await), (2300, 2300));
    assert_eq!((at.count("cards/visible"), at.count("cards/all")), (3, 3));
    at.with(|there| there.longest = Some(300));
    assert_eq!(whole(&*read_of(&trello, ferry, &board).await), (2300, 2300));
    assert_eq!(
        at.count("cards/visible"),
        3 + 1 + 10,
        "one that was too long, and then 250 at once"
    );
    at.with(|there| there.longest = Some(1));
    assert!(
        message(trello.look(ferry, std::slice::from_ref(&board), WAITS).await)
            .contains("larger than Brigade can read")
    );
}

#[tokio::test]
async fn a_reading_is_kept_for_a_quarter_of_an_hour_after_the_last_look_at_it() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    way(&trello, ferry).await;
    let first = read_of(&trello, ferry, &board).await;
    let most = KEPT.checked_sub(Duration::from_secs(1)).unwrap();
    for _ in 0..3 {
        goes_by(&trello, most);
        assert!(trello.reading(ferry, &first.id).is_some());
    }
    goes_by(&trello, KEPT);
    assert!(trello.reading(ferry, &first.id).is_none());

    // Nobody asks again, and it goes all the same.
    way(&trello, ferry).await;
    read_of(&trello, ferry, &board).await;
    tokio::time::pause();
    tokio::time::sleep(most).await;
    assert_eq!(trello.state().readings.len(), 1);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(trello.state().readings.len(), 0);
}

/// Of large boards a team keeps the last two, and the server eight. Small ones are read many at a time, and stay as long as they have no more
/// cards together than that.
#[tokio::test]
async fn how_many_readings_are_kept_goes_by_their_cards() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    way(&trello, ferry).await;
    let one = read_of(&trello, ferry, &board).await;
    let of = |team: &str, nth: usize, cards: usize| {
        let mut source = (*one.source).clone();
        let its = &mut source.boards[0].cards;
        *its = its.iter().cycle().take(cards).cloned().collect();
        Arc::new(Reading {
            id: format!("{team} {nth}"),
            team_ref: team.to_owned(),
            board: board.clone(),
            source: Arc::new(source),
            read_at: one.read_at,
            added: one.added.clone(),
            words: BTreeSet::new(),
        })
    };
    let begins = Instant::now();
    let keeps = |all: &[(&str, usize)]| {
        let mut state = State::default();
        for (nth, (team, cards)) in all.iter().enumerate() {
            let now = begins + Duration::from_millis(u64::try_from(nth).unwrap());
            state.keep(&of(team, nth, *cards), now);
        }
        let mut left: Vec<String> = state.readings.iter().map(|one| one.reading.id.clone()).collect();
        left.sort_unstable();
        left
    };
    assert_eq!(keeps(&[("a", 9000); 3]), ["a 1", "a 2"]);
    assert_eq!(keeps(&[("a", 9000), ("b", 9000), ("a", 9000)]).len(), 3);
    assert_eq!(keeps(&[("a", 9000), ("a", 100), ("a", 100), ("a", 100)]).len(), 4);
    let teams = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].map(|team| (team, 9000));
    let left = keeps(&teams);
    assert_eq!((left.len(), left[0].as_str()), (MOST_KEPT, "c 2"));
    assert_eq!(
        keeps(&[("a", 1); MOST_KEPT_OF_A_TEAM + 1]).len(),
        MOST_KEPT_OF_A_TEAM
    );
}

#[tokio::test]
async fn a_trello_that_does_not_answer_well_is_said_in_words_and_holds_nobody_up() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    let mood = |mood: Mood| at.with(|there| there.mood = mood);
    let trouble = |way: &Value| way["trouble"].as_str().unwrap_or_default().to_owned();

    mood(Mood {
        refuses: true,
        ..Mood::default()
    });
    let refused = way(&trello, ferry).await;
    assert_eq!(
        (trouble(&refused), names(&refused).len()),
        ("refused".to_owned(), 0)
    );
    assert!(
        message(trello.look(ferry, std::slice::from_ref(&board), WAITS).await)
            .contains("does not let Brigade in")
    );

    // One that is lost, and one that is too much, are asked again.
    mood(Mood {
        loses: 1,
        busy: (1, 1),
        ..Mood::default()
    });
    let seen = way(&trello, ferry).await;
    assert_eq!((trouble(&seen), names(&seen)), (String::new(), vec!["Ferry app"]));

    mood(Mood {
        is_down: true,
        ..Mood::default()
    });
    let down = way(&trello, ferry).await;
    assert_eq!(
        (trouble(&down), names(&down)),
        ("down".to_owned(), vec!["Ferry app"]),
        "what was seen stays"
    );
    assert!(
        message(trello.look(ferry, std::slice::from_ref(&board), WAITS).await).contains("does not answer")
    );

    // A slow one is not waited for, and a reading goes on beside whoever asked for it.
    let question = format!("boards/{board}/cards/visible");
    mood(Mood {
        holds: Some(question.clone()),
        ..Mood::default()
    });
    let questions = at.count(&question);
    let looked = trello
        .look(ferry, std::slice::from_ref(&board), Duration::from_millis(100))
        .await
        .unwrap();
    assert!(matches!(looked, Looked::Still(0)));
    mood(Mood::default());
    let reading = read_of(&trello, ferry, &board).await;
    assert_eq!(at.count(&question), questions + 1, "it is not begun twice");
    assert_eq!(reading.source.boards[0].cards.len(), 49);

    // The account was taken off, and nobody has asked for the boards since.
    at.with(|there| there.boards.clear());
    assert!(message(trello.look(ferry, std::slice::from_ref(&board), WAITS).await).contains("does not see"));
    way(&trello, ferry).await;
    assert!(
        trello.reading(ferry, &reading.id).is_none(),
        "nor is what was read of it shown any more"
    );
    assert!(trello.state().coming.is_empty());
}

#[tokio::test]
async fn an_answer_that_is_none_of_trellos_stops_at_its_question() {
    let (at, trello) = started();
    let ferry = asking("ferry", true);
    let board = at.with(|there| {
        let board = there.add("ferry-app", "Ferry app", KIM);
        there.boards.get_mut(&board).unwrap()["lists"] = json!([{"id": 7}]);
        board
    });
    assert_eq!(way(&trello, ferry).await["trouble"], "down");
    at.with(|there| there.boards.get_mut(&board).unwrap()["lists"] = json!([]));
    way(&trello, ferry).await;
    at.with(|there| there.boards.get_mut(&board).unwrap()["labels"] = json!("none"));
    assert!(message(trello.look(ferry, std::slice::from_ref(&board), WAITS).await).contains("cannot read"));
}

#[tokio::test]
async fn the_operator_is_told_what_is_right_and_what_is_not() {
    let at = StandIn::start();
    at.with(|there| there.add("ferry-app", "Ferry app", KIM));
    let said = check::check(setting(&at)).await.unwrap();
    for part in [
        "brigadesync",
        "may only read",
        "does not end",
        "on 1 board that",
        "brigade@ferry.example",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!said.contains("Ferry app"), "{said}");
    at.with(|there| there.writes = true);
    assert!(
        check::check(setting(&at))
            .await
            .unwrap()
            .contains("read and write")
    );
    at.with(|there| there.mood.refuses = true);
    let wrong = check::check(setting(&at)).await.unwrap_err();
    assert!(
        wrong.contains("does not take the key") && !wrong.contains("LEAK"),
        "{wrong}"
    );
    at.with(|there| {
        there.mood = Mood {
            is_down: true,
            ..Mood::default()
        }
    });
    assert!(check::check(setting(&at)).await.unwrap_err().contains("port 443"));
    // The key and the token are in no address but the one that asks what the token may do.
    let asked = at.stand_in.asked();
    assert!(asked.iter().all(|asked| !asked.target().contains(KEY)));
    assert!(
        asked
            .iter()
            .all(|asked| asked.target().contains("/tokens/") || !asked.target().contains(TOKEN))
    );
}
