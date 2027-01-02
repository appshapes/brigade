//! A stand-in for Atlassian: for the site, for what gives a pass, and for Jira itself with the made-up spaces of `brigade-connect`.
//!
//! It answers as a real one did (`.context/plans/jira-sync.md`, section 12), and gives no more than it was asked for: an issue has the
//! fields that the question names, and a page is short. A question that names no space or no issue of its own gets no answer.
//!
//! Every secret here is an obvious fake.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use brigade_board::time::Instant as Moment;

use serde_json::{Value, json};

use super::standin::{Asked, Said, StandIn};

pub const SITE: &str = "00000000-0000-4000-8000-000000000001";
pub const SECRET: &str = "FAKE-SECRET-MUST-NOT-LEAK";
pub const ACCOUNT: &str = "account-brigade";

/// How many things are on a page, whatever more was asked for.
const ON_A_PAGE: usize = 4;

/// The rights that the account can have in a space and that are asked for.
const RIGHTS: [&str; 7] = [
    "ADMINISTER_PROJECTS",
    "EDIT_ISSUES",
    "ADD_COMMENTS",
    "TRANSITION_ISSUES",
    "SCHEDULE_ISSUES",
    "ASSIGN_ISSUES",
    "CREATE_ISSUES",
];

/// What can be filled in on an issue as it is. The resolution is not among it: a step alone takes that.
const TAKES: [&str; 5] = ["summary", "description", "duedate", "fixVersions", "assignee"];

/// What can be asked of the history here: it has more, such as what a comment said that somebody deleted.
const HISTORY: [&str; 3] = ["summary", "description", "assignee"];

/// The right of an id to change the order of issues, which is one of its own.
pub const RANKS: &str = "write:issue:jira-software";

/// The field that the made-up spaces have the rank in.
const RANK: &str = "customfield_10019";

fn rank_of(issue: &Value) -> String {
    let rank = issue["fields"][RANK].as_str().unwrap();
    rank.trim_start_matches("0|").trim_end_matches(':').to_owned()
}

/// A rank between two, the second of which can be none for the end.
fn between(lo: &str, mut hi: Option<&str>) -> String {
    let at = |rank: &str, nth: usize| rank.chars().nth(nth).map_or(0, |one| one.to_digit(36).unwrap());
    let mut rank = String::new();
    for nth in 0.. {
        let (low, high) = (at(lo, nth), hi.map_or(36, |hi| at(hi, nth)));
        let is = if high > low + 1 { (low + high) / 2 } else { low };
        rank.push(char::from_digit(is, 36).unwrap());
        if is > low {
            break;
        }
        hi = hi.filter(|_| high == low);
    }
    rank
}

/// One made-up space.
pub struct Space {
    about: Value,
    statuses: Value,
    versions: Vec<Value>,
    issues: Vec<Value>,
    /// All comments of an issue, by its id, where not all come with it: the oldest first.
    comments: BTreeMap<String, Vec<Value>>,
    /// The text of a comment in the older form, by its id, where that is not its words alone.
    older: BTreeMap<String, Value>,
    /// The issues that somebody changed since the test began, each with when.
    changed: BTreeMap<String, Instant>,
    /// The steps that are open from where an issue stands, by its id, each with what its form asks for.
    steps: BTreeMap<String, Vec<Value>>,
    /// Who changed the title or the text of an issue, by its id, and what it was: the newest first.
    history: BTreeMap<String, Vec<Value>>,
    /// How often something was changed in it.
    times: u32,
    /// What the account put on the issues that it made, each with the id of its issue and with when.
    made: Vec<(String, Value, Instant)>,
    /// How many issues were moved away of which it does not say so yet.
    moved: i64,
    /// Whether the account cannot open it any more.
    is_shut: bool,
}

/// What is there, and how it is in a test.
#[derive(Default)]
pub struct There {
    spaces: Vec<Space>,
    /// How many passes were given: the last one alone is taken.
    passes: usize,
    /// For how many seconds a pass is good.
    pub lasts: u64,
    /// What the next questions to Jira get in place of an answer, the first one first.
    pub says: Vec<Said>,
    /// What is answered with 401 whoever asks, by a part of the path.
    pub closed: Option<&'static str>,
    /// The same for 404.
    pub missing: Option<&'static str>,
    /// The same for 503.
    pub down: Option<&'static str>,
    /// The same for a question after this issue alone.
    pub down_for: Option<&'static str>,
    /// By how many seconds it is later there than here.
    pub ahead: i64,
    /// The bytes of the files, by `content` or `thumbnail` and their ids.
    pub files: BTreeMap<String, Vec<u8>>,
    /// An address that is given in place of a file's bytes.
    pub sends_on: Option<String>,
    /// The issues that are left out of the next answer that they would be in.
    pub left_out: Vec<&'static str>,
    /// Whether the secret is not taken any more.
    pub is_refused: bool,
    /// Whether the account has the rights of an admin in every space.
    pub administers: bool,
    /// The one right to change work that the account does not have, in every space, or [`RANKS`] that the id does not have.
    pub lacks: Option<&'static str>,
    /// The account of somebody whom it lets have no work.
    pub lets_not: Option<&'static str>,
    /// Whether the id may write at all.
    pub writes: bool,
    /// What the next things that it is told get in place of being done, the first one first.
    pub refuses: Vec<Said>,
    /// So many of them are done, and no answer comes.
    pub loses: usize,
    /// What a new issue wants filled in beside its title, by its name, and whom it is given to when nobody says it.
    pub wants: Option<&'static str>,
    pub gives_to: Option<&'static str>,
    /// Where the next issues are that the account makes, once it has the answer: in that space by now, or in none. The first one first.
    pub leaves: Vec<Option<usize>>,
    /// So many more searches do not find what the account made.
    pub finds_late: usize,
    /// What somebody writes into an issue in the moment before the next title or text from here is taken, one after the other.
    pub writes_before: Vec<Value>,
    /// Whether what it is told to do has no answer for now.
    pub holds: bool,
    /// How many of the next counts of a space are one too many.
    pub too_many: usize,
    /// The same for the pages of an issue's comments.
    pub too_many_notes: usize,
}

pub struct Jira {
    pub stand_in: StandIn,
    there: Arc<Mutex<There>>,
}

