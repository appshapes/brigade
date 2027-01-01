//! The files that hang on the cards of a board that is followed.

use brigade_board::elsewhere::tool_name;
use brigade_core::access::Act;
use brigade_core::connections::{FILES_COME_AFTER, FilesCome, FilesSay};
use brigade_core::trials::{FILES, For};

use super::super::files::{AtItem, Full, Why};
use super::*;
use crate::engine::AppAsk;
use crate::store::{Most, Setting, Store};

/// A picture: its first bytes, and so many more.
pub(super) fn picture(more: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x02\x58\x00\x00\x01\x90".to_vec();
    bytes.resize(bytes.len() + more, 7);
    bytes
}

/// A board that is here, on a server that keeps files, for a team that has them on.
pub(super) async fn with_files(name: &str, team: u64) -> Site {
    files_at(name, team).await
}

pub(super) async fn files_at<T: AtTool>(name: &str, team: u64) -> Site<T> {
    let mut site = Site::<T>::at(name).await;
    site.with.store = Some(store_of(&site.rig, team));
    site.turns_files(true).await;
    site
}

/// A store for files of at most 1 MB, and of so many bytes for a team.
pub(super) fn store_of(rig: &Rig, team: u64) -> Arc<Store> {
    let most = Most {
        file: 1_000_000,
        team,
        ..Most::DEFAULT
    };
    let at = crate::store::At::Data;
    Arc::new(Store::open(&rig.data, &Setting { at, most }).unwrap())
}

at_both!(
    files_come_once_an_owner_says_so,
    off_nothing_follows_and_what_was_removed_here_stays_removed,
    what_is_refused_alone_holds_up_no_other,
);

impl<T: AtTool> Site<T> {
    /// Dana turns the files on for the team, or off.
    pub(super) async fn turns_files(&self, is_on: bool) {
        let (team, name) = (self.rig.team_ref.clone(), FILES.name.to_owned());
        let act = Act::Trial(team, name, is_on.then_some(For::Everybody), BTreeSet::new());
        let browser = Some(DANA.to_owned());
        self.engine().app(AppAsk::Act { browser, act }).await.unwrap();
    }

    pub(super) async fn says(&self, says: FilesSay) {
        self.owner(|browser, team, tool, board| ConnectionAsk::Files(browser, team, tool, board, says))
            .await;
        self.looks(true).await;
    }

    fn files(&self) -> Stand {
        let stands = self.follower.stand(&self.rig.team_ref, None);
        stands[&self.board].files.clone().unwrap()
    }

    pub(super) fn attaches(&self, number: i64, by: &str, name: &str, bytes: &[u8]) -> String {
        self.there(|there, board| {
            let card = there.numbered(board, number);
            there.attach((board, &card), by, (name, bytes), None)
        })
    }

    pub(super) fn takes_off(&self, number: i64, by: &str, id: &str) {
        self.there(|there, board| {
            let card = there.numbered(board, number);
            there.hangs((board, &card), by, false, json!({"id": id}));
        });
    }

    fn fetched(&self) -> usize {
        self.at.count("/attachments/")
    }
}

pub(super) fn names(item: &Value) -> Vec<&str> {
    let all = item["files"].as_array().into_iter().flatten();
    all.map(|file| file["name"].as_str().unwrap()).collect()
}

