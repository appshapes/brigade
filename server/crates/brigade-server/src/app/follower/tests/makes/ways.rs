//! Ways to a second card of a work item, or to the card of another one, that somebody found by reading: none of them is one any more.

use super::*;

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
        self.owner(|browser, team, tool, board| ConnectionAsk::WriteBack(browser, team, tool, board, false))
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
    for how in ["nothing", "nothing goes there", "stays here", "has ended"] {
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
    }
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
    for is_off in [false, true] {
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
    }
}

/// Whose card it is stands in the server's own file. What is remembered of the board goes: it is let go of while the server has no account at
/// Trello, and brought again, or its file is lost.
#[tokio::test]
async fn whose_card_it_is_outlasts_what_is_remembered_of_its_board() {
    for how in ["let go of", "lost"] {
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
    }
}

/// A board that is let go of while the server has no account at Trello any more.
struct WithoutTrello(Arc<Disk>);

impl Reads for WithoutTrello {
    async fn read(&self, _: &AtWork) -> Result<Arc<Reading>, Held> {
        Err(Held::NoAccount)
    }

    async fn archive(&self, _: &AtWork, _: Option<&[String]>) -> Result<Source, Held> {
        Err(Held::NoAccount)
    }

    async fn asked(&self, of: &AtWork) -> Result<Unsettled, Held> {
        super::super::super::makes::asked(&self.0, None, of).await
    }
}

/// The file of what is asked for is gone at a start: nobody knows of what is meant for the board, whenever that was said, and all else goes on.
#[tokio::test]
async fn a_file_that_is_gone_is_said() {
    for is_older_word in [false, true] {
        let mut site = Site::with_new_work(&format!("ways-gone-{is_older_word}")).await;
        let onto = json!({"id": site.board, "name": "Ferry app"});
        let item = site.adds("Paint the gate", json!({"onto": onto})).await;
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        if is_older_word {
            // Its word is from before the owner's yes by then, so nothing is due.
            site.nothing_goes_there().await;
            let team = site.rig.team_ref.clone();
            let yes =
                ConnectionAsk::WriteBack(Some(DANA.to_owned()), team, "trello", site.board.clone(), true);
            tokio::time::sleep(Duration::from_millis(1100)).await;
            site.engine().connection(yes).await.unwrap();
        }
        std::fs::remove_file(site.with.disk.directory().join("asked.json")).unwrap();
        tokio::time::sleep(Duration::from_millis(1100)).await;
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
    }
}

/// The team lets go of a board while everybody waits for the answer of another one: that takes seconds.
#[tokio::test]
async fn a_board_goes_though_another_has_the_turn() {
    let site = Site::with_new_work("ways-turn").await;
    let _turn = site.with.disk.asking.turn().await;
    site.owner(ConnectionAsk::LetGo).await;
    let began = Instant::now();
    assert_eq!(site.rig.works(&site.board, &site.remembers()).await, None);
    assert!(began.elapsed() < Duration::from_secs(20));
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
    tokio::time::sleep(Duration::from_millis(1100)).await;
    site.starts_again();
    site.settles_down().await;
    assert_eq!(site.unclear().await.len(), 0, "nobody asks for one");
    let onto = json!({"id": site.board, "name": "Ferry app"});
    site.acts(json!({"do": "onto", "id": item["id"], "board": onto}))
        .await;
    site.settles_down().await;
    assert_eq!((site.unclear().await.len(), site.asked_for()), (1, 1));
}