impl Space {
    /// The space in that directory of `brigade-connect/testdata/spaces`.
    fn of(name: &str) -> Self {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../brigade-connect/testdata/spaces");
        let read = |file: &str| -> Option<Value> {
            let text = fs::read_to_string(directory.join(name).join(file)).ok()?;
            Some(serde_json::from_str(&text).unwrap())
        };
        let all = |kind: &str, of: &str| -> Vec<Value> {
            let pages = (1..).map_while(|nth| read(&format!("{kind}-{nth}.json")));
            pages
                .flat_map(|page| page[of].as_array().unwrap().clone())
                .collect()
        };
        let issues = all("issues", "issues");
        let (mut comments, mut older) = (BTreeMap::new(), BTreeMap::new());
        for issue in &issues {
            let number = issue["key"].as_str().unwrap().rsplit_once('-').unwrap().1;
            for note in all(&format!("named-{number}"), "comments") {
                older.insert(note["id"].as_str().unwrap().to_owned(), note["body"].clone());
            }
            let mut notes = all(&format!("comments-{number}"), "comments");
            if notes.is_empty() {
                continue;
            }
            let with_it = issue["fields"]["comment"]["comments"].as_array().unwrap();
            let had: Vec<Value> = notes.iter().map(|note| note["id"].clone()).collect();
            notes.extend(with_it.iter().filter(|note| !had.contains(&note["id"])).cloned());
            notes.sort_by_key(|note| note["created"].as_str().unwrap().to_owned());
            comments.insert(issue["id"].as_str().unwrap().to_owned(), notes);
        }
        Self {
            about: read("space.json").unwrap(),
            statuses: read("statuses.json").unwrap(),
            versions: all("versions", "values"),
            issues,
            comments,
            older,
            changed: BTreeMap::new(),
            steps: BTreeMap::new(),
            history: BTreeMap::new(),
            times: 0,
            made: Vec::new(),
            moved: 0,
            is_shut: false,
        }
    }

    /// An issue by its key.
    fn issue(&mut self, key: &str) -> &mut Value {
        let mut issues = self.issues.iter_mut();
        issues.find(|issue| issue["key"] == key).unwrap()
    }

    /// Somebody does something to an issue, by its id.
    fn edits(&mut self, (by, id): (&str, &str), minutes: u64, does: impl FnOnce(&mut Value)) {
        let issue = { self.issues.iter_mut() }.find(|issue| issue["id"] == id);
        let fields = &mut issue.unwrap()["fields"];
        let was = HISTORY.map(|name| (name, fields[name].clone()));
        does(fields);
        // Jira says it to a thousandth of a second, and two changes never have one time.
        self.times += 1;
        for (name, was) in was.into_iter().filter(|(name, was)| fields[name] != *was) {
            let was = match &was {
                Value::String(_) | Value::Null => was,
                who if name == "assignee" => who["displayName"].clone(),
                text => json!(words_of(text)),
            };
            let change = json!({"id": format!("88{}", self.times), "created": now() * 1000 + i64::from(self.times % 1_000),
                "author": {"accountId": by, "displayName": "Kim of the quay", "emailAddress": "kim@quay.example"},
                "items": [{"field": name, "fieldId": name, "fieldtype": "jira", "fromString": was, "toString": "…"}]});
            self.history.entry(id.to_owned()).or_default().insert(0, change);
        }
        fields["updated"] = json!(now_there().replace(".000", &format!(".{:03}", self.times % 1_000)));
        let at = Instant::now().checked_sub(Duration::from_secs(minutes * 60));
        self.changed.insert(id.to_owned(), at.unwrap());
        self.has_changed(0);
    }

    /// Says that so many more issues are there, and when one of them was changed last: an issue that is no more changes that for the others.
    fn has_changed(&mut self, more: i64) {
        let insight = &mut self.about["insight"];
        let total = insight["totalIssueCount"].as_i64().unwrap();
        insight["totalIssueCount"] = (total + more - std::mem::take(&mut self.moved)).into();
        self.times += 1;
        insight["lastIssueUpdateTime"] = format!("2026-12-29T15:12:09.{:03}+0000", self.times).into();
    }

    /// All comments of one of its issues.
    fn notes(&self, id: &str) -> Option<Vec<Value>> {
        let issue = self.issues.iter().find(|issue| issue["id"] == id)?;
        let with_it = issue["fields"]["comment"]["comments"].as_array()?;
        let mut all = self.comments.get(id).cloned().unwrap_or_default();
        let had: Vec<Value> = all.iter().map(|note| note["id"].clone()).collect();
        all.extend(with_it.iter().filter(|note| !had.contains(&note["id"])).cloned());
        Some(all)
    }

    /// The same in the older form, in which a picture or a file stands by its name.
    fn notes_named(&self, id: &str) -> Option<Vec<Value>> {
        let mut notes = self.notes(id)?;
        for note in &mut notes {
            let older = self.older.get(note["id"].as_str().unwrap());
            note["body"] = older.cloned().unwrap_or_else(|| json!(words_of(&note["body"])));
            if note["unread"] == true {
                note["body"] = Value::Null;
            }
        }
        Some(notes)
    }

    pub fn id(&self) -> u64 {
        self.about["id"].as_str().unwrap().parse().unwrap()
    }
}

/// The words of a text, and the names of its pictures.
fn words_of(body: &Value) -> String {
    let own = body["text"].as_str().map(str::to_owned);
    let name = body["attrs"]["alt"]
        .as_str()
        .map(|name| format!("!{name}|width=40!"));
    let inner = body["content"].as_array().into_iter().flatten().map(words_of);
    own.into_iter()
        .chain(name)
        .chain(inner)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The value of a member of the query.
fn of_query<'a>(asked: &'a Asked, name: &str) -> Option<&'a str> {
    let (_, query) = asked.target().split_once('?')?;
    let mut members = query.split('&').filter_map(|member| member.split_once('='));
    members.find(|(is, _)| *is == name).map(|(_, value)| value)
}

/// Whether a space is of a kind that was asked for.
fn is_of_kind(asked: &Asked, about: &Value) -> bool {
    let mut kinds = of_query(asked, "typeKey").unwrap().split(',');
    kinds.any(|kind| about["projectTypeKey"] == kind)
}

/// A page of a list that is asked for with `startAt`.
fn page(asked: &Asked, all: &[Value], of: &str) -> Said {
    let from: usize = of_query(asked, "startAt").unwrap().parse().unwrap();
    let some: Vec<&Value> = all.iter().skip(from).take(ON_A_PAGE).collect();
    let is_last = from + some.len() >= all.len();
    let mut body = json!({"startAt": from, "maxResults": ON_A_PAGE, "total": all.len()});
    body[of] = json!(some);
    if of == "values" {
        body["isLast"] = is_last.into();
    }
    Said::json(200, &body)
}

/// Now, as Jira writes it.
pub fn now_there() -> String {
    written(now())
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_secs()).unwrap()
}

/// A time as HTTP writes it.
fn date(seconds: i64) -> String {
    let text = Moment { seconds, nanos: 0 }.rfc3339();
    let (day, time) = text.split_once('T').unwrap();
    let parts: Vec<&str> = day.split('-').collect();
    let months = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let month = (parts[1].parse::<usize>().unwrap() - 1) * 3;
    // Nobody reads the day of the week.
    let month = &months[month..month + 3];
    format!("Fri, {} {month} {} {} GMT", parts[2], parts[0], &time[..8])
}

/// A moment, as Jira writes it.
fn written(seconds: i64) -> String {
    Moment { seconds, nanos: 0 }.rfc3339().replace('Z', ".000+0000")
}

