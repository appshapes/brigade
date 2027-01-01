//! What the made-up tool does otherwise than Trello. What both do the same is held by the tests that run with each of them.

use brigade_connect::source::{NotHere, To, Way, Ways};
use brigade_core::connections::FilesSay;

use super::files::{files_at, names};
use super::*;

/// What the page says of the comments that are not here: why, and how many.
fn comments_left(stands: &Value) -> Vec<(String, u64)> {
    let left = stands["left"].as_array().into_iter().flatten();
    let left = left.map(|one| {
        (
            one["why"].as_str().unwrap().to_owned(),
            one["count"].as_u64().unwrap(),
        )
    });
    left.filter(|(why, _)| why.starts_with("comments_")).collect()
}

/// It says of a comment itself that it stays there, and why, and the page counts it by that. One that came goes again once only some may
/// see it, and stays when its writer's account was closed.
#[tokio::test]
async fn a_comment_stays_there_for_a_reason_of_its_own() {
    let site = Site::<Slate>::at("notes-stay").await;
    site.looks(true).await;
    assert_eq!(comments_left(&site.stands().await), []);
    let (card, seen) = site.there(|there, board| {
        let card = there.numbered(board, 45);
        let seen = ["Painted.", "Primed."].map(|text| there.comment(board, &card, KIM, text));
        (card, seen)
    });
    site.after(1).await;
    assert_eq!(said(&site.item(45).await), ["Painted.", "Primed."]);

    site.there(|there, board| {
        let mut says = site.with.trello.says();
        let closed = there.comment(board, &card, KIM, "By nobody who is there.");
        let some = there.comment(board, &card, KIM, "For some alone.");
        says.stays.insert(closed, NotHere::NoActivePerson);
        says.stays.insert(some, NotHere::ForSome);
        says.stays.insert(seen[0].clone(), NotHere::NoActivePerson);
        says.stays.insert(seen[1].clone(), NotHere::ForSome);
    });
    site.after(1).await;
    site.after(61).await;
    assert_eq!(said(&site.item(45).await), ["Painted.", ""]);
    let board = site.asks(Question::Board).await.to_string() + &site.item(45).await.to_string();
    assert!(!board.contains("For some alone.") && !board.contains("By nobody"));
    let told = comments_left(&site.stands().await);
    let of = |why: &str| { told.iter() }.find(|(is, _)| is == why).map(|(_, count)| *count);
    assert_eq!(
        (of("comments_no_person"), of("comments_for_some")),
        (Some(1), Some(2)),
        "{told:?}"
    );

    // At rest it writes nothing.
    let before = site.cursor().await;
    site.after(1).await;
    site.after(61).await;
    assert_eq!(site.cursor().await, before);
}

/// The same of files.
#[tokio::test]
async fn a_file_stays_there_for_a_reason_of_its_own() {
    let site = files_at::<Slate>("files-stay", 10_000_000).await;
    site.attaches(41, KIM, "tides.txt", b"high at noon");
    let closed = site.attaches(41, KIM, "old.txt", b"low at six");
    let some = site.attaches(41, KIM, "secret.txt", b"under the mat");
    {
        let mut says = site.with.trello.says();
        says.stays.insert(closed, NotHere::NoActivePerson);
        says.stays.insert(some.clone(), NotHere::ForSome);
    }
    site.after(1).await;
    site.says(FilesSay::Come(true)).await;
    assert_eq!(names(&site.item(41).await), ["tides.txt"]);
    let stands = site.stands().await;
    let items = stands["files"]["items"].as_array().unwrap();
    let [one] = &items[..] else { panic!("{stands}") };
    let whys = one["stay"].as_array().unwrap().iter();
    let mut whys: Vec<_> = whys
        .map(|one| (one["why"].as_str().unwrap(), one["count"].as_u64().unwrap()))
        .collect();
    whys.sort_unstable();
    assert_eq!(whys, [("for_some", 1), ("no_person", 1)], "{stands}");
    let all = stands.to_string() + &site.item(41).await.to_string();
    assert!(!all.contains("secret.txt"), "{all}");

    // Everybody may see it from now on.
    site.with.trello.says().stays.remove(&some);
    site.there(|there, board| {
        let card = there.numbered(board, 41);
        there.set(board, &card, KIM, "name", json!("Another title"));
    });
    site.after(1).await;
    site.after(61).await;
    let item = site.item(41).await;
    let mut here = names(&item);
    here.sort_unstable();
    assert_eq!(here, ["secret.txt", "tides.txt"]);
}

