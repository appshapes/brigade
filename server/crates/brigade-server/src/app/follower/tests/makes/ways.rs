//! Ways to a second card of a work item, or to the card of another one, that somebody found by reading: none of them is one any more.

use brigade_connect::made::Making;

use super::*;
use crate::app::asked::{Asked, Open, Then, Whose};

impl Site {
    fn the_card(&self, title: &str) -> String {
        self.cards_titled(title)[0]["id"].as_str().unwrap().to_owned()
    }

    /// A card is made for a new work item, and its answer is lost.
    async fn lost(&self, title: &str) -> (Value, String) {
        let item = self.adds(title, json!({})).await;
        self.there(|there, _| there.mood.makes_and_loses = 1);
        self.looks(false).await;
        (item, self.the_card(title))
    }

    /// The answer comes, and the look after it does not: the server knows whose card it is, and the work item does not.
    async fn answered(&self, title: &str) -> (Value, String) {
        let item = self.adds(title, json!({})).await;
        self.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
        self.looks(false).await;
        self.there(|there, _| there.mood.fails = None);
        let card = self.the_card(title);
        assert!(self.with.disk.asking.now().known[&card].is_some());
        (item, card)
    }

    /// A server of before this looks once, which knows nothing of what is asked for, and then this one goes on.
    async fn has_an_older_one(&mut self, meanwhile: impl AsyncFnOnce(&Self)) {
        let file = self.with.disk.directory().join("asked.json");
        let had = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        self.starts_again();
        self.follower.is_older.store(true, Ordering::Relaxed);
        self.after(1).await;
        meanwhile(self).await;
        std::fs::write(&file, had).unwrap();
        self.starts_again();
    }

    async fn nothing_goes_there(&self) {
        self.owner(|browser, team, tool, board| {
            ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
        })
        .await;
    }

    /// Whoever has it, by the title of the work item.
    async fn has_it(&self, card: &str) -> Vec<String> {
        let whose = self.whose(card).await.into_iter();
        whose.map(|(_, title, _)| title).collect()
    }
}

/// What can hide the card is done while nobody knows of it, and nothing says there is none: no second one is asked for, and that is said.
#[tokio::test]
async fn what_can_hide_a_card_is_not_taken_for_none() {
    for how in ["its list", "the account", "the board"] {
        for takes in [false, true] {
            let name = format!("ways-hides-{}-{takes}", how.replace(' ', "-"));
            let site = Site::with_new_work(&name).await;
            let other = site.at.with(|there| there.add("labels", "Private", KIM));
            let (item, card) = site.lost("Paint the gate").await;
            site.there(|there, board| {
                there.takes_history = takes;
                match how {
                    "its list" => there.moves_list(board, &card, &other, KIM),
                    // It was off the board for a while, and what the account made there meanwhile is told no more.
                    "the account" => there.add_again(board, KIM),
                    _ => {
                        there.closes(board, true, KIM);
                        there.closes(board, false, KIM);
                    }
                }
                if how != "its list" || takes {
                    let made = there.history.get_mut(board).unwrap();
                    made.retain(|entry| entry["type"] != "createCard" || entry["data"]["card"]["id"] != card);
                }
                if how != "its list" {
                    let all = there.boards.get_mut(board).unwrap()["cards"].as_array_mut();
                    all.unwrap().retain(|one| one["id"] != card);
                }
                let gone = there.take_off(&other);
                there.hidden.insert(other.clone(), gone);
            });
            site.settles_down().await;
            assert_eq!(site.asked_for(), 1, "{how}, takes its history {takes}");
            // Where Trello still names it under its first board, it is found.
            let its = site.now_of(&item).await["elsewhere"]["id"].clone();
            let unclear = site.with.disk.asking.now().unclear;
            assert!(
                its == card.as_str() || unclear.len() == 1,
                "{how}, {takes}: {its}"
            );
            // One that the account was put on again waits for its owner, and says that.
            let cut = site.stands().await["cut"]["is"].clone();
            let is_said = if how == "the account" {
                cut == "added_again"
            } else {
                site.unclear().await.len() == unclear.len()
            };
            assert!(is_said, "{how}, {takes}: {cut}");
            assert_eq!(its == card.as_str(), how == "its list" && !takes);
        }
    }
}

/// An older server brought the card as a work item of its own. Then nothing goes there any more, or the one that it was made for stays here, or
/// has ended: the card is that one's only.
#[tokio::test]
async fn a_card_that_another_has_is_given_to_nobody_else() {
    each_at_once(
        ["nothing", "nothing goes there", "stays here", "has ended"],
        async |how| {
            let mut site = Site::with_new_work(&format!("ways-both-{}", how.replace(' ', "-"))).await;
            let (item, card) = site.lost("Paint the gate").await;
            let id = &item["id"];
            site.has_an_older_one(async |site| match how {
                "nothing goes there" => site.nothing_goes_there().await,
                "stays here" => site.acts(json!({"do": "onto", "id": id, "board": null})).await,
                "has ended" => site.acts(json!({"do": "state", "id": id, "is": "dropped"})).await,
                _ => {}
            })
            .await;
            site.settles_down().await;
            site.there(|there, board| there.set(board, &card, KIM, "name", json!("Paint the old gate")));
            site.after(1).await;
            assert_eq!(site.has_it(&card).await, ["Paint the old gate"], "{how}");
            assert_eq!(site.now_of(&item).await["elsewhere"], Value::Null, "{how}");
        },
    )
    .await;
}

/// The one that the card was made for says that nobody knows whether it has one, with nobody doing anything for that.
#[tokio::test]
async fn what_another_has_by_now_is_said_by_itself() {
    let mut site = Site::with_new_work("ways-said").await;
    let (item, _) = site.lost("Paint the gate").await;
    site.has_an_older_one(async |_| {}).await;
    site.settles_down().await;
    assert_eq!(site.now_of(&item).await["elsewhere"], Value::Null);
    let unclear: Vec<i64> = site.unclear().await.into_keys().collect();
    assert_eq!(unclear, [item["number"].as_i64().unwrap()]);
}

/// Somebody archives the card that its work item does not know yet, and its owner has the archived cards of that board come.
#[tokio::test]
async fn an_answered_card_does_not_come_with_the_archived_ones() {
    each_at_once([false, true], async |is_off| {
        let site = Site::with_new_work(&format!("ways-archived-{is_off}")).await;
        let its = site.stands().await["archived"].clone();
        let all = usize::try_from(its["can_come"].as_u64().unwrap()).unwrap();
        let (item, card) = site.answered("Paint the gate").await;
        if is_off {
            site.nothing_goes_there().await;
        }
        site.there(|there, board| there.set(board, &card, KIM, "closed", json!(true)));
        site.brings_the_archived(all).await.unwrap();
        let reads = Archived(Archive::of(&site, 9), site.remembers());
        assert_eq!(site.rig.works(&site.board, &reads).await, None);
        site.settles_down().await;
        assert_eq!(site.has_it(&card).await, ["Paint the gate"], "off {is_off}");
        assert_eq!(site.now_of(&item).await["elsewhere"]["id"], card, "off {is_off}");
    })
    .await;
}

