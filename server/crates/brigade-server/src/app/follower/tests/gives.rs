//! The files that somebody adds here, on the cards of a board there that they go to.

use brigade_core::access::Act;
use brigade_core::connections::FilesSay;
use brigade_core::trials::{For, TRELLO as ITS_SWITCH};

use super::files::{files_at, names, picture, with_files};
use super::*;
use crate::app::follower::gives::AtItem;
use crate::engine::AppAsk;
use crate::gateway::trello::ACCOUNT;
use crate::store::{Came, Piece, Sender};

/// A board that files go to by its owner's yes.
async fn that_gives(name: &str) -> Site {
    gives_at(name).await
}

async fn gives_at<T: AtTool>(name: &str) -> Site<T> {
    let site = files_at::<T>(name, 10_000_000).await;
    site.there(|there, board| {
        there.writes = true;
        // The example says of a card how many files it has, and not which.
        for number in [12, 41] {
            let card = there.numbered(board, number);
            there.set(board, &card, KIM, "badges", json!({"attachments": 0}));
        }
    });
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (true, true), None)
    })
    .await;
    in_the_next_second().await;
    site.looks(true).await;
    site
}

at_both!(
    a_file_goes_onto_its_card_once,
    an_answer_that_is_lost_sends_nothing_twice,
    what_is_removed_here_goes_off_the_card,
    one_of_ours_that_is_taken_off_there_goes_here_too,
    a_text_waits_for_the_file_that_it_shows,
    a_new_card_takes_the_files_along,
    one_that_is_known_while_its_board_waits_takes_them_along,
    what_was_not_taken_goes_once_somebody_changes_its_card,
    what_waited_while_it_was_off_never_goes,
);

/// Somebody sends a file to the server. The answer is its id here.
pub(super) fn sent_to(store: &Store, team_ref: &str, name: &str, bytes: &[u8]) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let upload = format!("{name} {}", NEXT.fetch_add(1, Ordering::Relaxed));
    let piece = Piece {
        team_ref,
        by: Sender::Server,
        upload: &upload,
        named: None,
        is_small: false,
        size: bytes.len() as u64,
        at: 0,
        bytes,
    };
    let Came::Whole(is) = store.take(&piece, now()).unwrap() else {
        panic!("{name} came in part");
    };
    is.id
}

impl<T: AtTool> Site<T> {
    /// Dana does something with a file that they sent before. The answer is its id here.
    async fn files_act(&self, act: Value) {
        let act = serde_json::from_value(act).unwrap();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = format!(
            "7f1d2c3b-4a59-4687-9786-{:012x}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let of = (self.rig.team_ref.as_str(), id.as_str());
        let act = (act, self.with.store.as_ref());
        let acted = self.rig.folds.act(self.engine(), Some(DANA.to_owned()), of, act);
        acted.await.unwrap();
    }

    fn sends(&self, name: &str, bytes: &[u8]) -> String {
        sent_to(self.with.store.as_ref().unwrap(), &self.rig.team_ref, name, bytes)
    }

    async fn adds_a_file(&self, number: i64, name: &str, bytes: &[u8]) -> String {
        let id = self.sends(name, bytes);
        let item = self.item(number).await["id"].clone();
        self.files_act(json!({"do": "files", "id": item, "add": [{"id": id, "name": name}]}))
            .await;
        id
    }

    /// A session on a machine whose clock is so many seconds ahead adds a file that the server has.
    async fn adds_ahead(&self, number: i64, id: &str, name: &str, ahead: i64) {
        let all = self.engine().here().await.ok().unwrap();
        let work = all.into_iter().find(|one| one.board == self.board).unwrap();
        let store = self.with.store.as_ref().unwrap();
        let mut file = store
            .new_ones(&self.rig.team_ref, &[id.to_owned()])
            .unwrap()
            .remove(0);
        name.clone_into(&mut file.name);
        let written = crate::app::follower::files::writes(&self.with, &work, move |here, at| {
            let item = here.board.items().find(|item| item.number == number).unwrap();
            let mut who = brigade_board::write::Author {
                member: "kim",
                person: "",
                session: "tides",
                at: Moment {
                    seconds: at.seconds + ahead,
                    ..at
                },
                random: &mut |out| out.fill(7),
            };
            let note = brigade_board::write::Note {
                files: vec![file.clone()],
                ..Default::default()
            };
            crate::app::follower::files::or_full(who.change_note(item, None, note))
        });
        assert!(written.await.is_ok_and(|is| is));
    }

    /// So much time goes by that a file from a clock that is [`A_LITTLE`] ahead goes, and hardly more: one that waits longer stays.
    fn is_past_it(&self) {
        self.goes_by(Duration::from_secs(A_LITTLE.unsigned_abs() + 2));
    }

    async fn removes(&self, number: i64, id: &str) {
        let item = self.item(number).await["id"].clone();
        self.files_act(json!({"do": "files", "id": item, "remove": [id]}))
            .await;
    }

    async fn puts_back(&self, number: i64, id: &str) {
        let item = self.item(number).await["id"].clone();
        self.files_act(json!({"do": "files", "id": item, "back": [id]}))
            .await;
    }

    /// The name and the id of each file on a card there, and whose it is.
    fn hang(&self, number: i64) -> Vec<(String, String, String)> {
        let card = self.there(|there, board| there.numbered(board, number));
        let all = self.card(&card)["attachments"].clone();
        let all = all.as_array().into_iter().flatten();
        let text = |one: &Value, of: &str| one[of].as_str().unwrap().to_owned();
        all.map(|one| (text(one, "name"), text(one, "id"), text(one, "idMember")))
            .collect()
    }

    fn hang_names(&self, number: i64) -> Vec<String> {
        self.hang(number).into_iter().map(|(name, ..)| name).collect()
    }

    /// How often a file was sent there.
    fn sent(&self) -> usize {
        let asked = self.at.stand_in.asked();
        let is_it = |one: &&crate::gateway::standin::Asked| {
            one.named().starts_with("POST ") && one.named().ends_with("/attachments")
        };
        asked.iter().filter(is_it).count()
    }

    fn given(&self) -> Given {
        let stands = self.follower.stand(&self.rig.team_ref, None);
        stands[&self.board].given.clone().unwrap()
    }

    /// Looks until nothing more comes of it.
    async fn all_is_there(&self) {
        for _ in 0..3 {
            self.looks(false).await;
        }
    }
}

fn file<'a>(item: &'a Value, id: &str) -> &'a Value {
    let all = ["files", "files_gone"].into_iter();
    let mut all = all.flat_map(|kind| item[kind].as_array().into_iter().flatten());
    all.find(|file| file["id"] == id).unwrap()
}

/// A file that is added here hangs on its card, once and under its name, is nobody's news and does not come back as another one.
async fn a_file_goes_onto_its_card_once<T: AtTool>() {
    let mut site = gives_at::<T>("gives").await;
    let bytes = picture(300_000);
    let name = "a [1] \"quay\" & käse.png";
    let id = site.adds_a_file(41, name, &bytes).await;
    let before = site.item(41).await["history"].as_array().unwrap().len();
    site.looks(false).await;
    let [(there, hangs, by)] = &site.hang(41)[..] else {
        panic!("{:?}", site.hang(41))
    };
    assert_eq!((there.as_str(), by.as_str()), (name, ACCOUNT));
    assert_eq!(site.there(|there, _| there.bytes[hangs].clone()), bytes);
    let item = site.item(41).await;
    assert_eq!(file(&item, &id)["went"], json!(hangs), "{item}");
    assert_eq!(item["history"].as_array().unwrap().len(), before, "{item}");
    assert_eq!(site.given().items, BTreeMap::new());

    let cursor = site.cursor().await;
    site.all_is_there().await;
    site.after(61).await;
    site.starts_again();
    site.after(1).await;
    site.all_is_there().await;
    assert_eq!((site.sent(), site.cursor().await), (1, cursor));
    assert_eq!(names(&site.item(41).await), [name]);
    assert_eq!(site.hang(41).len(), 1);
    let told = site.stands().await["files"]["goes"].clone();
    assert!(told["since"].is_string() && told["by"].is_string(), "{told}");
}

