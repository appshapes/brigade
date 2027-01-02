//! A search by machine for a way to two cards of one work item, or to a card of two: orders of events that a seed draws, over the stand-in and
//! with a clock that this moves. After each run these hold, and a run in which one does not says its seed and what happened in it:
//!
//! - no card was made for a work item while another one of it was there, but for one that somebody knew of who had one made all the same;
//! - no card is of two work items, and none that was made for one is another one's;
//! - no work item gets a card that can be the one that is asked for, after each single event;
//! - whatever is to have a card at the end has one, or the page says why it has none.

use std::fmt::Write as _;
use std::sync::atomic::AtomicU64;

use brigade_board::write::Author;

use super::*;

/// The seeds of the test, and how many events each run has.
const SEEDS: std::ops::Range<u64> = 0..120;
const EVENTS: usize = 20;

/// Draws numbers by a seed, the same ones each time.
struct Draws(u64);

impl Draws {
    fn to(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((mixed ^ (mixed >> 31)) % u64::try_from(most).unwrap()).unwrap()
    }

    fn is(&mut self, of_a_hundred: usize) -> bool {
        self.to(100) < of_a_hundred
    }

    fn one<'a, T>(&mut self, all: &'a [T]) -> Option<&'a T> {
        (!all.is_empty()).then(|| &all[self.to(all.len())])
    }
}

struct Run {
    site: Site,
    draws: Draws,
    /// The boards by their names: the team has the first two at the beginning, the account is on the third too, and not on the fourth.
    boards: Vec<(&'static str, String)>,
    items: Vec<Value>,
    /// The texts that members gave them last, by their ids. Nobody writes one there.
    texts: BTreeMap<String, String>,
    /// What the server keeps of the boards was lost once, or somebody took a card to another board. Then two texts of ours can stand beside
    /// each other for somebody to choose.
    can_be_beside: bool,
    /// The file of what is asked for, while an older server runs or while it cannot be read.
    aside: Option<Vec<u8>>,
    /// The cards that other work items than theirs had when that was looked at last.
    had: BTreeSet<String>,
    trace: Arc<Mutex<String>>,
}

/// How a run ended, for its work items.
#[derive(Default)]
struct Ends {
    cards: usize,
    said: usize,
    made_anew: usize,
}

/// A small board, which is read soon, with a list of its own that nothing stands in.
fn adds(there: &mut There, name: &str) -> String {
    let board = there.add("labels", name, KIM);
    there.has_its_own_ids(&board);
    there.list(&board, "Later", KIM);
    board
}

impl Run {
    async fn new(seed: u64, trace: Arc<Mutex<String>>) -> Self {
        // Small ones, which are read soon, and one card that was archived before.
        let name = format!("orders-{seed}");
        let site = Site::with_board(&name, |there| {
            let board = adds(there, "Ferry app");
            let list = there.boards[&board]["lists"][0]["id"]
                .as_str()
                .unwrap()
                .to_owned();
            let card = there.make(&board, &list, KIM, "An old card");
            there.card(&board, &card)["closed"] = json!(true);
            board
        });
        let site = site.await;
        let mut draws = Draws(seed);
        let (quays, reeds, private) = site.at.with(|there: &mut There| {
            there.writes = true;
            there.takes_history = draws.is(50);
            let quays = adds(there, "Quays");
            let reeds = adds(there, "Reeds");
            let private = adds(there, "Private");
            let board = there.take_off(&private);
            there.hidden.insert(private.clone(), board);
            for id in [&quays, &reeds] {
                there.boards.get_mut(id).unwrap()["memberships"] =
                    json!([{"idMember": crate::gateway::trello::ACCOUNT, "memberType": "normal"}]);
            }
            (quays, reeds, private)
        });
        site.brings(&quays).await;
        let boards = vec![
            ("Ferry app", site.board.clone()),
            ("Quays", quays),
            ("Reeds", reeds),
            ("Private", private),
        ];
        let run = Self {
            site,
            draws,
            boards,
            items: Vec::new(),
            texts: BTreeMap::new(),
            can_be_beside: false,
            aside: None,
            had: BTreeSet::new(),
            trace,
        };
        for at in [0, 1] {
            run.has_changes_go(&run.boards[at].1).await;
        }
        in_the_next_second().await;
        run.site.looks(true).await;
        run
    }

    /// An owner has what changes here go to a board, and new work too.
    async fn has_changes_go(&self, board: &str) {
        self.owner_of(board, |browser, team, tool, board| {
            ConnectionAsk::WriteBack(browser, team, tool, board, (true, false), None)
        })
        .await;
        self.owner_of(board, |browser, team, tool, board| {
            ConnectionAsk::NewWork(browser, team, tool, board, (Some(true), None))
        })
        .await;
    }

    fn says(&mut self, what: &str) {
        let _ = write!(held(&self.trace), "\n  {what}");
    }

    /// Seconds pass there and here, and the server looks, as each minute or after a call.
    async fn passes(&mut self, seconds: u64) {
        let time = Duration::from_secs(seconds);
        self.site.there(|there, _| {
            there.mood.ahead += i64::try_from(seconds).unwrap();
            there.comes_late();
        });
        crate::trello::tests::time_passes(&self.site.with.trello, time);
        self.site.with.disk.asking.time_goes_by(time);
        self.site.goes_by(time);
        self.site.looks(seconds >= 60).await;
    }

