//! A stand-in for Trello: one account, and the boards that it is on, as Trello answers them.
//!
//! It answers what the server asks and no more, with Trello's own limits, pages and refusals, as they were seen at the real one
//! (`.context/plans/trello-sync.md`, section 12). A test changes what is there with [`Trello::with`], and has it be slow, refuse,
//! ask for patience or lose a call with [`Mood`]. A question of a form that is not known is answered 400, so that a question
//! which the real one would not understand fails a test.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::standin::{Asked, Said, StandIn};

/// The server's account there, and the member who made the board and looks after it.
pub const ACCOUNT: &str = "aaaaaaaaaaaaaaaaaaaaaa01";
pub const KIM: &str = "aaaaaaaaaaaaaaaaaaaaaa02";
/// A member who does not.
pub const DANA: &str = "aaaaaaaaaaaaaaaaaaaaaa03";
pub const KEY: &str = "KEY0MUST0NOT0LEAK";
pub const TOKEN: &str = "TOKEN0MUST0NOT0LEAK";

/// How it answers.
#[derive(Clone, Default)]
pub struct Mood {
    /// How long each answer takes.
    pub slow: Duration,
    /// Whether it takes the key and the token no more.
    pub refuses: bool,
    /// Whether it cannot answer.
    pub is_down: bool,
    /// So many questions are answered with 429 and this `Retry-After`, in seconds, before one is answered.
    pub busy: (usize, u64),
    /// So many answers are lost on their way.
    pub loses: usize,
}

/// What is there.
#[derive(Default)]
pub struct There {
    /// The boards that the account is on, by their ids, each as Trello answers it with all its cards.
    pub boards: BTreeMap<String, Value>,
    /// The history of each, the newest first.
    pub history: BTreeMap<String, Vec<Value>>,
    pub mood: Mood,
    /// What the token may do besides reading.
    pub writes: bool,
    /// The most cards that it gives in one answer before that is longer than the server reads: for a test of long ones.
    pub longest: Option<usize>,
    made: u32,
}

impl There {
    /// An id that nothing has, newer than those before it.
    pub fn id(&mut self) -> String {
        self.made += 1;
        format!("6b40{:04x}0000000000000000", self.made)
    }

    fn entry(&mut self, board: &str, is: &str, by: &str, data: Value) {
        let id = self.id();
        let name = match by {
            KIM => "Kim Ortiz",
            DANA => "Dana Whitfield",
            _ => "Brigade",
        };
        let date = format!(
            "2026-12-30T10:{:02}:{:02}.000Z",
            self.made / 60 % 60,
            self.made % 60
        );
        let entry = json!({"id": id, "type": is, "date": date, "idMemberCreator": by, "data": data,
            "memberCreator": {"id": by, "fullName": name, "username": name.to_lowercase().replace(' ', "")}});
        self.history.entry(board.to_owned()).or_default().insert(0, entry);
    }

    /// Somebody adds the account to a board, which is one of the made-up ones of `brigade-connect` under an id of its own.
    pub fn add(&mut self, directory: &str, name: &str, by: &str) -> String {
        let path = format!(
            "{}/../brigade-connect/testdata/boards/{directory}/1.",
            env!("CARGO_MANIFEST_DIR")
        );
        let read = |kind: &str| {
            let text =
                std::fs::read_to_string(format!("{path}{kind}.json")).unwrap_or_else(|_| "[]".to_owned());
            serde_json::from_str::<Value>(&text).unwrap()
        };
        let mut board = read("board");
        let id = self.id();
        board["id"] = json!(id);
        board["name"] = json!(name);
        board["idMemberCreator"] = json!(KIM);
        self.boards.insert(id.clone(), board);
        self.history
            .insert(id.clone(), read("actions").as_array().unwrap().clone());
        self.add_again(&id, by);
        id
    }

    pub fn add_again(&mut self, board: &str, by: &str) {
        let data = json!({"idMemberAdded": ACCOUNT, "memberType": "normal", "board": {"id": board}});
        self.entry(board, "addMemberToBoard", by, data);
    }

    /// Somebody makes a list, and it stands there as the last.
    pub fn list(&mut self, board: &str, name: &str, by: &str) -> String {
        let id = self.id();
        let lists = self.boards.get_mut(board).unwrap()["lists"]
            .as_array_mut()
            .unwrap();
        lists.push(json!({"id": id, "name": name, "closed": false, "pos": 1e9}));
        let data = json!({"list": {"id": id, "name": name}, "board": {"id": board}});
        self.entry(board, "createList", by, data);
        id
    }
}

/// The stand-in while it runs.
pub struct Trello {
    pub stand_in: StandIn,
    there: Arc<Mutex<There>>,
}

impl Trello {
    pub fn start() -> Self {
        let there = Arc::new(Mutex::new(There::default()));
        let of = Arc::clone(&there);
        Self {
            stand_in: StandIn::start(move |asked| said(&of, asked)),
            there,
        }
    }

    /// Writes the key and the token into `directory`, and gives what the app's configuration says of them.
    pub fn configured(&self, directory: &Path) -> Value {
        for (name, is) in [("trello-api-key", KEY), ("trello-token", TOKEN)] {
            std::fs::write(directory.join(name), is).unwrap();
        }
        json!({"mail_address": "brigade@example.com", "api_key_file": directory.join("trello-api-key"),
            "token_file": directory.join("trello-token"), "stand_in": self.stand_in.url})
    }

    /// Changes what is there, as somebody at Trello does.
    pub fn with<T>(&self, change: impl FnOnce(&mut There) -> T) -> T {
        change(&mut self.there.lock().unwrap())
    }