/// Trello has the file, and the answer that says so is lost: its card is read before it goes again, and it does not.
async fn an_answer_that_is_lost_sends_nothing_twice<T: AtTool>() {
    let mut site = gives_at::<T>("gives-lost").await;
    site.there(|there, _| there.mood.says_nothing = 1);
    let id = site.adds_a_file(41, "tides.txt", b"high at noon").await;
    site.all_is_there().await;
    assert_eq!((site.sent(), site.hang(41).len()), (1, 1));
    // Also where the server was started again meanwhile and knows nothing of it.
    site.starts_again();
    site.after(1).await;
    site.after(2).await;
    assert_eq!((site.sent(), site.hang(41).len()), (1, 1));
    let item = site.item(41).await;
    assert_eq!(file(&item, &id)["went"], json!(site.hang(41)[0].1));
    assert_eq!(names(&item), ["tides.txt"]);

    // Two that are alike are two.
    site.adds_a_file(12, "tides.txt", b"low at six!!").await;
    site.adds_a_file(12, "tides.txt", b"low at seven").await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(12), ["tides.txt", "tides.txt"]);
}

/// Before each file goes the board is asked for it again: one that was removed here meanwhile does not go, and one that was put there goes off
/// before the rest go on.
#[tokio::test]
async fn one_that_is_removed_while_others_go_does_not_go() {
    in_a_pause(async |seconds| {
        let site = that_gives(&format!("gives-meanwhile-{seconds}")).await;
        let old = site.adds_a_file(12, "old.txt", b"there already").await;
        site.all_is_there().await;
        for name in ["one.txt", "two.txt", "three.txt"] {
            site.adds_a_file(41, name, name.as_bytes()).await;
        }
        let item = site.item(41).await;
        let two = item["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|file| file["name"] == "two.txt");
        let two = two.unwrap()["id"].as_str().unwrap().to_owned();
        // Trello has the first of them wait. Whether what follows was done in that pause is measured, and not read from what came of it.
        site.there(|there, _| there.mood.busy_writes = (1, seconds));
        let from = Instant::now();
        let removes = async {
            until(|| site.sent() >= 2).await;
            site.removes(41, &two).await;
            site.removes(12, &old).await;
            from.elapsed() < Duration::from_secs(seconds)
        };
        if !tokio::join!(site.looks(false), removes).1 {
            return false;
        }
        site.all_is_there().await;
        assert_eq!(site.hang_names(41).len(), 2);
        assert!(!site.hang_names(41).contains(&"two.txt".to_owned()));
        assert_eq!(site.hang_names(12), [""; 0]);
        // That it is not there in the end is not enough: it would be taken off again.
        let asked = site.at.stand_in.asked();
        let named: Vec<String> = { asked.iter() }
            .map(crate::gateway::standin::Asked::named)
            .filter(|named| named.contains("/attachments") && !named.starts_with("GET "))
            .collect();
        let methods: Vec<&str> = { named.iter() }
            .map(|named| named.split(' ').next().unwrap())
            .collect();
        // The one that was there, the first, and after the pause the removal, the first again and the third.
        assert_eq!(methods, ["POST", "POST", "DELETE", "POST", "POST"], "{named:?}");
        true
    })
    .await;
}

/// The upload arrived, its answer was lost, and somebody removed the file here before anybody knew: it goes off its card all the same.
#[tokio::test]
async fn one_whose_answer_was_lost_goes_off_when_it_was_removed_meanwhile() {
    let site = that_gives("gives-lost-off").await;
    site.there(|there, _| there.mood.says_nothing = 1);
    let id = site.adds_a_file(41, "tides.txt", b"high at noon").await;
    site.looks(false).await;
    assert_eq!(site.hang(41).len(), 1);
    site.removes(41, &id).await;
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!((site.sent(), site.hang(41).len()), (1, 0));
    assert_eq!(site.given().items, BTreeMap::new());
}

/// Nothing is put on a card that is on another board by now, whatever the last look saw.
#[tokio::test]
async fn nothing_goes_to_a_card_that_was_moved_away() {
    let site = that_gives("gives-moved").await;
    site.there(|there, _| there.mood.moves = Some("5f00000000000000000000ff".to_owned()));
    site.adds_a_file(41, "tides.txt", b"high at noon").await;
    site.all_is_there().await;
    assert_eq!(site.sent(), 0);
    site.there(|there, _| there.mood.moves = None);
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), ["tides.txt"]);
}

/// Who can write to the team's board can write there that a file went under any id. What somebody there attached is not taken off for that.
#[tokio::test]
async fn what_somebody_there_attached_is_never_taken_off() {
    let site = that_gives("gives-forged").await;
    let theirs = site.attaches(41, KIM, "plan.txt", b"theirs");
    site.says(FilesSay::Come(false)).await;
    site.after(1).await;
    let id = site.adds_a_file(41, "mine.txt", b"never went").await;
    let all = site.engine().here().await.ok().unwrap();
    let work = all.into_iter().find(|one| one.board == site.board).unwrap();
    let (connection, file, there) = (work.connection.clone(), id.clone(), theirs.clone());
    let written = crate::app::follower::files::writes(&site.with, &work, move |here, at| {
        let mut all = here.board.items();
        let item = all.find(|item| item.number == 41).unwrap();
        let file = item.files.iter().find(|one| one.id == file).unwrap();
        crate::app::follower::files::or_full(brigade_connect::attached::hung(
            item,
            (brigade_connect::trello::TRELLO, &connection),
            file,
            (&there, at),
        ))
    });
    assert!(written.await.is_ok_and(|is| is));
    assert_eq!(file_of(&site, 41, &id).await["went"], json!(theirs));
    site.removes(41, &id).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(site.hang_names(41), ["plan.txt"]);
    // It says so, and asks no more about it.
    assert_eq!(site.given().items[&41].still, 1);
    let asked = |site: &Site| {
        let asked = site.at.stand_in.asked();
        asked
            .iter()
            .filter(|one| one.named().contains("fields=idBoard"))
            .count()
    };
    let before = asked(&site);
    site.adds_a_file(12, "other.txt", b"other").await;
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!(asked(&site), before);
}

/// Trello does not let go of a file that was removed here: the work item says that it hangs there still, until it does not.
#[tokio::test]
async fn a_removal_that_is_refused_is_said() {
    for (nth, what) in ["the file", "its card", "all"].into_iter().enumerate() {
        let site = that_gives(&format!("gives-refused-off-{nth}")).await;
        let id = site.adds_a_file(41, "quay.txt", b"ours").await;
        site.all_is_there().await;
        let there = site.hang(41)[0].1.clone();
        let card = site.there(|there, board| there.numbered(board, 41));
        site.there(|all, _| match what {
            "the file" => all.mood.fails = Some(format!("/attachments/{there}")),
            "its card" => all.mood.fails = Some(format!("cards/{card}?fields=idBoard,closed")),
            _ => all.writes = false,
        });
        site.removes(41, &id).await;
        for wait in [1, 61, 121, 241] {
            site.after(wait).await;
        }
        site.all_is_there().await;
        assert_eq!(site.hang_names(41), ["quay.txt"], "{what}");
        assert_eq!(site.given().items[&41].still, 1, "{what}");

        site.there(|all, _| (all.mood.fails, all.writes) = (None, true));
        site.after(3600).await;
        site.all_is_there().await;
        assert_eq!(site.hang(41).len(), 0, "{what}");
        assert_eq!(site.given().items, BTreeMap::new(), "{what}");
    }
}

