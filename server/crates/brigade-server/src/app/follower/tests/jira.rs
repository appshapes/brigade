//! A space of Jira that is here, and what somebody does there since.

use brigade_board::Board;
use brigade_board::releases::Release;
use brigade_connect::jira::Settled;
use brigade_connect::source::{Attached, NotHere, To, Wants, Way, Ways, When};
use brigade_core::access::Act;
use brigade_core::connections::FilesSay;
use brigade_core::trials::{FILES, For, JIRA as TRIAL};
use brigade_scratch::Scratch;

use super::super::files::One;
use super::files::{names, picture, store_of};
use super::*;
use crate::app::arrivals::{Arrivals, is_cut};
use crate::engine::AppAsk;
use crate::gateway::jira::Jira as StandIn;
use crate::gateway::standin::{Asked, Said};
use crate::jira::tests::{code, page, setting, time_passes as there};
use crate::jira::{Jira, Setting};
use crate::trello::looks::Rows;

mod copies;
mod writes;

/// A space is read for its arrival as the server reads it.
struct Served(Arc<Jira>);

impl Reads for Served {
    async fn read(&self, of: &AtWork, copied: BTreeSet<String>) -> Result<Arc<Reading>, Held> {
        self.0.read_on(of, copied).await.map_err(Held::By)
    }

    async fn archive(&self, of: &AtWork, issues: Option<&[String]>) -> Result<Source, Held> {
        self.0.archive(of, issues).await.map_err(Held::By)
    }

    async fn is_shut(&self, engine: &Client, of: &AtWork) -> bool {
        is_cut(&*self.0, engine, of).await
    }
}

/// A team whose space of Jira is here, and the server that follows it. No time goes by but where a test says so.
struct Space {
    rig: Rig,
    at: StandIn,
    with: With<Jira>,
    follower: Arc<Follower>,
    id: String,
    key: &'static str,
    stopping: watch::Sender<bool>,
}

impl Space {
    async fn new(name: &str) -> Self {
        Self::of(name, "QUAY").await
    }

    /// The same of the space that has this key.
    async fn of(name: &str, key: &'static str) -> Self {
        let space = Self::pressed_for(name, key).await;
        assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
        space
    }

    /// Its owner has pressed, and nothing of it is here yet.
    async fn pressed_for(name: &str, key: &'static str) -> Self {
        let space = Self::shown(name, key).await;
        space.brings(Answers::default()).await;
        space
    }

    /// The server has found it by its code.
    async fn shown(name: &str, key: &'static str) -> Self {
        let space = Self::unseen(name, key).await;
        space.is_shown().await;
        space
    }

    /// Nobody has looked at it yet.
    async fn unseen(name: &str, key: &'static str) -> Self {
        let space = Self::beside(Rig::new(&format!("jira-{name}")).await, key);
        space.turns(Some(For::Everybody)).await;
        space
    }

    /// A Jira with that space, and the server of the rig, which follows whatever the rig's team does.
    fn beside(rig: Rig, key: &'static str) -> Self {
        let spaces = match key {
            "QUAY" => ["versions", "epics"],
            _ => ["epics", "versions"],
        };
        let at = StandIn::start(&spaces);
        let space = Self {
            with: With {
                folds: Arc::clone(&rig.folds),
                engine: rig.engine.clone(),
                trello: Arc::new(Jira::new(setting(&at))),
                arrivals: Arc::clone(&rig.arrivals),
                disk: {
                    let disk = Disk::of::<Jira>(&rig.data, [7; 32]).unwrap();
                    disk.asking.is_old();
                    Arc::new(disk)
                },
                store: None,
            },
            follower: Arc::default(),
            id: at.id(0).to_string(),
            key,
            stopping: watch::Sender::new(false),
            rig,
            at,
        };
        space.with.arrivals.knows(&space.with.disk);
        space
    }

    /// A server on the directory that the released 0.77.0 left, which does not know how a space is read: see [`write_what_0_77_0_leaves`].
    async fn that_lost_its_way() -> Self {
        let data = Scratch::new("jira-way-lost");
        copied(&way_lost().join("data"), &data);
        let team = std::fs::read_to_string(way_lost().join("team")).unwrap();
        Self::beside(Rig::on(data, team.trim().to_owned()).await, "QUAY")
    }

    /// The team's owner turns Jira on for them, or off.
    async fn turns(&self, on: Option<For>) {
        let act = Act::Trial(self.team().to_owned(), TRIAL.name.to_owned(), on, BTreeSet::new());
        let browser = Some(DANA.to_owned());
        let turned = self.rig.engine.app(AppAsk::Act { browser, act });
        turned.await.unwrap();
    }

    fn served(&self) -> Served {
        Served(Arc::clone(&self.with.trello))
    }

    fn team(&self) -> &str {
        &self.rig.team_ref
    }

    /// Somebody puts the code of the team's owner into the space, and the server finds it there.
    async fn is_shown(&self) {
        let said = page(&self.with.trello, self.team(), self.key).await;
        self.at.describe(0, code(&said));
        let said = page(&self.with.trello, self.team(), self.key).await;
        assert_eq!(said["space"]["id"], json!(self.id), "{said}");
    }

    /// The owner presses for it as the look has it, but for what they answer.
    async fn brings(&self, answers: Answers) {
        let reading = self.looked_at().await;
        self.rig.brings_of(reading, answers, None).await.unwrap();
    }

    /// The owner looks at it.
    async fn looked_at(&self) -> Arc<Reading> {
        let (folds, engine) = (&self.with.folds, &self.with.engine);
        let settled = Settled {
            copied: folds.copied(engine, self.team(), Jira::TOOL).await.unwrap(),
            ..Settled::default()
        };
        let wait = Duration::from_secs(60);
        let looked = self.with.trello.look(self.team(), &self.id, settled, wait);
        match looked.await {
            Ok(Looked::Read(reading)) => reading,
            _ => panic!("it is read within a moment"),
        }
    }

    /// The server looks, as each minute, and is through with it.
    async fn looks(&self) {
        let stopping = self.stopping.subscribe();
        for look in self.follower.pass(&self.with, true, &stopping).await {
            look.await.unwrap();
        }
    }

    /// So many minutes go by, at whose end it looks once.
    async fn after(&self, minutes: u64) {
        let time = Duration::from_secs(minutes * 60);
        there(&self.with.trello, time);
        time_passes(&self.follower, time);
        self.looks().await;
    }

    async fn asks(&self, question: Question) -> Value {
        let browser = Some(DANA.to_owned());
        let answer = self
            .rig
            .folds
            .answer(&self.rig.engine, browser, self.team(), question);
        serde_json::from_str(&answer.await.unwrap()).unwrap()
    }

    async fn cursor(&self) -> Value {
        self.asks(Question::Board).await["cursor"].clone()
    }

    /// The numbers of the work items that are here from it.
    async fn numbers(&self) -> Vec<i64> {
        let board = self.asks(Question::Board).await;
        let items = board["items"].as_array().unwrap().iter();
        let mut numbers: Vec<i64> = { items }
            .filter(|item| item["state"] == "open" && item["number"] != 900)
            .map(|item| item["number"].as_i64().unwrap())
            .collect();
        numbers.sort_unstable();
        numbers
    }

    async fn item(&self, number: i64) -> Value {
        let board = self.asks(Question::Board).await;
        let mut items = board["items"].as_array().unwrap().iter();
        let Some(row) = items.find(|item| item["number"] == number) else {
            return Value::Null;
        };
        let id = row["id"].as_str().unwrap().to_owned();
        self.asks(Question::Item(id)).await["item"].clone()
    }

    /// How the space stands, as the page has it.
    async fn stands(&self) -> Value {
        let stands = self.follower.stand(self.team(), Some(&self.with.disk.asking));
        let now = crate::trello::workspaces::ThereNow::default();
        let all = self.with.arrivals.stand(self.team());
        let of_page = Question::Followed(all, stands, now, self.with.trello.there_now());
        self.asks(of_page).await["boards"][0].clone()
    }

    /// The server was started again: what the owner's page had is gone, and what is on its way goes on.
    fn starts_again(&self) -> (Arc<Arrivals>, tokio::task::JoinHandle<()>) {
        let (arrivals, with) = (Arc::new(Arrivals::default()), &self.with);
        let (folds, engine) = (Arc::clone(&with.folds), with.engine.clone());
        let served = Arc::new(self.served());
        let run = Arc::clone(&arrivals).run(folds, engine, served, self.stopping.subscribe());
        (arrivals, tokio::spawn(run))
    }

