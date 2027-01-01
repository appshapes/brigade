//! Work that was made here, and its card there.

mod orders;
mod ways;

use super::super::super::arrivals::Unsettled;
use super::*;

/// A board that is let go of, with what the server's files have of it.
struct Remembered<T = Trello>(Arc<Disk>, Arc<T>);

impl<T: AtTool> Reads for Remembered<T> {
    async fn read(&self, _: &AtWork) -> Result<Arc<Reading>, Held> {
        Err(Held::Fault)
    }

    async fn archive(&self, _: &AtWork, _: Option<&[String]>) -> Result<Source, Held> {
        Err(Held::Fault)
    }

    async fn asked(&self, of: &AtWork) -> Result<Unsettled, Held> {
        super::super::makes::came_of(&self.0, Some(&*self.1), of).await
    }

    async fn awaited(&self, engine: &Client, of: &AtWork) -> Result<brigade_connect::Awaited, Stopped> {
        super::super::makes::awaited(&self.0, engine, of).await
    }
}

/// The archived cards are read as the server reads them, and what waits for an answer does not come.
struct Archived(Archive, Remembered);

impl Reads for Archived {
    async fn read(&self, of: &AtWork) -> Result<Arc<Reading>, Held> {
        self.0.read(of).await
    }

    async fn archive(&self, of: &AtWork, cards: Option<&[String]>) -> Result<Source, Held> {
        self.0.archive(of, cards).await
    }

    async fn awaited(&self, engine: &Client, of: &AtWork) -> Result<brigade_connect::Awaited, Stopped> {
        self.1.awaited(engine, of).await
    }
}

impl Site {
    async fn with_new_work(name: &str) -> Self {
        Self::has_new_work(name).await
    }
}

at_both!(
    new_work_is_there_at_once,
    only_what_is_meant_for_it_goes,
    an_answer_that_never_comes_makes_no_second_card,
    a_stop_between_the_card_and_the_board_leaves_one_of_each,
    what_is_changed_while_its_card_is_made_goes_after_it,
    what_came_from_there_is_never_sent_back,
    one_that_failed_is_asked_for_again_with_nobodys_help,
    while_one_is_not_settled_the_others_wait,
    two_of_one_title_get_a_card_each,
    cards_of_one_title_on_two_boards_are_never_mixed_up,
    cards_that_are_renamed_are_never_mixed_up,
    a_persons_card_is_never_taken_for_the_one_that_was_asked_for,
);

impl<T: AtTool> Site<T> {
    /// A second board there that the team follows, and that changes go to.
    async fn has_another(&self, name: &str) -> String {
        let other = self.at.with(|there| {
            let other = there.add("labels", name, KIM);
            there.boards.get_mut(&other).unwrap()["memberships"] =
                json!([{"idMember": crate::gateway::trello::ACCOUNT, "memberType": "normal"}]);
            other
        });
        self.brings(&other).await;
        let of = self.rig.team_ref.clone();
        let yes = ConnectionAsk::WriteBack(
            Some(DANA.to_owned()),
            of,
            T::TOOL.key,
            other.clone(),
            (true, false),
            None,
        );
        self.engine().connection(yes).await.unwrap();
        in_the_next_second().await;
        self.looks(true).await;
        other
    }

    /// Dana lets new work go there too. What was made in the very second of the yes does not go, so this ends in the next.
    pub(super) async fn new_work_goes(&self, is_on: bool) {
        self.owner(|browser, team, tool, board| ConnectionAsk::NewWork(browser, team, tool, board, is_on))
            .await;
        in_the_next_second().await;
    }

    pub(super) async fn has_new_work(name: &str) -> Self {
        let site = Self::at(name).await;
        site.looks(true).await;
        site.there(|there, _| there.writes = true);
        site.owner(|browser, team, tool, board| {
            ConnectionAsk::WriteBack(browser, team, tool, board, (true, false), None)
        })
        .await;
        site.new_work_goes(true).await;
        site
    }

    /// Adds a work item and answers with it. `onto`: what is said of the board there; nothing where it is null.
    pub(super) async fn adds(&self, title: &str, more: Value) -> Value {
        let mut act = json!({"do": "add", "title": title, "list": "todo"});
        act.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        self.acts(act).await;
        self.titled(title).await
    }

    pub(super) async fn titled(&self, title: &str) -> Value {
        let board = self.asks(Question::Board).await;
        let mut items = board["items"].as_array().unwrap().iter();
        let Some(row) = items.rfind(|item| item["title"] == title) else {
            return Value::Null;
        };
        let id = row["id"].as_str().unwrap().to_owned();
        self.asks(Question::Item(id)).await["item"].clone()
    }

    /// The cards there with that title.
    pub(super) fn cards_titled(&self, title: &str) -> Vec<Value> {
        self.there(|there, board| {
            let all = there.boards[board]["cards"].as_array().unwrap().iter();
            all.filter(|card| card["name"] == title).cloned().collect()
        })
    }