/// Whose card it is stands in the server's own file. What is remembered of the board goes: it is let go of while the server has no account at
/// Trello, and brought again, or its file is lost.
#[tokio::test]
async fn whose_card_it_is_outlasts_what_is_remembered_of_its_board() {
    each_at_once(["let go of", "lost"], async |how| {
        let mut site = Site::with_new_work(&format!("ways-known-{}", how.len())).await;
        let (item, card) = site.answered("Paint the gate").await;
        if how == "lost" {
            let work = site.engine().here().await.unwrap().remove(0);
            let name = format!("{}-{}.json", work.connection, work.board);
            std::fs::write(site.with.disk.directory().join(name), "{").unwrap();
            site.starts_again();
            site.settles_down().await;
            assert_eq!(site.now_of(&item).await["elsewhere"]["id"], card);
        } else {
            site.owner(ConnectionAsk::LetGo).await;
            let without = WithoutTrello(Arc::clone(&site.with.disk));
            assert_eq!(site.rig.works(&site.board, &without).await, None);
            // It is told as it goes, so the board that is brought again finds it there.
            assert_eq!(site.now_of(&item).await["elsewhere"]["id"], card);
            let board = site.board.clone();
            site.brings(&board).await;
            site.settles_down().await;
        }
        assert_eq!(site.has_it(&card).await, ["Paint the gate"], "{how}");
        assert_eq!(site.asked_for(), 1, "{how}");
    })
    .await;
}

/// A board that is let go of while the server has no account at Trello any more.
struct WithoutTrello(Arc<Disk>);

impl Reads for WithoutTrello {
    async fn read(&self, _: &AtWork, _: BTreeSet<String>) -> Result<Arc<Reading>, Held> {
        Err(Held::NoAccount)
    }

    async fn archive(&self, _: &AtWork, _: Option<&[String]>) -> Result<Source, Held> {
        Err(Held::NoAccount)
    }

    async fn asked(&self, of: &AtWork) -> Result<Unsettled, Held> {
        super::super::super::makes::asked(&self.0, None::<&Trello>, of).await
    }
}

/// The file of what is asked for is gone at a start: nobody knows of what is meant for the board, whenever that was said, and all else goes on.
#[tokio::test]
async fn a_file_that_is_gone_is_said() {
    each_at_once([false, true], async |is_older_word| {
        let mut site = Site::with_new_work(&format!("ways-gone-{is_older_word}")).await;
        let onto = json!({"id": site.board, "name": "Ferry app"});
        let item = site.adds("Paint the gate", json!({"onto": onto})).await;
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        if is_older_word {
            // Its word is from before the owner's yes by then, so nothing is due.
            site.nothing_goes_there().await;
            let team = site.rig.team_ref.clone();
            let yes = ConnectionAsk::WriteBack(
                Some(DANA.to_owned()),
                team,
                "trello",
                site.board.clone(),
                (true, false),
                None,
            );
            in_the_next_second().await;
            site.engine().connection(yes).await.unwrap();
        }
        std::fs::remove_file(site.with.disk.directory().join("asked.json")).unwrap();
        in_the_next_second().await;
        site.starts_again();
        site.settles_down().await;
        site.acts(json!({"do": "onto", "id": item["id"], "board": onto}))
            .await;
        site.settles_down().await;
        assert_eq!(site.asked_for(), 1, "{is_older_word}");
        let unclear: Vec<i64> = site.unclear().await.into_keys().collect();
        assert_eq!(unclear, [item["number"].as_i64().unwrap()], "{is_older_word}");
        site.adds("Oil the hinges", json!({"onto": onto})).await;
        site.settles_down().await;
        assert_eq!(site.cards_titled("Oil the hinges").len(), 1, "{is_older_word}");
    })
    .await;
}

/// The team lets go of a board while everybody waits for the answer of another one. That takes seconds, and it ends: here the turn never
/// comes.
#[tokio::test]
async fn a_board_goes_though_another_has_the_turn() {
    let site = Site::with_new_work("ways-turn").await;
    let _turn = site.with.disk.asking.turn().await;
    site.owner(ConnectionAsk::LetGo).await;
    let kept = site.remembers();
    let leaves = tokio::time::timeout(Duration::from_secs(120), site.rig.works(&site.board, &kept));
    assert_eq!(leaves.await.expect("it waits for no turn for good"), None);
}