/// An issue was finished as long ago as it was on 2027-01-02, for which the made-up spaces were written: what is done leaves the lists after
/// some days, and the server reads the clock.
fn is_as_old(issue: &mut Value) {
    let since = &mut issue["fields"]["statuscategorychangedate"];
    if let Some(text) = since.as_str() {
        let (time, zone) = text.split_at(text.len() - 2);
        let was = Moment::parse(&format!("{time}:{zone}")).unwrap();
        let then = Moment::parse("2027-01-02T09:00:00Z").unwrap();
        *since = json!(written(was.seconds + now() - then.seconds));
    }
}

/// An issue goes to another status.
fn goes_to(fields: &mut Value, status: &Value) {
    if fields["status"]["statusCategory"]["key"] != status["statusCategory"]["key"] {
        fields["statuscategorychangedate"] = json!(now_there());
    }
    fields["status"] = status.clone();
}

/// Whether a text is one that Jira takes, of those that we write: as the real one answered (`.context/plans/jira-sync.md`, section 12).
fn is_text(text: &Value) -> bool {
    text["type"] == "doc" && text["version"] == 1 && text["content"].is_array() && is_taken(text)
}

fn is_taken(of: &Value) -> bool {
    let is = |of: &Value| of["type"].as_str().unwrap_or_default().to_owned();
    let inner: Vec<&Value> = of["content"].as_array().into_iter().flatten().collect();
    let (words, blocks) = (
        ["text", "hardBreak"],
        ["paragraph", "bulletList", "orderedList", "codeBlock"],
    );
    let takes: Vec<&str> = match is(of).as_str() {
        "doc" => { blocks.into_iter() }
            .chain(["taskList", "heading", "blockquote", "rule", "table"])
            .collect(),
        "paragraph" | "heading" | "taskItem" => words.to_vec(),
        "codeBlock" => vec!["text"],
        "bulletList" | "orderedList" => vec!["listItem"],
        "taskList" => vec!["taskItem", "taskList"],
        "listItem" => blocks.into_iter().chain(["taskList"]).collect(),
        "blockquote" => blocks.to_vec(),
        "table" => vec!["tableRow"],
        "tableRow" => vec!["tableHeader", "tableCell"],
        "tableHeader" | "tableCell" => vec!["paragraph"],
        "hardBreak" | "rule" => Vec::new(),
        "text" => {
            let marks: Vec<String> = { of["marks"].as_array().into_iter().flatten() }.map(is).collect();
            let is_alone = |mark: &String| ["code", "link"].contains(&mark.as_str());
            let is_code = marks.iter().any(|mark| mark == "code");
            return of["text"].as_str().is_some_and(|text| !text.is_empty())
                && (!is_code || marks.iter().all(is_alone));
        }
        _ => return false,
    };
    { inner.iter() }.all(|one| takes.contains(&is(one).as_str()) && is_taken(one))
}

fn issue_of<'a>(space: &'a Space, id: &str) -> &'a Value {
    space.issues.iter().find(|issue| issue["id"] == id).unwrap()
}

/// An issue with the fields that were asked for alone.
fn only(issue: &Value, fields: &Value) -> Value {
    let named: Vec<&str> = { fields.as_array().unwrap().iter() }
        .map(|name| name.as_str().unwrap())
        .collect();
    let mut issue = json!({"id": issue["id"], "key": issue["key"], "fields": issue["fields"]});
    issue["fields"].as_object_mut().unwrap().retain(|name, _| {
        (named.contains(&"*all") || named.contains(&name.as_str()))
            && !named.contains(&format!("-{name}").as_str())
    });
    issue
}

impl There {
    fn space(&self, id: &str) -> Option<&Space> {
        let mut open = self.spaces.iter().filter(|space| !space.is_shut);
        open.find(|space| space.about["id"] == id)
    }

    fn pass(&self) -> String {
        format!("FAKE-PASS-{}-MUST-NOT-LEAK", self.passes)
    }