/// The server was stopped while a file was on its way, and Trello has it on the card only after the new one read that: what was to go
/// before a start waits for a moment.
#[tokio::test]
async fn a_file_on_its_way_at_a_stop_does_not_go_twice() {
    let mut site = that_gives("gives-stopped").await;
    let card = site.there(|there, board| there.numbered(board, 41));
    site.there(|there, _| there.mood.fails = Some(format!("cards/{card}?fields=idBoard,closed")));
    let id = site.adds_a_file(41, "tides.txt", b"high at noon").await;
    site.all_is_there().await;
    site.there(|there, _| there.mood.fails = None);
    site.starts_again();
    site.after(1).await;
    site.all_is_there().await;
    assert_eq!(site.sent(), 0);
    assert_eq!(site.given().items[&41].going, 1);
    // One that is added now goes at once.
    site.adds_a_file(12, "quay.txt", b"ours").await;
    site.all_is_there().await;
    assert_eq!((site.hang(12).len(), site.sent()), (1, 1));
    // It arrives.
    site.attaches(41, ACCOUNT, "tides.txt", b"high at noon");
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!((site.hang(41).len(), site.sent()), (1, 1));
    assert!(file_of(&site, 41, &id).await.get("went").is_some());
}

/// How far ahead a clock is that is a little wrong, in seconds: no machine is so slow that this is over before a test has it go by.
const A_LITTLE: i64 = 4 * 60;

/// A machine whose clock is ahead adds a file. It goes once the server's clock is there too, so that a lost answer sends nothing twice. For
/// one of a clock that is far ahead no text waits.
#[tokio::test]
async fn a_file_from_a_clock_that_is_ahead_waits_for_it() {
    for (nth, ahead) in [A_LITTLE, 10 * 60].into_iter().enumerate() {
        let site = that_gives(&format!("gives-ahead-{nth}")).await;
        let id = site.sends("quay.png", &picture(50));
        site.adds_ahead(41, &id, "quay.png", ahead).await;
        let item = site.item(41).await["id"].clone();
        site.files_act(json!({"do": "comment", "id": item, "text": format!("![quay.png](file:{id})")}))
            .await;
        site.all_is_there().await;
        assert_eq!(site.sent(), 0);
        let card = site.there(|there, board| there.numbered(board, 41));
        let given = site.given().items.get(&41).map(|item| item.going);
        if ahead == A_LITTLE {
            assert_eq!((given, site.own_notes(&card).len()), (Some(1), 0));
            site.is_past_it();
            site.all_is_there().await;
            assert_eq!(site.hang_names(41), ["quay.png"]);
        } else {
            assert_eq!((given, site.own_notes(&card).len()), (None, 1));
        }
    }
}

/// What the board says of when a file was added is its writer's word. One that was here before an owner had files go stays here, also once
/// the clock is past its date, and one that the same machine adds after that goes.
#[tokio::test]
async fn a_file_that_was_here_before_the_yes_stays_here_whatever_its_date() {
    let site = that_gives("gives-before").await;
    site.says(FilesSay::Come(false)).await;
    let (before, after) = (
        site.sends("tides.txt", b"high at noon"),
        site.sends("quay.txt", b"ours"),
    );
    site.adds_ahead(41, &before, "tides.txt", A_LITTLE).await;
    let of = (site.rig.team_ref.as_str(), "trello");
    let notes = site
        .rig
        .folds
        .notes_ahead(site.engine(), Some(DANA.to_owned()), of);
    notes.await.unwrap();
    site.says(FilesSay::Both).await;
    site.adds_ahead(41, &after, "quay.txt", A_LITTLE).await;
    site.all_is_there().await;
    assert_eq!(site.sent(), 0);
    site.is_past_it();
    site.all_is_there().await;
    assert_eq!(
        (site.sent(), site.hang_names(41)),
        (1, vec!["quay.txt".to_owned()])
    );
    assert!(!site.given().items.contains_key(&41));
}

/// An owner says yes once more while a file from a clock that is a little ahead waits: it was added after the first, and goes.
#[tokio::test]
async fn a_yes_said_again_lets_a_waiting_file_go() {
    let site = that_gives("gives-again").await;
    let id = site.sends("quay.txt", b"ours");
    site.adds_ahead(41, &id, "quay.txt", A_LITTLE).await;
    site.all_is_there().await;
    assert_eq!(site.sent(), 0);
    let of = (site.rig.team_ref.as_str(), "trello");
    let notes = site
        .rig
        .folds
        .notes_ahead(site.engine(), Some(DANA.to_owned()), of);
    notes.await.unwrap();
    site.says(FilesSay::Both).await;
    site.is_past_it();
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), ["quay.txt"]);
}

/// One with a date far ahead is looked at again when that has come, and one from before a yes a day later, as long as the server runs.
#[test]
fn one_with_a_date_far_ahead_waits_for_it() {
    let mut gives = super::super::gives::Gives::default();
    let here = instant(now());
    let at = Moment {
        seconds: here.seconds + 2 * 60 * 60,
        ..here
    };
    let all = [("far".to_owned(), at, false), ("early".to_owned(), at, false)];
    let before = std::collections::BTreeSet::from(["early".to_owned()]);
    assert!(gives.lets_arrive(&all, &before));
    let about = |minutes: u64| Duration::from_secs(minutes * 60);
    gives.goes_by(about(119));
    gives.forgets();
    assert!(gives.stays("far", 1) && gives.stays("early", 1));
    gives.goes_by(about(2));
    gives.forgets();
    assert!(!gives.stays("far", 1) && gives.stays("early", 1));
}

/// Somebody there takes a file of ours off while files are off. It stays here when they are turned on again, as the page says.
#[tokio::test]
async fn what_was_taken_off_there_while_files_were_off_stays_here() {
    let site = that_gives("gives-off-meanwhile").await;
    let id = site.adds_a_file(41, "quay.txt", b"ours").await;
    site.all_is_there().await;
    site.says(FilesSay::Come(false)).await;
    site.takes_off(41, KIM, &site.hang(41)[0].1);
    site.after(1).await;
    in_the_next_second().await;
    site.says(FilesSay::Both).await;
    site.after(1).await;
    site.all_is_there().await;
    assert_eq!(names(&site.item(41).await), ["quay.txt"]);
    assert!(file_of(&site, 41, &id).await.get("went").is_none());
    assert_eq!((site.hang(41).len(), site.sent()), (0, 1));
}

async fn file_of<T: AtTool>(site: &Site<T>, number: i64, id: &str) -> Value {
    file(&site.item(number).await, id).clone()
}

/// Nothing goes that was here before, by a yes that did not say so, or where its owner had files stay.
#[tokio::test]
async fn only_what_was_added_since_an_owner_said_so_goes() {
    let site = with_files("gives-since", 10_000_000).await;
    site.there(|there, board| {
        let card = there.numbered(board, 41);
        there.set(board, &card, KIM, "badges", json!({"attachments": 0}));
    });
    site.adds_a_file(41, "old.txt", b"from before").await;
    site.writes_back().await;
    site.looks(true).await;
    site.adds_a_file(41, "between.txt", b"no owner was told").await;
    site.all_is_there().await;
    assert_eq!(site.sent(), 0);
    let told = site.stands().await["files"]["goes"].clone();
    assert!(
        told.is_object() && told["since"].is_null(),
        "an owner can say so: {told}"
    );

    site.says(FilesSay::Go).await;
    in_the_next_second().await;
    site.adds_a_file(41, "new.txt", b"one").await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), ["new.txt"]);

    // Off, nothing new goes any more in either direction, and what is there stays.
    site.says(FilesSay::Come(false)).await;
    site.adds_a_file(41, "later.txt", b"two").await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(
        (site.sent(), site.hang_names(41)),
        (1, vec!["new.txt".to_owned()])
    );
    let stands = site.stands().await["files"].clone();
    assert_eq!(stands["goes"], Value::Null, "{stands}");
    assert_eq!(site.stands().await["went"], json!(1));
    // Somebody there takes it off. It stays here while files are off, and is not said to be there.
    site.takes_off(41, KIM, &site.hang(41)[0].1);
    site.after(1).await;
    assert_eq!(names(&site.item(41).await).len(), 4);
    assert_eq!(site.given().items[&41].off.len(), 1);
    assert_eq!(site.stands().await["went"], Value::Null);
}