    async fn waits_until(&self, what: &str, is_so: impl Fn(&Value) -> bool) {
        let waits = async {
            while !is_so(&self.stands().await) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let waited = tokio::time::timeout(Duration::from_secs(60), waits).await;
        assert!(waited.is_ok(), "{what}: {}", self.stands().await);
    }

    /// Somebody does something on the board here.
    async fn acts(&self, act: Value) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = format!(
            "6f1d2c3b-4a59-4687-9786-{:012x}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let act = (serde_json::from_value(act).unwrap(), self.with.store.as_ref());
        let browser = Some(DANA.to_owned());
        let done = self
            .rig
            .folds
            .act(&self.rig.engine, browser, (self.team(), &id), act);
        done.await.unwrap();
    }

    /// The owner says something of the space.
    async fn owner(&self, ask: impl FnOnce(Option<String>, String, &'static str, String) -> ConnectionAsk) {
        let browser = Some(DANA.to_owned());
        let ask = ask(browser, self.team().to_owned(), "jira", self.id.clone());
        self.rig.engine.connection(ask).await.unwrap();
    }

    /// The owner lets the server read it again, once it was shown to be theirs.
    async fn is_taken_back(&self) {
        self.with.trello.is_shown(self.team(), &self.id).unwrap();
        self.owner(|browser, team, tool, space| {
            ConnectionAsk::TakeAgain(browser, team, tool, space, <_>::default())
        })
        .await;
    }
}

/// What is done to an issue there is so here at the next look, one that was deleted or moved to another space leaves, and a look at a space that
/// nobody touched asks for no issue and writes nothing.
#[tokio::test]
async fn what_changes_there_changes_here_within_a_minute() {
    let mut space = Space::new("follow").await;
    // It writes one thing: a comment of the server's own account is not missing any more once its work item is here.
    space.looks().await;
    let before = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, before, "it came as it is there");
    assert_eq!(space.stands().await["held"], Value::Null);
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 12, 13, 15]);

    space.at.moves(0, "QUAY-4", "In review");
    space.at.edit(0, "QUAY-5", |fields| {
        fields["summary"] = json!("Say when the pass was read")
    });
    let made = space.at.makes(0, "QUAY-5", "Count the lifebelts");
    space.at.deletes(0, "QUAY-12");
    space.at.moves_away(0, "QUAY-15", (1, "PIER-77"));
    space.after(1).await;
    let item = space.item(4).await;
    assert_eq!(item["elsewhere"]["list"], "In review", "{item}");
    assert_eq!(space.item(5).await["title"], "Say when the pass was read");
    let number: i64 = made.rsplit_once('-').unwrap().1.parse().unwrap();
    assert_eq!(space.item(number).await["title"], "Count the lifebelts");
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 13, number]);
    for number in [12, 15] {
        let item = space.item(number).await;
        assert_ne!(item["state"], "open", "{item}");
    }
    // Nothing in the space says that one was moved away: the rows of all do.
    space.at.moves_away(0, "QUAY-13", (1, "PIER-78"));
    space.after(1).await;
    assert_eq!(space.item(13).await["state"], "open");
    space.after(61).await;
    assert_eq!(space.item(13).await["elsewhere"]["stands"], "moved");

    let after = space.cursor().await;
    let asked = space.at.count("");
    space.after(5).await;
    space.after(1).await;
    // Once more after some minutes, because the search can be later than the time that says that there is something.
    let of_issues = space.at.count("search/jql");
    let at_rest = space.at.count("");
    space.after(1).await;
    assert_eq!(space.at.count("search/jql"), of_issues);
    assert!(space.at.count("") - at_rest <= 5, "{asked} {at_rest}");
    // A break does not have the rows of all read: what was changed since is enough, and a space that is read whole costs as many as it has.
    let of_all = || {
        let asked = space.at.stand_in.asked();
        let of_all =
            |one: &&Asked| one.body().contains("project = 10041 ORDER") && !one.body().contains("from ");
        asked.iter().filter(of_all).count()
    };
    let rows = of_all();
    space.after(15).await;
    assert_eq!(of_all(), rows);
    space.after(61).await;
    assert_eq!(of_all(), rows + 1);
    space.after(25 * 60).await;
    assert_eq!(space.cursor().await, after);
    // Somebody who begins to look at a space that the server knows does that once, and not each minute until the daily look.
    space.follower = Arc::default();
    space.after(1).await;
    let asked = space.at.count("search/jql");
    space.after(1).await;
    assert_eq!(space.at.count("search/jql"), asked);
}

/// An issue that something is about to go to is read with its ways, though nobody changed it. That writes nothing here, and no other issue is
/// read for it.
#[tokio::test]
async fn an_issue_that_something_goes_to_is_read_with_its_ways() {
    let space = Space::new("ways").await;
    space.looks().await;
    space.after(61).await;
    let none = json!({});
    let form = json!({
        "duedate": {"name": "Due date", "required": true},
        "resolution": {"name": "Resolution", "required": true},
    });
    space.at.opens(
        0,
        "QUAY-4",
        &[("11", "10101", none.clone()), ("21", "10104", none)],
    );
    space.at.opens(0, "QUAY-5", &[("31", "10102", form)]);
    space
        .at
        .edit(0, "QUAY-5", |fields| fields["duedate"] = Value::Null);
    space.after(1).await;
    let before = space.cursor().await;
    let rows = space.at.count("search/jql");
    let work = space.with.followed().await.unwrap().remove(0);
    let looks = async || {
        let cards = ["1004104", "1004105"].map(str::to_owned);
        let what = What::Cards(BTreeSet::from(cards), Rows::new());
        let look = space
            .follower
            .looks(&space.with, &work, what, (None, false))
            .await;
        let look = look.ok().flatten().unwrap();
        let cards = look.source.boards[0].cards.iter();
        let ways: BTreeMap<i64, Ways> = cards.map(|card| (card.number, card.ways.clone())).collect();
        (ways, look.rows.len())
    };
    let way = |id: &str, to: &str, wants: &[(&str, When)]| Way {
        id: id.to_owned(),
        to: To::List(to.to_owned()),
        wants: { wants.iter() }
            .map(|(field, when)| Wants {
                field: (*field).to_owned(),
                when: *when,
            })
            .collect(),
    };
    let (ways, rows_now) = looks().await;
    // No status was chosen for what ends here.
    let quay_4 = Ways::These(vec![way("11", "10101", &[])]);
    let wants = [("Due date", When::Before), ("Resolution", When::OnlyDuring)];
    let quay_5 = Ways::These(vec![way("31", "10102", &wants)]);
    assert_eq!(ways, BTreeMap::from([(4, quay_4.clone()), (5, quay_5)]));
    assert_eq!(rows_now, 7, "where the others stand is known still");
    let asked = space.at.stand_in.asked();
    let by_itself = |id: &str| { asked.iter() }.filter(|one| one.named().ends_with(id)).count();
    assert_eq!((by_itself("/issue/1004104"), by_itself("/issue/1004105")), (0, 1));
    assert_eq!(space.at.count("search/jql"), rows + 1);
    // It went meanwhile, and the other one does not wait for that.
    space.at.with(|there| there.missing = Some("issue/1004105"));
    assert_eq!(looks().await.0, BTreeMap::from([(4, quay_4), (5, Ways::Unknown)]));
    space.at.with(|there| there.missing = None);
    assert_eq!(space.cursor().await, before);

    // An ordinary look asks for none.
    space.at.edit(0, "QUAY-5", |fields| {
        fields["summary"] = json!("Say when the pass was read")
    });
    space.after(1).await;
    let asked = space.at.stand_in.asked();
    let mut bodies = { asked.iter() }.filter(|one| one.named().contains("bulkfetch"));
    assert!(!bodies.next_back().unwrap().body().contains("transitions"));
}

/// The rows of all were read and what they showed could not be: the next look asks for that again, and not in an hour.
#[tokio::test]
async fn what_could_not_be_read_after_the_rows_is_asked_for_at_the_next_look() {
    let space = Space::new("rows-then-down").await;
    for _ in 0..3 {
        space.after(5).await;
    }
    let title = "Say when the pass was read";
    space
        .at
        .edit_late(0, "QUAY-5", 30, |fields| fields["summary"] = json!(title));
    space.at.with(|there| there.down = Some("bulkfetch"));
    for _ in 0..55 {
        space.after(1).await;
    }
    space.at.with(|there| there.down = None);
    assert_ne!(space.item(5).await["title"], title);
    assert_eq!(space.stands().await["held"], "down");
    space.after(30).await;
    assert_eq!(space.item(5).await["title"], title);
    assert_eq!(space.stands().await["held"], Value::Null);
}

/// What somebody here ended stays ended while it only goes from one open status to another there, also where a list for open work goes into our
/// list for finished work and the finished work of theirs into another.
#[tokio::test]
async fn work_that_was_never_finished_there_stays_ended_here() {
    let space = Space::shown("never-finished", "QUAY").await;
    let goes = |list: &str| brigade_connect::arrive::Goes::To(list.to_owned());
    let lists = [("10103", "done"), ("done", "doing")].map(|(there, here)| (there.to_owned(), goes(here)));
    let lists = lists.into();
    space
        .brings(Answers {
            lists,
            ..Answers::default()
        })
        .await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    space.looks().await;
    space.at.moves(0, "QUAY-4", "In review");
    space.after(1).await;
    assert_eq!(space.item(4).await["list"], "done");
    for number in [4, 5] {
        let id = space.item(number).await["id"].clone();
        space.acts(json!({"do": "state", "id": id, "is": "done"})).await;
    }
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    space.at.moves(0, "QUAY-4", "To do");
    space.at.moves(0, "QUAY-5", "In review");
    space.after(1).await;
    for number in [4, 5] {
        assert_eq!(space.item(number).await["state"], "done", "{number}");
    }
}

/// Jira's search can be later than its count. What was changed comes with the next rows of all, and what was deleted once the search knows it.
#[tokio::test]
async fn what_the_search_is_late_with_comes_too() {
    let space = Space::new("late").await;
    space.looks().await;
    space.at.edit_late(0, "QUAY-5", 30, |fields| {
        fields["summary"] = json!("Say when the pass was read")
    });
    space.at.counts_less(0);
    space.after(1).await;
    assert_ne!(space.item(5).await["title"], "Say when the pass was read");
    assert_eq!(space.item(12).await["state"], "open");
    space.after(1).await;
    space.at.shows_no_more(0, "QUAY-12");
    space.after(1).await;
    assert_eq!(space.item(12).await["elsewhere"]["stands"], "deleted");
    // One that we never saw is deleted, and then Jira counts one less than it shows: nothing is looked for without end.
    for _ in 0..3 {
        space.at.counts_less(0);
    }
    for _ in 0..10 {
        space.after(1).await;
    }
    let asked = space.at.count("search/jql");
    space.after(5).await;
    assert_eq!(space.at.count("search/jql"), asked);
    space.after(61).await;
    assert_eq!(space.item(5).await["title"], "Say when the pass was read");
}