    fn answer(&mut self, asked: &Asked) -> Said {
        let named = asked.named();
        match named.as_str() {
            "GET /_edge/tenant_info" => return Said::json(200, &json!({"cloudId": SITE})),
            "POST /oauth/token" if self.is_refused => {
                return Said::json(
                    401,
                    &json!({"error": "access_denied", "error_description": "Unauthorized"}),
                );
            }
            "POST /oauth/token" => {
                assert!(asked.body().ends_with(&format!("client_secret={SECRET}")));
                self.passes += 1;
                let mut rights = vec!["read:jira-work", "read:jira-user"];
                if self.writes {
                    rights.extend(["write:jira-work", RANKS]);
                }
                rights.retain(|right| self.lacks != Some(right));
                let rights = rights.join(" ");
                return Said::json(
                    200,
                    &json!({"access_token": self.pass(), "expires_in": self.lasts, "scope": rights}),
                );
            }
            _ => {}
        }
        let (method, path) = named.split_once(' ').unwrap();
        let path = path.strip_prefix(&format!("/ex/jira/{SITE}/rest/")).unwrap();
        let (is_older, path) = match path.strip_prefix("api/2/") {
            Some(path) => (true, path),
            // The order of issues is asked of another part of Jira.
            None if path == "agile/1.0/issue/rank" => (false, "rank"),
            None => (false, path.strip_prefix("api/3/").unwrap()),
        };
        // The plan of the site takes a right that an id of ours does not have, and a real Jira refused it with this.
        let is_closed = path == "instance/license" || self.closed.is_some_and(|part| path.contains(part));
        if is_closed || asked.header("authorization") != Some(&format!("Bearer {}", self.pass())) {
            return Said::json(401, &json!({"code": 401, "message": "Unauthorized"}));
        }
        if path == "myself" {
            let own = json!({"accountId": ACCOUNT, "accountType": "app", "active": true, "displayName": "Brigade",
                "emailAddress": "brigade@serviceaccount.example"});
            return Said::json(200, &own);
        }
        if self.missing.is_some_and(|part| path.contains(part)) {
            return Said::json(
                404,
                &json!({"errorMessages": ["Issue does not exist or you do not have permission to see it."]}),
            );
        }
        if self.down.is_some_and(|part| path.contains(part)) {
            return Said::json(503, &json!({}));
        }
        if !self.says.is_empty() {
            return self.says.remove(0);
        }
        if let ("POST", ["issue", id, what @ ("transitions" | "comment")]) =
            (method, path.split('/').collect::<Vec<_>>().as_slice())
        {
            return self.told(id, what, &asked.json());
        }
        if (method, path) == ("POST", "issue") {
            return self.made(&asked.json());
        }
        if let ("PUT", ["issue", id]) = (method, path.split('/').collect::<Vec<_>>().as_slice()) {
            return self.told(id, "fields", &asked.json());
        }
        if (method, path) == ("PUT", "rank") {
            let all = asked.json();
            let [id] = all["issues"].as_array().unwrap().as_slice() else {
                panic!("one goes at a time");
            };
            return self.told(id.as_str().unwrap(), "rank", &all);
        }
        match (method, path.split('/').collect::<Vec<_>>().as_slice()) {
            ("GET", ["project", "search"]) if of_query(asked, "expand") == Some("description") => {
                let (key, id) = (of_query(asked, "keys"), of_query(asked, "id"));
                assert!(key.is_some() != id.is_some());
                let is = |space: &&Space| match key {
                    Some(key) => space.about["key"] == key,
                    None => space.about["id"] == id.unwrap(),
                };
                let mut open = self.spaces.iter().filter(|space| !space.is_shut);
                let found = open.find(|space| is(space) && is_of_kind(asked, &space.about));
                let found = found.map(|space| {
                    let mut about = space.about.clone();
                    about.as_object_mut().unwrap().remove("insight");
                    about
                });
                Said::json(200, &json!({"values": found.as_slice(), "isLast": true}))
            }
            ("GET", ["mypermissions"]) => {
                assert!(self.space(of_query(asked, "projectId").unwrap()).is_some());
                let mut rights = json!({});
                for right in of_query(asked, "permissions").unwrap().split(',') {
                    if !RIGHTS.contains(&right) {
                        let says = json!({"errorMessages": [format!("Unrecognized permission: {right}")]});
                        return Said::json(400, &says);
                    }
                    let has = self.lacks != Some(right) && (right != RIGHTS[0] || self.administers);
                    rights[right] = json!({"havePermission": has});
                }
                Said::json(200, &json!({"permissions": rights}))
            }
            ("GET", ["project", "search"]) => {
                assert_eq!(of_query(asked, "expand"), Some("insight"));
                let (_, query) = asked.target().split_once('?').unwrap();
                let ids: Vec<&str> = { query.split('&') }
                    .filter_map(|member| member.strip_prefix("id="))
                    .collect();
                assert!(
                    !ids.is_empty() && ids.len() <= 50,
                    "without an id it gives every space there is"
                );
                let mut found: Vec<Value> = { ids.iter() }
                    .filter_map(|id| Some(self.space(id)?.about.clone()))
                    .filter(|about| is_of_kind(asked, about))
                    .collect();
                if self.too_many > 0 {
                    self.too_many -= 1;
                    let total = &mut found[0]["insight"]["totalIssueCount"];
                    *total = (total.as_u64().unwrap() + 1).into();
                }
                Said::json(200, &json!({"values": found, "isLast": true}))
            }
            ("GET", ["project", id, _]) if self.space(id).is_none() => {
                let says = json!({"errorMessages": [format!("No project could be found with id '{id}'.")]});
                Said::json(404, &says)
            }
            ("GET", ["issue", "createmeta", ..]) if self.lacks == Some("CREATE_ISSUES") => {
                let says = json!({"errorMessages": ["You cannot create work items in this space."]});
                Said::json(400, &says)
            }
            ("GET", ["issue", "createmeta", id, "issuetypes"]) => {
                let types = self.space(id).unwrap().statuses.as_array().unwrap().iter();
                let of = |one: &Value| {
                    let (name, is_sub) = (one["name"].as_str().unwrap(), one["subtask"] == true);
                    let level = i64::from(name == "Epic") - i64::from(is_sub);
                    json!({"id": one["id"], "name": name, "subtask": is_sub, "hierarchyLevel": level})
                };
                page(asked, &types.map(of).collect::<Vec<_>>(), "issueTypes")
            }
            ("GET", ["issue", "createmeta", id, "issuetypes", _]) => {
                assert!(self.space(id).is_some());
                let field = |id: &str, name: &str, is_required: bool, has_default: bool| json!({"fieldId": id, "name": name, "required": is_required, "hasDefaultValue": has_default});
                let mut all = vec![
                    field("summary", "Summary", true, false),
                    field("issuetype", "Work type", true, false),
                    field("project", "Space", true, false),
                    field("reporter", "Reporter", true, true),
                    field("labels", "Labels", false, false),
                ];
                all.extend(
                    self.wants
                        .map(|name| field("customfield_10044", name, true, false)),
                );
                page(asked, &all, "fields")
            }
            ("GET", ["project", id, "statuses"]) => Said::json(200, &self.space(id).unwrap().statuses),
            ("GET", ["project", id, "version"]) => {
                let mut versions = self.space(id).unwrap().versions.clone();
                match of_query(asked, "expand") {
                    Some(expand) => assert_eq!(expand, "issuesstatus"),
                    None => versions.iter_mut().for_each(|version| {
                        version
                            .as_object_mut()
                            .unwrap()
                            .remove("issuesStatusForFixVersion");
                    }),
                }
                page(asked, &versions, "values")
            }
            ("POST", ["search", "jql"]) => self.rows(&asked.json()),
            ("POST", ["issue", "bulkfetch"])
                if { self.down_for }.is_some_and(|id| asked.json()["issueIdsOrKeys"] == json!([id])) =>
            {
                Said::json(503, &json!({}))
            }
            ("POST", ["issue", "bulkfetch"]) => self.whole(&asked.json()),
            ("POST", ["changelog", "bulkfetch"]) => self.history(&asked.json()),
            ("GET", ["issue", id]) => self.by_itself(id, asked),
            ("GET", ["issue", id, "comment"]) => {
                assert_eq!(of_query(asked, "orderBy"), Some("created"));
                let notes = |space: &Space| match is_older {
                    true => space.notes_named(id),
                    false => space.notes(id),
                };
                let mut all = self.spaces.iter().filter_map(notes);
                let all = all.next().unwrap();
                if let Some(left) = self.too_many_notes.checked_sub(1) {
                    self.too_many_notes = left;
                    return Said::json(
                        200,
                        &json!({"comments": &all[1..], "total": all.len() - 1, "startAt": 0}),
                    );
                }
                page(asked, &all, "comments")
            }
            ("GET", ["attachment", kind @ ("content" | "thumbnail"), id]) => {
                assert_eq!(of_query(asked, "redirect"), Some("false"));
                if let Some(to) = &self.sends_on {
                    return Said::json(303, &json!({})).with("location", to);
                }
                let name = format!("{kind} {id}");
                match self.files.get(&name) {
                    Some(bytes) => Said::bytes(bytes),
                    None => Said::json(404, &json!({"errorMessages": ["The attachment was not found."]})),
                }
            }
            _ => panic!("this is not to be asked: {named}"),
        }
    }