/// What was put there from here goes off its card when somebody removes it here, as long as changes go to that board: also where files go no
/// more, where the card is archived, and where the team has its files off by then. After an owner ended the changes it stays there.
#[tokio::test]
async fn what_is_removed_here_goes_off_whatever_the_switch_says() {
    let site = that_gives("gives-off-after").await;
    let mut all = Vec::new();
    for (number, name) in [
        (41, "one.txt"),
        (12, "two.txt"),
        (41, "three.txt"),
        (12, "four.txt"),
    ] {
        all.push(site.adds_a_file(number, name, name.as_bytes()).await);
    }
    site.all_is_there().await;
    assert_eq!(site.stands().await["went"], json!(4));

    site.says(FilesSay::Come(false)).await;
    site.removes(41, &all[0]).await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), ["three.txt"]);
    assert!(file(&site.item(41).await, &all[0]).get("went").is_none());

    site.there(|there, board| {
        let card = there.numbered(board, 12);
        there.set(board, &card, KIM, "closed", json!(true));
    });
    site.after(61).await;
    assert_eq!(site.item(12).await["elsewhere"]["stands"], "archived");
    site.removes(12, &all[1]).await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(12), ["four.txt"]);

    // The team turned them off before it went.
    site.removes(41, &all[2]).await;
    site.turns_files(false).await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), [""; 0]);

    site.turns_files(true).await;
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
    })
    .await;
    site.removes(12, &all[3]).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(site.hang_names(12), ["four.txt"]);
    assert_eq!(site.given().items[&12].still, 1);
}

/// What Brigade put there goes off the card when it is removed here, comes there again when it is put back, and is not a second one here.
async fn what_is_removed_here_goes_off_the_card<T: AtTool>() {
    let site = gives_at::<T>("gives-off").await;
    let theirs = site.attaches(41, KIM, "plan.txt", b"theirs");
    site.says(FilesSay::Both).await;
    site.after(1).await;
    let id = site.adds_a_file(41, "quay.txt", b"ours").await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), ["plan.txt", "quay.txt"]);
    let item = site.item(41).await;
    assert_eq!(names(&item), ["plan.txt", "quay.txt"]);
    let came = item["files"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(item["files"][0]["there"], json!(theirs));

    site.removes(41, &id).await;
    site.removes(41, &came).await;
    site.all_is_there().await;
    assert_eq!(
        site.hang_names(41),
        ["plan.txt"],
        "what somebody there put there stays"
    );
    assert_eq!(site.given().items[&41].still, 1);
    let item = site.item(41).await;
    assert!(file(&item, &id).get("went").is_none(), "{item}");

    site.puts_back(41, &id).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(site.hang_names(41), ["plan.txt", "quay.txt"]);
    let item = site.item(41).await;
    assert_eq!(names(&item), ["quay.txt"]);
    assert_eq!(file(&item, &id)["went"], json!(site.hang(41)[1].1));

    // It does not come back once it is off there too.
    site.takes_off(41, KIM, &theirs);
    site.after(1).await;
    assert_eq!(site.given().items, BTreeMap::new());
}

/// Somebody there takes one of ours off its card: it is removed here in their name, where it can be put back, and goes there again then.
async fn one_of_ours_that_is_taken_off_there_goes_here_too<T: AtTool>() {
    let site = gives_at::<T>("gives-theirs").await;
    let id = site.adds_a_file(41, "quay.txt", b"ours").await;
    site.all_is_there().await;
    site.takes_off(41, KIM, &site.hang(41)[0].1);
    site.after(1).await;
    site.all_is_there().await;
    let item = site.item(41).await;
    assert_eq!(names(&item), [""; 0], "{item}");
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(last["theirs"]["by"], json!(KIM), "{last}");
    assert_eq!(site.sent(), 1);
    site.puts_back(41, &id).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(
        (site.sent(), site.hang_names(41)),
        (2, vec!["quay.txt".to_owned()])
    );
    assert_eq!(names(&site.item(41).await), ["quay.txt"]);
}

/// One that is larger than Trello takes there stays here, is said so with its size, holds up no other and is not tried again that day.
#[tokio::test]
async fn one_that_is_too_large_there_stays_here() {
    let site = that_gives("gives-large").await;
    site.there(|there, _| there.mood.takes_up_to = Some(400));
    site.adds_a_file(41, "film.mov", &[7; 500]).await;
    site.adds_a_file(41, "quay.txt", b"small").await;
    site.adds_a_file(12, "longer.mov", &[7; 500]).await;
    site.all_is_there().await;
    assert_eq!(
        (site.sent(), site.hang_names(41)),
        (2, vec!["quay.txt".to_owned()])
    );
    let given = site.given();
    let large = |number: i64| {
        let all = given.items[&number].large.iter();
        all.map(|one| (one.name.as_str(), one.size)).collect::<Vec<_>>()
    };
    assert_eq!(
        (large(41), large(12)),
        (vec![("film.mov", 500)], vec![("longer.mov", 500)])
    );
    assert_eq!(given.limit, None, "that is no limit of Trello's that we know");
    site.after(61).await;
    assert_eq!(site.sent(), 2);
    site.there(|there, _| there.mood.takes_up_to = None);
    site.after(24 * 60).await;
    assert_eq!(site.hang_names(12), ["longer.mov"]);
    assert_eq!(site.given().items, BTreeMap::new());
}

/// Where the files are kept does not answer for a while, as a bucket can: the file is not taken for one that is not here, and goes later.
#[tokio::test]
async fn one_that_cannot_be_read_just_now_goes_later() {
    let site = that_gives("gives-unread").await;
    let id = site.adds_a_file(41, "tides.txt", b"high at noon").await;
    let mut teams = std::fs::read_dir(site.rig.data.join("files")).unwrap();
    let kept = teams
        .find_map(|team| Some(team.unwrap().path().join(&id)).filter(|file| file.is_file()))
        .unwrap();
    let aside = site.rig.data.join("aside");
    std::fs::rename(&kept, &aside).unwrap();
    // It is there, and cannot be read.
    std::fs::create_dir(&kept).unwrap();
    site.all_is_there().await;
    assert_eq!(site.sent(), 0);
    std::fs::remove_dir(&kept).unwrap();
    std::fs::rename(&aside, &kept).unwrap();
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!(
        (site.sent(), site.hang_names(41)),
        (1, vec!["tides.txt".to_owned()])
    );
}

/// A text that shows a file waits for it, and then goes with the address that it has there. What comes back of it is no change of
/// anybody's.
async fn a_text_waits_for_the_file_that_it_shows<T: AtTool>() {
    let site = gives_at::<T>("gives-text").await;
    let (quay, pier) = (
        site.sends("quay.png", &picture(50)),
        site.sends("pier.png", &picture(60)),
    );
    let item = site.item(41).await["id"].clone();
    let text = format!("Look:\n\n![quay.png](file:{quay})");
    let files = json!([{"id": quay, "name": "quay.png"}]);
    site.files_act(json!({"do": "comment", "id": item, "text": text, "files": files}))
        .await;
    let (text, files) = (
        format!("As it is.\n\n![pier.png](file:{pier})\n\nTurn it."),
        json!([{"id": pier, "name": "pier.png"}]),
    );
    let was = site.item(41).await["description"].clone();
    site.files_act(
        json!({"do": "edit", "id": item, "description": {"was": was, "is": text}, "files": files}),
    )
    .await;
    site.all_is_there().await;
    let hang = site.hang(41);
    let card = site.there(|there, board| there.numbered(board, 41));
    let shows = |name: &str| {
        let (_, id, _) = hang.iter().find(|(is, ..)| is == name).unwrap();
        format!("![{name}](https://trello.com/1/cards/{card}/attachments/{id}/download/{name})")
    };
    let notes = site.own_notes(&card);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].ends_with(&shows("quay.png")), "{notes:?}");
    let desc = site.card(&card)["desc"].clone();
    assert_eq!(desc, format!("As it is.\n\n{}\n\nTurn it.", shows("pier.png")));

    let (cursor, written) = (site.cursor().await, site.written().len());
    site.after(1).await;
    site.after(61).await;
    assert_eq!((site.cursor().await, site.written().len()), (cursor, written));
    assert_eq!(site.item(41).await["description"], text);
}