/// The server has another account by now, and cannot read what it asked for with the one before. The card of that one is known for ours all the
/// same: it does not come with a board that is brought, and a person's does.
#[tokio::test]
async fn a_card_of_the_account_before_is_no_strangers() {
    let mut site = Site::with_new_work("ways-account-before").await;
    let (_, card) = site.lost("Paint the gate").await;
    let other = site.there(|there, board| {
        let other = there.add("labels", "Quays", KIM);
        let list = there.boards[&other]["lists"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        there.moves_to(board, &card, (&other, &list), KIM);
        there.make(&other, &list, KIM, "Oil the hinges");
        there.account = Some("aaaaaaaaaaaaaaaaaaaaaa77".to_owned());
        for board in there.boards.values_mut() {
            let all = board["memberships"].as_array_mut().unwrap();
            all.push(json!({"idMember": "aaaaaaaaaaaaaaaaaaaaaa77", "memberType": "normal"}));
        }
        other
    });
    let file = site.with.disk.directory().join("asked.json");
    let had = std::fs::read(&file).unwrap();
    std::fs::write(&file, "{").unwrap();
    site.with.trello = Arc::new(Trello::new(setting(&site.at)));
    site.starts_again();
    site.brings(&other).await;
    site.after(1).await;
    assert_eq!(site.has_it(&card).await, Vec::<String>::new());
    let theirs = site.titled("Oil the hinges").await;
    assert_eq!(theirs["elsewhere"]["board"], "Quays");
    std::fs::write(&file, had).unwrap();
    site.settles_down().await;
    // Its first board waits for its owner, because the account was put on it anew, and says the rest once that is done.
    let unclear = site.with.disk.asking.now().unclear.len();
    assert_eq!((unclear, site.asked_for()), (1, 1));
}

/// Somebody has it stay here while no answer came for its card, the file is lost, and then somebody means it for the board again.
#[tokio::test]
async fn what_was_to_stay_here_is_not_known_either() {
    let mut site = Site::with_new_work("ways-stay-here").await;
    let (item, _) = site.lost("Paint the gate").await;
    site.acts(json!({"do": "onto", "id": item["id"], "board": null}))
        .await;
    std::fs::remove_file(site.with.disk.directory().join("asked.json")).unwrap();
    in_the_next_second().await;
    site.starts_again();
    site.settles_down().await;
    assert_eq!(site.unclear().await.len(), 0, "nobody asks for one");
    let onto = json!({"id": site.board, "name": "Ferry app"});
    site.acts(json!({"do": "onto", "id": item["id"], "board": onto}))
        .await;
    site.settles_down().await;
    assert_eq!((site.unclear().await.len(), site.asked_for()), (1, 1));
}

impl Site {
    /// The file of what is asked for is taken away and the server is started: it begins another one.
    async fn loses_its_file(&mut self) {
        std::fs::remove_file(self.with.disk.directory().join("asked.json")).unwrap();
        in_the_next_second().await;
        self.starts_again();
    }
}

/// A request is on its way when the file is lost. The new file knows nothing of it, so the next one is asked for at once, and gets the
/// card of the first.
#[tokio::test]
async fn a_card_that_was_on_its_way_when_the_file_was_lost() {
    let mut site = Site::with_new_work("ways-late").await;
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_after = Some(10));
    site.looks(false).await;
    assert_eq!(
        (site.asked_for(), site.cards_titled("Paint the gate").len()),
        (1, 0)
    );
    site.loses_its_file().await;
    site.looks(true).await;
    let second = site.adds("Oil the hinges", json!({})).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    site.made_before(15);
    site.there(|there, _| there.comes_late());
    let card = site.the_card("Paint the gate");
    site.settles_down().await;
    assert_ne!(site.now_of(&second).await["elsewhere"]["id"], card.as_str());
}

/// No answer came, the file is lost while the work item is not open or is meant for another board, and then it is meant for this one again.
#[tokio::test]
async fn what_was_not_open_when_the_file_was_lost() {
    let wrong = std::cell::RefCell::new(Vec::new());
    each_at_once(["later", "done", "dropped", "another board"], async |how| {
        let mut site = Site::with_new_work(&format!("ways-{}", how.replace(' ', "-"))).await;
        let (item, _) = site.lost("Paint the gate").await;
        let id = &item["id"];
        if how == "another board" {
            let other = site.at.with(|there| there.add("labels", "Quays", KIM));
            site.acts(json!({"do": "onto", "id": id, "board": {"id": other, "name": "Quays"}}))
                .await;
        } else {
            site.acts(json!({"do": "state", "id": id, "is": how})).await;
        }
        site.loses_its_file().await;
        site.settles_down().await;
        assert_eq!(site.asked_for(), 1, "{how}");
        if how == "another board" {
            let onto = json!({"id": site.board, "name": "Ferry app"});
            site.acts(json!({"do": "onto", "id": id, "board": onto})).await;
        } else {
            site.acts(json!({"do": "state", "id": id, "is": "open"})).await;
        }
        site.settles_down().await;
        if site.asked_for() != 1 {
            wrong.borrow_mut().push(how);
        }
    })
    .await;
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The account is taken off a board that everybody can read, and stays off it: its history can be read, and nobody was added.
#[tokio::test]
async fn the_account_is_off_a_public_board() {
    let site = Site::with_new_work("ways-public").await;
    let quays = site.has_another("Quays").await;
    let (item, _) = site.lost("Paint the gate").await;
    site.there(|there, board| {
        there.boards.get_mut(board).unwrap()["prefs"]["permissionLevel"] = json!("public");
        let all = there.boards.get_mut(board).unwrap()["memberships"].as_array_mut();
        all.unwrap()
            .retain(|one| one["idMember"] != crate::gateway::trello::ACCOUNT);
        there.off_public.insert(board.to_owned());
    });
    site.settles_down().await;
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": quays, "name": "Quays"}}))
        .await;
    site.settles_down().await;
    assert_eq!(site.asked_for(), 1);
}

/// The work item takes no more changes before it knows its card, and its last one says another board: neither board says anything.
#[tokio::test]
async fn one_that_is_full_and_meant_for_another_board() {
    let site = Site::with_new_work("ways-full").await;
    let quays = site.has_another("Quays").await;
    let item = site.adds("Paint the gate", json!({})).await;
    let note = json!({"do": "comment", "id": item["id"], "text": "On it."});
    for _ in 1..1985 {
        site.acts(note.clone()).await;
    }
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    assert_eq!(site.asked_for(), 1);
    for _ in 0..13 {
        site.acts(note.clone()).await;
    }
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": quays, "name": "Quays"}}))
        .await;
    site.settles_down().await;
    let boards = site.followed().await["boards"].clone();
    let whys = boards.as_array().unwrap().iter().flat_map(|board| {
        let stays = board["stays"].as_array().into_iter().flatten();
        stays.filter(|one| one["number"] == item["number"])
    });
    // Not that it waits: that would never be over.
    assert_eq!(whys.map(|one| &one["why"]).collect::<Vec<_>>(), ["full"]);
}

/// The answer had come and the look after it had not when the file is lost. The next one is asked for on another board, and gets that card.
#[tokio::test]
async fn a_card_that_was_answered_for_when_the_file_was_lost() {
    let mut site = Site::with_new_work("ways-answered").await;
    let quays = site.has_another("Quays").await;
    let (_, card) = site.answered("Paint the gate").await;
    // The board's own look goes on failing for these minutes.
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.loses_its_file().await;
    site.looks(true).await;
    let second = site.adds("Oil the hinges", json!({})).await;
    site.acts(json!({"do": "onto", "id": second["id"], "board": {"id": quays, "name": "Quays"}}))
        .await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(true).await;
    site.looks(true).await;
    site.there(|there, _| there.mood.fails = None);
    site.settles_down().await;
    assert_ne!(site.now_of(&second).await["elsewhere"]["id"], card.as_str());
}

/// The card is there and its board is paused before it was read, and the work item is meant for another board: it is not silent.
#[tokio::test]
async fn a_paused_board_has_its_card() {
    let wrong = std::cell::RefCell::new(Vec::new());
    each_at_once(["nothing", "archived", "deleted", "taken away"], async |how| {
        let site = Site::with_new_work(&format!("ways-paused-{}", how.replace(' ', "-"))).await;
        let quays = site.has_another("Quays").await;
        let (item, card) = site.answered("Paint the gate").await;
        site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
            .await;
        site.there(|there, board| match how {
            "archived" => there.set(board, &card, KIM, "closed", json!(true)),
            "deleted" => there.delete(board, &card, KIM),
            "taken away" => {
                let other = there.add("labels", "Private", KIM);
                let list = there.boards[&other]["lists"][0]["id"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                there.moves_to(board, &card, (&other, &list), KIM);
                let gone = there.take_off(&other);
                there.hidden.insert(other, gone);
            }
            _ => {}
        });
        site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": quays, "name": "Quays"}}))
            .await;
        site.settles_down().await;
        let (now, unclear) = (site.now_of(&item).await, site.unclear().await);
        if now["elsewhere"]["id"] != card.as_str() && unclear.is_empty() {
            wrong.borrow_mut().push(how);
        }
    })
    .await;
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// After a lost file each older one is asked about once: whoever has a card made for it gets it, and the question does not come back.
#[tokio::test]
async fn it_is_asked_once_after_the_file_was_lost() {
    let mut site = Site::with_new_work("ways-once").await;
    // The team has asked for one before.
    site.adds("Oil the hinges", json!({})).await;
    site.looks(false).await;
    site.there(|there, _| there.mood.makes_none = 1);
    let item = site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    site.loses_its_file().await;
    site.settles_down().await;
    assert_eq!(site.unclear().await.len(), 1);
    site.says_make_one(&item, (&site.board, "Ferry app")).await;
    let now = site.now_of(&item).await;
    assert!(now["elsewhere"]["id"].is_string(), "{now}");
    site.settles_down().await;
    assert!(site.unclear().await.is_empty());
}

/// No answer came, new work goes there no more, and the whole folder is gone. Then it goes there again, by a new yes or by a word of its own: the new
/// one says nothing of what was asked for before it.
#[tokio::test]
async fn the_folder_is_gone_and_the_word_is_a_new_one() {
    each_at_once([true, false], async |is_yes| {
        let mut site = Site::with_new_work(&format!("ways-both-{is_yes}")).await;
        let item = if is_yes {
            let onto = json!({"id": site.board, "name": "Ferry app"});
            site.adds("Paint the gate", json!({"onto": onto})).await
        } else {
            site.adds("Paint the gate", json!({})).await
        };
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        let onto = |board: Value| json!({"do": "onto", "id": item["id"], "board": board});
        site.acts(onto(Value::Null)).await;
        std::fs::remove_dir_all(site.with.disk.directory()).unwrap();
        in_the_next_second().await;
        site.starts_again();
        site.settles_down().await;
        site.acts(onto(json!({"id": site.board, "name": "Ferry app"})))
            .await;
        site.settles_down().await;
        assert_eq!(site.asked_for(), 1, "a second card");
        let number = item["number"].as_i64().unwrap();
        assert!(site.unclear().await.contains_key(&number));
    })
    .await;
}

/// No answer came, an owner lets go of the board while Trello is silent, and then the whole folder of what the server remembers is gone. It is
/// asked about all the same when the board is here again.
#[tokio::test]
async fn the_folder_is_gone_after_its_board_was_let_go_of() {
    let mut site = Site::with_new_work("ways-folder").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    site.owner(ConnectionAsk::LetGo).await;
    let directory = site.with.disk.directory().to_owned();
    std::fs::remove_dir_all(&directory).unwrap();
    site.starts_again();
    assert_eq!(site.rig.works(&site.board, &site.remembers()).await, None);
    site.brings(&site.board).await;
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (true, false), None)
    })
    .await;
    site.settles_down().await;
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": site.board, "name": "Ferry app"}}))
        .await;
    site.settles_down().await;
    assert_eq!(site.asked_for(), 1, "a second card");
    assert!(
        site.unclear()
            .await
            .contains_key(&item["number"].as_i64().unwrap())
    );
}