    /// What it is told to do to an issue.
    fn told(&mut self, id: &str, what: &str, asked: &Value) -> Said {
        if !self.writes || (what == "rank" && self.lacks == Some(RANKS)) {
            return Said::json(
                401,
                &json!({"code": 401, "message": "Unauthorized; scope does not match"}),
            );
        }
        if !self.refuses.is_empty() {
            return self.refuses.remove(0);
        }
        let right = match what {
            "fields" => RIGHTS[1],
            "comment" => RIGHTS[2],
            "rank" => RIGHTS[4],
            _ => RIGHTS[3],
        };
        let before = match what {
            "fields" => std::mem::take(&mut self.writes_before),
            _ => Vec::new(),
        };
        let steps = self.steps(&json!({"id": id}));
        let its = self.spaces.iter_mut().filter(|space| !space.is_shut);
        let space = { its }.find(|space| space.issues.iter().any(|issue| issue["id"] == id));
        let Some(space) = space.filter(|_| self.lacks != Some(right)) else {
            let says = "Issue does not exist or you do not have permission to see it.";
            return Said::json(404, &json!({"errorMessages": [says], "errors": {}}));
        };
        let done = if what == "rank" {
            let (after, before) = (&asked["rankAfterIssue"], &asked["rankBeforeIssue"]);
            assert!(asked.as_object().unwrap().len() == 2 && after.is_null() != before.is_null());
            let of = |one: &Value| rank_of(space.issues.iter().find(|issue| issue["id"] == *one).unwrap());
            let mut all: Vec<String> = { space.issues.iter() }
                .filter(|issue| issue["id"] != id)
                .map(rank_of)
                .collect();
            all.sort_unstable();
            let (lo, hi) = match after.is_null() {
                true => (
                    all.iter().rev().find(|one| **one < of(before)).cloned(),
                    Some(of(before)),
                ),
                false => (Some(of(after)), all.iter().find(|one| **one > of(after)).cloned()),
            };
            let rank = between(&lo.unwrap_or_default(), hi.as_deref());
            space.edits((ACCOUNT, id), 0, |fields| {
                fields[RANK] = json!(format!("0|{rank}:"))
            });
            Said::text(204, "")
        } else if let Some(turns) = asked["update"]["labels"].as_array() {
            assert!(asked.as_object().unwrap().len() == 1 && !turns.is_empty());
            space.edits((ACCOUNT, id), 0, |fields| {
                let mut all = fields["labels"].as_array().cloned().unwrap_or_default();
                for turn in turns {
                    let (does, label) = turn.as_object().unwrap().iter().next().unwrap();
                    all.retain(|had| had != label);
                    match does.as_str() {
                        "add" => all.push(label.clone()),
                        "remove" => {}
                        other => panic!("{other} is nothing that a label takes"),
                    }
                }
                fields["labels"] = json!(all);
            });
            Said::text(204, "")
        } else if let Some(who) = asked["fields"].get("assignee") {
            assert_eq!(
                asked["fields"].as_object().unwrap().len(),
                1,
                "it can be refused by itself"
            );
            let id_of = who["accountId"].as_str();
            let may_not = self.lacks == Some("ASSIGN_ISSUES");
            if may_not || id_of.is_some() && id_of == self.lets_not {
                let says = format!("User '{}' cannot be assigned issues.", id_of.unwrap_or_default());
                return Said::json(400, &json!({"errorMessages": [], "errors": {"assignee": says}}));
            }
            let who = id_of.map(|one| json!({"accountId": one, "accountType": "atlassian", "active": true, "displayName": one}));
            space.edits((ACCOUNT, id), 0, |fields| fields["assignee"] = json!(who));
            Said::text(204, "")
        } else if what == "fields" {
            let fields = asked["fields"].as_object().unwrap();
            let is_one = |(name, value): (&String, &Value)| match name.as_str() {
                "summary" => {
                    { value.as_str() }.is_some_and(|title| !title.is_empty() && !title.contains('\n'))
                }
                "description" => is_text(value),
                _ => false,
            };
            if asked.as_object().unwrap().len() != 1 || fields.is_empty() || !fields.iter().all(is_one) {
                let errors = json!({"description": "Operation value must be an Atlassian Document"});
                return Said::json(400, &json!({"errorMessages": [], "errors": errors}));
            }
            let writes = |into: &mut Value, all: &Value| {
                for (name, value) in all.as_object().unwrap() {
                    into[name] = value.clone();
                }
            };
            for before in before {
                space.edits(("somebody", id), 0, |into| writes(into, &before));
            }
            space.edits((ACCOUNT, id), 0, |into| writes(into, &asked["fields"]));
            Said::text(204, "")
        } else if what == "comment" {
            let text = &asked["body"];
            if asked.as_object().unwrap().len() != 1 || !is_text(text) {
                let errors = json!({"comment": "Comment body is not valid!"});
                return Said::json(400, &json!({"errorMessages": [], "errors": errors}));
            }
            space.times += 1;
            let own =
                json!({"accountId": ACCOUNT, "accountType": "app", "active": true, "displayName": "Brigade"});
            let (now, nth) = (now_there(), format!("77{}", space.times));
            let note = json!({"id": nth, "author": own, "updateAuthor": own, "body": text, "created": now,
                "updated": now, "jsdPublic": true});
            if let Some(all) = space.comments.get_mut(id) {
                all.push(note.clone());
            }
            space.edits((ACCOUNT, id), 0, |fields| {
                let its = &mut fields["comment"];
                its["total"] = (its["total"].as_u64().unwrap_or(0) + 1).into();
                match its["comments"].as_array_mut() {
                    Some(all) => all.push(note.clone()),
                    None => its["comments"] = json!([note.clone()]),
                }
            });
            Said::json(201, &note)
        } else {
            let step = steps
                .iter()
                .find(|step| *asked == json!({"transition": {"id": step["id"]}}));
            let Some(step) = step else {
                let says = "It seems that you have tried to perform a workflow operation that is not valid for its current state.";
                return Said::json(400, &json!({"errorMessages": [says], "errors": {}}));
            };
            space.edits((ACCOUNT, id), 0, |fields| goes_to(fields, &step["to"]));
            Said::text(204, "")
        };
        if self.loses > 0 {
            self.loses -= 1;
            return Said::lost();
        }
        done
    }

    fn rows(&mut self, asked: &Value) -> Said {
        let jql = asked["jql"].as_str().unwrap();
        if jql.contains("creator = currentUser()") {
            return self.own_ones(asked, jql);
        }
        let id = jql
            .strip_prefix("project = ")
            .and_then(|rest| rest.split(' ').next());
        let Some(space) = self.space(id.unwrap()) else {
            let says = json!({"errorMessages": ["The value does not exist for the field 'project'."]});
            return Said::json(400, &says);
        };
        // None for all of them.
        let minutes: Option<u64> = jql
            .split_once("updated >= -")
            .map(|(_, rest)| rest.split_once('m').unwrap().0.parse().unwrap());
        // The search learns late of what was just made.
        let is_late = |id: &str| {
            let made = space.made.iter().find(|(made, ..)| made == id);
            made.is_some_and(|(.., at)| at.elapsed().as_secs() < 2)
        };
        let is_asked_for = |issue: &&Value| {
            let id = issue["id"].as_str().unwrap();
            let changed = space.changed.get(id);
            !is_late(id)
                && minutes
                    .is_none_or(|minutes| changed.is_some_and(|at| at.elapsed().as_secs() <= minutes * 60))
        };
        let issues: Vec<&Value> = space.issues.iter().filter(is_asked_for).collect();
        let from = asked["nextPageToken"]
            .as_str()
            .map_or(0, |next| next.strip_prefix("from ").unwrap().parse().unwrap());
        let some = issues.iter().skip(from).take(ON_A_PAGE);
        let some: Vec<Value> = some.map(|issue| only(issue, &asked["fields"])).collect();
        let next = from + some.len();
        let mut body = json!({"issues": some, "isLast": next >= issues.len()});
        if next < issues.len() {
            body["nextPageToken"] = format!("from {next}").into();
        }
        Said::json(200, &body)
    }

