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
        self.shows(PIER, "PIER").await;
        let reading = self.looked_at(&self.other()).await;
        self.rig
            .brings_of(reading, Answers::default(), None)
            .await
            .unwrap();
        assert_eq!(self.rig.works(&self.other(), &self.served()).await, None);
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
    let status = space.at.fields(PIER, "PIER-6")["status"].clone();
    // The space that it goes to says so at once, and the one that it left does not.
    space.at.moves_away(0, "QUAY-5", (PIER, "PIER-41"));
    space
        .at
        .edit(PIER, "PIER-41", |fields| fields["status"] = status.clone());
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