/// On a server that never asked for a card nobody is asked whether there is one, however old the word is: a member's machine can have the
/// newer plugin first.
#[tokio::test]
async fn the_first_one_of_all_is_asked_about_by_nobody() {
    let mut site = Site::with_new_work("ways-first").await;
    let onto = json!({"id": site.board, "name": "Ferry app"});
    let item = site.adds("Paint the gate", json!({"onto": onto})).await;
    std::fs::remove_file(site.with.disk.directory().with_extension("asked")).unwrap();
    site.loses_its_file().await;
    site.settles_down().await;
    assert!(site.unclear().await.is_empty());
    assert!(site.now_of(&item).await["elsewhere"]["id"].is_string());
}

/// The file of the board is lost, and the server's own cannot be read when it starts. That one is mended while the server runs: it knows again
/// whose card that is, and so does the board.
#[tokio::test]
async fn the_file_is_mended_while_the_server_runs() {
    let mut site = Site::with_new_work("ways-mended").await;
    let (item, card) = site.answered("Paint the gate").await;
    let had = site.starts_unread().await;
    let directory = site.with.disk.directory().to_owned();
    site.looks(true).await;
    assert!(site.now_of(&item).await["elsewhere"].is_null());
    std::fs::write(directory.join("asked.json"), had).unwrap();
    site.settles_down().await;
    assert_eq!(site.now_of(&item).await["elsewhere"]["id"], card.as_str());
    assert_eq!(site.asked_for(), 1);
}

/// Nobody knows whether it has a card on the board that was asked, and somebody says that it goes to another one, to which nothing may go yet.
/// That says it once something may, though what was meant for it before is to have no card by itself.
#[tokio::test]
async fn it_is_meant_for_a_board_that_nothing_went_to() {
    let mut site = Site::with_new_work("ways-elsewhere").await;
    let quays = site.has_another("Quays").await;
    let changes = |to: bool| {
        let board = quays.clone();
        move |browser, team, tool, _| ConnectionAsk::WriteBack(browser, team, tool, board, (to, false), None)
    };
    let (item, _) = site.lost("Paint the gate").await;
    site.owner(changes(false)).await;
    site.loses_its_file().await;
    site.settles_down().await;
    let number = item["number"].as_i64().unwrap();
    assert!(site.unclear().await.contains_key(&number));
    let onto = json!({"id": quays, "name": "Quays"});
    site.acts(json!({"do": "onto", "id": item["id"], "board": onto}))
        .await;
    in_the_next_second().await;
    site.settles_down().await;
    site.owner(changes(true)).await;
    site.settles_down().await;
    let boards = site.followed().await["boards"].clone();
    let its = { boards.as_array().unwrap().iter() }.find(|board| board["name"] == "Quays");
    assert_eq!(its.unwrap()["stays"][0]["why"], "unclear");
    assert_eq!(site.asked_for(), 1);
}