    /// What the boards say of a work item, that it gets no card or waits for one.
    async fn said_of(&self, item: &Value) -> Vec<String> {
        let boards = self.followed().await["boards"].clone();
        let all = boards.as_array().unwrap().iter();
        all.flat_map(|board| board["stays"].as_array().cloned().unwrap_or_default())
            .filter(|one| one["number"] == item["number"])
            .map(|one| one["why"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The boards as the page has them so many seconds later, when nothing has happened since.
    async fn followed_later(&self, seconds: i64) -> Vec<Value> {
        let asking = Some(&self.with.disk.asking);
        let mut stands = self.follower.stand(&self.rig.team_ref, asking);
        // One that was not looked at since a start has nothing there.
        for board in self.followed().await["boards"].as_array().unwrap() {
            let its = stands.entry(board["id"].as_str().unwrap().to_owned());
            let mut at = instant(now());
            at.seconds += seconds;
            its.or_default().asked = Some(at);
        }
        let all = self
            .asks(Question::Followed(
                HashMap::new(),
                stands,
                crate::trello::workspaces::ThereNow::default(),
            ))
            .await;
        all["boards"].as_array().unwrap().clone()
    }

    /// The files of the boards are lost, and the server's own cannot be read when it starts. What was in that one.
    async fn starts_unread(&mut self) -> Vec<u8> {
        let directory = self.with.disk.directory().to_owned();
        let had = std::fs::read(directory.join("asked.json")).unwrap();
        for file in std::fs::read_dir(&directory).unwrap() {
            let file = file.unwrap();
            if file.file_name().to_str().unwrap().contains('-') {
                std::fs::write(file.path(), "{").unwrap();
            }
        }
        std::fs::write(directory.join("asked.json"), "{").unwrap();
        self.starts_again();
        had
    }

    /// How often a card was asked for.
    pub(super) fn asked_for(&self) -> usize {
        let asked = self.at.stand_in.asked();
        { asked.iter() }
            .filter(|asked| asked.named().ends_with(" /1/cards"))
            .count()
    }

    /// Has the team follow a board there: one more, or the one that it let go of.
    async fn brings(&self, board: &str) {
        goes_by(T::trello(&self.with.trello), Duration::from_secs(60));
        let reading = T::reading(&self.with.trello, &self.rig.team_ref, board).await;
        self.rig.brings_it(reading).await;
        assert_eq!(self.rig.works(board, &self.remembers()).await, None);
    }

    /// So many seconds pass for what is being made, or are still to come.
    fn made_before(&self, seconds: i64) {
        let kept = |its: &mut Its| {
            let making = its.kept.went.making.values_mut();
            making.for_each(|one| one.at.seconds -= seconds);
        };
        held(&self.follower.its).values_mut().for_each(kept);
        self.with.disk.asking.asked_before(seconds);
        // There too, so that a card has the time at which it was made.
        if let Ok(time) = u64::try_from(seconds) {
            self.there(|there, _| there.mood.ahead += seconds);
            crate::trello::tests::time_passes(T::trello(&self.with.trello), Duration::from_secs(time));
            self.with.disk.asking.time_goes_by(Duration::from_secs(time));
        }
    }

    /// When the cards were asked for of which nobody knows whether they are there, by the numbers of their work items.
    async fn unclear(&self) -> BTreeMap<i64, String> {
        let boards = self.followed().await["boards"].clone();
        let stays = boards.as_array().unwrap().iter();
        let stays = stays.filter_map(|board| board["stays"].as_array()).flatten();
        let unclear = stays.filter(|one| one["why"] == "unclear");
        let one = |one: &Value| {
            let asked_at = one["asked_at"].as_str().unwrap().to_owned();
            (one["number"].as_i64().unwrap(), asked_at)
        };
        unclear.map(one).collect()
    }

    /// Somebody reads that nobody knows whether it has a card, and has one made on a board. It is there then.
    async fn says_make_one(&self, item: &Value, (board, name): (&str, &str)) {
        let asked_at = self.unclear().await[&item["number"].as_i64().unwrap()].clone();
        let on = json!({"id": board, "name": name});
        self.acts(json!({"do": "onto", "id": item["id"], "board": on, "unclear": asked_at}))
            .await;
        for _ in 0..3 {
            self.after(1).await;
        }
    }

    fn remembers(&self) -> Remembered<T> {
        Remembered(Arc::clone(&self.with.disk), Arc::clone(&self.with.trello))
    }

    /// How many work items the board has.
    async fn count(&self) -> usize {
        self.asks(Question::Board).await["items"]
            .as_array()
            .unwrap()
            .len()
    }
}

/// What is made here is there at once, with its words, its list and its number, and the work item says so. What comes after goes there
/// like any other change, and what is read of it is news to nobody.
async fn new_work_is_there_at_once<T: AtTool>() {
    let site = Site::<T>::has_new_work("makes").await;
    let before = site.count().await;
    let item = site
        .adds(
            "Paint the gate",
            json!({"description": "Both sides.", "tags": ["bug"]}),
        )
        .await;
    assert!(item["number"].as_i64().unwrap() > 10_000, "{item}");
    site.acts(json!({"do": "comment", "id": item["id"], "text": "From before it had one."}))
        .await;
    site.looks(false).await;

    let cards = site.cards_titled("Paint the gate");
    let [card] = &cards[..] else { panic!("{cards:?}") };
    let list = site.there(|there, board| there.list_named(board, "Next up"));
    assert_eq!(
        (&card["desc"], &card["idList"]),
        (&json!("Both sides."), &json!(list))
    );
    let id = card["id"].as_str().unwrap();
    assert_eq!(
        site.own_notes(id),
        [""; 0],
        "what was written before it had one stays here"
    );
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        (&then["number"], &then["former_numbers"]),
        (&card["idShort"], &json!([item["number"]])),
        "{then}"
    );
    assert_eq!(then["id"], item["id"]);
    assert_eq!(
        (
            &then["elsewhere"]["id"],
            &then["elsewhere"]["list"],
            &then["elsewhere"]["stands"]
        ),
        (&card["id"], &json!("Next up"), &json!("open"))
    );
    assert_eq!((&then["list"], &then["tags"]), (&item["list"], &item["tags"]));
    assert_eq!(site.count().await, before + 1);
    assert_eq!(site.stands().await["stays"], Value::Null);

    // It is in step, and nothing goes round.
    let (written, stands) = (site.written().len(), site.cursor().await);
    site.after(1).await;
    site.after(61).await;
    assert_eq!((site.written().len(), site.cursor().await), (written, stands));
    assert_eq!(site.asked_for(), 1);

    // From here on it is a card like the others.
    site.acts(
        json!({"do": "edit", "id": then["id"], "title": {"was": then["title"], "is": "Paint the quay gate"}}),
    )
    .await;
    site.acts(json!({"do": "comment", "id": then["id"], "text": "It is primed."}))
        .await;
    site.looks(false).await;
    assert_eq!(site.card(id)["name"], "Paint the quay gate");
    assert_eq!(site.own_notes(id), ["dana:\n\nIt is primed."]);
    site.there(|there, board| there.set(board, id, KIM, "name", json!("Paint both gates")));
    site.after(1).await;
    let then = site.titled("Paint both gates").await;
    assert_eq!((&then["id"], &then["title_beside"]), (&item["id"], &Value::Null));
}

/// A picture of ours in the description is there by its name, as in every text that goes, and stays a picture here, whichever way the work
/// item comes to know its card.
#[tokio::test]
async fn a_picture_in_its_description_is_there_by_its_name() {
    const OURS: &str = "As on ![quay.png](file:3f2a9c01d4e87b56), both sides.";
    each_at_once(
        [
            "at once",
            "lost",
            "while nothing goes there",
            "after a start",
            "paused",
            "changed in a pause",
        ],
        async |how| {
            let mut site = Site::with_new_work(&format!("makes-picture-{}", how.len())).await;
            let item = site.adds("Paint the gate", json!({"description": OURS})).await;
            if how != "at once" {
                site.there(|there, _| there.mood.makes_and_loses = 1);
            }
            site.looks(false).await;
            let there = site.cards_titled("Paint the gate");
            assert_eq!(there[0]["desc"], "As on quay.png, both sides.", "{how}");
            let goes = |is_on| {
                move |browser, team, tool, board| {
                    ConnectionAsk::WriteBack(browser, team, tool, board, (is_on, false), None)
                }
            };
            if how == "while nothing goes there" {
                site.owner(goes(false)).await;
                site.settles_down().await;
                site.owner(goes(true)).await;
            }
            if how == "after a start" {
                site.starts_again();
            }
            let mut ours = OURS;
            if how.ends_with("pause") || how == "paused" {
                let paused = |is_on| {
                    move |browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, is_on)
                };
                site.owner(paused(true)).await;
                site.settles_down().await;
                assert_eq!(site.now_of(&item).await["elsewhere"]["id"], there[0]["id"]);
                if how != "paused" {
                    ours = "As on ![quay.png](file:3f2a9c01d4e87b56), one side.";
                    let text = json!({"was": OURS, "is": ours});
                    site.acts(json!({"do": "edit", "id": item["id"], "description": text}))
                        .await;
                }
                site.owner(paused(false)).await;
            }
            site.settles_down().await;
            let written = site.written().len();
            site.after(61).await;
            site.after(61).await;
            let then = site.now_of(&item).await;
            assert_eq!(then["elsewhere"]["id"], there[0]["id"], "{how}");
            assert_eq!(
                (&then["description"], &then["description_beside"]),
                (&json!(ours), &Value::Null),
                "{how}"
            );
            assert_eq!((site.written().len(), site.asked_for()), (written, 1), "{how}");
            let text = ours.replace("![quay.png](file:3f2a9c01d4e87b56)", "quay.png");
            assert_eq!(site.cards_titled("Paint the gate")[0]["desc"], text, "{how}");
        },
    )
    .await;
}

/// Nothing goes to a board without its owner's word for that board, and only what is meant for it.
async fn only_what_is_meant_for_it_goes<T: AtTool>() {
    let site = Site::<T>::at("makes-meant").await;
    site.looks(true).await;
    let (board, name) = (site.board.clone(), "Ferry app");
    let there = json!({"onto": {"id": board, "name": name}});
    let early = site.adds("Said before the yes", there.clone()).await;
    site.adds("From before the switch", json!({})).await;
    site.after(1).await;
    assert_eq!(site.asked_for(), 0, "nobody said yes");
    assert_eq!(early["goes_to"]["board"], name);
    assert_eq!(early["goes_to_at"], early["created_at"]);

    site.writes_back().await;
    site.adds("Nobody said a word", json!({})).await;
    site.adds("Meant for it", there.clone()).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Meant for it").len(), 1);
    assert_eq!(
        site.asked_for(),
        1,
        "what was meant for it before the yes stays here"
    );
    // It goes once somebody says so again.
    site.acts(json!({"do": "onto", "id": early["id"], "board": there["onto"]}))
        .await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Said before the yes").len(), 1);
    assert_eq!(site.asked_for(), 2);

    site.new_work_goes(true).await;
    site.adds("Goes by the switch", json!({})).await;
    let here = site.adds("Kept here", json!({"onto": null})).await;
    site.adds("A plan of many", json!({"kind": "roadmap", "list": null}))
        .await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Goes by the switch").len(), 1);
    assert_eq!(site.asked_for(), 3);
    assert_eq!(here["goes_to"], json!({}));

    // Whoever kept it here can change their mind.
    site.acts(json!({"do": "onto", "id": here["id"], "board": {"id": board, "name": name}}))
        .await;
    site.new_work_goes(false).await;
    site.adds("After the switch was off", json!({})).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Kept here").len(), 1);
    for title in [
        "From before the switch",
        "Nobody said a word",
        "A plan of many",
        "After the switch was off",
    ] {
        assert_eq!(site.cards_titled(title).len(), 0, "{title}");
    }
    assert_eq!(site.asked_for(), 4);
}

/// The answer is lost on its way. A card that was made is found and no second one is asked for; one that was not is asked for again.
async fn an_answer_that_never_comes_makes_no_second_card<T: AtTool>() {
    let mut site = Site::<T>::has_new_work("makes-lost").await;
    let before = site.count().await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    let item = site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Paint the gate").len(), 1);
    // Whatever was only in mind is lost too.
    site.starts_again();
    site.after(1).await;
    let then = site.titled("Paint the gate").await;
    assert_eq!(then["id"], item["id"]);
    let card = &site.cards_titled("Paint the gate")[0];
    assert_eq!(then["elsewhere"]["id"], card["id"]);
    assert_eq!((site.count().await, site.asked_for()), (before + 1, 1));

    // This one was not made. It is not asked for again before it is sure that it does not come.
    site.there(|there, _| there.mood.makes_none = 1);
    let second = site.adds("Oil the hinges", json!({})).await;
    site.looks(false).await;
    site.looks(true).await;
    assert_eq!(site.asked_for(), 2);
    assert_eq!(
        site.stands().await["held"],
        Value::Null,
        "the board is read all the same"
    );
    site.made_before(120);
    site.after(1).await;
    site.after(1).await;
    assert_eq!(site.cards_titled("Oil the hinges").len(), 1);
    assert_eq!(site.asked_for(), 3);
    let then = site.titled("Oil the hinges").await;
    assert_eq!(
        then["elsewhere"]["id"],
        site.cards_titled("Oil the hinges")[0]["id"]
    );
    assert_eq!((&then["id"], site.count().await), (&second["id"], before + 2));
}

/// The server ends after the card was made and before the work item says so.
async fn a_stop_between_the_card_and_the_board_leaves_one_of_each<T: AtTool>() {
    let mut site = Site::<T>::has_new_work("makes-stop").await;
    let before = site.count().await;
    let item = site.adds("Paint the gate", json!({})).await;
    // What is asked of the card itself is not answered, so the board never hears of it.
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    assert_eq!(site.cards_titled("Paint the gate").len(), 1);
    assert_eq!(site.titled("Paint the gate").await["elsewhere"], Value::Null);
    site.starts_again();
    site.there(|there, _| there.mood.fails = None);
    site.after(1).await;
    site.after(1).await;
    let then = site.titled("Paint the gate").await;
    assert_eq!(then["id"], item["id"]);
    assert_eq!(
        then["elsewhere"]["id"],
        site.cards_titled("Paint the gate")[0]["id"]
    );
    assert_eq!((site.count().await, site.asked_for()), (before + 1, 1));
}

/// Somebody there deletes the card before the server has read it: the work item says so, stays open, and gets no other one.
#[tokio::test]
async fn a_card_that_is_deleted_at_once_is_not_made_again() {
    let site = Site::with_new_work("makes-deleted").await;
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    let card = site.cards_titled("Paint the gate")[0]["id"].clone();
    site.there(|there, board| {
        there.mood.fails = None;
        there.delete(board, card.as_str().unwrap(), KIM);
    });
    site.after(1).await;
    site.after(1).await;
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        (&then["elsewhere"]["stands"], &then["state"]),
        (&json!("deleted"), &json!("open")),
        "{then}"
    );
    site.after(61).await;
    assert_eq!(site.asked_for(), 1);
}

/// What cannot go says so on its work item, keeps nothing else, and goes once it can.
#[tokio::test]
async fn what_gets_no_card_says_why() {
    let site = Site::with_new_work("makes-stays").await;
    let secret = site
        .adds(
            "The new door",
            json!({"description": "password: hunter2-and-more"}),
        )
        .await;
    let line = site.adds("---", json!({})).await;
    site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Paint the gate").len(), 1);
    assert_eq!(site.asked_for(), 1);
    let stays = site.stands().await["stays"].clone();
    assert_eq!(
        stays,
        json!([
            {"number": secret["number"], "why": "password", "field": "text"},
            {"number": line["number"], "why": "no_card"},
        ])
    );
    site.after(1).await;
    assert_eq!(site.asked_for(), 1);
    site.acts(
        json!({"do": "edit", "id": secret["id"], "description": {"was": secret["description"], "is": "It is by the door."}}),
    )
    .await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("The new door").len(), 1);
    assert_eq!(site.stands().await["stays"].as_array().unwrap().len(), 1);
}

/// Its owner takes a word back while some of it is on its way: the rest gets no card.
#[tokio::test]
async fn a_word_that_is_taken_back_stops_what_is_on_its_way() {
    each_at_once([true, false], async |is_switch| {
        let site = Site::with_new_work("makes-stops").await;
        for nth in 0..8 {
            site.adds(&format!("Lifebelt {nth}"), json!({})).await;
        }
        site.there(|there, _| there.mood.slow = Duration::from_millis(50));
        let stops = async {
            while site.asked_for() == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            site.owner(|browser, team, tool, board| match is_switch {
                true => ConnectionAsk::NewWork(browser, team, tool, board, false),
                false => ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None),
            })
            .await;
            site.asked_for()
        };
        let ((), before) = tokio::join!(site.looks(false), stops);
        assert!((before..=before + 1).contains(&site.asked_for()));
        let asked = site.asked_for();
        assert!(asked < 8);
        site.after(1).await;
        assert_eq!(site.asked_for(), asked);
        // Those that are there are known, also where nothing more may go: they have their cards' numbers.
        let board = site.asks(Question::Board).await;
        let items = board["items"].as_array().unwrap().iter();
        let ours = items.filter(|item| item["title"].as_str().unwrap().starts_with("Lifebelt"));
        let known = ours.filter(|item| item["number"].as_i64().unwrap() < 10_000);
        assert_eq!(known.count(), asked);
    })
    .await;
}