    /// What the account made in a space in the last so many minutes, each with the property that was asked for.
    fn own_ones(&mut self, asked: &Value, jql: &str) -> Said {
        let id = jql.strip_prefix("project = ").unwrap().split(' ').next().unwrap();
        let (_, minutes) = jql.split_once("created >= -").unwrap();
        let minutes: u64 = minutes.split_once('m').unwrap().0.parse().unwrap();
        let property = asked["properties"][0].as_str().unwrap().to_owned();
        let is_late = self.finds_late > 0;
        self.finds_late = self.finds_late.saturating_sub(1);
        let space = self.space(id).unwrap();
        let mut found = Vec::new();
        for (id, mark, at) in space.made.iter().rev().filter(|_| !is_late) {
            let issue = space.issues.iter().find(|issue| issue["id"] == *id);
            if let Some(issue) = issue.filter(|_| at.elapsed().as_secs() <= minutes * 60) {
                found.push(json!({"id": id, "key": issue["key"], "fields": {}, "properties": {property.clone(): mark}}));
            }
        }
        Said::json(200, &json!({"issues": found, "isLast": true}))
    }

    /// The issue that it is told to make.
    fn made(&mut self, asked: &Value) -> Said {
        if !self.writes {
            let says = json!({"code": 401, "message": "Unauthorized; scope does not match"});
            return Said::json(401, &says);
        }
        if !self.refuses.is_empty() {
            return self.refuses.remove(0);
        }
        let refused = |errors: Value| Said::json(400, &json!({"errorMessages": [], "errors": errors}));
        if self.lacks == Some("CREATE_ISSUES") {
            return refused(json!({"project": "You cannot create work items in this space."}));
        }
        if let Some(name) = self.wants {
            return refused(json!({"customfield_10044": format!("{name} is required.")}));
        }
        let fields = asked["fields"].as_object().unwrap();
        let known = ["project", "issuetype", "summary", "description"];
        assert!(
            fields.keys().all(|name| known.contains(&name.as_str())),
            "{asked}"
        );
        assert!(fields.get("description").is_none_or(is_text));
        let [property] = asked["properties"].as_array().unwrap().as_slice() else {
            panic!("it is found by one mark");
        };
        let to = self.gives_to.map(
            |one| json!({"accountId": one, "accountType": "atlassian", "active": true, "displayName": one}),
        );
        let space = { self.spaces.iter_mut() }.find(|space| space.about["id"] == fields["project"]["id"]);
        let space = space.unwrap();
        let of =
            { space.statuses.as_array().unwrap().iter() }.find(|one| one["id"] == fields["issuetype"]["id"]);
        let of = of.unwrap().clone();
        // An id is never another issue's, also once its own is gone.
        let ids = { space.issues.iter() }.map(|issue| issue["id"].as_str().unwrap());
        let ids = ids.chain(space.made.iter().map(|(made, ..)| made.as_str()));
        let id = (ids.map(|id| id.parse::<u64>().unwrap()).max().unwrap() + 1).to_string();
        let key = format!(
            "{}-{}",
            space.about["key"].as_str().unwrap(),
            500 + space.issues.len() + space.made.len()
        );
        let last = space.issues.iter().map(rank_of).max().unwrap();
        // It has all the fields that the others have, and nothing in them.
        let mut its = space.issues[0]["fields"].clone();
        for (_, value) in its.as_object_mut().unwrap() {
            *value = if value.is_array() { json!([]) } else { Value::Null };
        }
        let own =
            json!({"accountId": ACCOUNT, "accountType": "app", "active": true, "displayName": "Brigade"});
        let status = of["statuses"][0].clone();
        let now = now_there();
        let has = json!({
            "project": space.issues[0]["fields"]["project"],
            "issuetype": {"id": of["id"], "name": of["name"], "subtask": false, "hierarchyLevel": 0},
            "summary": fields["summary"],
            "description": fields.get("description"),
            "status": status,
            "statusCategory": status["statusCategory"],
            "assignee": to,
            "creator": own,
            "reporter": own,
            "comment": {"comments": [], "maxResults": 20, "total": 0, "startAt": 0},
            "created": now,
            "updated": now,
            "statuscategorychangedate": now,
            RANK: format!("0|{}:", between(&last, None)),
        });
        its.as_object_mut()
            .unwrap()
            .extend(has.as_object().unwrap().clone());
        space
            .issues
            .insert(0, json!({"id": id, "key": key, "fields": its}));
        space.changed.insert(id.clone(), Instant::now());
        space
            .made
            .push((id.clone(), property["value"].clone(), Instant::now()));
        space.has_changed(1);
        if !self.leaves.is_empty() {
            let mut issue = space.issues.remove(0);
            space.has_changed(-1);
            if let Some(to) = self.leaves.remove(0) {
                let about = &self.spaces[to].about;
                issue["fields"]["project"] =
                    json!({"id": about["id"], "key": about["key"], "name": about["name"]});
                self.spaces[to].issues.insert(0, issue);
            }
        }
        if self.loses > 0 {
            self.loses -= 1;
            return Said::lost();
        }
        Said::json(
            201,
            &json!({"id": id, "key": key, "self": "https://strait-ferries.example/the-issue"}),
        )
    }

    fn whole(&mut self, asked: &Value) -> Said {
        let ids = asked["issueIdsOrKeys"].as_array().unwrap();
        assert!(!ids.is_empty() && ids.len() <= 100);
        let open = self.spaces.iter().filter(|space| !space.is_shut);
        let all = open.flat_map(|space| &space.issues);
        let (left_out, some): (Vec<&Value>, Vec<&Value>) = all
            .filter(|issue| ids.contains(&issue["id"]))
            .partition(|issue| self.left_out.iter().any(|key| issue["key"] == **key));
        let with_steps = asked["expand"] == json!(["transitions"]);
        let one = |issue: &&Value| {
            let mut one = only(issue, &asked["fields"]);
            if with_steps {
                let mut steps = self.steps(issue);
                // Jira says it of none here, whatever it is asked.
                steps.iter_mut().for_each(|step| {
                    step.as_object_mut().unwrap().remove("fields");
                });
                one["transitions"] = json!(steps);
            }
            one
        };
        let some: Vec<Value> = some.iter().map(one).collect();
        self.left_out
            .retain(|key| !left_out.iter().any(|issue| issue["key"] == **key));
        Said::json(
            200,
            &json!({"expand": "schema,names", "issues": some, "issueErrors": []}),
        )
    }

