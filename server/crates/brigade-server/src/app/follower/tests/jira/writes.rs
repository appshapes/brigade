//! What is done here goes to Jira: a comment, and one step for a move, an end and an opening again.

use brigade_core::connections::EndsGoTo;

use super::*;

mod makes;

const NO_FORM: Value = Value::Null;

impl Space {
    /// The same, where the owner has let changes go there: what ends here as done is "Shipped" there, and what is dropped is "Not going to
    /// happen".
    async fn writes(name: &str) -> Self {
        let space = Self::new(name).await;
        space.looks().await;
        // What the server may do stands in its pass, and the next one says so.
        space.at.with(|there| there.writes = true);
        space.after(61).await;
        // The app asks this right before it takes an owner's yes.
        assert_eq!(space.with.trello.bars(&space.id).await, Ok(None));
        space.ends_go_to(Some("10105")).await;
        space
    }

    async fn ends_go_to(&self, dropped: Option<&str>) {
        let ends = EndsGoTo {
            done: "10104".to_owned(),
            dropped: dropped.map(str::to_owned),
            new_as: Some("10001".to_owned()),
        };
        self.owner(|browser, team, tool, space| ConnectionAsk::WriteBackTo(browser, team, tool, space, ends))
            .await;
    }

    /// Somebody writes a title and a text here over those that it has, and settles each of them where others stand beside it.
    async fn says(&self, number: i64, title: &str, text: &str) {
        let item = self.item(number).await;
        let over = |name: &str, is: &str| {
            let mut new = json!({"was": item[name].as_str().unwrap_or_default(), "is": is});
            if let Some(beside) = item[format!("{name}_beside")].as_array() {
                let all = beside.iter().map(|one| &one["version"]);
                new["settles"] = all.chain([&item[format!("{name}_version")]]).cloned().collect();
            }
            new
        };
        let (title, text) = (over("title", title), over("description", text));
        self.does(number, json!({"do": "edit", "title": title, "description": text}))
            .await;
    }

    async fn does(&self, number: i64, mut act: Value) {
        act["id"] = self.item(number).await["id"].clone();
        self.acts(act).await;
    }

    /// Somebody gives it to whoever has this name, or to nobody.
    async fn gives(&self, number: i64, name: Option<&str>) {
        let people = self.asks(Question::Board).await["people"].clone();
        let mut all = people.as_array().unwrap().iter();
        let to = name.map(|name| {
            let its = all.find(|one| one["name"] == name);
            its.unwrap_or_else(|| panic!("{people}"))["id"].clone()
        });
        let to = to.map(|id| json!({"person_id": id}));
        self.does(number, json!({"do": "assign", "to": to})).await;
    }

    /// The numbers of a list here, in their order.
    async fn order(&self, list: &str) -> Vec<i64> {
        let (key, board) = (self.key_of(list).await, self.asks(Question::Board).await);
        let all = board["items"].as_array().unwrap().iter();
        let its = all.filter(|item| item["list"] == key && item["state"] == "open");
        let its = its.map(|item| (item["place"].as_str(), item["number"].as_i64().unwrap()));
        let its: std::collections::BTreeSet<_> = its.collect();
        its.into_iter().map(|(_, number)| number).collect()
    }

    /// Somebody moves a work item here to the list that has this name.
    async fn moves(&self, number: i64, list: &str) {
        let key = self.key_of(list).await;
        self.does(number, json!({"do": "move", "list": key})).await;
    }

    /// The same, to an end of it.
    async fn puts(&self, number: i64, list: &str, end: &str) {
        let key = self.key_of(list).await;
        self.does(number, json!({"do": "move", "list": key, "place": end}))
            .await;
    }

    async fn key_of(&self, list: &str) -> Value {
        let board = self.asks(Question::Board).await;
        let mut lists = board["lists"].as_array().unwrap().iter();
        lists.find(|one| one["name"] == list).unwrap()["key"].clone()
    }

    /// What Jira was told, each without its comment's text.
    fn told(&self) -> Vec<String> {
        let asked = self.at.stand_in.asked();
        let told = asked.iter().filter_map(|one| {
            let of = one.named();
            if of.ends_with("/rest/api/3/issue") {
                return Some("makes one".to_owned());
            }
            let path = of.split_once("/issue/")?.1.to_owned();
            if path == "rank" {
                return Some(format!("{} rank", one.json()["issues"][0].as_str()?));
            }
            if of.starts_with("PUT") {
                let (_, fields) = one.json().as_object()?.clone().into_iter().next()?;
                let fields = fields.as_object()?.clone();
                return Some(format!(
                    "{path} {}",
                    fields.keys().cloned().collect::<Vec<_>>().join(" ")
                ));
            }
            let (issue, what) = path.split_once('/').filter(|_| of.starts_with("POST"))?;
            let step = one.json()["transition"]["id"].as_str().map(str::to_owned);
            Some(format!("{issue} {}", step.unwrap_or_else(|| what.to_owned())))
        });
        told.collect()
    }

    /// It looks, and while this step is at Jira and has no answer yet, something is done here.
    async fn looks_while<D>(&self, step: &str, does: impl Future<Output = D>) {
        let holds = |is| self.at.with(|there| there.holds = is);
        let had = self.told().len();
        holds(true);
        let does = async {
            until(|| self.told().len() > had).await;
            assert_eq!(self.told().last().unwrap(), step);
            does.await;
            holds(false);
        };
        tokio::join!(self.looks(), does);
    }

    /// The title and the text that it has here, each with those that stand beside it.
    async fn texts(&self, number: i64) -> [String; 4] {
        let item = self.item(number).await;
        ["title", "title_beside", "description", "description_beside"].map(|name| match &item[name] {
            Value::Array(beside) => beside
                .iter()
                .map(|one| one["text"].as_str().unwrap().to_owned())
                .collect(),
            one => one.as_str().unwrap_or_default().to_owned(),
        })
    }