/// No answer came, an owner has new work go there no more, the file is lost, and then somebody says of that one that it goes there.
#[tokio::test]
async fn new_work_goes_there_no_more_when_the_file_was_lost() {
    let mut site = Site::with_new_work("ways-no-more").await;
    let (item, _) = site.lost("Paint the gate").await;
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::NewWork(browser, team, tool, board, (Some(false), None))
    })
    .await;
    site.loses_its_file().await;
    site.settles_down().await;
    let board = json!({"id": site.board, "name": "Ferry app"});
    site.acts(json!({"do": "onto", "id": item["id"], "board": board}))
        .await;
    site.settles_down().await;
    assert_eq!(site.asked_for(), 1, "a second card");
    assert!(
        site.unclear()
            .await
            .contains_key(&item["number"].as_i64().unwrap())
    );
}

/// No answer came, and the team lets go of the board and brings it again while the server's file cannot be read. What was made here before the new
/// yes is to have no card by itself, so the board has nothing to do when it is found out that nobody knows of that one.
#[tokio::test]
async fn its_board_was_brought_again_meanwhile() {
    let mut site = Site::with_new_work("ways-again").await;
    let (item, card) = site.lost("Paint the gate").await;
    let file = site.with.disk.directory().join("asked.json");
    let had = std::fs::read(&file).unwrap();
    std::fs::write(&file, "{").unwrap();
    site.starts_again();
    site.owner(ConnectionAsk::LetGo).await;
    assert_eq!(site.rig.works(&site.board, &site.remembers()).await, None);
    std::fs::write(&file, had).unwrap();
    site.starts_again();
    // The account does not see the card any more, and nothing tells where it went.
    site.there(|there, board| {
        there.takes_history = true;
        let other = there.add("labels", "Private", KIM);
        let list = there.boards[&other]["lists"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        there.moves_to(board, &card, (&other, &list), KIM);
        let gone = there.take_off(&other);
        there.hidden.insert(other, gone);
    });
    site.brings(&site.board).await;
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (true, false), None)
    })
    .await;
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::NewWork(browser, team, tool, board, (Some(true), None))
    })
    .await;
    site.looks(true).await;
    site.settles_down().await;
    assert!(
        { site.unclear().await }.contains_key(&item["number"].as_i64().unwrap()),
        "nobody knows of it, and nothing says so"
    );
    assert_eq!(site.asked_for(), 1);
}