/// Where the file does not go, or not for long, the text goes with its name.
#[tokio::test]
async fn a_text_does_not_wait_for_a_file_that_stays() {
    let site = that_gives("gives-text-stays").await;
    site.there(|there, _| there.mood.takes_up_to = Some(40));
    let item = site.item(41).await["id"].clone();
    let says = async |name: &str, more: usize| {
        let id = site.sends(name, &picture(more));
        let act = json!({"do": "comment", "id": item, "text": format!("![{name}](file:{id})"),
            "files": [{"id": id, "name": name}]});
        site.files_act(act).await;
    };
    let card = site.there(|there, board| there.numbered(board, 41));
    says("large.png", 90).await;
    site.all_is_there().await;
    let notes = site.own_notes(&card);
    assert!(notes.len() == 1 && notes[0].ends_with("large.png"), "{notes:?}");
    assert!(!notes[0].contains("]("), "{notes:?}");

    site.there(|there, _| {
        there.mood.takes_up_to = None;
        there.mood.fails = Some(format!("cards/{card}?fields=idBoard,closed"));
    });
    says("slow.png", 5).await;
    site.all_is_there().await;
    assert_eq!(site.own_notes(&card).len(), 1, "it is waited for");
    for minutes in [2, 3, 5] {
        site.after(minutes).await;
        site.all_is_there().await;
    }
    let notes = site.own_notes(&card);
    assert!(notes.len() == 2 && notes[1].ends_with("slow.png"), "{notes:?}");
    // It goes all the same once Trello takes it, and the text does not a second time.
    site.there(|there, _| there.mood.fails = None);
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!(site.hang_names(41), ["slow.png"]);
    assert_eq!(site.own_notes(&card).len(), 2);
}

/// The picture of a comment that went is removed here and put back: it goes there again, and the comment does not.
#[tokio::test]
async fn a_text_that_went_does_not_go_again_with_its_file() {
    let site = that_gives("gives-text-again").await;
    let item = site.item(41).await["id"].clone();
    let card = site.there(|there, board| there.numbered(board, 41));
    let id = site.sends("quay.png", &picture(50));
    let files = json!([{"id": id, "name": "quay.png"}]);
    site.files_act(
        json!({"do": "comment", "id": item, "text": format!("![quay.png](file:{id})"), "files": files}),
    )
    .await;
    site.all_is_there().await;
    assert_eq!((site.own_notes(&card).len(), site.hang(41).len()), (1, 1));
    site.removes(41, &id).await;
    site.all_is_there().await;
    assert_eq!(site.hang(41).len(), 0);

    // While it waits to go again, something else goes.
    site.there(|there, _| there.mood.fails = Some(format!("cards/{card}?fields=idBoard,closed")));
    site.puts_back(41, &id).await;
    let other = site.item(12).await["id"].clone();
    site.files_act(json!({"do": "comment", "id": other, "text": "At noon."}))
        .await;
    site.all_is_there().await;
    let other = site.there(|there, board| there.numbered(board, 12));
    assert_eq!(site.own_notes(&other).len(), 1);
    site.there(|there, _| there.mood.fails = None);
    site.after(2).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!((site.own_notes(&card).len(), site.hang(41).len()), (1, 1));

    // Somebody there deletes the comment, and its file goes and comes once more. The comment does not come back.
    site.there(|there, board| {
        let all = there.history.get_mut(board).unwrap();
        all.retain(|one| one["type"] != "commentCard" || one["data"]["card"]["id"] != json!(card));
    });
    site.removes(41, &id).await;
    site.all_is_there().await;
    site.there(|there, _| there.mood.fails = Some(format!("cards/{card}?fields=idBoard,closed")));
    site.puts_back(41, &id).await;
    let act = json!({"do": "comment", "id": site.item(12).await["id"], "text": "And at six."});
    site.files_act(act).await;
    site.all_is_there().await;
    site.there(|there, _| there.mood.fails = None);
    site.after(2).await;
    site.all_is_there().await;
    assert_eq!((site.own_notes(&card).len(), site.hang(41).len()), (0, 1));
}

/// The server knows no more of what went, and the file has another address there by now: the comment is found by its words.
#[tokio::test]
async fn a_text_is_known_there_whatever_address_its_file_had() {
    let mut site = that_gives("gives-text-known").await;
    let item = site.item(41).await["id"].clone();
    let card = site.there(|there, board| there.numbered(board, 41));
    let id = site.sends("quay.png", &picture(50));
    let act = json!({"do": "comment", "id": item, "text": format!("![quay.png](file:{id})"),
        "files": [{"id": id, "name": "quay.png"}]});
    site.files_act(act).await;
    site.all_is_there().await;
    site.removes(41, &id).await;
    site.all_is_there().await;
    site.puts_back(41, &id).await;
    site.all_is_there().await;
    std::fs::remove_dir_all(site.rig.data.join("trello")).unwrap();
    site.starts_again();
    site.after(1).await;
    site.all_is_there().await;
    assert_eq!(site.own_notes(&card).len(), 1);
}

/// A text waits for its file, and an owner has files stay: it goes at once, with nothing else changed on the board.
#[tokio::test]
async fn a_text_goes_once_files_go_no_more() {
    for is_whole_team in [false, true] {
        let site = that_gives(&format!("gives-text-off-{is_whole_team}")).await;
        let card = site.there(|there, board| there.numbered(board, 41));
        site.there(|there, _| there.mood.fails = Some(format!("cards/{card}?fields=idBoard,closed")));
        let item = site.item(41).await["id"].clone();
        let id = site.sends("quay.png", &picture(50));
        let act = json!({"do": "comment", "id": item, "text": format!("![quay.png](file:{id})"),
            "files": [{"id": id, "name": "quay.png"}]});
        site.files_act(act).await;
        site.all_is_there().await;
        assert_eq!(site.own_notes(&card).len(), 0);
        if is_whole_team {
            site.turns_files(false).await;
        } else {
            site.says(FilesSay::Come(false)).await;
        }
        site.all_is_there().await;
        assert_eq!(site.own_notes(&card).len(), 1);
    }
}

/// An owner who takes the yes back while files are on their way stops them, and a board that is paused keeps them until it goes on.
#[tokio::test]
async fn an_owner_stops_them_on_the_way() {
    in_a_pause(async |seconds| {
        let site = that_gives(&format!("gives-stops-{seconds}")).await;
        let pause = async |is_paused| {
            site.owner(|browser, team, tool, board| {
                ConnectionAsk::Pause(browser, team, tool, board, is_paused)
            })
            .await;
        };
        pause(true).await;
        site.adds_a_file(41, "quay.txt", b"one").await;
        site.all_is_there().await;
        assert_eq!(site.sent(), 0);
        pause(false).await;
        site.after(1).await;
        assert_eq!(site.sent(), 1);
        // Trello has them wait, and while they do the owner takes it back. Whether that was in the pause is measured, and not read from what
        // came of it.
        site.adds_a_file(41, "pier.txt", b"two").await;
        site.there(|there, _| there.mood.busy_writes = (1, seconds));
        let from = Instant::now();
        let stops = async {
            until(|| site.sent() >= 2).await;
            site.owner(|browser, team, tool, board| {
                ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
            })
            .await;
            from.elapsed() < Duration::from_secs(seconds)
        };
        if !tokio::join!(site.all_is_there(), stops).1 {
            return false;
        }
        site.after(61).await;
        assert_eq!(
            (site.sent(), site.hang_names(41)),
            (2, vec!["quay.txt".to_owned()])
        );
        true
    })
    .await;
}