    /// How often a question was asked whose path holds this.
    pub fn count(&self, path: &str) -> usize {
        let asked = self.stand_in.asked();
        asked.iter().filter(|asked| asked.target().contains(path)).count()
    }
}

/// What a card is asked with that is left out unless it is.
const NESTED: [(&str, &str); 2] = [("customFieldItems", "true"), ("stickers", "true")];

fn said(there: &Mutex<There>, asked: &Asked) -> Said {
    let slow = there.lock().unwrap().mood.slow;
    std::thread::sleep(slow);
    let mut there = there.lock().unwrap();
    let authorization = format!(r#"OAuth oauth_consumer_key="{KEY}", oauth_token="{TOKEN}""#);
    if there.mood.loses > 0 {
        there.mood.loses -= 1;
        return Said::lost();
    }
    if there.mood.is_down {
        return Said::text(503, "<html>Service unavailable</html>");
    }
    if there.mood.busy.0 > 0 {
        there.mood.busy.0 -= 1;
        return Said::text(429, "Rate limit exceeded").with("Retry-After", &there.mood.busy.1.to_string());
    }
    if there.mood.refuses || asked.header("authorization") != Some(&authorization) {
        return Said::text(401, "invalid key");
    }
    let (path, query) = asked.target().split_once('?').unwrap_or((asked.target(), ""));
    let query: BTreeMap<&str, &str> = query.split('&').filter_map(|one| one.split_once('=')).collect();
    let parts: Vec<&str> = path.trim_start_matches("/1/").split('/').collect();
    let ok = |body: Value| Said::json(200, &body);
    match parts[..] {
        ["members", "me"] => {
            ok(json!({"id": ACCOUNT, "username": "brigadesync", "fullName": "Brigade (sync)"}))
        }
        ["members", "me", "boards"] => {
            let boards = there.boards.values().filter(|board| board["closed"] != true);
            ok(boards
                .map(|board| {
                    let mut one = picked(
                        board,
                        "id,name,shortUrl,idOrganization,idMemberCreator,organization",
                    );
                    let lists = board["lists"].as_array().unwrap().iter();
                    one["lists"] = lists.filter(|list| list["closed"] != true).cloned().collect();
                    one
                })
                .collect())
        }
        ["tokens", TOKEN] => ok(json!({"dateExpires": null, "permissions": [
            {"modelType": "Board", "idModel": "*", "read": true, "write": there.writes}]})),
        ["boards", id, ref more @ ..] => match there.boards.get(id) {
            Some(board) => of_board(&there, id, board, more, &query),
            None => Said::text(404, "The requested resource was not found."),
        },
        _ => Said::text(404, "Cannot GET"),
    }
}

fn picked(of: &Value, fields: &str) -> Value {
    let fields = fields.split(',').filter(|field| !of[*field].is_null());
    fields
        .map(|field| (field.to_owned(), of[field].clone()))
        .collect()
}

/// The newest `limit` of what is older than `before`, as Trello gives a page.
fn page(mut all: Vec<Value>, query: &BTreeMap<&str, &str>) -> Vec<Value> {
    all.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
    if let Some(before) = query.get("before") {
        all.retain(|one| one["id"].as_str().unwrap() < *before);
    }
    let limit = query
        .get("limit")
        .and_then(|limit| limit.parse().ok())
        .unwrap_or(50);
    all.truncate(1000.min(limit));
    all
}

fn of_board(there: &There, id: &str, board: &Value, more: &[&str], query: &BTreeMap<&str, &str>) -> Said {
    let fields = query.get("fields").copied().unwrap_or_default();
    match more {
        [] => {
            let nested = "lists,labels,members,memberships,organization,pluginData";
            Said::json(200, &picked(board, &format!("{fields},{nested}")))
        }
        ["memberships"] => Said::json(200, &board["memberships"]),
        ["actions"] => {
            let kinds: Vec<&str> = query["filter"].split(',').collect();
            let all = there.history[id].iter();
            let all = all.filter(|entry| kinds.contains(&entry["type"].as_str().unwrap()));
            // A creator that is asked for without fields comes whole, and one that is not asked for does not come.
            Said::json(200, &Value::Array(page(all.cloned().collect(), query)))
        }
        ["cards", which] => {
            let closed: Vec<&Value> = board["lists"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|list| list["closed"] == true)
                .collect();
            let is_visible = |card: &&Value| {
                card["closed"] != true && !closed.iter().any(|list| list["id"] == card["idList"])
            };
            let all = board["cards"].as_array().unwrap().iter();
            let cards: Vec<Value> = match *which {
                "visible" => all.filter(is_visible).cloned().collect(),
                "all" => all.cloned().collect(),
                _ => return Said::text(400, "invalid value for filter"),
            };
            let cards = page(cards, query);
            if *which == "visible" && there.longest.is_some_and(|most| cards.len() > most) {
                return Said::text(200, &" ".repeat(25 << 20));
            }
            let checklists = board["checklists"].as_array().cloned().unwrap_or_default();
            let cards = cards.iter().map(|card| {
                let mut one = picked(card, fields);
                if query.get("checklists") == Some(&"all") {
                    let of = checklists.iter().filter(|list| list["idCard"] == card["id"]);
                    one["checklists"] = of.cloned().collect();
                }
                for (what, asked) in NESTED {
                    if query.get(what) == Some(&asked) {
                        one[what] = card.get(what).cloned().unwrap_or(json!([]));
                    }
                }
                one
            });
            Said::json(200, &cards.collect())
        }
        _ => Said::text(404, "Cannot GET"),
    }
}