/// Nothing comes of a board that was here before files could, until an owner saw that they will or says so. Then all come, each under
/// the name of whoever attached it, and none is news; what is attached later comes within the minute and is.
async fn files_come_once_an_owner_says_so<T: AtTool>() {
    let site = files_at::<T>("files", 10_000_000).await;
    let (large, small) = (picture(400_000), picture(2_000));
    site.there(|there, board| {
        let card = there.numbered(board, 41);
        there.attach((board, &card), KIM, ("quay 3.png", &large), Some(&small))
    });
    site.attaches(12, THEIR_DANA, "tides.txt", b"high at noon");
    site.after(1).await;
    let files = site.files();
    let bytes = large.len() as u64 + 12;
    assert_eq!(
        (files.files, files.cards, files.bytes, files.here),
        (2, 2, bytes, (0, 0))
    );
    assert_eq!((files.room, &files.items), (9_000_000, &BTreeMap::new()));
    let told = site.stands().await["files"].clone();
    let is = json!({"is": "unsaid", "files": 2, "cards": 2, "bytes": bytes, "here": 0, "here_bytes": 0,
        "room": 9_000_000, "most": 1_000_000});
    assert_eq!(told, is);
    assert_eq!(names(&site.item(41).await), [""; 0]);
    site.says(FilesSay::Seen).await;
    site.after(60).await;
    assert_eq!(site.fetched(), 0, "the day is not over");

    site.says(FilesSay::Come(true)).await;
    let item = site.item(41).await;
    let file = &item["files"][0];
    assert_eq!(names(&item), ["quay 3.png"]);
    assert_eq!(
        (&file["size"], &file["small"], &file["wide"], &file["by"]),
        (
            &json!(large.len()),
            &json!(true),
            &json!(600),
            &json!(format!("Kim Ortiz, on {}", tool_name(T::TOOL.key)))
        )
    );
    assert_eq!(
        item["elsewhere"].get("files"),
        None,
        "none is there alone: {item}"
    );
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(last["theirs"]["old"], json!(true), "{last}");
    let store = site.with.store.as_ref().unwrap();
    let opened = |is_small| store.give(&site.rig.team_ref, file["id"].as_str().unwrap(), is_small);
    assert_eq!(opened(false).unwrap().size, large.len() as u64);
    assert_eq!(opened(true).unwrap().size, small.len() as u64);
    assert_eq!(names(&site.item(12).await), ["tides.txt"]);
    let files = site.files();
    assert_eq!(
        (files.files, files.here, files.items),
        (2, (2, bytes), BTreeMap::new())
    );

    // At rest nothing is fetched and nothing is written.
    let (fetched, cursor) = (site.fetched(), site.cursor().await);
    site.after(1).await;
    site.after(61).await;
    assert_eq!((site.fetched(), site.cursor().await), (fetched, cursor));

    let id = site.attaches(12, KIM, "menu.txt", b"soup");
    site.after(1).await;
    let item = site.item(12).await;
    assert_eq!(names(&item), ["tides.txt", "menu.txt"]);
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&last["theirs"]["by"], last["theirs"].get("old")),
        (&json!(KIM), None)
    );

    // Taken off there it is taken off here, by whoever did it, and not by whoever attached something else since.
    site.takes_off(12, THEIR_DANA, &id);
    site.there(|there, board| {
        let card = there.numbered(board, 12);
        let link = json!({"id": there.id(), "name": "", "url": "https://example.com/tides", "isUpload": false, "idMember": KIM});
        there.hangs((board, &card), KIM, true, link);
    });
    site.after(1).await;
    let item = site.item(12).await;
    assert_eq!(names(&item), ["tides.txt"]);
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(last["theirs"]["by"], json!(THEIR_DANA), "{last}");
}

/// Off means that nothing of files follows any more, also not that one was taken off there. On again, what is missing comes, but for
/// what was removed here.
async fn off_nothing_follows_and_what_was_removed_here_stays_removed<T: AtTool>() {
    let site = files_at::<T>("files-off", 10_000_000).await;
    let first = site.attaches(41, KIM, "a.txt", b"one");
    site.attaches(41, KIM, "b.txt", b"two");
    site.after(1).await;
    site.says(FilesSay::Come(true)).await;
    let item = site.item(41).await;
    assert_eq!(names(&item), ["a.txt", "b.txt"]);
    let second = item["files"][1]["id"].clone();
    site.acts(json!({"do": "files", "id": item["id"], "remove": [second]}))
        .await;
    site.after(61).await;
    assert_eq!(names(&site.item(41).await), ["a.txt"]);

    site.says(FilesSay::Come(false)).await;
    site.takes_off(41, KIM, &first);
    site.attaches(41, KIM, "c.txt", b"three");
    site.after(1).await;
    assert_eq!(names(&site.item(41).await), ["a.txt"]);
    let files = site.files();
    assert_eq!((files.files, files.here.0, files.items), (1, 0, BTreeMap::new()));

    site.says(FilesSay::Come(true)).await;
    assert_eq!(names(&site.item(41).await), ["c.txt"]);
}

