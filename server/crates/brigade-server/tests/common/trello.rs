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
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::standin::{Asked, Said, StandIn};

/// The server's account there, and the member who made the board and looks after it.
pub const ACCOUNT: &str = "aaaaaaaaaaaaaaaaaaaaaa01";
pub const KIM: &str = "aaaaaaaaaaaaaaaaaaaaaa02";
/// A member who does not.
pub const DANA: &str = "aaaaaaaaaaaaaaaaaaaaaa03";
pub const KEY: &str = "KEY0MUST0NOT0LEAK";
pub const TOKEN: &str = "TOKEN0MUST0NOT0LEAK";
pub const SECRET: &str = "SECRET0MUST0NOT0LEAK";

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
    /// The same of what is to change something alone.
    pub busy_writes: (usize, u64),
    /// So many answers are lost on their way.
    pub loses: usize,
    /// The questions with this in their address alone cannot be answered.
    pub fails: Option<String>,
    /// The cards that it lets nobody change, by their ids.
    pub locked: Vec<String>,
    /// A list that is made only once its board has been answered: by its id.
    pub makes_late: Option<String>,
    /// The files that it gives to nobody, by their ids.
    pub withheld: Vec<String>,
    /// No file is answered until this is over.
    pub holds_files: bool,
    /// The largest file that it takes, where it is not 10 MB.
    pub takes_up_to: Option<usize>,
    /// Whoever asks where a card is right before a file goes there hears that it is on this board by now.
    pub moves: Option<String>,
    /// So many files are put on their cards without an answer that says so.
    pub says_nothing: usize,
}

/// What is there.
#[derive(Default)]
pub struct There {
    /// The boards that the account is on, by their ids, each as Trello answers it with all its cards.
    pub boards: BTreeMap<String, Value>,
    /// The history of each, the newest first.
    pub history: BTreeMap<String, Vec<Value>>,
    pub mood: Mood,
    /// Where it calls when something changes, for which board, as it was asked to.
    pub calls: Vec<Value>,
    /// What the token may do besides reading.
    pub writes: bool,
    /// The most cards that it gives in one answer before that is longer than the server reads: for a test of long ones.
    pub longest: Option<usize>,
    /// What the files on its cards and their smaller versions have in them, by their ids.
    pub bytes: BTreeMap<String, Vec<u8>>,
    made: u32,
    /// When something changed last, in milliseconds.
    last: u128,
}

impl There {
    /// An id that nothing has, newer than those before it.
    pub fn id(&mut self) -> String {
        self.made += 1;
        format!("6b40{:04x}0000000000000000", self.made)
    }

    fn entry(&mut self, board: &str, is: &str, by: &str, data: Value) {
        let date = format!(
            "2026-12-30T10:{:02}:{:02}.000Z",
            (self.made + 1) / 60 % 60,
            (self.made + 1) % 60
        );
        self.entry_at(board, is, by, data, &date);
    }

    fn entry_at(&mut self, board: &str, is: &str, by: &str, data: Value, date: &str) -> String {
        let id = self.id();
        let name = match by {
            KIM => "Kim Ortiz",
            DANA => "Dana Whitfield",
            _ => "Brigade",
        };
        let entry = json!({"id": id, "type": is, "date": date, "idMemberCreator": by, "data": data,
            "memberCreator": {"id": by, "fullName": name, "username": name.to_lowercase().replace(' ', "")}});
        self.history.entry(board.to_owned()).or_default().insert(0, entry);
        id
    }

