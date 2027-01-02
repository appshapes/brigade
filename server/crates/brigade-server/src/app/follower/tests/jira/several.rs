//! Several spaces of one Jira on one team's board: each with a code of its own.

use super::*;

/// The team's second space, as it is at the stand-in.
const PIER: usize = 1;

impl Space {
    /// A team that follows QUAY and then PIER, which both have an issue 6 and an issue 7.
    async fn and_another(name: &str) -> Self {
        let space = Self::new(name).await;
        space.looks().await;
        space.another().await;
        space.after(1).await;
        space
    }

    /// The team's owner brings PIER as well.
    async fn another(&self) {
        self.presses_for_another().await;
        assert_eq!(self.rig.works(&self.other(), &self.served()).await, None);
    }

    /// The same up to the press: it is on its way.
    async fn presses_for_another(&self) {
        self.shows(PIER, "PIER").await;
        let reading = self.looked_at(&self.other()).await;
        self.rig
            .brings_of(reading, Answers::default(), None)
            .await
            .unwrap();
    }

    /// An issue of the first space goes to the second one, where it stands on a list that is there.
    fn goes_over(&self, from: &str, to: &str) {
        let status = self.at.fields(PIER, "PIER-6")["status"].clone();
        self.at.moves_away(0, from, (PIER, to));
        self.at.edit(PIER, to, |fields| fields["status"] = status.clone());
    }

    fn other(&self) -> String {
        self.at.id(PIER).to_string()
    }

    /// The work items of an issue, by the id that it has in Jira whatever its key is, whether they have ended or not.
    async fn of_issue(&self, id: &str) -> Vec<Value> {
        let board = self.asks(Question::Board).await;
        let mut all = Vec::new();
        for row in board["items"].as_array().unwrap() {
            let id_here = row["id"].as_str().unwrap().to_owned();
            let item = self.asks(Question::Item(id_here)).await["item"].clone();
            if item["elsewhere"]["id"] == id {
                all.push(item);
            }
        }
        all
    }
}

fn is_at(item: &Value) -> [&str; 4] {
    ["key", "board", "list", "stands"].map(|name| item["elsewhere"][name].as_str().unwrap_or_default())
}

/// Two spaces have an issue 6 each. The first keeps its numbers, the second gets others, and each work item says its whole key.
#[tokio::test]
async fn two_spaces_with_equal_numbers_are_on_one_board() {
    let space = Space::and_another("two").await;
    let (first, second) = (space.of_issue("1004106").await, space.of_issue("1005106").await);
    let [first, second] = [&first[..], &second[..]].map(|all| match all {
        [one] => one,
        all => panic!("{all:?}"),
    });
    assert_eq!(
        (&first["number"], is_at(first)[0]),
        (&json!(6), "QUAY-6"),
        "{first}"
    );
    assert_eq!(is_at(second)[..2], ["PIER-6", "Pier desk"], "{second}");
    assert!(second["number"].as_i64().unwrap() > 10_000, "{second}");
    assert_ne!(first["project"], second["project"], "each space is a project");
    // Nobody touched either, and nothing is written of them.
    let before = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, before);
}

/// Somebody moves an issue to another space of the team. It stays the one work item that it was, whichever space says so first, and says that it
/// has another key.
#[tokio::test]
async fn an_issue_that_goes_to_another_space_of_the_team_stays_one_work_item() {
    let space = Space::and_another("goes-over").await;
    let before = space.of_issue("1004105").await;
    // The space that it goes to says so at once, and the one that it left does not.
    space.goes_over("QUAY-5", "PIER-41");
    space.after(1).await;
    let after = space.of_issue("1004105").await;
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(after[0]["id"], before[0]["id"]);
    assert_eq!(after[0]["number"], json!(5), "{}", after[0]);
    assert_eq!(is_at(&after[0]), ["PIER-41", "Pier desk", "In Progress", "open"]);
    let project_of = async |id: &str| space.of_issue(id).await[0]["project"].clone();
    assert_eq!(after[0]["project"], project_of("1005106").await, "{}", after[0]);
    space.after(61).await;
    assert_eq!(
        space.of_issue("1004105").await,
        after,
        "the other one has nothing to say"
    );

    // Back again, and here the one that it leaves is asked first: it has lost an issue since, and the search of the other one is late.
    let status = space.at.fields(0, "QUAY-4")["status"].clone();
    space.at.moves_away(PIER, "PIER-41", (0, "QUAY-401"));
    space.at.deletes(PIER, "PIER-13");
    space
        .at
        .edit_late(0, "QUAY-401", 3, |fields| fields["status"] = status);
    space.after(1).await;
    let between = space.of_issue("1004105").await;
    assert_eq!(between.len(), 1);
    assert_eq!(
        (&between[0]["state"], is_at(&between[0])[3]),
        (&json!("open"), "open"),
        "{}",
        between[0]
    );
    space.after(5).await;
    let back = space.of_issue("1004105").await;
    assert_eq!(back.len(), 1, "{back:?}");
    assert_eq!(is_at(&back[0])[..2], ["QUAY-401", "Quay app"], "{}", back[0]);
    assert_eq!(back[0]["id"], before[0]["id"]);
    let history = back[0]["history"].to_string();
    for said in [
        "moved to the space Pier desk in Jira; is PIER-41 in Jira now",
        "is QUAY-401 in Jira now",
    ] {
        assert!(history.contains(said), "{history}");
    }
}

