//! A space whose issues somebody copied here by a script before it came (`brigade_connect::copies`, work item 836).

use brigade_connect::copies::Same;

use super::*;

/// What the script made, by the numbers that it gave them.
const COPIED: [(i64, &str); 10] = [
    (101, "QUAY-4: The boarding pass opens without a signal"),
    (102, "QUAY-5 Say how old it is"),
    (103, "[QUAY-12] Its text has a panel"),
    (104, "QUAY-12: Its text has a panel"),
    (105, "QUAY-10: Finished long ago"),
    (106, "QUAY-11: Not going to be done"),
    (107, "QUAY-8: Went out with the last one"),
    // Only some may read that one.
    (108, "QUAY-9: What the script saw"),
    (109, "QUAY-99: Nothing there"),
    (110, "PIER-4: Of another space"),
];

impl Space {
    /// The copies are here, and its owner looks at it.
    async fn copied(name: &str) -> (Self, Arc<Reading>) {
        let mut space = Self::unseen(name, "QUAY").await;
        for (number, title) in COPIED {
            let fields = Fields {
                title: Some(title.to_owned()),
                list: Some("todo".to_owned()),
                ..Fields::default()
            };
            let adds = |who: &mut Author<'_>, board: &_| who.add_numbered(board, number, fields).unwrap();
            space.rig.pushes(adds).await;
        }
        space.is_shown().await;
        let reading = space.looked_at(&space.id).await;
        (space, reading)
    }

    /// The owner says of the copies with these numbers that they are their issue's, and presses.
    async fn brings_with(&self, reading: Arc<Reading>, same: &[(&str, &str)]) {
        let same = same.iter();
        let answers = Answers {
            same: same
                .map(|(issue, title)| ((*issue).to_owned(), Some((*title).to_owned())))
                .collect::<Same>(),
            ..Answers::default()
        };
        self.rig.brings_of(reading, answers, None).await.unwrap();
    }

    /// How many work items are each issue's, by its key: no issue has two.
    async fn by_keys(&self) -> BTreeMap<String, i64> {
        let board = self.asks(Question::Board).await;
        let mut keys = BTreeMap::new();
        for row in board["items"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap().to_owned();
            let item = self.asks(Question::Item(id)).await["item"].clone();
            if let Some(key) = item["elsewhere"]["key"].as_str() {
                let number = item["number"].as_i64().unwrap();
                assert_eq!(keys.insert(key.to_owned(), number), None, "{key} is here twice");
            }
        }
        keys
    }

    /// The keys of those that did not come, and how many of them are clear since.
    async fn waiting(&self) -> (Vec<String>, Vec<String>, Value) {
        let copies = self.stands().await["space"]["copies"].clone();
        let keys = |of: &str| {
            let all = copies[of].as_array().into_iter().flatten();
            all.map(|one| one["key"].as_str().unwrap().to_owned()).collect()
        };
        (keys("differ"), keys("several"), copies["clear"].clone())
    }

    /// How many questions there were for titles alone.
    fn titles(&self) -> usize {
        let asked = self.at.stand_in.asked();
        let is_it = |one: &&Asked| {
            one.named().contains("bulkfetch")
                && one.body().contains("summary")
                && !one.body().contains("duedate")
        };
        asked.iter().filter(is_it).count()
    }
}