/// So is what stands beside its text. One that was given a security level leaves as one that only some may see, and what it says since is not
/// asked for.
#[tokio::test]
async fn what_stands_beside_the_text_changes_too() {
    let space = Space::new("beside").await;
    space.looks().await;
    space.at.edit(0, "QUAY-5", |fields| {
        fields["duedate"] = json!("2027-03-01");
        fields["priority"]["name"] = json!("Highest");
        let who = json!({"accountId": "account-mira", "accountType": "atlassian", "active": true, "displayName": "Mira Lund"});
        let note = json!({"id": "990", "author": who, "body": null, "created": fields["created"], "updated": fields["created"]});
        fields["assignee"] = who;
        fields["comment"] = json!({"total": 1, "comments": [note]});
    });
    space.at.edit(0, "QUAY-6", |fields| {
        fields["security"] = json!({"id": "7", "name": "Some"});
        fields["summary"] = json!("The secret name");
    });
    space.after(1).await;
    let item = space.item(5).await;
    assert_eq!(
        item["elsewhere"]["added"]["due"], "2027-03-01T10:00:00Z",
        "{item}"
    );
    assert_eq!(item["elsewhere"]["people"][0]["id"], "account-mira");
    assert!(item["elsewhere"]["added"].to_string().contains("Highest"));
    assert_eq!(item["comments"].as_array().unwrap().len(), 1, "{item}");
    let item = space.item(6).await;
    let is = (&item["elsewhere"]["stands"], &item["elsewhere"]["gone"]);
    assert_eq!(is, (&json!("deleted"), &json!("for some")), "{item}");
    assert!(!item.to_string().contains("secret"), "{item}");
}

/// What is not going to be done ends here at once, as dropped. What is finished stands in the list for it, and ends as done once its days are
/// over, though nothing there says so. An issue that is taken up again there is open here again, whoever had ended it here.
#[tokio::test]
async fn what_ends_there_ends_here() {
    let space = Space::new("ends").await;
    space.looks().await;
    let how = |item: &Value| {
        let what = item["history"].as_array().unwrap().last().unwrap()["what"].clone();
        (item["state"].clone(), item["elsewhere"]["stands"].clone(), what)
    };
    space.at.moves(0, "QUAY-4", "Not going to happen");
    space.at.moves(0, "QUAY-5", "Shipped");
    space.after(1).await;
    let (four, five) = (space.item(4).await, space.item(5).await);
    assert_eq!(
        how(&four),
        (json!("dropped"), json!("done"), json!("ended: dropped"))
    );
    assert_eq!((&five["state"], &five["list"]), (&json!("open"), &json!("done")));

    space.at.is_finished_since(0, "QUAY-5", 15);
    space.after(1).await;
    assert_eq!(space.item(5).await["state"], "open", "nobody was told of it");
    space.after(61).await;
    let five = space.item(5).await;
    let days = json!("ended: done; finished for 14 days in Jira");
    assert_eq!(how(&five), (json!("done"), json!("done"), days));
    let still = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, still);

    for key in ["QUAY-4", "QUAY-5"] {
        space.at.moves(0, key, "In review");
    }
    space.after(1).await;
    for number in [4, 5] {
        let item = space.item(number).await;
        let is = (
            &item["state"],
            &item["elsewhere"]["stands"],
            &item["elsewhere"]["list"],
        );
        assert_eq!(
            is,
            (&json!("open"), &json!("open"), &json!("In review")),
            "{item}"
        );
    }
}

/// What somebody here said of finished work since holds: one that they took up again is not ended by its days there. One that they ended is open
/// again once it goes on there.
#[tokio::test]
async fn what_was_said_here_of_finished_work_holds() {
    let space = Space::new("said").await;
    space.looks().await;
    let id = async |number: i64| space.item(number).await["id"].clone();
    for key in ["QUAY-4", "QUAY-5"] {
        space.at.moves(0, key, "Shipped");
        space.at.is_finished_since(0, key, 1);
    }
    space.after(1).await;
    space
        .acts(json!({"do": "state", "id": id(4).await, "is": "done"}))
        .await;
    space
        .acts(json!({"do": "move", "id": id(5).await, "list": "doing"}))
        .await;
    for key in ["QUAY-4", "QUAY-5"] {
        space.at.is_finished_since(0, key, 15);
    }
    space.after(61).await;
    let five = space.item(5).await;
    let is = (&five["state"], &five["list"], &five["elsewhere"]["stands"]);
    assert_eq!(is, (&json!("open"), &json!("doing"), &json!("done")), "{five}");

    tokio::time::sleep(Duration::from_millis(1_100)).await;
    space.at.moves(0, "QUAY-4", "In review");
    space.after(1).await;
    let four = space.item(4).await;
    assert_eq!(
        (&four["state"], &four["list"]),
        (&json!("open"), &json!("in-review")),
        "{four}"
    );
}

/// The network goes and comes back: nothing is lost, and nothing comes twice. The same holds over a start.
#[tokio::test]
async fn after_a_break_nothing_is_missed_and_nothing_comes_twice() {
    let mut space = Space::new("break").await;
    space.looks().await;
    space.at.moves(0, "QUAY-4", "In review");
    let down = || Said::json(503, &json!({}));
    space
        .at
        .with(|there| there.says = (0..40).map(|_| down()).collect());
    space.after(1).await;
    assert_eq!(space.item(4).await["elsewhere"]["list"], "Under way");
    assert_eq!(space.stands().await["held"], "down");
    let made = space.at.makes(0, "QUAY-5", "Count the lifebelts");
    space.at.with(|there| there.says.clear());
    for _ in 0..3 {
        space.after(10).await;
    }
    let number: i64 = made.rsplit_once('-').unwrap().1.parse().unwrap();
    assert_eq!(space.item(4).await["elsewhere"]["list"], "In review");
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 12, 13, 15, number]);
    assert_eq!(space.stands().await["held"], Value::Null);

    let after = space.cursor().await;
    space.at.deletes(0, &made);
    space.follower = Arc::default();
    space.with.trello = Arc::new(Jira::new(setting(&space.at)));
    space.with.disk = Arc::new(Disk::of::<Jira>(&space.rig.data, [7; 32]).unwrap());
    space.with.arrivals.knows(&space.with.disk);
    space.after(1).await;
    assert_ne!(space.cursor().await, after);
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 12, 13, 15]);
}

/// The code that the owner had in the space's name is no part of it, and that it is taken out again is no news.
#[tokio::test]
async fn a_code_in_the_name_is_no_news() {
    let space = Space::new("name").await;
    space.looks().await;
    let before = space.cursor().await;
    for name in ["Quay app ferry-7Q2K", "Quay app", "Quay app ferry-8R3L"] {
        space.at.rename(0, name);
        space.after(1).await;
        assert_eq!(space.stands().await["name"], "Quay app");
        assert_eq!(space.cursor().await, before);
    }
    space.at.rename(0, "Quay and pier app");
    space.after(1).await;
    assert_eq!(space.stands().await["name"], "Quay and pier app");
}

/// A space that could not be opened and can again waits for its owner and for a code that was given since. What was changed meanwhile comes
/// then.
#[tokio::test]
async fn a_space_that_was_shut_waits_for_its_owner_and_another_code() {
    let space = Space::new("shut").await;
    space.looks().await;
    space.with.trello.is_shown(space.team(), &space.id).unwrap();
    let was = space.cursor().await;
    space.at.shuts(0, true);
    space.at.moves(0, "QUAY-4", "In review");
    space.after(1).await;
    assert_eq!(space.stands().await["cut"]["is"], "taken_off");
    // The code from before stands there still, and counts no more.
    space.at.shuts(0, false);
    space.after(1).await;
    let asked = space.at.count("search/jql");
    space.after(61).await;
    assert_eq!(space.stands().await["cut"]["is"], "added_again");
    assert!(space.with.trello.is_shown(space.team(), &space.id).is_err());
    assert_eq!(space.at.count("search/jql"), asked);
    assert_eq!(space.item(4).await["elsewhere"]["list"], "Under way");
    assert_eq!(space.cursor().await, was);

    // It is shut once more after the owner has shown it: what they showed is from before that.
    space.is_shown().await;
    space.at.shuts(0, true);
    space.after(1).await;
    space.at.shuts(0, false);
    space.after(1).await;
    assert!(space.with.trello.is_shown(space.team(), &space.id).is_err());

    // A code that is given while it is shut counts once it is open.
    space.at.shuts(0, true);
    space.after(1).await;
    let said = page(&space.with.trello, space.team(), "QUAY").await;
    space.at.describe(0, code(&said));
    space.at.shuts(0, false);
    space.after(1).await;
    page(&space.with.trello, space.team(), "QUAY").await;
    space.is_taken_back().await;
    space.after(1).await;
    assert_eq!(space.stands().await["cut"], Value::Null);
    assert_eq!(space.item(4).await["elsewhere"]["list"], "In review");
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 12, 13, 15]);
}

/// Nobody looks at it while it is shut, and no space is here for any team. That Jira does not answer, or not now, is no such break.
#[tokio::test]
async fn a_space_that_was_found_and_shut_between_two_looks_wants_another_code() {
    let space = Space::shown("found-shut", "QUAY").await;
    let (jira, wait) = (&space.with.trello, Duration::from_secs(20));
    let looks = || jira.look(space.team(), &space.id, Settled::default(), wait);
    for status in [503, 429, 401] {
        let says = || Said::json(status, &json!({})).with("Retry-After", "0");
        space
            .at
            .with(|there| there.says = (0..40).map(|_| says()).collect());
        space.after(1).await;
        let left = space.at.with(|there| std::mem::take(&mut there.says).len());
        assert!(left < 40, "{status} was heard");
        space.after(1).await;
        assert!(looks().await.is_ok(), "{status}");
    }
    // While the team has Jira off, nothing is asked for it.
    space.turns(None).await;
    let asked = space.at.count("");
    space.after(1).await;
    assert_eq!(space.at.count(""), asked);
    space.turns(Some(For::Everybody)).await;
    space.after(1).await;
    assert!(space.at.count("") > asked);
    assert!(looks().await.is_ok());

    space.at.shuts(0, true);
    space.after(1).await;
    space.at.shuts(0, false);
    // The code from before stands there still.
    assert!(looks().await.is_err());
    // Where no space is found, none is asked for.
    let asked = space.at.count("");
    space.after(1).await;
    assert_eq!(space.at.count(""), asked);
    space.is_shown().await;
    assert!(looks().await.is_ok());
}