/// Each space is read whole once a day, and after a start. They are read one after another, so that no more than one of them is in memory as Jira writes it.
#[tokio::test]
async fn no_two_spaces_are_read_whole_at_once() {
    let space = Space::and_another("in-turn").await;
    let before = space.at.stand_in.asked().len();
    space.after(24 * 60 + 1).await;
    let asked = space.at.stand_in.asked();
    // The ids of the issues of each begin as its own does.
    let of = asked[before..].iter().filter_map(|one| {
        let said = format!("{} {}", one.target(), one.body());
        let is_whole = ["statuses", "search/jql", "bulkfetch"]
            .iter()
            .any(|part| said.contains(part));
        let is = ["1004", "1005"].map(|id| said.contains(id));
        match is {
            [true, false] if is_whole => Some(0),
            [false, true] if is_whole => Some(1),
            _ => None,
        }
    });
    let mut of: Vec<i32> = of.collect();
    assert!(of.len() > 4, "{of:?}");
    of.dedup();
    assert_eq!(of.len(), 2, "one was begun before the other was through: {of:?}");
}

/// What waits for the one reading of a whole space keeps none of the places at which the boards of all teams are worked on, and what was changed
/// meanwhile is as old as it is.
#[tokio::test]
async fn whoever_waits_to_read_a_space_keeps_no_other_team_waiting() {
    let space = Space::and_another("waits").await;
    let time = Duration::from_secs((24 * 60 + 1) * 60);
    there(&space.with.trello, time);
    time_passes(&space.follower, time);
    let turn = space.with.trello.alone().await;
    let stopping = space.stopping.subscribe();
    let looks = space.follower.pass(&space.with, true, &stopping).await;
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let places = async {
        let mut all = Vec::new();
        for _ in 0..crate::app::arrivals::AT_ONCE {
            all.push(space.with.arrivals.place().await);
        }
        all
    };
    let places = tokio::time::timeout(Duration::from_secs(10), places).await;
    drop(places.expect("every place is free"));
    let waiting = looks.iter().filter(|look| !look.is_finished()).count();
    assert_eq!(waiting, 2, "both wait");
    let edited = crate::note::now();
    space.at.edit(0, "QUAY-5", |fields| {
        fields["summary"] = json!("Changed while it waited");
    });
    drop(turn);
    for look in looks {
        look.await.unwrap();
    }
    let item = space.of_issue("1004105").await.remove(0);
    assert_eq!(item["title"], "Changed while it waited");
    let said = item["history"].as_array().unwrap().last().unwrap()["at"].clone();
    let edited = edited.rfc3339();
    assert!(
        said.as_str().unwrap() >= edited.as_str(),
        "{said} is before {edited}"
    );
}

/// The same of a space on its way.
#[tokio::test]
async fn a_space_on_its_way_waits_without_a_place() {
    let space = Space::new("waits-to-come").await;
    space.looks().await;
    space.presses_for_another().await;
    // As after a start: what its owner looked at is not kept.
    space.with.arrivals.forgets_what_was_given();
    let turn = space.with.trello.alone().await;
    let (other, served) = (space.other(), space.served());
    let works = space.rig.works(&other, &served);
    let meanwhile = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut places = Vec::new();
        for _ in 0..crate::app::arrivals::AT_ONCE {
            places.push(space.with.arrivals.place().await);
        }
        let is_here = space.of_issue("1005106").await.len();
        drop((places, turn));
        is_here
    };
    let both = async { tokio::join!(works, meanwhile) };
    let both = tokio::time::timeout(Duration::from_secs(20), both).await;
    assert_eq!(both.expect("every place is free"), (None, 0));
    assert_eq!(space.of_issue("1005106").await.len(), 1);
}