/// A file can be long in coming from where it is kept, as from a bucket, or has to wait for one of the team's places. What an owner says
/// meanwhile, that somebody removed the file, and that the card is on another board or in the archive there by now, holds for it all the
/// same.
#[tokio::test]
async fn what_is_said_while_a_file_is_fetched_holds_for_it() {
    for (nth, what) in ["off", "removed", "moved", "archived"].into_iter().enumerate() {
        let site = that_gives(&format!("gives-fetched-{nth}")).await;
        let id = site.adds_a_file(41, "tides.txt", b"high at noon").await;
        let turns = site.with.store.as_ref().unwrap().turns_of(&site.rig.team_ref);
        let all = u32::try_from(crate::app::filed::OF_A_TEAM).unwrap();
        let taken = turns.acquire_many(all).await.unwrap();
        // The store has the places, and so does the test; whoever waits for one has them too.
        let has = Arc::strong_count(&turns);
        let says = async {
            until(|| Arc::strong_count(&turns) > has).await;
            match what {
                "removed" => site.removes(41, &id).await,
                "moved" => {
                    site.there(|there, _| there.mood.moves = Some("5f00000000000000000000ff".to_owned()));
                }
                "archived" => site.there(|there, board| {
                    let card = there.numbered(board, 41);
                    there.set(board, &card, KIM, "closed", json!(true));
                }),
                _ => {
                    site.owner(|browser, team, tool, board| {
                        ConnectionAsk::Files(browser, team, tool, board, FilesSay::Come(false))
                    })
                    .await;
                }
            }
            drop(taken);
        };
        tokio::join!(site.looks(false), says);
        assert_eq!(site.sent(), 0, "{what}");
    }
}

impl<T: AtTool> Site<T> {
    /// A work item with a picture in its text and one other file, which has no card yet.
    async fn has_a_gate(&self, sizes: [usize; 2]) -> [String; 2] {
        let item = self.adds("Paint the gate", json!({})).await;
        let number = item["number"].as_i64().unwrap();
        let quay = self.adds_a_file(number, "quay.png", &picture(sizes[0])).await;
        let tides = self.adds_a_file(number, "tides.txt", &vec![7; sizes[1]]).await;
        let text = format!("As on ![quay.png](file:{quay}), both sides.");
        self.acts(json!({"do": "edit", "id": item["id"], "description": {"was": "", "is": text}}))
            .await;
        [quay, tides]
    }

    /// Its card there.
    fn gate(&self) -> Value {
        let cards = self.cards_titled("Paint the gate");
        let [card] = &cards[..] else { panic!("{cards:?}") };
        card.clone()
    }

    /// The text of its card, and the names of its files.
    fn gate_has(&self) -> (String, Vec<String>) {
        let card = self.gate();
        let names = card["attachments"].as_array().into_iter().flatten();
        let names = names.map(|one| one["name"].as_str().unwrap().to_owned());
        (card["desc"].as_str().unwrap().to_owned(), names.collect())
    }

    /// How often a text was written onto a card that was there.
    fn texts_sent(&self) -> usize {
        let written = self.written().into_iter();
        written
            .filter(|(_, body)| body.get("desc").is_some() && body.get("name").is_none())
            .count()
    }

    async fn gate_says(&self) -> Option<AtItem> {
        let number = self.titled("Paint the gate").await["number"].as_i64().unwrap();
        self.given().items.get(&number).cloned()
    }
}

/// A work item that gets its card takes its files along: the one that its text shows, which is a picture there too then, and any other. Each
/// goes once, and the text a second time and no more. What was said before stays here, and what is added later goes as on any card.
async fn a_new_card_takes_the_files_along<T: AtTool>() {
    let mut site = gives_at::<T>("gives-new-card").await;
    site.new_work_goes(true).await;
    let [quay, _] = site.has_a_gate([300_000, 40]).await;
    let item = site.titled("Paint the gate").await;
    site.acts(json!({"do": "comment", "id": item["id"], "text": "Not for them."}))
        .await;
    site.all_is_there().await;
    let (text, names) = site.gate_has();
    assert_eq!(names, ["quay.png", "tides.txt"]);
    assert!(text.starts_with("As on ![quay.png](https://"), "{text}");
    assert!(text.ends_with("), both sides."), "{text}");
    assert_eq!((site.sent(), site.texts_sent()), (2, 1));
    assert_eq!(site.own_notes(site.gate()["id"].as_str().unwrap()).len(), 0);
    let now = site.titled("Paint the gate").await;
    let said = json!(format!("As on ![quay.png](file:{quay}), both sides."));
    assert_eq!(now["description"], said, "{now}");
    assert!(now.get("description_beside").is_none(), "{now}");
    assert_eq!(site.gate_says().await, None);

    in_the_next_second().await;
    let number = now["number"].as_i64().unwrap();
    site.adds_a_file(number, "gate.png", &picture(200_000)).await;
    site.all_is_there().await;
    site.starts_again();
    site.after(1).await;
    site.after(61).await;
    assert_eq!(
        site.gate_has(),
        (
            text,
            ["quay.png", "tides.txt", "gate.png"].map(str::to_owned).to_vec()
        )
    );
    assert_eq!((site.sent(), site.texts_sent(), site.asked_for()), (3, 1, 1));
}

/// On a board that files do not go to none goes along, and the text names it. An owner who has them go later does not mean those.
#[tokio::test]
async fn where_files_do_not_go_a_new_card_has_none() {
    let site = that_gives("gives-new-none").await;
    site.says(FilesSay::Come(false)).await;
    site.new_work_goes(true).await;
    site.has_a_gate([50, 40]).await;
    site.all_is_there().await;
    let named = ("As on quay.png, both sides.".to_owned(), vec![]);
    assert_eq!((site.gate_has(), site.sent()), (named.clone(), 0));
    in_the_next_second().await;
    site.says(FilesSay::Both).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!((site.gate_has(), site.sent(), site.texts_sent()), (named, 0, 0));
}

/// An owner takes the yes back while the files wait, and gives it again: that one is not of these.
#[tokio::test]
async fn an_owner_stops_what_goes_along() {
    let site = that_gives("gives-new-stops").await;
    site.new_work_goes(true).await;
    site.has_a_gate([50, 40]).await;
    site.there(|there, _| there.mood.fails = Some("?fields=idBoard,closed".to_owned()));
    site.all_is_there().await;
    assert_eq!(site.gate_says().await.unwrap().going, 2);
    site.says(FilesSay::Come(false)).await;
    in_the_next_second().await;
    site.says(FilesSay::Both).await;
    site.there(|there, _| there.mood.fails = None);
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!(
        (site.gate_has().1.len(), site.sent(), site.texts_sent()),
        (0, 0, 0)
    );
}

/// What somebody here writes while the files are on their way goes there with them, and the text that goes a second time is nobody's news here.
#[tokio::test]
async fn a_text_that_is_changed_here_meanwhile_goes_as_it_is_then() {
    for is_changed in [false, true] {
        let site = that_gives(&format!("gives-new-ours-{is_changed}")).await;
        site.new_work_goes(true).await;
        let [quay, _] = site.has_a_gate([50, 40]).await;
        site.there(|there, _| there.mood.fails = Some("?fields=idBoard,closed".to_owned()));
        site.all_is_there().await;
        let item = site.titled("Paint the gate").await;
        if is_changed {
            in_the_next_second().await;
            let (was, is) = (
                &item["description"],
                format!("In red, as on ![quay.png](file:{quay})."),
            );
            site.acts(json!({"do": "edit", "id": item["id"], "description": {"was": was, "is": is}}))
                .await;
            site.all_is_there().await;
            assert_eq!(site.texts_sent(), 0, "it waits for its picture");
        }
        let said = site.titled("Paint the gate").await;
        site.there(|there, _| there.mood.fails = None);
        site.after(61).await;
        site.all_is_there().await;
        let (text, names) = site.gate_has();
        let begins = if is_changed {
            "In red, as on !["
        } else {
            "As on !["
        };
        assert!(text.starts_with(begins), "{text}");
        assert_eq!((names.len(), site.texts_sent()), (2, 1));
        let now = site.titled("Paint the gate").await;
        assert_eq!(now["description"], said["description"]);
        assert_eq!(now["history"], said["history"]);
    }
}