    async fn stays(&self) -> Value {
        self.stands().await["stays"].clone()
    }

    fn status(&self, key: &str) -> String {
        self.at.fields(0, key)["status"]["name"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

/// A text as Jira has it.
fn of(text: &str) -> Value {
    let text = json!([{"type": "text", "text": text}]);
    json!({"type": "doc", "version": 1, "content": [{"type": "paragraph", "content": text}]})
}

/// Of an issue that only some may read Brigade asks for no text, and it writes nothing there either, also what was said here before it knew.
#[tokio::test]
async fn nothing_goes_to_what_only_some_may_read() {
    let space = Space::writes("writes-to-some").await;
    let says =
        async |number: i64, text: &str| space.does(number, json!({"do": "comment", "text": text})).await;
    says(4, "The gate sticks.").await;
    space.at.edit(0, "QUAY-4", |fields| {
        fields["security"] = json!({"id": "7", "name": "Some"});
    });
    space.looks().await;
    says(4, "It sticks still.").await;
    says(5, "This one is for everybody.").await;
    for minutes in [1, 61] {
        space.after(minutes).await;
    }
    assert_eq!(space.told(), ["1004105 comment"]);
}

/// A comment, a move, an end and an opening again that are made here are at Jira, each once, and nothing else is told there. Work that is
/// opened again stands in the list for finished work until somebody moves it, as it does there. Afterwards a look writes nothing.
#[tokio::test]
async fn what_is_done_here_is_done_there_once() {
    let space = Space::writes("writes").await;
    let opens = |steps: &[(&str, &str, Value)]| space.at.opens(0, "QUAY-4", steps);
    opens(&[("21", "10103", NO_FORM), ("31", "10104", NO_FORM)]);
    space.moves(4, "In review").await;
    let text = "**Ready** to look at:\n- the door\n\nAsk @kim.";
    space.does(4, json!({"do": "comment", "text": text})).await;
    space.looks().await;
    assert_eq!(space.told(), ["1004104 21", "1004104 rank", "1004104 comment"]);
    assert_eq!(space.status("QUAY-4"), "In review");

    space.does(4, json!({"do": "state", "is": "done"})).await;
    space.looks().await;
    assert_eq!(space.status("QUAY-4"), "Shipped");
    opens(&[("41", "10103", NO_FORM)]);
    space.does(4, json!({"do": "state", "is": "open"})).await;
    space.looks().await;
    assert_eq!(space.status("QUAY-4"), "Shipped");
    space.moves(4, "In review").await;
    space.looks().await;
    assert_eq!(space.status("QUAY-4"), "In review");
    let told = [
        "1004104 21",
        "1004104 rank",
        "1004104 comment",
        "1004104 31",
        "1004104 41",
    ];
    assert_eq!(space.told(), told);

    let item = space.item(4).await;
    let is = (&item["state"], &item["list"], &item["elsewhere"]["list"]);
    assert_eq!(
        is,
        (&json!("open"), &json!("in-review"), &json!("In review")),
        "{item}"
    );
    let ours = { item["comments"].as_array().unwrap().iter() }.filter(|one| one["text"] == text);
    assert_eq!(ours.count(), 1, "{item}");
    let (before, stays) = (space.cursor().await, space.stays().await);
    assert_eq!(stays, Value::Null);
    for minutes in [1, 5, 61] {
        space.after(minutes).await;
    }
    assert_eq!((space.cursor().await, space.told().len()), (before, 5));
}

/// A title and a text that are written here are at Jira in Jira's form, each once, and what stands there by then is no news here. A text of
/// which something did not come is not written over: it stays here, and the page says so.
#[tokio::test]
async fn a_title_and_a_text_go_there() {
    let space = Space::writes("writes-texts").await;
    let text = "## Rail\n\nUse **red**:\n\n- the left\n- the right\n\n`rail 7`";
    for number in [4, 5] {
        space.says(number, "Paint the rail", text).await;
    }
    space.looks().await;
    assert_eq!(space.told(), ["1004104 summary", "1004105 description summary"]);
    let there = space.at.fields(0, "QUAY-5");
    assert_eq!(there["summary"], "Paint the rail");
    assert_eq!(there["description"]["content"][0]["type"], "heading");
    let (before, item, stays) = (space.cursor().await, space.item(5).await, space.stays().await);
    assert_eq!(
        (&item["title"], &item["description"]),
        (&json!("Paint the rail"), &json!(text)),
        "{item}"
    );
    assert_eq!(stays, json!([{"number": 4, "why": "not_whole", "field": "text"}]));
    for minutes in [1, 5, 61] {
        space.after(minutes).await;
    }
    assert_eq!((space.cursor().await, space.told().len()), (before, 2));
}

/// Whoever is given work here has it at Jira, also somebody who had none there that was read with it, and the tags go that are labels of that
/// space already: none is made, and the tag of its type is none. It is said of somebody whom Jira lets have no work, and the tags go all the
/// same. Then somebody there gives it to another.
#[tokio::test]
async fn who_has_it_and_its_tags_go_there() {
    let space = Space::writes("writes-who").await;

    space.at.with(|there| there.lets_not = Some("account-kim"));
    space.at.edit(0, "QUAY-4", |fields| {
        fields["labels"] = json!(["harbour", "paper", "task"])
    });
    space.after(61).await;

    let tags = space.item(13).await["tags"].clone();
    assert_eq!(tags, json!(["Task"]));
    space
        .does(
            13,
            json!({"do": "tag", "add": ["Harbour", "of ours alone"], "remove": ["Task"]}),
        )
        .await;
    space.gives(13, Some("Mira Lund (Jira 2)")).await;
    space.looks().await;
    assert_eq!(space.told(), ["1004113 assignee", "1004113 labels"]);
    let has = || {
        let there = space.at.fields(0, "QUAY-13");
        (there["assignee"]["accountId"].clone(), there["labels"].clone())
    };
    assert_eq!(has(), (json!("account-mira-2"), json!(["harbour"])));
    let before = space.cursor().await;
    for minutes in [1, 61] {
        space.after(minutes).await;
    }
    assert_eq!((space.cursor().await, space.told().len()), (before, 2));

    space
        .does(13, json!({"do": "tag", "add": [], "remove": ["Harbour"]}))
        .await;
    space.gives(13, Some("Kim Ortiz")).await;
    space.looks().await;
    assert_eq!(has(), (json!("account-mira-2"), json!([])));
    assert_eq!(
        space.stays().await,
        json!([{"number": 13, "why": "refused", "field": "person"}])
    );
    space.gives(13, None).await;
    space.looks().await;
    assert_eq!((has().0, space.stays().await), (Value::Null, Value::Null));

    space.gives(13, Some("Mira Lund (Jira 2)")).await;
    space.looks().await;
    space.at.edit(
        0,
        "QUAY-13",
        |fields| {
            fields["assignee"] =
                json!({"accountId": "account-kim", "accountType": "atlassian", "displayName": "Kim Ortiz"})
        },
    );
    let told = space.told().len();
    for minutes in [1, 61] {
        space.after(minutes).await;
    }
    assert_eq!(space.item(13).await["assignee"], "Kim Ortiz");
    assert_eq!(space.told().len(), told);
}

/// Where a work item is put in its list here, its issue stands there, also in a list that it is moved to with it. Where Jira did not take the
/// move, it is given no place.
#[tokio::test]
async fn a_place_goes_there() {
    let space = Space::writes("writes-places").await;
    let to_do = space.at.fields(0, "QUAY-5")["status"].clone();
    for key in ["QUAY-13", "QUAY-15"] {
        space.at.edit(0, key, |fields| fields["status"] = to_do.clone());
    }
    space.after(1).await;
    let there = || {
        let mut all =
            [4, 5, 12, 13, 15].map(|number| (space.at.fields(0, &format!("QUAY-{number}")), number));
        all.sort_by_key(|(fields, _)| fields["customfield_10019"].as_str().unwrap().to_owned());
        let in_it = { all.into_iter() }.filter(|(fields, _)| fields["status"] == to_do);
        in_it.map(|(_, number)| number).collect::<Vec<i64>>()
    };
    assert_eq!(
        (there(), space.order("To do").await),
        (vec![15, 13, 5], vec![15, 13, 5])
    );
    space.puts(5, "To do", "top").await;
    space.looks().await;
    assert_eq!(
        (space.told(), there()),
        (vec!["1004105 rank".to_owned()], vec![5, 15, 13])
    );
    space.puts(15, "To do", "bottom").await;
    space.looks().await;
    let is = vec![5, 13, 15];
    assert_eq!((there(), space.order("To do").await), (is.clone(), is.clone()));
    let before = space.cursor().await;
    for minutes in [1, 61] {
        space.after(minutes).await;
    }
    assert_eq!((space.cursor().await, space.told().len()), (before, 2));
    assert_eq!(space.order("To do").await, is);

    for key in ["QUAY-4", "QUAY-12"] {
        space
            .at
            .opens(0, key, &[("11", to_do["id"].as_str().unwrap(), NO_FORM)]);
    }
    space.puts(4, "To do", "top").await;
    space.looks().await;
    assert_eq!(space.told()[2..], ["1004104 11", "1004104 rank"]);
    let is = vec![4, 5, 13, 15];
    assert_eq!((there(), space.order("To do").await), (is.clone(), is.clone()));

    space
        .at
        .with(|there| there.refuses = vec![Said::json(400, &json!({"errorMessages": ["Not today."]}))]);
    space.puts(12, "To do", "top").await;
    space.looks().await;
    assert_eq!(space.told()[4..], ["1004112 11"]);
    assert_eq!(there(), is);
    space.after(61).await;
    space.after(1).await;
    assert_eq!(space.told()[5..], ["1004112 11", "1004112 rank"]);
    let is = vec![12, 4, 5, 13, 15];
    assert_eq!((there(), space.order("To do").await), (is.clone(), is));

    // A place that Jira did not take after the move is still to go, and is said until it has.
    space
        .at
        .opens(0, "QUAY-6", &[("11", to_do["id"].as_str().unwrap(), NO_FORM)]);
    space.puts(6, "To do", "top").await;
    let refuses = async {
        space.at.with(|there| {
            there.refuses = vec![Said::json(400, &json!({"errorMessages": ["Not today."]}))];
        });
    };
    space.looks_while("1004106 11", refuses).await;
    assert_eq!(space.told()[7..], ["1004106 11", "1004106 rank"]);
    assert_eq!(space.stays().await[0]["number"], 6);
    assert_eq!(space.order("To do").await[0], 6);
    space.after(61).await;
    space.after(1).await;
    assert_eq!(space.told()[9..], ["1004106 rank"]);
    assert_eq!(
        (space.order("To do").await[0], space.stays().await),
        (6, Value::Null)
    );
    let rank = |key: &str| {
        let fields = space.at.fields(0, key);
        fields["customfield_10019"].as_str().unwrap().to_owned()
    };
    assert!(rank("QUAY-6") < rank("QUAY-12"));
    space.after(61).await;
    assert_eq!(space.told().len(), 10);
}

/// Somebody of the team of whom nobody knows who they are at Jira: that is said, and nobody is taken off there.
#[tokio::test]
async fn work_of_somebody_whom_jira_does_not_know_stays_with_whoever_has_it_there() {
    let space = Space::writes("writes-nobody").await;
    let people = space.asks(Question::Board).await["people"].clone();
    let mut all = people.as_array().unwrap().iter();
    let ours = all.find(|one| one["elsewhere"].as_array().is_none_or(Vec::is_empty));
    let ours = ours.unwrap()["name"].as_str().unwrap();
    space.gives(4, Some(ours)).await;
    space.looks().await;
    assert_eq!(space.told(), [""; 0]);
    assert_eq!(
        space.stays().await,
        json!([{"number": 4, "why": "nobody_there", "field": "person"}])
    );
}

/// What somebody wrote at Jira in the moment before ours was taken there stands beside ours, and so does what both sides changed since the last
/// look, of which nothing goes. What is settled here is settled there. What they had written before that, and took back themselves, does not come.
#[tokio::test]
async fn a_text_that_both_sides_changed_stands_twice_until_it_is_settled() {
    let space = Space::writes("both-texts").await;
    let stand = async || space.texts(5).await;
    let there = || {
        let fields = space.at.fields(0, "QUAY-5");
        (fields["summary"].clone(), fields["description"].clone())
    };
    let slip = json!({"description": of("A slip in the text."), "summary": "A slip"});
    let theirs = json!({"description": of("Use blue."), "summary": "The blue rail"});
    space.at.with(|there| there.writes_before = vec![slip, theirs]);
    space.says(5, "The red rail", "Use red.").await;
    space.looks().await;
    let item = space.item(5).await.to_string();
    assert!(item.contains("The blue rail") && !item.contains("slip"), "{item}");
    assert_eq!(
        stand().await,
        ["The blue rail", "The red rail", "Use blue.", "Use red."]
    );
    assert_eq!(there(), (json!("The red rail"), of("Use red.")));
    space.says(5, "The rail", "Use both.").await;
    space.looks().await;
    assert_eq!(stand().await, ["The rail", "", "Use both.", ""]);
    assert_eq!(
        (there(), space.told().len()),
        ((json!("The rail"), of("Use both.")), 2)
    );

    space.at.edit(0, "QUAY-5", |fields| {
        (fields["summary"], fields["description"]) = (json!("Their rail"), of("Use theirs."));
    });
    space.says(5, "Our rail", "Use ours.").await;
    for minutes in [1, 5, 61] {
        space.after(minutes).await;
    }
    let mut both = stand().await;
    both[..2].sort();
    both[2..].sort();
    assert_eq!(both, ["Our rail", "Their rail", "Use ours.", "Use theirs."]);
    assert_eq!(
        (there(), space.told().len()),
        ((json!("Their rail"), of("Use theirs.")), 2)
    );
    space.says(5, "One rail", "Use one.").await;
    space.looks().await;
    assert_eq!(stand().await, ["One rail", "", "Use one.", ""]);
    assert_eq!(
        (there(), space.told().len()),
        ((json!("One rail"), of("Use one.")), 3)
    );
}

/// What somebody wrote there in the moment before ours is found as well where the look after ours does not come, because Jira has too much of it,
/// also when the server is started again before the next one.
#[tokio::test]
async fn a_text_that_ours_took_the_place_of_is_found_by_a_later_look() {
    for name in ["texts-later", "texts-again"] {
        let mut space = Space::writes(name).await;
        let theirs = json!({"description": of("Use blue."), "summary": "The blue rail"});
        space.at.with(|there| there.writes_before = vec![theirs]);
        for number in [5, 6] {
            space.says(number, "The red rail", "Use red.").await;
        }
        let busy = || Said::json(429, &json!({})).with("Retry-After", "0");
        let is_too_much = async {
            space
                .at
                .with(|there| there.refuses = vec![busy(), busy(), busy()])
        };
        space
            .looks_while("1004105 description summary", is_too_much)
            .await;
        assert!(!space.stands().await["held"].is_null());
        assert_eq!(space.at.fields(0, "QUAY-5")["summary"], "The red rail");
        if name == "texts-again" {
            space.follower = Arc::default();
            space.with.trello = Arc::new(Jira::new(setting(&space.at)));
            space.with.disk = Arc::new(Disk::of::<Jira>(&space.rig.data, [7; 32]).unwrap());
            space.with.arrivals.knows(&space.with.disk);
        }
        let both = ["The blue rail", "The red rail", "Use blue.", "Use red."];
        for minutes in [1, 1, 61] {
            space.after(minutes).await;
            assert_eq!(space.texts(5).await, both, "{name}");
        }
        assert_eq!(space.texts(6).await, ["The red rail", "", "Use red.", ""]);
        assert_eq!(space.at.fields(0, "QUAY-6")["summary"], "The red rail");
    }
}

/// Where the files of a space come and changes go, no file goes: not one that is added here, not one that a comment shows, and one that came
/// from there is there still once it was removed here.
#[tokio::test]
async fn no_file_goes_there_where_files_come_and_changes_go() {
    let mut space = Space::writes("writes-with-files").await;
    space.has_files_come().await;
    let store = space.with.store.clone().unwrap();
    let sends = |name: &str| super::super::gives::sent_to(&store, space.team(), name, &picture(50));
    let (quay, pier) = (sends("quay.png"), sends("pier.png"));
    let came = space.file("1").await.unwrap();
    let hung = space.at.fields(0, "QUAY-4")["attachment"].clone();
    let add = json!([{"id": quay, "name": "quay.png"}]);
    space.does(4, json!({"do": "files", "add": add})).await;
    space.does(4, json!({"do": "files", "remove": [came]})).await;
    let (text, files) = (
        format!("Look:\n\n![pier.png](file:{pier})"),
        json!([{"id": pier, "name": "pier.png"}]),
    );
    space
        .does(4, json!({"do": "comment", "text": text, "files": files}))
        .await;
    for minutes in [1, 5, 61] {
        space.after(minutes).await;
    }
    assert_eq!(space.told(), ["1004104 comment"]);
    let asked = space.at.stand_in.asked();
    let mut of_files = { asked.iter().map(|one| one.named()) }.filter(|one| one.contains("attachment"));
    assert!(of_files.all(|one| one.starts_with("GET")), "a file is only read");
    assert_eq!(space.at.fields(0, "QUAY-4")["attachment"], hung);
    assert!(space.file("1").await.is_none(), "it does not come again");
}

/// Nothing goes without the yes of the board's owner, and nothing of what was done before it.
#[tokio::test]
async fn nothing_goes_without_a_yes() {
    let space = Space::new("no-yes").await;
    space.looks().await;
    space.at.with(|there| there.writes = true);
    space
        .at
        .opens(0, "QUAY-4", &[("21", "10103", NO_FORM), ("31", "10101", NO_FORM)]);
    space.moves(4, "In review").await;
    space
        .does(4, json!({"do": "comment", "text": "From before."}))
        .await;
    space.after(61).await;
    assert_eq!(space.told().len(), 0);
    space.ends_go_to(Some("10105")).await;
    space.after(61).await;
    assert_eq!(space.told().len(), 0);
    space
        .does(4, json!({"do": "comment", "text": "From after."}))
        .await;
    space.after(1).await;
    assert_eq!(space.told(), ["1004104 comment"]);
}

/// An owner takes the yes back while Jira is off for the team. What was done meanwhile never goes: not once it is on again, and not by a new
/// yes, after which what is done goes.
#[tokio::test]
async fn what_waited_while_jira_was_off_never_goes() {
    let space = Space::writes("off-and-over").await;
    space.turns(None).await;
    space
        .at
        .opens(0, "QUAY-4", &[("21", "10103", NO_FORM), ("31", "10101", NO_FORM)]);
    space.moves(4, "In review").await;
    space
        .does(4, json!({"do": "comment", "text": "While it is off."}))
        .await;
    space.after(61).await;
    space
        .owner(|browser, team, tool, space| {
            ConnectionAsk::WriteBack(browser, team, tool, space, (false, false), None)
        })
        .await;
    space.turns(Some(For::Everybody)).await;
    space.after(61).await;
    assert!(space.stands().await.get("writes").is_none());
    assert_eq!(space.told().len(), 0);
    space.ends_go_to(None).await;
    space.after(61).await;
    assert_eq!(space.told().len(), 0);
    space
        .does(4, json!({"do": "comment", "text": "From after."}))
        .await;
    space.after(1).await;
    assert_eq!(space.told(), ["1004104 comment"]);
}

/// A step that Jira refuses stays here, with the step and Jira's own words. It is tried again once somebody changes the issue there, and when
/// all of the space is asked for.
#[tokio::test]
async fn a_step_that_jira_refuses_stays_here_with_its_words() {
    let space = Space::writes("refuses").await;
    space.at.opens(0, "QUAY-4", &[("21", "10103", NO_FORM)]);
    let refuses = || {
        let says = json!({"errorMessages": ["Somebody has to have\nit first."], "errors": {}});
        space.at.with(|there| there.refuses.push(Said::json(400, &says)));
    };
    refuses();
    space.moves(4, "In review").await;
    space
        .does(4, json!({"do": "comment", "text": "It is ready."}))
        .await;
    space.looks().await;
    let stays = json!([{"number": 4, "why": "refused", "field": "list", "from": "Under way", "to": "In review",
        "says": "Somebody has to have it first."}]);
    assert_eq!(space.stays().await, stays);
    assert_eq!(space.told(), ["1004104 21", "1004104 comment"]);
    assert_eq!(space.item(4).await["list"], "in-review");
    for _ in 0..3 {
        space.after(1).await;
    }
    assert_eq!((space.told().len(), space.stays().await), (2, stays.clone()));

    refuses();
    space
        .at
        .edit(0, "QUAY-4", |fields| fields["duedate"] = json!("2027-03-01"));
    // One look sees it, and the next one tries.
    space.after(1).await;
    space.after(1).await;
    assert_eq!((space.told().len(), space.stays().await), (3, stays));
    space.after(61).await;
    space.after(1).await;
    assert_eq!(space.told()[3..], ["1004104 21", "1004104 rank"]);
    assert_eq!(
        (space.status("QUAY-4").as_str(), space.stays().await),
        ("In review", Value::Null)
    );

    refuses();
    space
        .does(4, json!({"do": "comment", "text": "Look at it."}))
        .await;
    space.looks().await;
    let stays = json!([{"number": 4, "why": "refused", "says": "Somebody has to have it first."}]);
    assert_eq!(space.stays().await, stays);
}

/// Jira did what it was told and no answer came: what is there by now is looked for first, and nothing goes twice.
#[tokio::test]
async fn what_was_done_without_an_answer_goes_once() {
    let space = Space::writes("loses").await;
    space.at.opens(0, "QUAY-4", &[("21", "10103", NO_FORM)]);
    let text = "Ready:\n\n\n  one  \ttab\r\ntwo\n\n";
    space.does(4, json!({"do": "comment", "text": text})).await;
    space.at.with(|there| there.loses = 1);
    space.looks().await;
    for _ in 0..3 {
        space.after(5).await;
    }
    assert_eq!(space.told(), ["1004104 comment"]);
    space.at.with(|there| there.loses = 1);
    space.moves(4, "In review").await;
    space.looks().await;
    for _ in 0..3 {
        space.after(5).await;
    }
    assert_eq!(space.told(), ["1004104 comment", "1004104 21"]);
    let item = space.item(4).await;
    let ours = { item["comments"].as_array().unwrap().iter() }.filter(|one| one["theirs"].is_null());
    assert_eq!((ours.count(), space.stays().await), (1, Value::Null), "{item}");
}

/// Jira does not say who moved an issue. What somebody does here while the step before is on its way is not undone by that step, and goes next.
#[tokio::test]
async fn what_is_done_here_while_a_step_is_on_its_way_stands() {
    let space = Space::writes("meanwhile").await;
    let all = [
        ("11", "10102", NO_FORM),
        ("21", "10103", NO_FORM),
        ("31", "10104", NO_FORM),
    ];
    space.at.opens(0, "QUAY-5", &all);
    let is = async || {
        let item = space.item(5).await;
        (
            item["state"].clone(),
            item["list"].clone(),
            space.status("QUAY-5"),
        )
    };
    space.moves(5, "In review").await;
    space.looks_while("1004105 21", space.moves(5, "Doing")).await;
    assert_eq!(
        is().await,
        (json!("open"), json!("doing"), "In review".to_owned())
    );
    space.after(1).await;
    assert_eq!(
        is().await,
        (json!("open"), json!("doing"), "Under way".to_owned())
    );

    // Since when work is finished there Jira says to the second.
    in_the_next_second().await;
    space.does(5, json!({"do": "state", "is": "done"})).await;
    let opens = space.does(5, json!({"do": "state", "is": "open"}));
    space.looks_while("1004105 31", opens).await;
    // As any work that is opened again here while it is finished there.
    assert_eq!(is().await, (json!("open"), json!("done"), "Shipped".to_owned()));
    space.after(61).await;
    assert_eq!(is().await.0, "open");

    space.moves(5, "In review").await;
    let ends = space.does(5, json!({"do": "state", "is": "done"}));
    space.looks_while("1004105 21", ends).await;
    assert_eq!(
        (is().await.0, is().await.2),
        (json!("done"), "In review".to_owned())
    );
    space.after(1).await;
    assert_eq!(
        (is().await.0, is().await.2),
        (json!("done"), "Shipped".to_owned())
    );
    let (before, told) = (space.cursor().await, space.told().len());
    space.after(61).await;
    // Five steps, and the place after each of the three that led to a list.
    assert_eq!((space.cursor().await, space.told().len(), told), (before, 8, 8));
}

/// Jira says that it was too much: what was to go waits for as long as Jira wants, and goes then, once.
#[tokio::test]
async fn what_was_too_much_goes_a_little_later() {
    let space = Space::writes("busy").await;
    let busy = |seconds: &str| Said::json(429, &json!({})).with("Retry-After", seconds);
    space.at.with(|there| there.refuses = vec![busy("0"), busy("1")]);
    space
        .does(4, json!({"do": "comment", "text": "It is ready."}))
        .await;
    let before = std::time::Instant::now();
    space.looks().await;
    assert!(before.elapsed() >= Duration::from_secs(1));
    assert_eq!(space.told(), ["1004104 comment"; 3]);
    let count = || {
        space.at.fields(0, "QUAY-4")["comment"]["comments"]
            .as_array()
            .unwrap()
            .len()
    };
    let had = count();
    space.after(61).await;
    assert_eq!((space.told().len(), count()), (3, had));
}

/// What was done here and went there comes back as ours: nothing says that somebody in Jira did it, and the page has none of it under what is
/// another here than there.
#[tokio::test]
async fn what_comes_back_from_there_is_ours() {
    let space = Space::writes("echo").await;
    let news = async || {
        let stands = space.stands().await;
        let item = space.item(4).await;
        let all = item["history"].as_array().unwrap().iter();
        let theirs = all.filter(|one| one["theirs"].is_object() && one["theirs"]["old"] != true);
        let mut apart = stands["apart"][0]["what"].as_array().cloned().unwrap_or_default();
        // What is dropped here leaves its release here, and Jira has it in that one still.
        apart.retain(|what| what != "no_release");
        (apart, theirs.cloned().collect::<Vec<_>>())
    };
    let steps = [
        (
            json!({"do": "move", "list": "in-review"}),
            ("21", "10103"),
            "In review",
        ),
        (json!({"do": "state", "is": "done"}), ("31", "10104"), "Shipped"),
        (
            json!({"do": "move", "list": "in-review"}),
            ("41", "10103"),
            "In review",
        ),
        (
            json!({"do": "state", "is": "dropped"}),
            ("51", "10105"),
            "Not going to happen",
        ),
        (
            json!({"do": "move", "list": "in-review"}),
            ("41", "10103"),
            "In review",
        ),
    ];
    let nothing = (Vec::new(), Vec::new());
    for (act, (step, to), there) in steps {
        if act["do"] == "move" {
            space.does(4, json!({"do": "state", "is": "open"})).await;
        }
        space.at.opens(0, "QUAY-4", &[(step, to, NO_FORM)]);
        space.does(4, act.clone()).await;
        space.looks().await;
        assert_eq!(space.status("QUAY-4"), there, "{act}");
        for minutes in [0, 1, 61] {
            space.after(minutes).await;
            assert_eq!(news().await, nothing, "{act} {minutes}");
        }
    }

    // Two are dropped, and Jira has too much of it after the first. What was dropped there is on no list any more, so the next look has to
    // ask for it by itself.
    for (key, number) in [("QUAY-4", 4), ("QUAY-5", 5)] {
        space.at.opens(0, key, &[("51", "10105", NO_FORM)]);
        space.does(number, json!({"do": "state", "is": "dropped"})).await;
    }
    let busy = || Said::json(429, &json!({})).with("Retry-After", "0");
    let is_too_much = async {
        space
            .at
            .with(|there| there.refuses = vec![busy(), busy(), busy()])
    };
    space.looks_while("1004104 51", is_too_much).await;
    assert_eq!(space.status("QUAY-4"), "Not going to happen");
    for minutes in [0, 1, 61] {
        space.after(minutes).await;
        assert_eq!(news().await, nothing, "{minutes}");
    }
}

/// What somebody here or there does while an end is on its way: a move here stands and goes next, and another end there is Jira's.
#[tokio::test]
async fn what_is_done_while_an_end_is_on_its_way_is_whose_it_is() {
    let space = Space::writes("end").await;
    let (ends, goes_on) = (("31", "10104", NO_FORM), ("41", "10102", NO_FORM));
    space.at.opens(0, "QUAY-5", &[ends.clone(), goes_on]);
    space.does(5, json!({"do": "state", "is": "done"})).await;
    let goes_on = async {
        space.does(5, json!({"do": "state", "is": "open"})).await;
        space.moves(5, "Doing").await;
    };
    space.looks_while("1004105 31", goes_on).await;
    let item = space.item(5).await;
    let is = (item["state"].as_str(), item["list"].as_str());
    assert_eq!(is, (Some("open"), Some("doing")), "{item}");
    space.after(1).await;
    assert_eq!(
        (space.status("QUAY-5").as_str(), &space.item(5).await["list"]),
        ("Under way", &json!("doing"))
    );

    space.at.opens(0, "QUAY-4", &[ends]);
    space.does(4, json!({"do": "state", "is": "done"})).await;
    let drops = async { space.at.moves(0, "QUAY-4", "Not going to happen") };
    space.looks_while("1004104 31", drops).await;
    let item = space.item(4).await;

    let last = item["history"].as_array().unwrap().last().unwrap();
    assert!(
        last["theirs"].is_object() && last["theirs"]["old"] != true,
        "{last}"
    );
}

/// Why work that was opened again stays as it is there is said for as long as it is so, also while something else goes.
#[tokio::test]
async fn a_reason_stays_while_something_else_goes() {
    let space = Space::writes("reason").await;
    space.at.opens(0, "QUAY-4", &[("31", "10104", NO_FORM)]);
    space.does(4, json!({"do": "state", "is": "done"})).await;
    space.looks().await;
    space.at.opens(0, "QUAY-4", &[]);
    space.does(4, json!({"do": "state", "is": "open"})).await;
    space.looks().await;
    space.moves(4, "In review").await;
    space.looks().await;
    let stays =
        json!([{"number": 4, "why": "no_way", "field": "list", "from": "Shipped", "to": "In review"}]);
    assert_eq!(space.stays().await, stays);
    space.does(5, json!({"do": "comment", "text": "It holds."})).await;
    for minutes in [0, 1, 61] {
        space.after(minutes).await;
        assert_eq!(space.stays().await, stays, "{minutes}");
    }
    space.at.opens(0, "QUAY-4", &[("41", "10103", NO_FORM)]);
    space.after(61).await;
    assert_eq!(
        (space.status("QUAY-4").as_str(), space.stays().await),
        ("In review", Value::Null)
    );
}

/// Work that ended both here and there can still be commented on, and it is opened again there by a move here.
#[tokio::test]
async fn finished_work_is_written_to_still() {
    let space = Space::writes("finished").await;
    space.at.moves(0, "QUAY-5", "Shipped");
    space.after(1).await;
    space.at.is_finished_since(0, "QUAY-5", 15);
    space.after(61).await;
    let item = space.item(5).await;
    assert_eq!(
        (&item["state"], &item["elsewhere"]["stands"]),
        (&json!("done"), &json!("done"))
    );
    space.does(5, json!({"do": "comment", "text": "It holds."})).await;
    space.after(1).await;
    assert_eq!(space.told(), ["1004105 comment"]);
    assert_eq!(space.item(5).await["state"], "done");
    space.at.opens(0, "QUAY-5", &[("41", "10103", NO_FORM)]);
    space.does(5, json!({"do": "state", "is": "open"})).await;
    space.after(1).await;
    assert_eq!(space.told().len(), 1);
    space.moves(5, "In review").await;
    space.after(1).await;
    assert_eq!(space.told(), ["1004105 comment", "1004105 41", "1004105 rank"]);
    space.after(61).await;
    let item = space.item(5).await;
    let is = (
        &item["state"],
        &item["elsewhere"]["stands"],
        space.status("QUAY-5"),
    );
    assert_eq!(
        is,
        (&json!("open"), &json!("open"), "In review".to_owned()),
        "{item}"
    );
}

/// Dropped work goes to the status that the owner chose for it, also from one for finished work. Where none was chosen, or the issue's type
/// has none of that name, it stays as it is there, and the work item says why. Another choice is tried at once.
#[tokio::test]
async fn dropped_work_goes_where_the_owner_said() {
    let space = Space::writes("dropped").await;
    space.ends_go_to(None).await;
    space.at.opens(0, "QUAY-4", &[("51", "10105", NO_FORM)]);
    space.at.opens(0, "QUAY-5", &[("51", "10104", NO_FORM)]);
    for number in [4, 5] {
        space.does(number, json!({"do": "state", "is": "dropped"})).await;
    }
    space.looks().await;
    let stays = json!([
        {"number": 4, "why": "not_named", "field": "state", "from": "Under way"},
        {"number": 5, "why": "not_named", "field": "state", "from": "To do"},
    ]);
    assert_eq!((space.stays().await, space.told().len()), (stays, 0));
    let yes = space.stands().await["writes"]["since"].clone();

    space.ends_go_to(Some("10105")).await;
    space.looks().await;
    assert_eq!(space.told(), ["1004104 51"]);
    assert_eq!(space.status("QUAY-4"), "Not going to happen");
    let stays = json!([{"number": 5, "why": "kind_lacks_it", "field": "state", "kind": "Subtask", "from": "To do",
        "to": "Not going to happen"}]);
    assert_eq!(space.stays().await, stays);
    assert_eq!(space.stands().await["writes"]["since"], yes, "it is the same yes");
}

/// A status that was chosen for work that ends here is taken away there. That work says that another has to be chosen, and goes once it is. What
/// its owner chose for dropped work is lost by itself, and to have named nothing for it is no loss.
#[tokio::test]
async fn a_status_that_is_gone_is_to_be_chosen_again() {
    let space = Space::writes("gone").await;
    for (id, by) in [("10104", ("10204", "Landed")), ("10105", ("10205", "Given up"))] {
        space.at.replaces_status(0, id, by);
    }
    // Neither is offered to an owner any more, from the next change there on, also while work that was finished before is kept with it.
    space.at.edit(0, "QUAY-13", |fields| {
        fields["summary"] = json!("In many versions")
    });
    for minutes in [1, 60] {
        space.after(minutes).await;
        let ends = space.stands().await["space"]["ends"].clone();
        let (landed, given_up) = (
            json!({"id": "10204", "name": "Landed", "is_dropped": false}),
            json!({"id": "10205", "name": "Given up", "is_dropped": false, "lacks": ["Subtask"]}),
        );
        assert_eq!(ends, json!([landed, given_up]), "{minutes}");
    }
    space.does(4, json!({"do": "state", "is": "done"})).await;
    space.does(5, json!({"do": "state", "is": "dropped"})).await;
    let (done, dropped) = (
        json!({"number": 4, "why": "done_again", "field": "state", "from": "Under way"}),
        json!({"number": 5, "why": "dropped_again", "field": "state", "from": "To do"}),
    );
    for minutes in [1, 61] {
        space.after(minutes).await;
        assert_eq!(space.stays().await, json!([done, dropped]));
    }
    assert_eq!(space.told(), Vec::<String>::new());

    space.at.opens(0, "QUAY-4", &[("31", "10204", NO_FORM)]);
    let goes_to = async |dropped: Option<&str>| {
        let (done, dropped) = ("10204".to_owned(), dropped.map(str::to_owned));
        let ends = EndsGoTo {
            done,
            dropped,
            new_as: None,
        };
        space
            .owner(|browser, team, tool, space| ConnectionAsk::WriteBackTo(browser, team, tool, space, ends))
            .await;
    };
    // The one for dropped work is not known, or was chosen and is gone.
    for unnamed in ["", "10105"] {
        goes_to(Some(unnamed)).await;
        space.after(1).await;
        assert_eq!(
            (space.stays().await, space.status("QUAY-4")),
            (json!([dropped]), "Landed".to_owned())
        );
    }
    goes_to(None).await;
    space.after(1).await;
    assert_eq!(space.stays().await[0]["why"], "not_named");
    space.after(61).await;
    assert_eq!(space.told(), ["1004104 31"]);
}

/// Who has a work item and where it stands in its list stay here where the account may not say them in Jira. The rest goes, nobody asks Jira for
/// them, and the page says it. Once the account may, they go.
#[tokio::test]
async fn what_the_account_may_not_say_there_stays_here() {
    let space = Space::writes("rights-some").await;
    space.at.with(|there| there.lacks = Some("ASSIGN_ISSUES"));
    space.after(61).await;
    assert_eq!(space.stands().await["writes"]["lacks"], json!(["assign"]));
    let had = space.at.fields(0, "QUAY-13")["assignee"].clone();
    space.gives(13, Some("Mira Lund (Jira 2)")).await;
    space
        .does(13, json!({"do": "comment", "text": "It is ready."}))
        .await;
    for minutes in [1, 61] {
        space.after(minutes).await;
    }
    assert_eq!(space.told(), ["1004113 comment"]);
    assert_eq!(space.at.fields(0, "QUAY-13")["assignee"], had);
    assert_eq!(space.item(13).await["assignee"], "Mira Lund (Jira 2)");
    space.at.with(|there| there.lacks = None);
    for minutes in [61, 1] {
        space.after(minutes).await;
    }
    assert_eq!(space.told(), ["1004113 comment", "1004113 assignee"]);
    assert_eq!(space.stands().await["writes"].get("lacks"), None);

    let to_do = space.at.fields(0, "QUAY-5")["status"].clone();
    space.at.edit(0, "QUAY-13", |fields| fields["status"] = to_do);
    // The order takes a right of the account in the space, and one of the id beside the right to write.
    for (so_far, lacks) in (2..).zip(["SCHEDULE_ISSUES", RANKS]) {
        space.at.with(|there| there.lacks = Some(lacks));
        space.after(61).await;
        let other = space.order("To do").await[0];
        space.puts(other, "To do", "bottom").await;
        for minutes in [1, 61] {
            space.after(minutes).await;
        }
        let told = (space.told().len(), space.stays().await);
        assert_eq!(told, (so_far, Value::Null), "{lacks}");
        assert_eq!(space.order("To do").await.last(), Some(&other));
        space.at.with(|there| there.lacks = None);
        for minutes in [61, 1] {
            space.after(minutes).await;
        }
        assert_eq!(
            space.told()[so_far..],
            [format!("10041{other:02} rank")],
            "{lacks}"
        );
    }
}

/// An id that may only read by now stops all of it, and no word of it leaves the server. Nothing is lost: it goes when the id may write again.
#[tokio::test]
async fn what_waits_for_a_right_goes_once_it_is_there() {
    let space = Space::writes("rights").await;
    space.at.with(|there| there.writes = false);
    space.after(61).await;
    space
        .does(4, json!({"do": "comment", "text": "It is ready."}))
        .await;
    space
        .does(5, json!({"do": "comment", "text": "So is this."}))
        .await;
    space.looks().await;
    let stands = space.stands().await;
    assert_eq!(stands["writes"]["bar"], "key_only_reads", "{stands}");
    assert_eq!(stands["stays"], Value::Null, "{stands}");
    let told = space.told().len();
    space.after(1).await;
    assert_eq!(space.told().len(), told);
    let sent = |id: &str| {
        space
            .at
            .count(&format!("POST /ex/jira/{SITE}/rest/api/3/issue/{id}/comment"))
    };
    assert_eq!((sent("1004104"), sent("1004105")), (0, 0));
    space.at.with(|there| there.writes = true);
    space.after(61).await;
    assert_eq!(space.told()[told..], ["1004104 comment", "1004105 comment"]);
    assert_eq!(space.stands().await["writes"]["bar"], Value::Null);
}