/// No answer came, the board is paused or was closed there when the file is lost, and then the work item is meant for another board.
#[tokio::test]
async fn its_board_was_not_looked_at_when_the_file_was_lost() {
    let wrong = std::cell::RefCell::new(Vec::new());
    each_at_once(["paused", "closed"], async |how| {
        let mut site = Site::with_new_work(&format!("ways-unlooked-{how}")).await;
        let quays = site.has_another("Quays").await;
        let (item, _) = site.lost("Paint the gate").await;
        if how == "paused" {
            site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
                .await;
        } else {
            site.there(|there, board| there.closes(board, true, KIM));
        }
        site.loses_its_file().await;
        site.settles_down().await;
        site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": quays, "name": "Quays"}}))
            .await;
        site.settles_down().await;
        if site.asked_for() != 1 {
            wrong.borrow_mut().push(how);
        }
    })
    .await;
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Nobody knows whether it has a card, and it is put off. The file is lost at any time after that, and then it is open again.
#[tokio::test]
async fn what_nobody_knew_of_is_forgotten_with_the_file() {
    let wrong = std::cell::RefCell::new(Vec::new());
    each_at_once(["open", "later"], async |how| {
        let mut site = Site::with_new_work(&format!("ways-forgotten-{how}")).await;
        let (item, card) = site.lost("Paint the gate").await;
        site.there(|there, board| {
            there.closes(board, true, KIM);
            there.closes(board, false, KIM);
            let made = there.history.get_mut(board).unwrap();
            made.retain(|entry| entry["type"] != "createCard" || entry["data"]["card"]["id"] != card);
        });
        site.settles_down().await;
        assert_eq!(site.with.disk.asking.now().unclear.len(), 1);
        site.acts(json!({"do": "state", "id": item["id"], "is": how}))
            .await;
        for _ in 0..3 {
            site.settles_down().await;
        }
        site.loses_its_file().await;
        site.settles_down().await;
        site.acts(json!({"do": "state", "id": item["id"], "is": "open"}))
            .await;
        site.settles_down().await;
        if site.asked_for() != 1 {
            wrong.borrow_mut().push(how);
        }
    })
    .await;
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A session's machine has a clock that is ahead, and the server's file is lost after its answer was: the work item was there before that by the
/// order of things, whatever its time says. One that is made after the loss gets its card.
#[tokio::test]
async fn a_clock_is_ahead_when_the_file_is_lost() {
    each_at_once([0, 3600], async |ahead| {
        let mut site = Site::with_new_work(&format!("ways-ahead-{ahead}")).await;
        site.rig
            .pushes(|who, board| {
                who.at = instant(now());
                who.at.seconds += ahead;
                let set = brigade_board::change::Fields {
                    title: Some("Paint the gate".to_owned()),
                    list: Some("todo".to_owned()),
                    ..Default::default()
                };
                who.add_numbered(board, 10_950, set).unwrap()
            })
            .await;
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        site.loses_its_file().await;
        site.settles_down().await;
        assert_eq!((ahead, site.asked_for()), (ahead, 1), "a second card");
        assert!(site.unclear().await.contains_key(&10_950));
        let new = site.adds("Oil the hinges", json!({})).await;
        site.settles_down().await;
        assert!(site.now_of(&new).await["elsewhere"]["id"].is_string());
    })
    .await;
}

/// The answer came, and from then on its board alone cannot be read. The work item is meant for another board by then, which says that it waits.
#[tokio::test]
async fn the_board_of_its_card_cannot_be_read() {
    let site = Site::with_new_work("ways-first-board").await;
    let quays = site.has_another("Quays").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    let first = site.board.clone();
    site.there(|there, _| there.mood.fails = Some(format!("/1/boards/{first}")));
    let onto = json!({"id": quays, "name": "Quays"});
    site.acts(json!({"do": "onto", "id": item["id"], "board": onto}))
        .await;
    site.settles_down().await;
    assert_eq!(site.said_of(&item).await, ["waits"]);
    site.there(|there, _| there.mood.fails = None);
    site.settles_down().await;
    assert!(site.now_of(&item).await["elsewhere"]["id"].is_string());
    assert!(site.said_of(&item).await.is_empty());
    assert_eq!(site.asked_for(), 1);
}

/// As when the file is mended while the server runs, with the board of the card paused meanwhile: it knows its card, however the board goes on, and
/// also while it does not.
#[tokio::test]
async fn the_file_is_mended_while_its_board_is_paused() {
    each_at_once(
        ["goes on", "goes on after another card", "stays paused"],
        async |how| {
            let mut site = Site::with_new_work(&format!("ways-paused-{}", how.len())).await;
            let quays = site.has_another("Quays").await;
            let (item, card) = site.answered("Paint the gate").await;
            let had = site.starts_unread().await;
            let pauses = |is: bool| {
                move |browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is)
            };
            site.owner(pauses(true)).await;
            site.looks(true).await;
            std::fs::write(site.with.disk.directory().join("asked.json"), had).unwrap();
            site.settles_down().await;
            let onto = json!({"id": quays, "name": "Quays"});
            if how != "stays paused" {
                if how != "goes on" {
                    site.adds("Oil the hinges", json!({"onto": onto})).await;
                    site.settles_down().await;
                }
                site.owner(pauses(false)).await;
            }
            site.settles_down().await;
            assert_eq!(
                site.now_of(&item).await["elsewhere"]["id"],
                card.as_str(),
                "{how}"
            );
        },
    )
    .await;
}

/// The second file cannot be read, a request is open, and Trello is down: the board goes all the same.
#[tokio::test]
async fn a_board_goes_though_the_second_file_cannot_be_read() {
    let mut site = Site::with_new_work("ways-goes").await;
    let (item, _) = site.lost("Paint the gate").await;
    std::fs::write(site.with.disk.directory().with_extension("asked"), "{").unwrap();
    site.starts_again();
    site.there(|there, _| there.mood.is_down = true);
    site.owner(ConnectionAsk::LetGo).await;
    assert_eq!(site.rig.works(&site.board, &site.remembers()).await, None);
    let asked = site.with.disk.asking.now();
    let open = asked.open.expect("it is still open");
    assert!(open.is_let_go && item["id"] == open.item.as_str());
}

/// Something keeps a work item from its card that nobody thought of: here the server holds that it was given one, of which nothing is there. It says
/// after some minutes that it has none and that nobody knows why, and one press gives it one.
#[tokio::test]
async fn whatever_keeps_it_from_its_card_it_says_so() {
    let site = Site::with_new_work("ways-silent").await;
    let work = site.with.engine.followed().await.unwrap().remove(0);
    site.there(|there, _| there.mood.is_down = true);
    let item = site.adds("Paint the gate", json!({})).await;
    let mut since = instant(now());
    since.seconds -= 1000;
    let card = format!("{:08x}0000000000000009", since.seconds);
    let mut making = Making::default();
    making.card.id.clone_from(&card);
    let whose = Whose {
        team_ref: site.rig.team_ref.clone(),
        connection: work.connection.clone(),
        board: work.board.clone(),
        on: "Ferry app".to_owned(),
        item: item["id"].as_str().unwrap().to_owned(),
        since,
        making,
    };
    let holds = |asked: &mut Asked| drop(asked.known.insert(card.clone(), Some(whose)));
    site.with.disk.asking.changes(holds).unwrap();
    site.there(|there, _| there.mood.is_down = false);
    site.looks(true).await;
    site.looks(true).await;
    assert_eq!(
        (site.asked_for(), site.said_of(&item).await.len()),
        (0, 0),
        "it waits"
    );
    let says = |boards: Vec<Value>| boards[0]["stays"][0].clone();
    assert!(says(site.followed_later(200).await).is_null());
    let said = says(site.followed_later(400).await);
    assert_eq!(
        (&said["why"], &said["number"]),
        (&json!("not_made"), &item["number"])
    );
    assert_eq!(said["on"], "Ferry app");

    let word = |asked_at: &str| {
        let board = json!({"id": site.board, "name": "Ferry app"});
        json!({"do": "onto", "id": item["id"], "board": board, "unclear": asked_at})
    };
    // An answer from before that card was made is none to this, and nobody answers what nobody asked yet.
    site.acts(word("2026-12-30T10:00:00Z")).await;
    site.settles_down().await;
    assert_eq!(site.asked_for(), 0);
    site.acts(word(said["asked_at"].as_str().unwrap())).await;
    site.settles_down().await;
    assert_eq!(site.asked_for(), 1);
    assert!(site.now_of(&item).await["elsewhere"]["id"].is_string());
    assert!(says(site.followed_later(1000).await).is_null());
}

/// Nobody knows whether it has a card on a board that is paused then, and it gets one on another. The paused one says nothing of it any more, though
/// it is not looked at.
#[tokio::test]
async fn a_paused_board_says_nothing_of_one_that_has_its_card() {
    let site = Site::with_new_work("ways-has-one").await;
    let other = site.has_another("Quays").await;
    let (item, _) = site.lost("Paint the gate").await;
    let nobody_knows = |asked: &mut Asked| asked.is_settled(BTreeSet::new(), Then::Unclear);
    site.with.disk.asking.changes(nobody_knows).unwrap();
    site.settles_down().await;
    assert_eq!(site.unclear().await.len(), 1);
    site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
        .await;
    site.says_make_one(&item, (&other, "Quays")).await;
    site.settles_down().await;
    assert_eq!(site.now_of(&item).await["elsewhere"]["board"], "Quays");
    assert!(site.unclear().await.is_empty());
}

/// Both files are damaged, or one is and the folder is gone, and whoever operates the server takes one away after the other, as its log names them.
/// It is asked about all the same.
#[tokio::test]
async fn both_files_are_damaged() {
    each_at_once([true, false], async |is_damaged| {
        let mut site = Site::with_new_work(&format!("ways-damaged-{is_damaged}")).await;
        let _ = site.lost("Paint the gate").await;
        let first = site.with.disk.directory().join("asked.json");
        let second = site.with.disk.directory().with_extension("asked");
        std::fs::write(&second, "{").unwrap();
        if is_damaged {
            std::fs::write(&first, "{").unwrap();
            site.starts_again();
            site.settles_down().await;
            std::fs::remove_file(&first).unwrap();
        } else {
            std::fs::remove_dir_all(site.with.disk.directory()).unwrap();
        }
        in_the_next_second().await;
        site.starts_again();
        site.settles_down().await;
        assert!(
            site.with.disk.asking.is_unread(),
            "the log names the other one now"
        );
        std::fs::remove_file(&second).unwrap();
        site.starts_again();
        site.settles_down().await;
        assert_eq!(
            (site.asked_for(), site.unclear().await.len()),
            (1, 1),
            "{is_damaged}"
        );
    })
    .await;
}

/// Trello is down for some minutes, answers for one, and never for the board, again and again. The work item says that it waits, all the time.
#[tokio::test]
async fn trello_comes_and_goes() {
    let site = Site::with_new_work("ways-flaps").await;
    let item = site.adds("Paint the gate", json!({})).await;
    let begun = instant(now());
    let at = |seconds: i64| Moment {
        seconds: begun.seconds + seconds,
        ..begun
    };
    let (mut came, mut had) = (None, None);
    for minute in 1..24 {
        site.there(|there, board| {
            there.mood.is_down = minute % 4 != 0;
            there.mood.fails = Some(format!("/1/boards/{board}"));
        });
        site.after(1).await;
        let asking = Some(&site.with.disk.asking);
        let mut stands = site.follower.stand(&site.rig.team_ref, asking);
        let its = stands.get_mut(&site.board).unwrap();
        // No time goes by in a test, so the page is given the moments at which these would be.
        if its.came != had {
            (came, had) = (Some(at(minute * 60)), its.came);
        }
        its.came = came.map(|came| (came, 0));
        its.asked = Some(at(minute * 60 + 59));
        let all = site
            .asks(Question::Followed(
                HashMap::new(),
                stands,
                crate::trello::workspaces::ThereNow::default(),
                crate::jira::SpacesNow::default(),
            ))
            .await;
        let mut stays = all["boards"][0]["stays"].as_array().into_iter().flatten();
        let is_said = stays.any(|one| one["number"] == item["number"]);
        assert!(is_said || minute < 5, "minute {minute}");
    }
    assert!(had.is_some(), "it came again");
}

/// Two people read it at one moment, and both press. The card of the first one is on the board and its work item does not know it yet when the second
/// one's press comes. Trello's clock is behind the server's, or not.
#[tokio::test]
async fn two_press_what_they_read_at_one_moment() {
    each_at_once([0, 20], async |ahead| {
        let site = Site::with_new_work(&format!("ways-press-{ahead}")).await;
        site.there(|there, _| there.mood.ahead = -ahead);
        site.looks(true).await;
        let item = site.adds("Paint the gate", json!({"onto": null})).await;
        let asked_at = instant(now()).rfc3339();
        let board = json!({"id": site.board, "name": "Ferry app"});
        let word = json!({"do": "onto", "id": item["id"], "unclear": asked_at, "board": board});
        site.acts(word.clone()).await;
        site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
        site.looks(true).await;
        assert_eq!(site.asked_for(), 1);
        site.acts(word).await;
        site.there(|there, _| there.mood.fails = None);
        site.settles_down().await;
        assert_eq!(site.asked_for(), 1, "a second card, {ahead} seconds ahead");
        assert!(site.now_of(&item).await["elsewhere"]["id"].is_string());
    })
    .await;
}

/// While its card is on its way, and until it knows it, a work item waits, however long that takes.
#[tokio::test]
async fn one_whose_card_is_on_its_way_waits() {
    let site = Site::with_new_work("ways-slow").await;
    site.there(|there, _| there.mood.is_down = true);
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.is_down = false);
    let work = site.with.engine.followed().await.unwrap().remove(0);
    let asking = &site.with.disk.asking;
    let open = Open {
        team_ref: site.rig.team_ref.clone(),
        connection: work.connection.clone(),
        board: work.board.clone(),
        name: "Ferry app".to_owned(),
        item: item["id"].as_str().unwrap().to_owned(),
        by: crate::gateway::trello::ACCOUNT.to_owned(),
        there: instant(now()),
        mark: None,
        is_let_go: false,
        making: Making::default(),
    };
    let says = |boards: Vec<Value>| boards[0]["stays"][0]["why"].clone();
    asking.begins(open).unwrap();
    assert_eq!(says(site.followed_later(400).await), "waits");
    let mut making = Making::default();
    making.card.id = "the card".to_owned();
    let is = Then::Is(Box::new(making));
    asking
        .changes(|asked| asked.is_settled(BTreeSet::new(), is))
        .unwrap();
    assert_eq!(says(site.followed_later(400).await), "waits");
}