/// Where the server may only read, nothing is made and nothing is lost.
#[tokio::test]
async fn where_it_may_only_read_nothing_is_made() {
    let site = Site::with_new_work("makes-barred").await;
    site.there(|there, _| there.writes = false);
    site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Paint the gate").len(), 0);
    assert_eq!(site.stands().await["writes"]["bar"], "key_only_reads");
    site.there(|there, _| there.writes = true);
    site.after(61).await;
    assert_eq!(site.cards_titled("Paint the gate").len(), 1);
}

/// Work in a list that none stands for there goes to the first one there and stays in its list here, which the page says before it is
/// added.
#[tokio::test]
async fn from_a_list_that_none_stands_for_it_goes_to_the_first_there() {
    let site = Site::with_new_work("makes-lists").await;
    let board = site.asks(Question::Board).await;
    let mut lists: Vec<Value> = { board["lists"].as_array().unwrap().iter() }
        .map(|list| list["key"].clone())
        .collect();
    let was = lists.clone();
    lists.push(json!("Someday"));
    site.acts(json!({"do": "lists", "was": was, "lists": lists}))
        .await;
    let first = site.there(|there, board| there.boards[board]["lists"][0].clone());
    let to = site.stands().await["writes"]["to"].clone();
    assert_eq!(to["first"], first["name"]);
    assert_eq!(to["lists"]["todo"], "Next up", "{to}");
    assert_eq!(to["lists"]["someday"], Value::Null);

    site.acts(json!({"do": "add", "title": "Paint the gate", "list": "someday"}))
        .await;
    site.looks(false).await;
    let cards = site.cards_titled("Paint the gate");
    assert_eq!(cards[0]["idList"], first["id"]);
    site.after(1).await;
    site.after(61).await;
    let item = site.titled("Paint the gate").await;
    assert_eq!(
        (&item["list"], &item["elsewhere"]["list"]),
        (&json!("someday"), &first["name"])
    );
    assert_eq!(site.cards_titled("Paint the gate")[0]["idList"], first["id"]);
}

/// Other work here has the number of the new card: each keeps the one that it has, and the card can be found by its own all the same.
#[tokio::test]
async fn a_card_whose_number_is_taken_here_leaves_both_theirs() {
    let site = Site::with_new_work("makes-taken").await;
    let had = site.item(900).await;
    site.there(|there, board| {
        let list = there.list_named(board, "Next up");
        let id = there.make(board, &list, KIM, "The last before it");
        let cards = there.boards.get_mut(board).unwrap()["cards"].as_array_mut();
        let card = cards.unwrap().iter_mut().find(|card| card["id"] == *id);
        card.unwrap()["idShort"] = json!(899);
    });
    let item = site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Paint the gate")[0]["idShort"], 900);
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        (&then["id"], &then["number"], &then["elsewhere"]["number"]),
        (&item["id"], &item["number"], &json!(900))
    );
    assert_eq!(site.item(900).await["id"], had["id"]);
    // The card before it comes too.
    site.after(1).await;
    let stands = site.cursor().await;
    site.after(1).await;
    site.after(61).await;
    assert_eq!(
        site.cursor().await,
        stands,
        "nobody takes a number from the other"
    );
}

/// Somebody goes on with it while its card is being made: what they change goes after it, and nothing that the card has takes it back.
async fn what_is_changed_while_its_card_is_made_goes_after_it<T: AtTool>() {
    let site = Site::<T>::has_new_work("makes-meanwhile").await;
    let item = site.adds("Paint the gate", json!({"description": "Red."})).await;
    site.there(|there, _| there.mood.slow = Duration::from_millis(300));
    let changes = async {
        while site.asked_for() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let id = &item["id"];
        site.acts(
            json!({"do": "edit", "id": id, "title": {"was": "Paint the gate", "is": "Paint the quay gate"}}),
        )
        .await;
        site.acts(json!({"do": "move", "id": id, "list": "doing"})).await;
        site.acts(json!({"do": "comment", "id": id, "text": "I have begun."}))
            .await;
    };
    tokio::join!(site.looks(false), changes);
    site.there(|there, _| there.mood.slow = Duration::ZERO);
    site.after(1).await;
    site.after(1).await;
    assert_eq!(site.asked_for(), 1);
    let cards = site.cards_titled("Paint the quay gate");
    let [card] = &cards[..] else { panic!("{cards:?}") };
    let list = site.there(|there, board| there.list_named(board, "In progress"));
    assert_eq!(card["idList"], json!(list));
    assert_eq!(
        site.own_notes(card["id"].as_str().unwrap()),
        ["dana:\n\nI have begun."]
    );
    let then = site.titled("Paint the quay gate").await;
    assert_eq!(
        (&then["id"], &then["list"], &then["title_beside"]),
        (&item["id"], &json!("doing"), &Value::Null)
    );
}

/// What came from there carries whose word it is, and is never written back, however often it is looked at.
async fn what_came_from_there_is_never_sent_back<T: AtTool>() {
    let site = Site::<T>::has_new_work("makes-theirs").await;
    site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    let id = site.cards_titled("Paint the gate")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let written = site.written().len();
    site.there(|there, board| {
        let list = there.list_named(board, "In progress");
        there.set(board, &id, KIM, "name", json!("Paint both gates"));
        there.set(board, &id, KIM, "desc", json!("And the rail."));
        there.set(board, &id, KIM, "idList", json!(list));
        there.make(board, &list, KIM, "Theirs from the start");
    });
    for _ in 0..2 {
        site.after(1).await;
    }
    site.after(61).await;
    let item = site.titled("Paint both gates").await;
    assert_eq!(
        (&item["list"], &item["description"]),
        (&json!("doing"), &json!("And the rail."))
    );
    let last = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(last["theirs"]["by"], KIM, "{last}");
    assert!(
        site.titled("Theirs from the start").await["number"]
            .as_i64()
            .unwrap()
            < 10_000
    );
    assert_eq!(site.written().len(), written);
    assert_eq!(site.asked_for(), 1, "a card that came gets no second one");
}

/// The answer is lost, and somebody there archives the card, or puts it on another list and names it anew, before the server knows of it:
/// the history says which it is, and no second one is asked for.
#[tokio::test]
async fn a_card_that_is_archived_before_it_is_known_is_the_only_one() {
    let site = Site::with_new_work("makes-archived").await;
    let item = site.adds("Paint the gate", json!({})).await;
    let before = site.count().await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    let id = site.cards_titled("Paint the gate")[0]["id"].clone();
    site.there(|there, board| {
        there.set(
            board,
            id.as_str().unwrap(),
            KIM,
            "name",
            json!("Paint both gates"),
        );
        there.set(board, id.as_str().unwrap(), KIM, "closed", json!(true));
    });
    site.made_before(120);
    for _ in 0..4 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 1);
    let then = site
        .asks(Question::Item(item["id"].as_str().unwrap().to_owned()))
        .await["item"]
        .clone();
    assert_eq!(
        (&then["elsewhere"]["id"], &then["elsewhere"]["stands"]),
        (&id, &json!("archived")),
        "{then}"
    );
    assert_eq!(site.count().await, before);
}

/// This server's clock is minutes ahead of Trello's, or behind it: the card that no answer came for is found all the same, and one that is
/// not there is asked for again after a minute and not before.
#[tokio::test]
async fn a_clock_that_is_off_makes_no_second_card() {
    each_at_once([-300, 300], async |ahead| {
        // From the start, because no clock there is put back.
        let name = format!("makes-clock{ahead}");
        let site = Site::with_board(&name, |there| {
            there.mood.ahead = ahead;
            there.add("ferry-app", "Ferry app", KIM)
        });
        let site = site.await;
        site.looks(true).await;
        site.writes_back().await;
        site.new_work_goes(true).await;
        // It hears what time it is there with the next answer.
        site.after(1).await;
        let item = site.adds("Paint the gate", json!({})).await;
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        site.after(1).await;
        let then = site.titled("Paint the gate").await;
        let cards = site.cards_titled("Paint the gate");
        assert_eq!(then["elsewhere"]["id"], cards[0]["id"], "{ahead}: {then}");
        assert_eq!((&then["id"], cards.len()), (&item["id"], 1));

        site.there(|there, _| there.mood.makes_none = 1);
        site.adds("Oil the hinges", json!({})).await;
        site.looks(false).await;
        site.after(1).await;
        assert_eq!(site.asked_for(), 2, "{ahead}");
        site.made_before(120);
        for _ in 0..3 {
            site.after(1).await;
        }
        assert_eq!(site.asked_for(), 3, "{ahead}");
    })
    .await;
}

/// What a machine with a clock behind wrote before the card was asked for comes here only after that. It goes to the card, and what was there
/// when it was made does not.
#[tokio::test]
async fn what_comes_late_with_an_earlier_time_goes_too() {
    let site = Site::with_new_work("makes-late").await;
    let item = site.adds("Paint the gate", json!({"description": "Red."})).await;
    let id = &item["id"];
    site.acts(json!({"do": "comment", "id": id, "text": "From before it had one."}))
        .await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    assert_eq!(site.titled("Paint the gate").await["elsewhere"], Value::Null);
    site.made_before(-120);
    site.acts(
        json!({"do": "edit", "id": id, "title": {"was": "Paint the gate", "is": "Paint the quay gate"}}),
    )
    .await;
    site.acts(json!({"do": "move", "id": id, "list": "doing"})).await;
    site.acts(json!({"do": "comment", "id": id, "text": "I have begun."}))
        .await;
    site.there(|there, _| there.mood.fails = None);
    for _ in 0..3 {
        site.after(1).await;
    }
    let cards = site.cards_titled("Paint the quay gate");
    let [card] = &cards[..] else { panic!("{cards:?}") };
    let list = site.there(|there, board| there.list_named(board, "In progress"));
    assert_eq!((&card["idList"], &card["desc"]), (&json!(list), &json!("Red.")));
    assert_eq!(
        site.own_notes(card["id"].as_str().unwrap()),
        ["dana:\n\nI have begun."]
    );
    let then = site.titled("Paint the quay gate").await;
    assert_eq!((&then["id"], &then["list"]), (id, &json!("doing")));
    let written = site.written().len();
    site.after(61).await;
    assert_eq!((site.written().len(), site.asked_for()), (written, 1));
}

/// While one board makes the card of a work item, somebody says that it goes to another: that one makes none beside it.
#[tokio::test]
async fn two_boards_never_make_a_card_of_one_work_item() {
    let site = Site::with_new_work("makes-two").await;
    let other = site.has_another("Quays").await;

    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    assert_eq!(site.asked_for(), 1);
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": other, "name": "Quays"}}))
        .await;
    for _ in 0..4 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 1);
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        then["elsewhere"]["id"],
        site.cards_titled("Paint the gate")[0]["id"]
    );

    // One that is known not to be there does not keep it from the other.
    let second = site.adds("Oil the hinges", json!({})).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    site.acts(json!({"do": "onto", "id": second["id"], "board": {"id": other, "name": "Quays"}}))
        .await;
    site.after(1).await;
    assert_eq!(site.asked_for(), 2);
    site.made_before(120);
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 3);
    assert_eq!(site.titled("Oil the hinges").await["elsewhere"]["board"], "Quays");
}