    /// Who changed those fields of those issues, a few changes on a page. An issue that has none is left out.
    fn history(&self, asked: &Value) -> Said {
        let (ids, fields) = (&asked["issueIdsOrKeys"], &asked["fieldIds"]);
        let fields = fields.as_array().unwrap();
        assert!(!fields.is_empty() && fields.iter().all(|one| HISTORY.iter().any(|name| one == name)));
        let open = self.spaces.iter().filter(|space| !space.is_shut);
        let all: Vec<(&String, &Value)> = open
            .flat_map(|space| &space.history)
            .filter(|(id, _)| ids.as_array().unwrap().contains(&json!(id)))
            .flat_map(|(id, changes)| changes.iter().map(move |change| (id, change)))
            .collect();
        let from: usize = asked["nextPageToken"]
            .as_str()
            .map_or(0, |next| next.parse().unwrap());
        let mut logs: Vec<Value> = Vec::new();
        for (id, change) in all.iter().skip(from).take(ON_A_PAGE) {
            match logs.last_mut().filter(|log| log["issueId"] == **id) {
                Some(log) => log["changeHistories"]
                    .as_array_mut()
                    .unwrap()
                    .push((*change).clone()),
                None => logs.push(json!({"issueId": id, "changeHistories": [change]})),
            }
        }
        let mut body = json!({"issueChangeLogs": logs});
        if from + ON_A_PAGE < all.len() {
            body["nextPageToken"] = (from + ON_A_PAGE).to_string().into();
        }
        Said::json(200, &body)
    }

    fn steps(&self, issue: &Value) -> Vec<Value> {
        let id = issue["id"].as_str().unwrap();
        if let Some(its) = self.spaces.iter().find_map(|space| space.steps.get(id)) {
            return its.clone();
        }
        // From one that the account made every status of its type is one step away, which has that status's id.
        let Some(space) = { self.spaces.iter() }.find(|space| space.made.iter().any(|(one, ..)| one == id))
        else {
            return Vec::new();
        };
        let fields = &issue_of(space, id)["fields"];
        let types = space.statuses.as_array().unwrap().iter();
        let of = { types }
            .find(|one| one["id"] == fields["issuetype"]["id"])
            .unwrap();
        { of["statuses"].as_array().unwrap().iter() }
            .filter(|to| to["id"] != fields["status"]["id"])
            .map(|to| json!({"id": to["id"], "name": "A step", "to": to, "hasScreen": false, "fields": {}}))
            .collect()
    }

    /// An issue that is asked for by itself, with the forms of its steps.
    fn by_itself(&self, id: &str, asked: &Asked) -> Said {
        assert_eq!(of_query(asked, "expand"), Some("transitions.fields,editmeta"));
        let fields: Vec<&str> = of_query(asked, "fields").unwrap().split(',').collect();
        let open = self.spaces.iter().filter(|space| !space.is_shut);
        let Some(issue) = open
            .flat_map(|space| &space.issues)
            .find(|issue| issue["id"] == id)
        else {
            let says =
                json!({"errorMessages": ["Issue does not exist or you do not have permission to see it."]});
            return Said::json(404, &says);
        };
        let mut one = only(issue, &json!(fields));
        one["transitions"] = json!(self.steps(issue));
        let takes = TAKES.map(|name| (name.to_owned(), json!({"required": false})));
        one["editmeta"] = json!({"fields": BTreeMap::from(takes)});
        Said::json(200, &one)
    }
}

impl Jira {
    /// A site with the made-up spaces of those names.
    pub fn start(spaces: &[&str]) -> Self {
        let at = Self::as_written(spaces);
        at.with(|there| {
            let issues = there.spaces.iter_mut().flat_map(|space| &mut space.issues);
            issues.for_each(is_as_old);
        });
        at
    }

    /// The same with the dates that the files have, for a reader who says when it is.
    pub fn as_written(spaces: &[&str]) -> Self {
        let there = There {
            spaces: spaces.iter().map(|name| Space::of(name)).collect(),
            lasts: 3600,
            ..There::default()
        };
        let there = Arc::new(Mutex::new(there));
        let its = Arc::clone(&there);
        let stand_in = StandIn::start(move |asked| {
            // It is done by then, and the answer is late.
            let said = {
                let mut its = its.lock().unwrap();
                let at = date(now() + its.ahead);
                its.answer(asked).with("date", &at)
            };
            let is_told = ["POST ", "PUT "].iter().any(|one| asked.named().starts_with(one))
                && !asked.target().contains("bulkfetch")
                && asked.target().contains("/issue");
            while is_told && its.lock().unwrap().holds {
                std::thread::sleep(Duration::from_millis(5));
            }
            said
        });
        Self { stand_in, there }
    }

    pub fn with<T>(&self, does: impl FnOnce(&mut There) -> T) -> T {
        does(&mut self.there.lock().unwrap())
    }

    /// Writes the secret into `directory`, and gives what the app's configuration says of it.
    pub fn configured(&self, directory: &Path) -> Value {
        let file = directory.join("jira-client-secret");
        fs::write(&file, SECRET).unwrap();
        json!({"site": "strait-ferries.example", "client_id": "an-id", "client_secret_file": file, "stand_in": self.stand_in.url})
    }

    /// Somebody who looks after the nth space writes its description.
    pub fn describe(&self, nth: usize, text: &str) {
        self.with(|there| there.spaces[nth].about["description"] = json!(text));
    }

    /// Somebody who looks after the nth space gives it another name.
    pub fn rename(&self, nth: usize, name: &str) {
        self.with(|there| there.spaces[nth].about["name"] = json!(name));
    }

    /// Somebody gives a status of the nth space another name.
    pub fn rename_status(&self, nth: usize, id: &str, name: &str) {
        self.with(|there| {
            let space = &mut there.spaces[nth];
            let types = space.statuses.as_array_mut().unwrap().iter_mut();
            let statuses = types.flat_map(|one| one["statuses"].as_array_mut().unwrap());
            let on_issues = { space.issues.iter_mut() }.map(|issue| &mut issue["fields"]["status"]);
            for status in statuses.chain(on_issues).filter(|status| status["id"] == id) {
                status["name"] = json!(name);
            }
        });
    }

    /// Somebody takes a status of the nth space away, and what was in it is in a new one.
    pub fn replaces_status(&self, nth: usize, id: &str, (by, name): (&str, &str)) {
        self.with(|there| {
            let space = &mut there.spaces[nth];
            let types = space.statuses.as_array_mut().unwrap().iter_mut();
            let statuses = types.flat_map(|one| one["statuses"].as_array_mut().unwrap());
            let on_issues = { space.issues.iter_mut() }.map(|issue| &mut issue["fields"]["status"]);
            for status in statuses.chain(on_issues).filter(|status| status["id"] == id) {
                (status["id"], status["name"]) = (json!(by), json!(name));
            }
        });
    }