/// The server's file is gone while a card is still on its way at Trello. Nobody is asked whether there is one before it is there or never comes, since
/// whoever looked for it would see none.
#[tokio::test]
async fn nobody_is_asked_before_it_can_be_seen() {
    let mut site = Site::with_new_work("ways-too-soon").await;
    let _ = site.lost("Paint the gate").await;
    site.loses_its_file().await;
    site.looks(true).await;
    let says = |boards: Vec<Value>| boards[0]["stays"][0]["why"].clone();
    assert_eq!(says(site.followed_later(0).await), "waits");
    site.settles_down().await;
    assert_eq!(says(site.followed_later(0).await), "unclear");
    assert_eq!(site.asked_for(), 1);
}

/// The server is killed right after the board says of a new card whose it is, before that is written down beside it, or what is written there is
/// gone. The card shows a picture of ours by its name. That is no text of anybody there, so ours stays as it is.
#[tokio::test]
async fn a_picture_here_outlives_a_kill() {
    const OURS: &str = "As on ![quay.png](file:3f2a9c01d4e87b56), both sides.";
    const CHANGED: &str = "As on ![quay.png](file:3f2a9c01d4e87b56), one side first.";
    let hows = [
        "killed",
        "killed and paused",
        "nothing is left of it",
        "all is as old",
        "killed and changed here",
        "killed, changed here and paused",
        "changed before and killed",
        "changed before, nothing is left of it",
        "changed here, nothing is left of it",
    ];
    each_at_once(hows.into_iter().enumerate(), async |(nth, how)| {
        let mut site = Site::with_new_work(&format!("ways-kill-{nth}")).await;
        let item = site.adds("Paint the gate", json!({"description": OURS})).await;
        site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
        site.looks(false).await;
        site.there(|there, _| there.mood.fails = None);
        let all = std::fs::read_dir(site.with.disk.directory()).unwrap();
        let all = all.map(|file| file.unwrap().path());
        let is_its = |file: &std::path::PathBuf| file.file_name().unwrap().to_str().unwrap().contains('-');
        let files: Vec<_> = all
            .filter(is_its)
            .map(|file| (std::fs::read(&file).unwrap(), file))
            .collect();
        assert!(
            files
                .iter()
                .any(|(had, _)| String::from_utf8_lossy(had).contains("making")),
            "{how}"
        );
        let asked = site.with.disk.directory().join("asked.json");
        let had = std::fs::read(&asked).unwrap();
        let mut ours = OURS;
        if how.starts_with("changed before") {
            ours = CHANGED;
            let text = json!({"was": OURS, "is": ours});
            site.acts(json!({"do": "edit", "id": item["id"], "description": text}))
                .await;
        }
        site.looks(false).await;
        assert!(site.now_of(&item).await["elsewhere"]["id"].is_string(), "{how}");

        for (had, file) in files {
            if how.ends_with("nothing is left of it") {
                std::fs::remove_file(file).unwrap();
            } else {
                std::fs::write(file, had).unwrap();
            }
        }
        if how == "all is as old" {
            std::fs::write(asked, had).unwrap();
        }
        site.starts_again();
        if how.contains("changed here") {
            ours = CHANGED;
            let text = json!({"was": OURS, "is": ours});
            site.acts(json!({"do": "edit", "id": item["id"], "description": text}))
                .await;
        }
        let paused =
            |is_on| move |browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is_on);
        if how.ends_with("paused") {
            site.owner(paused(true)).await;
            site.settles_down().await;
            site.owner(paused(false)).await;
        }
        site.settles_down().await;
        site.after(61).await;
        let then = site.now_of(&item).await;
        assert_eq!(
            (&then["description"], &then["description_beside"]),
            (&json!(ours), &Value::Null),
            "{how}"
        );
        assert_eq!(site.asked_for(), 1, "{how}");

        let card = site.the_card("Paint the gate");
        let there = ours.replace("![quay.png](file:3f2a9c01d4e87b56)", "quay.png");
        assert_eq!(site.card(&card)["desc"], json!(there), "{how}");

        // What somebody there writes comes.
        site.there(|there, board| there.set(board, &card, KIM, "desc", json!("As on quay.png, one side.")));
        site.after(1).await;
        assert_eq!(
            site.now_of(&item).await["description"],
            "As on quay.png, one side.",
            "{how}"
        );
    })
    .await;
}