/// The board is let go of between a card and the work item that it was made for, and brought again: it is that one's card.
#[tokio::test]
async fn a_board_that_is_let_go_of_meanwhile_brings_no_second_work_item() {
    let mut site = Site::with_new_work("makes-let-go").await;
    let item = site.adds("Paint the gate", json!({})).await;
    let before = site.count().await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    assert_eq!(site.titled("Paint the gate").await["elsewhere"], Value::Null);
    site.there(|there, _| there.mood.fails = None);
    // The server was started again before anything was read.
    site.starts_again();
    site.owner(ConnectionAsk::LetGo).await;
    // Another card can be on its way at that moment: what comes of it is waited for.
    let asks = site.with.disk.asking.turn().await;
    let kept = site.remembers();
    {
        let leaves = site.rig.works(&site.board, &kept);
        let mut leaves = std::pin::pin!(leaves);
        let waits = tokio::time::timeout(Duration::from_millis(200), &mut leaves);
        assert!(waits.await.is_err());
        drop(asks);
        assert_eq!(leaves.await, None);
    }
    site.after(1).await;
    site.brings(&site.board).await;
    site.starts_again();
    site.looks(true).await;
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        (&then["id"], &then["elsewhere"]["stands"]),
        (&item["id"], &json!("open"))
    );
    assert_eq!(site.count().await, before);
}

/// One that is left alone for a while is not forgotten because another, that was refused, has gone meanwhile.
async fn one_that_failed_is_asked_for_again_with_nobodys_help<T: AtTool>() {
    let site = Site::<T>::has_new_work("makes-again").await;
    let line = site.adds("---", json!({})).await;
    site.looks(false).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.adds("Oil the hinges", json!({})).await;
    site.looks(false).await;
    site.made_before(120);
    site.follower.settles_asked(&site.with).await;
    site.acts(json!({"do": "edit", "id": line["id"], "title": {"was": "---", "is": "Paint the gate"}}))
        .await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Paint the gate").len(), 1);
    assert_eq!(
        site.cards_titled("Oil the hinges").len(),
        0,
        "it is left alone for a while"
    );
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.cards_titled("Oil the hinges").len(), 1);
}

/// The card is known to its work item, and then the look fails: what stays here stays, though the machine that wrote it was ahead.
#[tokio::test]
async fn what_stays_here_does_so_when_the_look_fails() {
    let site = Site::with_new_work("makes-stays").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.acts(json!({"do": "comment", "id": item["id"], "text": "Not for them."}))
        .await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    // The comment is later than the request, by its time.
    site.made_before(50);
    let id = site.cards_titled("Paint the gate")[0]["id"].clone();
    let id = id.as_str().unwrap();
    // Another card is asked for after that, and is not answered for.
    site.there(|there, board| {
        let gone = there.numbered(board, 44);
        there.set(board, &gone, KIM, "closed", json!(true));
        there.mood.fails = Some(format!("cards/{gone}"));
    });
    site.after(1).await;
    assert_eq!(site.titled("Paint the gate").await["elsewhere"]["id"], id);
    assert_eq!(site.stands().await["held"], "down");
    site.there(|there, _| there.mood.fails = None);
    for _ in 0..3 {
        site.after(2).await;
    }
    assert_eq!(site.own_notes(id), [""; 0]);
}

/// A change of a card that is there is not answered for: new work gets its card meanwhile.
#[tokio::test]
async fn a_card_that_fails_keeps_no_other_from_being_made() {
    let site = Site::with_new_work("makes-beside").await;
    let one = site.adds("Oil the hinges", json!({})).await;
    site.looks(false).await;
    let card = site.cards_titled("Oil the hinges")[0]["id"].clone();
    site.there(|there, _| there.mood.fails = Some(format!("PUT /1/cards/{}", card.as_str().unwrap())));
    site.acts(json!({"do": "move", "id": one["id"], "list": "doing"}))
        .await;
    site.looks(false).await;
    site.adds("Paint the gate", json!({})).await;
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.cards_titled("Paint the gate").len(), 1);
}

/// No answer came for a card. Whatever else is to get one waits, on every board, and says so; that its board was told to wait keeps nobody.
async fn while_one_is_not_settled_the_others_wait<T: AtTool>() {
    let site = Site::<T>::has_new_work("makes-waits").await;
    let other = site.has_another("Quays").await;
    let first = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| {
        there.mood.makes_and_loses = 1;
        there.mood.fails = Some(T::ASKS_FOR_IT.to_owned());
    });
    site.looks(false).await;
    site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
        .await;
    let onto = json!({"onto": {"id": other, "name": "Quays"}});
    let second = site.adds("Oil the hinges", onto).await;
    for _ in 0..2 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 1);
    let stays = &site.follower.stand(&site.rig.team_ref, None)[&other].stays;
    let [stays] = &stays[..] else { panic!("{stays:?}") };
    assert_eq!(
        (json!(stays.number), stays.why, stays.on.as_deref()),
        (second["number"].clone(), Stays::Waits, None)
    );
    site.there(|there, _| there.mood.fails = None);
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 2);
    assert_eq!(site.follower.stand(&site.rig.team_ref, None)[&other].stays, []);
    assert_eq!(site.now_of(&second).await["elsewhere"]["board"], "Quays");
    assert_eq!(site.now_of(&first).await["elsewhere"]["board"], "Ferry app");
}

/// What is being made cannot be written down: nothing is asked for, because after a stop nobody would know of it.
#[tokio::test]
async fn nothing_is_asked_for_that_cannot_be_written_down() {
    let site = Site::with_new_work("makes-kept").await;
    let files = site.with.disk.directory().to_owned();
    let aside = files.with_extension("aside");
    std::fs::rename(&files, &aside).unwrap();
    site.adds("Paint the gate", json!({})).await;
    site.looks(false).await;
    assert_eq!(site.asked_for(), 0);
    std::fs::rename(&aside, &files).unwrap();
    for _ in 0..3 {
        site.after(2).await;
    }
    assert_eq!(
        (site.asked_for(), site.cards_titled("Paint the gate").len()),
        (1, 1)
    );
}

/// The card is there and its work item does not know it yet when the board is let go of, and somebody says that the work goes to another
/// board: that one makes none, and the work item gets the card that it has.
#[tokio::test]
async fn a_board_that_is_let_go_of_keeps_the_others_from_making_one() {
    let site = Site::with_new_work("makes-leaving").await;
    let other = site.has_another("Quays").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    site.there(|there, _| there.mood.fails = None);
    site.owner(ConnectionAsk::LetGo).await;
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": other, "name": "Quays"}}))
        .await;
    site.after(1).await;
    site.after(1).await;
    assert_eq!(site.asked_for(), 1);
    let kept = site.remembers();
    assert_eq!(site.rig.works(&site.board, &kept).await, None);
    site.after(1).await;
    assert_eq!(site.asked_for(), 1);
    let card = site.cards_titled("Paint the gate")[0]["id"].clone();
    assert_eq!(site.titled("Paint the gate").await["elsewhere"]["id"], card);
}

/// Trello is turned off for the team while a board is being let go of: what is remembered of it is there when that goes on.
#[tokio::test]
async fn what_a_board_that_is_let_go_of_needs_is_kept_while_trello_is_off() {
    let site = Site::with_new_work("makes-off").await;
    let of = site.engine().here().await.unwrap().remove(0);
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    site.there(|there, _| there.mood.fails = None);
    site.owner(ConnectionAsk::LetGo).await;
    let trial = |is| {
        let act = brigade_core::access::Act::Trial(
            site.rig.team_ref.clone(),
            "trello".to_owned(),
            is,
            BTreeSet::new(),
        );
        let browser = Some(DANA.to_owned());
        site.engine().app(crate::engine::AppAsk::Act { browser, act })
    };
    trial(None).await.unwrap();
    site.after(1).await;
    trial(Some(brigade_core::trials::For::Everybody)).await.unwrap();
    let kept = site.remembers();
    assert_eq!(site.rig.works(&site.board, &kept).await, None);
    let card = site.cards_titled("Paint the gate")[0]["id"].clone();
    assert_eq!(site.titled("Paint the gate").await["elsewhere"]["id"], card);
    // And it goes with the board.
    site.after(1).await;
    assert_eq!(site.with.disk.kept(&of.connection, &of.board), Kept::default());
}

/// No answer came for a card, and then the server may only read that board: that there is no card is found all the same, and another board
/// makes it.
#[tokio::test]
async fn a_board_that_may_only_be_read_keeps_no_other_waiting() {
    let site = Site::with_new_work("makes-barred").await;
    let other = site.has_another("Quays").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    site.there(|there, board| {
        let members = there.boards.get_mut(board).unwrap()["memberships"]
            .as_array_mut()
            .unwrap();
        let mut members = members.iter_mut();
        let own = members.find(|one| one["idMember"] == crate::gateway::trello::ACCOUNT);
        own.unwrap()["memberType"] = json!("observer");
    });
    let had = site.item(41).await;
    let title = json!({"was": had["title"], "is": "Another title"});
    site.acts(json!({"do": "edit", "id": had["id"], "title": title}))
        .await;
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": other, "name": "Quays"}}))
        .await;
    site.looks(false).await;
    site.made_before(600);
    for _ in 0..5 {
        site.after(10).await;
    }
    assert_eq!(site.asked_for(), 2);
    assert_eq!(site.titled("Paint the gate").await["elsewhere"]["board"], "Quays");
}

/// Between the making of a card and its first reading somebody there takes it to another list, gives it to Dana and puts a label on it.
/// Each of the three comes here and is said, whether or not an answer had come and though the server ended meanwhile.
#[tokio::test]
async fn what_is_done_to_a_new_card_before_it_is_read_is_not_lost() {
    each_at_once(
        [(false, false), (true, false), (true, true), (false, true)]
            .into_iter()
            .enumerate(),
        async |(nth, (is_lost, ends))| {
            let mut site = Site::with_new_work(&format!("makes-gap-{nth}")).await;
            let before = site.count().await;
            let item = site.adds("Paint the gate", json!({})).await;
            site.there(|there, _| {
                if is_lost {
                    there.mood.makes_and_loses = 1;
                } else {
                    there.mood.fails = Some("actions_limit".to_owned());
                }
            });
            site.looks(false).await;
            assert_eq!(site.titled("Paint the gate").await["elsewhere"], Value::Null);
            let card = site.cards_titled("Paint the gate")[0]["id"].clone();
            let card = card.as_str().unwrap();
            let label = site.there(|there, board| {
                there.mood.fails = None;
                let list = there.list_named(board, "In progress");
                there.set(board, card, KIM, "idList", json!(list));
                there.set(board, card, KIM, "idMembers", json!([THEIR_DANA]));
                let label = there.boards[board]["labels"][0].clone();
                there.set(board, card, KIM, "idLabels", json!([label["id"]]));
                label["name"].as_str().unwrap().to_owned()
            });
            if ends {
                site.starts_again();
            }
            for _ in 0..3 {
                site.after(1).await;
            }
            let then = site.titled("Paint the gate").await;
            assert_eq!(then["id"], item["id"]);
            assert_eq!(then["elsewhere"]["id"], card, "{then}");
            assert_eq!(then["list"], "doing", "{then}");
            assert!(
                then["assignee"].as_str().is_some_and(|who| !who.is_empty()),
                "{then}"
            );
            let tags = then["tags"].as_array().unwrap();
            assert!(
                tags.iter().any(|tag| label.contains(tag.as_str().unwrap())),
                "{label} {then}"
            );
            let there = site.card(card);
            assert_eq!(there["idMembers"], json!([THEIR_DANA]));
            assert_eq!((site.count().await, site.asked_for()), (before + 1, 1));
        },
    )
    .await;
}