/// It goes to a space that is on its way: it goes on, and is that one's once it is here.
#[tokio::test]
async fn an_issue_that_goes_to_a_space_on_its_way_never_ends() {
    let space = Space::new("goes-ahead").await;
    space.looks().await;
    let before = space.of_issue("1004105").await.remove(0);
    space.presses_for_another().await;
    space.goes_over("QUAY-5", "PIER-41");
    space.after(61).await;
    let between = space.of_issue("1004105").await.remove(0);
    assert_eq!(
        (&between["state"], is_at(&between)[3]),
        (&json!("open"), "open"),
        "{between}"
    );
    assert_eq!(space.rig.works(&space.other(), &space.served()).await, None);
    space.after(1).await;
    space.after(5).await;
    let all = space.of_issue("1004105").await;
    let [after] = &all[..] else { panic!("{all:?}") };
    assert_eq!(after["id"], before["id"]);
    assert_eq!(is_at(after), ["PIER-41", "Pier desk", "In Progress", "open"]);
    let history = after["history"].to_string();
    assert!(
        !history.contains("closed") && !history.contains("reopened"),
        "{history}"
    );
}

/// It goes to another space of the team where only some may read it. That is what is said of it, and it goes on. Once all may, it is there.
#[tokio::test]
async fn an_issue_that_only_some_may_read_in_its_new_space_does_not_end() {
    let space = Space::and_another("for-some").await;
    space.goes_over("QUAY-5", "PIER-41");
    let level = |level: Value| {
        space
            .at
            .edit(PIER, "PIER-41", |fields| fields["security"] = level.clone());
    };
    level(json!({"id": "1", "name": "Staff"}));
    space.after(61).await;
    space.after(5).await;
    let item = space.of_issue("1004105").await.remove(0);
    assert_eq!(item["state"], "open", "{item}");
    assert_eq!(item["elsewhere"]["gone"], "for some", "{item}");
    assert!(!item.to_string().contains("PIER-41"), "{item}");
    level(Value::Null);
    space.after(61).await;
    space.after(5).await;
    let all = space.of_issue("1004105").await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(is_at(&all[0]), ["PIER-41", "Pier desk", "In Progress", "open"]);
}

/// Jira counts an issue that was moved away until something else changes in the space that it left, and that says nothing of restricted work.
#[tokio::test]
async fn an_issue_that_was_moved_away_is_not_taken_for_a_hidden_one() {
    let mut space = Space::and_another("counts-late").await;
    let hidden = async || space.stands().await["space"]["hidden"].clone();
    assert_eq!(hidden().await, 2, "only some may see them, from the beginning");
    space.goes_over("QUAY-5", "PIER-41");
    space.goes_over("QUAY-15", "PIER-77");
    space.after(61).await;
    assert_eq!(hidden().await, 2, "the rows of all were read");
    space.after(24 * 60 + 1).await;
    assert_eq!(hidden().await, 2, "it was read whole");
    // The server is started again, and remembers nothing of what the space had.
    space.with.trello = Arc::new(Jira::new(setting(&space.at)));
    space.follower = Arc::default();
    space.looks().await;
    assert_eq!(space.stands().await["space"]["hidden"], 2, "it was started anew");
    let hidden = async || space.stands().await["space"]["hidden"].clone();

    // With the next change there Jira's count is right again, and what it hides is said as before.
    space.at.hides_one(0);
    space.after(24 * 60 + 1).await;
    assert_eq!(hidden().await, 3);
    space.goes_over("QUAY-4", "PIER-42");
    space.after(24 * 60 + 1).await;
    assert_eq!(hidden().await, 3, "one more went away");
    // It comes back, where it is counted and seen.
    space.at.moves_away(PIER, "PIER-42", (0, "QUAY-402"));
    space.after(24 * 60 + 1).await;
    assert_eq!(hidden().await, 3);
}

/// The same where nobody follows the space that it goes to.
#[tokio::test]
async fn nor_is_one_that_went_where_nobody_follows() {
    let space = Space::new("counts-late-away").await;
    space.looks().await;
    let hidden = async || space.stands().await["space"]["hidden"].clone();
    assert_eq!(hidden().await, 2, "only some may see them, from the beginning");
    // One that is deleted is out of Jira's count at once.
    space.at.deletes(0, "QUAY-12");
    space.at.moves_away(0, "QUAY-13", (PIER, "PIER-78"));
    space.at.moves_away(0, "QUAY-15", (PIER, "PIER-79"));
    space.after(61).await;
    space.after(1).await;
    assert_eq!(space.item(15).await["elsewhere"]["stands"], "moved");
    assert_eq!(space.item(12).await["elsewhere"]["stands"], "deleted");
    assert_eq!(hidden().await, 2);
}