/// What there is no room for waits and says so, the rest comes, and it comes by itself once there is room.
#[tokio::test]
async fn what_has_no_room_waits() {
    let mut site = with_files("files-full", 1_000).await;
    site.attaches(41, KIM, "large.txt", &[b'a'; 900]);
    let taken = site.attaches(12, KIM, "small.txt", &[b'b'; 300]);
    site.attaches(38, KIM, "film.mov", &[b'c'; 1_000_001]);
    site.after(1).await;
    let files = site.files();
    assert_eq!((files.files, files.bytes, files.room), (2, 1200, 900));
    assert_eq!(files.items[&38].stay[0].why, Why::TooLarge);
    let told = site.stands().await["files"]["items"].clone();
    let named = json!([{"name": "film.mov", "size": 1_000_001}]);
    assert_eq!(
        told,
        json!([{"number": 38, "stay": [{"why": "too_large", "count": 1, "files": named}]}])
    );

    site.says(FilesSay::Come(true)).await;
    assert_eq!(
        names(&site.item(12).await),
        ["small.txt"],
        "the card that changed last is first"
    );
    let files = site.files();
    assert_eq!((files.here, files.full), ((1, 300), Some(Full::Team)));
    assert_eq!(files.items[&41].stay[0].why, Why::TeamFull);

    site.with.store = None;
    let most = Most {
        file: 1_000_000,
        team: 2_000,
        ..Most::DEFAULT
    };
    site.follower.its.lock().unwrap().clear();
    let store = Store::open(
        &site.rig.data,
        &Setting {
            at: crate::store::At::Data,
            most,
        },
    )
    .unwrap();
    site.with.store = Some(Arc::new(store));
    site.after(0).await;
    assert_eq!(names(&site.item(41).await), ["large.txt"]);
    let _ = taken;
}

/// One that Trello does not give keeps none of the others, is asked for again later, and says so meanwhile.
#[tokio::test]
async fn what_is_not_given_is_asked_for_again() {
    let site = with_files("files-late", 10_000_000).await;
    let lost = site.attaches(41, KIM, "lost.txt", b"one");
    site.attaches(12, KIM, "there.txt", b"two");
    let bytes = site.there(|there, _| there.bytes.remove(&lost).unwrap());
    site.after(1).await;
    site.says(FilesSay::Come(true)).await;
    assert_eq!(names(&site.item(12).await), ["there.txt"]);
    let files = site.files();
    assert_eq!((files.files, files.here.0), (2, 1));
    assert_eq!(files.items[&41].stay[0].why, Why::NotGiven);

    site.there(|there, _| there.bytes.insert(lost, bytes));
    site.after(2).await;
    assert_eq!(names(&site.item(41).await), ["lost.txt"]);
    assert_eq!(site.files().items, BTreeMap::<i64, AtItem>::new());
}

/// One that Trello lets nobody have is one file's trouble: the others come.
async fn what_is_refused_alone_holds_up_no_other<T: AtTool>() {
    let site = files_at::<T>("files-refused", 10_000_000).await;
    site.attaches(12, KIM, "there.txt", b"two");
    let refused = site.attaches(41, KIM, "refused.txt", b"one");
    site.there(|there, _| there.mood.withheld.push(refused));
    site.after(1).await;
    site.says(FilesSay::Come(true)).await;
    assert_eq!(names(&site.item(12).await), ["there.txt"]);
    assert_eq!(site.files().items[&41].stay[0].why, Why::NotGiven);
}