/// The answer is lost, and somebody takes the card to another board before the server looked. Whatever Trello's history says of such a
/// card, and whichever board is looked at first, it stays the one card of one work item.
#[tokio::test]
async fn a_new_card_that_was_moved_to_another_board_is_the_only_one() {
    each_at_once(
        [
            (true, false, false),
            (true, true, false),
            (true, true, true),
            (false, false, false),
            (false, true, false),
            (false, true, true),
        ]
        .into_iter()
        .enumerate(),
        async |(nth, (is_followed, takes, is_named))| {
            let case = format!("followed {is_followed}, takes its history {takes}, named anew {is_named}");
            let site = Site::with_new_work(&format!("makes-went-{nth}")).await;
            let other = if is_followed {
                site.has_another("Quays").await
            } else {
                site.at.with(|there| there.add("labels", "Quays", KIM))
            };
            let item = site.adds("Paint the gate", json!({})).await;
            let before = site.count().await;
            site.there(|there, _| there.mood.makes_and_loses = 1);
            site.looks(false).await;
            let card = site.cards_titled("Paint the gate")[0]["id"].clone();
            let card = card.as_str().unwrap();
            site.there(|there, board| {
                there.takes_history = takes;
                let list = there.boards[&other]["lists"][0]["id"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                there.moves_to(board, card, (&other, &list), KIM);
                if is_named {
                    there.set(&other, card, KIM, "name", json!("Paint both gates"));
                }
            });
            for _ in 0..3 {
                site.after(1).await;
            }
            site.made_before(120);
            for _ in 0..4 {
                site.after(1).await;
            }
            assert_eq!((site.count().await, site.asked_for()), (before, 1), "{case}");
            let id = item["id"].as_str().unwrap().to_owned();
            let then = site.asks(Question::Item(id)).await["item"].clone();
            let from = &then["elsewhere"];
            assert_eq!(from["id"], card, "{case}: {then}");
            let is = if is_followed {
                ("Quays", "open")
            } else {
                ("Ferry app", "moved")
            };
            assert_eq!(
                (from["board"].as_str().unwrap(), from["stands"].as_str().unwrap()),
                is,
                "{case}: {then}"
            );
            if is_named && is_followed {
                assert_eq!(then["title"], "Paint both gates", "{case}");
            }
        },
    )
    .await;
}

/// While a board waits for a card that never was made, what a person makes elsewhere under the same title comes at once: it is known whose it is.
#[tokio::test]
async fn a_persons_card_of_the_same_name_comes_at_once() {
    let site = Site::with_new_work("makes-namesake").await;
    let other = site.has_another("Quays").await;
    site.adds("Paint the gate", json!({})).await;
    let before = site.count().await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    site.there(|there, _| {
        let list = there.boards[&other]["lists"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        there.make(&other, &list, KIM, "Paint the gate");
    });
    site.after(1).await;
    assert_eq!(site.count().await, before + 1);
    site.made_before(120);
    for _ in 0..4 {
        site.after(1).await;
    }
    assert_eq!((site.count().await, site.asked_for()), (before + 1, 2));
}

/// The first board is closed, or the server's account is taken off it, while a card is asked for there. That settles all the same. The second board
/// makes none where the first has one, and waits for somebody's word where Trello can say nothing of the first.
#[tokio::test]
async fn a_board_that_is_cut_off_keeps_no_other_one_waiting() {
    each_at_once(
        [
            (true, "and lost"),
            (true, "not"),
            (false, "not"),
            (true, "and known"),
            (false, "and known"),
        ]
        .into_iter()
        .enumerate(),
        async |(nth, (is_closed, made))| {
            let case = format!("closed {is_closed}, made {made}");
            let site = Site::with_new_work(&format!("makes-cut-{nth}")).await;
            let other = site.has_another("Quays").await;
            let item = site.adds("Paint the gate", json!({})).await;
            site.there(|there, _| match made {
                "and lost" => there.mood.makes_and_loses = 1,
                "not" => there.mood.makes_none = 1,
                // The card is there and was not read.
                _ => there.mood.fails = Some("actions_limit".to_owned()),
            });
            site.looks(false).await;
            site.there(|there, board| {
                there.mood.fails = None;
                if is_closed {
                    there.closes(board, true, KIM);
                } else {
                    there.take_off(board);
                }
            });
            site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": other, "name": "Quays"}}))
                .await;
            site.after(1).await;
            site.made_before(120);
            for _ in 0..4 {
                site.after(1).await;
            }
            if made != "and known" {
                assert_eq!((site.unclear().await.len(), site.asked_for()), (1, 1), "{case}");
                site.says_make_one(&item, (&other, "Quays")).await;
            }
            let then = site.titled("Paint the gate").await;
            let (on, asked) = if made == "and known" {
                ("Ferry app", 1)
            } else {
                ("Quays", 2)
            };
            assert_eq!(
                (then["elsewhere"]["board"].as_str(), site.asked_for()),
                (Some(on), asked),
                "{case}: {then}"
            );
        },
    )
    .await;
}

/// No answer came for a card, and the board is let go of before the server has looked: the card is its own work item's all the same,
/// also when the board is brought again.
#[tokio::test]
async fn a_card_without_an_answer_is_known_when_its_board_is_let_go_of() {
    let mut site = Site::with_new_work("makes-lost-let-go").await;
    let item = site.adds("Paint the gate", json!({})).await;
    let before = site.count().await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    site.owner(ConnectionAsk::LetGo).await;
    let kept = site.remembers();
    assert_eq!(site.rig.works(&site.board, &kept).await, None);
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        then["elsewhere"]["id"],
        site.cards_titled("Paint the gate")[0]["id"],
        "{then}"
    );
    site.after(1).await;
    site.brings(&site.board).await;
    site.starts_again();
    site.looks(true).await;
    site.after(1).await;
    let then = site.titled("Paint the gate").await;
    assert_eq!(
        (&then["id"], &then["elsewhere"]["stands"]),
        (&item["id"], &json!("open"))
    );
    assert_eq!((site.count().await, site.asked_for()), (before, 1));
}

const SAM: &str = "aaaaaaaaaaaaaaaaaaaaaa04";

impl<T: AtTool> Site<T> {
    /// The id of somebody here.
    async fn person(&self, name: &str) -> Value {
        let people = self.asks(Question::Board).await["people"].clone();
        let mut all = people.as_array().unwrap().iter();
        all.find(|one| one["name"] == name).unwrap()["id"].clone()
    }

    pub(super) async fn now_of(&self, item: &Value) -> Value {
        let id = item["id"].as_str().unwrap().to_owned();
        self.asks(Question::Item(id)).await["item"].clone()
    }

    /// Whoever is on the board is on that other one too, which has its labels as well.
    fn shares_people(&self, other: &str) {
        self.there(|there, board| {
            for field in ["members", "memberships", "labels"] {
                let all = there.boards[board][field].clone();
                there.boards.get_mut(other).unwrap()[field] = all;
            }
        });
    }
}

/// No answer came, and then an owner takes back that anything goes to that board: the work item is free for another one all the same.
#[tokio::test]
async fn a_board_that_nothing_goes_to_any_more_keeps_no_other_waiting() {
    let site = Site::with_new_work("makes-no-yes").await;
    let other = site.has_another("Quays").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
    })
    .await;
    site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": other, "name": "Quays"}}))
        .await;
    site.after(1).await;
    site.made_before(120);
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 2);
    assert_eq!(site.now_of(&item).await["elsewhere"]["board"], "Quays");
}

/// Two work items of one title go to two boards, and no answer came for the one: it does not take the other's card for its own.
async fn two_of_one_title_get_a_card_each<T: AtTool>() {
    let site = Site::<T>::has_new_work("makes-one-title").await;
    let other = site.has_another("Quays").await;
    let onto = json!({"onto": {"id": other, "name": "Quays"}});
    let second = site.adds("Follow up", onto).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    let first = site.adds("Follow up", json!({})).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    site.after(1).await;
    site.there(|there, _| there.mood.fails = None);
    site.made_before(120);
    for _ in 0..5 {
        site.after(1).await;
    }
    let on = |item: &Value| {
        (
            item["elsewhere"]["board"].clone(),
            item["elsewhere"]["id"].clone(),
        )
    };
    let (first, second) = (on(&site.now_of(&first).await), on(&site.now_of(&second).await));
    assert_eq!((&first.0, &second.0), (&json!("Ferry app"), &json!("Quays")));
    assert_ne!(first.1, second.1);
}

/// Neither was answered for, and only one of them is there: it is the one's whose board it is on.
#[tokio::test]
async fn of_two_of_one_title_the_right_one_gets_the_card() {
    // Which of the two is asked for first is not settled.
    each_at_once(0..4, async |nth| {
        let site = Site::with_new_work(&format!("makes-both-{nth}")).await;
        let other = site.has_another("Quays").await;
        let second = site
            .adds("Follow up", json!({"onto": {"id": other, "name": "Quays"}}))
            .await;
        let first = site.adds("Follow up", json!({})).await;
        site.there(|there, _| (there.mood.makes_none, there.mood.makes_and_loses) = (1, 1));
        site.looks(false).await;
        site.after(1).await;
        site.made_before(120);
        for _ in 0..5 {
            site.after(1).await;
        }
        let (first, second) = (site.now_of(&first).await, site.now_of(&second).await);
        assert_eq!(first["elsewhere"]["board"], "Ferry app");
        assert_eq!(second["elsewhere"]["board"], "Quays");
        assert_ne!(first["elsewhere"]["id"], second["elsewhere"]["id"]);
        assert_eq!(site.asked_for(), 3);
    })
    .await;
}