/// Each copy that is clear is its issue's from then on, also when the server was started again before anything was written. Finished work is
/// asked for its title only where a copy of it is here, and nobody is told of one that only some may read.
#[tokio::test]
async fn copies_are_tied_and_no_issue_comes_twice() {
    let (mut space, reading) = Space::copied("copies").await;
    let there = &reading.source.boards[0];
    let aside: Vec<(&str, &str)> = { there.aside.iter() }
        .map(|one| (one.key.as_str(), one.title.as_str()))
        .collect();
    let finished = [
        ("QUAY-8", "Went out with 1.7"),
        ("QUAY-10", "Finished long ago"),
        ("QUAY-11", "Not going to be done"),
    ];
    assert_eq!(aside, finished);
    assert!(!format!("{there:?}").contains("MARK-restricted"));
    assert!(!there.behind.iter().any(|one| matches!(one, Behind::Finished(_))));

    space
        .brings_with(reading, &[("1004105", "Say how old it is")])
        .await;
    // What the page had of it is gone with a start.
    space.with.arrivals = Arc::default();
    space.rig.arrivals = Arc::clone(&space.with.arrivals);
    space.with.arrivals.knows(&space.with.disk);
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    let mut wanted: BTreeMap<String, i64> = [
        ("QUAY-4", 101),
        ("QUAY-5", 102),
        ("QUAY-10", 105),
        ("QUAY-11", 106),
    ]
    .into_iter()
    .chain([("QUAY-6", 6), ("QUAY-7", 7), ("QUAY-13", 13), ("QUAY-15", 15)])
    .map(|(key, number)| (key.to_owned(), number))
    .collect();
    assert_eq!(space.by_keys().await, wanted);
    let states = [space.item(105).await, space.item(106).await].map(|item| item["state"].clone());
    assert_eq!(states, [json!("done"), json!("dropped")]);
    assert_eq!(space.item(102).await["title"], "Say how old the pass is");

    // The follower takes it from there: what is not clear stays at Jira, whatever somebody does to it there.
    space.looks().await;
    let waits = (vec!["QUAY-8".to_owned()], vec!["QUAY-12".to_owned()], Value::Null);
    assert_eq!(space.waiting().await, waits);
    // No finished work is left to be asked for: each has a copy.
    assert_eq!(space.stands().await["archived"], Value::Null);
    space.at.moves(0, "QUAY-12", "In review");
    space.at.moves(0, "QUAY-4", "In review");
    space.after(1).await;
    assert_eq!(space.item(101).await["elsewhere"]["list"], "In review");
    assert_eq!(space.by_keys().await, wanted);
    space.at.moves(0, "QUAY-8", "In review");
    space.after(1).await;
    assert_eq!(space.by_keys().await, wanted);
    assert_eq!(space.waiting().await, waits);
    let after = space.cursor().await;
    space.after(25 * 60).await;
    assert_eq!(space.cursor().await, after, "nor when it is read whole");

    // One that somebody made with a key at its front is no second one of an issue that is here.
    let made = space.at.makes(0, "QUAY-5", "Count the lifebelts");
    space.after(1).await;
    wanted.insert(made.clone(), made.rsplit_once('-').unwrap().1.parse().unwrap());
    assert_eq!(space.by_keys().await, wanted);
}

/// The list of those that wait says what Jira says now, asks for no title twice, and has nothing of an issue that only some may read since.
#[tokio::test]
async fn the_list_of_those_that_wait_is_as_jira_has_them() {
    let (space, reading) = Space::copied("waits").await;
    space.brings_with(reading, &[]).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    space.looks().await;
    let keys = |all: &[&str]| -> Vec<String> { all.iter().map(|key| (*key).to_owned()).collect() };
    let waits = (keys(&["QUAY-5", "QUAY-8"]), keys(&["QUAY-12"]), Value::Null);
    assert_eq!(space.waiting().await, waits);
    let titles = space.titles();

    // Nothing of theirs was changed.
    space.at.moves(0, "QUAY-4", "In review");
    space.after(1).await;
    assert_eq!((space.waiting().await, space.titles()), (waits, titles));
    space.at.edit(0, "QUAY-5", |fields| {
        fields["summary"] = json!("Say when it was read")
    });
    space.after(1).await;
    let copies = space.stands().await["space"]["copies"].clone();
    assert_eq!(copies["differ"][0]["title"], "Say when it was read", "{copies}");
    assert_eq!(copies["differ"][0]["here"][0]["title"], "Say how old it is");
    assert_eq!(space.titles(), titles + 1);

    space.at.edit(0, "QUAY-5", |fields| {
        fields["security"] = json!({"id": "7", "name": "Some"});
        fields["summary"] = json!("The secret name");
    });
    space.at.deletes(0, "QUAY-8");
    space.after(1).await;
    space.after(61).await;
    assert_eq!(space.waiting().await, (vec![], keys(&["QUAY-12"]), Value::Null));
    let stands = space.stands().await.to_string();
    assert!(
        !stands.contains("secret") && !stands.contains("Say when"),
        "{stands}"
    );

    // Somebody ends one of the two here: it is clear, and comes by the owner's press alone.
    let id = space.item(104).await["id"].clone();
    space
        .acts(json!({"do": "state", "id": id, "is": "dropped"}))
        .await;
    assert_eq!(space.waiting().await, (vec![], vec![], json!(1)));
    space.after(61).await;
    assert_eq!(space.waiting().await, (vec![], vec![], json!(1)));
    assert!(!space.by_keys().await.contains_key("QUAY-12"));
}