/// The same where it was shut and opened again in a pause, in which no issue of it is asked for.
#[tokio::test]
async fn a_space_that_was_shut_in_a_pause_waits_too() {
    let space = Space::new("pause").await;
    space.looks().await;
    let pauses = async |is_paused| {
        let asks = |browser, team, tool, space| ConnectionAsk::Pause(browser, team, tool, space, is_paused);
        space.owner(asks).await;
    };
    pauses(true).await;
    space.at.moves(0, "QUAY-4", "In review");
    let asked = space.at.count("search/jql");
    space.after(61).await;
    assert_eq!(space.stands().await["cut"], Value::Null);
    space.at.shuts(0, true);
    space.after(1).await;
    space.at.shuts(0, false);
    space.after(1).await;
    pauses(false).await;
    space.after(1).await;
    assert_eq!(space.stands().await["cut"]["is"], "added_again");
    assert_eq!(space.at.count("search/jql"), asked);
    assert_eq!(space.item(4).await["elsewhere"]["list"], "Under way");
}

/// A link that somebody makes there is here with the key of the other issue and never with its title, which Jira sends also where that one is
/// in a space that nobody brought.
#[tokio::test]
async fn another_issue_is_named_by_its_key_alone() {
    let space = Space::new("linked").await;
    space.looks().await;
    for (id, key) in [("1004108", "QUAY-8"), ("77", "PIER-78")] {
        let other = json!({"id": id, "key": key, "fields": {"summary": "Fold the secret pass"}});
        let link = json!([{"type": {"inward": "is blocked by", "outward": "blocks"}, "outwardIssue": other}]);
        space.at.edit(0, "QUAY-4", |fields| fields["issuelinks"] = link);
        space.after(1).await;
        let item = space.item(4).await.to_string();
        assert!(item.contains(key) && !item.contains("the secret pass"), "{item}");
    }
}

/// The same of a space that is shut on its way: it does not go on by itself, also after a start. Its owner lets go of it and brings it again.
#[tokio::test]
async fn a_space_that_is_shut_on_its_way_waits_too() {
    let space = Space::pressed_for("shut-on-its-way", "QUAY").await;
    space.at.shuts(0, true);
    let (arrivals, run) = space.starts_again();
    space
        .waits_until("it is held", |stands| stands["held"] == "gone")
        .await;
    assert!(space.with.trello.is_shown(space.team(), &space.id).is_err());
    space.at.shuts(0, false);
    arrivals.look();
    space.after(1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(space.stands().await["held"], "gone");
    assert_eq!(space.stands().await["is"], "arriving");
    assert_eq!(space.numbers().await, Vec::<i64>::new());

    space.owner(ConnectionAsk::LetGo).await;
    arrivals.look();
    space.is_shown().await;
    space.waits_until("it is gone", Value::is_null).await;
    space.brings(Answers::default()).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 12, 13, 15]);
    space.stopping.send_replace(true);
    run.await.unwrap();
}

/// The same while finished work of it is on its way, with a code from before the break: none of it comes before the owner takes the space back.
#[tokio::test]
async fn finished_work_of_a_space_that_was_shut_waits_too() {
    let space = Space::new("shut-past").await;
    space.looks().await;
    let can_come = space.stands().await["archived"]["can_come"].as_u64().unwrap();
    assert!(can_come > 0);
    let can_come = usize::try_from(can_come).unwrap();
    space
        .owner(|browser, team, tool, board| ConnectionAsk::Past(browser, team, tool, board, (0, can_come)))
        .await;
    space.at.shuts(0, true);
    let (arrivals, run) = space.starts_again();
    space
        .waits_until("it is cut", |stands| stands["cut"]["is"] == "taken_off")
        .await;
    space.at.shuts(0, false);
    space.after(1).await;
    assert_eq!(space.stands().await["cut"]["is"], "added_again");
    arrivals.look();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(space.stands().await["archived"]["here"], 0);
    assert!(space.with.trello.is_shown(space.team(), &space.id).is_err());

    space.is_shown().await;
    space.is_taken_back().await;
    arrivals.look();
    space
        .waits_until("all of it came", |stands| stands["archived"]["here"] == can_come)
        .await;
    space.stopping.send_replace(true);
    run.await.unwrap();
}

/// Of a later space nobody is told: Jira's stand-in gets no question that names none.
#[tokio::test]
async fn nobody_is_told_of_another_space() {
    let space = Space::new("others").await;
    space.looks().await;
    space.after(61).await;
    let later = space.with.trello.later("any", "any").await;
    assert_eq!(later, Ok(None));
    let other = space.at.id(1).to_string();
    for asked in space.at.stand_in.asked() {
        assert!(!format!("{} {}", asked.target(), asked.body()).contains(&other));
    }
}

impl Space {
    /// The team's board as it stands.
    async fn board(&self) -> Board {
        let all = self.rig.engine.here().await.unwrap();
        let work = all.into_iter().find(|work| work.board == self.id).unwrap();
        let board = Arc::new(Mutex::default());
        let says = Arc::clone(&board);
        let made = move |here: &Looking, _| {
            *held(&says) = Some(here.board.clone());
            Ok(Coming::default())
        };
        let with = &self.with;
        let looked = with
            .arrivals
            .write(&with.folds, &with.engine, (&work, None), made);
        assert!(looked.await.is_ok());
        let board = held(&board).take();
        board.unwrap()
    }

    /// A release of it by its id there, and the numbers of the work that is in it, or went out with it.
    async fn release(&self, id: &str) -> (Release, Vec<i64>) {
        let board = self.board().await;
        let mut all = board.releases().into_iter();
        let release = all.find(|one| one.elsewhere.as_ref().is_some_and(|from| from.id == id));
        let release = release.unwrap().clone();
        let within = match release.is_out() {
            true => board.carried(&release).0,
            false => board.contents().within(&release.record.id).to_vec(),
        };
        let mut numbers: Vec<i64> = within.iter().map(|item| item.number).collect();
        numbers.sort_unstable();
        (release, numbers)
    }
}

