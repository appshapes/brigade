//! What is made here gets its issue at Jira, once.

use super::*;

impl Space {
    /// What is made here goes there too. What was made in the very second of the yes does not go, so this ends in the next.
    async fn new_work_goes(&self) {
        self.owner(|browser, team, tool, space| {
            ConnectionAsk::NewWork(browser, team, tool, space, (Some(true), None))
        })
        .await;
        in_the_next_second().await;
    }

    /// Somebody adds a work item to the list of that name.
    async fn adds(&self, title: &str, list: &str, more: Value) -> Value {
        let key = self.key_of(list).await;
        let mut act = json!({"do": "add", "title": title, "list": key});
        act.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        self.acts(act).await;
        self.titled(title).await
    }

    async fn titled(&self, title: &str) -> Value {
        let board = self.asks(Question::Board).await;
        let mut items = board["items"].as_array().unwrap().iter();
        let row = items.rfind(|item| item["title"] == title).unwrap();
        let id = row["id"].as_str().unwrap().to_owned();
        self.asks(Question::Item(id)).await["item"].clone()
    }

    /// Somebody puts one there by itself.
    async fn goes_onto(&self, item: &Value) {
        let on = json!({"id": self.id, "name": "Quay app"});
        self.acts(json!({"do": "onto", "id": item["id"], "board": on}))
            .await;
    }

    /// What is there of the one issue with that title.
    fn there(&self, title: &str) -> [Value; 5] {
        let keys = self.at.titled(0, title);
        let [key] = keys.as_slice() else {
            panic!("{keys:?}")
        };
        let its = self.at.fields(0, key);
        let (status, who) = (&its["status"]["name"], &its["assignee"]["accountId"]);
        [
            &its["issuetype"]["name"],
            status,
            who,
            &its["labels"],
            &its["description"],
        ]
        .map(Value::clone)
    }
}

/// What is made here is there with its words at once, and then with its list, its person and its tags, like any other change. It keeps what it
/// has here, gets the tag of its type and its key from there, and nothing goes round.
#[tokio::test]
async fn new_work_gets_its_issue_there_once() {
    let space = Space::writes("makes").await;
    space
        .at
        .edit(0, "QUAY-4", |fields| fields["labels"] = json!(["harbour"]));
    space.after(61).await;
    space.new_work_goes().await;
    let more = json!({"description": "Use **blue**.", "tags": ["Harbour", "of ours alone"]});
    let item = space.adds("Paint the gate", "In review", more).await;
    space
        .acts(json!({"do": "comment", "id": item["id"], "text": "From before it had one."}))
        .await;
    // Jira's search does not know it yet, and it is here with its key all the same.
    space.looks().await;
    let then = space.titled("Paint the gate").await;
    assert_eq!(then["former_numbers"], json!([item["number"]]), "{then}");
    for _ in 0..3 {
        space.looks().await;
    }
    let text = json!({"type": "doc", "version": 1, "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "Use "},
        {"type": "text", "text": "blue", "marks": [{"type": "strong"}]},
        {"type": "text", "text": "."},
    ]}]});
    let is = [
        json!("Task"),
        json!("In review"),
        Value::Null,
        json!(["harbour"]),
        text,
    ];
    assert_eq!(space.there("Paint the gate"), is, "{:?}", space.told());
    let then = space.titled("Paint the gate").await;
    assert_eq!(then["id"], item["id"]);
    assert_eq!(then["former_numbers"], json!([item["number"]]), "{then}");
    assert_eq!(then["list"], item["list"]);
    assert_eq!(then["tags"], json!(["Harbour", "of ours alone", "Task"]));
    // Nobody there gave it the tag of its type.
    let tagged = { then["history"].as_array().unwrap().iter() }
        .filter(|one| one["what"].as_str().unwrap().contains("Task"));
    for one in tagged {
        assert_eq!(
            (&one["theirs"]["old"], one.get("by")),
            (&json!(true), None),
            "{one}"
        );
    }
    assert_eq!(space.stays().await, Value::Null);
    let writes = space.stands().await["writes"].clone();
    assert_eq!(writes["new_as"], json!({"id": "10001", "name": "Task"}));
    assert_eq!(writes.get("lacks"), None, "{writes}");

    let (told, before) = (space.told(), space.cursor().await);
    for minutes in [1, 5, 61] {
        space.after(minutes).await;
    }
    assert_eq!((space.told(), space.cursor().await), (told.clone(), before));
    assert_eq!(told.iter().filter(|one| *one == "makes one").count(), 1);
}

/// A new issue is deleted, or moved to a space that is not here, before anything of it was read: its work item says so, and the next new work
/// goes there all the same. Jira can be late with a new one, so that it is deleted is believed a minute later.
#[tokio::test]
async fn an_issue_that_leaves_at_once_keeps_no_other_from_being_made() {
    let space = Space::writes("makes-leaves").await;
    space.new_work_goes().await;
    space.at.with(|there| there.leaves = vec![None, Some(1)]);
    let stands = async |title: &str| {
        let from = space.titled(title).await["elsewhere"].clone();
        from["stands"].as_str().unwrap_or_default().to_owned()
    };
    space.adds("Paint the gate", "To do", json!({})).await;
    space.after(1).await;
    space.adds("Mend the gate", "To do", json!({})).await;
    space.after(1).await;
    assert_eq!(
        (stands("Paint the gate").await, space.told().len()),
        (String::new(), 1)
    );
    for its in held(&space.follower.its).values_mut() {
        its.kept
            .went
            .making
            .values_mut()
            .for_each(|one| one.at.seconds -= 61);
    }
    for _ in 0..2 {
        space.after(1).await;
    }
    space.adds("Oil the gate", "To do", json!({})).await;
    for _ in 0..2 {
        space.after(1).await;
    }
    let is = [
        stands("Paint the gate").await,
        stands("Mend the gate").await,
        stands("Oil the gate").await,
    ];
    assert_eq!(is, ["deleted", "moved", "open"]);
    assert_eq!(space.there("Oil the gate")[1], "To do");
    let asked = space.told().iter().filter(|one| *one == "makes one").count();
    assert_eq!((asked, space.stays().await), (3, Value::Null));
}

