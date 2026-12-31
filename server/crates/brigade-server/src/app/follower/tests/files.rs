//! The files that hang on the cards of a board that is followed.

use brigade_core::access::Act;
use brigade_core::connections::{FILES_COME_AFTER, FilesCome, FilesSay};
use brigade_core::trials::{FILES, For};

use super::super::files::{AtItem, Full, Why};
use super::*;
use crate::engine::AppAsk;
use crate::store::{Most, Setting, Store};

/// A picture: its first bytes, and so many more.
fn picture(more: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x02\x58\x00\x00\x01\x90".to_vec();
    bytes.resize(bytes.len() + more, 7);
    bytes
}

/// A board that is here, on a server that keeps files, for a team that has them on.
async fn with_files(name: &str, team: u64) -> Site {
    let mut site = Site::new(name).await;
    let most = Most {
        file: 1_000_000,
        team,
        ..Most::DEFAULT
    };
    let store = Store::open(&site.rig.data, &Setting { folder: None, most }).unwrap();
    site.with.store = Some(Arc::new(store));
    let act = Act::Trial(
        site.rig.team_ref.clone(),
        FILES.name.to_owned(),
        Some(For::Everybody),
    );
    let browser = Some(DANA.to_owned());
    site.engine().app(AppAsk::Act { browser, act }).await.unwrap();
    site
}

impl Site {
    async fn says(&self, says: FilesSay) {
        self.owner(|browser, team, tool, board| ConnectionAsk::Files(browser, team, tool, board, says))
            .await;
        self.looks(true).await;
    }

    fn files(&self) -> Stand {
        let stands = self.follower.stand(&self.rig.team_ref);
        stands[&self.board].files.clone().unwrap()
    }

    fn attaches(&self, number: i64, by: &str, name: &str, bytes: &[u8]) -> String {
        self.there(|there, board| {
            let card = there.numbered(board, number);
            there.attach((board, &card), by, (name, bytes), None)
        })
    }

    fn takes_off(&self, number: i64, by: &str, id: &str) {
        self.there(|there, board| {
            let card = there.numbered(board, number);
            there.hangs((board, &card), by, false, json!({"id": id}));
        });
    }

    fn fetched(&self) -> usize {
        self.at.count("/attachments/")
    }
}

fn names(item: &Value) -> Vec<&str> {
    let all = item["files"].as_array().into_iter().flatten();
    all.map(|file| file["name"].as_str().unwrap()).collect()
}

/// Nothing comes of a board that was here before files could, until an owner saw that they will or says so. Then all come, each under
/// the name of whoever attached it, and none is news; what is attached later comes within the minute and is.
#[tokio::test]
async fn files_come_once_an_owner_says_so() {
    let site = with_files("files", 10_000_000).await;
    let (large, small) = (picture(400_000), picture(2_000));
    site.there(|there, board| {
        let card = there.numbered(board, 41);
        there.attach((board, &card), KIM, ("quay 3.png", &large), Some(&small))
    });
    site.attaches(12, THEIR_DANA, "tides.txt", b"high at noon");
    site.after(1).await;
    let files = site.files();
    let bytes = large.len() as u64 + 12;
    assert_eq!((files.files, files.cards, files.bytes, files.here), (2, 2, bytes, (0, 0)));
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
        (&json!(large.len()), &json!(true), &json!(600), &json!("Kim Ortiz, on Trello"))
    );
    assert_eq!(item["elsewhere"].get("files"), None, "none is there alone: {item}");
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(last["theirs"]["old"], json!(true), "{last}");
    let store = site.with.store.as_ref().unwrap();
    let opened = |is_small| store.give(&site.rig.team_ref, file["id"].as_str().unwrap(), is_small);
    assert_eq!(opened(false).unwrap().size, large.len() as u64);
    assert_eq!(opened(true).unwrap().size, small.len() as u64);
    assert_eq!(names(&site.item(12).await), ["tides.txt"]);
    let files = site.files();
    assert_eq!((files.files, files.here, files.items), (2, (2, bytes), BTreeMap::new()));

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
    assert_eq!((&last["theirs"]["by"], last["theirs"].get("old")), (&json!(KIM), None));

    // Taken off there it is taken off here, by whoever did it.
    site.takes_off(12, THEIR_DANA, &id);
    site.after(1).await;
    let item = site.item(12).await;
    assert_eq!(names(&item), ["tides.txt"]);
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(last["theirs"]["by"], json!(THEIR_DANA), "{last}");
}

/// Off means that nothing of files follows any more, also not that one was taken off there. On again, what is missing comes, but for
/// what was removed here.
#[tokio::test]
async fn off_nothing_follows_and_what_was_removed_here_stays_removed() {
    let site = with_files("files-off", 10_000_000).await;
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
    assert_eq!(told, json!([{"number": 38, "stay": [{"why": "too_large", "count": 1, "files": named}]}]));

    site.says(FilesSay::Come(true)).await;
    assert_eq!(names(&site.item(12).await), ["small.txt"], "the card that changed last is first");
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
    let store = Store::open(&site.rig.data, &Setting { folder: None, most }).unwrap();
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

/// While more are to come than there is room for, a day that went by brings none: an owner has to say so.
#[tokio::test]
async fn a_day_brings_only_what_there_is_room_for() {
    let site = with_files("files-day", 10_000_000).await;
    site.attaches(41, KIM, "a.txt", b"one");
    site.after(1).await;
    let work = site.engine().here().await.unwrap().remove(0);
    let seen = |ago: i64| {
        let mut work = work.clone();
        work.followed.files = FilesCome::Seen(now().plus_seconds(-ago));
        work
    };
    let to_do = brigade_connect::attached::ToDo {
        come: vec![(String::new(), 41, brigade_connect::source::Attached {
            id: String::new(),
            name: String::new(),
            is: brigade_connect::source::Kept::There {
                size: 100,
                is_harmful: false,
                smaller: Vec::new(),
            },
            by: String::new(),
            at: Moment::default(),
        })],
        ..Default::default()
    };
    let begun = |ago, room| super::super::files::begun(&seen(ago), &to_do, room).is_some();
    assert!(!begun(FILES_COME_AFTER - 60, 100));
    assert!(begun(FILES_COME_AFTER, 100));
    assert!(!begun(FILES_COME_AFTER, 99));
}