/// A version is a release here: what is done in it goes out with it on that day and leaves the lists, and the rest stays and is in it no more.
/// One that is taken back there is not out here, and what was finished lately is on the lists again.
#[tokio::test]
async fn a_version_comes_out_here_as_it_does_there() {
    let space = Space::new("version").await;
    space.looks().await;
    let (release, within) = space.release("10080").await;
    assert_eq!((release.name.as_str(), release.is_out()), ("1.8", false));
    assert_eq!(within, [4, 6]);
    assert!(
        release
            .notes
            .text
            .contains("Planned in Jira for January 15, 2027.")
    );

    // What somebody changes of it there.
    space.at.version(0, "1.8", |version| {
        version["name"] = json!("Spring");
        version["releaseDate"] = json!("2027-01-20");
    });
    space.after(1).await;
    let (release, _) = space.release("10080").await;
    assert_eq!(release.name, "Spring");
    assert!(
        release
            .notes
            .text
            .contains("Planned in Jira for January 20, 2027.")
    );
    // Work goes into another one, and into this one.
    let of = |id: &str| json!([{"id": id, "name": "any", "released": false, "archived": false}]);
    space
        .at
        .edit(0, "QUAY-4", |fields| fields["fixVersions"] = of("10090"));
    space
        .at
        .edit(0, "QUAY-7", |fields| fields["fixVersions"] = of("10080"));
    space.after(1).await;
    assert_eq!(space.release("10080").await.1, [6, 7]);
    assert_eq!(space.release("10090").await.1, [4, 12]);
    space
        .at
        .edit(0, "QUAY-4", |fields| fields["fixVersions"] = of("10080"));
    space.after(1).await;
    assert_eq!(space.release("10080").await.1, [4, 6, 7]);

    let is_out = |is_out: bool| {
        move |version: &mut Value| {
            version["released"] = json!(is_out);
            version["releaseDate"] = json!("2026-12-31");
        }
    };
    space.at.version(0, "Spring", is_out(true));
    space.after(1).await;
    let (release, within) = space.release("10080").await;
    assert_eq!((release.published.as_str(), within), ("2026-12-31", vec![6, 7]));
    assert!(!release.notes.text.contains("Planned"), "{}", release.notes.text);
    assert_eq!(space.numbers().await, [4, 5, 12, 13, 15]);
    assert_eq!(space.item(7).await["state"], "done");
    let board = space.board().await;
    let open = board.items().find(|item| item.number == 4).unwrap();
    assert!(open.releases.is_empty(), "{:?}", open.releases);
    // Home has one line for it, and for the work that it changed and nobody else did.
    let (ended, unfinished) = (space.item(7).await, space.item(4).await);
    let said = ended["history"].as_array().unwrap().last().unwrap();
    assert_eq!(said["what"], "ended: done; its version is out in Jira", "{said}");
    let board = space.asks(Question::Board).await;
    let releases = board["projects"][0]["releases"].as_array().unwrap().iter();
    let out: Vec<&Value> = releases.filter_map(|one| one.get("came_out")).collect();
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(
        (&out[0]["went"], &out[0]["left"]),
        (&json!(2), &json!(1)),
        "{out:?}"
    );
    assert_eq!(
        (&out[0]["at"], &out[0]["theirs"]["tool"]),
        (&ended["updated_at"], &json!("jira")),
        "{out:?}"
    );
    let with_it: BTreeSet<&str> = { out[0]["with_it"].as_array().unwrap().iter() }
        .filter_map(Value::as_str)
        .collect();
    let long_ago = space.item(6).await;
    let all = [&ended, &unfinished, &long_ago].map(|one| one["id"].as_str().unwrap());
    assert_eq!(with_it, BTreeSet::from(all), "{out:?}");
    let after = space.cursor().await;
    space.after(1).await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);

    // It was not out after all. The one of the two that was finished long ago does not come back.
    space.at.version(0, "Spring", is_out(false));
    space.after(1).await;
    let (release, within) = space.release("10080").await;
    assert_eq!((release.is_out(), within), (false, vec![4, 6, 7]));
    assert_eq!(space.numbers().await, [4, 5, 7, 12, 13, 15]);
    // It is finished there as before. Home has one line for the release and its work, which were changed in one moment.
    let item = space.item(7).await;
    let said = item["history"].as_array().unwrap().last().unwrap();
    assert_eq!(
        said["what"], "reopened; its version is not out now in Jira",
        "{said}"
    );
    let board = space.asks(Question::Board).await;
    let releases = board["projects"][0]["releases"].as_array().unwrap().iter();
    let back: Vec<&Value> = releases.filter_map(|one| one.get("taken_back")).collect();
    assert_eq!(back.len(), 1, "{back:?}");
    assert_eq!(back[0]["theirs"]["tool"], "jira", "{back:?}");
    assert_eq!(back[0]["at"], item["updated_at"], "{back:?}");
    let had = back[0]["had_carried"].as_array().unwrap();
    assert!(had.contains(&item["id"]), "{back:?}");
    // Also of what was not finished, left it when it came out, and is in it again; and of the one that stays ended, which has nothing newer to say
    // than that its version is out.
    let with_it: BTreeSet<&str> = { back[0]["with_it"].as_array().unwrap().iter() }
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(with_it, BTreeSet::from(all), "{back:?}");
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);

    space.at.version(0, "Spring", is_out(true));
    space.after(1).await;
    let (release, within) = space.release("10080").await;
    assert_eq!((release.is_out(), within), (true, vec![6, 7]));
    assert_eq!(space.numbers().await, [4, 5, 12, 13, 15]);

    // One that is archived before it came out, or deleted, is none any more, and can be again.
    let archived = |is: bool| move |version: &mut Value| version["archived"] = json!(is);
    space.at.version(0, "2027-02-01", archived(true));
    space.at.deletes_version(0, "Harbour 1");
    space.after(1).await;
    assert!(space.release("10090").await.0.dropped);
    assert!(space.release("10201").await.0.dropped);
    space.at.version(0, "2027-02-01", archived(false));
    space.after(1).await;
    assert!(!space.release("10090").await.0.dropped);
    // No time there says that an issue names one less: the rows of all do.
    space.after(61).await;
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);

    // Work that is moved in the minute in which its version is taken back did not only come back with it.
    space.at.version(0, "Spring", is_out(false));
    space.at.moves(0, "QUAY-7", "In review");
    space.after(1).await;
    let item = space.item(7).await;
    let said = item["history"].as_array().unwrap().last().unwrap();
    assert!(said["what"].as_str().unwrap().contains("moved to"), "{said}");
    let board = space.asks(Question::Board).await;
    let mut releases = board["projects"][0]["releases"].as_array().unwrap().iter();
    let back = releases.find_map(|one| one.get("taken_back")).unwrap();
    assert_eq!(back["at"], item["updated_at"], "{back}");
    assert!(
        back["had_carried"].as_array().unwrap().contains(&item["id"]),
        "{back}"
    );
    // The one that was not finished did.
    let with_it = back["with_it"].as_array().unwrap();
    assert!(with_it.contains(&space.item(4).await["id"]), "{back}");
    assert!(!with_it.contains(&item["id"]), "{back}");
}

/// The line that Home has for a release whose version came out there, or was taken back.
async fn line_of(space: &Space, which: &str) -> Value {
    let board = space.asks(Question::Board).await;
    let mut releases = board["projects"][0]["releases"].as_array().unwrap().iter();
    releases
        .find_map(|one| one.get(which))
        .cloned()
        .unwrap_or_default()
}

fn last_said(item: &Value) -> &str {
    item["history"].as_array().unwrap().last().unwrap()["what"]
        .as_str()
        .unwrap()
}

/// What is said of work that is back, or that ends, in whatever order things happen here and there, and for how long the release's line
/// stands for it.
#[tokio::test]
async fn work_says_why_it_ends_and_why_it_is_back() {
    let space = Space::new("why").await;
    space.looks().await;
    space.at.moves(0, "QUAY-4", "Shipped");
    let of = json!([{"id": "10080", "name": "1.8", "released": false, "archived": false}]);
    space.at.edit(0, "QUAY-7", |fields| fields["fixVersions"] = of);
    space.after(1).await;
    let is_out = |is_out: bool| move |version: &mut Value| version["released"] = json!(is_out);
    space.at.version(0, "1.8", is_out(true));
    space.after(1).await;
    let long_ago = space.item(6).await;
    let (four, seven) = (space.item(4).await, space.item(7).await);
    for item in [&four, &seven, &long_ago] {
        assert_eq!(
            last_said(item),
            "ended: done; its version is out in Jira",
            "{item}"
        );
    }
    let out = line_of(&space, "came_out").await;
    assert_eq!((&out["went"], &out["left"]), (&json!(3), &json!(0)), "{out}");
    assert_eq!(out["with_it"].as_array().unwrap().len(), 3, "{out}");

    // Somebody opens one of them here, which has a line of its own from then on, and its version is taken back after. It is finished there
    // as before, so it is not open again there.
    space
        .acts(json!({"do": "state", "id": four["id"], "is": "open"}))
        .await;
    let out = line_of(&space, "came_out").await;
    assert_eq!(out["with_it"].as_array().unwrap().len(), 2, "{out}");
    assert!(!out["with_it"].as_array().unwrap().contains(&four["id"]), "{out}");
    space.at.version(0, "1.8", is_out(false));
    space.after(1).await;
    let (opened, back) = (space.item(4).await, space.item(7).await);
    assert_eq!(
        last_said(&opened),
        "its version is not out now in Jira",
        "{opened}"
    );
    assert_eq!(
        last_said(&back),
        "reopened; its version is not out now in Jira",
        "{back}"
    );
    assert_eq!(line_of(&space, "came_out").await, Value::Null);
    let line = line_of(&space, "taken_back").await;
    assert_eq!(line["with_it"].as_array().unwrap().len(), 3, "{line}");

    // The version is deleted there after. The release is dropped, and the line says the same as before, for the same work.
    space.at.deletes_version(0, "1.8");
    space.after(1).await;
    space.after(61).await;
    assert!(space.release("10080").await.0.dropped);
    assert_eq!(line_of(&space, "taken_back").await, line);

    // What somebody does with one of them later is news of its own.
    space
        .acts(json!({"do": "comment", "id": back["id"], "text": "Is this one still wanted?"}))
        .await;
    let line = line_of(&space, "taken_back").await;
    let with_it = line["with_it"].as_array().unwrap();
    assert_eq!(with_it.len(), 2, "{line}");
    assert!(!with_it.contains(&back["id"]), "{line}");
}

/// A version that is taken back and archived in one minute was taken back all the same: Home has that line, and no work is
/// left saying that it is out.
#[tokio::test]
async fn what_is_taken_back_and_gone_in_one_look_was_taken_back() {
    let space = Space::new("back-and-gone").await;
    space.looks().await;
    space
        .at
        .version(0, "1.8", |version| version["released"] = json!(true));
    space.after(1).await;
    let out = line_of(&space, "came_out").await;
    assert!(out["went"].as_i64() > Some(0), "{out}");
    space.at.version(0, "1.8", |version| {
        version["released"] = json!(false);
        version["archived"] = json!(true);
    });
    space.after(1).await;
    let release = space.release("10080").await.0;
    assert_eq!((release.dropped, release.is_out()), (true, false));
    let line = line_of(&space, "taken_back").await;
    assert_eq!(line["with_it"], out["with_it"], "{line}");
    // That its work names it no more comes with the next reading of all, and changes nothing of that.
    space.after(61).await;
    assert_eq!(line_of(&space, "taken_back").await, line);
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);
    // It is released again, and is here as before.
    space.at.version(0, "1.8", |version| {
        version["released"] = json!(true);
        version["archived"] = json!(false);
    });
    space.after(1).await;
    let release = space.release("10080").await.0;
    assert_eq!((release.dropped, release.is_out()), (false, true));
}

/// Work that was taken up and finished again there since it ended is back for that, and its version's being taken back in the same minute is not
/// said to be why. What was dropped there before does not count as work that the version came out without.
#[tokio::test]
async fn no_reason_is_said_that_may_be_another() {
    let space = Space::new("other-why").await;
    space.looks().await;
    let of = json!([{"id": "10080", "name": "1.8", "released": false, "archived": false}]);
    space.at.edit(0, "QUAY-7", |fields| fields["fixVersions"] = of);
    space.at.moves(0, "QUAY-4", "Not going to happen");
    space.after(1).await;
    assert_eq!(space.item(4).await["state"], "dropped");
    let is_out = |is_out: bool| move |version: &mut Value| version["released"] = json!(is_out);
    space.at.version(0, "1.8", is_out(true));
    space.after(1).await;
    assert_eq!(
        last_said(&space.item(7).await),
        "ended: done; its version is out in Jira"
    );
    let line = line_of(&space, "came_out").await;
    assert_eq!((&line["went"], &line["left"]), (&json!(2), &json!(0)), "{line}");

    tokio::time::sleep(Duration::from_millis(1_100)).await;
    space.at.moves(0, "QUAY-7", "In review");
    space.at.moves(0, "QUAY-7", "Shipped");
    space.at.version(0, "1.8", is_out(false));
    space.after(1).await;
    let seven = space.item(7).await;
    assert_eq!(seven["state"], "open", "{seven}");
    assert!(!last_said(&seven).contains("its version"), "{seven}");
}