/// A link on a card says to a page which work item it leads to, where its card is here too.
#[tokio::test]
async fn a_link_to_a_card_that_is_here_names_its_work_item() {
    let site = with_files("files-links", 10_000_000).await;
    let to = site.item(12).await;
    let page = to["elsewhere"]["link"].as_str().unwrap();
    for link in [&format!("{page}/12-its-title"), "https://harbour.example/map"] {
        site.there(|there, board| {
            let card = there.numbered(board, 41);
            let one =
                json!({"id": there.id(), "name": link, "url": link, "idMember": KIM, "isUpload": false});
            there.hangs((board, &card), KIM, true, one);
        });
    }
    site.after(1).await;
    let links = site.item(41).await["elsewhere"]["links"].clone();
    let is = json!({"id": to["id"], "number": 12, "title": to["title"]});
    assert_eq!((&links[0]["to"], &links[1]["to"]), (&is, &Value::Null), "{links}");
}

/// Those that were refused before are asked for after those that nobody asked for yet, however many they are.
#[tokio::test]
async fn what_was_refused_waits_behind_what_is_new() {
    let site = with_files("files-refused-first", 10_000_000).await;
    let refused: Vec<_> = (1..=4)
        .map(|nth| site.attaches(41, KIM, &format!("refused-{nth}.txt"), &[nth]))
        .collect();
    site.there(|there, _| there.mood.withheld.extend(refused));
    site.attaches(41, KIM, "good.txt", b"good");
    site.after(1).await;
    site.says(FilesSay::Come(true)).await;
    // The second round has the two that the first left out, and the third the good one, before any that was refused.
    for round in 1..=2 {
        assert_eq!(names(&site.item(41).await), [""; 0], "{round}");
        site.after(1).await;
    }
    assert_eq!(names(&site.item(41).await), ["good.txt"]);
}

/// An owner who says no while a file is on its way is obeyed.
#[tokio::test]
async fn a_file_on_its_way_does_not_come_after_a_no() {
    let site = with_files("files-no", 10_000_000).await;
    site.attaches(41, KIM, "a.txt", b"one");
    site.after(1).await;
    site.there(|there, _| there.mood.holds_files = true);
    let says_no = async {
        until(|| site.fetched() > 0).await;
        site.owner(|browser, team, tool, board| {
            ConnectionAsk::Files(browser, team, tool, board, FilesSay::Come(false))
        })
        .await;
        site.there(|there, _| there.mood.holds_files = false);
    };
    tokio::join!(site.says(FilesSay::Come(true)), says_no);
    assert_eq!(names(&site.item(41).await), [""; 0]);
}

/// While more are to come than there is room for, a day that went by brings none, also where some are here: an owner has to say so.
#[test]
fn a_day_brings_only_what_there_is_room_for() {
    let one = |id: &str| brigade_connect::source::Attached {
        id: id.to_owned(),
        name: String::new(),
        is: brigade_connect::source::Kept::There {
            size: Some(50),
            is_harmful: false,
        },
        by: String::new(),
        at: Moment::default(),
        is_own: false,
    };
    let to_do = brigade_connect::attached::ToDo {
        come: vec![(String::new(), 41, one("a")), (String::new(), 41, one("b"))],
        here: (3, 30),
        ..Default::default()
    };
    let seen = |ago: i64| FilesCome::Seen(now().plus_seconds(-ago));
    let none = BTreeMap::new();
    let come = |said, room, tried: &BTreeMap<String, Tried>| {
        super::super::files::come_now(&said, &to_do, room, tried)
    };
    assert!(!come(seen(FILES_COME_AFTER - 60), 100, &none));
    assert!(come(seen(FILES_COME_AFTER), 100, &none));
    assert!(!come(seen(FILES_COME_AFTER), 99, &none));
    // One that is asked for no more needs no room. It takes a day and many tries: the time alone goes by while a board is paused.
    let since = |ago| Moment {
        seconds: instant(now()).seconds - ago,
        nanos: 0,
    };
    let tried = |ago, times| {
        BTreeMap::from([(
            "a".to_owned(),
            Tried {
                first: since(ago),
                times,
            },
        )])
    };
    assert!(come(seen(FILES_COME_AFTER), 50, &tried(86_400, 12)));
    assert!(!come(seen(FILES_COME_AFTER), 50, &tried(86_400, 1)));
    assert!(!come(seen(FILES_COME_AFTER), 50, &tried(3_600, 12)));
}