/// The answer to what makes an issue is lost, and Jira does not find it at once: it is looked for by what it has on it, and nobody asks for a
/// second one.
#[tokio::test]
async fn an_issue_whose_answer_was_lost_is_found_again() {
    let space = Space::writes("makes-lost").await;
    space.new_work_goes().await;
    space.at.with(|there| (there.loses, there.finds_late) = (1, 2));
    space.adds("Paint the gate", "In review", json!({})).await;
    for minutes in [1, 1, 1, 2, 5, 61] {
        space.after(minutes).await;
    }
    assert_eq!(space.at.titled(0, "Paint the gate").len(), 1);
    assert_eq!(space.there("Paint the gate")[1], "In review");
    let asked = space.told().iter().filter(|one| *one == "makes one").count();
    assert_eq!((asked, space.stays().await), (1, Value::Null));
}

/// Where a new issue needs something that nobody here can know, none is made, and the work item says what. It goes there once it can.
#[tokio::test]
async fn what_a_new_issue_needs_there_is_said() {
    let space = Space::writes("makes-wants").await;
    space.new_work_goes().await;
    space.at.with(|there| there.wants = Some("Team"));
    let item = space.adds("Paint the gate", "To do", json!({})).await;
    space.looks().await;
    space.after(5).await;
    let stays = space.stays().await;
    assert_eq!(
        (
            &stays[0]["number"],
            &stays[0]["why"],
            &stays[0]["asks"],
            &stays[0]["kind"]
        ),
        (&item["number"], &json!("wants"), &json!(["Team"]), &json!("Task")),
        "{stays}"
    );
    assert_eq!(space.told(), ["makes one"]);
    space.at.with(|there| there.wants = None);
    let title = json!({"was": "Paint the gate", "is": "Paint both gates"});
    space
        .acts(json!({"do": "edit", "id": item["id"], "title": title}))
        .await;
    space.after(1).await;
    space.looks().await;
    assert_eq!(space.there("Paint both gates")[1], "To do");
    assert_eq!(space.stays().await, Value::Null);
}

/// Where the account may make nothing, its owner's page says so, and what was made here says what Jira said.
#[tokio::test]
async fn what_the_account_may_not_make_there_is_said() {
    let space = Space::writes("makes-may-not").await;
    space.new_work_goes().await;
    space.at.with(|there| there.lacks = Some("CREATE_ISSUES"));
    space.after(61).await;
    let writes = space.stands().await["writes"].clone();
    assert_eq!((&writes["lacks"], writes.get("bar")), (&json!(["make"]), None));
    let item = space.adds("Paint the gate", "To do", json!({})).await;
    for _ in 0..3 {
        space.after(5).await;
    }
    let stays = space.stays().await;
    assert_eq!(
        (&stays[0]["number"], &stays[0]["why"], &stays[0]["kind"]),
        (&item["number"], &json!("refused"), &json!("Task")),
        "{stays}"
    );
    space.at.with(|there| there.lacks = None);
    for minutes in [61, 5, 1] {
        space.after(minutes).await;
    }
    assert_eq!(space.stands().await["writes"].get("lacks"), None);
    assert_eq!(space.there("Paint the gate")[1], "To do");
}

/// Somebody puts work there that was here before changes went there: all that it has goes with it. Work of nobody's that Jira gives to
/// somebody is theirs here too.
#[tokio::test]
async fn work_from_before_goes_there_whole() {
    let space = Space::new("makes-before").await;
    space
        .at
        .edit(0, "QUAY-4", |fields| fields["labels"] = json!(["harbour"]));
    space.after(61).await;
    let more = json!({"tags": ["Harbour"]});
    let item = space.adds("Paint the gate", "In review", more).await;
    let second = space.adds("Mend the gate", "To do", json!({})).await;
    in_the_next_second().await;
    space
        .at
        .with(|there| (there.writes, there.gives_to) = (true, Some("account-mira-2")));
    space.after(61).await;
    space.ends_go_to(None).await;
    space.after(1).await;
    assert_eq!(space.told(), [""; 0], "nobody has put it there");
    for one in [&item, &second] {
        space.goes_onto(one).await;
    }
    for _ in 0..3 {
        space.after(1).await;
    }
    let [_, status, who, tags, _] = space.there("Paint the gate");
    assert_eq!(
        (status, who, tags),
        (json!("In review"), json!("account-mira-2"), json!(["harbour"]))
    );
    assert_eq!(space.there("Mend the gate")[1], "To do");
    for title in ["Paint the gate", "Mend the gate"] {
        let its = space.titled(title).await;
        assert!(its["assignee"].as_str().unwrap().starts_with("Mira"), "{its}");
    }
}