/// The files of an issue come onto its copy. Where it is not clear which the copy is, they stay there with the issue, and nobody is told of them.
#[tokio::test]
async fn files_come_onto_a_copy_that_is_tied_and_onto_no_other() {
    let (mut space, reading) = Space::copied("copies-files").await;
    space.at.edit(0, "QUAY-5", |fields| {
        fields["attachment"] = json!([{"id": "77", "filename": "unclear.pdf", "size": 9, "mimeType": "application/pdf",
            "created": "2026-12-20T09:00:00.000+0100",
            "author": {"accountId": "account-kim", "accountType": "atlassian", "active": true, "displayName": "Kim Ortiz"}}]);
    });
    space.brings_with(reading, &[]).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    space.looks().await;
    space.has_files_come().await;
    let tied = space.item(101).await;
    assert_eq!(names(&tied), ["tunnel.png", "Timetable [spring].pdf"]);
    assert_eq!(space.item(102).await["files"], Value::Null);
    assert_eq!(space.at.count("attachment/content/77"), 0);
    let stands = space.stands().await;
    assert_eq!(stands["files"]["files"], 2, "{stands}");
    assert!(!stands.to_string().contains("unclear.pdf"), "{stands}");
}

/// A copy is in the release that its issue is in, and goes out with it. One that the team has in a project of its own stays there.
#[tokio::test]
async fn a_copy_is_in_the_release_of_its_issue() {
    let (space, reading) = Space::copied("released").await;
    space.acts(json!({"do": "add-project", "name": "Lantern"})).await;
    let lantern = space.asks(Question::Board).await["projects"][0]["id"].clone();
    let lantern = lantern.as_str().unwrap();
    let id = space.item(101).await["id"].clone();
    space
        .acts(json!({"do": "in-project", "id": id, "project": lantern}))
        .await;
    space.brings_with(reading, &[]).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    let holds = async |is_out: bool, within: &[i64]| {
        let (release, its) = space.release("10080").await;
        assert_eq!((release.is_out(), &its[..]), (is_out, within));
        let board = space.board().await;
        let item = board.items().find(|item| item.number == 101).unwrap();
        assert_eq!(item.project, lantern);
        assert!(release.project != lantern);
    };
    holds(false, &[6, 101]).await;
    space.looks().await;
    // The one that was dropped there is in it there too.
    holds(false, &[6, 101, 106]).await;
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);
    space.at.moves(0, "QUAY-4", "Shipped");
    space.at.version(0, "1.8", |version| {
        version["released"] = json!(true);
        version["releaseDate"] = json!("2026-12-31");
    });
    space.after(1).await;
    holds(true, &[6, 101]).await;
    assert_eq!(space.item(101).await["state"], "done");
}

/// One that was finished there long ago is like any other finished one as soon as no title here has its key: the owner can bring it.
#[tokio::test]
async fn a_finished_one_whose_copy_is_none_any_more_can_be_brought() {
    let (space, reading) = Space::copied("none-any-more").await;
    space.brings_with(reading, &[]).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    space.looks().await;
    assert_eq!(space.stands().await["archived"], Value::Null);
    let id = space.item(107).await["id"].clone();
    let title = json!({"was": "QUAY-8: Went out with the last one", "is": "The leaflet of QUAY-8"});
    space.acts(json!({"do": "edit", "id": id, "title": title})).await;
    for _ in 0..3 {
        space.after(61).await;
        assert_eq!(space.stands().await["archived"]["there"], 1);
    }
}