/// Work that somebody here put into another release than it has there, or into none, is said on the page until both have it in the same one.
/// Of work that has none there it is not said.
#[tokio::test]
async fn work_that_is_in_another_release_here_is_told_of() {
    let space = Space::new("other-release").await;
    space.looks().await;
    let apart = async || {
        let all = space.stands().await["apart"].clone();
        let all = all.as_array().into_iter().flatten();
        all.map(|one| (one["number"].as_i64().unwrap(), one["what"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(apart().await, []);
    let (spring, february) = (space.release("10080").await, space.release("10090").await);
    assert_eq!((&spring.1, &february.1), (&vec![4, 6], &vec![12]));
    let id = |release: &(Release, Vec<i64>)| json!([release.0.record.id]);
    for (number, add, remove) in [
        (6, id(&february), id(&spring)),
        (12, json!([]), id(&february)),
        (5, id(&spring), json!([])),
    ] {
        let item = space.item(number).await;
        assert_eq!(item["releases"] == Value::Null, number == 5, "{item}");
        let act = json!({"do": "releases", "id": item["id"], "add": add, "remove": remove});
        space.acts(act).await;
    }
    assert_eq!(
        apart().await,
        [(6, json!(["release"])), (12, json!(["no_release"]))]
    );

    // There it goes to the same one.
    let of = |id: &str| json!([{"id": id, "name": "any", "released": false, "archived": false}]);
    space
        .at
        .edit(0, "QUAY-6", |fields| fields["fixVersions"] = of("10090"));
    space.after(1).await;
    assert_eq!(apart().await, [(12, json!(["no_release"]))]);
    assert_eq!(space.release("10090").await.1, [6]);

    // What was taken out of one here is not put back into it with the rest: 6 is done and goes out with it, 12 is in it there alone.
    for is_out in [true, false] {
        space
            .at
            .version(0, "2027-02-01", |version| version["released"] = json!(is_out));
        space.after(1).await;
        let (release, within) = space.release("10090").await;
        assert_eq!((release.is_out(), within), (is_out, vec![6]));
    }
}

/// A release that an issue got there comes with whatever else was done to it in that minute, and the next one that it gets leaves alone what
/// somebody here did with the others.
#[tokio::test]
async fn a_release_comes_beside_every_other_change() {
    let space = Space::new("beside-release").await;
    space.looks().await;
    let of = |ids: &[&str]| -> Value {
        let one = |id: &&str| json!({"id": id, "name": "any", "released": false, "archived": false});
        ids.iter().map(one).collect()
    };
    space.at.edit(0, "QUAY-4", |fields| {
        fields["fixVersions"] = of(&["10090"]);
        fields["summary"] = json!("Show the tides");
    });
    space.at.moves(0, "QUAY-5", "In review");
    space
        .at
        .edit(0, "QUAY-5", |fields| fields["fixVersions"] = of(&["10090"]));
    space.after(1).await;
    assert_eq!(space.item(4).await["title"], "Show the tides");
    assert_eq!(space.release("10090").await.1, [4, 5, 12]);
    assert_eq!(space.release("10080").await.1, [6]);

    let id = async |id: &str| json!([space.release(id).await.0.record.id]);
    let act = json!({"do": "releases", "id": space.item(4).await["id"], "add": id("10080").await, "remove": id("10090").await});
    space.acts(act).await;
    space.at.edit(0, "QUAY-4", |fields| {
        fields["fixVersions"] = of(&["10090", "10201"])
    });
    space.after(1).await;
    let (of_1_8, of_february, of_harbour) = (
        space.release("10080").await.1,
        space.release("10090").await.1,
        space.release("10201").await.1,
    );
    assert_eq!((of_1_8, of_february), (vec![4, 6], vec![5, 12]));
    assert!(of_harbour.contains(&4), "{of_harbour:?}");
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);
}

/// Work goes with the epic above it, also where nobody touched the work itself: a sub-task with its story, and what is finished once its epic has
/// open work and is a release for that.
#[tokio::test]
async fn work_goes_with_its_epic() {
    let space = Space::of("with-epic", "PIER").await;
    space.looks().await;
    assert_eq!(space.release("1005102").await.1, [9]);
    let under = |id: &str| json!({"id": id, "key": "any"});
    space
        .at
        .edit(0, "PIER-6", |fields| fields["parent"] = under("1005102"));
    space
        .at
        .edit(0, "PIER-13", |fields| fields["parent"] = under("1005103"));
    space.after(1).await;
    assert_eq!(space.release("1005102").await.1, [6, 7, 9]);
    assert_eq!(space.release("1005101").await.1, [8]);
    assert_eq!(space.release("1005103").await.1, [10, 13]);
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);
}

/// Where a space has no versions its epics are the releases: one that is done is out, with the work that is done in it.
#[tokio::test]
async fn an_epic_comes_out_here_once_it_is_done_there() {
    let space = Space::of("epic", "PIER").await;
    space.looks().await;
    let id = "1005101";
    let (release, within) = space.release(id).await;
    assert_eq!((release.is_out(), within), (false, vec![6, 7, 8]));
    for key in ["PIER-6", "PIER-7"] {
        space.at.moves(0, key, "Done");
    }
    space.after(1).await;
    // It has no open work any more, and is not out for that.
    assert_eq!(space.release(id).await.1, [6, 7, 8]);
    let before = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, before);

    space.at.moves(0, "PIER-1", "Done");
    space.after(1).await;
    let (release, within) = space.release(id).await;
    assert_eq!((release.is_out(), within), (true, vec![6, 7, 8]));
    let numbers = space.numbers().await;
    assert!(
        !numbers.iter().any(|number| [6, 7, 8].contains(number)),
        "{numbers:?}"
    );
    let ended = space.item(6).await;
    assert_eq!(
        last_said(&ended),
        "ended: done; its epic is done in Jira",
        "{ended}"
    );
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);

    space.at.moves(0, "PIER-1", "In Progress");
    space.after(1).await;
    assert!(!space.release(id).await.0.is_out());
    let back = space.item(6).await;
    assert_eq!(
        last_said(&back),
        "reopened; its epic is not done now in Jira",
        "{back}"
    );
    let numbers = space.numbers().await;
    assert!(
        [6, 7, 8].iter().all(|number| numbers.contains(number)),
        "{numbers:?}"
    );

    // One that is deleted takes its work with it nowhere.
    space
        .at
        .edit(0, "PIER-9", |fields| fields["parent"] = Value::Null);
    space.at.deletes(0, "PIER-2");
    space.after(1).await;
    assert!(space.release("1005102").await.0.dropped);
    assert_eq!(space.item(9).await["state"], "open");
    let after = space.cursor().await;
    space.after(61).await;
    assert_eq!(space.cursor().await, after);
}

/// Where the directory is kept that the released 0.77.0 left of a team with a space of Jira.
fn way_lost() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/way-lost-0.77.0")
}

fn copied(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (path, to) = (entry.path(), to.join(entry.file_name()));
        match path.is_dir() {
            true => copied(&path, &to),
            false => drop(std::fs::copy(&path, &to).unwrap()),
        }
    }
}

/// A server that goes back to 0.77.0 and forward again has lost how a space is read. It reads nothing of it then, in a pause too, and nothing
/// on the board changes. Its owner lets go of it and brings it again: all of it is known, and stands as it did.
#[tokio::test]
async fn a_space_whose_way_of_reading_was_lost_stands_still_until_its_owner_brings_it_again() {
    let space = Space::that_lost_its_way().await;
    let all = async || {
        let board = space.asks(Question::Board).await;
        let items = board["items"].as_array().unwrap().iter();
        let of = [
            "number", "title", "list", "state", "stands", "tags", "assignee", "releases", "key",
        ];
        let items = items
            .map(|item| of.map(|of| item[of].clone()))
            .collect::<Vec<_>>();
        (items, board["projects"][0]["releases"].clone())
    };
    let (was, before) = (space.cursor().await, all().await);
    assert_eq!(space.numbers().await, [4, 5, 6, 7, 12, 13, 15]);
    space.at.moves(0, "QUAY-4", "In review");
    let pause = async |is_paused| {
        space
            .owner(|browser, team, tool, space| ConnectionAsk::Pause(browser, team, tool, space, is_paused))
            .await;
    };
    for minutes in [1, 61] {
        space.after(minutes).await;
        pause(true).await;
        space.after(minutes).await;
        pause(false).await;
    }
    space.after(1).await;
    assert_eq!((space.cursor().await, space.at.count("search/jql")), (was, 0));
    assert_eq!(space.stands().await["cut"]["is"], "way_lost");

    // To take it back is no way: nobody would know then either how it is read.
    let (browser, team) = (Some(DANA.to_owned()), space.team().to_owned());
    let again = ConnectionAsk::TakeAgain(browser, team, "jira", space.id.clone(), <_>::default());
    let refused = space.rig.engine.connection(again).await.unwrap_err();
    assert_eq!(refused.details["reason"], "way_lost");

    space.owner(ConnectionAsk::LetGo).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    space.at.moves(0, "QUAY-4", "Under way");
    space.is_shown().await;
    space.brings(Answers::default()).await;
    assert_eq!(space.rig.works(&space.id, &space.served()).await, None);
    for minutes in [1, 61] {
        space.after(minutes).await;
        assert_eq!(all().await, before);
        assert_eq!(space.stands().await["cut"], Value::Null);
    }
}