    /// What an issue says now.
    #[allow(dead_code, reason = "the follower's tests alone look at it")]
    pub fn fields(&self, nth: usize, key: &str) -> Value {
        self.with(|there| there.spaces[nth].issue(key)["fields"].clone())
    }

    /// The keys of the issues with that title, the newest first.
    #[allow(dead_code, reason = "the follower's tests alone look at it")]
    pub fn titled(&self, nth: usize, title: &str) -> Vec<String> {
        self.with(|there| {
            let all = there.spaces[nth].issues.iter();
            let its = all.filter(|issue| issue["fields"]["summary"] == title);
            its.map(|issue| issue["key"].as_str().unwrap().to_owned())
                .collect()
        })
    }

    /// Somebody changes an issue.
    pub fn edit(&self, nth: usize, key: &str, does: impl FnOnce(&mut Value)) {
        self.edit_late(nth, key, 0, does);
    }

    /// The same, where the search has it so many minutes later only.
    pub fn edit_late(&self, nth: usize, key: &str, minutes: u64, does: impl FnOnce(&mut Value)) {
        self.with(|there| {
            let space = &mut there.spaces[nth];
            let id = space.issue(key)["id"].as_str().unwrap().to_owned();
            space.edits(("somebody", &id), minutes, does);
        });
    }

    /// Somebody moves an issue to another status of its space.
    pub fn moves(&self, nth: usize, key: &str, status: &str) {
        let status = self.with(|there| {
            let types = there.spaces[nth].statuses.as_array().unwrap().iter();
            let mut all = types.flat_map(|one| one["statuses"].as_array().unwrap());
            all.find(|one| one["name"] == status).unwrap().clone()
        });
        self.edit(nth, key, |fields| goes_to(fields, &status));
    }

    /// From where an issue stands these steps are open, each by its id with the id of the status that it leads to and with what its form asks for.
    pub fn opens(&self, nth: usize, key: &str, steps: &[(&str, &str, Value)]) {
        self.with(|there| {
            let space = &mut there.spaces[nth];
            let types = space.statuses.as_array().unwrap().iter();
            let all: Vec<&Value> = types
                .flat_map(|one| one["statuses"].as_array().unwrap())
                .collect();
            let step = |(id, to, form): &(&str, &str, Value)| {
                let to = all.iter().find(|status| status["id"] == *to).unwrap();
                let has_form = form.as_object().is_some_and(|form| !form.is_empty());
                json!({"id": id, "name": "A step", "to": to, "hasScreen": has_form, "fields": form})
            };
            let steps = steps.iter().map(step).collect();
            let id = space.issue(key)["id"].as_str().unwrap().to_owned();
            space.steps.insert(id, steps);
        });
    }

    /// So many days go by since an issue was finished. Nothing there says that they did.
    pub fn is_finished_since(&self, nth: usize, key: &str, days: i64) {
        self.with(|there| {
            let at = written(now() - days * 86_400);
            there.spaces[nth].issue(key)["fields"]["statuscategorychangedate"] = json!(at);
        });
    }

    /// Somebody makes an issue as another one is, under the next key.
    pub fn makes(&self, nth: usize, like: &str, title: &str) -> String {
        self.with(|there| {
            let space = &mut there.spaces[nth];
            let mut issue = space.issue(like).clone();
            let last =
                { space.issues.iter() }.map(|issue| issue["id"].as_str().unwrap().parse::<u64>().unwrap());
            let id = (last.max().unwrap() + 1).to_string();
            let key = format!(
                "{}-{}",
                space.about["key"].as_str().unwrap(),
                500 + space.issues.len()
            );
            (issue["id"], issue["key"], issue["fields"]["summary"]) = (json!(id), json!(key), json!(title));
            space.changed.insert(id, Instant::now());
            space.issues.insert(0, issue);
            space.has_changed(1);
            key
        })
    }

    /// Somebody deletes an issue.
    pub fn deletes(&self, nth: usize, key: &str) {
        self.counts_less(nth);
        self.shows_no_more(nth, key);
    }

    /// The first half of that: the space counts one less, and the search has it still.
    pub fn counts_less(&self, nth: usize) {
        self.with(|there| there.spaces[nth].has_changed(-1));
    }

    pub fn shows_no_more(&self, nth: usize, key: &str) {
        self.with(|there| there.spaces[nth].issues.retain(|issue| issue["key"] != key));
    }

    /// Somebody moves an issue to another space, where it has another key. The space that it leaves does not say so before its next change, as
    /// it was at a real Jira.
    pub fn moves_away(&self, nth: usize, key: &str, to: (usize, &str)) {
        self.with(|there| {
            let mut issue = there.spaces[nth].issue(key).clone();
            there.spaces[nth].issues.retain(|issue| issue["key"] != key);
            there.spaces[nth].moved += 1;
            let space = &mut there.spaces[to.0];
            issue["key"] = json!(to.1);
            issue["fields"]["project"] =
                json!({"id": space.about["id"], "key": space.about["key"], "name": space.about["name"]});
            space
                .changed
                .insert(issue["id"].as_str().unwrap().to_owned(), Instant::now());
            space.issues.insert(0, issue);
            space.has_changed(1);
        });
    }

    /// Somebody changes a version. No time of the space says so.
    pub fn version(&self, nth: usize, name: &str, does: impl FnOnce(&mut Value)) {
        self.with(|there| {
            let mut versions = there.spaces[nth].versions.iter_mut();
            does(versions.find(|version| version["name"] == name).unwrap());
        });
    }

    /// Somebody deletes a version, and no issue names it any more.
    pub fn deletes_version(&self, nth: usize, name: &str) {
        self.with(|there| {
            let space = &mut there.spaces[nth];
            space.versions.retain(|version| version["name"] != name);
            for issue in &mut space.issues {
                if let Some(its) = issue["fields"]["fixVersions"].as_array_mut() {
                    its.retain(|version| version["name"] != name);
                }
            }
        });
    }

    /// The account cannot open the nth space any more, or can again.
    pub fn shuts(&self, nth: usize, is_shut: bool) {
        self.with(|there| there.spaces[nth].is_shut = is_shut);
    }

    /// Of which kind the nth space is, in Jira's word.
    pub fn is_a(&self, nth: usize, kind: &str) {
        self.with(|there| there.spaces[nth].about["projectTypeKey"] = json!(kind));
    }

    /// The id of the nth space.
    pub fn id(&self, nth: usize) -> u64 {
        self.with(|there| there.spaces[nth].id())
    }

    /// How often that was asked.
    pub fn count(&self, part: &str) -> usize {
        let asked = self.stand_in.asked();
        asked.iter().filter(|one| one.named().contains(part)).count()
    }
}