/// A card goes by a way that is open to it there, and by no other. Where there is none it stays and says so, and goes by itself once there
/// is.
#[tokio::test]
async fn a_card_goes_by_a_way_that_is_open() {
    let site = Site::<Slate>::at("ways").await;
    site.looks(true).await;
    site.writes_back().await;
    let (card, list) =
        site.there(|there, board| (there.numbered(board, 41), there.list_named(board, "Next up")));
    let way = |id: &str, to: &str| Way {
        id: id.to_owned(),
        to: To::List(to.to_owned()),
        wants: Vec::new(),
    };
    let opens = |ways: Vec<Way>| {
        let mut says = site.with.trello.says();
        says.ways.insert(card.clone(), Ways::These(ways));
    };
    let touches =
        || site.there(|there, board| there.set(board, &card, KIM, "due", json!("2027-01-04T12:00:00.000Z")));
    opens(Vec::new());
    touches();
    site.after(1).await;
    let was = site.card(&card)["idList"].clone();
    let item = site.item(41).await;
    site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
        .await;
    site.acts(json!({"do": "comment", "id": item["id"], "text": "It waits for its way."}))
        .await;
    site.looks(false).await;
    assert_eq!(site.card(&card)["idList"], was);
    assert_eq!(site.own_notes(&card).len(), 1, "the rest goes");
    assert_eq!(
        site.stands().await["stays"],
        json!([{"number": 41, "why": "no_way", "from": "In progress", "to": "Next up", "field": "list"}])
    );

    opens(vec![way("21", "another list"), way("31", &list)]);
    touches();
    site.after(1).await;
    site.looks(false).await;
    assert_eq!(site.card(&card)["idList"], json!(list));
    assert_eq!(site.with.trello.says().sent, [(card.clone(), "31".to_owned())]);
    let (stands, item) = (site.stands().await, site.item(41).await);
    assert_eq!((&stands["stays"], &item["list"]), (&Value::Null, &json!("todo")));
}

/// A tool gives no way also where the account may move nothing. Then the board says what Brigade may do, and no card says that it has no way.
#[tokio::test]
async fn no_way_at_all_can_be_a_right_that_is_missing() {
    let site = Site::<Slate>::at("ways-barred").await;
    site.looks(true).await;
    site.writes_back().await;
    let card = site.there(|there, board| {
        there.writes = false;
        there.numbered(board, 41)
    });
    site.with.trello.says().ways.insert(card, Ways::These(Vec::new()));
    let item = site.item(41).await;
    site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
        .await;
    site.looks(false).await;
    let stands = site.stands().await;
    assert_eq!(
        (&stands["writes"]["bar"], &stands["stays"]),
        (&json!("key_only_reads"), &Value::Null)
    );
    assert_eq!(site.written().len(), 0);

    // With the right the card says it, because then it is so.
    site.there(|there, _| there.writes = true);
    site.after(61).await;
    site.after(1).await;
    let stands = site.stands().await;
    assert_eq!(stands["writes"]["bar"], Value::Null);
    assert_eq!(
        stands["stays"],
        json!([{"number": 41, "why": "no_way", "from": "In progress", "to": "Next up", "field": "list"}])
    );
}