/// Two boards that each have room alone can be too many together. Each is told what the other wants, until an owner speaks for one.
#[tokio::test]
async fn two_boards_share_the_room() {
    let mut site = with_files("files-two", 1_000).await;
    let first = site.board.clone();
    site.attaches(41, KIM, "a.txt", &[b'a'; 600]);
    let (other, list) = and_another(&site).await;
    site.there(|there, _| {
        let card = there.make(&other, &list, KIM, "The slip");
        there.attach((&other, &card), KIM, ("b.txt", &[b'b'; 500]), None);
    });
    site.after(1).await;
    site.after(1).await;
    let of = |site: &Site, board: &str| {
        let stands = site.follower.stand(&site.rig.team_ref, None);
        let files = stands[board].files.clone().unwrap();
        (files.room, files.wanted, files.here.1)
    };
    // A tenth of the thousand is the team's own.
    assert_eq!(
        (of(&site, &first), of(&site, &other)),
        ((900, 500, 0), (900, 600, 0))
    );
    let told = site.followed().await["boards"].clone();
    let wanted: BTreeSet<i64> = { told.as_array().unwrap().iter() }
        .map(|board| board["files"]["wanted"].as_i64().unwrap())
        .collect();
    assert_eq!(wanted, BTreeSet::from([500, 600]));

    site.says(FilesSay::Come(true)).await;
    assert_eq!(
        (of(&site, &first), of(&site, &other)),
        ((300, 500, 600), (300, 0, 0))
    );

    // Neither one that is paused nor one whose files an owner had stay there wants any.
    site.board.clone_from(&other);
    for (is_paused, wanted) in [(true, 0), (false, 500)] {
        site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is_paused))
            .await;
        site.looks(true).await;
        assert_eq!(of(&site, &first).1, wanted, "{is_paused}");
    }
    site.says(FilesSay::Come(false)).await;
    assert_eq!(of(&site, &first), (300, 0, 600));
}

/// After a start the first board that is read does not know yet what the others want: nothing of it comes before that is known.
#[tokio::test]
async fn a_board_that_nobody_spoke_for_waits_until_the_others_are_read() {
    let site = with_files("files-unread", 10_000_000).await;
    site.attaches(41, KIM, "a.txt", b"one");
    let (other, _) = and_another(&site).await;
    site.after(1).await;
    let work = |board: &str| {
        let board = board.to_owned();
        let all = site.engine().here();
        async move {
            { all.await.unwrap().into_iter() }
                .find(|one| one.board == board)
                .unwrap()
        }
    };
    let store = site.with.store.clone().unwrap();
    let day = |mut work: AtWork| {
        work.followed.files = FilesCome::Seen(now().plus_seconds(-FILES_COME_AFTER - 1));
        work
    };
    let its = day(work(&site.board).await);
    site.follower
        .its
        .lock()
        .unwrap()
        .remove(&(its.team_ref.clone(), other.clone()));
    assert!(
        site.follower
            .plans(&site.with, &its, &store)
            .await
            .is_ok_and(|plan| !plan.comes)
    );
    site.after(1).await;
    assert!(
        site.follower
            .plans(&site.with, &its, &store)
            .await
            .is_ok_and(|plan| plan.comes)
    );
}