    fn older(&self) -> bool {
        self.site.follower.is_older()
    }

    /// The server ends and is started, with all that it had in its memory gone.
    fn starts(&mut self, is_older: bool) {
        self.site.with.trello = Arc::new(Trello::new(setting(&self.site.at)));
        self.site.starts_again();
        self.site.follower.is_older.store(is_older, Ordering::Relaxed);
    }

    fn asked_file(&self) -> std::path::PathBuf {
        self.site.with.disk.directory().join("asked.json")
    }

    fn puts_back(&mut self) {
        if let Some(had) = self.aside.take() {
            std::fs::write(self.asked_file(), had).unwrap();
        }
    }

    /// The boards that the team has, by their names, with how each stands.
    async fn has(&self) -> BTreeMap<String, Value> {
        let boards = self.site.followed().await["boards"].clone();
        let one = |one: &Value| (one["name"].as_str().unwrap().to_owned(), one.clone());
        boards.as_array().unwrap().iter().map(one).collect()
    }

    fn id_of(&self, name: &str) -> String {
        let (_, id) = self.boards.iter().find(|(is, _)| *is == name).unwrap();
        id.clone()
    }

    async fn owner_of(
        &self,
        board: &str,
        ask: impl FnOnce(Option<String>, String, &'static str, String) -> ConnectionAsk,
    ) {
        let team = self.site.rig.team_ref.clone();
        let ask = ask(Some(DANA.to_owned()), team, "trello", board.to_owned());
        // Pressed at a moment at which it cannot be done, it is refused.
        drop(self.site.engine().connection(ask).await);
    }

    async fn event(&mut self) {
        match self.draws.to(37) {
            0..=5 if self.items.len() < 5 => {
                let title = format!("Work {}", self.items.len());
                let on = ["Ferry app", "Quays"][self.draws.to(2)];
                self.says(&format!("{title} is added, for {on}"));
                let text = self.text();
                let onto = json!({"onto": {"id": self.id_of(on), "name": on}, "description": text});
                let item = self.site.adds(&title, onto).await;
                self.texts.insert(item["id"].as_str().unwrap().to_owned(), text);
                self.items.push(item);
                if self.draws.is(75) {
                    self.answers_badly();
                }
            }
            32 if self.items.len() < 5 => self.adds_by_another_clock().await,
            33 if !self.older() && self.aside.is_none() && self.draws.is(30) => {
                self.says("the whole folder is gone");
                std::fs::remove_dir_all(self.site.with.disk.directory()).unwrap();
                self.can_be_beside = true;
                self.starts(false);
            }
            0..=2 => self.answers_badly(),
            3..=5 => self.moves(),
            6 => {
                self.says("the server is started again");
                self.starts(self.older());
            }
            7..=9 => self.moves(),
            10 => {
                let Some(card) = self.card() else { return };
                let on = self.site.there(|there, _| there.board_of(&card));
                let (Some(on), what) = (on, self.draws.to(3)) else {
                    return;
                };
                self.says(&format!(
                    "{card} is {}",
                    ["archived", "taken back", "deleted"][what]
                ));
                self.site.there(|there, _| {
                    there.on_any(&[&on], |there| match what {
                        2 => there.delete(&on, &card, KIM),
                        _ => there.set(&on, &card, KIM, "closed", json!(what == 0)),
                    });
                });
            }
            11 => {
                let all = ["refuses", "is_down", "acts", "history", "a board", "nothing"];
                let what = all[self.draws.to(all.len())];
                let (name, id) = self.boards[self.draws.to(3)].clone();
                self.says(&format!("Trello from now on: {what}, of {name}"));
                self.site.there(|there, _| {
                    there.mood.refuses = what == "refuses";
                    there.mood.is_down = what == "is_down";
                    there.mood.fails = match what {
                        "acts" => Some("members/me/actions".to_owned()),
                        "history" => Some("moveCardFromBoard,deleteCard".to_owned()),
                        "a board" => Some(format!("/1/boards/{id}")),
                        _ => None,
                    };
                });
            }
            12 if self.draws.is(30) => {
                self.says("the account is another one");
                let is_older = self.older();
                self.site.there(|there, _| {
                    there.account = Some("aaaaaaaaaaaaaaaaaaaaaa77".to_owned());
                    there.off_public.clear();
                    let boards: Vec<String> = there.boards.keys().cloned().collect();
                    for board in boards {
                        let all = there.boards.get_mut(&board).unwrap()["memberships"].as_array_mut();
                        all.unwrap()
                            .push(json!({"idMember": "aaaaaaaaaaaaaaaaaaaaaa77", "memberType": "normal"}));
                        there.add_again(&board, KIM);
                    }
                });
                self.starts(is_older);
            }
            13 => {
                let (name, id) = self.boards[self.draws.to(4)].clone();
                if self.site.there(|there, _| there.off_public.contains(&id)) {
                    return;
                }
                let is_on = self.site.there(|there, _| {
                    if let Some(board) = there.hidden.remove(&id) {
                        there.boards.insert(id.clone(), board);
                        there.add_again(&id, KIM);
                        true
                    } else {
                        let board = there.take_off(&id);
                        there.hidden.insert(id.clone(), board);
                        false
                    }
                });
                self.says(&format!("the account is on {name}: {is_on}"));
            }
            14 | 15 => self.comes_or_goes().await,
            16 => self.archived().await,
            17 | 18 => {
                let Some(item) = self.draws.one(&self.items).cloned() else {
                    return;
                };
                let to = self.draws.to(3);
                let to = ["Ferry app", "Quays"].get(to);
                self.says(&format!("{} goes to {to:?}, as said offline", item["title"]));
                let board = to.map(|name| json!({"id": self.id_of(name), "name": name}));
                let old = self.draws.is(50).then_some("2026-12-30T10:00:00Z");
                let word = json!({"do": "onto", "id": item["id"], "board": board, "unclear": old});
                // One that has its card by now takes none.
                drop(self.site.may_act(word).await);
            }
            19 => drop(self.has_one_made().await),
            20 => {
                self.puts_back();
                if self.older() {
                    self.says("the newer server again");
                    self.starts(false);
                } else {
                    self.says("an older server");
                    self.aside = std::fs::read(self.asked_file()).ok();
                    drop(std::fs::remove_file(self.asked_file()));
                    self.forgets_what_is_newer();
                    self.can_be_beside = true;
                    self.starts(true);
                }
            }
            21 if !self.older() && self.aside.is_none() && self.draws.is(30) => {
                self.says("the file of who ever asked is gone");
                let ever = self.site.with.disk.directory().with_extension("asked");
                std::fs::remove_file(ever).unwrap();
                self.starts(false);
            }
            21 if !self.older() => {
                let file = self.asked_file();
                if self.aside.is_some() {
                    self.says("the file can be read again");
                    self.puts_back();
                } else if let Ok(had) = std::fs::read(&file) {
                    if self.draws.is(50) {
                        self.says("the file cannot be read");
                        self.aside = Some(had);
                        std::fs::write(&file, "{").unwrap();
                    } else {
                        // For good: what is put back later is a copy, which is another matter.
                        self.says("the file is gone");
                        std::fs::remove_file(&file).unwrap();
                    }
                    self.starts(false);
                }
            }
            22 if self.draws.is(40) => {
                self.says("the files of the boards are lost");
                for file in self.board_files() {
                    std::fs::write(file, "{").unwrap();
                }
                self.can_be_beside = true;
                self.starts(self.older());
            }
            23 | 24 => {
                let (name, id) = self.boards[self.draws.to(3)].clone();
                let Some(its) = self.has().await.remove(name) else {
                    return;
                };
                let is_on = !its["writes"].is_object();
                self.says(&format!("changes go to {name}: {is_on}"));
                if is_on {
                    self.has_changes_go(&id).await;
                } else {
                    let ends = |browser, team, tool, board| {
                        ConnectionAsk::WriteBack(browser, team, tool, board, (false, false), None)
                    };
                    self.owner_of(&id, ends).await;
                }
            }
            25 => {
                let (name, id) = self.boards[self.draws.to(3)].clone();
                let Some(its) = self.has().await.remove(name) else {
                    return;
                };
                self.pauses(name, &id, !its["paused"].is_object()).await;
            }
            26 | 27 => {
                let Some(card) = self.card() else { return };
                let (name, to) = self.boards[self.draws.to(4)].clone();
                let on = self.site.there(|there, _| there.board_of(&card).unwrap());
                if on == to {
                    return;
                }
                self.says(&format!("the list of {card} goes to {name} there"));
                self.can_be_beside = true;
                self.site.there(|there, _| {
                    there.on_any(&[&on, &to], |there| {
                        there.moves_list(&on, &card, &to, KIM);
                        there.list(&on, "Next", KIM);
                    });
                });
            }
            28 | 30 => {
                let Some(item) = self.draws.one(&self.items).cloned() else {
                    return;
                };
                let is = ["done", "dropped", "later", "open", "open"][self.draws.to(5)];
                self.says(&format!("{} is {is}", item["title"]));
                let is = json!({"do": "state", "id": item["id"], "is": is});
                drop(self.site.may_act(is).await);
            }
            31 => {
                let (name, id) = self.boards[self.draws.to(3)].clone();
                let is_on = self.site.there(|there, _| {
                    let account = there.account();
                    let all = there.boards.get_mut(&id)?["memberships"].as_array_mut().unwrap();
                    all.retain(|one| one["idMember"] != account);
                    if there.off_public.insert(id.clone()) {
                        return Some(false);
                    }
                    there.off_public.remove(&id);
                    let all = there.boards.get_mut(&id)?["memberships"].as_array_mut();
                    all.unwrap()
                        .push(json!({"idMember": account, "memberType": "normal"}));
                    there.add_again(&id, KIM);
                    Some(true)
                });
                self.says(&format!(
                    "the account is on {name}, which everybody can read: {is_on:?}"
                ));
            }
            35 => {
                let Some(item) = self.draws.one(&self.items).cloned() else {
                    return;
                };
                let (was, is) = (self.site.now_of(&item).await, self.text());
                self.says(&format!("{} says {is}", item["title"]));
                let was = was["description"].as_str().unwrap_or_default();
                let text = json!({"was": was, "is": is});
                let edits = json!({"do": "edit", "id": item["id"], "description": text});
                self.site.acts(edits).await;
                self.texts.insert(item["id"].as_str().unwrap().to_owned(), is);
            }
            36 => {
                self.says("the server is killed after a look, before it kept what it has of the boards");
                let files = self.board_files().into_iter();
                let had: Vec<_> = files.map(|file| (std::fs::read(&file).unwrap(), file)).collect();
                self.passes(1).await;
                for (had, file) in had {
                    std::fs::write(file, had).unwrap();
                }
                self.starts(self.older());
            }
            29 => {
                let (name, id) = self.boards[self.draws.to(4)].clone();
                let is_closed = self.site.there(|there, _| {
                    there.on_any(&[&id], |there| {
                        let is_closed = there.boards[&id]["closed"] != true;
                        there.closes(&id, is_closed, KIM);
                        is_closed
                    })
                });
                self.says(&format!("{name} is closed there: {is_closed}"));
            }
            _ => {
                let title = format!("Work {}", self.draws.to(4));
                let (name, id) = self.boards[self.draws.to(4)].clone();
                self.says(&format!("a person makes a card {title} on {name}"));
                self.site.there(|there, _| {
                    there.on_any(&[&id], |there| {
                        let list = there.boards[&id]["lists"][0]["id"].as_str().unwrap().to_owned();
                        there.make(&id, &list, KIM, &title);
                    });
                });
            }
        }
    }

    /// A text with a picture, which is shown otherwise there, or without one.
    fn text(&mut self) -> String {
        let nth = self.draws.to(1000);
        match self.draws.is(50) {
            true => format!("As on ![quay.png](file:3f2a9c01d4e87b56), {nth}."),
            false => format!("Both sides, {nth}."),
        }
    }

    /// A session adds one, whose machine has a clock that is ahead, and somebody says where it goes.
    async fn adds_by_another_clock(&mut self) {
        let title = format!("Work {}", self.items.len());
        let on = ["Ferry app", "Quays"][self.draws.to(2)];
        let ahead = [30, 400, 86_400][self.draws.to(3)];
        self.says(&format!("{title} is added, for {on}, by a clock {ahead} ahead"));
        let number = 10_900 + i64::try_from(self.items.len()).unwrap();
        let its = title.clone();
        let adds = move |who: &mut Author<'_>, board: &brigade_board::Board| {
            who.at = instant(now());
            who.at.seconds += ahead;
            let set = brigade_board::change::Fields {
                title: Some(its),
                list: Some("todo".to_owned()),
                ..Default::default()
            };
            who.add_numbered(board, number, set).unwrap()
        };
        // A person's card can have the same title, and the number.
        let ids = |board: &Value| -> BTreeSet<String> {
            let items = board["items"].as_array().unwrap().iter();
            items
                .map(|item| item["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let had = ids(&self.site.asks(Question::Board).await);
        self.site.rig.pushes(adds).await;
        let has = ids(&self.site.asks(Question::Board).await);
        let new = has.difference(&had).next().unwrap();
        let item = self.site.now_of(&json!({"id": new})).await;
        let board = json!({"id": self.id_of(on), "name": on});
        self.site
            .acts(json!({"do": "onto", "id": item["id"], "board": board}))
            .await;
        self.items.push(item);
        if self.draws.is(75) {
            self.answers_badly();
        }
    }

    /// What comes of the next card that is asked for.
    fn answers_badly(&mut self) {
        let (what, after) = (self.draws.to(5), i64::try_from(1 + self.draws.to(59)).unwrap());
        let says = [
            "is lost",
            "says nothing",
            "is late",
            "is late",
            "is not followed by a look",
        ][what];
        self.says(&format!("the next answer {says}, {after}"));
        self.site.there(|there, _| match what {
            0 => there.mood.makes_and_loses = 1,
            1 => there.mood.makes_none = 1,
            2 | 3 => there.mood.makes_after = Some(after),
            _ => there.mood.fails = Some("actions_limit".to_owned()),
        });
    }

    async fn pauses(&mut self, name: &str, board: &str, is_paused: bool) {
        self.says(&format!("{name} is paused: {is_paused}"));
        self.owner_of(board, |browser, team, tool, board| {
            ConnectionAsk::Pause(browser, team, tool, board, is_paused)
        })
        .await;
    }

    /// Whether the server knows for which work item a card was made, while that does not know it.
    fn is_known(&self, card: &str) -> bool {
        let has = |file: std::path::PathBuf| {
            let kept = std::fs::read(file).ok();
            let kept = kept.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
            let making = kept.and_then(|kept| kept["went"]["making"].as_object().cloned());
            { making.into_iter().flatten() }.any(|(_, making)| making["card"]["id"] == card)
        };
        let known = self.site.with.disk.asking.now().known;
        known.get(card).is_some_and(Option::is_some) || self.board_files().into_iter().any(has)
    }

    fn board_files(&self) -> Vec<std::path::PathBuf> {
        let all = std::fs::read_dir(self.site.with.disk.directory()).unwrap();
        let all = all.map(|file| file.unwrap().path());
        all.filter(|file| file.file_name().unwrap().to_str().unwrap().contains('-'))
            .collect()
    }

    /// An older server writes the files of the boards again without what it does not know.
    fn forgets_what_is_newer(&self) {
        for file in self.board_files() {
            let Ok(mut kept) = serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()) else {
                continue;
            };
            kept.as_object_mut().unwrap().remove("left_alone");
            if let Some(went) = kept["went"].as_object_mut() {
                went.remove("making");
            }
            std::fs::write(file, kept.to_string()).unwrap();
        }
    }

    /// One of the cards that were asked for, the last one more often.
    fn card(&mut self) -> Option<String> {
        let all = self.site.there(|there, _| {
            let all = there.asked_for.iter().map(|(_, card)| card.clone());
            all.filter(|card| there.board_of(card).is_some())
                .collect::<Vec<_>>()
        });
        if self.draws.is(60) {
            return all.last().cloned();
        }
        self.draws.one(&all).cloned()
    }

    /// Somebody takes a card to another board, or to another list of its own.
    fn moves(&mut self) {
        let Some(card) = self.card() else { return };
        self.can_be_beside = true;
        let (name, to) = self.boards[self.draws.to(4)].clone();
        self.says(&format!("{card} goes to {name} there"));
        self.site.there(|there, _| {
            let on = there.board_of(&card).unwrap();
            there.on_any(&[&on, &to], |there| {
                let list = |there: &There| {
                    let all = there.boards[&to]["lists"].as_array().unwrap();
                    let one = all.iter().rfind(|list| list["closed"] != true);
                    one.unwrap()["id"].as_str().unwrap().to_owned()
                };
                let list = list(there);
                if on == to {
                    there.set(&on, &card, KIM, "idList", json!(list));
                } else {
                    there.moves_to(&on, &card, (&to, &list), KIM);
                }
            });
        });
    }

    /// An owner lets go of a board, or has the team have one.
    async fn comes_or_goes(&mut self) {
        let (name, id) = self.boards[self.draws.to(3)].clone();
        if self.has().await.contains_key(name) {
            self.says(&format!("the team lets go of {name}"));
            self.owner_of(&id, ConnectionAsk::LetGo).await;
            let kept = self.site.remembers();
            assert_eq!(
                self.site.rig.works(&id, &kept).await,
                None,
                "a board can go always"
            );
            return;
        }
        let is_there = self.site.there(|there, _| {
            let mood = &there.mood;
            let is_on = |board: &Value| board["closed"] != true && !there.off_public.contains(&id);
            let is_open = there.boards.get(&id).is_some_and(is_on);
            is_open && !mood.refuses && !mood.is_down && mood.fails.is_none()
        });
        if is_there {
            self.says(&format!("the team brings {name}"));
            let trello = Arc::clone(&self.site.with.trello);
            goes_by(&trello, Duration::from_secs(60));
            let team_ref = self.site.rig.team_ref.clone();
            let of = Asking {
                team_ref: &team_ref,
                team_name: "ops",
                is_alone: true,
                follows: None,
            };
            trello.look_for(of, false, "").await.unwrap();
            let look = trello
                .look(of, std::slice::from_ref(&id), Duration::from_secs(60))
                .await;
            let Ok(Looked::Read(together)) = look else {
                panic!("{name} is not read")
            };
            let reading = together.only();
            self.site.rig.brings_it(reading).await;
            let left = if self.older() {
                self.site.rig.works(&id, &Nothing).await
            } else {
                self.site.rig.works(&id, &self.site.remembers()).await
            };
            assert_eq!(left, None);
            self.has_changes_go(&id).await;
        }
    }

    async fn archived(&mut self) {
        let Some(its) = self.has().await.remove("Ferry app") else {
            return;
        };
        if self.draws.is(50) {
            let card = self.card();
            self.site.there(|there, board| {
                if let Some(card) = card.filter(|card| there.board_of(card).as_deref() == Some(board)) {
                    there.on_any(&[board], |there| {
                        there.set(board, &card, KIM, "closed", json!(true))
                    });
                }
            });
        }
        let can_come = its["archived"]["can_come"].as_u64().unwrap_or(0);
        let can_come = usize::try_from(can_come).unwrap();
        self.says(&format!("{can_come} archived cards come"));
        let reads = Archived(Archive::of(&self.site, 9), self.site.remembers());
        if can_come > 0 && self.site.brings_the_archived(can_come).await.is_ok() {
            // Where they cannot be read, they come with a later look.
            self.site.rig.works(&self.site.board, &reads).await;
        }
    }

    /// Whoever reads that nobody knows whether something has a card has one made all the same.
    async fn has_one_made(&mut self) -> usize {
        let unclear = self.site.unclear().await;
        let mut made = 0;
        for item in self.items.clone() {
            let item = self.site.now_of(&item).await;
            let Some(asked_at) = unclear.get(&item["number"].as_i64().unwrap()) else {
                continue;
            };
            // Another one can have its number for a moment.
            if !item["elsewhere"].is_null() {
                continue;
            }
            let on = item["goes_to"].clone();
            let Some(board) = on["board_id"].as_str() else {
                continue;
            };
            let title = item["title"].as_str().unwrap().to_owned();
            self.says(&format!("somebody has a card made for {title}"));
            self.site.there(|there, _| {
                let all = there.asked_for.iter().filter(|(of, _)| *of == title);
                let known: Vec<String> = all.map(|(_, card)| card.clone()).collect();
                there.excused.extend(known);
            });
            let board = json!({"id": board, "name": on["board"]});
            self.site
                .acts(json!({"do": "onto", "id": item["id"], "board": board, "unclear": asked_at}))
                .await;
            made += 1;
        }
        made
    }

    /// Whatever happened: a work item that is to go to a board where it can go, and has no card, says something minutes later.
    async fn is_never_silent(&self) -> Result<(), String> {
        let has = self.site.followed_later(600).await;
        for item in &self.items {
            let item = self.site.now_of(item).await;
            let of = |board: &&Value| board["id"] == item["goes_to"]["board_id"];
            let Some(board) = has.iter().find(of) else {
                continue;
            };
            let time = |at: &Value| Moment::parse(at.as_str().unwrap()).unwrap();
            let is_open = ["paused", "cut"].iter().all(|why| board[why].is_null());
            let can_go = board["writes"].is_object() && board["writes"]["bar"].is_null() && is_open;
            let is_to = can_go && item["state"] == "open" && item["elsewhere"].is_null();
            if !is_to || time(&item["goes_to_at"]) <= time(&board["writes"]["since"]) {
                continue;
            }
            let mut stays = board["stays"].as_array().into_iter().flatten();
            if !stays.any(|one| one["number"] == item["number"]) {
                return Err(format!(
                    "minutes later nothing is said of {}: {board}",
                    item["title"]
                ));
            }
        }
        Ok(())
    }

    /// What holds at any time.
    async fn holds(&self) -> Result<(), String> {
        let twice = self.site.there(|there, _| there.twice.clone());
        if !twice.is_empty() {
            return Err(format!("two cards of {twice:?}"));
        }
        let whose = self.whose().await?;
        if let Some((card, all)) = whose.iter().find(|(_, all)| all.len() > 1) {
            return Err(format!("{card} is of {all:?}"));
        }
        for (id, text) in &self.texts {
            let item = self.site.now_of(&json!({"id": id})).await;
            let beside = item["description_beside"].as_array();
            let mut beside = beside.into_iter().flatten().map(|one| &one["text"]);
            let is_there = match item["description"] == json!(text) {
                true => self.can_be_beside || beside.next().is_none(),
                false => self.can_be_beside && beside.any(|one| *one == json!(text)),
            };
            if !is_there {
                return Err(format!(
                    "{} says {} and {}, and not {text}",
                    item["title"], item["description"], item["description_beside"]
                ));
            }
        }
        Ok(())
    }

    /// Nobody else than the one that it was made for gets a card that can be the one that is asked for.
    async fn is_nobodys(&mut self) -> Result<(), String> {
        let whose = self.whose().await?;
        let others = whose
            .into_iter()
            .filter(|(_, all)| all.iter().any(|(_, is_ours)| !is_ours));
        let has: BTreeSet<String> = others.map(|(card, _)| card).collect();
        let awaited = self.site.with.disk.asking.awaited(BTreeSet::new());
        let ours = self.site.there(|there, _| there.asked_for.clone());
        let new = has.difference(&self.had);
        let mut new = new.filter(|id| ours.iter().any(|(_, card)| card == *id));
        // An older server knows nothing of it.
        let is_wrong = |id: &&String| {
            awaited.has(id, brigade_connect::trello::made_at(id).unwrap(), None) || self.is_known(id)
        };
        if let Some(card) = new.find(is_wrong).filter(|_| !self.older()) {
            return Err(format!("{card} is somebody's while it can be what is asked for"));
        }
        self.had = has;
        Ok(())
    }

    /// The cards of the work items, with their titles, and whether each was made here.
    async fn whose(&self) -> Result<BTreeMap<String, Vec<(String, bool)>>, String> {
        let asked_for = self.site.there(|there, _| there.asked_for.clone());
        let board = self.site.asks(Question::Board).await;
        let mut whose: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
        for row in board["items"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap().to_owned();
            let item = self.site.asks(Question::Item(id)).await["item"].clone();
            let title = item["title"].as_str().unwrap().to_owned();
            if let Some(card) = item["elsewhere"]["id"].as_str() {
                let is_ours = self.items.iter().any(|one| one["id"] == item["id"]);
                let is_its = |(of, id): &(String, String)| *of == title && id == card;
                if is_ours && !asked_for.iter().any(is_its) {
                    return Err(format!("{title} has the card {card}, which was not made for it"));
                }
                whose.entry(card.to_owned()).or_default().push((title, is_ours));
            }
        }
        Ok(whose)
    }

    /// Whatever is to go to a board has its card there, or the page says why not. How many have one, and of how many something is said.
    async fn is_said(&self, but: Option<&str>) -> Result<Ends, String> {
        let has = self.has().await;
        let mut ends = Ends::default();
        for item in &self.items {
            let item = self.site.now_of(item).await;
            let number = &item["number"];
            if item["elsewhere"]["id"].is_string() {
                ends.cards += 1;
                continue;
            }
            if item["state"] != "open" {
                continue;
            }
            let board = item["goes_to"]["board"]
                .as_str()
                .filter(|name| Some(*name) != but);
            let Some(board) = board.and_then(|name| has.get(name)) else {
                continue;
            };
            let stays = board["stays"].as_array().into_iter().flatten();
            if { stays }.any(|one| one["number"] == *number) {
                ends.said += 1;
            } else if board["is"] == "here" && board["cut"].is_null() && board["writes"].is_object() {
                return Err(format!("nothing is said of {}: {board}", item["title"]));
            }
        }
        Ok(ends)
    }

    /// With `BRIGADE_ORDERS_TELL`, what the server knows after each event.
    async fn tells(&mut self) {
        if std::env::var_os("BRIGADE_ORDERS_TELL").is_none() {
            return;
        }
        let asked = self.site.with.disk.asking.now();
        let mut says = format!(
            "    asked: met {:?}, open {:?}, unclear {:?}",
            asked.before, asked.open, asked.unclear
        );
        for (card, whose) in &asked.known {
            let whose = whose.as_ref().map(|whose| (&whose.item, &whose.on));
            let on = self.site.there(|there, _| there.board_of(card));
            let _ = write!(says, "\n    known {card} of {whose:?}, now on {on:?}");
        }
        for file in self.board_files() {
            let kept = std::fs::read(&file).unwrap();
            let kept: Value = serde_json::from_slice(&kept).unwrap_or_default();
            let _ = write!(says, "\n    {} making {}", kept["name"], kept["went"]["making"]);
        }
        for item in &self.items {
            let item = self.site.now_of(item).await;
            let e = &item["elsewhere"];
            let _ = write!(
                says,
                "\n    {} {} {} card {} {} {} to {}",
                item["id"], item["title"], item["state"], e["id"], e["board"], e["stands"], item["goes_to"]
            );
            let card = e["id"].as_str().unwrap_or_default();
            let there = self.site.there(|there, _| {
                let board = there.board_of(card)?;
                let cards = there.boards.get(&board)?["cards"].as_array()?.iter();
                { cards }
                    .find(|one| one["id"] == card)
                    .map(|one| one["desc"].clone())
            });
            let (ours, beside) = (&item["description"], &item["description_beside"]);
            let _ = write!(says, " says {ours} and {beside}, there {there:?}");
        }
        let there = self
            .site
            .there(|there, _| (there.asked_for.clone(), there.twice.clone()));
        let _ = write!(says, "\n    there {there:?}");
        for (name, its) in self.has().await {
            let _ = write!(
                says,
                "\n    {name}: {} cut {} writes {} stays {}",
                its["is"], its["cut"], its["writes"]["since"], its["stays"]
            );
        }
        self.says(&says);
    }

    async fn goes(&mut self) -> Result<Ends, String> {
        for _ in 0..EVENTS {
            self.event().await;
            self.tells().await;
            self.is_nobodys().await?;
            self.is_never_silent().await?;
            if self.draws.is(75) {
                let seconds = if self.draws.is(45) {
                    60 + self.draws.to(15)
                } else {
                    1 + self.draws.to(45)
                };
                self.says(&format!("{seconds} seconds"));
                self.passes(u64::try_from(seconds).unwrap()).await;
                self.tells().await;
                self.is_nobodys().await?;
            }
        }
        // Now and then one board stays as it is, paused or not to be read, and what is meant for the others says so all the same.
        if self.draws.is(35) {
            let (name, id) = self.boards[self.draws.to(3)].clone();
            let is_paused = self.draws.is(40);
            self.ends((!is_paused).then_some(&id)).await?;
            if is_paused && self.has().await.contains_key(name) {
                self.pauses(name, &id, true).await;
                self.ends_with(Some(name)).await?;
            }
        }
        self.ends(None).await
    }

    /// All is put right but one board, which cannot be read.
    async fn ends(&mut self, fails: Option<&str>) -> Result<Ends, String> {
        self.says(&format!("all is put right but {fails:?}"));
        self.site.there(|there, _| {
            let mood = &mut there.mood;
            (mood.refuses, mood.is_down) = (false, false);
            mood.fails = fails.map(|id| format!("/1/boards/{id}"));
            (mood.makes_none, mood.makes_and_loses, mood.makes_after) = (0, 0, None);
        });
        for (_, id) in self.boards.clone() {
            self.site.there(|there, _| {
                there.on_any(&[&id], |there| {
                    if there.boards[&id]["closed"] == true {
                        there.closes(&id, false, KIM);
                    }
                });
            });
        }
        self.puts_back();
        if self.older() {
            self.starts(false);
        }
        for (name, its) in self.has().await {
            if its["paused"].is_object() {
                let id = its["id"].as_str().unwrap().to_owned();
                self.pauses(&name, &id, false).await;
            }
        }
        let fails = self.boards.iter().find(|(_, id)| Some(id.as_str()) == fails);
        let fails = fails.map(|(name, _)| *name);
        self.ends_with(fails).await
    }

    /// Whatever is to go to a board but `but` has its card in the end, or something is said of it.
    async fn ends_with(&mut self, but: Option<&str>) -> Result<Ends, String> {
        for _ in 0..8 {
            self.passes(61).await;
            self.tells().await;
        }
        self.holds().await?;
        // Whatever nobody knows is said without anybody's doing.
        let has = self.has().await;
        let unclear = self.site.with.disk.asking.now().unclear;
        for one in unclear {
            let item = self.site.asks(Question::Item(one.item)).await["item"].clone();
            let on = item["goes_to"]["board"]
                .as_str()
                .filter(|name| Some(*name) != but);
            let on = on.and_then(|name| has.get(name));
            if item["state"] == "open"
                && on.is_some_and(|on| on["is"] == "here" && on["cut"].is_null() && on["writes"].is_object())
                && !self
                    .site
                    .unclear()
                    .await
                    .contains_key(&item["number"].as_i64().unwrap())
            {
                return Err(format!(
                    "nobody knows of {}, and nothing says so: {on:?}",
                    item["title"]
                ));
            }
        }
        // What was meant for a board before its owner's yes stays here, so it is said again.
        let has = self.has().await;
        in_the_next_second().await;
        for item in self.items.clone() {
            let item = self.site.now_of(&item).await;
            let goes = has
                .iter()
                .find(|(name, its)| its["writes"].is_object() && Some(name.as_str()) != but);
            if let (Value::Null, Some((name, its))) = (&item["elsewhere"], goes) {
                let board = json!({"id": its["id"], "name": name});
                self.says(&format!("{} goes to {name}", item["title"]));
                if item["state"] != "open" {
                    let is_open = json!({"do": "state", "id": item["id"], "is": "open"});
                    self.site.acts(is_open).await;
                }
                self.site
                    .acts(json!({"do": "onto", "id": item["id"], "board": board}))
                    .await;
            }
        }
        for _ in 0..8 {
            self.passes(61).await;
            self.tells().await;
        }
        self.holds().await?;
        let mut ends = self.is_said(but).await?;
        ends.made_anew = self.has_one_made().await;
        for _ in 0..4 {
            self.passes(61).await;
        }
        self.holds().await?;
        self.is_said(but).await?;
        Ok(ends)
    }
}

/// Runs one seed. What is wrong is told with what happened.
fn runs(seed: u64) -> Result<Ends, String> {
    let trace = Arc::new(Mutex::new(String::new()));
    let told = Arc::clone(&trace);
    let run = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        let goes = async move { Run::new(seed, told).await.goes().await };
        runtime.unwrap().block_on(goes)
    });
    let came = run.join().unwrap_or_else(|panics| {
        let says = panics.downcast_ref::<String>().cloned();
        let says = says.or_else(|| panics.downcast_ref::<&str>().map(|says| (*says).to_owned()));
        Err(says.unwrap_or_default())
    });
    came.map_err(|why| format!("seed {seed}: {why}, after{}", held(&trace)))
}

/// Runs all of them, several at a time.
fn searches(seeds: std::ops::Range<u64>) {
    let (next, ends) = (AtomicU64::new(seeds.start), Mutex::new(Vec::new()));
    let faults = Mutex::new(Vec::new());
    // Each of them mostly waits.
    let at_once = 3 * std::thread::available_parallelism().map_or(4, usize::from).min(8);
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= seeds.end {
                        break;
                    }
                    match runs(seed) {
                        Ok(end) => held(&ends).push(end),
                        Err(fault) => held(&faults).push(fault),
                    }
                }
            });
        }
    });
    let faults = held(&faults);
    assert!(
        faults.is_empty(),
        "{} of {}:\n{}",
        faults.len(),
        seeds.end - seeds.start,
        faults.join("\n")
    );
    // A search in which nothing happens finds nothing.
    let ends = held(&ends);
    let sum = |of: fn(&Ends) -> usize| ends.iter().map(of).sum::<usize>();
    let (cards, said, made_anew) = (
        sum(|end| end.cards),
        sum(|end| end.said),
        sum(|end| end.made_anew),
    );
    println!("{cards} have a card, of {said} something is said, {made_anew} were made anew");
    if ends.len() >= 40 {
        assert!(cards > ends.len() / 2 && said > 0 && made_anew > 0);
    }
}

#[test]
fn no_order_of_events_makes_two_cards_of_one() {
    searches(SEEDS);
}

/// More of them, by hand: `BRIGADE_ORDERS=1000-3000 cargo test --release -p brigade-server no_order_by_hand -- --ignored --nocapture`.
#[test]
#[ignore = "it runs as long as it is told to"]
fn no_order_by_hand() {
    let said = std::env::var("BRIGADE_ORDERS").unwrap_or_else(|_| "1000-1100".to_owned());
    let (from, to) = said.split_once('-').unwrap();
    searches(from.parse().unwrap()..to.parse().unwrap());
}