    /// The time there, which is a millisecond later whenever something changes.
    fn now(&mut self) -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
        self.last = now.max(self.last + 1);
        let at = brigade_board::time::Instant {
            seconds: i64::try_from(self.last / 1000).unwrap(),
            nanos: u32::try_from(self.last % 1000).unwrap() * 1_000_000,
        };
        at.rfc3339()
    }

    /// Something on a card changed, which moves its time and its board's.
    fn moves_time(&mut self, board: &str, card: Option<&str>) -> String {
        let now = self.now();
        self.boards.get_mut(board).unwrap()["dateLastActivity"] = json!(now);
        if let Some(card) = card {
            self.card(board, card)["dateLastActivity"] = json!(now);
        }
        now
    }

    pub fn card(&mut self, board: &str, card: &str) -> &mut Value {
        let cards = self.boards.get_mut(board).unwrap()["cards"].as_array_mut();
        cards.unwrap().iter_mut().find(|one| one["id"] == card).unwrap()
    }

    /// The id of the card with that number.
    pub fn numbered(&self, board: &str, number: i64) -> String {
        let cards = self.boards[board]["cards"].as_array().unwrap();
        let card = cards.iter().find(|card| card["idShort"] == number).unwrap();
        card["id"].as_str().unwrap().to_owned()
    }

    /// The id of the list with that name.
    pub fn list_named(&self, board: &str, name: &str) -> String {
        let lists = self.boards[board]["lists"].as_array().unwrap();
        let list = lists.iter().find(|list| list["name"] == name).unwrap();
        list["id"].as_str().unwrap().to_owned()
    }

    /// The board of a card that the token may change.
    fn may_change(&self, card: &str) -> Option<String> {
        let only_looks = |of: &&Value| of["idMember"] == ACCOUNT && of["memberType"] == "observer";
        let mut members = { self.boards.values() }.flat_map(|board| board["memberships"].as_array().unwrap());
        if members.any(|one| only_looks(&one))
            || !self.writes
            || self.mood.locked.iter().any(|locked| locked == card)
        {
            return None;
        }
        let has = |board: &&String| {
            let cards = self.boards[*board]["cards"].as_array().unwrap();
            cards.iter().any(|one| one["id"] == card)
        };
        self.boards.keys().find(has).cloned()
    }

    fn told(&mut self, board: &str, card: &str) -> Value {
        let card = self.card(board, card).clone();
        json!({"card": picked(&card, "id,name,idShort,closed,idList"), "board": {"id": board}})
    }

    /// Somebody sets something of a card, such as `idList`, `name` or `closed`.
    pub fn set(&mut self, board: &str, card: &str, by: &str, field: &str, to: Value) {
        let had = std::mem::replace(&mut self.card(board, card)[field], to);
        let at = self.moves_time(board, Some(card));
        // The history has no entry for some of it.
        if ["idList", "name", "desc", "closed", "pos", "due"].contains(&field) {
            let mut data = self.told(board, card);
            data["old"] = json!({field: had});
            if field == "idList" {
                data["listAfter"] = json!({"id": self.card(board, card)["idList"]});
            }
            self.entry_at(board, "updateCard", by, data, &at);
        }
    }

    /// Somebody writes on a card. The answer is the comment's id.
    pub fn comment(&mut self, board: &str, card: &str, by: &str, text: &str) -> String {
        let mut data = self.told(board, card);
        data["text"] = json!(text);
        data["idCard"] = json!(card);
        self.counts(board, card, 1);
        let at = self.moves_time(board, Some(card));
        self.entry_at(board, "commentCard", by, data, &at)
    }

    /// Somebody changes a comment, or deletes it: neither is in the history.
    pub fn comment_again(&mut self, board: &str, card: &str, comment: &str, text: Option<&str>) {
        let at = self.moves_time(board, Some(card));
        let history = self.history.get_mut(board).unwrap();
        match text {
            Some(text) => {
                let entry = history.iter_mut().find(|entry| entry["id"] == comment).unwrap();
                entry["data"]["text"] = json!(text);
                entry["data"]["dateLastEdited"] = json!(at);
            }
            None => {
                history.retain(|entry| entry["id"] != comment);
                self.counts(board, card, -1);
            }
        }
    }

    /// The number of its comments, which stands on the front of a card.
    fn counts(&mut self, board: &str, card: &str, more: i64) {
        let badges = &mut self.card(board, card)["badges"];
        let had = badges["comments"].as_i64().unwrap_or(0);
        badges["comments"] = json!(had + more);
    }

    /// Somebody or something comes onto a card, or goes off it. The answer is false where that is so already.
    pub fn turns(
        &mut self,
        (board, card): (&str, &str),
        by: &str,
        (kind, id): (&str, &str),
        is_on: bool,
    ) -> bool {
        let all = self.card(board, card)[kind].as_array_mut().unwrap();
        let had = all.iter().position(|one| one == id);
        match had {
            None if is_on => all.push(json!(id)),
            Some(at) if !is_on => drop(all.remove(at)),
            _ => return false,
        }
        let at = self.moves_time(board, Some(card));
        if kind == "idMembers" {
            let mut data = self.told(board, card);
            data["idMember"] = json!(id);
            let is = if is_on {
                "addMemberToCard"
            } else {
                "removeMemberFromCard"
            };
            self.entry_at(board, is, by, data, &at);
        }
        true
    }

    /// Somebody attaches a file to a card, of which there is a smaller version where `small` has one. The answer is its id.
    pub fn attach(
        &mut self,
        (board, card): (&str, &str),
        by: &str,
        (name, bytes): (&str, &[u8]),
        small: Option<&[u8]>,
    ) -> String {
        let id = self.id();
        self.bytes.insert(id.clone(), bytes.to_vec());
        let previews: Vec<Value> = { small.into_iter() }
            .map(|small| {
                let of = self.id();
                self.bytes.insert(of.clone(), small.to_vec());
                json!({"id": of, "bytes": small.len(), "width": 600, "height": 400})
            })
            .collect();
        self.hangs(
            (board, card),
            by,
            true,
            json!({"id": id, "name": name, "fileName": name, "bytes": bytes.len(),
            "idMember": by, "isUpload": true, "isMalicious": false, "previews": previews}),
        );
        id
    }

    /// Something is attached to a card, or taken off it: the one of that id.
    pub fn hangs(&mut self, (board, card): (&str, &str), by: &str, is_on: bool, mut one: Value) {
        let at = self.moves_time(board, Some(card));
        if is_on {
            one["date"] = json!(at);
        }
        let id = one["id"].clone();
        let of = self.card(board, card);
        if of["attachments"].is_null() {
            of["attachments"] = json!([]);
        }
        let all = of["attachments"].as_array_mut().unwrap();
        all.retain(|had| had["id"] != id);
        if is_on {
            all.push(one);
        }
        let count = all.len();
        of["badges"]["attachments"] = json!(count);
        let mut data = self.told(board, card);
        data["attachment"] = json!({"id": id});
        let is = if is_on {
            "addAttachmentToCard"
        } else {
            "deleteAttachmentFromCard"
        };
        self.entry_at(board, is, by, data, &at);
    }

    /// Somebody makes a card. The answer is its id.
    pub fn make(&mut self, board: &str, list: &str, by: &str, name: &str) -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        self.made += 1;
        let id = format!("{now:08x}{:016x}", self.made);
        let all = self.boards.get_mut(board).unwrap()["cards"]
            .as_array_mut()
            .unwrap();
        let number = all
            .iter()
            .filter_map(|card| card["idShort"].as_i64())
            .max()
            .unwrap_or(0)
            + 1;
        let last = all
            .iter()
            .filter_map(|card| card["pos"].as_f64())
            .fold(0.0, f64::max);
        all.push(
            json!({"id": id, "name": name, "desc": "", "closed": false, "idList": list, "idShort": number,
            "idLabels": [], "idMembers": [], "pos": last + 65536.0, "due": null, "dueComplete": false,
            "shortUrl": "https://trello.com/c/MadeUp", "badges": {"attachments": 0}, "cardRole": null,
            "isTemplate": false, "mirrorSourceId": null}),
        );
        let at = self.moves_time(board, Some(&id));
        let data = self.told(board, &id);
        self.entry_at(board, "createCard", by, data, &at);
        id
    }

    /// Somebody deletes a card: what the history had of it goes with it.
    pub fn delete(&mut self, board: &str, card: &str, by: &str) {
        let data = json!({"card": {"id": card, "idShort": self.card(board, card)["idShort"]}, "board": {"id": board}});
        let cards = self.boards.get_mut(board).unwrap()["cards"].as_array_mut();
        cards.unwrap().retain(|one| one["id"] != card);
        let history = self.history.get_mut(board).unwrap();
        history.retain(|entry| entry["data"]["card"]["id"] != card);
        let at = self.moves_time(board, None);
        self.entry_at(board, "deleteCard", by, data, &at);
    }

    /// Somebody moves a card to another board that the account is on.
    pub fn moves_to(&mut self, board: &str, card: &str, (to, list): (&str, &str), by: &str) {
        let mut data = self.told(board, card);
        data["boardTarget"] = json!({"id": to});
        let mut moved = self.card(board, card).clone();
        moved["idList"] = json!(list);
        let cards = self.boards.get_mut(board).unwrap()["cards"].as_array_mut();
        cards.unwrap().retain(|one| one["id"] != card);
        let cards = self.boards.get_mut(to).unwrap()["cards"].as_array_mut();
        cards.unwrap().push(moved);
        let at = self.moves_time(board, None);
        self.entry_at(board, "moveCardFromBoard", by, data, &at);
        let at = self.moves_time(to, Some(card));
        let data = self.told(to, card);
        self.entry_at(to, "moveCardToBoard", by, data, &at);
    }

    /// Somebody takes the account off a board. Where that is not open to all, it is as if it were not there.
    pub fn take_off(&mut self, board: &str) -> Value {
        self.boards.remove(board).unwrap()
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
        for (name, is) in [
            ("trello-api-key", KEY),
            ("trello-token", TOKEN),
            ("trello-api-secret", SECRET),
        ] {
            std::fs::write(directory.join(name), is).unwrap();
        }
        json!({"mail_address": "brigade@example.com", "api_key_file": directory.join("trello-api-key"),
            "token_file": directory.join("trello-token"),
            "api_secret_file": directory.join("trello-api-secret"), "stand_in": self.stand_in.url})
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
    while asked.target().contains("/download/") && there.lock().unwrap().mood.holds_files {
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut there = there.lock().unwrap();
    let authorization = format!(r#"OAuth oauth_consumer_key="{KEY}", oauth_token="{TOKEN}""#);
    if there.mood.loses > 0 {
        there.mood.loses -= 1;
        return Said::lost();
    }
    if there.mood.is_down {
        return Said::text(503, "<html>Service unavailable</html>");
    }
    let is_it = |of: &String| asked.target().contains(of.as_str());
    if there.mood.fails.as_ref().is_some_and(is_it) {
        return Said::text(503, "<html>Service unavailable</html>");
    }
    if there.mood.busy.0 > 0 {
        there.mood.busy.0 -= 1;
        return Said::text(429, "Rate limit exceeded").with("Retry-After", &there.mood.busy.1.to_string());
    }
    if there.mood.busy_writes.0 > 0 && !asked.named().starts_with("GET ") {
        there.mood.busy_writes.0 -= 1;
        let wait = there.mood.busy_writes.1.to_string();
        return Said::text(429, "Rate limit exceeded").with("Retry-After", &wait);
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
            let boards = there.boards.values();
            assert_eq!((query["filter"], query["lists"]), ("all", "all"));
            ok(boards
                .map(|board| {
                    let mut one = picked(
                        board,
                        "id,name,shortUrl,idOrganization,idMemberCreator,organization,closed,dateLastActivity",
                    );
                    one["lists"] = board["lists"].clone();
                    one
                })
                .collect())
        }
        ["tokens", TOKEN] => ok(json!({"dateExpires": null, "permissions": [
            {"modelType": "Board", "idModel": "*", "read": true, "write": there.writes}]})),
        ["tokens", TOKEN, "webhooks"] => ok(Value::Array(there.calls.clone())),
        ["webhooks"] if asked.named().starts_with("POST ") => {
            let board = query["idModel"];
            let at = query["callbackURL"].replace("%3A", ":").replace("%2F", "/");
            let is_there = |one: &Value| one["idModel"] == board && one["callbackURL"] == at;
            if there.calls.iter().any(is_there) {
                return Said::text(
                    400,
                    "A webhook with that callback, model, and token already exists",
                );
            }
            let id = there.id();
            let one = json!({"id": id, "idModel": board, "callbackURL": at, "active": true});
            there.calls.push(one.clone());
            ok(one)
        }
        ["webhooks", id] if asked.named().starts_with("DELETE ") => {
            there.calls.retain(|one| one["id"] != id);
            ok(json!({"_value": null}))
        }
        ["cards", id] if asked.named().starts_with("PUT ") => {
            let Some(board) = there.may_change(id) else {
                return Said::text(401, "unauthorized card permission requested");
            };
            let body: BTreeMap<String, Value> = serde_json::from_str(asked.body()).unwrap();
            let is_there = |kind: &str, of: &Value| {
                let all = there.boards[&board][kind].as_array().unwrap();
                all.iter().any(|one| one["id"] == *of)
            };
            let known = body.iter().all(|(field, to)| match field.as_str() {
                "idList" => is_there("lists", to),
                "idLabels" => to.as_array().unwrap().iter().all(|one| is_there("labels", one)),
                "idMembers" => to.as_array().unwrap().iter().all(|one| is_there("members", one)),
                "name" => !to.as_str().unwrap().is_empty() && to.as_str().unwrap().len() <= 16384,
                "desc" => to.as_str().unwrap().len() <= 16384,
                "pos" => to.is_f64(),
                "closed" | "dueComplete" => to.is_boolean(),
                _ => false,
            });
            if !known {
                return Said::text(400, "invalid value for a field");
            }
            for (field, to) in body {
                if there.card(&board, id)[&field] != to {
                    there.set(&board, id, ACCOUNT, &field, to);
                }
            }
            ok(json!({"id": id}))
        }
        ["cards", id, kind @ ("idMembers" | "idLabels"), ref more @ ..]
            if !asked.named().starts_with("GET ") =>
        {
            let Some(board) = there.may_change(id) else {
                return Said::text(401, "unauthorized card permission requested");
            };
            let is_on = asked.named().starts_with("POST ");
            let who = match more {
                [who] if !is_on => (*who).to_owned(),
                [] if is_on => asked.json()["value"].as_str().unwrap().to_owned(),
                _ => return Said::text(404, "Cannot do that"),
            };
            let all = if kind == "idMembers" { "members" } else { "labels" };
            let mut known = there.boards[&board][all].as_array().unwrap().iter();
            if !known.any(|one| one["id"] == who) || !there.turns((&board, id), ACCOUNT, (kind, &who), is_on)
            {
                return Said::text(400, "invalid value for value");
            }
            ok(json!([]))
        }
        ["cards", id, "actions", "comments"] if asked.named().starts_with("POST ") => {
            let Some(board) = there.may_change(id) else {
                return Said::text(401, "unauthorized card permission requested");
            };
            let body: Value = serde_json::from_str(asked.body()).unwrap();
            let id = there.comment(&board, id, ACCOUNT, body["text"].as_str().unwrap());
            ok(json!({"id": id}))
        }
        ["cards", card] if query.get("fields") == Some(&"idBoard,closed") => {
            assert!(query["attachments"] == "true" && query["attachment_fields"].contains("isUpload"));
            let is_it = |(id, board): (&String, &Value)| {
                let mut cards = board["cards"].as_array().unwrap().iter();
                Some((id.clone(), cards.find(|one| one["id"] == card)?.clone()))
            };
            let Some((board, card)) = there.boards.iter().find_map(is_it) else {
                return Said::text(404, "The requested resource was not found.");
            };
            let all = Some(&card["attachments"]).filter(|all| !all.is_null()).cloned();
            ok(json!({
                "id": card["id"], "closed": card["closed"] == true, "attachments": all.unwrap_or(json!([])),
                "idBoard": there.mood.moves.clone().unwrap_or(board),
            }))
        }
        ["cards", card, "attachments"] if asked.named().starts_with("POST ") => {
            let (parts, kind) = form(asked);
            let text = |name: &str| {
                parts
                    .get(name)
                    .map(|part| String::from_utf8(part.clone()).unwrap())
            };
            assert_eq!(text("setCover").as_deref(), Some("false"), "it is nobody's cover");
            let (name, bytes) = (text("name").unwrap(), &parts["file"]);
            if bytes.len() > there.mood.takes_up_to.unwrap_or(10 << 20) {
                return Said::text(413, "File too large");
            }
            let Some(board) = there.may_change(card) else {
                return Said::text(401, "unauthorized card permission requested");
            };
            let id = there.attach((&board, card), ACCOUNT, (&name, bytes), None);
            if there.mood.says_nothing > 0 {
                there.mood.says_nothing -= 1;
                return Said::lost();
            }
            let all = there.card(&board, card)["attachments"].clone();
            let one = all.as_array().unwrap().iter().find(|one| one["id"] == id);
            let mut one = one.unwrap().clone();
            one["mimeType"] = json!(kind);
            ok(one)
        }
        ["cards", card, "attachments", id] if asked.named().starts_with("DELETE ") => {
            let Some(board) = there.may_change(card) else {
                return Said::text(401, "unauthorized card permission requested");
            };
            let hangs = |all: &Value| {
                all.as_array()
                    .is_some_and(|all| all.iter().any(|one| one["id"] == id))
            };
            if !hangs(&there.card(&board, card)["attachments"]) {
                return Said::text(404, "The requested resource was not found.");
            }
            there.hangs((&board, card), ACCOUNT, false, json!({"id": id}));
            ok(json!({"limits": {}}))
        }
        ["cards", card, "attachments", ref more @ ..] => {
            if let ([id], Some(&"previews")) = (more, query.get("fields")) {
                let mut cards = there
                    .boards
                    .values()
                    .flat_map(|board| board["cards"].as_array().unwrap());
                let card = cards.find(|one| one["id"] == card);
                let hang = card.and_then(|card| {
                    card["attachments"]
                        .as_array()?
                        .iter()
                        .find(|one| one["id"] == *id)
                });
                return match hang {
                    Some(one) => ok(json!({"id": id, "previews": one["previews"]})),
                    None => Said::text(404, "The requested resource was not found."),
                };
            }
            if more
                .first()
                .is_some_and(|id| there.mood.withheld.iter().any(|one| one == id))
            {
                return Said::text(401, "unauthorized permission requested");
            }
            let (id, of) = match more {
                [id, "download", _] => (*id, *id),
                [id, "previews", small, "download", _] => (*id, *small),
                _ => return Said::text(404, "Cannot GET"),
            };
            let mut cards = there
                .boards
                .values()
                .flat_map(|board| board["cards"].as_array().unwrap());
            let card = cards.find(|one| one["id"] == card);
            let mut hang = card
                .into_iter()
                .flat_map(|card| card["attachments"].as_array().into_iter().flatten());
            let is_there = hang.any(|one| one["id"] == id);
            match there.bytes.get(of).filter(|_| is_there) {
                Some(bytes) => Said::bytes(bytes),
                None => Said::text(404, "The requested resource was not found."),
            }
        }
        ["cards", id] => {
            let of = there.boards.iter().find_map(|(board, of)| {
                let card = of["cards"].as_array()?.iter().find(|card| card["id"] == id)?;
                Some((board, whole(of, card, &query)))
            });
            let Some((board, mut card)) = of else {
                return Said::text(404, "The requested resource was not found.");
            };
            let kinds: Vec<&str> = query["actions"].split(',').collect();
            let said = there.history[board].iter();
            let said = said.filter(|entry| entry["data"]["card"]["id"] == id);
            card["idBoard"] = json!(board);
            card["actions"] = said
                .filter(|entry| kinds.contains(&entry["type"].as_str().unwrap()))
                .cloned()
                .collect();
            ok(card)
        }
        ["boards", id, ref more @ ..] => match there.boards.get(id) {
            Some(board) => of_board(&there, id, board, more, &query),
            None => Said::text(404, "The requested resource was not found."),
        },
        _ => Said::text(404, "Cannot GET"),
    }
}

/// The parts of a form by their names, and the kind that its file is said to be of.
fn form(asked: &Asked) -> (BTreeMap<String, Vec<u8>>, String) {
    let kind = asked.header("content-type").unwrap();
    let boundary = kind.strip_prefix("multipart/form-data; boundary=").unwrap();
    let find = |all: &[u8], what: &[u8]| all.windows(what.len()).position(|some| some == what);
    let (between, mut rest) = (format!("\r\n--{boundary}"), asked.bytes());
    let (mut parts, mut kind) = (BTreeMap::new(), String::new());
    rest = rest.strip_prefix(&between.as_bytes()[2..]).unwrap();
    while let Some(part) = rest.strip_prefix(b"\r\n") {
        let end = find(part, between.as_bytes()).unwrap();
        let head = find(part, b"\r\n\r\n").unwrap();
        let says = std::str::from_utf8(&part[..head]).unwrap();
        let name = says.split_once("; name=\"").unwrap().1.split_once('"').unwrap().0;
        if let Some((_, is)) = says.split_once("Content-Type: ") {
            is.clone_into(&mut kind);
        }
        parts.insert(name.to_owned(), part[head + 4..end].to_vec());
        rest = &part[end + between.len()..];
    }
    assert_eq!(rest, b"--\r\n");
    (parts, kind)
}

/// A card with what it was asked with.
fn whole(board: &Value, card: &Value, query: &BTreeMap<&str, &str>) -> Value {
    let mut one = picked(card, query.get("fields").copied().unwrap_or_default());
    if query.get("checklists") == Some(&"all") {
        let checklists = board["checklists"].as_array().into_iter().flatten();
        let of = checklists.filter(|list| list["idCard"] == card["id"]);
        one["checklists"] = of.cloned().collect();
    }
    for (what, asked) in NESTED {
        if query.get(what) == Some(&asked) {
            one[what] = card.get(what).cloned().unwrap_or(json!([]));
        }
    }
    // One of whose card only the number of its files was made up says no more of them.
    if query.get("attachments") == Some(&"true") && !card["attachments"].is_null() {
        one["attachments"] = card["attachments"].clone();
    }
    one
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
    match more {
        [] => {
            let nested = "lists,labels,members,memberships,organization,pluginData";
            let mut answer = picked(board, &format!("{},{nested}", query["fields"]));
            if let Some(late) = &there.mood.makes_late {
                let lists = answer["lists"].as_array_mut().unwrap();
                lists.retain(|list| list["id"] != late.as_str());
            }
            Said::json(200, &answer)
        }
        ["memberships"] => Said::json(200, &board["memberships"]),
        ["actions"] => {
            let kinds: Vec<&str> = query["filter"].split(',').collect();
            let all = there.history[id].iter();
            let since = query.get("since").copied().unwrap_or_default();
            let all = all.filter(|entry| {
                kinds.contains(&entry["type"].as_str().unwrap())
                    && entry["date"].as_str().is_none_or(|date| date > since)
            });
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
            let cards = cards.iter().map(|card| whole(board, card, query));
            Said::json(200, &cards.collect())
        }
        _ => Said::text(404, "Cannot GET"),
    }
}