/// Somebody there takes a person off the new card and then takes it to another board, before anybody here has read it.
#[tokio::test]
async fn whoever_is_taken_off_a_card_that_is_moved_at_once_has_it_no_more() {
    each_at_once(
        [(false, false), (true, false), (true, true)]
            .into_iter()
            .enumerate(),
        async |(nth, (moves, is_lost))| {
            let site = Site::with_new_work(&format!("makes-off-{nth}")).await;
            let other = site.has_another("Quays").await;
            site.shares_people(&other);
            let sam = site.person("Sam Okafor").await;
            let item = site
                .adds("Paint the gate", json!({"assignee": {"person_id": sam}}))
                .await;
            site.there(|there, _| {
                if is_lost {
                    there.mood.makes_and_loses = 1;
                } else {
                    there.mood.fails = Some("actions_limit".to_owned());
                }
            });
            site.looks(false).await;
            let card = site.cards_titled("Paint the gate")[0].clone();
            assert_eq!(card["idMembers"], json!([SAM]));
            let card = card["id"].as_str().unwrap();
            site.there(|there, board| {
                there.mood.fails = None;
                assert!(there.turns((board, card), KIM, ("idMembers", SAM), false));
                if moves {
                    let list = there.boards[&other]["lists"][0]["id"]
                        .as_str()
                        .unwrap()
                        .to_owned();
                    there.moves_to(board, card, (&other, &list), KIM);
                }
            });
            for _ in 0..5 {
                site.after(1).await;
            }
            let then = site.now_of(&item).await;
            assert_eq!(
                then["elsewhere"]["board"],
                if moves { "Quays" } else { "Ferry app" }
            );
            assert_eq!(
                then["assignee"],
                Value::Null,
                "moves {moves}, lost {is_lost}: {then}"
            );
        },
    )
    .await;
}

/// The work is given to somebody else here, and a tag goes, before anybody has read the new card: that stands, wherever the card is by then.
#[tokio::test]
async fn what_is_changed_here_before_the_card_is_read_stands() {
    each_at_once(
        ["stays", "closed", "moved"].into_iter().enumerate(),
        async |(nth, how)| {
            let site = Site::with_new_work(&format!("makes-given-{nth}")).await;
            let other = site.has_another("Quays").await;
            site.shares_people(&other);
            let (sam, mira) = (site.person("Sam Okafor").await, site.person("Mira Lund").await);
            let more = json!({"assignee": {"person_id": sam}, "tags": ["Bug", "App"]});
            let item = site.adds("Paint the gate", more).await;
            site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
            site.looks(false).await;
            let card = site.cards_titled("Paint the gate")[0]["id"].clone();
            site.there(|there, board| {
                there.mood.fails = None;
                match how {
                    "closed" => there.boards.get_mut(board).unwrap()["closed"] = json!(true),
                    "moved" => {
                        let list = there.boards[&other]["lists"][0]["id"]
                            .as_str()
                            .unwrap()
                            .to_owned();
                        there.moves_to(board, card.as_str().unwrap(), (&other, &list), KIM);
                    }
                    _ => {}
                }
            });
            site.acts(json!({"do": "assign", "id": item["id"], "to": {"person_id": mira}}))
                .await;
            site.acts(json!({"do": "tag", "id": item["id"], "add": [], "remove": ["Bug"]}))
                .await;
            for _ in 0..3 {
                site.after(1).await;
            }
            if how == "closed" {
                site.there(|there, board| there.boards.get_mut(board).unwrap()["closed"] = json!(false));
            }
            for _ in 0..4 {
                site.after(1).await;
            }
            let then = site.now_of(&item).await;
            assert_eq!(
                (&then["assignee"], &then["tags"], &then["elsewhere"]["stands"]),
                (&json!("Mira Lund"), &json!(["App"]), &json!("open")),
                "{how}: {then}"
            );
        },
    )
    .await;
}

/// A card is on another board before it is known whose it is, and Trello does not say it for a while: that board is in step all the while, and
/// has the card with its comment once it is said.
#[tokio::test]
async fn a_board_is_in_step_though_one_of_its_cards_waits() {
    let site = Site::with_new_work("makes-in-step").await;
    let other = site.has_another("Quays").await;
    site.shares_people(&other);
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| {
        there.mood.makes_and_loses = 1;
        there.mood.fails = Some("members/me/actions".to_owned());
    });
    site.looks(false).await;
    let card = site.cards_titled("Paint the gate")[0]["id"].clone();
    let card = card.as_str().unwrap();
    site.there(|there, board| {
        let list = there.boards[&other]["lists"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        there.moves_to(board, card, (&other, &list), KIM);
        there.comment(&other, card, KIM, "Both sides of it");
    });
    let before = site.count().await;
    for _ in 0..5 {
        site.after(1).await;
    }
    let whole = site.at.count("cards/visible");
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.at.count("cards/visible"), whole, "nothing there changes");
    assert_eq!(site.now_of(&item).await["elsewhere"], Value::Null);
    site.there(|there, _| there.mood.fails = None);
    for _ in 0..4 {
        site.after(1).await;
    }
    assert_eq!((site.count().await, site.asked_for()), (before, 1));
    let then = site.now_of(&item).await;
    assert_eq!(
        (&then["elsewhere"]["id"], &then["elsewhere"]["board"]),
        (&json!(card), &json!("Quays"))
    );
    assert_eq!(then["comments"][0]["text"], "Both sides of it", "{then}");
}

/// While one card is waited for, a change here has Trello asked for it once a minute. That it is waited for is said, and the board is in step.
#[tokio::test]
async fn a_card_is_looked_for_once_a_minute() {
    let site = Site::with_new_work("makes-seldom").await;
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_none = 1);
    site.looks(false).await;
    let other = site.item(41).await;
    site.looks(false).await;
    let asked = site.at.count("members/me/actions");
    for nth in 0..4 {
        site.acts(json!({"do": "urgent", "id": other["id"], "is": nth % 2 == 0}))
            .await;
        site.looks(false).await;
    }
    assert_eq!(site.at.count("members/me/actions"), asked);
    site.there(|there, _| there.mood.fails = Some("members/me/actions".to_owned()));
    site.after(1).await;
    let stands = site.stands().await;
    assert_eq!(
        (&stands["held"], &stands["stays"][0]["why"]),
        (&Value::Null, &json!("waits"))
    );
}

/// How the cards of [`moved_across`] are.
#[derive(Clone, Copy, Debug)]
struct Across {
    titles: (&'static str, &'static str),
    is_renamed: bool,
    /// Whether the history names a card under the board that it is on now.
    takes_history: bool,
    /// Whether it is the first board's card that goes to the second, or the other way round.
    is_first: bool,
    ends: bool,
}

/// No answer comes for a card on each of two boards, and somebody takes the one that is there to the other board: each work item has the card
/// that was made for it, and no other.
async fn moved_across<T: AtTool>(name: &str, how: Across) {
    let mut site = Site::<T>::has_new_work(name).await;
    let other = site.has_another("Quays").await;
    let onto = json!({"onto": {"id": other, "name": "Quays"}});
    let second = site.adds(how.titles.1, onto).await;
    site.there(|there, _| {
        there.takes_history = how.takes_history;
        there.mood.makes_none = 1;
    });
    site.looks(false).await;
    let first = site.adds(how.titles.0, json!({})).await;
    let before = site.count().await;
    // Neither of the next two is answered for.
    site.there(|there, _| there.mood.makes_and_loses = 2);
    site.looks(false).await;
    let ferry = site.board.clone();
    let (from, to) = if how.is_first {
        (&ferry, &other)
    } else {
        (&other, &ferry)
    };
    let mut was_made = None;
    for _ in 0..12 {
        let made = site.at.with(|there| {
            let is_its = |entry: &&Value| {
                entry["type"] == "createCard" && entry["idMemberCreator"] == crate::gateway::trello::ACCOUNT
            };
            let entry = there.history[from].iter().find(is_its)?;
            Some(entry["data"]["card"]["id"].as_str().unwrap().to_owned())
        });
        if made.is_some() && was_made.is_none() {
            let card = made.clone().unwrap();
            site.at.with(|there| {
                let list = there.boards[to]["lists"][0]["id"].as_str().unwrap().to_owned();
                if how.is_renamed {
                    there.set(from, &card, KIM, "name", json!("Something else"));
                }
                there.moves_to(from, &card, (to, &list), KIM);
            });
            was_made = made;
            if how.ends {
                site.starts_again();
            }
        }
        site.after(1).await;
        site.made_before(120);
    }
    let (one, two) = (site.now_of(&first).await, site.now_of(&second).await);
    let (its, others) = if how.is_first { (&one, &two) } else { (&two, &one) };
    assert_eq!(its["elsewhere"]["id"], json!(was_made), "{how:?}: {one} {two}");
    assert!(others["elsewhere"]["id"].is_string(), "{how:?}: {one} {two}");
    assert_ne!(one["elsewhere"]["id"], two["elsewhere"]["id"], "{how:?}");
    assert_eq!((site.count().await, site.asked_for()), (before, 3), "{how:?}");
}

/// All four ways of one pair of titles, side by side; the server ends in between in two of them.
async fn moved_across_each_way<T: AtTool>(
    name: &str,
    titles: (&'static str, &'static str),
    is_renamed: bool,
) {
    let one = async |bits: u8| {
        let how = Across {
            titles,
            is_renamed,
            takes_history: bits & 1 > 0,
            is_first: bits & 2 == 0,
            ends: bits == 1 || bits == 2,
        };
        moved_across::<T>(&format!("{name}-{bits}"), how).await;
    };
    tokio::join!(one(0), one(1), one(2), one(3));
}

async fn cards_of_one_title_on_two_boards_are_never_mixed_up<T: AtTool>() {
    moved_across_each_way::<T>("makes-one", ("Follow up", "Follow up"), false).await;
}

#[tokio::test]
async fn cards_of_two_titles_on_two_boards_are_never_mixed_up() {
    moved_across_each_way::<Trello>("makes-other", ("Paint the gate", "Oil the hinges"), false).await;
}

async fn cards_that_are_renamed_are_never_mixed_up<T: AtTool>() {
    moved_across_each_way::<T>("makes-named", ("Paint the gate", "Oil the hinges"), true).await;
}

/// No answer came, and a person makes a card of that title there in the same minute and takes it to a board that nobody follows: it is theirs.
async fn a_persons_card_is_never_taken_for_the_one_that_was_asked_for<T: AtTool>() {
    each_at_once(0..4, async |bits| {
        let (takes, moves) = (bits & 1 > 0, bits & 2 > 0);
        let site = Site::<T>::has_new_work(&format!("makes-person-{bits}")).await;
        let item = site.adds("Follow up", json!({})).await;
        site.there(|there, _| there.mood.makes_none = 1);
        site.looks(false).await;
        let card = site.there(|there, board| {
            there.takes_history = takes;
            let list = there.list_named(board, "Next up");
            let card = there.make(board, &list, KIM, "Follow up");
            if moves {
                let to = there.add("labels", "Elsewhere", KIM);
                let list = there.boards[&to]["lists"][0]["id"].as_str().unwrap().to_owned();
                there.moves_to(board, &card, (&to, &list), KIM);
            }
            card
        });
        for _ in 0..5 {
            site.after(1).await;
            site.made_before(120);
        }
        // Nobody tells any more who made the one that was taken away.
        let is_unclear = moves && takes;
        assert_eq!(site.unclear().await.len(), usize::from(is_unclear), "{bits}");
        if is_unclear {
            site.says_make_one(&item, (&site.board, "Ferry app")).await;
        }
        let then = site.now_of(&item).await;
        assert!(then["elsewhere"]["id"].is_string(), "{bits}: {then}");
        assert_ne!(then["elsewhere"]["id"], card, "{bits}: {then}");
        assert_eq!(
            (&then["elsewhere"]["stands"], site.asked_for()),
            (&json!("open"), 2)
        );
    })
    .await;
}

