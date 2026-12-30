//! Work that was made here, and its card there.

use super::*;

impl Site {
    /// Dana lets new work go there too. What was made in the very second of the yes does not go, so this ends in the next.
    async fn new_work_goes(&self, is_on: bool) {
        self.owner(|browser, team, tool, board| ConnectionAsk::NewWork(browser, team, tool, board, is_on))
            .await;
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }

    async fn with_new_work(name: &str) -> Self {
        let site = Self::new(name).await;
        site.looks(true).await;
        site.writes_back().await;
        site.new_work_goes(true).await;
        site
    }

    /// Adds a work item and answers with it. `onto`: what is said of the board there; nothing where it is null.
    async fn adds(&self, title: &str, more: Value) -> Value {
        let mut act = json!({"do": "add", "title": title, "list": "todo"});
        act.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        self.acts(act).await;
        self.titled(title).await
    }

    async fn titled(&self, title: &str) -> Value {
        let board = self.asks(Question::Board).await;
        let mut items = board["items"].as_array().unwrap().iter();
        let Some(row) = items.rfind(|item| item["title"] == title) else {
            return Value::Null;
        };
        let id = row["id"].as_str().unwrap().to_owned();
        self.asks(Question::Item(id)).await["item"].clone()
    }

    /// The cards there with that title.
    fn cards_titled(&self, title: &str) -> Vec<Value> {
        self.there(|there, board| {
            let all = there.boards[board]["cards"].as_array().unwrap().iter();
            all.filter(|card| card["name"] == title).cloned().collect()
        })
    }

    /// How often a card was asked for.
    fn asked_for(&self) -> usize {
        let asked = self.at.stand_in.asked();
        { asked.iter() }
            .filter(|asked| asked.named().ends_with(" /1/cards"))
            .count()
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
#[tokio::test]
async fn new_work_is_there_at_once() {
    let site = Site::with_new_work("makes").await;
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

/// Nothing goes to a board without its owner's word for that board, and only what is meant for it.
#[tokio::test]
async fn only_what_is_meant_for_it_goes() {
    let site = Site::new("makes-meant").await;
    site.looks(true).await;
    let (board, name) = (site.board.clone(), "Ferry app");
    let there = json!({"onto": {"id": board, "name": name}});
    let early = site.adds("Said before the yes", there.clone()).await;
    site.adds("From before the switch", json!({})).await;
    site.after(1).await;
    assert_eq!(site.asked_for(), 0, "nobody said yes");
    assert_eq!(early["goes_to"]["board"], name);

    site.writes_back().await;
    site.adds("Nobody said a word", json!({})).await;
    site.adds("Meant for it", there).await;
    site.looks(false).await;
    assert_eq!(site.cards_titled("Said before the yes").len(), 1);
    assert_eq!(site.cards_titled("Meant for it").len(), 1);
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
#[tokio::test]
async fn an_answer_that_never_comes_makes_no_second_card() {
    let mut site = Site::with_new_work("makes-lost").await;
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
    let kept = |its: &mut Its| {
        let making = its.kept.went.making.values_mut();
        making.for_each(|one| one.at.seconds -= 120);
    };
    held(&site.follower.its).values_mut().for_each(kept);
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
#[tokio::test]
async fn a_stop_between_the_card_and_the_board_leaves_one_of_each() {
    let mut site = Site::with_new_work("makes-stop").await;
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
            {"number": line["number"], "why": "refused"},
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
    for is_switch in [true, false] {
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
                false => ConnectionAsk::WriteBack(browser, team, tool, board, false),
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
    }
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