/// Not a test of this build: it writes the directory above with the binary of the released 0.77.0. It runs only when it is asked for by name,
/// with the binary and a place where nothing is yet in its environment; `server/testdata/way-lost-0.77.0/README.md` has the command.
#[tokio::test]
#[ignore = "writes a fixture with a released server's binary"]
async fn write_what_0_77_0_leaves() {
    use std::io::{Read, Write};
    let (Ok(binary), Ok(out)) = (
        std::env::var("BRIGADE_RELEASED_SERVER"),
        std::env::var("BRIGADE_WAY_LOST_OUT"),
    ) else {
        return;
    };
    let out = std::path::PathBuf::from(out);
    assert!(!out.exists(), "{} is there already", out.display());
    let space = Space::new("way-lost-writer").await;
    space.looks().await;
    let (data, team) = (Scratch::new("way-lost-data"), space.team().to_owned());
    copied(&space.rig.data, &data);
    let address = data.join("address");
    let mut server = std::process::Command::new(binary)
        .args(["--log", "file", "--listen", "127.0.0.1:0", "--data"])
        .arg(&*data)
        .arg("--address-file")
        .arg(&address)
        .spawn()
        .unwrap();
    let begun = std::time::Instant::now();
    while !address.exists() {
        assert!(begun.elapsed() < Duration::from_secs(60) && server.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(50));
    }
    // One change, so that it writes its own snapshot when it stops.
    let at = std::fs::read_to_string(&address).unwrap();
    let at = at.trim().trim_start_matches("http://").to_owned();
    let asks = json!({"team_name": "another", "human_label": "kim"}).to_string();
    let mut to = std::net::TcpStream::connect(&at).unwrap();
    write!(to, "POST /v1/team/create HTTP/1.1\r\nhost: {at}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{asks}", asks.len()).unwrap();
    let mut said = String::new();
    to.read_to_string(&mut said).unwrap();
    assert!(said.starts_with("HTTP/1.1 200"), "{said}");
    let stops = std::process::Command::new("kill")
        .arg(server.id().to_string())
        .status();
    assert!(stops.unwrap().success() && server.wait().unwrap().success());
    std::fs::remove_file(&address).unwrap();
    copied(&data, &out.join("data"));
    std::fs::write(out.join("team"), format!("{team}\n")).unwrap();
}

/// The one file of QUAY-4 that a test speaks of is `tunnel.png`, whose id there is 1.
impl Space {
    /// A space that is here on a server that keeps files, for a team that has them on and whose owner had them come.
    async fn with_files(name: &str) -> Self {
        let mut space = Self::new(name).await;
        space.has_files_come().await;
        space
    }

    async fn has_files_come(&mut self) {
        let space = self;
        space.with.store = Some(store_of(&space.rig, 10_000_000));
        let act = Act::Trial(
            space.rig.team_ref.clone(),
            FILES.name.to_owned(),
            Some(For::Everybody),
            BTreeSet::new(),
        );
        let browser = Some(DANA.to_owned());
        space.rig.engine.app(AppAsk::Act { browser, act }).await.unwrap();
        space.at.with(|there| {
            there.files = [
                ("content 1", picture(2_048 - 24)),
                ("content 6", vec![b'7'; 5_120]),
            ]
            .map(|(name, bytes)| (name.to_owned(), bytes))
            .into();
        });
        space
            .owner(|browser, team, tool, id| {
                ConnectionAsk::Files(browser, team, tool, id, FilesSay::Come(true))
            })
            .await;
        space.after(61).await;
    }

    fn has(&self, id: &str) -> bool {
        let store = self.with.store.as_ref().unwrap();
        store.give(self.team(), id, false).is_ok()
    }

    /// The id here of the file that has that id there, and whether it is on its work item.
    async fn file(&self, there: &str) -> Option<String> {
        let item = self.item(4).await;
        let mut files = item["files"].as_array().into_iter().flatten();
        let file = files.find(|file| file["there"] == there)?;
        Some(file["id"].as_str().unwrap().to_owned())
    }

    /// Somebody writes a comment that only some may read, and it names that file.
    fn names_for_some(&self, name: &str, how: Value) {
        self.at.edit(0, "QUAY-4", |fields| {
            let comment = &mut fields["comment"];
            let who = comment["comments"][0]["author"].clone();
            let picture = json!({"type": "media", "attrs": {"id": "0f", "alt": name}});
            let mut note = json!({"id": "499", "author": who, "body": {"type": "doc", "content": [picture]},
                "created": "2026-12-28T09:00:00.000+0100", "updated": "2026-12-28T09:00:00.000+0100"});
            for (key, value) in how.as_object().unwrap() {
                note[key] = value.clone();
            }
            comment["comments"].as_array_mut().unwrap().push(note);
            comment["total"] = json!(comment["total"].as_u64().unwrap() + 1);
        });
    }
}

/// The files of a person with an active account come, and nobody is told the name of one that stays.
#[tokio::test]
async fn files_come_from_a_space_and_what_only_some_may_read_stays() {
    let space = Space::with_files("files").await;
    let item = space.item(4).await;
    assert_eq!(names(&item), ["tunnel.png", "Timetable [spring].pdf"]);
    let file = &item["files"][0];
    assert_eq!(
        (&file["size"], &file["wide"]),
        (&json!(2_048), &json!(600)),
        "{file}"
    );
    assert!(file["by"].as_str().unwrap().starts_with("Kim Ortiz"), "{file}");
    assert!(!item.to_string().contains("MARK"), "{item}");
    assert!(!space.stands().await.to_string().contains("MARK"));
    let (asked, cursor) = (space.at.count("attachment"), space.cursor().await);
    assert_eq!(asked, 2, "no other file is asked for");
    space.after(61).await;
    assert_eq!(
        (space.at.count("attachment"), space.cursor().await),
        (asked, cursor)
    );
}

/// Somebody writes by hand that a file is gone in Jira, which is there still: it comes again with the next look, as another file. Where they
/// removed it first, it does not, as nothing does that somebody removed here.
#[tokio::test]
async fn a_file_that_somebody_says_is_gone_by_hand_comes_again() {
    let mut space = Space::with_files("files-forged").await;
    let item = space.item(4).await["id"].as_str().unwrap().to_owned();
    let mut seq = 900;
    for (is_removed_first, comes_again) in [(false, true), (true, false)] {
        let id = space.file("1").await.unwrap();
        let mut says = vec![json!({"id": id, "gone": true, "for_good": true})];
        if is_removed_first {
            says.insert(0, json!({"id": id, "gone": true}));
        }
        for file in says {
            // Behind what the server wrote meanwhile.
            seq += 10;
            let at = now().rfc3339();
            let content = json!({"v": 1, "item": item, "seq": seq, "at": at, "by": "sam", "files": [file], "theirs": {"tool": "jira"}});
            let path = format!("items/{item}/{seq:09}-1767225600000-{seq:08x}.json");
            let file = brigade_board::write::File {
                path,
                bytes: content.to_string().into_bytes(),
            };
            space.rig.pushes(|_, _| file).await;
        }
        assert!(space.file("1").await.is_none());
        space.after(61).await;
        let again = space.file("1").await;
        assert_eq!(again.is_some(), comes_again, "removed first: {is_removed_first}");
        assert_ne!(again, Some(id));
    }
}

/// Whether it was deleted there or only some may see it now looks the same from here, so neither can be put back. It comes anew, as another
/// file, once it is there for everybody.
#[tokio::test]
async fn what_is_gone_in_jira_is_deleted_here_at_once_and_can_come_anew() {
    for (nth, how) in [
        json!({"visibility": {"type": "role", "value": "Administrators", "identifier": "10002"}}),
        json!({"jsdPublic": false}),
    ]
    .into_iter()
    .enumerate()
    {
        let space = Space::with_files(&format!("files-for-some-{nth}")).await;
        let first = space.file("1").await.unwrap();
        assert!(space.has(&first));
        space.names_for_some("tunnel.png", how);
        space.after(1).await;
        let item = space.item(4).await;
        assert_eq!(names(&item), ["Timetable [spring].pdf"]);
        assert!(!space.has(&first), "its bytes went at once");
        let history = item["history"].to_string();
        assert!(!history.contains("tunnel.png"), "{history}");
        assert!(
            history.contains("deleted a file, or let only some read it"),
            "{history}"
        );

        // Nobody puts it back.
        let act = json!({"do": "files", "id": item["id"], "back": [first]});
        let browser = Some(DANA.to_owned());
        let id = "6f1d2c3b-4a59-4687-9786-aaaaaaaaaaaa";
        let act = (serde_json::from_value(act).unwrap(), None);
        let team = (space.team(), id);
        assert!(
            space
                .rig
                .folds
                .act(&space.rig.engine, browser, team, act)
                .await
                .is_err()
        );
        space.after(61).await;
        assert_eq!(names(&space.item(4).await), ["Timetable [spring].pdf"]);

        space.at.edit(0, "QUAY-4", |fields| {
            let notes = fields["comment"]["comments"].as_array_mut().unwrap();
            notes.retain(|note| note["id"] != "499");
            fields["comment"]["total"] = json!(10);
        });
        space.after(1).await;
        let second = space.file("1").await.unwrap();
        assert_ne!(first, second);
        assert!(space.has(&second) && !space.has(&first));
        // And again.
        space.at.edit(0, "QUAY-4", |fields| {
            fields["attachment"]
                .as_array_mut()
                .unwrap()
                .retain(|file| file["id"] != "1");
        });
        space.after(1).await;
        assert!(space.file("1").await.is_none() && !space.has(&second));
    }
}