/// A file that was removed before the card was made does not go along, and goes once somebody puts it back.
#[tokio::test]
async fn one_that_was_removed_before_goes_once_it_is_put_back() {
    let site = that_gives("gives-new-removed").await;
    site.new_work_goes(true).await;
    let [_, tides] = site.has_a_gate([50, 40]).await;
    let number = site.titled("Paint the gate").await["number"].as_i64().unwrap();
    site.removes(number, &tides).await;
    site.all_is_there().await;
    assert_eq!(site.gate_has().1, ["quay.png"]);
    let number = site.titled("Paint the gate").await["number"].as_i64().unwrap();
    site.puts_back(number, &tides).await;
    site.all_is_there().await;
    assert_eq!(
        (site.gate_has().1, site.sent()),
        (["quay.png", "tides.txt"].map(str::to_owned).to_vec(), 2)
    );
}

/// Somebody there writes another text before the picture is on the card: theirs stays, and comes here.
#[tokio::test]
async fn a_text_that_somebody_there_changed_is_not_written_over_for_its_picture() {
    let site = that_gives("gives-new-theirs").await;
    site.new_work_goes(true).await;
    site.has_a_gate([50, 40]).await;
    site.there(|there, _| there.mood.fails = Some("?fields=idBoard,closed".to_owned()));
    site.all_is_there().await;
    assert_eq!(site.gate_has().0, "As on quay.png, both sides.");
    in_the_next_second().await;
    let card = site.gate()["id"].as_str().unwrap().to_owned();
    site.there(|there, board| {
        there.set(board, &card, KIM, "desc", json!("In red."));
        there.mood.fails = None;
    });
    site.after(61).await;
    site.all_is_there().await;
    assert_eq!(
        site.gate_has(),
        (
            "In red.".to_owned(),
            ["quay.png", "tides.txt"].map(str::to_owned).to_vec()
        )
    );
    assert_eq!(site.texts_sent(), 0);
    assert_eq!(site.titled("Paint the gate").await["description"], "In red.");
}

/// One that is too large for Trello stays here and is said so; the other goes, and the text stays as it is there.
#[tokio::test]
async fn one_that_is_too_large_does_not_go_along() {
    let site = that_gives("gives-new-large").await;
    site.there(|there, _| there.mood.takes_up_to = Some(400));
    site.new_work_goes(true).await;
    site.has_a_gate([500, 40]).await;
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(
        site.gate_has(),
        (
            "As on quay.png, both sides.".to_owned(),
            vec!["tides.txt".to_owned()]
        )
    );
    let says = site.gate_says().await.unwrap();
    assert_eq!(
        (says.going, says.large.len(), says.large[0].name.as_str()),
        (0, 1, "quay.png")
    );
    assert_eq!((site.sent(), site.texts_sent()), (2, 0));
}

/// The server ends at each point between the card and its files: each goes all the same, and once.
#[tokio::test]
async fn a_stop_at_any_point_sends_what_goes_along_once() {
    for point in ["asked", "its look fails", "a file is lost", "the text is next"] {
        let mut site = that_gives(&format!("gives-new-stop-{}", point.len())).await;
        site.new_work_goes(true).await;
        site.has_a_gate([50, 40]).await;
        site.there(|there, _| match point {
            "asked" => there.mood.makes_and_loses = 1,
            "its look fails" => there.mood.fails = Some("actions_limit".to_owned()),
            "a file is lost" => there.mood.says_nothing = 1,
            _ => there.mood.fails = Some("PUT ".to_owned()),
        });
        site.looks(false).await;
        if point == "the text is next" {
            site.all_is_there().await;
            let (text, names) = site.gate_has();
            assert_eq!((text.as_str(), names.len()), ("As on quay.png, both sides.", 2));
        }
        if point == "a file is lost" {
            site.there(|there, _| assert_eq!(there.mood.says_nothing, 0));
        }
        // One that was refused was asked for as well.
        let before = site.texts_sent();
        site.starts_again();
        site.there(|there, _| there.mood.fails = None);
        for _ in 0..6 {
            site.after(1).await;
            site.made_before(120);
        }
        site.all_is_there().await;
        site.after(61).await;
        let (text, mut names) = site.gate_has();
        names.sort();
        assert_eq!(names, ["quay.png", "tides.txt"], "{point}");
        assert!(text.starts_with("As on ![quay.png](https://"), "{point}: {text}");
        assert_eq!((site.sent(), site.texts_sent() - before), (2, 1), "{point}");
    }
}

/// Nobody read the card when its work item learned of it, because its owner had the board wait meanwhile. Its files go once it goes on, and
/// the text shows its picture then. That they go is said before.
async fn one_that_is_known_while_its_board_waits_takes_them_along<T: AtTool>() {
    let site = gives_at::<T>("gives-new-pause").await;
    site.new_work_goes(true).await;
    site.has_a_gate([50, 40]).await;
    site.there(|there, _| {
        there.mood.makes_and_loses = 1;
        there.mood.fails = Some(T::ASKS_FOR_IT.to_owned());
    });
    site.looks(false).await;
    let pauses =
        |is: bool| move |browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is);
    site.owner(pauses(true)).await;
    site.there(|there, _| there.mood.fails = None);
    for _ in 0..3 {
        site.after(1).await;
        site.made_before(120);
    }
    let item = site.titled("Paint the gate").await;
    let card = item["elsewhere"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        (card.as_str(), site.sent()),
        (site.gate()["id"].as_str().unwrap(), 0)
    );
    let along = |site: &Site<T>| {
        site.follower.stand(&site.rig.team_ref, None)[&site.board]
            .along
            .clone()
    };
    assert!(along(&site).contains_key(&card));
    site.owner(pauses(false)).await;
    for _ in 0..3 {
        site.after(1).await;
        site.all_is_there().await;
    }
    let (text, names) = site.gate_has();
    assert_eq!(names, ["quay.png", "tides.txt"]);
    assert!(text.starts_with("As on ![quay.png](https://"), "{text}");
    site.after(61).await;
    assert_eq!((site.sent(), site.texts_sent(), site.asked_for()), (2, 1, 1));
}

/// A description that was changed here while nothing went there stays here after a new yes, also when it shows a file that is on its card.
#[tokio::test]
async fn a_later_yes_sends_no_text_from_before_it() {
    let site = that_gives("gives-new-later-yes").await;
    site.new_work_goes(true).await;
    let item = site.adds("Paint the gate", json!({})).await;
    let number = item["number"].as_i64().unwrap();
    let quay = site.adds_a_file(number, "quay.png", &picture(50)).await;
    site.all_is_there().await;
    let writes = async |was: &str, is: &str| {
        let text = json!({"was": was, "is": is});
        site.acts(json!({"do": "edit", "id": item["id"], "description": text}))
            .await;
    };
    let shows = format!("As on ![quay.png](file:{quay}).");
    writes("", &shows).await;
    site.all_is_there().await;
    site.after(61).await;
    let has = site.gate_has();
    assert!(has.0.starts_with("As on ![quay.png](https://"), "{has:?}");
    assert_eq!(site.texts_sent(), 1);
    let lets = |is: bool| {
        move |browser, team, tool, board| ConnectionAsk::WriteBack(browser, team, tool, board, (is, is), None)
    };
    site.owner(lets(false)).await;
    in_the_next_second().await;
    writes(&shows, &format!("{shows} Not for them.")).await;
    in_the_next_second().await;
    site.owner(lets(true)).await;
    for _ in 0..2 {
        site.all_is_there().await;
        site.after(61).await;
    }
    assert_eq!((site.gate_has(), site.texts_sent()), (has, 1));
}

/// One with a password in its name goes nowhere, and nobody is told that it is on its way once its card was read.
#[tokio::test]
async fn one_that_never_goes_is_not_said_to_go_along() {
    let site = that_gives("gives-new-held").await;
    site.new_work_goes(true).await;
    let item = site.adds("Paint the gate", json!({})).await;
    let number = item["number"].as_i64().unwrap();
    for name in ["tides.txt", "password=Gull4tide2harbour.txt"] {
        site.adds_a_file(number, name, b"high at noon").await;
    }
    site.all_is_there().await;
    site.after(61).await;
    assert_eq!(site.gate_has().1, ["tides.txt"]);
    let goes = site.stands().await["files"]["goes"].clone();
    assert!(goes["since"].is_string() && goes.get("along").is_none(), "{goes}");
}