/// The server ends at each point between what it writes down and what it asks: the work item has one card, and it is its own.
#[tokio::test]
async fn a_stop_at_any_point_leaves_one_card() {
    each_at_once(
        ["written", "asked", "known to the board", "all written"],
        async |point| {
            let mut site = Site::with_new_work(&format!("makes-point-{}", point.len())).await;
            let item = site.adds("Paint the gate", json!({})).await;
            let before = site.count().await;
            site.there(|there, _| match point {
                // What is on the disk is the same as when it ends right before it asks, or before an answer comes.
                "written" => there.mood.makes_none = 1,
                "asked" => there.mood.makes_and_loses = 1,
                _ => there.mood.fails = Some("actions_limit".to_owned()),
            });
            site.looks(false).await;
            if point == "known to the board" {
                let work = site.engine().here().await.unwrap().remove(0);
                let went = site.with.disk.kept(&work.connection, &work.board).went;
                let making = went.making[item["id"].as_str().unwrap()].clone();
                let made_at = brigade_connect::trello::made_at(&making.card.id).unwrap();
                let back = |asked: &mut super::super::super::asked::Asked| {
                    asked.known.clear();
                    asked.open = Some(super::super::super::asked::Open {
                        team_ref: work.team_ref.clone(),
                        connection: work.connection.clone(),
                        board: work.board.clone(),
                        name: "Ferry app".to_owned(),
                        item: item["id"].as_str().unwrap().to_owned(),
                        by: crate::gateway::trello::ACCOUNT.to_owned(),
                        there: made_at,
                        mark: None,
                        is_let_go: false,
                        making,
                    });
                };
                site.with.disk.asking.changes(back).unwrap();
            }
            site.starts_again();
            site.there(|there, _| there.mood.fails = None);
            site.adds("Oil the hinges", json!({})).await;
            for _ in 0..6 {
                site.after(1).await;
                site.made_before(120);
            }
            let then = site.now_of(&item).await;
            let cards = site.cards_titled("Paint the gate");
            assert_eq!(
                (cards.len(), &then["elsewhere"]["id"]),
                (1, &cards[0]["id"]),
                "{point}"
            );
            assert_eq!(site.cards_titled("Oil the hinges").len(), 1, "{point}");
            assert_eq!(site.count().await, before + 1, "{point}");
        },
    )
    .await;
}

/// Two cards of the account are there that no answer came for: neither is taken, the work item says so, and gets one card once somebody says
/// that it is to have one, however many do. Nobody else waits for that.
#[tokio::test]
async fn what_cannot_be_told_waits_for_somebodys_word() {
    let mut site = Site::with_new_work("makes-unclear").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    site.there(|there, board| {
        let list = there.list_named(board, "Next up");
        there.make(board, &list, crate::gateway::trello::ACCOUNT, "By hand");
    });
    site.after(1).await;
    site.made_before(120);
    site.after(1).await;
    site.adds("Oil the hinges", json!({})).await;
    site.starts_again();
    for _ in 0..3 {
        site.after(1).await;
    }
    let mut said = site.stands().await["stays"].clone();
    let asked_at = said[0]["asked_at"].take();
    let unclear = json!([{"number": item["number"], "why": "unclear", "on": "Ferry app", "asked_at": null}]);
    assert_eq!(said, unclear);
    assert_eq!(site.cards_titled("Oil the hinges").len(), 1);
    assert_eq!(site.asked_for(), 2);

    // Whoever does not say which request that is over was not told, as one whose page was offline: nothing comes of it.
    for unclear in [None, Some("2026-12-30T10:00:00Z")] {
        let on = json!({"id": site.board, "name": "Ferry app"});
        site.acts(json!({"do": "onto", "id": item["id"], "board": on, "unclear": unclear}))
            .await;
        site.after(1).await;
        assert_eq!((site.unclear().await.len(), site.asked_for()), (1, 2));
    }
    let on = site.board.clone();
    let word = json!({"do": "onto", "id": item["id"], "board": {"id": on, "name": "Ferry app"}, "unclear": asked_at});
    for word in [word.clone(), word] {
        site.acts(word).await;
    }
    for _ in 0..3 {
        site.after(1).await;
    }
    assert_eq!(site.asked_for(), 3);
    assert_eq!(site.stands().await["stays"], Value::Null);
    let then = site.now_of(&item).await;
    assert_eq!(then["elsewhere"]["stands"], "open", "{then}");
}

/// Whoever found the card there says that the work item stays here: that is said no more, and no card is made.
#[tokio::test]
async fn what_cannot_be_told_can_be_kept_here() {
    let site = Site::with_new_work("makes-unclear-here").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, board| {
        there.mood.makes_and_loses = 1;
        let list = there.list_named(board, "Next up");
        there.make(board, &list, crate::gateway::trello::ACCOUNT, "By hand");
    });
    site.looks(false).await;
    site.made_before(5);
    site.after(1).await;
    site.made_before(120);
    for _ in 0..2 {
        site.after(1).await;
    }
    assert_eq!(site.stands().await["stays"][0]["why"], "unclear");
    site.acts(json!({"do": "onto", "id": item["id"], "board": null}))
        .await;
    for _ in 0..2 {
        site.after(1).await;
    }
    assert_eq!(
        (site.stands().await["stays"].clone(), site.asked_for()),
        (Value::Null, 1)
    );
}

/// Why nobody will ever say what came of a request.
#[derive(Clone, Copy, Debug)]
enum NeverSaid {
    /// The key or the token was taken back, or the account is gone. It is mended later.
    Refused,
    /// The operator gave the server another account.
    OfAnother,
    /// Trello answers everything else.
    FailsAlone,
}

/// Trello never says what came of a card that it was asked for: that work item says that nobody knows, and gets none by itself. Everybody else
/// goes on, and says until then that they wait for Trello.
#[tokio::test]
async fn one_that_nobody_will_ever_tell_of_holds_up_no_other() {
    each_at_once(
        [NeverSaid::Refused, NeverSaid::OfAnother, NeverSaid::FailsAlone],
        async |how| {
            let site = Site::with_new_work(&format!("makes-never-{how:?}").to_lowercase()).await;
            let other = site.has_another("Quays").await;
            let item = site.adds("Paint the gate", json!({})).await;
            site.there(|there, _| there.mood.makes_and_loses = 1);
            site.looks(false).await;
            let onto = json!({"onto": {"id": other, "name": "Quays"}});
            let next = site.adds("Oil the hinges", onto).await;
            let is_there = async || site.now_of(&next).await["elsewhere"]["board"] == "Quays";
            match how {
                NeverSaid::Refused => site.there(|there, _| there.mood.refuses = true),
                NeverSaid::FailsAlone => {
                    site.there(|there, _| there.mood.fails = Some("members/me/actions".to_owned()));
                }
                NeverSaid::OfAnother => {
                    // What the account before it made is not this one's.
                    let by = "aaaaaaaaaaaaaaaaaaaaaa99".to_owned();
                    let asked =
                        |asked: &mut super::super::super::asked::Asked| asked.open.as_mut().unwrap().by = by;
                    site.with.disk.asking.changes(asked).unwrap();
                }
            }
            site.looks(false).await;
            if matches!(how, NeverSaid::FailsAlone) {
                let boards = site.followed().await["boards"].clone();
                let quays = boards.as_array().unwrap().iter().find(|one| one["id"] == other);
                assert_eq!(quays.unwrap()["stays"][0]["why"], "waits", "{boards}");
                for _ in 0..8 {
                    site.after(1).await;
                    site.made_before(120);
                }
                assert!(!is_there().await, "it can be mended yet");
            }
            for _ in 0..4 {
                site.after(1).await;
                site.made_before(120);
            }
            site.there(|there, _| there.mood.refuses = false);
            for _ in 0..3 {
                site.after(3).await;
            }
            assert!(is_there().await, "{how:?}");
            let boards = site.followed().await["boards"].clone();
            let ferry = boards
                .as_array()
                .unwrap()
                .iter()
                .find(|one| one["id"] == site.board);
            let says = &ferry.unwrap()["stays"];
            assert_eq!(
                (
                    says.as_array().unwrap().len(),
                    &says[0]["number"],
                    &says[0]["why"],
                    &says[0]["on"]
                ),
                (1, &item["number"], &json!("unclear"), &json!("Ferry app")),
                "{how:?}"
            );
            assert_eq!(site.now_of(&item).await["elsewhere"], Value::Null, "{how:?}");
            assert_eq!(site.asked_for(), 2, "{how:?}");
        },
    )
    .await;
}

/// Trello does not answer, and an owner lets go of the board that its last request was for: they read which work item can have a card there, and
/// the board goes at once. Later Trello says what came of it. Where a card is there, another board makes none before somebody says so.
#[tokio::test]
async fn a_board_is_let_go_of_though_trello_does_not_answer() {
    each_at_once([true, false], async |is_made| {
        let mut site = Site::with_new_work(&format!("makes-goes-{is_made}")).await;
        let other = site.has_another("Quays").await;
        let item = site.adds("Paint the gate", json!({})).await;
        site.there(|there, _| {
            there.mood.makes_and_loses = usize::from(is_made);
            there.mood.makes_none = usize::from(!is_made);
        });
        site.looks(false).await;
        assert_eq!(site.stands().await["waits_for"], item["number"]);
        site.there(|there, _| there.mood.is_down = true);
        site.after(1).await;
        site.owner(ConnectionAsk::LetGo).await;
        assert_eq!(site.rig.works(&site.board, &site.remembers()).await, None);
        let boards = site.followed().await["boards"].clone();
        assert_eq!(boards.as_array().unwrap().len(), 1, "{boards}");
        assert_eq!(boards[0]["waits_for"], Value::Null, "it is not that one's");

        site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": other, "name": "Quays"}}))
            .await;
        site.starts_again();
        site.after(1).await;
        assert_eq!(site.asked_for(), 1, "nobody asks before that is settled");
        site.there(|there, _| there.mood.is_down = false);
        for _ in 0..4 {
            site.after(3).await;
            site.made_before(120);
        }
        let (then, quays) = (site.now_of(&item).await, site.stands().await);
        if is_made {
            assert_eq!(then["elsewhere"], Value::Null, "{then}");
            assert_eq!(quays["stays"][0]["why"], "unclear", "{quays}");
            assert_eq!(quays["stays"][0]["on"], "Ferry app", "{quays}");
            assert_eq!(site.asked_for(), 1);
            // Brought again, the card there is a work item of its own, as is said.
            let before = site.count().await;
            site.brings(&site.board).await;
            assert_eq!(site.count().await, before + 1);
        } else {
            assert_eq!(then["elsewhere"]["board"], "Quays", "{then} {quays}");
            assert_eq!(site.asked_for(), 2);
        }
    })
    .await;
}