/// Where the tool does not say whether the account may move anything, no card says that it has no way. It is asked again.
#[tokio::test]
async fn a_right_that_was_not_told_is_said_of_no_card() {
    let site = Site::<Slate>::at("ways-right-untold").await;
    site.looks(true).await;
    site.writes_back().await;
    let card = site.there(|there, board| {
        there.mood.fails = Some("permissions,dateExpires".to_owned());
        there.numbered(board, 41)
    });
    site.with.trello.says().ways.insert(card, Ways::These(Vec::new()));
    let item = site.item(41).await;
    site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
        .await;
    site.looks(false).await;
    assert_eq!(site.stands().await["stays"], Value::Null);
    site.there(|there, _| there.mood.fails = None);
    site.after(61).await;
    let stands = site.stands().await;
    assert_eq!(
        stands["stays"],
        json!([{"number": 41, "why": "no_way", "from": "In progress", "to": "Next up", "field": "list"}])
    );
}

/// Where the tool does not say where a card can go, nothing is said of it, and it is asked again though nobody changed anything.
#[tokio::test]
async fn a_card_whose_ways_were_not_told_is_asked_about_again() {
    let site = Site::<Slate>::at("ways-untold").await;
    site.looks(true).await;
    site.writes_back().await;
    let card = site.there(|there, board| there.numbered(board, 41));
    site.with.trello.says().ways.insert(card.clone(), Ways::Unknown);
    let item = site.item(41).await;
    site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
        .await;
    site.looks(false).await;
    let stands = site.stands().await;
    assert_eq!((&stands["stays"], site.written().len()), (&Value::Null, 0));
    site.with.trello.says().ways.remove(&card);
    site.after(61).await;
    let list = site.there(|there, board| there.list_named(board, "Next up"));
    assert_eq!(site.card(&card)["idList"], json!(list));
}

/// A card whose answer was lost is found by the mark that it was asked for with, whoever did what there meanwhile.
#[tokio::test]
async fn a_lost_card_is_found_by_its_mark() {
    let mut site = Site::<Slate>::has_new_work("mark").await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    let item = site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    // One of the same title, in the same list, by the same account.
    let other = site.there(|there, board| {
        let list = there.list_named(board, "Next up");
        there.make(board, &list, crate::gateway::trello::ACCOUNT, "Paint the gate")
    });
    site.starts_again();
    site.after(1).await;
    let then = site.now_of(&item).await;
    let mark = site.with.trello.says().marks[0].clone();
    let card = &then["elsewhere"]["id"];
    assert_ne!(*card, json!(other));
    assert_eq!(site.card(card.as_str().unwrap())["mark"], json!(mark));
    assert!(site.with.trello.says().looked_for.contains(&mark));
    assert_eq!((site.asked_for(), site.at.count("/members/me/actions")), (1, 0));
}

/// What goes to one card reads that one alone, so the next search asks from where the last one was complete, and not from there on.
#[tokio::test]
async fn a_look_at_one_card_moves_no_search_on() {
    let site = Site::<Slate>::at("until-card").await;
    site.looks(true).await;
    site.writes_back().await;
    let item = site.item(41).await;
    site.acts(json!({"do": "move", "id": item["id"], "list": "todo"}))
        .await;
    site.looks(false).await;
    let asked = site.with.trello.says().since.last().copied();
    site.after(1).await;
    let since = site.with.trello.says().since.clone();
    assert!(since.len() > 2, "{since:?}");
    assert_eq!(since.last().copied(), asked, "{since:?}");
}

/// Its search is some minutes behind and it says so: the next look asks from where that was complete. It calls for no board.
#[tokio::test]
async fn a_look_goes_on_from_where_the_last_was_complete() {
    let site = Site::<Slate>::at("until").await;
    for _ in 0..3 {
        site.looks(true).await;
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            there.comment(board, &card, KIM, "Seen.");
        });
        site.goes_by(Duration::from_secs(60));
        goes_by(&site.with.trello.trello, Duration::from_secs(60));
    }
    site.looks(true).await;
    let since = site.with.trello.says().since.clone();
    let at = instant(now()).seconds;
    assert!(since.len() > 2, "{since:?}");
    for one in &since[1..] {
        assert!((5 * 60..8 * 60).contains(&(at - one.seconds)), "{at}: {since:?}");
    }
    assert_eq!(
        said(&site.item(41).await)
            .iter()
            .filter(|text| **text == "Seen.")
            .count(),
        3
    );
    assert_eq!(site.there(|there, _| there.calls.len()), 0);
}