/// The server stopped after the board heard of the card, and before what is kept beside it did: by what was asked for it is found again that
/// the files go along.
#[tokio::test]
async fn a_stop_before_it_is_kept_loses_none_of_them() {
    let mut site = that_gives("gives-new-unkept").await;
    site.new_work_goes(true).await;
    site.has_a_gate([50, 40]).await;
    site.there(|there, _| there.mood.fails = Some("?fields=idBoard,closed".to_owned()));
    site.looks(false).await;
    let item = site.titled("Paint the gate").await;
    let card = item["elsewhere"]["id"].as_str().unwrap().to_owned();
    for its in held(&site.follower.its).values_mut() {
        let Some(along) = its.kept.went.along.remove(&card) else {
            continue;
        };
        its.kept.went.there.remove(&card);
        its.kept.prints.remove(&card);
        let made = brigade_connect::made::Made {
            id: card.clone(),
            ..Default::default()
        };
        let making = brigade_connect::made::Making {
            at: instant(now()),
            card: made,
            files: Some(along.since),
            ..Default::default()
        };
        let id = item["id"].as_str().unwrap().to_owned();
        its.kept.went.making.insert(id, making);
        let connection = item["elsewhere"]["connection"].as_str().unwrap();
        site.with.disk.keep(connection, &site.board, &its.kept).unwrap();
    }
    site.starts_again();
    site.there(|there, _| there.mood.fails = None);
    for _ in 0..2 {
        site.after(61).await;
        site.all_is_there().await;
    }
    let (text, mut names) = site.gate_has();
    names.sort();
    assert_eq!(names, ["quay.png", "tides.txt"]);
    assert!(text.starts_with("As on ![quay.png](https://"), "{text}");
    assert_eq!((site.sent(), site.texts_sent()), (2, 1));
}

/// A file that was here before the owner had files go, by a clock that is ahead, goes along as well: its work item gets its card after that.
#[tokio::test]
async fn one_from_before_the_yes_goes_along_whatever_its_date() {
    let site = that_gives("gives-new-ahead").await;
    site.says(FilesSay::Come(false)).await;
    let item = site.adds("Paint the gate", json!({})).await;
    let id = site.sends("tides.txt", b"high at noon");
    site.adds_ahead(item["number"].as_i64().unwrap(), &id, "tides.txt", A_LITTLE)
        .await;
    let of = (site.rig.team_ref.as_str(), "trello");
    let notes = site
        .rig
        .folds
        .notes_ahead(site.engine(), Some(DANA.to_owned()), of);
    notes.await.unwrap();
    site.says(FilesSay::Both).await;
    in_the_next_second().await;
    let board = json!({"id": site.board, "name": "Ferry app"});
    site.acts(json!({"do": "onto", "id": item["id"], "board": board}))
        .await;
    site.all_is_there().await;
    assert_eq!((site.gate_has().1.len(), site.sent()), (0, 0));
    site.is_past_it();
    site.all_is_there().await;
    assert_eq!(site.gate_has().1, ["tides.txt"]);
}

/// A card does not get into its list there. That is tried again with the look that finds the card changed by somebody else, and never for
/// what Brigade itself did to the card meanwhile.
async fn what_was_not_taken_goes_once_somebody_changes_its_card<T: AtTool>() {
    let site = gives_at::<T>("gives-stuck").await;
    let (card, list) =
        site.there(|there, board| (there.numbered(board, 41), there.list_named(board, "Next up")));
    site.there(|there, _| there.mood.stuck.push(card.clone()));
    let moves = || {
        let written = site.written().into_iter();
        written.filter(|(_, body)| body.get("idList").is_some()).count()
    };
    let item = site.item(41).await["id"].clone();
    site.acts(json!({"do": "move", "id": item, "list": "todo"})).await;
    site.acts(json!({"do": "comment", "id": item, "text": "The first."}))
        .await;
    site.looks(false).await;
    assert_eq!((moves(), site.own_notes(&card).len()), (1, 1));
    let refused = json!([{"number": 41, "why": "refused", "field": "list"}]);
    assert_eq!(site.stands().await["stays"], refused);
    // Its call for our comment has the card read.
    site.follower.heard(&site.board, Some(&card));
    site.looks(false).await;
    site.after(1).await;
    assert_eq!(moves(), 1, "our comment is no change of somebody else's");

    site.adds_a_file(41, "tides.txt", b"high at noon").await;
    site.all_is_there().await;
    for _ in 0..2 {
        site.after(1).await;
    }
    assert_eq!(site.hang_names(41), ["tides.txt"]);
    assert_eq!(moves(), 1, "nor is our file");

    // One that the card does not take changes nothing there, and hides no change of somebody else's.
    site.there(|there, _| there.mood.takes_up_to = Some(400));
    site.adds_a_file(41, "film.mov", &[7; 500]).await;
    site.all_is_there().await;
    let changes = |day: &str| site.there(|there, board| there.set(board, &card, KIM, "due", json!(day)));
    changes("2027-01-04T12:00:00.000Z");
    site.after(1).await;
    site.looks(false).await;
    assert_eq!(moves(), 2);
    site.after(1).await;
    assert_eq!((moves(), site.stands().await["stays"].clone()), (2, refused));

    site.there(|there, _| there.mood.stuck.clear());
    changes("2027-01-05T12:00:00.000Z");
    site.after(1).await;
    site.looks(false).await;
    assert_eq!(site.card(&card)["idList"], json!(list));
    assert_eq!(site.stands().await["stays"], Value::Null);
}

/// The tool is off for the team, a text, a comment, a file and new work wait under a yes that stands, and an owner takes it back. Nothing of it
/// goes: not when the tool is on again, and not under a new yes.
async fn what_waited_while_it_was_off_never_goes<T: AtTool>() {
    let site = gives_at::<T>("gives-off").await;
    site.new_work_goes(true).await;
    let turns = async |is_on: bool| {
        let (team, name) = (site.rig.team_ref.clone(), ITS_SWITCH.name.to_owned());
        let act = Act::Trial(team, name, is_on.then_some(For::Everybody), BTreeSet::new());
        let browser = Some(DANA.to_owned());
        site.engine().app(AppAsk::Act { browser, act }).await.unwrap();
    };
    let went = || (site.written().len(), site.asked_for());
    let writes = async |title: &str, number: i64| {
        let item = site.item(number).await;
        let (item, was) = (&item["id"], &item["title"]);
        let text = format!("{title}: look at it.");
        site.acts(json!({"do": "comment", "id": item, "text": text}))
            .await;
        site.acts(json!({"do": "edit", "id": item, "title": {"was": was, "is": title}}))
            .await;
        site.adds_a_file(number, &format!("{title}.png"), &picture(20))
            .await;
        site.adds(&format!("New: {title}"), json!({})).await;
    };
    let is_there = |title: &str, number: i64| {
        let card = site.there(|there, board| there.numbered(board, number));
        let text = format!("{title}: look at it.");
        (
            site.own_notes(&card).iter().any(|note| note.contains(&text)),
            site.card(&card)["name"] == title,
            !site.hang(number).is_empty(),
            site.cards_titled(&format!("New: {title}")).len(),
        )
    };

    turns(false).await;
    let before = went();
    writes("Waited", 41).await;
    site.after(1).await;
    assert_eq!(went(), before, "nothing goes while it is off");
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
    })
    .await;
    turns(true).await;
    site.after(1).await;
    site.after(6).await;
    assert_eq!(went(), before, "on again, with no yes");
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (true, true), None)
    })
    .await;
    site.new_work_goes(true).await;
    site.after(1).await;
    site.after(6).await;
    assert_eq!(went(), before, "with a new yes");
    assert_eq!(is_there("Waited", 41), (false, false, false, 0));

    // All of the four go that are from after it.
    writes("Later", 12).await;
    site.after(1).await;
    site.after(1).await;
    assert_eq!(is_there("Later", 12), (true, true, true, 1));
    assert_eq!(is_there("Waited", 41), (false, false, false, 0));
}