/// No answer came for a card, somebody takes it to a board that the team has not here, and an owner brings that one: the card is its own work
/// item's, and comes as no other.
#[tokio::test]
async fn a_board_that_is_brought_meanwhile_brings_no_card_of_ours_as_new() {
    let site = Site::with_new_work("makes-brought").await;
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    let card = site.cards_titled("Paint the gate")[0]["id"].clone();
    let other = site.there(|there, board| {
        let other = there.add("labels", "Quays", KIM);
        there.boards.get_mut(&other).unwrap()["memberships"] =
            json!([{"idMember": crate::gateway::trello::ACCOUNT, "memberType": "normal"}]);
        let list = there.boards[&other]["lists"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        there.moves_to(board, card.as_str().unwrap(), (&other, &list), KIM);
        other
    });
    goes_by(&site.with.trello, Duration::from_secs(60));
    let of = Asking {
        team_ref: &site.rig.team_ref,
        team_name: "ops",
        is_alone: true,
        follows: None,
    };
    site.with.trello.look_for(of, false, "").await.unwrap();
    let look = site
        .with
        .trello
        .look(of, std::slice::from_ref(&other), Duration::from_secs(60))
        .await;
    let Looked::Read(together) = look.unwrap() else {
        panic!("it is still being read")
    };
    let reading = together.only();
    site.rig.brings_it(reading).await;
    assert_eq!(site.rig.works(&other, &site.remembers()).await, None);
    for _ in 0..4 {
        site.after(1).await;
        site.made_before(120);
    }
    let board = site.asks(Question::Board).await;
    let named = { board["items"].as_array().unwrap().iter() }.filter(|one| one["title"] == "Paint the gate");
    assert_eq!(named.count(), 1);
    let then = site.now_of(&item).await;
    assert_eq!(
        (&then["elsewhere"]["id"], &then["elsewhere"]["board"]),
        (&card, &json!("Quays")),
        "{then}"
    );
    assert_eq!(site.asked_for(), 1);
}

impl Site {
    /// The numbers of the work items that say that this card is theirs.
    async fn whose(&self, card: &str) -> Vec<(i64, String, String)> {
        let board = self.asks(Question::Board).await;
        let mut whose = Vec::new();
        for row in board["items"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap().to_owned();
            let item = self.asks(Question::Item(id)).await["item"].clone();
            if item["elsewhere"]["id"] == card {
                let text = |of: &Value| of.as_str().unwrap_or_default().to_owned();
                whose.push((
                    item["number"].as_i64().unwrap(),
                    text(&item["title"]),
                    text(&item["elsewhere"]["stands"]),
                ));
            }
        }
        whose
    }

    fn first_list(&self, board: &str) -> String {
        self.there(|there, _| there.boards[board]["lists"][0]["id"].as_str().unwrap().to_owned())
    }

    async fn settles_down(&self) {
        for _ in 0..3 {
            self.after(1).await;
        }
        self.made_before(120);
        for _ in 0..4 {
            self.after(1).await;
        }
    }
}

/// The card is taken to a board that the team only now brings, before it is known whose it is.
#[tokio::test]
async fn a_card_is_on_a_board_that_is_brought_before_it_is_known() {
    each_at_once([false, true], async |is_answered| {
        let site = Site::with_new_work(&format!("makes-r-brought-{is_answered}")).await;
        let other = site.at.with(|there| there.add("labels", "Quays", KIM));
        site.adds("Paint the gate", json!({})).await;
        site.there(|there, _| match is_answered {
            false => there.mood.makes_and_loses = 1,
            true => there.mood.fails = Some("actions_limit".to_owned()),
        });
        site.looks(false).await;
        let card = site.cards_titled("Paint the gate")[0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let list = site.first_list(&other);
        site.there(|there, board| {
            there.mood.fails = None;
            there.moves_to(board, &card, (&other, &list), KIM);
        });
        site.brings(&other).await;
        site.settles_down().await;
        let whose = site.whose(&card).await;
        assert_eq!(whose.len(), 1, "answered {is_answered}: {whose:?}");
    })
    .await;
}

/// Somebody archives the card before it is known whose it is, and the owner has the archived cards come.
#[tokio::test]
async fn a_card_is_archived_before_it_is_known_and_the_archived_come() {
    let site = Site::with_new_work("makes-r-archived").await;
    let its = site.stands().await["archived"].clone();
    let all = usize::try_from(its["can_come"].as_u64().unwrap()).unwrap();
    assert!(all > 0, "{its}");
    let item = site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    let card = site.cards_titled("Paint the gate")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    site.there(|there, board| there.set(board, &card, KIM, "closed", json!(true)));
    site.brings_the_archived(all).await.unwrap();
    let reads = Archived(Archive::of(&site, 9), site.remembers());
    assert_eq!(site.rig.works(&site.board, &reads).await, None);
    site.settles_down().await;
    let whose = site.whose(&card).await;
    assert_eq!(whose.len(), 1, "{whose:?}");
    // It is the one that it was made for, which stands as archived now.
    let its = site.now_of(&item).await;
    assert_eq!(its["elsewhere"]["id"], card, "{its}");
}

/// The key is refused for a moment while a board is let go of, and the next board's request is lost within ten seconds.
#[tokio::test]
async fn no_other_gets_the_card_of_a_board_that_is_let_go_of() {
    let site = Site::with_new_work("makes-r-refused").await;
    let other = site.has_another("Quays").await;
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    let card = site.cards_titled("Paint the gate")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    site.owner(ConnectionAsk::LetGo).await;
    let kept = site.remembers();
    site.there(|there, _| there.mood.refuses = true);
    assert_eq!(site.rig.works(&site.board, &kept).await, None);
    site.there(|there, _| {
        there.mood.refuses = false;
        there.mood.makes_none = 1;
    });
    let onto = json!({"onto": {"id": other, "name": "Quays"}});
    let second = site.adds("Oil the hinges", onto).await;
    site.looks(false).await;
    site.settles_down().await;
    let then = site.now_of(&second).await;
    assert_ne!(then["elsewhere"]["id"], card, "{then}");
}

/// No answer came for twenty seconds, and then the server is started again: how long is the card waited for from there on?
#[tokio::test]
async fn a_start_begins_the_minute_anew() {
    each_at_once([false, true], async |starts| {
        let mut site = Site::with_new_work(&format!("makes-r-start-{starts}")).await;
        site.adds("Paint the gate", json!({})).await;
        site.there(|there, _| there.mood.makes_none = 1);
        site.looks(false).await;
        // The request was given up after its twenty seconds: it was asked for so long before the answer was lost.
        let back = |asked: &mut super::super::super::asked::Asked| {
            asked.open.as_mut().unwrap().there.seconds -= 20;
        };
        site.with.disk.asking.changes(back).unwrap();
        if starts {
            site.starts_again();
        }
        // 42 seconds after the answer was lost.
        site.made_before(42);
        site.after(1).await;
        site.after(1).await;
        // And at 45 the card is there.
        site.there(|there, board| {
            let list = there.list_named(board, "Next up");
            there.make(board, &list, crate::gateway::trello::ACCOUNT, "Paint the gate");
        });
        for _ in 0..3 {
            site.after(1).await;
        }
        let cards = site.cards_titled("Paint the gate");
        assert_eq!(
            cards.len(),
            1,
            "started again {starts}, asked {}",
            site.asked_for()
        );
    })
    .await;
}

/// The card is taken to a board that the account is not on, and Trello tells of the making there from then on.
#[tokio::test]
async fn a_card_that_was_taken_where_the_account_is_not_is_not_known() {
    each_at_once([false, true], async |takes| {
        let site = Site::with_new_work(&format!("makes-r-private-{takes}")).await;
        let other = site.at.with(|there| there.add("labels", "Private", KIM));
        site.adds("Paint the gate", json!({})).await;
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        let card = site.cards_titled("Paint the gate")[0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let list = site.first_list(&other);
        site.there(|there, board| {
            there.takes_history = takes;
            there.moves_to(board, &card, (&other, &list), KIM);
            there.take_off(&other);
        });
        site.settles_down().await;
        assert_eq!(site.asked_for(), 1, "takes its history {takes}");
    })
    .await;
}

/// As the first of these, with an answer that came: the look after it failed, so that the work item does not know its card yet.
#[tokio::test]
async fn a_card_that_was_answered_for_is_on_a_board_that_is_brought() {
    let site = Site::with_new_work("makes-r-brought-answered").await;
    let other = site.at.with(|there| there.add("labels", "Quays", KIM));
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.fails = Some("actions_limit".to_owned()));
    site.looks(false).await;
    let card = site.cards_titled("Paint the gate")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(site.with.disk.asking.now().open.is_none(), "it was answered");
    let list = site.first_list(&other);
    site.there(|there, board| {
        there.mood.fails = None;
        there.moves_to(board, &card, (&other, &list), KIM);
    });
    site.brings(&other).await;
    site.settles_down().await;
    let whose = site.whose(&card).await;
    assert_eq!(whose.len(), 1, "{whose:?}");
}

/// The file of what is asked for is there and cannot be read when the server starts.
#[tokio::test]
async fn what_was_asked_for_cannot_be_read_at_a_start() {
    use std::os::unix::fs::PermissionsExt;
    let mut site = Site::with_new_work("makes-r-unreadable").await;
    site.adds("Paint the gate", json!({})).await;
    site.there(|there, _| there.mood.makes_and_loses = 1);
    site.looks(false).await;
    let file = site.with.disk.directory().join("asked.json");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    site.starts_again();
    site.settles_down().await;
    assert_eq!(site.asked_for(), 1);
}

/// A server of before this brought the card as a work item of its own, and then this one goes on: the card stays with that work item, somebody is
/// asked about the other one, and what comes after gets its card.
#[tokio::test]
async fn a_card_that_another_has_by_now_is_not_given_twice() {
    each_at_once([false, true], async |is_known| {
        let mut site = Site::with_new_work(&format!("makes-back-{is_known}")).await;
        let item = site.adds("Paint the gate", json!({})).await;
        site.there(|there, _| there.mood.makes_and_loses = 1);
        site.looks(false).await;
        let card = site.cards_titled("Paint the gate")[0]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        // That server knows nothing of the file.
        let file = site.with.disk.directory().join("asked.json");
        let had = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        site.starts_again();
        site.acts(json!({"do": "onto", "id": item["id"], "board": null}))
            .await;
        site.after(1).await;
        assert_eq!(site.whose(&card).await.len(), 1);
        assert_eq!(site.now_of(&item).await["elsewhere"], Value::Null);
        std::fs::write(&file, had).unwrap();
        site.starts_again();
        if is_known {
            site.made_before(5);
        }
        site.acts(json!({"do": "onto", "id": item["id"], "board": {"id": site.board, "name": "Ferry app"}}))
            .await;
        site.settles_down().await;
        site.adds("Oil the hinges", json!({})).await;
        site.settles_down().await;
        assert_eq!(site.cards_titled("Oil the hinges").len(), 1);
        assert_eq!(site.whose(&card).await.len(), 1);
        assert_eq!(site.now_of(&item).await["elsewhere"], Value::Null);
        assert_eq!(site.unclear().await.len(), 1);
    })
    .await;
}