/// One that somebody here had removed goes for good as well once it is gone there, and does not come again.
#[tokio::test]
async fn what_was_removed_here_goes_for_good_too_and_does_not_come_again() {
    let space = Space::with_files("files-removed").await;
    let id = space.file("1").await.unwrap();
    let item = space.item(4).await["id"].clone();
    space
        .acts(json!({"do": "files", "id": item, "remove": [id]}))
        .await;
    space.after(1).await;
    assert!(space.has(&id), "somebody can put it back");
    let mut had = Value::Null;
    space.at.edit(0, "QUAY-4", |fields| {
        had = fields["attachment"][0].clone();
        fields["attachment"].as_array_mut().unwrap().remove(0);
    });
    space.after(1).await;
    assert!(!space.has(&id));
    space.at.edit(0, "QUAY-4", |fields| {
        fields["attachment"].as_array_mut().unwrap().insert(0, had);
    });
    space.after(1).await;
    assert!(space.file("1").await.is_none());
}

/// A file whose writer's account was closed since it came stays here, and one that had not come by then stays there.
#[tokio::test]
async fn an_account_that_is_closed_between_two_looks_takes_nothing_away() {
    let space = Space::with_files("files-closed").await;
    let hung = |space: &Space| {
        let trello = Arc::clone(&space.with.trello);
        let board = space.id.clone();
        let engine = space.with.clone();
        async move {
            let all = engine.here().await.unwrap();
            let work = all.into_iter().find(|work| work.board == board).unwrap();
            crate::tool::There::attachments(&*trello, &work, "1004104")
                .await
                .unwrap()
                .0
        }
    };
    let ids = |hung: &brigade_connect::trello::Hung| -> Vec<String> {
        hung.all.iter().map(|one| one.id.clone()).collect()
    };
    let before = hung(&space).await;
    assert_eq!(
        (ids(&before), before.told.len()),
        (vec!["1".to_owned(), "6".to_owned()], 4)
    );
    assert!(before.is_open && before.board == space.id);
    space.at.edit(0, "QUAY-4", |fields| {
        let mut all = fields["attachment"].as_array().unwrap().clone();
        for file in &mut all {
            if file["author"]["accountId"] == "account-kim" {
                file["author"]["active"] = json!(false);
            }
        }
        let mut new = all[0].clone();
        new["id"] = json!("70");
        new["filename"] = json!("new.png");
        all.push(new);
        fields["attachment"] = json!(all);
    });
    let after = hung(&space).await;
    assert_eq!(ids(&after), ["6"]);
    assert!(after.told.contains(&("1".to_owned(), NotHere::NoActivePerson)));
    assert!(after.told.contains(&("2".to_owned(), NotHere::ForSome)));
    space.after(1).await;
    assert_eq!(
        names(&space.item(4).await),
        ["tunnel.png", "Timetable [spring].pdf"]
    );
    assert_eq!(space.at.count("content/70"), 0);
}

/// An answer that names another address in place of the bytes is no file: nobody asks there, and nothing is here.
#[tokio::test]
async fn an_answer_that_sends_on_is_not_followed() {
    let space = Space::with_files("files-sent-on").await;
    let to = format!("{}/elsewhere", space.at.stand_in.url);
    space.at.with(|there| there.sends_on = Some(to));
    space.at.edit(0, "QUAY-4", |fields| {
        let mut new = fields["attachment"][0].clone();
        new["id"] = json!("70");
        new["filename"] = json!("new.png");
        fields["attachment"].as_array_mut().unwrap().push(new);
    });
    space.after(1).await;
    assert_eq!(space.at.count("content/70"), 1);
    assert_eq!(space.at.count("elsewhere"), 0);
    assert!(space.file("70").await.is_none());
}

/// One that is less than a minute old waits, because the comment that says for whom it is comes after it.
#[tokio::test]
async fn a_file_is_judged_once_it_is_a_minute_old() {
    let space = Space::with_files("files-young").await;
    let young = crate::gateway::jira::now_there();
    space.at.edit(0, "QUAY-4", |fields| {
        let mut new = fields["attachment"][0].clone();
        new["id"] = json!("70");
        new["filename"] = json!("new.png");
        new["created"] = json!(young);
        fields["attachment"].as_array_mut().unwrap().push(new);
    });
    space.at.with(|there| {
        there.files.insert("content 70".to_owned(), picture(2_048 - 24));
    });
    space.after(1).await;
    assert!(space.file("70").await.is_none());
    assert!(!space.stands().await.to_string().contains("new.png"));
    // No time went by at Jira but what the test says: it is a minute older.
    space.at.with(|there| there.ahead = 61);
    for _ in 0..4 {
        space.after(1).await;
    }
    assert!(space.file("70").await.is_some());
}

/// A large picture has the smaller version beside it that Jira makes, and one of which there is none comes without.
#[tokio::test]
async fn a_large_picture_has_a_smaller_one_beside_it() {
    let space = Space::with_files("files-small").await;
    let (large, small) = (picture(400_000), picture(2_000));
    space.at.with(|there| {
        for id in ["70", "71"] {
            there.files.insert(format!("content {id}"), large.clone());
        }
        there.files.insert("thumbnail 70".to_owned(), small.clone());
    });
    space.at.edit(0, "QUAY-4", |fields| {
        for id in ["70", "71"] {
            let mut new = fields["attachment"][0].clone();
            (new["id"], new["filename"]) = (json!(id), json!(format!("{id}.png")));
            new["size"] = json!(large.len());
            fields["attachment"].as_array_mut().unwrap().push(new);
        }
    });
    space.after(1).await;
    let (with, without) = (space.file("70").await.unwrap(), space.file("71").await.unwrap());
    let store = space.with.store.as_ref().unwrap();
    assert_eq!(
        store.give(space.team(), &with, true).unwrap().size,
        small.len() as u64
    );
    assert!(store.give(space.team(), &without, true).is_err());
}

/// Work that only some may read there now, or that is not there any more, takes its files with it from here. Its texts stay.
#[tokio::test]
async fn the_files_of_work_that_is_hidden_or_deleted_go_for_good() {
    for how in ["hidden", "deleted", "moved"] {
        let space = Space::with_files(&format!("files-{how}")).await;
        let (one, other) = (space.file("1").await.unwrap(), space.file("6").await.unwrap());
        let text = space.item(4).await["description"].clone();
        match how {
            "hidden" => space.at.edit(0, "QUAY-4", |fields| {
                fields["security"] = json!({"id": "1", "name": "Secret"});
            }),
            "deleted" => space.at.deletes(0, "QUAY-4"),
            _ => space.at.moves_away(0, "QUAY-4", (1, "PIER-90")),
        }
        space.after(1).await;
        space.after(61).await;
        let stays = how == "moved";
        let item = space.item(4).await;
        assert_eq!(item["description"], text, "{how}");
        for id in [one, other] {
            assert_eq!(space.has(&id), stays, "{how}");
        }
        assert_eq!(names(&item).len(), if stays { 2 } else { 0 }, "{how}: {item}");
        // Its text has the name still.
        assert_eq!(item["history"].to_string().contains("tunnel.png"), stays, "{how}");
        let cursor = space.cursor().await;
        space.after(61).await;
        assert_eq!(space.cursor().await, cursor, "{how}");
    }
}

/// What was read and then lost, because a question after it was not answered, is read again: nobody waits a day for it.
#[tokio::test]
async fn a_first_look_that_is_lost_is_had_again() {
    let mut space = Space::with_files("files-lost").await;
    let first = space.file("1").await.unwrap();
    // The server is started again.
    space.with.trello = Arc::new(Jira::new(setting(&space.at)));
    space.follower = Arc::default();
    space.at.deletes(0, "QUAY-5");
    space.at.with(|there| there.down_for = Some("1004105"));
    space.looks().await;
    assert!(!space.stands().await["held"].is_null());
    space.at.with(|there| there.down_for = None);
    space.names_for_some("tunnel.png", json!({"jsdPublic": false}));
    space.after(3).await;
    space.after(3).await;
    assert!(space.file("1").await.is_none() && !space.has(&first));
}

/// While nobody can say which files hang on a work item, it says how many more there are, and none goes.
#[tokio::test]
async fn work_whose_files_are_not_known_now_keeps_those_that_are_here() {
    let space = Space::with_files("files-unknown").await;
    let before = space.item(4).await["elsewhere"]["files"].clone();
    space.at.with(|there| there.ahead = 1);
    space.at.edit(0, "QUAY-4", |fields| {
        // One that Jira does not have in the older form.
        let notes = fields["comment"]["comments"].as_array_mut().unwrap();
        let mut note = notes[0].clone();
        note["id"] = json!("498");
        note["jsdPublic"] = json!(false);
        note["unread"] = json!(true);
        notes.push(note);
        fields["comment"]["total"] = json!(fields["comment"]["total"].as_u64().unwrap() + 1);
    });
    space.after(1).await;
    let item = space.item(4).await;
    assert_eq!(names(&item), ["tunnel.png", "Timetable [spring].pdf"]);
    assert_eq!(item["elsewhere"]["files"], before);
}

/// One of which a look said while its bytes came that only some may see it now, or that it is gone, is put nowhere.
#[tokio::test]
async fn a_file_that_is_closed_while_it_is_fetched_does_not_come() {
    let space = Space::with_files("files-closed-on-the-way").await;
    space.at.with(|there| {
        there.files.insert("content 70".to_owned(), picture(2_048 - 24));
    });
    let all = space.with.here().await.unwrap();
    let work = all.into_iter().find(|work| work.board == space.id).unwrap();
    let (hung, _) = crate::tool::There::attachments(&*space.with.trello, &work, "1004104")
        .await
        .unwrap();
    let one = Attached {
        id: "70".to_owned(),
        name: "new.png".to_owned(),
        ..hung.all[0].clone()
    };
    let (store, when) = (space.with.store.as_ref().unwrap(), (one.at, 1_000_000));
    let brought = space
        .follower
        .brings(&space.with, &work, store, ("1004104", &one), when);
    assert!(matches!(brought.await, Ok(One::Other)));
    assert_eq!(space.at.count("content/70"), 1);
    assert!(space.file("70").await.is_none());
}