/// So does a text without one that was changed here while its card was on the way: what the card was made with is nobody's word there.
#[tokio::test]
async fn a_text_that_was_changed_meanwhile_outlives_a_kill() {
    let mut site = Site::with_new_work("ways-kill-plain").await;
    let words = json!({"description": "Both sides."});
    let item = site.adds("Paint the gate", words).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    site.there(|there, _| there.mood.fails = None);
    let all = std::fs::read_dir(site.with.disk.directory()).unwrap();
    let all = all.map(|file| file.unwrap().path());
    let files: Vec<_> = all.map(|file| (std::fs::read(&file).unwrap(), file)).collect();
    let text = json!({"was": "Both sides.", "is": "One side."});
    let title = json!({"was": "Paint the gate", "is": "Paint the quay gate"});
    site.acts(json!({"do": "edit", "id": item["id"], "title": title, "description": text}))
        .await;
    site.looks(false).await;
    for (had, file) in files {
        std::fs::write(file, had).unwrap();
    }
    site.starts_again();
    site.settles_down().await;
    site.after(61).await;
    let then = site.now_of(&item).await;
    assert_eq!(
        (&then["title"], &then["description"]),
        (&json!("Paint the quay gate"), &json!("One side."))
    );
    assert_eq!(
        (&then["title_beside"], &then["description_beside"]),
        (&Value::Null, &Value::Null)
    );
    let card = site.card(&site.the_card("Paint the quay gate"));
    assert_eq!((&card["desc"], site.asked_for()), (&json!("One side."), 1));
}

/// The server's own folder is lost after a text with a picture took the place of an earlier one there: that one was ours too, whoever is asked.
#[tokio::test]
async fn an_earlier_picture_of_ours_is_nobodys_word() {
    const TEXTS: [&str; 2] = [
        "As on ![quay.png](file:3f2a9c01d4e87b56), both sides.",
        "As on ![quay.png](file:3f2a9c01d4e87b56), one side.",
    ];
    let mut site = Site::with_new_work("ways-earlier").await;
    let item = site
        .adds("Paint the gate", json!({"description": TEXTS[0]}))
        .await;
    site.looks(false).await;
    site.after(61).await;
    let text = json!({"was": TEXTS[0], "is": TEXTS[1]});
    site.acts(json!({"do": "edit", "id": item["id"], "description": text}))
        .await;
    site.after(1).await;
    let card = site.the_card("Paint the gate");
    assert_eq!(site.card(&card)["desc"], "As on quay.png, one side.");
    std::fs::remove_dir_all(site.with.disk.directory()).unwrap();
    site.starts_again();
    site.settles_down().await;
    site.after(61).await;
    let then = site.now_of(&item).await;
    assert_eq!(
        (&then["description"], &then["description_beside"]),
        (&json!(TEXTS[1]), &Value::Null)
    );
    assert_eq!(site.card(&card)["desc"], "As on quay.png, one side.");
}

/// The card is taken to another board before anybody read it, and its text is changed here. Once it is on a board that the team follows, ours
/// is not gone: it stands, or beside the other for somebody to choose.
#[tokio::test]
async fn a_text_that_was_changed_meanwhile_outlives_a_way_round() {
    let wrong = std::cell::RefCell::new(Vec::new());
    each_at_once(["there and back", "to another that is followed"], async |how| {
        let mut site = Site::with_new_work(&format!("ways-round-{}", how.len())).await;
        let quays = site.has_another("Quays").await;
        let words = json!({"description": "Both sides."});
        let item = site.adds("Paint the gate", words).await;
        site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
        site.looks(false).await;
        let card = site.the_card("Paint the gate");
        let other = site.there(|there, board| {
            there.mood.fails = None;
            let other = if how == "there and back" {
                there.add("labels", "Private", KIM)
            } else {
                quays.clone()
            };
            let list = there.boards[&other]["lists"][0]["id"]
                .as_str()
                .unwrap()
                .to_owned();
            there.moves_to(board, &card, (&other, &list), KIM);
            other
        });
        let text = json!({"was": "Both sides.", "is": "One side."});
        site.acts(json!({"do": "edit", "id": item["id"], "description": text}))
            .await;
        site.settles_down().await;
        if how == "there and back" {
            assert_eq!(site.now_of(&item).await["elsewhere"]["stands"], "moved");
            site.starts_again();
            site.there(|there, board| {
                let list = there.boards[board]["lists"][0]["id"].as_str().unwrap().to_owned();
                there.moves_to(&other, &card, (board, &list), KIM);
            });
            site.settles_down().await;
        }
        site.after(61).await;
        let then = site.now_of(&item).await;
        let beside = then["description_beside"].as_array();
        let mut all = beside.into_iter().flatten().map(|one| &one["text"]);
        if then["description"] != "One side." && !all.any(|text| text == "One side.") {
            wrong.borrow_mut().push(format!("{how}: {}", then["description"]));
        }
        assert_eq!(then["elsewhere"]["id"], card.as_str());
    })
    .await;
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "{wrong:?}");
}
