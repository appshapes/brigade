//! The board's app over HTTP: a link, a sign-in with a provider, and what a browser that is signed in may ask.
//!
//! The providers and the browser are `common/door.rs`'s. The rules of who is let in have their own
//! tests in `brigade-core`; these hold that a browser meets them, and that nobody passes with a token that is not
//! theirs.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Value, json};

#[allow(dead_code, reason = "shared with tests that need more of it")]
mod common;
#[allow(dead_code, reason = "shared with the test of what a release left")]
#[path = "common/door.rs"]
mod door;
#[allow(dead_code, reason = "shared with the tests of one whole reading")]
#[path = "common/jira.rs"]
mod jira;
#[allow(dead_code, reason = "shared with the gateways' tests")]
#[path = "common/standin.rs"]
mod standin;
#[path = "common/trello.rs"]
mod trello;

use common::{Scratch, Server, Wrote, log_arguments, text};
use door::{ADDRESS, Browser, Page, Providers, SECRET, Site, a_png, members, secret_of};
use jira::Jira;
use trello::{KIM, Trello};

const PERSONAL: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

struct World {
    server: Server,
    scratch: Scratch,
    arguments: Vec<String>,
    address: &'static str,
    providers: Providers,
    owner: String,
    team: String,
    secret: String,
}

impl Browser {
    /// The team let them go: they are told of that, and there is nothing else for them.
    fn is_let_go(&mut self, world: &World) {
        let me = self.me(world);
        assert_eq!(
            (&me["teams"], &me["left"][0]["team_name"]),
            (&json!([]), &json!("ops")),
            "{me}"
        );
        let (status, error) = self.ask(world, "board", json!({"team_ref": world.team}));
        assert_eq!(
            (status, error["code"].as_str()),
            (403, Some("unauthorized")),
            "{error}"
        );
    }

    fn is_signed_out(&mut self, world: &World) {
        let (status, error) = self.ask(world, "me", json!({}));
        assert_eq!(
            (status, error["code"].as_str()),
            (401, Some("unauthenticated")),
            "{error}"
        );
    }
}

impl Site for World {
    fn server(&self) -> &Server {
        &self.server
    }

    fn providers(&self) -> &Providers {
        &self.providers
    }
}

impl World {
    fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let providers = Providers::start();
        let mut arguments = log_arguments("file", &scratch);
        arguments.extend(providers.configured(&scratch));
        let server = Server::start(&scratch, &arguments);
        let made = server
            .post(
                None,
                "/v1/team/create",
                &json!({"team_name": "ops", "human_label": "dana"}),
            )
            .1;
        let made = &made["result"];
        let mut world = Self {
            server,
            scratch,
            arguments,
            address: ADDRESS,
            providers,
            owner: text(made, "credential"),
            team: text(made, "team_ref"),
            secret: text(made, "join_secret"),
        };
        world.push("dana");
        world
    }

    /// A first change of the board, with which the server knows who is who.
    fn push(&mut self, label: &str) {
        let content = json!({"v": 1, "at": "2026-12-24T00:00:00Z", "member": label, "id": "1767225600000-0000000a",
                             "op": "add", "title": "One", "list": "todo"});
        self.member(
            "push",
            json!({"changes": [{"path": "lists/000000001-1767225600000-0000000a.json",
                                                "content": content.to_string()}]}),
        );
    }

    fn member(&self, name: &str, mut body: Value) -> Value {
        body["team_ref"] = json!(self.team);
        self.server.ok(&self.owner, &format!("/v1/board/{name}"), &body)
    }

    /// Where somebody comes whom a link let in: the team it was for, whatever board they had open last.
    fn home(&self) -> String {
        format!("/app/{}/home", self.team)
    }

    /// A person who was invited and signed in.
    fn invited(&self, who: &str) -> Browser {
        let link = text(&self.member("invite", json!({"name": who})), "link");
        let mut browser = Browser::default();
        let page = browser.sign_in(self, who, json!({"provider": "google", "link": secret_of(&link)}));
        assert_eq!(
            (page.status, page.header("location")),
            (303, Some(self.home().as_str())),
            "{}",
            page.body
        );
        browser
    }

    /// The owner, signed in by their installation's own link.
    fn owner_in(&self) -> Browser {
        let link = text(&self.member("open", json!({})), "link");
        let mut browser = Browser::default();
        let page = browser.sign_in(
            self,
            "dana",
            json!({"provider": "microsoft", "link": secret_of(&link), "mine": true}),
        );
        assert_eq!(
            (page.status, page.header("location")),
            (303, Some(self.home().as_str())),
            "{}",
            page.body
        );
        browser
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.scratch.join("stderr")).unwrap()
    }
}

#[test]
fn an_invitation_and_an_account_let_one_person_in() {
    let world = World::new("app-invited");
    let invited = world.member("invite", json!({"name": "Kim Lee"}));
    let link = text(&invited, "link");
    assert!(
        link.starts_with("https://brigade.example.com/app/join#"),
        "{link}"
    );
    let mut kim = Browser::default();
    let page = kim.get(&world, "/app/join");
    assert_eq!(
        (page.status, page.header("content-type")),
        (200, Some("text/html; charset=utf-8"))
    );
    let looked = kim.ok(&world, "link", json!({"link": secret_of(&link)}));
    assert_eq!(
        (text(&looked, "team_name"), text(&looked, "name")),
        ("ops".into(), "Kim Lee".into())
    );
    assert_eq!(looked["by"]["name"], "dana");
    kim.is_signed_out(&world);

    // Whoever opens the page, or goes to the provider and no further, has not used the link.
    let what = json!({"provider": "google", "link": secret_of(&link)});
    let url = text(&kim.ok(&world, "sign-in", what.clone()), "url");
    let stopped = members(url.split_once('?').unwrap().1);
    let page = kim.get(
        &world,
        &format!(
            "/app/signed-in/google?state={}&error=access_denied",
            stopped["state"]
        ),
    );
    assert_eq!(page.status, 409);
    assert!(page.body.contains("Google signed nobody in"), "{}", page.body);
    // The way is open still, with no word of the link: the browser's cookie says which it was.
    let said = page.said();
    assert_eq!((&said["is"], &said["waits"]), (&json!("stopped"), &json!(true)));
    let looked = kim.ok(&world, "link", json!({"again": true}));
    assert_eq!(text(&looked, "name"), "Kim Lee");
    let nobody = Browser::default().ask(&world, "link", json!({"again": true}));
    assert_eq!(
        (nobody.0, &nobody.1["details"]["reason"]),
        (409, &json!("begin_again"))
    );
    // The emptied cookie is nobody's sign-in, though an answer with no state is what it holds.
    let emptied = kim.get(&world, "/app/signed-in/google?state=&code=x");
    assert_eq!(emptied.said()["is"], "begin_again", "{}", emptied.body);
    let once_more = kim.ok(&world, "sign-in", json!({"provider": "google", "again": true}));
    let url = text(&once_more, "url");
    // The answer to another sign-in than the browser's own leaves that one as it is.
    let forged = kim.get(&world, "/app/signed-in/google?state=&code=x");
    assert_eq!(forged.said()["is"], "begin_again", "{}", forged.body);
    let page = kim.at_the_provider(&world, &url, "lee", |_| {});
    assert_eq!(
        (page.status, page.header("location")),
        (303, Some(world.home().as_str()))
    );
    kim.ok(&world, "sign-out", json!({"everywhere": true}));
    // A new link for the rest: that one let its person in.
    let invited = world.member("invite", json!({"name": "Kim Lee"}));
    let what = json!({"provider": "google", "link": secret_of(&text(&invited, "link"))});

    let page = kim.sign_in(&world, "kim", what.clone());
    assert_eq!(
        (page.status, page.header("location")),
        (303, Some(world.home().as_str())),
        "{}",
        page.body
    );
    let me = kim.me(&world);
    assert_eq!(
        me["account"],
        json!({"id": me["account"]["id"], "provider": "google", "name": "kim", "address": "kim@example.com"})
    );
    assert_eq!(me["teams"][0]["name"], "Kim Lee");
    assert_eq!(me["teams"][0]["owner"], false);

    // Used twice: by the next one it lets nobody in, before the provider is asked and after.
    let (status, error) = Browser::default().ask(&world, "sign-in", what);
    assert_eq!(
        (status, error["details"]["reason"].as_str()),
        (409, Some("link_used")),
        "{error}"
    );

    // The account is known by its key, so another address is the same person.
    let mut again = Browser::default();
    let url = text(&again.ok(&world, "sign-in", json!({"provider": "google"})), "url");
    let page = again.at_the_provider(&world, &url, "kim", |claims| {
        claims["email"] = json!("kim@new.example")
    });
    assert_eq!(page.status, 303, "{}", page.body);
    assert_eq!(again.me(&world)["account"]["address"], "kim@new.example");
    assert_eq!(kim.me(&world)["account"]["address"], "kim@new.example");
    // And somebody else with that address is nobody here.
    let mut other = Browser::default();
    let url = text(&other.ok(&world, "sign-in", json!({"provider": "google"})), "url");
    let page = other.at_the_provider(&world, &url, "other", |claims| {
        claims["email"] = json!("kim@new.example")
    });
    assert_eq!(page.status, 409);
    assert!(
        page.body.contains("This account is in no team here"),
        "{}",
        page.body
    );
    // It says which account that was.
    let said = page.said();
    assert_eq!(
        (&said["is"], &said["who"], &said["title"], &said["waits"]),
        (
            &json!("unknown_account"),
            &json!("kim@new.example"),
            &json!("Google"),
            &json!(false)
        )
    );
    other.is_signed_out(&world);
}

/// The person who began it may have gone from that browser: neither is there for the next one to go on with.
#[test]
fn an_account_to_add_and_a_members_own_link_are_not_tried_again_unasked() {
    let world = World::new("app-again");
    let stops = |browser: &mut Browser, what: Value| {
        let url = text(&browser.ok(&world, "sign-in", what), "url");
        let state = members(url.split_once('?').unwrap().1)["state"].clone();
        let target = format!("/app/signed-in/google?state={state}&error=access_denied");
        browser.get(&world, &target).said()
    };
    let refused = |browser: &mut Browser, name: &str| {
        let (status, error) = browser.ask(&world, name, json!({"provider": "google", "again": true}));
        assert_eq!(
            (status, &error["details"]["reason"]),
            (409, &json!("begin_again")),
            "{error}"
        );
    };

    // Anna stops adding an account, and somebody else sits down there.
    let link = text(&world.member("invite", json!({"name": "Anna"})), "link");
    let mut anna = Browser::default();
    let what = json!({"provider": "google", "link": secret_of(&link)});
    assert_eq!(anna.sign_in(&world, "anna", what).status, 303);
    let said = stops(&mut anna, json!({"provider": "google", "add": true}));
    assert_eq!(
        (&said["is"], &said["was"], &said["waits"]),
        (&json!("stopped"), &json!("add"), &json!(false))
    );
    refused(&mut anna, "sign-in");
    let page = anna.sign_in(&world, "bert", json!({"provider": "google"}));
    assert_eq!(
        (page.status, page.said()["is"].as_str()),
        (409, Some("unknown_account"))
    );

    // A member says that a link is theirs, and goes back from the provider before it answers.
    let own = text(&world.member("open", json!({})), "link");
    let mut dana = Browser::default();
    let what = json!({"provider": "google", "link": secret_of(&own), "mine": true});
    dana.ok(&world, "sign-in", what.clone());
    refused(&mut dana, "sign-in");
    refused(&mut dana, "link");
    // They stop there.
    let said = stops(&mut dana, what);
    assert_eq!((&said["was"], &said["waits"]), (&json!("own"), &json!(false)));
    refused(&mut dana, "sign-in");
    refused(&mut dana, "link");
    // Whoever opens the link itself is asked again.
    let (status, error) = dana.ask(
        &world,
        "sign-in",
        json!({"provider": "google", "link": secret_of(&own)}),
    );
    assert_eq!(
        (status, &error["details"]["field"]),
        (400, &json!("mine")),
        "{error}"
    );
}

/// Whoever is out hears that they are, by the team's name, and nothing else of it. Nobody else hears that they were in it.
#[test]
fn whom_a_team_let_go_is_told_so_and_is_let_in_nowhere() {
    let world = World::new("app-left");
    let mut kim = world.invited("kim");
    let mut owner = world.owner_in();
    let people = owner.ok(&world, "people", json!({"team_ref": world.team}));
    let kims = people["people"].as_array().unwrap().iter();
    let id = text(
        kims.clone().find(|one| one["name"] == "kim").unwrap(),
        "person_id",
    );
    assert!(kim.me(&world).get("left").is_none());
    let after = kim.ok(&world, "board", json!({"team_ref": world.team}))["cursor"].clone();
    owner.ok(&world, "remove", json!({"team_ref": world.team, "person_id": id}));

    // The page that is open is refused the board, and asks who it is of.
    let team = json!({"team_ref": world.team});
    for name in ["board", "people", "changes", "invite"] {
        let mut body = team.clone();
        body["name"] = json!("Lee");
        body["after"] = after.clone();
        let (status, error) = kim.ask(&world, name, body);
        assert_eq!(
            (status, error["code"].as_str()),
            (403, Some("unauthorized")),
            "{name}: {error}"
        );
    }
    let me = kim.me(&world);
    assert_eq!(me["teams"], json!([]));
    assert_eq!(me["left"], json!([{"team_ref": world.team, "team_name": "ops"}]));
    let had: Vec<&String> = me["account"].as_object().unwrap().keys().collect();
    assert_eq!(had, ["id"], "nothing of the person is kept");

    // Signing in anew says the same, and an account that was never here hears nothing of the team.
    let page = Browser::default().sign_in(&world, "kim", json!({"provider": "google"}));
    assert_eq!(
        (page.status, page.said()["is"].as_str()),
        (409, Some("left_team"))
    );
    assert_eq!(page.said()["team"], "ops");
    let page = Browser::default().sign_in(&world, "lou", json!({"provider": "google"}));
    assert_eq!(page.said()["is"], "unknown_account");
    assert!(!page.body.contains("ops"), "{}", page.body);

    // Let in again, they are in.
    let link = text(&world.member("invite", json!({"person_id": id})), "link");
    kim.sign_in(
        &world,
        "kim",
        json!({"provider": "google", "link": secret_of(&link)}),
    );
    let me = kim.me(&world);
    assert_eq!(
        (me["teams"][0]["team_name"].as_str(), me.get("left")),
        (Some("ops"), None)
    );
}

/// What went wrong is in the log alone, and both have the one reference.
#[test]
fn a_fault_says_a_reference_that_the_log_has() {
    let world = World::new("app-fault");
    let mut kim = world.invited("kim");
    let boards = world.scratch.join("data").join("boards");
    let files: Vec<_> = std::fs::read_dir(&boards)
        .unwrap()
        .map(|file| file.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let had = std::fs::read(&files[0]).unwrap();
    std::fs::write(&files[0], vec![b'x'; had.len()]).unwrap();
    let (status, error) = kim.ask(&world, "board", json!({"team_ref": world.team}));
    assert_eq!(
        (status, error["code"].as_str()),
        (500, Some("internal")),
        "{error}"
    );
    let reference = text(&error["details"], "reference");
    assert!(
        reference.len() == 9 && reference.as_bytes()[4] == b'-',
        "{reference}"
    );
    assert_eq!(
        error["message"],
        format!(
            "Something went wrong on the server. Whoever runs it finds what it was in its log, by the reference {reference}."
        )
    );
    let log = world.log();
    let line = log.lines().find(|line| line.contains(&reference)).unwrap();
    assert!(line.contains("the board's app failed at board"), "{line}");
    assert!(!line.contains("kim") && !line.contains(&world.team), "{line}");
    let again = kim.ask(&world, "board", json!({"team_ref": world.team})).1;
    // Every page that meets it asks again: in a minute it has one line, and all of them one reference.
    assert_eq!(text(&again["details"], "reference"), reference);
    assert_eq!(world.log().matches("the board's app failed at").count(), 1);
}

/// A page that stopped gets a reference for whoever is signed in, and the log says where it was and no word of theirs.
#[test]
fn a_page_that_stopped_is_in_the_log_by_its_reference() {
    let world = World::new("app-stopped");
    let what = json!({"kind": "TypeError", "place": "1:58231", "app": "app-0a1b2c3d", "words": "my text"});
    let (status, _) = Browser::default().ask(&world, "fault", what.clone());
    assert_eq!(status, 401);
    let mut kim = world.invited("kim");
    let reference = text(&kim.ok(&world, "fault", what.clone()), "reference");
    let line = format!("stopped in a browser, reference {reference}: TypeError at 1:58231 of app-0a1b2c3d");
    assert!(world.log().contains(&line), "{}", world.log());
    assert!(!world.log().contains("my text"));
    let more = (0..5).filter(|_| kim.ok(&world, "fault", what.clone()).get("reference").is_some());
    assert_eq!(more.count(), 2, "so many of one person a minute");
    let mut lou = world.invited("lou");
    let hers = text(&lou.ok(&world, "fault", what), "reference");
    assert_ne!(hers, reference, "and nobody else has fewer for it");
}

/// Whoever types the server's name comes to the app, and a wrong address has a page; what the contract says stays as it is.
#[test]
fn a_browser_at_any_address_of_the_server_gets_a_page() {
    let world = World::new("app-anywhere");
    let mut kim = Browser::default();
    let mut ask = |method: &str, target: &str, accept: &str| {
        kim.send(&world, method, target, &[("Accept", accept)], "")
    };
    let page = "text/html,application/xhtml+xml,*/*;q=0.8";
    let start = ask("GET", "/", page);
    assert_eq!((start.status, start.header("location")), (303, Some("/app/")));
    for target in ["/board", "/index.php", "/app/none.txt", "/v2/info"] {
        let wrong = ask("GET", target, page);
        assert_eq!(
            (wrong.status, wrong.said()["is"].as_str()),
            (404, Some("not_there")),
            "{target}"
        );
        assert_eq!(wrong.header("cache-control"), Some("no-store"), "{target}");
    }
    for (method, target, accept) in [
        ("GET", "/", "*/*"),
        ("GET", "/v1/none", page),
        ("POST", "/board", page),
        ("GET", "/favicon.ico", "image/png,*/*"),
    ] {
        let answer = ask(method, target, accept);
        assert_eq!(
            (answer.status, answer.json()["ok"].as_bool()),
            (404, Some(false)),
            "{method} {target}"
        );
    }
}

/// Whoever goes back to the page of a link after a sign-in without one, or whose mail cut the link off, is told to open it.
#[test]
fn a_sign_in_that_came_with_no_link_leaves_none_to_go_on_with() {
    let world = World::new("app-no-link");
    let mut kim = Browser::default();
    let page = kim.sign_in(&world, "kim", json!({"provider": "google"}));
    assert_eq!(page.said()["is"], "unknown_account", "{}", page.body);
    for name in ["link", "refuse-link"] {
        let (status, error) = kim.ask(&world, name, json!({"again": true}));
        assert_eq!(
            (status, &error["details"]["reason"]),
            (409, &json!("begin_again")),
            "{error}"
        );
    }
    // It is tried again all the same as what it was.
    kim.ok(&world, "sign-in", json!({"provider": "google", "again": true}));
}

#[test]
fn a_link_that_ended_while_its_reader_was_at_the_provider_lets_nobody_in() {
    let world = World::new("app-ended");
    let invited = world.member("invite", json!({"name": "Kim"}));
    let link = text(&invited, "link");
    let (mut kim, mut second) = (Browser::default(), Browser::default());
    let what = json!({"provider": "google", "link": secret_of(&link)});
    let url = text(&kim.ok(&world, "sign-in", what.clone()), "url");
    world.member("withdraw", json!({"invitation_id": invited["invitation_id"]}));
    let page = kim.at_the_provider(&world, &url, "kim", |_| {});
    assert_eq!(page.status, 409);
    assert_eq!(page.said()["is"], "link_over", "{}", page.body);
    kim.is_signed_out(&world);

    // Two who opened one link: the first in has it.
    let link = text(&world.member("invite", json!({"name": "Kim"})), "link");
    let what = json!({"provider": "google", "link": secret_of(&link)});
    let (first_url, second_url) = (
        text(&kim.ok(&world, "sign-in", what.clone()), "url"),
        text(&second.ok(&world, "sign-in", what), "url"),
    );
    assert_eq!(kim.at_the_provider(&world, &first_url, "kim", |_| {}).status, 303);
    assert_eq!(
        second.at_the_provider(&world, &second_url, "lou", |_| {}).status,
        409
    );
    second.is_signed_out(&world);
}

#[test]
fn a_token_that_does_not_hold_signs_nobody_in() {
    let world = World::new("app-tokens");
    let link = text(&world.member("invite", json!({"name": "Kim"})), "link");
    let what = |provider: &str| json!({"provider": provider, "link": secret_of(&link)});
    type Change = Box<dyn Fn(&mut Value)>;
    let set = |member: &'static str, value: Value| -> Change {
        Box::new(move |claims| claims[member] = value.clone())
    };
    let changes: Vec<(&str, &str, Change)> = vec![
        (
            "google",
            "is for somebody else",
            set("aud", json!("another-server")),
        ),
        ("google", "is of another sign-in", set("nonce", json!("another"))),
        (
            "google",
            "is not Google",
            set("iss", json!("https://accounts.example")),
        ),
        ("google", "has ended", set("exp", json!(1_700_000_000))),
        (
            "microsoft",
            "is for somebody else",
            set("aud", json!("us-at-google")),
        ),
        (
            "microsoft",
            "is of another sign-in",
            set("nonce", json!("another")),
        ),
        (
            "microsoft",
            "is not Microsoft",
            set("tid", json!("22222222-2222-2222-2222-222222222222")),
        ),
    ];
    for (provider, why, change) in changes {
        let mut browser = Browser::default();
        let url = text(&browser.ok(&world, "sign-in", what(provider)), "url");
        let page = browser.at_the_provider(&world, &url, "kim", change);
        assert_eq!(page.status, 503, "{why}: {}", page.body);
        assert!(page.body.contains("did not confirm who you are"), "{}", page.body);
        browser.is_signed_out(&world);
        assert!(world.log().contains(why), "{why}: {}", world.log());
    }
    let mut browser = Browser::default();
    let url = text(&browser.ok(&world, "sign-in", what("google")), "url");
    let page = browser.at_the_provider_signed(&world, &url, "kim", "another-key.der", |_| {});
    assert_eq!(page.status, 503);
    assert!(
        world.log().contains("signature that does not hold"),
        "{}",
        world.log()
    );

    // A personal Microsoft account is refused in words of its own.
    let url = text(&browser.ok(&world, "sign-in", what("microsoft")), "url");
    let issuer = format!("{}/{PERSONAL}/v2.0", world.providers.microsoft.url);
    let page = browser.at_the_provider(&world, &url, "kim", |claims| {
        claims["tid"] = json!(PERSONAL);
        claims["iss"] = json!(issuer);
    });
    assert_eq!(page.status, 409);
    assert!(
        page.body.contains("takes no personal Microsoft account"),
        "{}",
        page.body
    );

    // A sign-in is its own browser's, its own provider's and good once.
    let url = text(&browser.ok(&world, "sign-in", what("google")), "url");
    let page = Browser::default().at_the_provider(&world, &url, "kim", |_| {});
    assert!(
        page.status == 409 && page.body.contains("not begun in this browser"),
        "{}",
        page.body
    );
    let state = &members(url.split_once('?').unwrap().1)["state"];
    let kept = browser.cookies.clone();
    let page = browser.get(&world, &format!("/app/signed-in/microsoft?state={state}&code=x"));
    assert!(
        page.status == 409 && page.body.contains("not begun in this browser"),
        "{}",
        page.body
    );
    browser.cookies = kept;
    let page = browser.get(&world, "/app/signed-in/google?state=another&code=x");
    assert!(
        page.status == 409 && page.body.contains("not begun in this browser"),
        "{}",
        page.body
    );

    // None of them used the link.
    assert_eq!(browser.sign_in(&world, "kim", what("google")).status, 303);

    // A secret the provider does not take any more is said to be that.
    std::fs::write(world.scratch.join("secret"), "replaced").unwrap();
    let page = Browser::default().sign_in(&world, "kim", json!({"provider": "google"}));
    assert_eq!(page.status, 503);
    assert!(
        page.body.contains("does not take this server&#39;s own secret")
            || page.body.contains("own secret any more"),
        "{}",
        page.body
    );
    // And the new one is used without a restart.
    std::fs::write(world.scratch.join("secret"), SECRET).unwrap();
    assert_eq!(
        Browser::default()
            .sign_in(&world, "kim", json!({"provider": "google"}))
            .status,
        303
    );
    // A file that holds nothing, or is not there, is not told as the provider's refusal of the one before.
    std::fs::write(world.scratch.join("secret"), "\n").unwrap();
    for _ in 0..2 {
        let page = Browser::default().sign_in(&world, "kim", json!({"provider": "google"}));
        assert_eq!(page.status, 503);
        assert!(page.body.contains("did not confirm who you are"), "{}", page.body);
        let _ = std::fs::remove_file(world.scratch.join("secret"));
    }
    let log = world.log();
    assert!(log.contains("client secret holds nothing"), "{log}");
}

#[test]
fn a_members_own_link_asks_whether_it_is_theirs() {
    let world = World::new("app-own");
    let opened = world.member("open", json!({}));
    assert_eq!(opened["app_url"], "https://brigade.example.com/app/");
    let link = secret_of(&text(&opened, "link"));
    let mut dana = Browser::default();
    let looked = dana.ok(&world, "link", json!({"link": link}));
    assert_eq!(looked["installation"]["human_label"], "dana");
    // Without a yes nothing begins, and a no ends it.
    let (status, error) = dana.ask(&world, "sign-in", json!({"provider": "google", "link": link}));
    assert_eq!(
        (status, error["details"]["field"].as_str()),
        (400, Some("mine")),
        "{error}"
    );
    dana.ok(&world, "refuse-link", json!({"link": link}));
    let (status, _) = dana.ask(
        &world,
        "sign-in",
        json!({"provider": "google", "link": link, "mine": true}),
    );
    assert_eq!(status, 409);

    let mut dana = world.owner_in();
    assert_eq!(dana.me(&world)["teams"][0]["owner"], true);
    // The member needs no link from now on.
    let opened = world.member("open", json!({}));
    assert_eq!(opened.get("link"), None, "{opened}");

    // Another account of hers, which signs in alone afterwards.
    let page = dana.sign_in(&world, "dana-at-home", json!({"provider": "google", "add": true}));
    assert_eq!(
        page.header("location"),
        Some("/app/sign-in#added"),
        "{}",
        page.body
    );
    let mut home = Browser::default();
    assert_eq!(
        home.sign_in(&world, "dana-at-home", json!({"provider": "google"}))
            .status,
        303
    );
    assert_eq!(
        home.me(&world)["teams"][0]["person_id"],
        dana.me(&world)["teams"][0]["person_id"]
    );
    // Out everywhere is out with every account of hers.
    home.ok(&world, "sign-out", json!({"everywhere": true}));
    dana.is_signed_out(&world);
    let page = dana.sign_in(&world, "dana", json!({"provider": "microsoft"}));
    assert_eq!(page.status, 303, "{}", page.body);
    let (status, _) = Browser::default().ask(&world, "sign-in", json!({"provider": "google", "add": true}));
    assert_eq!(status, 401);
    // Begun by one and completed when another is signed in in the browser: it is added to neither.
    let url = text(
        &dana.ok(&world, "sign-in", json!({"provider": "google", "add": true})),
        "url",
    );
    let kim = world.invited("kim");
    dana.cookies.extend(kim.cookies.clone());
    assert_eq!(
        dana.at_the_provider(&world, &url, "dana-elsewhere", |_| {})
            .status,
        409
    );
}

#[test]
fn who_is_signed_in_invites_and_the_owner_removes() {
    let mut world = World::new("app-acts");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let invited = kim.ok(&world, "invite", json!({"team_ref": team, "name": "Lou"}));
    let link = secret_of(&text(&invited, "link"));
    let mut lou = Browser::default();
    assert_eq!(
        lou.sign_in(&world, "lou", json!({"provider": "microsoft", "link": link}))
            .status,
        303
    );
    let waiting = kim.ok(&world, "invite", json!({"team_ref": team, "name": "Max"}));
    let what = json!({"team_ref": team, "invitation_id": waiting["invitation_id"]});
    let (status, _) = lou.ask(&world, "withdraw", what.clone());
    assert_eq!(status, 400, "another's invitation is none that Lou can see");
    kim.ok(&world, "withdraw", what);

    // Kim opens an invitation of somebody else's: Kim is in the team, so it goes on waiting.
    let link = text(&world.member("invite", json!({"name": "Pat"})), "link");
    let page = kim.sign_in(
        &world,
        "kim",
        json!({"provider": "google", "link": secret_of(&link)}),
    );
    assert_eq!(page.header("location"), Some("/app/sign-in#already-in"));
    kim.ok(&world, "link", json!({"link": secret_of(&link)}));

    // A restart signs nobody out, and only the owner removes.
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let person = |browser: &mut Browser| browser.me(&world)["teams"][0]["person_id"].clone();
    let (kims, lous) = (person(&mut kim), person(&mut lou));
    let (status, _) = kim.ask(&world, "remove", json!({"team_ref": team, "person_id": lous}));
    assert_eq!(status, 403);
    let removed = dana.ok(&world, "remove", json!({"team_ref": team, "person_id": kims}));
    assert_eq!(
        (&removed["name"], &removed["changed"]),
        (&json!("kim"), &json!(true))
    );
    kim.is_let_go(&world);
    lou.me(&world);
    let page = kim.sign_in(&world, "kim", json!({"provider": "google"}));
    assert_eq!(page.status, 409);

    // Out here, and out everywhere.
    let mut elsewhere = Browser::default();
    assert_eq!(
        elsewhere
            .sign_in(&world, "lou", json!({"provider": "microsoft"}))
            .status,
        303
    );
    let before = lou.cookies.clone();
    lou.ok(&world, "sign-out", json!({}));
    assert!(lou.cookies.is_empty());
    lou.cookies = before;
    lou.is_signed_out(&world);
    elsewhere.me(&world);
    assert_eq!(
        lou.sign_in(&world, "lou", json!({"provider": "microsoft"}))
            .status,
        303
    );
    lou.ok(&world, "sign-out", json!({"everywhere": true}));
    elsewhere.is_signed_out(&world);
}

#[test]
fn a_page_of_one_account_does_nothing_as_another_that_signed_in_in_its_browser() {
    let world = World::new("app-account");
    let (mut kim, mut lou) = (world.invited("kim"), world.invited("lou"));
    let id = |browser: &mut Browser| browser.me(&world)["account"]["id"].as_str().unwrap().to_owned();
    let (kims, lous) = (id(&mut kim), id(&mut lou));
    assert_ne!(kims, lous);
    assert_eq!(kims.len(), 64, "{kims}");
    // Lou signs in where Kim's page is open: the cookie is Lou's, and the page still says that it is Kim's.
    let ask = |browser: &mut Browser, name: &str, body: &Value, account: &str| {
        let headers = [
            ("Origin", world.address),
            ("Brigade-App", "1"),
            ("Brigade-Account", account),
        ];
        let page = browser.send(
            &world,
            "POST",
            &format!("/app/api/{name}"),
            &headers,
            &body.to_string(),
        );
        (page.status, page.json())
    };
    let team = json!({"team_ref": world.team});
    let adds = act(&world, 7, json!({"do": "add", "title": "Of Kim's page"}));
    let nothing = json!({});
    // Whatever a page can ask for once it has an account.
    for (name, body) in [
        ("act", &adds),
        ("board", &team),
        ("people", &team),
        ("sign-out", &nothing),
        ("changes", &team),
        ("item", &team),
        ("project", &team),
        ("requirement", &team),
        ("release", &team),
        ("search", &team),
        ("texts", &team),
        ("sign-in", &nothing),
        ("invite", &team),
        ("withdraw", &team),
        ("remove", &team),
        ("name-person", &team),
        ("describe-person", &team),
        ("join-persons", &team),
        ("part-installation", &team),
        ("confirm-list", &team),
        ("star", &team),
    ] {
        for account in [kims.as_str(), "", "x"] {
            let (status, answer) = ask(&mut lou, name, body, account);
            assert_eq!(
                (status, answer["error"]["code"].as_str()),
                (401, Some("unauthenticated")),
                "{name} {account}: {answer}"
            );
        }
    }
    assert!(!world.changes().keys().any(|path| path.starts_with("items/")));
    // Lou is signed in still, `me` says to any page who is, and Lou's own page does what it asks.
    assert_eq!(
        ask(&mut lou, "me", &json!({}), &kims).1["result"]["account"]["id"],
        lous.as_str()
    );
    let (status, answer) = ask(&mut lou, "act", &adds, &lous);
    assert_eq!(status, 200, "{answer}");
}

#[test]
fn a_request_is_the_apps_own_page_s_and_nothing_personal_is_in_the_log() {
    let world = World::new("app-guard");
    let mut kim = world.invited("kim");
    let ours = ("Origin", "https://brigade.example.com");
    for headers in [
        vec![],
        vec![ours],
        vec![("Brigade-App", "1")],
        vec![("Origin", "https://evil.example"), ("Brigade-App", "1")],
        vec![("Origin", "null"), ("Brigade-App", "1")],
        vec![
            ("Origin", "https://brigade.example.com.evil.example"),
            ("Brigade-App", "1"),
        ],
    ] {
        let page = kim.send(&world, "POST", "/app/api/sign-out", &headers, "{}");
        assert_eq!(page.status, 400, "{headers:?}: {}", page.body);
    }
    kim.me(&world);
    let headers = [ours, ("Brigade-App", "1")];
    assert_eq!(kim.send(&world, "GET", "/app/api/me", &headers, "").status, 400);
    assert_eq!(
        kim.send(&world, "POST", "/app/api/nothing", &headers, "{}")
            .status,
        404
    );
    let anything = act(&world, 1, json!({"do": "add", "title": "x"})).to_string();
    let forged = [("Origin", "https://evil.example"), ("Brigade-App", "1")];
    assert_eq!(
        kim.send(&world, "POST", "/app/api/act", &forged, &anything)
            .status,
        400
    );
    assert!(!world.changes().keys().any(|path| path.starts_with("items/")));
    assert_eq!(
        kim.send(&world, "POST", "/app/api/me", &headers, "[]").status,
        400
    );
    for path in [
        "/app/",
        "/app/join",
        "/app/sign-in",
        "/app/google-light.png",
        "/app/google-dark.png",
        "/app/microsoft.svg",
        "/app/google-sans.woff2",
        "/app/licences.txt",
        "/app/7c1d1c1e/board",
    ] {
        let page = kim.get(&world, path);
        assert_eq!(page.status, 200, "{path}");
        for (name, holds) in [
            ("content-security-policy", "default-src 'none'; script-src 'self'"),
            ("content-security-policy", "frame-ancestors 'none'"),
            ("referrer-policy", "same-origin"),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
            ("strict-transport-security", "max-age="),
        ] {
            assert!(
                page.header(name).is_some_and(|value| value.contains(holds)),
                "{path}: {}",
                page.head
            );
        }
    }
    assert_eq!(kim.get(&world, "/app").header("location"), Some("/app/"));
    for path in [
        "/app/nothing.js",
        "/app/app-00000000.js",
        "/application",
        "/app/sign-in/x.html",
    ] {
        assert_eq!(kim.get(&world, path).status, 404, "{path}");
    }

    // A page says what the rules say, and never as HTML.
    let info = world.server.post(None, "/v1/info", &json!({})).1;
    let capabilities = info["result"]["capabilities"].as_array().unwrap();
    assert!(capabilities.contains(&json!("board.app")), "{info}");

    let log = world.log();
    assert!(
        log.contains("people sign in to it with Google and Microsoft"),
        "{log}"
    );
    assert!(
        log.contains("client secret at Microsoft ended on 2000-01-01, by the app"),
        "{log}"
    );
    assert!(log.contains("invited somebody to the board of team ops"), "{log}");
    assert!(
        log.contains("a person signed in to the board of team ops"),
        "{log}"
    );
    let cookie = &kim.cookies["__Host-brigade"];
    for never in [
        "kim",
        "example.com/app/join",
        SECRET,
        "id of",
        "code-",
        cookie.as_str(),
        "/authorize",
    ] {
        assert!(!log.contains(never), "{never}: {log}");
    }
    let data = std::fs::read_dir(world.scratch.join("data")).unwrap();
    assert!(data.count() > 0);
}

/// A request with its headers, answered as bytes, on a connection that may be used again.
struct Line {
    stream: TcpStream,
    head: String,
    /// What was asked last.
    asked: String,
    wrote: Wrote,
}

impl Line {
    fn to(world: &World, browser: &Browser) -> Self {
        let authority = world.server.url.strip_prefix("http://").unwrap();
        let wrote = world.server.wrote();
        let stream = wrote.or_said("a connection", TcpStream::connect(authority));
        stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let cookies: Vec<String> = browser
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let head = format!(
            "Host: {authority}\r\nOrigin: {}\r\nBrigade-App: 1\r\nCookie: {}\r\n",
            world.address,
            cookies.join("; ")
        );
        Self {
            stream,
            head,
            asked: String::new(),
            wrote,
        }
    }

    fn sends(&mut self, target: &str, more: &str, body: &Value) {
        let body = body.to_string();
        let request = format!(
            "POST {target} HTTP/1.1\r\n{}{more}Content-Length: {}\r\n\r\n{body}",
            self.head,
            body.len()
        );
        self.write(target, request.as_bytes());
    }

    fn write(&mut self, target: &str, bytes: &[u8]) {
        target.clone_into(&mut self.asked);
        self.wrote.or_said(target, self.stream.write_all(bytes));
    }

    fn read(&mut self, bytes: &mut [u8]) {
        self.wrote.or_said(&self.asked, self.stream.read_exact(bytes));
    }

    /// Sends a body whose control character is the byte `with` instead, and reads the answer.
    fn sends_bytes(&mut self, target: &str, body: &[u8], with: u8) -> (u16, Value) {
        let body: Vec<u8> = body
            .iter()
            .map(|byte| if *byte == 1 { with } else { *byte })
            .collect();
        assert!(body.contains(&with));
        let head = format!(
            "POST {target} HTTP/1.1\r\n{}Content-Length: {}\r\n\r\n",
            self.head,
            body.len()
        );
        self.write(target, &[head.as_bytes(), &body].concat());
        let (head, body) = self.answer();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        let envelope: Value = serde_json::from_slice(&body).unwrap();
        (status, envelope["error"].clone())
    }

    /// The head and the body of one answer, and nothing of the next.
    fn answer(&mut self) -> (String, Vec<u8>) {
        let mut head = Vec::new();
        let mut byte = [0];
        while !head.ends_with(b"\r\n\r\n") {
            self.read(&mut byte);
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .unwrap();
        let mut body = vec![0; length.parse().unwrap()];
        self.read(&mut body);
        (head, body)
    }

    /// Whether an answer has begun to come, without waiting for one.
    fn is_answered(&self) -> bool {
        self.stream.set_nonblocking(true).unwrap();
        let is = self.stream.peek(&mut [0]).is_ok_and(|bytes| bytes > 0);
        self.stream.set_nonblocking(false).unwrap();
        is
    }

    /// Whether the server has closed it.
    fn is_closed(&mut self) -> bool {
        matches!(self.stream.read(&mut [0]), Ok(0) | Err(_))
    }
}

fn example(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../app/examples/{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The members of a work item that do not say who a person is: a server gives its own ids.
fn told(item: &Value) -> Value {
    let mut item = item.clone();
    for member in ["assignee_id", "assignee_may_be", "answered_by"] {
        item.as_object_mut().unwrap().remove(member);
    }
    if let Some(commented) = item.get_mut("commented") {
        let mut counts: Vec<_> = commented
            .as_object()
            .unwrap()
            .values()
            .map(|count| count.as_u64().unwrap())
            .collect();
        counts.sort_unstable();
        *commented = counts.into();
    }
    for of in ["notes", "given"] {
        let Some(people) = item.get_mut(of) else {
            continue;
        };
        let mut all: Vec<Value> = people
            .as_object()
            .unwrap()
            .values()
            .flat_map(|of| of.as_array().unwrap().clone())
            .collect();
        for one in &mut all {
            one.as_object_mut().unwrap().remove("by_id");
        }
        *people = all.into();
    }
    item
}

/// The board that the app's examples are folded from, pushed by a member, reads over HTTP as they do.
#[test]
fn a_board_is_read_and_followed() {
    let world = World::new("app-board");
    let mut kim = world.invited("kim");
    let team = json!({"team_ref": world.team});
    let files = example("files");
    let first = usize::try_from(files["board"].as_u64().unwrap()).unwrap();
    let pushed = |files: &[Value]| {
        let changes: Vec<Value> = files
            .iter()
            .filter(|file| !text(file, "path").starts_with("people/"))
            .map(|file| json!({"path": file["path"], "content": file["text"]}))
            .collect();
        world.member("push", json!({"changes": changes}));
    };
    let files = files["files"].as_array().unwrap();
    pushed(&files[..first]);

    let board = kim.ok(&world, "board", team.clone());
    let wanted = &example("board")[0]["answers"]["result"];
    let items = |of: &Value| {
        of["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(told)
            .collect::<Vec<_>>()
    };
    assert_eq!(items(&board), items(wanted));
    assert_eq!(board["limits"], wanted["limits"]);
    assert_eq!(board["you"], kim.me(&world)["teams"][0]["person_id"]);
    assert_eq!(board["team_name"], "ops");
    assert_eq!(board["version"], env!("CARGO_PKG_VERSION"));
    let page = kim.get(&world, "/app/").body;
    let build = text(&board, "app");
    for name in [format!("/app/{build}.js"), format!("/app/{build}.css")] {
        assert!(page.contains(&name), "{page}");
        let page = kim.get(&world, &name);
        assert_eq!(page.status, 200);
        assert_eq!(
            page.header("cache-control"),
            Some("public, max-age=31536000, immutable")
        );
    }

    // Nothing new: at once, and after a wait.
    let mut asked = json!({"team_ref": world.team, "after": board["cursor"], "wait_seconds": 1});
    let nothing = kim.ok(&world, "changes", asked.clone());
    assert_eq!(
        (&nothing["items"], &nothing["cursor"]),
        (&json!([]), &board["cursor"])
    );
    assert_eq!(nothing.get("lists"), None, "{nothing}");

    // What a member changes reaches a browser that waits.
    asked["wait_seconds"] = json!(30);
    let mut line = Line::to(&world, &kim);
    line.sends("/app/api/changes", "", &asked);
    std::thread::sleep(Duration::from_millis(200));
    let began = std::time::Instant::now();
    pushed(&files[first..]);
    let (_, body) = line.answer();
    assert!(began.elapsed() < Duration::from_secs(10));
    let changed: Value = serde_json::from_slice(&body).unwrap();
    let wanted = &example("changes")[0]["answers"]["result"];
    assert_eq!(items(&changed["result"]), items(wanted));
    let again = kim.ok(&world, "board", team.clone());
    assert_eq!(changed["result"]["cursor"], again["cursor"]);
    assert!(again["position"].as_u64() > board["position"].as_u64());

    // A cursor that is nobody's has the board read whole again.
    asked["after"] = json!("b1.1.00000000000000000000000000000000");
    assert_eq!(kim.ok(&world, "changes", asked.clone()), json!({"reset": true}));

    let id = text(&items(wanted)[0], "id");
    let item = kim.ok(&world, "item", json!({"team_ref": world.team, "id": id}));
    assert_eq!(
        (&item["item"]["id"], &item["position"]),
        (&json!(id), &again["position"])
    );
    let (status, error) = kim.ask(&world, "item", json!({"team_ref": world.team, "id": "nobody"}));
    assert_eq!(
        (status, error["message"].as_str()),
        (404, Some("The board has no such work item."))
    );
    let found = kim.ok(
        &world,
        "search",
        json!({"team_ref": world.team, "query": "field"}),
    );
    assert_eq!(found["found"][0]["in"], "title", "{found}");

    // Nobody waits longer than half a minute.
    let (status, _) = kim.ask(
        &world,
        "changes",
        json!({"team_ref": world.team, "after": "x", "wait_seconds": 31}),
    );
    assert_eq!(status, 400);
}

/// What a session says reaches whoever has the app open, with no session of their own, and with it the open work that it names.
#[test]
fn a_page_that_waits_hears_what_a_session_says() {
    let mut world = World::new("app-says");
    let mut kim = world.invited("kim");
    let team = json!({"team_ref": world.team});
    let mut add = |n: u32, act: Value| kim.ok(&world, "act", self::act(&world, n, act))["item"].clone();
    let one = add(1, json!({"do": "add", "title": "The link is shown"}));
    let lists = kim.ok(&world, "board", team.clone())["lists"].clone();
    assert!(
        lists
            .as_array()
            .unwrap()
            .iter()
            .any(|list| list["key"] == "doing"),
        "{lists}"
    );
    kim.ok(
        &world,
        "act",
        act(&world, 2, json!({"do": "move", "id": one["id"], "list": "doing"})),
    );
    let registration = json!({
        "team_ref": world.team, "harness": "claude-code", "harness_version": "2.1.220", "session_name": "alpha",
        "activity": "busy", "inbound": "accept", "lease_seconds": 600,
    });
    let session = world
        .server
        .ok(&world.owner, "/v1/session/register", &registration);
    let session = text(&session, "session_id");
    let says = |world: &World, sentence: &str| {
        let ask = json!({"session_id": session, "heartbeat": {"session_description": sentence}});
        world.server.ok(&world.owner, "/v1/session/heartbeat", &ask);
    };
    let board = kim.ok(&world, "board", team.clone());
    let silent = &board["sessions"]["say"][0];
    assert_eq!(
        (&silent["text"], &silent["by"], &silent["on"], silent.get("at")),
        (&json!(""), &json!("dana"), &json!([]), None)
    );
    let ask = |of: &Value, wait: u32| json!({"team_ref": world.team, "after": of["cursor"], "sessions": of["sessions"]["name"], "wait_seconds": wait});

    // It waits, and is told at once.
    let (mut line, asked) = (Line::to(&world, &kim), ask(&board, 30));
    line.sends("/app/api/changes", "", &asked);
    std::thread::sleep(Duration::from_millis(200));
    let began = Instant::now();
    let sentence = format!("{}: the link is shown.", one["number"]);
    says(&world, &sentence);
    let (_, body) = line.answer();
    // Where the sentence woke nobody, the answer would come after the thirty seconds.
    assert!(began.elapsed() < Duration::from_secs(25), "{:?}", began.elapsed());
    let changed: Value = serde_json::from_slice(&body).unwrap();
    let changed = &changed["result"];
    let said = changed["sessions"]["say"][0].clone();
    assert_eq!(
        (&said["text"], &said["by"], &said["on"], &said["first"]),
        (
            &json!(sentence),
            &json!("dana"),
            &json!([one["id"]]),
            &json!(true)
        ),
        "{changed}"
    );
    assert!(
        said["at"].is_string() && said.get("session_id").is_none(),
        "{said}"
    );
    assert_eq!(changed["cursor"], board["cursor"], "nothing of the board changed");
    let whole = kim.ok(&world, "item", json!({"team_ref": world.team, "id": one["id"]}));
    assert!(whole["item"]["in_progress_since"].is_string(), "{whole}");

    // A page that does not ask for them is not woken by them; one that has them is told nothing twice.
    let quiet = kim.ok(&world, "changes", ask(changed, 0));
    assert_eq!(quiet.get("sessions"), None, "{quiet}");
    let mut without = ask(&board, 0);
    without.as_object_mut().unwrap().remove("sessions");
    assert_eq!(kim.ok(&world, "changes", without).get("sessions"), None);

    // The work is over: the sentence is told of still, and is of no open work.
    let end = |is: &str| json!({"do": "state", "id": one["id"], "is": is});
    kim.ok(&world, "act", act(&world, 3, end("done")));
    let over = kim.ok(&world, "changes", ask(changed, 0));
    let said = &over["sessions"]["say"][0];
    assert_eq!(
        (&said["text"], &said["on"]),
        (&json!(sentence), &json!([])),
        "{over}"
    );
    kim.ok(&world, "act", act(&world, 4, end("open")));

    // The server starts again: the sentence is as old as it was.
    let had = kim.ok(&world, "board", team.clone())["sessions"].clone();
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let again = kim.ok(&world, "board", team.clone());
    assert_eq!(again["sessions"], had);
    // With its session it is gone.
    world
        .server
        .ok(&world.owner, "/v1/session/close", &json!({"session_id": session}));
    assert_eq!(
        kim.ok(&world, "board", team.clone())["sessions"]["say"],
        json!([])
    );

    // Somebody who was removed is nobody on the board, though their computer is still in the team: what it says is told of
    // while it names work in progress, and not otherwise.
    let joined = json!({"join_secret": world.secret, "human_label": "lou"});
    let (_, joined) = world.server.post(None, "/v1/team/join", &joined);
    let lou = text(&joined["result"], "credential");
    let mut registration = registration;
    registration["session_description"] = json!("Reading the mail.");
    let lous = world.server.ok(&lou, "/v1/session/register", &registration);
    let lous = text(&lous, "session_id");
    let mut owner = world.owner_in();
    let mut say = |world: &World| kim.ok(world, "board", team.clone())["sessions"]["say"].clone();
    let there = say(&world);
    let id = text(&there[0], "by_id");
    assert_eq!(there[0]["text"], json!("Reading the mail."), "{there}");
    owner.ok(&world, "remove", json!({"team_ref": world.team, "person_id": id}));
    assert_eq!(say(&world), json!([]));
    let ask = json!({"session_id": lous, "heartbeat": {"session_description": sentence}});
    world.server.ok(&lou, "/v1/session/heartbeat", &ask);
    let there = say(&world);
    assert_eq!(
        (&there[0]["by"], there[0].get("by_id")),
        (&json!("lou"), None),
        "{there}"
    );
}

/// An act of the app's, with an id of its own when `act_id` is a number.
fn act(world: &World, act_id: u32, act: Value) -> Value {
    json!({"team_ref": world.team, "act_id": format!("0b5c1a52-7d0e-4c55-9b1e-{act_id:012x}"), "act": act})
}

impl World {
    /// The changes the server has of the board, by path.
    fn changes(&self) -> BTreeMap<String, Value> {
        let (mut had, mut after) = (BTreeMap::new(), Value::Null);
        loop {
            let read = self.member("changes", json!({"after": after}));
            let changes = read["changes"].as_array().unwrap();
            if changes.is_empty() {
                return had;
            }
            for change in changes {
                let content = serde_json::from_str(change["content"].as_str().unwrap()).unwrap();
                had.insert(text(change, "path"), content);
            }
            after = read["cursor"].clone();
        }
    }
}

/// A person's act is one file of the board, whatever is sent again: a colleague's change and a server that was cut off
/// may be between the two.
#[test]
fn an_act_is_done_once() {
    let mut world = World::new("app-act");
    let mut kim = world.invited("kim");
    let you = kim.me(&world)["teams"][0]["person_id"].clone();
    let add = act(&world, 1, json!({"do": "add", "title": "  Send   the mail "}));
    let added = kim.ok(&world, "act", add.clone());
    assert_eq!(
        (&added["changed"], &added["item"]["title"]),
        (&json!(true), &json!("Send the mail"))
    );
    let id = text(&added["item"], "id");
    let path = |changes: &BTreeMap<String, Value>| {
        let mut paths = changes.keys().filter(|path| path.starts_with("items/"));
        (paths.next().unwrap().clone(), paths.count())
    };
    let changes = world.changes();
    let (first, more) = path(&changes);
    assert_eq!(more, 0);
    let change = &changes[&first];
    assert_eq!((&change["by"], &change["by_id"]), (&json!("kim"), &you));
    assert_eq!(change.get("session"), None);
    // Nobody changed this board's lists, so no file says which they are.
    let board = kim.ok(&world, "board", json!({"team_ref": world.team}));
    let lists = board["lists"].as_array().unwrap().iter();
    let keys: Vec<String> = lists.map(|list| text(list, "key")).collect();
    assert_eq!(keys, ["todo", "doing", "done"]);
    assert_eq!(added["item"]["list"], "todo");

    // The colleague's change comes from their machine, and the server ends as in a power cut.
    let closes = json!({"v": 1, "item": id, "seq": 2, "at": "2026-12-24T00:00:00Z", "by": "sam", "session": "s",
                        "set": {"closed": true}});
    let theirs = json!({"path": format!("items/{id}/000000002-1767225600000-00000001.json"), "content": closes.to_string()});
    world.member("push", json!({"changes": [theirs]}));
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let mut upper = add.clone();
    upper["act_id"] = json!(text(&add, "act_id").to_uppercase());
    for again in [&add, &upper] {
        let again = kim.ok(&world, "act", again.clone());
        assert_eq!(
            (&again["changed"], &again["item"]["id"], &again["item"]["state"]),
            (&json!(true), &json!(id), &json!("ended"))
        );
        assert!(
            again.get("lists").is_some(),
            "it is told all it may have missed: {again}"
        );
    }
    assert_eq!(path(&world.changes()).1, 1);

    // The same id is another act of another person, on their own.
    let mut lee = world.invited("lee");
    let theirs = lee.ok(&world, "act", add.clone());
    assert_ne!(theirs["item"]["id"], json!(id));
    assert_eq!(theirs["item"]["number"], 2);

    // What the server does not take, it says, and it writes nothing.
    let entries = world.changes().len();
    let comment = |body: &str| act(&world, 2, json!({"do": "comment", "id": id, "text": body}));
    let headers = [("Origin", world.address), ("Brigade-App", "1")];
    let half = comment("cut").to_string().replace("cut", "\\ud83d");
    let page = kim.send(&world, "POST", "/app/api/act", &headers, &half);
    assert_eq!(page.status, 400);
    assert!(
        text(&page.json()["error"], "message").contains("no character"),
        "{}",
        page.body
    );
    let mut line = Line::to(&world, &kim);
    let (status, error) = line.sends_bytes(
        "/app/api/act",
        &comment("cut").to_string().replace("cut", "\u{1}").into_bytes(),
        0xff,
    );
    assert_eq!(
        (status, &error["details"]["reason"]),
        (400, &json!("malformed_json"))
    );
    let mut unnamed = comment("x");
    unnamed["act_id"] = json!("not-a-uuid");
    let unknown = act(&world, 3, json!({"do": "delete", "id": id}));
    let nobody = act(&world, 3, json!({"do": "assign", "id": id}));
    for (body, field) in [(unnamed, "act_id"), (unknown, "act"), (nobody, "act")] {
        let (status, error) = kim.ask(&world, "act", body);
        assert_eq!(
            (status, &error["details"]["field"]),
            (400, &json!(field)),
            "{error}"
        );
    }
    let (status, error) = kim.ask(&world, "act", comment(&"x".repeat(1 << 20)));
    assert_eq!((status, &error["details"]["field"]), (400, &json!("body")));
    let (status, error) = kim.ask(&world, "act", comment(" "));
    assert_eq!(
        (status, &error["message"]),
        (400, &json!("The comment is empty."))
    );
    assert_eq!(world.changes().len(), entries);

    // The longest text there can be, over the longest there was.
    let long = |of: &str| of.repeat(65_536);
    for (n, was, is) in [
        (4, String::new(), long("\u{1d11e}")),
        (5, long("\u{1d11e}"), long("\u{1d122}")),
    ] {
        let edit = json!({"do": "edit", "id": id, "description": {"was": was, "is": is}});
        assert_eq!(kim.ok(&world, "act", act(&world, n, edit))["changed"], true);
    }
    let whole = kim.ok(&world, "item", json!({"team_ref": world.team, "id": id}));
    assert_eq!(whole["item"]["description"], json!(long("\u{1d122}")));
}

/// The four acts on a decision, by two people: each is written down as the word of who is signed in, whoever the act
/// says that it is of.
#[test]
fn a_decision_is_the_word_of_who_is_signed_in() {
    let world = World::new("app-decision");
    let (mut kim, mut lee) = (world.invited("kim"), world.invited("lee"));
    let person = |of: &mut Browser| of.me(&world)["teams"][0]["person_id"].clone();
    let (kims, lees) = (person(&mut kim), person(&mut lee));
    let add = act(&world, 1, json!({"do": "add", "title": "Pick the colour"}));
    let on = format!("items/{}", text(&kim.ok(&world, "act", add)["item"], "id"));
    let ask = json!({"do": "add-decision", "in": on, "question": "Which colour?", "of": {"person_id": lees}});
    let asked = kim.ok(&world, "act", act(&world, 2, ask));
    let question = asked["decision"].clone();
    assert_eq!(asked["asked"][0]["of_id"], lees);

    let forged = json!({"do": "answer-decision", "in": on, "version": question, "answer": "Teal.",
                        "given_by": "lee", "given_by_id": lees, "by_session": true});
    let news = kim.ok(&world, "act", act(&world, 3, forged))["decision"].clone();
    let back = json!({"do": "take-back-decision", "in": on, "version": news});
    let open = kim.ok(&world, "act", act(&world, 4, back));
    assert_eq!(open["asked"][0]["version"], question);
    let own = json!({"do": "answer-decision", "in": on, "version": question, "answer": "Red."});
    let settled = lee.ok(&world, "act", act(&world, 1, own));
    assert_eq!(settled["asked"], json!([]));
    let again = json!({"do": "add-decision", "in": on, "question": "How soon?"});
    let second = kim.ok(&world, "act", act(&world, 5, again))["decision"].clone();
    let withdrawn = json!({"do": "withdraw-decision", "in": on, "version": second, "why": "It is done."});
    assert_eq!(
        kim.ok(&world, "act", act(&world, 6, withdrawn))["asked"],
        json!([])
    );

    let written: Vec<Value> = world.changes().into_values().collect();
    let answers = written
        .iter()
        .filter(|change| change["decision"]["answer"].is_string());
    let whose = |change: &Value| {
        let decision = &change["decision"];
        (
            decision["answer"].clone(),
            decision["given_by_id"].clone(),
            change["by_id"].clone(),
            decision.get("by_session").cloned(),
        )
    };
    let mut whose: Vec<_> = answers.map(whose).collect();
    whose.sort_by_key(|one| one.0.to_string());
    assert_eq!(
        whose,
        [
            (json!("Red."), lees.clone(), lees, None),
            (json!("Teal."), kims.clone(), kims, None)
        ]
    );
}

/// Two people at one work item, and members' machines that push all the while: each act is there once, also one that
/// had to be sent again, and what one wrote over the other's text is refused.
#[test]
fn acts_of_several_people_meet_the_pushes_of_members() {
    const PUSHES: usize = 60;
    let world = World::new("app-acts-meet");
    let (mut kim, mut lee) = (world.invited("kim"), world.invited("lee"));
    let added = kim.ok(
        &world,
        "act",
        act(&world, 1, json!({"do": "add", "title": "Shared"})),
    );
    let id = text(&added["item"], "id");
    let world = &world;
    std::thread::scope(|scope| {
        for (who, browser) in [(1, &mut kim), (2, &mut lee)] {
            let id = &id;
            scope.spawn(move || {
                for n in 0..25 {
                    let comment = json!({"do": "comment", "id": id, "text": format!("{who} {n}")});
                    let said = browser.taken(world, PUSHES, &act(world, who * 100 + n, comment));
                    assert_eq!(said["changed"], true);
                }
            });
        }
        scope.spawn(|| {
            for n in 0..PUSHES {
                let item = format!("{n:016x}");
                let content = json!({"v": 1, "item": item, "seq": 1, "at": "2026-12-24T00:00:00Z", "by": "sam",
                                     "set": {"number": 100 + n, "title": "t", "list": "todo"}});
                let path = format!("items/{item}/000000001-1767225600000-00000001.json");
                world.member("push", json!({"changes": [{"path": path, "content": content.to_string()}]}));
            }
        });
    });
    let whole = kim.ok(world, "item", json!({"team_ref": world.team, "id": id}));
    let comments = whole["item"]["comments"].as_array().unwrap().iter();
    let mut said: Vec<String> = comments.map(|comment| text(comment, "text")).collect();
    said.sort();
    let mut wanted: Vec<String> = (1..=2)
        .flat_map(|who| (0..25).map(move |n| format!("{who} {n}")))
        .collect();
    wanted.sort();
    assert_eq!(said, wanted);

    let title = |n, was: &str, is: &str| {
        act(
            world,
            n,
            json!({"do": "edit", "id": id, "title": {"was": was, "is": is}}),
        )
    };
    // Nobody pushes any more, so an act is taken the first time it is sent.
    kim.ok(world, "act", title(2, "Shared", "Kim's"));
    let (status, error) = lee.ask(world, "act", title(3, "Shared", "Lee's"));
    assert_eq!(
        (status, &error["details"]["reason"]),
        (409, &json!("text_changed"))
    );
    lee.ok(world, "act", title(4, "Kim's", "Lee's"));
}

/// Somebody gives themselves a name, the owner names anybody, and an open page of a project is told that it reads
/// differently, because a mark on it says whose word it is.
#[test]
fn a_name_that_is_given_shows_on_an_open_project_page() {
    let world = World::new("app-named");
    let (mut kim, mut dana) = (world.invited("kim"), world.owner_in());
    let made = kim.ok(
        &world,
        "act",
        act(&world, 1, json!({"do": "add-project", "name": "Lantern"})),
    );
    let project = text(&made, "project");
    let asks = json!({"do": "add-requirement", "project": project, "title": "Notes", "text": "Everywhere."});
    let made = kim.ok(&world, "act", act(&world, 2, asks));
    let requirement = text(&made["requirement"], "id");
    let marks = json!({"do": "mark-requirement", "id": requirement, "is": "holds"});
    kim.ok(&world, "act", act(&world, 3, marks));
    let page =
        |browser: &mut Browser| browser.ok(&world, "project", json!({"team_ref": world.team, "id": project}));
    let before = page(&mut kim);
    let mark = |page: &Value| page["project"]["requirements"][0]["mark"].clone();
    assert_eq!(mark(&before)["by"], "kim");
    let id = text(&mark(&before), "by_id");
    let board = |browser: &mut Browser| browser.ok(&world, "board", json!({"team_ref": world.team}));
    let had = board(&mut dana);

    let name = |who: &str, name: &str| json!({"team_ref": world.team, "person_id": who, "name": name});
    let named = kim.ok(&world, "name-person", name(&id, "Kim Lee"));
    assert_eq!(
        (&named["name"], &named["changed"]),
        (&json!("Kim Lee"), &json!(true))
    );
    // What they write from now on is signed with their label, as every change is.
    let made = act(&world, 4, json!({"do": "add-project", "name": "Harbour"}));
    kim.ok(&world, "act", made);
    let taken = world.member("changes", json!({}));
    let files = taken["changes"].as_array().unwrap().iter();
    let content = files.map(|file| file["content"].as_str().unwrap());
    let signed: Value =
        serde_json::from_str(content.clone().find(|text| text.contains("Harbour")).unwrap()).unwrap();
    assert_eq!((&signed["by"], &signed["by_id"]), (&json!("kim"), &json!(id)));
    // A page that waits for what changes is told that the project's page is another one.
    let after = dana.ok(
        &world,
        "changes",
        json!({"team_ref": world.team, "after": had["cursor"], "wait_seconds": 1}),
    );
    let changed = after["projects"][0]["changed"].as_u64().unwrap();
    assert!(changed > before["position"].as_u64().unwrap(), "{after}");
    assert_eq!(mark(&page(&mut dana))["by"], "Kim Lee");
    let people = after["people"].as_array().unwrap();
    let person = people.iter().find(|person| person["id"] == id.as_str()).unwrap();
    assert_eq!(
        (
            &person["name"],
            &person["named"]["label"],
            &person["named"]["by_id"]
        ),
        (&json!("Kim Lee"), &json!("kim"), &json!(id))
    );

    // Nobody but the owner names somebody else.
    let owner = text(&after, "you");
    let (status, error) = kim.ask(&world, "name-person", name(&owner, "Boss"));
    let said = "Only they themselves or an owner of the team can say what the board shows somebody as.";
    assert_eq!((status, &error["message"]), (403, &json!(said)));
    let (status, error) = dana.ask(&world, "name-person", name(&owner, "\u{200b}"));
    let said = "There is nothing to read in that name.";
    assert_eq!((status, &error["message"]), (400, &json!(said)));
    let (status, error) = dana.ask(&world, "name-person", name(&owner, "kim lee"));
    assert_eq!(
        (status, &error["details"]["reason"]),
        (409, &json!("name_taken")),
        "{error}"
    );
    // What is said of somebody goes by itself, and takes no name away.
    let describe = |who: &str, says: &str| json!({"team_ref": world.team, "person_id": who, "says": says});
    let said = kim.ok(
        &world,
        "describe-person",
        describe(&id, "Runs the\nbooking pages"),
    );
    assert_eq!(
        (&said["name"], &said["says"], &said["changed"]),
        (&json!("Kim Lee"), &json!("Runs the booking pages"), &json!(true))
    );
    let people = board(&mut dana)["people"].take();
    let person = people
        .as_array()
        .unwrap()
        .iter()
        .find(|person| person["id"] == id.as_str());
    assert_eq!(person.unwrap()["says"], "Runs the booking pages");
    let both = json!({"team_ref": world.team, "person_id": id, "name": "Kim Ortiz", "says": "Runs the booking pages"});
    let said = kim.ok(&world, "describe-person", both);
    assert_eq!(
        (&said["name"], &said["says"]),
        (&json!("Kim Ortiz"), &json!("Runs the booking pages"))
    );
    let (status, error) = kim.ask(&world, "describe-person", name(&id, "Kim"));
    assert_eq!((status, &error["details"]["field"]), (400, &json!("says")));
    let key = format!("ghp_{}", "a1".repeat(18));
    let refusals = [
        (
            "\u{200b}".to_owned(),
            "There is nothing to read in that description.",
        ),
        ("a".repeat(81), "A description has 80 characters at most."),
        (
            key,
            "This looks like it has a password or a key in it, and the whole team can read the board. Take it out.",
        ),
    ];
    for (says, message) in refusals {
        let (status, error) = kim.ask(&world, "describe-person", describe(&id, &says));
        assert_eq!(
            (status, &error["message"], &error["details"]["field"]),
            (400, &json!(message), &json!("says"))
        );
    }
    let (status, _) = kim.ask(&world, "describe-person", describe(&owner, "The boss"));
    assert_eq!(status, 403);
    dana.ok(&world, "name-person", name(&id, ""));
    assert_eq!(mark(&page(&mut kim))["by"], "kim");
}

/// The owner settles in the browser who is who, and no line of the log says who that was.
#[test]
fn the_owner_settles_the_list_in_the_app() {
    let world = World::new("app-owner");
    let content = json!({"v": 1, "item": "00000000000000aa", "seq": 1, "at": "2026-12-24T00:00:00Z", "by": "sam",
                         "set": {"number": 1, "title": "t", "list": "todo"}});
    let path = "items/00000000000000aa/000000001-1767225600000-00000001.json";
    world.member(
        "push",
        json!({"changes": [{"path": path, "content": content.to_string()}]}),
    );
    let mut dana = world.owner_in();
    let mut kim = world.invited("kim");
    let all = json!({"team_ref": world.team, "all": true, "move_done": true});
    let (status, error) = kim.ask(&world, "confirm-list", all.clone());
    assert_eq!(
        (status, &error["message"]),
        (403, &json!("Only an owner of the team can do that."))
    );
    let confirmed = dana.ok(&world, "confirm-list", all);
    assert_eq!(confirmed["move_done"], true, "{confirmed}");
    assert!(confirmed["confirmed"].is_array());
    let person = |name: &str| {
        let people = confirmed["people"].as_array().unwrap();
        people.iter().find(|person| person["name"] == name).unwrap()["person_id"].clone()
    };
    let join = json!({"team_ref": world.team, "person_id": person("sam"), "into": person("kim")});
    let (status, _) = kim.ask(&world, "join-persons", join.clone());
    assert_eq!(status, 403);
    assert_eq!(
        dana.ok(&world, "join-persons", join.clone())["person_id"],
        person("kim")
    );
    let (status, error) = dana.ask(&world, "join-persons", join);
    assert_eq!(status, 400, "{error}");
    let part = json!({"team_ref": world.team, "principal_ref": "nobody"});
    let (status, error) = dana.ask(&world, "part-installation", part);
    assert_eq!(
        (status, &error["details"]["field"]),
        (400, &json!("principal_ref"))
    );
    let log = world.log();
    assert!(
        log.contains("the owner, in the app, said who is who on the board of"),
        "{log}"
    );
}

/// An owner makes another one in the browser, who does what the first does and is told of it once; and a team keeps one.
#[test]
fn a_team_has_two_owners_who_named_each_other_in_the_app() {
    let world = World::new("app-owners");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let (danas, kims) = (person_of(&mut dana, &world), person_of(&mut kim, &world));
    let word = |id: &str, owner: bool| json!({"team_ref": world.team, "person_id": id, "owner": owner});
    let (status, error) = kim.ask(&world, "owner", word(&kims, true));
    assert_eq!(
        (status, &error["message"]),
        (403, &json!("Only an owner of the team can do that."))
    );
    let made = dana.ok(&world, "owner", word(&kims, true));
    assert_eq!((&made["owner"], &made["changed"]), (&json!(true), &json!(true)));
    let team = |browser: &mut Browser| browser.me(&world)["teams"][0].clone();
    let kims_team = team(&mut kim);
    assert_eq!(kims_team["owner"], true, "{kims_team}");
    let told = &kims_team["owners_told"];
    assert_eq!(
        (&told[0]["person_id"], &told[0]["by"]["name"], &told[1]),
        (&json!(kims), &json!("dana"), &Value::Null)
    );
    assert!(
        team(&mut dana)
            .get("owners_told")
            .is_none_or(|told| told == &json!([]))
    );
    let seen = json!({"team_ref": world.team, "nth": told[0]["nth"]});
    kim.ok(&world, "owners-seen", seen);
    assert!(
        team(&mut kim)
            .get("owners_told")
            .is_none_or(|told| told == &json!([]))
    );

    // Neither removes the other, and the ownership is taken away without asking.
    let (status, _) = kim.ask(
        &world,
        "remove",
        json!({"team_ref": world.team, "person_id": danas}),
    );
    assert_eq!(status, 400);
    kim.ok(&world, "owner", word(&danas, false));
    let danas_team = team(&mut dana);
    assert_eq!(danas_team["owner"], false, "{danas_team}");
    assert_eq!(danas_team["owners_told"][0]["is"], false, "{danas_team}");
    let (status, error) = kim.ask(&world, "owner", word(&kims, false));
    assert_eq!(
        (status, &error["message"]),
        (
            409,
            &json!("A team keeps at least one owner. Make somebody else one first.")
        )
    );
    let log = world.log();
    assert!(log.contains("a person of it owns it as well"), "{log}");
    assert!(!log.contains(&kims), "the log names nobody: {log}");
}

fn person_of(browser: &mut Browser, world: &World) -> String {
    text(&browser.me(world)["teams"][0], "person_id")
}

/// A page that is open is told every work item of somebody who turned out to be somebody else, though no file of any of
/// them changed.
#[test]
fn an_open_page_follows_two_who_are_one() {
    let world = World::new("app-two-are-one");
    let mut dana = world.owner_in();
    let (mut kim, mut pia) = (world.invited("kim"), world.invited("pia"));
    let person = |browser: &mut Browser| text(&browser.me(&world)["teams"][0], "person_id");
    let (kims, pias) = (person(&mut kim), person(&mut pia));
    let mut hers: Vec<String> = Vec::new();
    for n in 1..=5 {
        let add = json!({"do": "add", "title": format!("t{n}"), "assignee": {"person_id": pias}});
        hers.push(text(&kim.ok(&world, "act", act(&world, n, add))["item"], "id"));
    }
    kim.ok(
        &world,
        "act",
        act(&world, 6, json!({"do": "add", "title": "nobody's"})),
    );
    let sent = act(&world, 7, json!({"do": "add", "title": "From Pia"}));
    pia.ok(&world, "act", sent.clone());
    let board = kim.ok(&world, "board", json!({"team_ref": world.team}));
    let mut after = board["cursor"].clone();
    let mut told: BTreeMap<String, Value> = BTreeMap::new();
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| {
            let end = Instant::now() + Duration::from_secs(20);
            while told.len() < hers.len() && Instant::now() < end {
                let ask = json!({"team_ref": world.team, "after": after, "wait_seconds": 5});
                let changed = kim.ok(&world, "changes", ask);
                after = changed["cursor"].clone();
                for item in changed["items"].as_array().into_iter().flatten() {
                    told.insert(text(item, "id"), item["assignee_id"].clone());
                }
            }
        });
        let join = json!({"team_ref": world.team, "person_id": pias, "into": kims});
        dana.ok(&world, "join-persons", join);
        waits.join().unwrap();
    });
    // What she sent before the two were one, and sends again now, is done already.
    let changes = world.changes().len();
    let again = pia.ok(&world, "act", sent);
    assert_eq!(
        (&again["changed"], &again["item"]["title"]),
        (&json!(true), &json!("From Pia"))
    );
    assert_eq!(world.changes().len(), changes);
    hers.sort();
    let wanted: BTreeMap<String, Value> = hers.into_iter().map(|id| (id, json!(kims))).collect();
    assert_eq!(told, wanted);
}

#[test]
fn a_board_is_for_whoever_is_let_in_to_its_team() {
    let world = World::new("app-let-in");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!({"team_ref": world.team});
    let elsewhere = world
        .server
        .post(None, "/v1/team/create", &json!({"team_name": "others"}))
        .1;
    let others = json!({"team_ref": elsewhere["result"]["team_ref"], "id": "x", "after": "x", "query": "x"});
    for name in ["board", "item", "changes", "search", "people"] {
        let mut asked = others.clone();
        let (status, _) = kim.ask(&world, name, asked.clone());
        assert_eq!(status, 403, "{name}");
        asked["team_ref"] = json!(world.team);
        let (status, _) = Browser::default().ask(&world, name, asked);
        assert_eq!(status, 401, "{name}");
    }
    let board = kim.ok(&world, "board", team.clone());

    // As many wait as may; the one over is told to come again, whichever that is, and the owner still gets a place.
    let asked = json!({"team_ref": world.team, "after": board["cursor"], "wait_seconds": 30});
    let mut lines: Vec<Line> = (0..17).map(|_| Line::to(&world, &kim)).collect();
    for line in &mut lines {
        line.sends("/app/api/changes", "", &asked);
    }
    let from = Instant::now();
    let over = loop {
        if let Some(over) = lines.iter().position(Line::is_answered) {
            break over;
        }
        assert!(from.elapsed() < Duration::from_secs(60), "{}", world.log());
        std::thread::sleep(Duration::from_millis(5));
    };
    let (head, body) = lines.remove(over).answer();
    assert!(head.starts_with("http/1.1 429"), "{head}");
    let error = serde_json::from_slice::<Value>(&body).unwrap()["error"].clone();
    assert_eq!(error["code"], "rate_limited", "{error}");
    assert!(error["retry_after_ms"].as_u64().unwrap() > 0, "{error}");
    let mut short = asked.clone();
    short["wait_seconds"] = json!(1);
    dana.ok(&world, "changes", short);

    // Whoever is removed is let out of every request that waits, and not only when its thirty seconds are over.
    let kims = kim.me(&world)["teams"][0]["person_id"].clone();
    let began = Instant::now();
    dana.ok(
        &world,
        "remove",
        json!({"team_ref": world.team, "person_id": kims}),
    );
    for line in &mut lines {
        let (head, body) = line.answer();
        assert!(head.starts_with("http/1.1 403"), "{head}");
        let body = String::from_utf8(body).unwrap();
        assert!(!body.contains("items"), "{body}");
    }
    assert!(began.elapsed() < Duration::from_secs(25), "{:?}", began.elapsed());
    kim.is_let_go(&world);
}

/// What the app says once stays away where a person put it away: in each of their browsers, and over a restart.
#[test]
fn what_is_put_away_stays_away_in_another_browser() {
    let mut world = World::new("app-put-away");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let put = |what: &str| json!({"team_ref": world.team, "what": what});
    kim.ok(&world, "put-away", put("welcome"));
    let two = kim.ok(&world, "put-away", put("keys"));
    assert_eq!(two["put_away"], json!(["keys", "welcome"]));
    assert_eq!(kim.ask(&world, "put-away", put("the board")).0, 400);
    let mut elsewhere = Browser::default();
    elsewhere.sign_in(&world, "kim", json!({"provider": "google"}));
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let away = |browser: &mut Browser| browser.me(&world)["teams"][0]["put_away"].clone();
    assert_eq!(away(&mut elsewhere), json!(["keys", "welcome"]));
    assert_eq!(away(&mut dana), json!([]));
    let mut nobody = Browser::default();
    assert_eq!(
        nobody
            .ask(
                &world,
                "put-away",
                json!({"team_ref": world.team, "what": "menu"})
            )
            .0,
        401
    );
}

/// A team's picture is its owner's to set and to take away, and is given to those who are in the team.
#[test]
fn a_team_has_the_picture_that_its_owner_chose() {
    let mut world = World::new("app-picture");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let put = |picture: &str| json!({"team_ref": team, "picture": picture});
    let gone = json!({"team_ref": team, "gone": true});
    let of = |browser: &mut Browser, world: &World, asked: Value| {
        let me = browser.ok(world, "me", asked);
        me["teams"][0].get("picture").cloned()
    };
    let all = || json!({"pictures": []});
    assert_eq!(of(&mut kim, &world, all()), None);

    let (one, other) = (a_png(128, 20), a_png(128, 30));
    let set = dana.ok(&world, "picture", put(&one));
    let hash = set["picture"]["hash"].clone();
    // Who asks for none is told which it is, and who has it already is not sent it again.
    assert_eq!(of(&mut kim, &world, json!({})), Some(json!({"hash": hash})));
    let had = json!({"pictures": ["another", hash]});
    assert_eq!(of(&mut kim, &world, had), Some(json!({"hash": hash})));
    let whole = Some(json!({"hash": hash, "url": format!("data:image/png;base64,{one}")}));
    assert_eq!(of(&mut kim, &world, all()), whole);
    let of_this = json!({"pictures": [], "team_ref": team});
    assert_eq!(of(&mut kim, &world, of_this), whole);
    let of_another = json!({"pictures": [], "team_ref": "another-team"});
    assert_eq!(of(&mut kim, &world, of_another), Some(json!({"hash": hash})));

    // Nobody else sets it, or takes it away, and nothing else is taken.
    let mut nobody = Browser::default();
    for asked in [put(&other), gone.clone()] {
        assert_eq!(nobody.ask(&world, "picture", asked.clone()).0, 401, "{asked}");
        let (status, refused) = kim.ask(&world, "picture", asked);
        assert_eq!(status, 403);
        assert_eq!(refused["message"], "Only an owner of the team can do that.");
        let elsewhere = json!({"team_ref": "another-team", "gone": true});
        assert_eq!(dana.ask(&world, "picture", elsewhere).0, 403);
    }
    for asked in [
        json!({"team_ref": team}),
        json!({"picture": one}),
        put("no base64"),
        put("bm8gcGljdHVyZQ=="),
        put(&a_png(64, 20)),
        put(&a_png(128, 32 << 10)),
        put(&a_png(128, 64 << 10)),
    ] {
        assert_eq!(dana.ask(&world, "picture", asked).0, 400);
    }
    assert_eq!(of(&mut kim, &world, all()), whole);

    // It is there after a server that was killed and after one that was stopped, whose snapshot has it.
    for is_killed in [true, false] {
        if is_killed {
            world.server.kill_in_place();
        } else {
            world.server.stop();
        }
        world.server = Server::start(&world.scratch, &world.arguments);
        assert_eq!(of(&mut kim, &world, all()), whole);
    }
    dana.ok(&world, "picture", put(&other));
    assert_ne!(of(&mut kim, &world, all()), whole);
    let away = dana.ok(&world, "picture", gone);
    assert_eq!(away, json!({"team_ref": team}));
    assert_eq!(of(&mut kim, &world, all()), None);

    // Somebody in two teams has the picture of each, and is sent only that of the team they name. Whoever is in one of them is not
    // told of the other's.
    let id = kim.me(&world)["teams"][0]["person_id"].clone();
    dana.ok(&world, "picture", put(&one));
    let made = world
        .server
        .post(
            None,
            "/v1/team/create",
            &json!({"team_name": "yard", "human_label": "dana"}),
        )
        .1;
    let ops = std::mem::replace(&mut world.team, text(&made["result"], "team_ref"));
    let owner = std::mem::replace(&mut world.owner, text(&made["result"], "credential"));
    world.push("dana");
    let yard = json!(world.team);
    world
        .owner_in()
        .ok(&world, "picture", json!({"team_ref": yard, "picture": other}));
    let mut both = world.invited("kim");
    let mut sent = |asked: Value| -> BTreeMap<String, bool> {
        let me = both.ok(&world, "me", asked);
        let teams = me["teams"].as_array().unwrap().iter();
        teams
            .map(|team| (text(team, "team_name"), team["picture"].get("url").is_some()))
            .collect()
    };
    let which = |ops: bool, yard: bool| BTreeMap::from([("ops".to_owned(), ops), ("yard".to_owned(), yard)]);
    assert_eq!(sent(all()), which(true, true));
    assert_eq!(
        sent(json!({"pictures": [], "team_ref": yard})),
        which(false, true)
    );
    assert_eq!(sent(json!({"pictures": [hash]})), which(false, true));
    world.team = ops;
    world.owner = owner;
    let me = world
        .invited("lou")
        .ok(&world, "me", json!({"pictures": [], "team_ref": yard}));
    assert_eq!(me["teams"].as_array().unwrap().len(), 1);
    assert_eq!(me["teams"][0]["picture"], json!({"hash": hash}));

    // Whoever is let go is given it no more.
    dana.ok(&world, "remove", json!({"team_ref": team, "person_id": id}));
    let teams = kim.ok(&world, "me", all())["teams"].clone();
    assert_eq!(teams.as_array().unwrap().len(), 1, "{teams}");
    assert_eq!(teams[0]["team_name"], "yard");
}

/// A feature in trial is the owner's to turn on, and each person hears of what is on for them and of nothing else.
#[test]
fn a_feature_in_trial_is_on_for_whom_the_owner_chose() {
    let mut world = World::new("app-trials");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let id = kim.me(&world)["teams"][0]["person_id"].clone();
    let on = |is: &str| json!({"team_ref": team, "name": "timeline", "is": is});
    let some = |people: Value| {
        let mut asked = on("some");
        asked["people"] = people;
        asked
    };
    let told = |browser: &mut Browser, world: &World| browser.me(world)["teams"][0].get("trials").cloned();
    let listed = dana.ok(&world, "trials", json!({"team_ref": team}));
    // The features and their words are those of the app's example, which the app's own names are held to.
    assert_eq!(
        listed["trials"],
        example("trials")[0]["answers"]["result"]["trials"]
    );
    assert_eq!(told(&mut kim, &world), None);

    // Nobody else reads or sets them, and nothing else is taken.
    let mut nobody = Browser::default();
    let asked = [
        ("trials", json!({"team_ref": team})),
        ("trial", on("everybody")),
        ("trial", on("off")),
    ];
    for (name, asked) in asked {
        assert_eq!(nobody.ask(&world, name, asked.clone()).0, 401, "{asked}");
        let (status, refused) = kim.ask(&world, name, asked);
        assert_eq!(status, 403);
        assert_eq!(refused["message"], "Only an owner of the team can do that.");
    }
    for asked in [
        on("on"),
        on("some"),
        some(json!("kim")),
        some(json!([1])),
        some(json!(["nobody"])),
        json!({"team_ref": team, "name": "timeline"}),
        json!({"team_ref": team, "is": "everybody"}),
        json!({"team_ref": team, "name": "another", "is": "everybody"}),
    ] {
        assert_eq!(dana.ask(&world, "trial", asked.clone()).0, 400, "{asked}");
    }
    assert_eq!(told(&mut dana, &world), None);

    let set = dana.ok(&world, "trial", some(json!([id])));
    assert_eq!(set["trials"][0]["is"], "some");
    assert_eq!(set["trials"][0]["people"], json!([id]));
    // It is there after a server that was killed and after one that was stopped, whose snapshot has it.
    for is_killed in [true, false] {
        if is_killed {
            world.server.kill_in_place();
        } else {
            world.server.stop();
        }
        world.server = Server::start(&world.scratch, &world.arguments);
        assert_eq!(told(&mut kim, &world), Some(json!({"timeline": "some"})));
        assert_eq!(told(&mut dana, &world), None);
    }
    dana.ok(&world, "trial", on("everybody"));
    for browser in [&mut dana, &mut kim] {
        assert_eq!(told(browser, &world), Some(json!({"timeline": "everybody"})));
    }
    dana.ok(&world, "trial", on("off"));
    for browser in [&mut dana, &mut kim] {
        assert_eq!(told(browser, &world), None);
    }
}

/// The timeline is read by whom it is on for, and nobody else's request comes to the board. A day is somebody's own.
#[test]
fn what_was_written_on_a_day_is_read_by_whom_the_timeline_is_on_for() {
    let world = World::new("app-timeline");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let add = act(&world, 1, json!({"do": "add", "title": "Paint the door"}));
    let id = kim.ok(&world, "act", add)["item"]["id"].clone();
    let says = json!({"do": "comment", "id": id, "text": "It is dry."});
    dana.ok(&world, "act", act(&world, 2, says));
    let day = |from: &str, until: &str| json!({"team_ref": team, "from": from, "until": until});
    let all = kim.ok(&world, "item", json!({"team_ref": team, "id": id}))["item"]["history"].clone();
    let at = all[0]["at"].as_str().unwrap().to_owned();
    // From its beginning on, and for less than a day.
    let hours = if &at[11..13] < "12" {
        ("00:00:00", "23:59:59")
    } else {
        ("12:00:00", "23:59:59")
    };
    let today = day(
        &format!("{}T{}Z", &at[..10], hours.0),
        &format!("{}T{}Z", &at[..10], hours.1),
    );

    let trial = |is: Value| {
        let mut asked = json!({"team_ref": team, "name": "timeline"});
        asked
            .as_object_mut()
            .unwrap()
            .extend(is.as_object().unwrap().clone());
        asked
    };
    let refused = &example("written")[1]["answers"]["error"];
    for browser in [&mut dana, &mut kim] {
        let (status, error) = browser.ask(&world, "written", today.clone());
        assert_eq!((status, &error), (404, refused));
    }
    let kims = kim.me(&world)["teams"][0]["person_id"].clone();
    dana.ok(&world, "trial", trial(json!({"is": "some", "people": [kims]})));
    let told = kim.ok(&world, "written", today.clone());
    let mut wanted = all;
    for one in wanted.as_array_mut().unwrap() {
        one["item"] = id.clone();
    }
    assert_eq!(told["written"], wanted);
    assert!(told["position"].is_u64());
    assert_eq!(told.get("more"), None);
    let before = kim.ok(
        &world,
        "written",
        day("2020-02-28T23:00:00Z", "2020-02-29T23:00:00Z"),
    );
    assert_eq!(before["written"], json!([]));
    // The owner turned it on for somebody else alone, and has no more of it than another.
    assert_eq!(dana.ask(&world, "written", today.clone()).0, 404);
    assert_eq!(Browser::default().ask(&world, "written", today.clone()).0, 401);
    for asked in [
        json!({"team_ref": team}),
        day("today", "2020-02-29T23:00:00Z"),
        day("2020-02-28T23:00:00Z", "2020-02-28T23:00:00Z"),
        day("2020-02-28T23:00:00Z", "2020-03-28T23:00:00Z"),
    ] {
        assert_eq!(kim.ask(&world, "written", asked.clone()).0, 400, "{asked}");
    }
    dana.ok(&world, "trial", trial(json!({"is": "off"})));
    assert_eq!(kim.ask(&world, "written", today).0, 404);
}

/// Turns Trello on for a server's stand-in of it, from its next start on, with what else is to stand in the file beside it.
fn with_trello(world: World, trello: &Trello, more: &Value) -> World {
    let mut is = trello.configured(&world.scratch.join(""));
    is.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    with_tool(world, "trello", is)
}

/// Turns a tool on, from the server's next start on.
fn with_tool(world: World, tool: &str, is: Value) -> World {
    configured(world, |config| config[tool] = is)
}

/// Starts the server once more with this changed in the app's file.
fn configured(mut world: World, does: impl FnOnce(&mut Value)) -> World {
    let path = world.scratch.join("app.json");
    let mut config: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    does(&mut config);
    std::fs::write(&path, config.to_string()).unwrap();
    world.server.stop();
    world.server = Server::start(&world.scratch, &world.arguments);
    world
}

/// The owner of a team that has it on finds the space of Jira that has their code in its description. Nobody else does, and before that the
/// page has no name of a space.
#[test]
fn an_owner_finds_the_space_of_jira_that_has_their_code() {
    let jira = Jira::start(&["versions"]);
    let world = World::new("app-jira");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let asked = json!({"team_ref": world.team});
    let named = json!({"team_ref": world.team, "key": "quay"});
    let on = |is: &str| json!({"team_ref": world.team, "name": "jira", "is": is});
    // A server with no account there offers none, also where it was on before.
    dana.ok(&world, "trial", on("everybody"));
    assert_eq!(dana.me(&world)["teams"][0].get("trials"), None);
    assert_eq!(dana.ask(&world, "from-jira", named.clone()).0, 404);
    dana.ok(&world, "trial", on("off"));

    let is = jira.configured(&world.scratch.join(""));
    let world = with_tool(world, "jira", is);
    let on = |is: &str| json!({"team_ref": world.team, "name": "jira", "is": is});
    let mut trials = example("trials")[4]["answers"]["result"]["trials"].clone();
    trials
        .as_array_mut()
        .unwrap()
        .retain(|one| one["name"] != "trello");
    assert_eq!(dana.ok(&world, "trials", asked)["trials"], trials);
    assert_eq!(dana.ask(&world, "from-jira", named.clone()).0, 404);
    dana.ok(&world, "trial", on("everybody"));
    assert_eq!(kim.ask(&world, "from-jira", named.clone()).0, 403);
    assert_eq!(Browser::default().ask(&world, "from-jira", named.clone()).0, 401);
    assert_eq!(jira.count(""), 0);

    let examples = example("from-jira");
    let is_as = |nth: usize, mut said: Value| {
        let mut wanted = examples[nth]["answers"]["result"].clone();
        for name in ["code", "for_seconds", "seen_seconds"] {
            let had = [&mut said, &mut wanted].map(|one| one.as_object_mut().unwrap().remove(name));
            assert_eq!(had[0].is_some(), had[1].is_some(), "{name}");
        }
        assert_eq!(said, wanted);
    };
    let first = dana.ok(&world, "from-jira", named.clone());
    is_as(1, first.clone());
    jira.describe(0, &format!("Boats. {}", first["code"].as_str().unwrap()));
    let since = Instant::now();
    let found = loop {
        let said = dana.ok(&world, "from-jira", named.clone());
        if said.get("space").is_some() {
            break said;
        }
        assert!(since.elapsed() < Duration::from_secs(30), "{said}");
        std::thread::sleep(Duration::from_millis(250));
    };
    let found_id = found["space"]["id"].clone();
    is_as(2, found);
    for read in ["search/jql", "bulkfetch"] {
        assert_eq!(jira.count(read), 0, "{read}");
    }
    // The look at it is the owner's too, and of that space alone.
    let space = found_id.as_str().unwrap();
    let one = json!({"team_ref": world.team, "tool": "jira", "boards": [space]});
    let other = json!({"team_ref": world.team, "tool": "jira", "boards": ["99"]});
    let two = json!({"team_ref": world.team, "tool": "jira", "boards": [space, "99"]});
    assert_eq!(dana.ask(&world, "look", two).0, 400);
    assert_eq!(kim.ask(&world, "look", one.clone()).0, 403);
    assert_eq!(dana.ask(&world, "look", other).0, 409);
    assert_eq!(jira.count("search/jql"), 0);
    let before = dana.ok(&world, "board", json!({"team_ref": world.team}));
    let look = dana.ok(&world, "look", one.clone());
    assert_eq!(look["beside"]["tool"], "Jira");
    let there = &look["beside"]["there"];
    assert_eq!(
        (&there["key"], &there["only_reads"]),
        (&json!("QUAY-13"), &json!(true))
    );
    assert!(!look["board"]["items"].as_array().unwrap().is_empty());
    // Jira sends the titles of linked and parent issues with an issue, also of one that stays there.
    assert!(there["rows"].as_array().unwrap().contains(&json!("linked")));
    assert!(!look.to_string().contains("MARK-"));
    let asked = jira.count("");
    let again = json!({"team_ref": world.team, "tool": "jira", "readings": look["readings"]});
    assert_eq!(dana.ok(&world, "look", again), look);
    assert_eq!(jira.count(""), asked);
    // To look writes nothing, and the press for a board of Trello does not take it.
    let after = dana.ok(&world, "board", json!({"team_ref": world.team}));
    assert_eq!(after["items"], before["items"]);
    let press = json!({"team_ref": world.team, "readings": look["readings"]});
    assert_eq!(dana.ask(&world, "bring", press).0, 404);
    // What the owner says of what ends work there has it read anew.
    let end = there["ends"][0]["id"].clone();
    let mut said = one;
    said["dropped"] = json!([end]);
    assert_eq!(
        dana.ok(&world, "look", said.clone())["beside"]["there"]["ends"][0]["is_dropped"],
        true
    );
    said["dropped"] = json!("all");
    assert_eq!(dana.ask(&world, "look", said).0, 400);

    let another = json!({"team_ref": world.team, "another": true});
    is_as(4, dana.ok(&world, "from-jira", another));

    // Jira stops taking the secret: the owner is told in words, and the operator in the log, which has no secret in it.
    jira.with(|there| (there.closed, there.is_refused) = (Some("project"), true));
    let since = Instant::now();
    while dana.ok(&world, "from-jira", named.clone())["trouble"] != "refused" {
        assert!(since.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(250));
    }
    let wrote = std::fs::read_to_string(&world.server.stderr).unwrap();
    assert!(
        wrote.contains("Jira does not take") && !wrote.contains("LEAK"),
        "{wrote}"
    );
    // Nor is such a title in the log or in any other file of the server's, and nothing of a space that nobody brought is.
    for (file, text) in files_in(&world.scratch.join("")) {
        for of_jira in ["MARK-", "Quay app", "The boarding pass opens without a signal"] {
            assert!(!text.contains(of_jira), "{of_jira} is in {}", file.display());
        }
    }
    dana.ok(&world, "trial", on("off"));
    assert_eq!(dana.ask(&world, "from-jira", named).0, 404);
}

/// Every file in a directory and below it, with its text.
fn files_in(directory: &Path) -> Vec<(PathBuf, String)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(files_in(&path));
        } else if path.is_file() {
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            all.push((path, text));
        }
    }
    all
}

/// The owner of a team that has it on finds the board at Trello that Brigade was added to, and sees it as it would be here.
/// Nobody else does, and nothing of it is written.
#[test]
fn an_owner_sees_their_board_at_trello_as_it_would_be_here_and_nothing_is_written() {
    let trello = Trello::start();
    let world = World::new("app-look");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let asked = json!({"team_ref": team});
    let on = |is: &str| json!({"team_ref": team, "name": "trello", "is": is});
    let board = trello.with(|there| there.add("ferry-app", "Ferry app", KIM));
    let one = json!({"team_ref": team, "boards": [board]});
    let examples = example("look");
    let refused = |browser: &mut Browser, world: &World| {
        for (name, asks) in [("look", &one), ("from-trello", &asked)] {
            let (status, error) = browser.ask(world, name, asks.clone());
            assert_eq!((status, &error), (404, &examples[5]["answers"]["error"]));
        }
    };
    // A server with no account there offers none: not in the owner's switches, and not where it was on before.
    dana.ok(&world, "trial", on("everybody"));
    let count = |answer: Value| answer["trials"].as_array().unwrap().len();
    assert_eq!(count(dana.ok(&world, "trials", asked.clone())), 2);
    assert_eq!(dana.me(&world)["teams"][0].get("trials"), None);
    refused(&mut dana, &world);
    dana.ok(&world, "trial", on("off"));

    let world = with_trello(world, &trello, &json!({}));
    assert_eq!(
        dana.ok(&world, "trials", asked.clone())["trials"],
        example("trials")[3]["answers"]["result"]["trials"]
    );
    refused(&mut dana, &world);
    // It is on for a whole team or for nobody.
    let kims = kim.me(&world)["teams"][0]["person_id"].clone();
    let mut some = on("some");
    some["people"] = json!([kims]);
    assert_eq!(dana.ask(&world, "trial", some).0, 400);
    refused(&mut dana, &world);
    dana.ok(&world, "trial", on("everybody"));
    for (name, asks) in [("look", &one), ("from-trello", &asked)] {
        assert_eq!(
            kim.ask(&world, name, asks.clone()).0,
            403,
            "the team's owner alone"
        );
        assert_eq!(Browser::default().ask(&world, name, asks.clone()).0, 401);
    }

    let mut way = dana.ok(&world, "from-trello", asked.clone());
    let there = &mut way["boards"][0];
    let mut wanted = example("from-trello")[1]["answers"]["result"].clone();
    for name in ["id", "at"] {
        assert!(there[name].is_string());
        wanted["boards"][0][name] = there[name].clone();
    }
    way["seen_seconds"] = json!(0);
    assert_eq!(way, wanted);

    let before = dana.ok(&world, "board", asked.clone());
    let look = dana.ok(&world, "look", one.clone());
    assert_eq!(look["board"]["items"].as_array().unwrap().len(), 22);
    assert_eq!(look["board"]["you"], before["you"]);
    assert_eq!(look["beside"]["tool"], "Trello");
    // What was read is what is looked at again, whatever became of the board since.
    trello.with(|there| there.boards.clear());
    let questions = trello.count("");
    let mut said = json!({"team_ref": team, "readings": look["readings"]});
    assert_eq!(dana.ok(&world, "look", said.clone()), look);
    for (answers, status) in [
        (
            json!({"people": {"a": "b"}, "lists": {"a": {"to": "b"}, "b": "new", "c": {"with": "c"}}}),
            200,
        ),
        (json!({"boards": []}), 200),
        (json!({"another": 1}), 400),
        (json!("all"), 400),
    ] {
        said["answers"] = answers;
        assert_eq!(dana.ask(&world, "look", said.clone()).0, status, "{said}");
    }
    assert_eq!(trello.count(""), questions);
    for asks in [
        json!({"readings": ["0"]}),
        json!({"boards": ["0"]}),
        json!({"boards": []}),
        json!({}),
    ] {
        let mut asked = asked.clone();
        asked
            .as_object_mut()
            .unwrap()
            .extend(asks.as_object().unwrap().clone());
        let status = dana.ask(&world, "look", asked).0;
        let is_none = asks == json!({}) || asks["boards"] == json!([]);
        assert_eq!(status, if is_none { 400 } else { 409 }, "{asks}");
    }
    assert_eq!(dana.ok(&world, "board", asked.clone()), before);

    // Everything that was asked at Trello was a question.
    let asked_there = trello.stand_in.asked();
    assert!(asked_there.iter().all(|asked| asked.named().starts_with("GET ")));
    dana.ok(&world, "trial", on("off"));
    refused(&mut dana, &world);
    // Trello stops taking the key: the owner is told in words, and the operator in the log, which has no key in it.
    dana.ok(&world, "trial", on("everybody"));
    trello.with(|there| there.mood.refuses = true);
    std::thread::sleep(Duration::from_secs(11));
    assert_eq!(
        dana.ok(&world, "from-trello", asked.clone())["trouble"],
        "refused"
    );
    let wrote = std::fs::read_to_string(&world.server.stderr).unwrap();
    assert!(
        wrote.contains("Trello does not take") && !wrote.contains("LEAK"),
        "{wrote}"
    );

    // With a second team on the server, whatever that has on, it is to be shown whose a board is.
    let ferry = trello.with(|there| {
        there.mood.refuses = false;
        there.add("ferry-app", "Ferry app", KIM)
    });
    let one_of_ferry = json!({"team_ref": team, "boards": [ferry]});
    let second = json!({"team_name": "harbour", "human_label": "sam"});
    assert_eq!(world.server.post(None, "/v1/team/create", &second).0, 200);
    // No line of the configuration changes that, the one that did so before a release had it among them: the server says that
    // it does nothing, and starts.
    let mut world = world;
    for (more, says) in [
        (json!({}), false),
        (json!({"offer_every_board": true}), true),
        (json!({"offer_every_board": null}), true),
    ] {
        world = with_trello(world, &trello, &more);
        let way = asked_trello(&mut dana, &world, &team);
        assert_eq!(
            (&way["is_alone"], &way["boards"]),
            (&json!(false), &json!([])),
            "{more}"
        );
        assert!(way["word"].is_string(), "{way}");
        let seen = dana.ask(&world, "look", one_of_ferry.clone()).1;
        assert_eq!(seen["details"]["reason"], "not_seen", "{seen}");
        let wrote = std::fs::read_to_string(&world.server.stderr).unwrap();
        assert_eq!(
            wrote.contains("offer_every_board in the app's configuration does nothing"),
            says,
            "{wrote}"
        );
    }
}

/// The way in from Trello, once the server has asked there. The page waits for that only a moment.
fn asked_trello(browser: &mut Browser, world: &World, team: &Value) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let way = browser.ok(world, "from-trello", json!({"team_ref": team}));
        if way["seen_seconds"].is_u64() {
            return way;
        }
        assert!(Instant::now() < deadline, "{way}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What a team follows, once nothing of it is on its way any more.
fn followed(browser: &mut Browser, world: &World) -> Value {
    let asked = json!({"team_ref": world.team});
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let followed = browser.ok(world, "followed", asked.clone());
        let mut boards = followed["boards"].as_array().unwrap().iter();
        if boards.all(|board| board["is"] == "here") {
            return followed;
        }
        assert!(Instant::now() < deadline, "{followed}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The id of the first space of Jira, once an owner's code is behind its name and the server has seen it there. It stays there: no page and no
/// project has it in the space's name.
fn with_their_code(owner: &mut Browser, world: &World, jira: &Jira) -> String {
    has_their_code(owner, world, jira, (0, "QUAY", "Quay app"))
}

fn has_their_code(
    owner: &mut Browser,
    world: &World,
    jira: &Jira,
    (nth, key, name): (usize, &str, &str),
) -> String {
    let named = json!({"team_ref": world.team, "key": key.to_lowercase()});
    let first = owner.ok(world, "from-jira", named.clone());
    jira.rename(nth, &format!("{name} {}", first["code"].as_str().unwrap()));
    let since = Instant::now();
    loop {
        let said = owner.ok(world, "from-jira", named.clone());
        if let Some(id) = said["space"]["id"].as_str() {
            let named = json!({"id": id, "key": key, "name": name, "in_name": true});
            assert_eq!(said["space"], named);
            return id.to_owned();
        }
        assert!(since.elapsed() < Duration::from_secs(30), "{said}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A second space comes onto the board of the first, with a code of its own. Until its owner's code is there it is neither read nor named, and
/// what stays behind is counted for each.
#[test]
fn a_second_space_of_jira_comes_with_a_code_of_its_own() {
    let jira = Jira::start(&["versions", "epics"]);
    let world = World::new("app-two-spaces");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let is = jira.configured(&world.scratch.join(""));
    let world = with_tool(world, "jira", is);
    let on = json!({"team_ref": world.team, "name": "jira", "is": "everybody"});
    dana.ok(&world, "trial", on);
    let brings = |owner: &mut Browser, space: &str| {
        let of = json!({"team_ref": world.team, "tool": "jira", "boards": [space]});
        let look = owner.ok(&world, "look", of);
        let press = json!({"team_ref": world.team, "tool": "jira", "readings": look["readings"]});
        assert_eq!(owner.ok(&world, "bring", press)["boards"], json!([space]));
        look
    };
    let first = json!({"team_ref": world.team, "key": "QUAY"});
    let first = text(&dana.ok(&world, "from-jira", first), "code");
    let quay = with_their_code(&mut dana, &world, &jira);
    brings(&mut dana, &quay);
    followed(&mut dana, &world);

    // The code that was found does not count for the next one.
    let named = json!({"team_ref": world.team, "key": "PIER"});
    let asked = dana.ok(&world, "from-jira", named.clone());
    let code = text(&asked, "code");
    assert!(!code.is_empty() && code != first, "{first}: {asked}");
    jira.describe(1, &first);
    let since = Instant::now();
    let pier = jira.id(1).to_string();
    while since.elapsed() < Duration::from_secs(3) {
        let said = dana.ok(&world, "from-jira", named.clone()).to_string();
        assert!(!said.contains("Pier desk") && !said.contains(&pier), "{said}");
        std::thread::sleep(Duration::from_millis(250));
    }
    let of = json!({"team_ref": world.team, "tool": "jira", "boards": [pier]});
    assert_eq!(dana.ask(&world, "look", of).0, 409);
    let read = jira.stand_in.asked().iter().any(|one| {
        let said = format!("{} {}", one.target(), one.body());
        ["search/jql", "bulkfetch", "statuses"]
            .iter()
            .any(|part| said.contains(part))
            && said.contains(&pier)
    });
    assert!(!read, "nothing of it is read");

    assert_eq!(
        has_their_code(&mut dana, &world, &jira, (1, "PIER", "Pier desk")),
        pier
    );
    let had = dana.ok(&world, "board", json!({"team_ref": world.team}))["lists"].clone();
    let look = brings(&mut dana, &pier);
    // A list of a name that the first one brought is that list.
    let name_of = |list: &Value| text(list, "name").to_lowercase();
    let one_here = |name: &str| had.as_array().unwrap().iter().find(|list| name_of(list) == name);
    let lists = look["beside"]["lists"].as_array().unwrap();
    let met = lists
        .iter()
        .filter_map(|list| Some((list, one_here(&name_of(list))?)));
    let met: Vec<_> = met.collect();
    assert!(!met.is_empty(), "{lists:?} on {had}");
    for (list, here) in met {
        assert_eq!((&list["to"], list.get("new")), (&here["key"], None), "{list}");
    }
    assert!(
        look["beside"]["numbers_from"].as_i64().unwrap() > 10_000,
        "{}",
        look["beside"]
    );
    followed(&mut dana, &world);
    let deadline = Instant::now() + Duration::from_secs(120);
    let all = loop {
        let all = kim.ok(&world, "followed", json!({"team_ref": world.team}));
        let mut boards = all["boards"].as_array().unwrap().iter();
        if boards.all(|one| one["read"].is_string()) {
            break all;
        }
        assert!(Instant::now() < deadline, "{all}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(all["most"], 10);
    let boards = all["boards"].as_array().unwrap();
    let names: BTreeSet<_> = boards.iter().map(|one| text(one, "name")).collect();
    assert_eq!(names, ["Quay app", "Pier desk"].map(str::to_owned).into());
    // What stays behind is counted for each.
    let stays = |name: &str| {
        let one = boards.iter().find(|one| one["name"] == name).unwrap();
        (one["archived"]["there"].clone(), one["space"]["for_some"].clone())
    };
    assert_eq!(stays("Quay app"), (json!(3), json!(3)), "{all}");
    assert_eq!(stays("Pier desk"), (json!(1), json!(0)), "{all}");
    let board = kim.ok(&world, "board", json!({"team_ref": world.team}));
    let items = board["items"].as_array().unwrap();
    for key in ["QUAY-6", "PIER-6"] {
        let its = items.iter().filter(|item| item["key"] == key);
        assert_eq!(its.count(), 1, "{key}: {board}");
    }
    let numbers: BTreeSet<_> = items.iter().filter_map(|item| item["number"].as_i64()).collect();
    assert_eq!(numbers.len(), items.len(), "no two have one number");

    // One of them can be let go of, and the other one goes on.
    let gone = json!({"team_ref": world.team, "tool": "jira", "board": pier});
    dana.ok(&world, "let-go", gone);
    while followed(&mut dana, &world)["boards"].as_array().unwrap().len() > 1 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(followed(&mut dana, &world)["boards"][0]["name"], "Quay app");
}

/// What is changed here goes to a space of Jira once its team's owner let it. The space itself has to be here, and work that ends here goes to a status that ends work there.
#[test]
fn an_owner_lets_changes_go_to_a_space_of_jira() {
    let jira = Jira::start(&["versions"]);
    jira.with(|there| there.writes = true);
    let world = World::new("app-writes-jira");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let is = jira.configured(&world.scratch.join(""));
    let world = with_tool(world, "jira", is.clone());
    dana.ok(
        &world,
        "trial",
        json!({"team_ref": world.team, "name": "jira", "is": "everybody"}),
    );
    let space = with_their_code(&mut dana, &world, &jira);
    let of = json!({"team_ref": world.team, "tool": "jira", "board": space, "boards": [space]});
    let look = dana.ok(&world, "look", of.clone());
    let press = json!({"team_ref": world.team, "tool": "jira", "readings": look["readings"]});
    dana.ok(&world, "bring", press);
    followed(&mut dana, &world);
    let yes = |done: &str, dropped: Option<&str>| {
        let mut yes = of.clone();
        (yes["is_on"], yes["done_to"]) = (json!(true), json!(done));
        if let Some(dropped) = dropped {
            yes["dropped_to"] = json!(dropped);
        }
        yes
    };
    // How work ends there is not in the record: after a start it is read again.
    let ready = |browser: &mut Browser, world: &World| {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let one = browser.ok(world, "followed", json!({"team_ref": world.team}))["boards"][0].clone();
            if one["read"].is_string() && one["space"]["ends"][0].is_object() {
                return one;
            }
            assert!(Instant::now() < deadline, "{one}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    let one = ready(&mut dana, &world);
    assert_eq!(
        one["space"]["ends"][1],
        json!({"id": "10105", "name": "Not going to happen", "is_dropped": true, "lacks": ["Subtask"]})
    );
    assert_eq!((one.get("writes"), one.get("only_reads")), (None, None));
    let other = json!({"team_ref": world.team, "tool": "jira", "board": jira.id(0) + 1});
    assert_eq!(dana.ask(&world, "may-write", other.clone()).0, 400);
    let other = json!({"team_ref": world.team, "tool": "jira", "board": (jira.id(0) + 1).to_string()});
    assert_eq!(dana.ask(&world, "may-write", other).0, 409);
    for (name, asks) in [
        ("may-write", of.clone()),
        ("write-back", yes("10104", Some("10105"))),
        ("new-work-there", of.clone()),
        ("new-work", yes("", None)),
    ] {
        assert_eq!(kim.ask(&world, name, asks.clone()).0, 403, "{name}");
        assert_eq!(Browser::default().ask(&world, name, asks).0, 401, "{name}");
    }
    assert_eq!(dana.ok(&world, "may-write", of.clone()).get("bar"), None);
    // One that ends no work, one that is not there, and the two the wrong way round.
    for wrong in [
        yes("10101", None),
        yes("1", None),
        yes("10105", None),
        yes("10104", Some("10104")),
    ] {
        assert_eq!(dana.ask(&world, "write-back", wrong).0, 400);
    }
    jira.with(|there| there.lacks = Some("ADD_COMMENTS"));
    let (status, error) = dana.ask(&world, "write-back", yes("10104", None));
    assert_eq!(
        (status, &error["details"]["reason"]),
        (409, &json!("board_only_reads")),
        "{error}"
    );
    // Where the account may make nothing, all else goes there all the same.
    jira.with(|there| there.lacks = Some("CREATE_ISSUES"));
    let writes = dana.ok(&world, "write-back", yes("10104", Some("10105")));
    assert_eq!(writes, json!({"writes": true}));
    assert_eq!(ready(&mut kim, &world)["writes"].get("new_as"), None);
    // Nor does an owner get a type that wants what nobody here fills in.
    jira.with(|there| (there.lacks, there.wants) = (None, Some("Severity")));
    dana.ok(&world, "write-back", yes("10104", Some("10105")));
    assert_eq!(ready(&mut kim, &world)["writes"].get("new_as"), None);
    jira.with(|there| there.wants = None);
    let first = ready(&mut kim, &world)["writes"].clone();
    assert_eq!(
        (&first["done_to"], &first["dropped_to"]),
        (&json!("10104"), &json!("10105"))
    );
    // Another choice alone leaves the yes as it is.
    dana.ok(&world, "write-back", yes("10104", None));
    let then = ready(&mut kim, &world)["writes"].clone();
    assert_eq!(
        (&then["since"], &then["dropped_to"]),
        (&first["since"], &Value::Null)
    );
    // A server that forgot both has one named after the other, and nothing else is to be named.
    assert_eq!(dana.ask(&world, "write-back", yes("10104", Some(""))).0, 400);

    // New work becomes a task until its owner says another type, and it goes there on a second word of theirs.
    let deadline = Instant::now() + Duration::from_secs(60);
    while ready(&mut kim, &world)["writes"]["new_as"] != json!({"id": "10001", "name": "Task"}) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }

    let types = dana.ok(&world, "new-work-there", of.clone());
    let task = json!({"id": "10001", "name": "Task", "wants": []});
    assert!(types["types"].as_array().unwrap().contains(&task), "{types}");
    let new = |is_on: Option<bool>, new_as: Option<&str>| {
        let mut new = of.clone();
        if let Some(is_on) = is_on {
            new["is_on"] = json!(is_on);
        }
        if let Some(new_as) = new_as {
            new["new_as"] = json!(new_as);
        }
        new
    };
    jira.with(|there| there.wants = Some("Severity"));
    for wrong in ["10001", "1", "x"] {
        let (status, error) = dana.ask(&world, "new-work", new(Some(true), Some(wrong)));
        assert_eq!(
            (status, &error["details"]["field"]),
            (400, &json!("new_as")),
            "{error}"
        );
    }
    jira.with(|there| there.wants = None);
    assert_eq!(ready(&mut kim, &world).get("new_work"), None);
    dana.ok(&world, "new-work", new(Some(true), Some("10001")));
    let said = ready(&mut kim, &world)["new_work"].clone();
    assert!(said["since"].is_string());
    // A type alone says nothing of whether it goes there: an owner who has an old page open turns nothing on that another one stopped.
    let type_alone = dana.ok(&world, "new-work", new(None, Some("10001")));
    assert_eq!(
        (type_alone, &ready(&mut kim, &world)["new_work"]),
        (json!({"new_work": true}), &said)
    );
    dana.ok(&world, "new-work", new(Some(false), None));
    let type_alone = dana.ok(&world, "new-work", new(None, Some("10001")));
    assert_eq!(type_alone, json!({"new_work": false}));
    assert_eq!(ready(&mut kim, &world).get("new_work"), None);
    assert_eq!(dana.ask(&world, "new-work", new(None, None)).0, 400);

    let board = kim.ok(&world, "board", json!({"team_ref": world.team}));
    let item = { board["items"].as_array().unwrap().iter() }.find(|item| item["key"] == "QUAY-4");
    let id = item.unwrap_or_else(|| panic!("{board}"))["id"].clone();
    let says = json!({"do": "comment", "id": id, "text": "It opens on a train now."});
    kim.ok(&world, "act", act(&world, 1, says));
    let since = Instant::now();
    while jira.count("/comment") == 0 {
        assert!(since.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(50));
    }

    // With Jira off for the team an owner ends it all the same, and nothing else is there.
    let turns = |is: &str| json!({"team_ref": world.team, "name": "jira", "is": is});
    let sends = |switches: &Value| {
        let mut all = switches["trials"].as_array().unwrap().iter();
        all.find(|one| one["name"] == "jira").unwrap()["sends_to"].clone()
    };
    let off = dana.ok(&world, "trial", turns("off"));
    assert_eq!(
        (&sends(&off)[0]["id"], sends(&off).as_array().unwrap().len()),
        (&json!(space), 1)
    );
    let mut no = of.clone();
    no["is_on"] = json!(false);
    assert_eq!(kim.ask(&world, "write-back", no.clone()).0, 403);
    assert_eq!(Browser::default().ask(&world, "write-back", no.clone()).0, 401);
    assert_eq!(dana.ask(&world, "write-back", yes("10104", Some("10105"))).0, 404);
    assert_eq!(
        dana.ok(&world, "write-back", no.clone()),
        json!({"writes": false})
    );
    assert_eq!(sends(&dana.ok(&world, "trial", turns("everybody"))), Value::Null);
    assert_eq!(ready(&mut kim, &world).get("writes"), None);

    // Both statuses are taken away there, and an owner names one after the other.
    dana.ok(&world, "write-back", yes("10104", Some("10105")));
    for (id, by) in [("10104", ("10204", "Landed")), ("10105", ("10205", "Given up"))] {
        jira.replaces_status(0, id, by);
    }
    let world = with_tool(world, "jira", is.clone());
    assert_eq!(ready(&mut dana, &world)["space"]["ends"][0]["id"], "10204");
    assert_eq!(dana.ask(&world, "write-back", yes("10106", Some("10105"))).0, 400);
    dana.ok(&world, "write-back", yes("10204", Some("10105")));
    let then = ready(&mut kim, &world)["writes"].clone();
    assert_eq!(
        (&then["done_to"], &then["dropped_to"]),
        (&json!("10204"), &json!("10105"))
    );
    dana.ok(&world, "write-back", yes("10204", None));
    for (id, by) in [
        ("10204", ("10104", "Shipped")),
        ("10205", ("10105", "Not going to happen")),
    ] {
        jira.replaces_status(0, id, by);
    }
    dana.ok(&world, "write-back", no.clone());
    let world = with_tool(world, "jira", is.clone());
    ready(&mut dana, &world);

    // The same while the whole server is without Jira, where the yes stands on.
    dana.ok(&world, "write-back", yes("10104", None));
    let world = configured(world, |config| {
        drop(config.as_object_mut().unwrap().remove("jira"))
    });
    assert_eq!(kim.ask(&world, "write-back", no.clone()).0, 403);
    assert_eq!(dana.ask(&world, "write-back", yes("10104", None)).0, 404);
    assert_eq!(dana.ok(&world, "write-back", no), json!({"writes": false}));
    let world = with_tool(world, "jira", is.clone());
    assert_eq!(ready(&mut kim, &world).get("writes"), None);
    let wrote = |world: &World| std::fs::read_to_string(&world.server.stderr).unwrap();
    let does_nothing = "jira.write_back in the app's configuration does nothing, and can be taken out";
    assert!(!wrote(&world).contains(does_nothing));

    // An id that may only read holds it back for every team, and a line from before the first release with this changes nothing.
    jira.with(|there| there.writes = false);
    let mut with_the_line = is;
    with_the_line["write_back"] = json!(true);
    let world = with_tool(world, "jira", with_the_line);
    assert_eq!(ready(&mut dana, &world)["only_reads"], json!(true));
    assert!(wrote(&world).contains(does_nothing));
    assert_eq!(
        dana.ok(&world, "may-write", of.clone())["bar"],
        json!("key_only_reads")
    );
    let (status, error) = dana.ask(&world, "write-back", yes("10104", None));
    assert_eq!(
        (status, &error["details"]["reason"]),
        (409, &json!("key_only_reads")),
        "{error}"
    );
}

/// Work that somebody copied from a space by a script before it came is tied to it by the owner's press, and the look says before which, and
/// which not. What stays there for that an owner lets follow on the space's own page, one at a time. A tick holds for the title that they saw.
#[test]
fn copies_of_a_space_follow_it_as_the_look_says() {
    let jira = Jira::start(&["versions"]);
    let world = World::new("app-copies-jira");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let is = jira.configured(&world.scratch.join(""));
    let mut world = with_tool(world, "jira", is);
    let on = json!({"team_ref": world.team, "name": "jira", "is": "everybody"});
    dana.ok(&world, "trial", on);
    let space = with_their_code(&mut dana, &world, &jira);

    let mut ids = Vec::new();
    for (nth, title) in (1..).zip([
        "QUAY-4: The boarding pass opens without a signal",
        "QUAY-5: Say how old it is",
        "QUAY-12: Its text has a panel",
        "[QUAY-12] Its text has a panel",
        "QUAY-10: Finished long ago",
        "QUAY-9: What the script saw",
        "QUAY-8: Went out with the last one",
    ]) {
        let adds = json!({"do": "add", "title": title, "list": "todo"});
        dana.ok(&world, "act", act(&world, nth, adds));
        let all = dana.ok(&world, "board", json!({"team_ref": world.team}));
        let mut items = all["items"].as_array().unwrap().iter();
        ids.push(items.find(|item| item["title"] == title).unwrap()["id"].clone());
    }
    let renames = |was: &str, is: &str| json!({"do": "edit", "id": ids[1], "title": {"was": was, "is": is}});
    let of = json!({"team_ref": world.team, "tool": "jira", "board": space, "boards": [space]});
    let look = dana.ok(&world, "look", of.clone());
    let copies = &look["beside"]["copies"];
    let counts = [
        "tied", "open", "done", "dropped", "opened", "roadmap", "others", "notes",
    ];
    assert_eq!(
        json!(counts.map(|count| &copies[count])),
        json!([2, 1, 1, 0, 0, 0, 1, 0]),
        "{copies}"
    );
    let keys = |of: &Value| -> Vec<String> {
        let all = of.as_array().into_iter().flatten();
        all.map(|one| text(one, "key")).collect()
    };
    assert_eq!(
        (keys(&copies["differ"]), keys(&copies["several"])),
        (
            ["QUAY-5", "QUAY-8"].map(str::to_owned).into(),
            vec!["QUAY-12".to_owned()]
        )
    );
    // What has a copy here is none of the finished work that stays there.
    assert_eq!(
        look["beside"]["there"]["finished"], 1,
        "{}",
        look["beside"]["there"]
    );
    // The subtask, and one of the two whose text loses something, have a copy that is not clear, and so they are not among what comes.
    let what_comes = |look: &Value| ["subtasks", "lost"].map(|what| look["beside"]["there"][what].clone());
    assert_eq!(what_comes(&look), [json!(0), json!(1)]);
    let differs = &copies["differ"][0];
    assert_eq!(
        (&differs["title"], &differs["here"][0]["title"]),
        (&json!("Say how old the pass is"), &json!("Say how old it is"))
    );
    assert!(!look.to_string().contains("MARK-"));

    // Ticked, and renamed by somebody before the press: then it is not what the owner had in front of them.
    let issue = text(differs, "id");
    let ticks = |title: &str| json!({"same": {issue.as_str(): title}});
    let mut ticked = of.clone();
    ticked["readings"] = look["readings"].clone();
    ticked["answers"] = ticks("Say how old it is");
    let look = dana.ok(&world, "look", ticked);
    let copies = &look["beside"]["copies"];
    assert_eq!(
        (&copies["tied"], &copies["differ"][0]["same"]),
        (&json!(3), &json!(true))
    );
    assert_eq!(what_comes(&look), [json!(1), json!(1)]);
    let names = renames("QUAY-5: Say how old it is", "QUAY-5: Say how new it is");
    dana.ok(&world, "act", act(&world, 8, names));
    let mut press = json!({"team_ref": world.team, "tool": "jira", "readings": look["readings"]});
    press["answers"] = ticks("Say how old it is");
    dana.ok(&world, "bring", press);
    followed(&mut dana, &world);

    let asked = json!({"team_ref": world.team});
    let until = |browser: &mut Browser, world: &World, is: &dyn Fn(&Value) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let one = browser.ok(world, "followed", asked.clone())["boards"][0].clone();
            if is(&one) {
                return one;
            }
            assert!(Instant::now() < deadline, "{one}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let waits = |one: &Value| {
        (
            keys(&one["space"]["copies"]["differ"]),
            keys(&one["space"]["copies"]["several"]),
        )
    };
    let one = until(&mut dana, &world, &|one| one["read"].is_string());
    assert_eq!(one["space"]["copied"], 2, "{one}");
    assert_eq!(
        waits(&one),
        (
            ["QUAY-5", "QUAY-8"].map(str::to_owned).into(),
            vec!["QUAY-12".to_owned()]
        )
    );
    let item = |browser: &mut Browser, world: &World, nth: usize| {
        browser.ok(world, "item", json!({"team_ref": world.team, "id": ids[nth]}))["item"].clone()
    };
    assert_eq!(item(&mut kim, &world, 0)["elsewhere"]["key"], "QUAY-4");
    assert_eq!(item(&mut kim, &world, 4)["state"], "done");
    assert_eq!(item(&mut kim, &world, 1)["title"], "QUAY-5: Say how new it is");

    // On the space's page, after a start as well. Only an owner may, and again a tick for another title does nothing.
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    until(&mut dana, &world, &|one| one["read"].is_string());
    let wanted = &example("copies")[0];
    let follows = |title: &str| {
        let mut asks = wanted["asks"].clone();
        (asks["team_ref"], asks["board"], asks["same"]) =
            (json!(world.team), json!(space), ticks(title)["same"].clone());
        asks
    };
    let press = |browser: &mut Browser, world: &World, title: &str| loop {
        let (status, said) = browser.ask(world, "follow-copies", follows(title));
        // It is read, or at work on for the minute that is just now.
        if said["still_reading"].is_null() && status != 503 {
            return (status, said);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(press(&mut kim, &world, "Say how new it is").0, 403);
    assert_eq!(
        press(&mut dana, &world, "Say how old it is"),
        (200, json!({"follow": 0}))
    );
    assert_eq!(
        press(&mut dana, &world, "Say how new it is"),
        (200, wanted["answers"]["result"].clone())
    );
    assert_eq!(item(&mut kim, &world, 1)["title"], "Say how old the pass is");
    // And one of the two is ended here, so the other one is clear.
    dana.ok(
        &world,
        "act",
        act(&world, 9, json!({"do": "state", "id": ids[2], "is": "dropped"})),
    );
    let one = until(&mut dana, &world, &|one| one["space"]["copies"]["clear"] == 1);
    assert_eq!(waits(&one), (vec!["QUAY-8".to_owned()], vec![]));
    assert_eq!(press(&mut dana, &world, ""), (200, json!({"follow": 1})));
    assert_eq!(item(&mut kim, &world, 3)["elsewhere"]["key"], "QUAY-12");
    assert_eq!(item(&mut kim, &world, 2)["elsewhere"], Value::Null);
    // One that was finished there long ago ends here, and says as the look would have where it stands there.
    let mut asks = follows("");
    asks["same"] = json!({"1004108": "Went out with the last one"});
    let (status, said) = loop {
        let (status, said) = dana.ask(&world, "follow-copies", asks.clone());
        if said["still_reading"].is_null() && status != 503 {
            break (status, said);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!((status, said), (200, json!({"follow": 1})));
    let (had, now) = (item(&mut kim, &world, 4), item(&mut kim, &world, 6));
    assert_eq!(
        (&now["state"], &now["title"]),
        (&json!("done"), &json!("Went out with 1.7"))
    );
    assert!(!text(&now["elsewhere"], "list").is_empty());
    for part in ["list", "list_key", "stands"] {
        assert_eq!(now["elsewhere"][part], had["elsewhere"][part], "{part}");
    }
    let one = until(&mut dana, &world, &|one| one["space"]["copies"].is_null());
    assert_eq!(one["space"]["copied"], 5, "{one}");
}

/// An owner brings a space of Jira with one press, and it is on the team's board as the look had it, also when the server ends in the middle.
/// The page Jira then says by its reason what did not come, what was finished there comes by a second press, and who is who, a pause and
/// letting go are the owner's. Nothing goes there.
#[test]
fn a_space_of_jira_is_brought_and_let_go_of() {
    let jira = Jira::start(&["versions"]);
    // Its id and its account may both write there, and nothing does.
    jira.with(|there| there.writes = true);
    let world = World::new("app-bring-jira");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let is = jira.configured(&world.scratch.join(""));
    let mut world = with_tool(world, "jira", is);
    let asked = json!({"team_ref": world.team});
    let on = json!({"team_ref": world.team, "name": "jira", "is": "everybody"});
    dana.ok(&world, "trial", on);
    let space = with_their_code(&mut dana, &world, &jira);
    let of = json!({"team_ref": world.team, "tool": "jira", "board": space, "boards": [space]});
    let with = |more: Value| {
        let mut of = of.clone();
        of.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        of
    };
    // Where the team has a project of that name, the owner sees what the space's is called before they bring it.
    let first = &dana.ok(&world, "look", of.clone())["beside"];
    assert!(first["there"].get("project").is_none());
    let adds = json!({"do": "add-project", "name": first["boards"][0]["name"]});
    dana.ok(&world, "act", act(&world, 1, adds));
    let look = dana.ok(&world, "look", of.clone());
    assert_eq!(look["beside"]["there"]["project"], "Quay app (Jira)");
    let press = |look: &Value| json!({"team_ref": of["team_ref"], "tool": "jira", "readings": look["readings"], "shown": look["beside"]["shown"]});
    for (name, asks) in [("bring", &press(&look)), ("let-go", &of)] {
        assert_eq!(kim.ask(&world, name, asks.clone()).0, 403, "{name}");
        assert_eq!(
            Browser::default().ask(&world, name, asks.clone()).0,
            401,
            "{name}"
        );
    }
    for _ in ["the press", "another one right after it"] {
        assert_eq!(dana.ok(&world, "bring", press(&look))["boards"], json!([space]));
    }
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);

    let rows = |browser: &mut Browser, world: &World| {
        let whole = browser.ok(world, "board", asked.clone());
        let items = whole["items"].as_array().unwrap().iter();
        let rows: BTreeSet<_> = items
            .map(|item| (item["number"].as_i64(), text(item, "title"), text(item, "list")))
            .collect();
        (rows, whole["lists"].clone())
    };
    let shown = look["board"]["items"].as_array().unwrap().iter();
    let shown: BTreeSet<_> = shown
        .map(|item| (item["number"].as_i64(), text(item, "title"), text(item, "list")))
        .collect();
    followed(&mut kim, &world);
    assert_eq!(
        rows(&mut kim, &world),
        (shown.clone(), look["board"]["lists"].clone())
    );
    let all = kim.ok(&world, "board", asked.clone());
    let projects = all["projects"].as_array().unwrap().iter();
    let projects: BTreeSet<_> = projects.map(|project| text(project, "name")).collect();
    assert_eq!(
        projects,
        ["Quay app", "Quay app (Jira)"].map(str::to_owned).into()
    );

    // What the page says is so again after a start, with nobody pressing for it.
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let until = |browser: &mut Browser, world: &World, what: &str, is: &dyn Fn(&Value) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let all = browser.ok(world, "followed", asked.clone());
            if is(&all["boards"][0]) {
                return all;
            }
            assert!(Instant::now() < deadline, "{what}: {all}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let is = until(&mut kim, &world, "it is read", &|one| one["read"].is_string());
    let one = &is["boards"][0];
    assert_eq!(
        (&is["workspace"], &one["tool"], &one["name"], &one["cards"]),
        (
            &json!("strait-ferries.example"),
            &json!("jira"),
            &json!("Quay app"),
            &json!(shown.len())
        )
    );

    let stayed = |why: &str| {
        let mut left = one["left"].as_array().unwrap().iter();
        left.find(|left| left["why"] == why)
            .map(|left| left["count"].clone())
    };
    let whys = ["comments_no_person", "comments_for_some", "files"];
    assert_eq!(whys.map(stayed), [3, 4, 1].map(|count| Some(json!(count))));
    assert_eq!(
        (&one["space"]["for_some"], &one["space"]["hidden"]),
        (&json!(3), &json!(2))
    );
    assert_eq!(
        one["space"]["has"],
        json!({"account-mira": {"key": "", "cards": 0}, "account-mira-2": {"key": "QUAY-4", "cards": 1}}),
        "two there have one name"
    );

    // What was finished there comes by a second press, as many as the page said.
    let three = json!({"here": 0, "there": 3, "can_come": 3});
    assert_eq!(one["archived"], three);
    assert_eq!(
        kim.ask(&world, "bring-archived", with(json!({"cards": 3}))).0,
        403
    );
    assert_eq!(
        dana.ask(&world, "bring-archived", with(json!({"cards": 2}))).0,
        409
    );
    dana.ok(&world, "bring-archived", with(json!({"cards": 3})));
    let is = until(&mut kim, &world, "the finished work is here", &|one| {
        one["archived"]["came"].is_object()
    });
    let past = &is["boards"][0]["archived"];
    assert_eq!(
        (&past["here"], &past["there"], &past["came"]["items"]),
        (&json!(3), &json!(0), &json!(3))
    );
    let all = kim.ok(&world, "board", asked.clone());
    let all = all["items"].as_array().unwrap().iter();
    let mut ended: Vec<_> = all
        .filter(|item| {
            item["number"]
                .as_i64()
                .is_some_and(|number| [8, 10, 11].contains(&number))
        })
        .map(|item| (item["number"].clone(), item["state"].clone()))
        .collect();
    ended.sort_by_key(|(number, _)| number.as_i64());
    assert_eq!(json!(ended), json!([[8, "done"], [10, "done"], [11, "dropped"]]));
    let whole = rows(&mut kim, &world).0;
    assert_eq!(whole.len(), shown.len() + 3);

    // Without an owner's yes, and the status that ends work there, nothing goes to Jira, and a file never does.
    for (name, more, code) in [
        ("write-back", json!({"is_on": true}), 400),
        ("new-work", json!({"is_on": true}), 409),
        ("files-come", json!({"says": "both"}), 404),
        ("files-come", json!({"says": "go"}), 404),
    ] {
        assert_eq!(dana.ask(&world, name, with(more)).0, code, "{name}");
    }

    // The same space once more changes nothing, and there is no look at it as if it were to come.
    let before = kim.ok(&world, "board", asked.clone())["cursor"].clone();
    let it = json!({"team_ref": world.team, "key": "quay"});
    assert_eq!(
        dana.ok(&world, "from-jira", it),
        json!({"site": "strait-ferries.example", "here": {"id": space, "name": one["name"]}})
    );
    assert_eq!(dana.ask(&world, "look", of.clone()).0, 409);
    assert_eq!(kim.ok(&world, "board", asked.clone())["cursor"], before);
    let no = with(json!({"is_on": false}));
    assert_eq!(dana.ok(&world, "write-back", no), json!({"writes": false}));

    // Brigade is put out of the space and let in again: it goes on once an owner has put a new code there, and by nothing else. Whoever goes on
    // after a pause has it looked at, here in the place of the minute.
    let looks = |owner: &mut Browser, world: &World| {
        for is_paused in [true, false] {
            owner.ok(world, "pause", with(json!({"is_paused": is_paused})));
        }
    };
    let is_cut = |what: &'static str| move |one: &Value| one["cut"]["is"] == what;
    jira.shuts(0, true);
    looks(&mut dana, &world);
    until(&mut kim, &world, "it is shut", &is_cut("taken_off"));
    jira.moves(0, "QUAY-4", "In review");
    jira.shuts(0, false);
    looks(&mut dana, &world);
    until(&mut kim, &world, "it is open again", &is_cut("added_again"));
    let back = with(json!({}));
    let named = |space: &str| json!({"team_ref": world.team, "space": space});
    assert_eq!(kim.ask(&world, "take-back", back.clone()).0, 403);
    assert_eq!(kim.ask(&world, "from-jira", named(&space)).0, 403);
    assert_eq!(dana.ask(&world, "take-back", back.clone()).0, 409);
    let said = dana.ok(&world, "from-jira", named(&space));
    let other = dana.ok(&world, "from-jira", named("4711"));
    // When Jira answered last is the same for both, as soon as it was asked for each.
    let words = |said: &Value| {
        let words = said.as_object().unwrap().keys().cloned();
        words.filter(|word| word != "seen_seconds").collect::<Vec<_>>()
    };
    assert_eq!(
        words(&said),
        words(&other),
        "it does not say which spaces there are"
    );
    jira.rename(0, &format!("Quay app {}", said["code"].as_str().unwrap()));
    let since = Instant::now();
    while dana.ok(&world, "from-jira", named(&space))["space"]["id"] != json!(space) {
        assert!(since.elapsed() < Duration::from_secs(30), "the code is seen");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(dana.ok(&world, "take-back", back), json!({"is": "here"}));
    let is = until(&mut kim, &world, "it goes on", &|one| one["cut"].is_null());
    assert_eq!(is["boards"][0]["name"], "Quay app", "{is}");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let all = kim.ok(&world, "board", asked.clone());
        let mut items = all["items"].as_array().unwrap().iter();
        if items.any(|item| item["number"] == 4 && item["list"] == "in-review") {
            break;
        }
        assert!(Instant::now() < deadline, "what changed meanwhile comes: {all}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let whole = rows(&mut kim, &world).0;

    let kims = kim.me(&world)["teams"][0]["person_id"].clone();
    let who = with(json!({"member": "account-mira-2"}));
    let is_kim = with(json!({"member": "account-mira-2", "person_id": kims}));
    assert_eq!(kim.ask(&world, "who-is", is_kim.clone()).0, 403);
    assert_eq!(dana.ok(&world, "who-is", who)["goes"], 1);
    assert_eq!(dana.ok(&world, "who-is", is_kim), json!({"person_id": kims}));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let all = kim.ok(&world, "board", asked.clone());
        let mut items = all["items"].as_array().unwrap().iter();
        if items.any(|item| item["number"] == 4 && item["assignee_id"] == kims) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the work of who that is goes with them: {all}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    for paused in [true, false] {
        let asks = with(json!({"is_paused": paused}));
        assert_eq!(kim.ask(&world, "pause", asks.clone()).0, 403);
        assert_eq!(dana.ok(&world, "pause", asks)["paused"], paused);
        let is = kim.ok(&world, "followed", asked.clone());
        assert_eq!(is["boards"][0].get("paused").is_some(), paused);
    }
    dana.ok(&world, "let-go", of.clone());
    let gone = followed(&mut dana, &world);
    assert_eq!((&gone["boards"], &gone["let_go"]), (&json!([]), &json!(0)));
    assert_eq!(gone["let_go_jira"], json!(shown.len() + 3));
    assert_eq!(rows(&mut kim, &world).0, whole);
}

/// The owner says who somebody there is, by the page of the boards that are here or by bringing another one: either way the cards that
/// are here follow, and nobody else can say it.
#[test]
fn a_match_is_put_right_on_every_board_that_is_here() {
    let trello = Trello::start();
    let world = World::new("app-who-is");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let world = with_trello(world, &trello, &json!({}));
    let on = json!({"team_ref": world.team, "name": "trello", "is": "everybody"});
    dana.ok(&world, "trial", on);
    let [danas, kims] = [&mut dana, &mut kim].map(|one| one.me(&world)["teams"][0]["person_id"].clone());
    let brings = |dana: &mut Browser, (kind, name): (&str, &str), is: &Value| {
        let board = trello.with(|there| there.add(kind, name, KIM));
        let deadline = Instant::now() + Duration::from_secs(60);
        let is_offered = |way: &Value| way["boards"].to_string().contains(&board);
        while !is_offered(&dana.ok(&world, "from-trello", json!({"team_ref": world.team}))) {
            assert!(Instant::now() < deadline, "{name}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let of = json!({"team_ref": world.team, "boards": [board], "answers": {"people": {KIM: is}}});
        let look = dana.ok(&world, "look", of);
        let answers = json!({"people": {KIM: is}});
        let bring = json!({"team_ref": world.team, "readings": look["readings"], "answers": answers});
        dana.ok(&world, "bring", bring);
        followed(dana, &world);
    };
    let whose = |browser: &mut Browser, is: &Value| {
        let whole = browser.ok(&world, "board", json!({"team_ref": world.team}));
        let items = whole["items"].as_array().unwrap().iter();
        items.filter(|item| item["assignee_id"] == *is).count()
    };
    let until = |browser: &mut Browser, is: &Value, many: usize| {
        let deadline = Instant::now() + Duration::from_secs(60);
        while whose(browser, is) != many {
            assert!(Instant::now() < deadline, "{} and not {many}", whose(browser, is));
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    brings(&mut dana, ("ferry-app", "Ferry app"), &kims);
    let many = whose(&mut dana, &kims);
    assert_eq!(whose(&mut dana, &danas), 0);
    assert!(many > 0);
    // With another board the owner says that Kim there is Dana here.
    brings(&mut dana, ("thirty-lists", "Night ferry"), &danas);
    until(&mut dana, &kims, 0);
    let all = whose(&mut dana, &danas);
    assert!(all >= many, "{all}");

    let of = json!({"team_ref": world.team, "member": KIM});
    let is = |person: &Value| json!({"team_ref": world.team, "member": KIM, "person_id": person});
    assert_eq!(kim.ask(&world, "who-is", is(&kims)).0, 403);
    assert_eq!(Browser::default().ask(&world, "who-is", is(&kims)).0, 401);
    assert_eq!(dana.ok(&world, "who-is", of)["goes"], json!(all));
    assert_eq!(dana.ok(&world, "who-is", is(&kims)), json!({"person_id": kims}));
    until(&mut kim, &kims, all);
    assert_eq!(whose(&mut kim, &danas), 0);
}

/// One press of the owner brings a board of another tool as it was shown, whatever the server does meanwhile, and once.
#[test]
fn a_board_of_another_tool_is_brought_and_let_go_of() {
    let trello = Trello::start();
    let world = World::new("app-bring");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let board = trello.with(|there| there.add("ferry-app", "Ferry app", KIM));
    let mut world = with_trello(world, &trello, &json!({}));
    let asked = json!({"team_ref": world.team});
    let on = json!({"team_ref": world.team, "name": "trello", "is": "everybody"});
    dana.ok(&world, "trial", on);
    let of = json!({"team_ref": world.team, "board": board, "boards": [board]});
    dana.ok(&world, "from-trello", asked.clone());
    let looks = |dana: &mut Browser, world: &World| dana.ok(world, "look", of.clone());
    let bring = |look: &Value| json!({"team_ref": of["team_ref"], "readings": look["readings"]});
    let look = looks(&mut dana, &world);

    // It is the owner's alone, and nothing is followed before.
    for (name, asks) in [("bring", &bring(&look)), ("let-go", &of)] {
        assert_eq!(kim.ask(&world, name, asks.clone()).0, 403, "{name}");
        assert_eq!(
            Browser::default().ask(&world, name, asks.clone()).0,
            401,
            "{name}"
        );
    }
    let mut nothing = dana.ok(&world, "followed", asked.clone());
    assert!(
        nothing
            .as_object_mut()
            .unwrap()
            .remove("now")
            .is_some_and(|now| now.is_string())
    );
    assert_eq!(
        nothing,
        json!({"workspace": "", "boards": [], "let_go": 0, "told": []})
    );

    assert_eq!(dana.ok(&world, "bring", bring(&look))["boards"], json!([board]));
    // The server ends in the middle of it, with no word to anybody, and goes on by itself.
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let is = followed(&mut kim, &world);
    assert_eq!(
        (is["boards"][0]["cards"].clone(), is["let_go"].clone()),
        (json!(22), json!(0))
    );
    let rows = |browser: &mut Browser, world: &World| {
        let whole = browser.ok(world, "board", asked.clone());
        let items = whole["items"].as_array().unwrap().iter();
        let rows: BTreeSet<_> = items
            .map(|item| (item["number"].as_i64(), text(item, "title"), text(item, "list")))
            .collect();
        (rows, whole["lists"].clone())
    };
    let (here, lists) = rows(&mut kim, &world);
    let shown = look["board"]["items"].as_array().unwrap().iter();
    let shown: BTreeSet<_> = shown
        .map(|item| (item["number"].as_i64(), text(item, "title"), text(item, "list")))
        .collect();
    assert_eq!((&here, &lists), (&shown, &look["board"]["lists"]));

    // Nothing of it is news to anybody: neither whose a card is, nor what was said on it.
    let whole = kim.ok(&world, "board", asked.clone());
    let items = whole["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["comments"] != 0));
    for item in items {
        assert_eq!((item.get("given"), item.get("commented")), (None, None), "{item}");
        let old = item.get("old_comments").unwrap_or(&json!(0)).clone();
        assert_eq!(item["comments"], old, "{item}");
        assert_eq!(item["as_it_came"], true, "{item}");
    }
    // The team is told one thing, of the board: who brought it, and how many work items came.
    let danas = dana.me(&world)["teams"][0]["person_id"].clone();
    let told = |followed: &Value| {
        let told = followed["told"].as_array().unwrap();
        assert_eq!(told.len(), 1, "{followed}");
        assert_eq!(
            (&told[0]["id"], &told[0]["name"], &told[0]["tool"], &told[0]["by"]),
            (&json!(board), &json!("Ferry app"), &json!("trello"), &danas)
        );
        (told[0]["is"].clone(), told[0]["items"].clone())
    };
    assert_eq!(told(&is), (json!("came"), json!(22)));
    let changed = |whole: &Value| -> BTreeMap<String, String> {
        let items = whole["items"].as_array().unwrap().iter();
        items
            .map(|item| (text(item, "id"), text(item, "updated_at")))
            .collect()
    };
    let when = changed(&whole);

    // A second press changes nothing, and a look says that all of it is here.
    let before = kim.ok(&world, "board", asked.clone())["cursor"].clone();
    dana.ok(&world, "from-trello", asked.clone());
    let again = looks(&mut dana, &world);
    assert_eq!(again["beside"]["boards"][0]["known"], 22);
    dana.ok(&world, "bring", bring(&again));
    followed(&mut dana, &world);
    assert_eq!(kim.ok(&world, "board", asked.clone())["cursor"], before);

    dana.ok(&world, "let-go", of.clone());
    let gone = followed(&mut dana, &world);
    assert_eq!(
        (gone["boards"].clone(), gone["let_go"].clone()),
        (json!([]), json!(22))
    );
    assert_eq!(told(&gone), (json!("let_go"), json!(22)));
    assert_eq!(rows(&mut kim, &world).0, here);

    // Brought again, its cards are the same work items.
    dana.ok(&world, "bring", bring(&again));
    let back = followed(&mut dana, &world);
    assert_eq!(
        (back["boards"][0]["cards"].clone(), back["let_go"].clone()),
        (json!(22), json!(0))
    );
    assert_eq!(rows(&mut kim, &world).0, here);
    // None of that is a change of a card.
    assert_eq!(told(&back), (json!("came_again"), json!(22)));
    let whole = kim.ok(&world, "board", asked.clone());
    assert_eq!(changed(&whole), when);
    let items = whole["items"].as_array().unwrap();
    assert!(items.iter().all(|item| item["as_it_came"] == true));

    // It is this team's as long as it follows it: no other team is offered it, also when this one has turned Trello off and
    // the server was started again.
    let is = |team: &Value, is: &str| json!({"team_ref": team, "name": "trello", "is": is});
    let ops = json!(world.team);
    dana.ok(&world, "trial", is(&ops, "off"));
    let second = json!({"team_name": "yard", "human_label": "dana"});
    let made = world.server.post(None, "/v1/team/create", &second).1;
    world.team = text(&made["result"], "team_ref");
    world.owner = text(&made["result"], "credential");
    world.push("dana");
    let world = with_trello(world, &trello, &json!({}));
    let mut both = world.owner_in();
    let yard = json!(world.team);
    both.ok(&world, "trial", is(&yard, "everybody"));
    let way = asked_trello(&mut both, &world, &yard);
    assert_eq!(way["boards"], json!([]), "{way}");
    let error = both
        .ask(&world, "look", json!({"team_ref": yard, "boards": [board]}))
        .1;
    assert_eq!(error["details"]["reason"], "not_seen", "{error}");
}

/// One press brings a whole workspace. A board that is made there later is told of to the owners by its name, and nothing of it is
/// read before one of them says yes.
#[test]
fn a_whole_workspace_is_brought_at_once_and_a_later_board_waits_for_an_owner() {
    let trello = Trello::start();
    let world = World::new("app-workspace");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let pay = trello.with(|there| {
        there.add_to_workspace(KIM, &[KIM]);
        for name in ["Quays and signs", "Crew rota"] {
            let board = there.in_workspace("no-work", name, true);
            there.has_its_own_ids(&board);
        }
        there.in_workspace("ferry-app", "Ferry app", true);
        let shut = there.in_workspace("no-work", "Old boats", true);
        there.closes(&shut, true, KIM);
        let pay = there.in_workspace("no-work", "Pay", false);
        there.boards.get_mut(&pay).unwrap()["prefs"]["permissionLevel"] = json!("private");
        pay
    });
    let mut world = with_trello(world, &trello, &json!({}));
    let team = json!(world.team);
    let asked = json!({"team_ref": team});
    dana.ok(
        &world,
        "trial",
        json!({"team_ref": team, "name": "trello", "is": "everybody"}),
    );

    // It stands there as one, without what is closed and what not everybody can see.
    let way = asked_trello(&mut dana, &world, &team);
    let workspace = way["workspaces"][0]["id"].clone();
    let its: Vec<Value> = { way["boards"].as_array().unwrap().iter() }
        .filter(|board| board["of"] == workspace)
        .map(|board| board["id"].clone())
        .collect();
    assert_eq!(its.len(), 3, "{way}");
    let look = dana.ok(&world, "look", json!({"team_ref": team, "boards": its}));
    let boards = look["beside"]["boards"].as_array().unwrap();
    assert_eq!((boards.len(), look["readings"].as_array().unwrap().len()), (3, 3));
    let bring = |look: &Value| json!({"team_ref": team, "readings": look["readings"], "workspace": workspace, "seen": its});
    // What they had in front of them has to be said: what they did not see is not left there by them.
    let unsaid = json!({"team_ref": team, "readings": look["readings"], "workspace": workspace});
    assert_eq!(dana.ask(&world, "bring", unsaid).0, 400);
    dana.ok(&world, "bring", bring(&look));
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    // Where the workspace is, the server knows once it has asked Trello after its start.
    let deadline = Instant::now() + Duration::from_secs(120);
    let is = loop {
        let is = followed(&mut kim, &world);
        if is["link"].is_string() {
            break is;
        }
        assert!(Instant::now() < deadline, "{is}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(
        (is["boards"].as_array().unwrap().len(), &is["is_whole"]),
        (3, &json!(true))
    );
    let link = is["link"].as_str().unwrap();
    assert!(link.starts_with("https://trello.com/"), "{link}");
    // By which address it is added there is for the owners.
    assert_eq!(is["mail_address"], Value::Null);
    assert!(followed(&mut dana, &world)["mail_address"].is_string());
    // What came is what was shown, number for number.
    let rows = |board: &Value| -> BTreeSet<_> {
        let items = board["items"].as_array().unwrap().iter();
        items
            .map(|item| (item["number"].as_i64(), text(item, "title")))
            .collect()
    };
    let here = rows(&kim.ok(&world, "board", asked.clone()));
    assert_eq!(here, rows(&look["board"]));
    let numbers: BTreeSet<_> = here.iter().map(|(number, _)| number).collect();
    // The 22 cards of one board, and two of each of the others.
    assert_eq!((numbers.len(), here.len()), (26, 26));
    // They came by one press, and can be told as one.
    let told = is["told"].as_array().unwrap();
    assert_eq!(told.len(), 3);
    assert!(
        told.iter()
            .all(|one| one["with"].is_object() && one["with"] == told[0]["with"])
    );

    // One more is made there. It is asked about when the server starts, and each minute.
    let [later, second] = trello.with(|there| {
        there.on_any(&[], |there| {
            ["Winter timetable", "Shop"].map(|name| {
                let board = there.in_workspace("no-work", name, true);
                there.has_its_own_ids(&board);
                board
            })
        })
    });
    let others = |browser: &mut Browser, world: &World| {
        let all = browser.ok(world, "followed", asked.clone());
        all["others"].as_array().cloned().unwrap_or_default()
    };
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let deadline = Instant::now() + Duration::from_secs(120);
    let waiting = loop {
        let waiting = others(&mut dana, &world);
        if !waiting.is_empty() {
            break waiting;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    };
    let names: BTreeSet<_> = waiting.iter().map(|one| text(one, "name")).collect();
    assert_eq!(
        names,
        BTreeSet::from(["Shop".to_owned(), "Winter timetable".to_owned()])
    );
    assert!(
        waiting
            .iter()
            .all(|one| one["left"].is_null() && one["since"].is_string())
    );
    // Only the owners hear of it, and nobody asked for its cards.
    assert_eq!(others(&mut kim, &world), Vec::<Value>::new());
    assert_eq!(rows(&kim.ok(&world, "board", asked.clone())), here);
    for board in [&later, &second, &pay] {
        assert_eq!(trello.count(&format!("/boards/{board}")), 0, "{board}");
    }

    // One is left there. The other is looked at and brought with one press.
    let leaves = json!({"team_ref": team, "boards": [second]});
    assert_eq!(kim.ask(&world, "leave-there", leaves.clone()).0, 403);
    dana.ok(&world, "leave-there", leaves);
    let waiting = others(&mut dana, &world);
    let left = waiting.iter().find(|one| one["id"] == json!(second)).unwrap();
    assert!(left["left"]["by"].is_string(), "{left}");
    asked_trello(&mut dana, &world, &team);
    let look = dana.ok(&world, "look", json!({"team_ref": team, "boards": [later]}));
    dana.ok(
        &world,
        "bring",
        json!({"team_ref": team, "readings": look["readings"]}),
    );
    let is = followed(&mut dana, &world);
    assert_eq!(is["boards"].as_array().unwrap().len(), 4, "{is}");
    assert_eq!(
        (others(&mut dana, &world).len(), &is["is_whole"]),
        (1, &json!(true))
    );
    let all = rows(&kim.ok(&world, "board", asked.clone()));
    assert!(all.is_superset(&here));
    assert_eq!(all.len(), here.len() + 2);
    // What was left can be brought all the same.
    let look = dana.ok(&world, "look", json!({"team_ref": team, "boards": [second]}));
    dana.ok(
        &world,
        "bring",
        json!({"team_ref": team, "readings": look["readings"]}),
    );
    assert_eq!(followed(&mut dana, &world)["boards"].as_array().unwrap().len(), 5);
    assert_eq!(others(&mut dana, &world), Vec::<Value>::new());
}

/// What changes at Trello is so here once Trello calls, with nobody asking for it; a call that is not Trello's does nothing. The
/// owner alone has it wait and go on, and brings it back once Brigade was taken off it.
#[test]
fn a_board_that_is_here_follows_trello_and_can_wait() {
    let trello = Trello::start();
    let world = World::new("app-follow");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let board = trello.with(|there| there.add("ferry-app", "Ferry app", KIM));
    let world = with_trello(world, &trello, &json!({}));
    let asked = json!({"team_ref": world.team});
    dana.ok(
        &world,
        "trial",
        json!({"team_ref": world.team, "name": "trello", "is": "everybody"}),
    );
    let of = json!({"team_ref": world.team, "board": board, "boards": [board]});
    dana.ok(&world, "from-trello", asked.clone());
    let look = dana.ok(&world, "look", of.clone());
    dana.ok(
        &world,
        "bring",
        json!({"team_ref": world.team, "readings": look["readings"]}),
    );
    followed(&mut dana, &world);
    let until = |browser: &mut Browser, what: &str, is: &dyn Fn(&Value) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let all = browser.ok(&world, "followed", asked.clone());
            if is(&all["boards"][0]) {
                return all;
            }
            assert!(Instant::now() < deadline, "{what}: {all}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    until(&mut kim, "it is read", &|one| one["read"].is_string());

    // Somebody moves a card there, and Trello calls.
    let at = format!("{ADDRESS}/app/heard/trello");
    let body =
        json!({"model": {"id": board}, "action": {"type": "updateCard", "data": {"board": {"id": board}}}})
            .to_string();
    let call = |method: &str, signature: Option<String>| {
        let authority = world.server.authority();
        let signature = signature.map_or(String::new(), |of| format!("X-Trello-Webhook: {of}\r\n"));
        let request = format!(
            "{method} /app/heard/trello HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n{signature}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let answer = world.server.exchange(request.as_bytes());
        String::from_utf8_lossy(&answer)[9..12].parse::<u16>().unwrap()
    };
    let signed = |secret: &str| {
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.as_bytes());
        let signature = ring::hmac::sign(&key, format!("{body}{at}").as_bytes());
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, signature)
    };
    assert_eq!(call("HEAD", None), 200);
    let questions = trello.count("");
    assert_eq!(
        [call("POST", None), call("POST", Some(signed("another")))],
        [401, 401]
    );
    assert_eq!(trello.count(""), questions);
    trello.with(|there| {
        let card = there.numbered(&board, 38);
        let list = there.list_named(&board, "In progress");
        there.set(&board, &card, KIM, "idList", json!(list));
    });
    assert_eq!(call("POST", Some(signed(trello::SECRET))), 200);
    let is = until(&mut kim, "the card moved", &|one| one["changed"].is_string());
    let came = &is["came"][0];
    assert_eq!(
        (&came["number"], &came["theirs"]["by"]),
        (&json!(38), &json!(KIM)),
        "{is}"
    );

    // It waits while its owner says so, and nobody else can say it.
    let pause = |is: bool| json!({"team_ref": world.team, "board": board, "is_paused": is});
    for (name, asks) in [("pause", pause(true)), ("take-back", of.clone())] {
        assert_eq!(kim.ask(&world, name, asks.clone()).0, 403, "{name}");
        assert_eq!(Browser::default().ask(&world, name, asks).0, 401, "{name}");
    }
    assert_eq!(dana.ok(&world, "pause", pause(true)), json!({"paused": true}));
    until(&mut kim, "it waits", &|one| one["paused"]["by"].is_string());
    assert_eq!(dana.ok(&world, "pause", pause(false)), json!({"paused": false}));
    until(&mut kim, "it goes on", &|one| one["paused"].is_null());

    // What is written here goes there on its owner's word alone, and where the server's token may write.
    let writes = |is: bool| json!({"team_ref": world.team, "board": board, "is_on": is});
    assert_eq!(kim.ask(&world, "write-back", writes(true)).0, 403);
    assert_eq!(Browser::default().ask(&world, "write-back", writes(true)).0, 401);
    let (status, error) = dana.ask(&world, "write-back", writes(true));
    assert_eq!(
        (status, &error["details"]["reason"]),
        (409, &json!("key_only_reads"))
    );
    trello.with(|there| there.writes = true);
    assert_eq!(
        dana.ok(&world, "write-back", writes(true)),
        json!({"writes": true})
    );
    until(&mut kim, "it writes there", &|one| {
        one["writes"]["by"].is_string()
    });
    assert_eq!(kim.ask(&world, "new-work", writes(true)).0, 403);
    assert_eq!(Browser::default().ask(&world, "new-work", writes(true)).0, 401);
    let new_work = dana.ok(&world, "new-work", writes(true));
    assert_eq!(new_work, json!({"new_work": true}));
    until(&mut kim, "new work goes there", &|one| {
        one["new_work"]["by"].is_string()
    });
    // While Trello is off for the team its owner ends that too, and can have nothing go there. The switch says where it goes until then.
    let turns = |owner: &mut Browser, is: &str| {
        let asks = json!({"team_ref": world.team, "name": "trello", "is": is});
        let all = owner.ok(&world, "trial", asks)["trials"].clone();
        let all = all.as_array().unwrap();
        all.iter().find(|one| one["name"] == "trello").unwrap()["sends_to"].clone()
    };
    let named = turns(&mut dana, "off");
    assert_eq!(named, json!([{"id": board, "name": is["boards"][0]["name"]}]));
    assert_eq!(kim.ask(&world, "write-back", writes(false)).0, 403);
    assert_eq!(Browser::default().ask(&world, "write-back", writes(false)).0, 401);
    for name in ["write-back", "new-work"] {
        let (status, error) = dana.ask(&world, name, writes(true));
        assert_eq!((status, &error["details"]["reason"]), (404, &json!("not_on")));
    }
    assert_eq!(
        dana.ok(&world, "write-back", writes(false)),
        json!({"writes": false})
    );
    assert_eq!(turns(&mut dana, "everybody"), Value::Null);
    until(&mut kim, "it writes there no more", &|one| {
        one["id"] == board && one["writes"].is_null()
    });

    // The files on its cards come on an owner's word alone, where the team has files on.
    trello.with(|there| {
        let card = there.numbered(&board, 38);
        there.attach((&board, &card), KIM, ("tides.txt", b"high at noon"), None);
    });
    let says = |says: &str| json!({"team_ref": world.team, "board": board, "says": says});
    assert_eq!(kim.ask(&world, "files-come", says("yes")).0, 403);
    assert_eq!(Browser::default().ask(&world, "files-come", says("yes")).0, 401);
    assert_eq!(dana.ask(&world, "files-come", says("later")).0, 400);
    dana.ok(
        &world,
        "trial",
        json!({"team_ref": world.team, "name": "files", "is": "everybody"}),
    );
    assert_eq!(call("POST", Some(signed(trello::SECRET))), 200);
    let is = until(&mut kim, "it says what would come", &|one| {
        one["files"]["files"] == 1
    });
    assert_eq!(is["boards"][0]["files"]["is"], "unsaid", "{is}");
    dana.ok(&world, "files-come", says("yes"));
    until(&mut kim, "the file is here", &|one| one["files"]["here"] == 1);

    // Brigade is taken off it, which the next call has the server see.
    let had = trello.with(|there| there.take_off(&board));
    assert_eq!(call("POST", Some(signed(trello::SECRET))), 200);
    until(&mut kim, "it was taken off", &|one| {
        one["cut"]["is"] == "taken_off"
    });
    let (status, error) = dana.ask(&world, "take-back", of.clone());
    assert_eq!((status, &error["details"]["reason"]), (409, &json!("not_there")));
    trello.with(|there| {
        there.boards.insert(board.clone(), had);
        there.add_again(&board, KIM);
    });
    assert_eq!(dana.ok(&world, "take-back", of), json!({"is": "here"}));
    until(&mut kim, "it is here again", &|one| one["cut"].is_null());
}

/// A comment that is for a person stays away where they put it away, in each of their browsers and over a restart, until
/// they take it back.
#[test]
fn a_comment_that_is_put_away_stays_away_in_another_browser() {
    let mut world = World::new("app-note-away");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let put = |note: &str, back: bool| json!({"team_ref": team, "note": note, "back": back});
    let (one, two) = ("0123456789abcdef 00000001", "0123456789abcdef 00000002");
    kim.ok(&world, "note-away", json!({"team_ref": team, "note": one}));
    let both = kim.ok(&world, "note-away", put(two, false));
    assert_eq!(both["notes_away"], json!([one, two]));
    let mut elsewhere = Browser::default();
    elsewhere.sign_in(&world, "kim", json!({"provider": "google"}));
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let away = |browser: &mut Browser| browser.me(&world)["teams"][0]["notes_away"].clone();
    assert_eq!(away(&mut elsewhere), json!([one, two]));
    assert_eq!(away(&mut dana), json!([]));
    elsewhere.ok(&world, "note-away", put(one, true));
    assert_eq!(away(&mut kim), json!([two]));
    for (asked, status) in [
        (json!({"team_ref": team}), 400),
        (put("the note", false), 400),
        (json!({"team_ref": team, "note": one, "back": "yes"}), 400),
        (json!({"team_ref": "another-team", "note": one}), 403),
    ] {
        assert_eq!(kim.ask(&world, "note-away", asked.clone()).0, status, "{asked}");
    }
    let mut nobody = Browser::default();
    assert_eq!(nobody.ask(&world, "note-away", put(one, false)).0, 401);
}

/// What a person stars is with the server: in each of their browsers, over a restart, and nobody else's.
#[test]
fn stars_follow_the_person_to_another_browser() {
    let mut world = World::new("app-stars");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!(world.team);
    let put = |star: &str, more: Value| {
        let mut asked = json!({"team_ref": team, "star": star});
        asked
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        asked
    };
    kim.ok(&world, "star", put("board/0123456789abcdef", json!({})));
    let two = kim.ok(&world, "star", put("board?tag=web&words=%C3%A9", json!({})));
    assert_eq!(
        two["stars"],
        json!(["board?tag=web&words=%C3%A9", "board/0123456789abcdef"])
    );
    // Behind the last is the last, however far.
    kim.ok(
        &world,
        "star",
        put("board/0123456789abcdef", json!({"place": 99})),
    );
    kim.ok(&world, "star", put("board/0123456789abcdef", json!({"place": 0})));
    let mut elsewhere = Browser::default();
    elsewhere.sign_in(&world, "kim", json!({"provider": "google"}));
    world.server.kill_in_place();
    world.server = Server::start(&world.scratch, &world.arguments);
    let stars = |browser: &mut Browser, world: &World| browser.me(world)["teams"][0]["stars"].clone();
    assert_eq!(
        stars(&mut elsewhere, &world),
        json!(["board/0123456789abcdef", "board?tag=web&words=%C3%A9"])
    );
    assert_eq!(stars(&mut dana, &world), json!([]));
    elsewhere.ok(
        &world,
        "star",
        put("board/0123456789abcdef", json!({"gone": true})),
    );
    assert_eq!(stars(&mut kim, &world), json!(["board?tag=web&words=%C3%A9"]));
    for (asked, status) in [
        (json!({"team_ref": team}), 400),
        (put("board/1", json!({"place": -1})), 400),
        (put("board/1", json!({"place": "first"})), 400),
        (put("board/1", json!({"gone": "yes"})), 400),
        (json!({"team_ref": "another-team", "star": "board/1"}), 403),
    ] {
        assert_eq!(kim.ask(&world, "star", asked.clone()).0, status, "{asked}");
    }
    let mut nobody = Browser::default();
    assert_eq!(nobody.ask(&world, "star", put("board/1", json!({}))).0, 401);
}

/// Who is in the team is everybody's to read, and how somebody signs in is only the owner's and theirs who let
/// them in.
#[test]
fn everybody_reads_who_is_in_the_team() {
    let world = World::new("app-people");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let team = json!({"team_ref": world.team});
    let invited = kim.ok(&world, "invite", json!({"team_ref": world.team, "name": "Lou"}));
    let mut lou = Browser::default();
    lou.sign_in(
        &world,
        "lou",
        json!({"provider": "google", "link": secret_of(&text(&invited, "link"))}),
    );
    world.member("invite", json!({"name": "Pat"}));
    let read = |browser: &mut Browser| browser.ok(&world, "people", team.clone());
    let all = read(&mut dana).to_string();
    for one in ["kim@example.com", "lou@example.com", "dana@example.com", "Pat"] {
        assert!(all.contains(one), "{one}: {all}");
    }
    let kims = read(&mut kim).to_string();
    assert!(kims.contains("lou@example.com"), "{kims}");
    let lous = read(&mut lou).to_string();
    for said in [&kims, &lous] {
        assert!(
            said.contains("dana") && !said.contains("dana@example.com") && !said.contains("Pat"),
            "{said}"
        );
    }
    assert!(
        lous.contains("kim") && !lous.contains("kim@example.com"),
        "{lous}"
    );
}

/// A connection is kept where asking twice does nothing twice, and nothing with a secret in it is compressed.
#[test]
fn a_connection_is_kept_and_a_board_is_compressed() {
    let world = World::new("app-line");
    let dana = world.owner_in();
    let team = json!({"team_ref": world.team, "query": "x", "after": "x", "name": "Kim", "star": "board/1", "what": "menu"});
    let mut line = Line::to(&world, &dana);
    for name in [
        "me",
        "providers",
        "people",
        "star",
        "put-away",
        "board",
        "changes",
        "search",
        "me",
    ] {
        line.sends(&format!("/app/api/{name}"), "", &team);
        let (head, _) = line.answer();
        assert!(
            head.starts_with("http/1.1 200") && !head.contains("connection: close"),
            "{name}: {head}"
        );
    }
    let files = example("files");
    let changes: Vec<Value> = files["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|file| !text(file, "path").starts_with("people/"))
        .map(|file| json!({"path": file["path"], "content": file["text"]}))
        .collect();
    world.member("push", json!({"changes": changes}));
    let gzip = "Accept-Encoding: gzip, br\r\n";
    line.sends("/app/api/people", gzip, &team);
    assert!(!line.answer().0.contains("content-encoding"));
    line.sends("/app/api/board", "", &team);
    let (_, plain) = line.answer();
    line.sends("/app/api/board", gzip, &team);
    let (head, packed) = line.answer();
    assert!(plain.len() > 1024, "{} bytes are too few to show it", plain.len());
    assert!(head.contains("content-encoding: gzip"), "{head}");
    let mut read = Vec::new();
    flate2::read::GzDecoder::new(packed.as_slice())
        .read_to_end(&mut read)
        .unwrap();
    assert_eq!(read, plain);
    line.sends("/app/api/invite", gzip, &team);
    let (head, _) = line.answer();
    assert!(
        head.contains("connection: close") && !head.contains("content-encoding"),
        "{head}"
    );
    assert!(line.is_closed());
}

/// Whoever signs in is sent back to the page they were on.
#[test]
fn a_sign_in_goes_back_to_where_it_was_begun() {
    let world = World::new("app-back");
    let mut kim = world.invited("kim");
    let back = format!("/app/{}/board?tag=web", world.team);
    let page = kim.sign_in(&world, "kim", json!({"provider": "google", "back": back}));
    assert_eq!(page.header("location"), Some(back.as_str()));
    // Also when it was stopped, and tried again from the page that said so.
    let what = json!({"provider": "google", "back": back});
    let url = text(&kim.ok(&world, "sign-in", what), "url");
    let state = members(url.split_once('?').unwrap().1)["state"].clone();
    let target = format!("/app/signed-in/google?state={state}&error=access_denied");
    assert_eq!(kim.get(&world, &target).said()["is"], "stopped");
    let page = kim.sign_in(&world, "kim", json!({"provider": "google", "again": true}));
    assert_eq!(page.header("location"), Some(back.as_str()));
    // To no place that is not the app's, and signed in all the same.
    for back in [
        "https://evil.example/app/",
        "//evil.example/app/",
        "/app/../v1/info",
        "",
    ] {
        let page = kim.sign_in(&world, "kim", json!({"provider": "google", "back": back}));
        assert_eq!(page.header("location"), Some("/app/"), "{back}");
        kim.me(&world);
    }
}

#[test]
fn a_server_with_no_sign_in_has_no_app() {
    let scratch = Scratch::new("app-none");
    let server = Server::start(&scratch, &log_arguments("file", &scratch));
    let made = server
        .post(None, "/v1/team/create", &json!({"team_name": "ops"}))
        .1;
    let (credential, team) = (
        text(&made["result"], "credential"),
        text(&made["result"], "team_ref"),
    );
    let body = json!({"team_ref": team});
    for path in ["/app/", "/app/api/me"] {
        let (status, envelope) = server.post(Some(&credential), path, &body);
        assert_eq!(
            (status, envelope["error"]["code"].as_str()),
            (404, Some("not_found")),
            "{path}"
        );
    }
    for path in [
        "/v1/board/open",
        "/v1/board/invite",
        "/v1/board/withdraw",
        "/v1/board/remove",
    ] {
        let (status, envelope) = server.post(Some(&credential), path, &body);
        let reason = envelope["error"]["details"]["reason"].as_str();
        assert_eq!(
            (status, reason),
            (409, Some("app_not_set_up")),
            "{path}: {envelope}"
        );
        assert_eq!(server.post(None, path, &body).0, 401, "{path}");
    }
    let info = server.post(None, "/v1/info", &json!({})).1;
    assert!(!info.to_string().contains("app"), "{info}");
    server.stop();

    std::fs::write(
        scratch.join("app.json"),
        r#"{"address": "http://brigade.example.com", "providers": []}"#,
    )
    .unwrap();
    let mut arguments = log_arguments("file", &scratch);
    arguments.extend([
        "--app-config".to_owned(),
        scratch.join("app.json").display().to_string(),
    ]);
    let refused = Server::try_start(&scratch, &arguments).err().unwrap();
    assert!(
        refused.contains("address is the server's public address"),
        "{refused}"
    );
}

/// A page that is open is told at once who can read the board no more, whoever reads it, and nothing of how that came about.
#[test]
fn an_open_page_is_told_who_is_gone() {
    let world = World::new("app-gone");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let mut lou = world.invited("lou");
    let lous = lou.me(&world)["teams"][0]["person_id"].clone();
    let team = json!({"team_ref": world.team});
    let board = kim.ok(&world, "board", team.clone());
    assert_eq!(board["gone"], json!([]));
    let ask = |of: &Value, wait: u32| json!({"team_ref": world.team, "after": of["cursor"], "sessions": of["sessions"]["name"], "wait_seconds": wait});
    let (mut line, asked) = (Line::to(&world, &kim), ask(&board, 30));
    line.sends("/app/api/changes", "", &asked);
    std::thread::sleep(Duration::from_millis(200));
    dana.ok(
        &world,
        "remove",
        json!({"team_ref": world.team, "person_id": lous}),
    );
    let (_, body) = line.answer();
    let changed: Value = serde_json::from_slice(&body).unwrap();
    let changed = &changed["result"];
    assert_eq!(changed["gone"], json!([lous]), "{changed}");
    assert_eq!(changed["cursor"], board["cursor"], "nothing of the board changed");
    // Who they were stays on the board, and a member's page People says nothing of a removal.
    let board = kim.ok(&world, "board", team.clone());
    let is_lou = |person: &&Value| person["id"] == lous;
    assert!(board["people"].as_array().unwrap().iter().find(is_lou).is_some());
    let people = kim.ok(&world, "people", team);
    assert!(!people.to_string().contains("removed"), "{people}");
    // Nothing is told twice.
    assert_eq!(kim.ok(&world, "changes", ask(changed, 0)).get("gone"), None);
}

/// Sends a file as the app does, in pieces of `long` bytes, and says what the server says it is.
fn uploaded(world: &World, browser: &mut Browser, nth: u32, bytes: &[u8], long: usize) -> Value {
    let mut here = 0;
    loop {
        let piece = &bytes[here..bytes.len().min(here + long)];
        let came = browser.ok(world, "file", piece_of(world, nth, bytes, (here, piece)));
        if let Some(file) = came.get("file") {
            return file.clone();
        }
        here = usize::try_from(came["here"].as_u64().unwrap()).unwrap();
    }
}

fn piece_of(world: &World, nth: u32, whole: &[u8], (at, piece): (usize, &[u8])) -> Value {
    let print: String = ring::digest::digest(&ring::digest::SHA256, whole)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    json!({"team_ref": world.team, "upload": format!("0b5c1a52-7d0e-4c55-9b1e-{nth:012x}"), "size": whole.len(),
           "print": format!("sha256:{print}"), "at": at, "bytes": BASE64.encode(piece)})
}

impl World {
    /// Turns files on for the team.
    fn with_files(&self, owner: &mut Browser) {
        let on = json!({"team_ref": self.team, "name": "files", "is": "everybody"});
        owner.ok(self, "trial", on);
    }

    fn file_at(&self, file: &Value) -> String {
        format!("/app/file/{}?team_ref={}", text(file, "id"), self.team)
    }
}

/// Every answer to a request for a file has these, the refusals too.
fn is_held(page: &Page) {
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("cross-origin-resource-policy", "same-origin"),
        ("content-security-policy", "default-src 'none'; sandbox"),
        ("cache-control", "no-store"),
        ("strict-transport-security", "max-age=31536000"),
    ] {
        assert_eq!(page.header(name), Some(value), "{}", page.head);
    }
}

/// The running server has the files of a space come, by the press that brings it, and whoever is on the team opens one. One that is deleted
/// there is gone here for everybody.
#[test]
fn a_file_of_a_space_comes_with_it_and_goes_with_it() {
    let jira = Jira::start(&["versions"]);
    let bytes = BASE64.decode(a_png(600, 400)).unwrap();
    jira.with(|there| {
        there.files = [("content 1".to_owned(), bytes.clone())].into();
    });
    let world = World::new("app-files-jira");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let is = jira.configured(&world.scratch.join(""));
    let world = with_tool(world, "jira", is);
    world.with_files(&mut dana);
    let on = json!({"team_ref": world.team, "name": "jira", "is": "everybody"});
    dana.ok(&world, "trial", on);
    let space = with_their_code(&mut dana, &world, &jira);
    // It has the size that is said of it there.
    jira.edit(0, "QUAY-4", |fields| {
        let all = fields["attachment"].as_array_mut().unwrap();
        all.retain(|one| one["id"] == "1");
        all[0]["size"] = json!(bytes.len());
    });
    let of = json!({"team_ref": world.team, "tool": "jira", "boards": [space]});
    let look = dana.ok(&world, "look", of);
    assert_eq!(look["beside"]["hangs"]["files"]["comes"], true, "{look}");
    dana.ok(
        &world,
        "bring",
        json!({"team_ref": world.team, "tool": "jira", "readings": look["readings"], "shown": look["beside"]["shown"],
               "answers": {"files": true}}),
    );
    followed(&mut dana, &world);

    let team = json!({"team_ref": world.team});
    let whole = kim.ok(&world, "board", team);
    let mut items = whole["items"].as_array().unwrap().iter();
    let id = text(items.find(|item| item["number"] == 4).unwrap(), "id");
    let until = |browser: &mut Browser, what: &str, is: &dyn Fn(&Value) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let asked = json!({"team_ref": world.team, "id": id});
            let item = browser.ok(&world, "item", asked)["item"].clone();
            if is(&item["files"]) {
                return item;
            }
            assert!(Instant::now() < deadline, "{what}: {item}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let has = until(&mut kim, "the file is here", &|files| files[0]["id"].is_string());
    let file = &has["files"][0];
    assert_eq!(file["name"], "tunnel.png");
    let page = kim.get(&world, &world.file_at(file));
    assert_eq!(page.status, 200);
    is_held(&page);

    // Nobody else says that it is gone for good: a change that does is refused, however long it is, and what comes with it is taken.
    let by_hand = |seq: u32, files: Value, description: &str| {
        let content = json!({"v": 1, "item": id, "seq": seq, "at": "2027-01-01T00:00:00Z", "by": "kim", "files": files,
            "theirs": {"tool": "jira"}, "set": {"description": description}});
        json!({"path": format!("items/{id}/{seq:09}-1767225600000-0000000a.json"), "content": content.to_string()})
    };
    let gone = |id: &Value| json!([{"id": id, "gone": true, "for_good": true}]);
    let (short, long) = (
        by_hand(900, gone(&file["id"]), ""),
        by_hand(901, gone(&file["id"]), &"a ".repeat(100_000)),
    );
    let removed = by_hand(
        902,
        json!([{"id": file["id"], "gone": true}]),
        "As somebody wrote it",
    );
    let after = by_hand(903, gone(&file["id"]), "");
    let pushes = |changes: Value| world.member("push", json!({"changes": changes}));
    let said = pushes(json!([short, removed, long, after]));
    assert_eq!(said["accepted"], json!([removed["path"]]), "{said}");
    let refused = [&short, &long, &after].map(|one| json!({"path": one["path"], "reason": "not_yours"}));
    assert_eq!(said["refused"], json!(refused), "{said}");
    // While the server cannot look, it says nothing of such a change, and the member pushes it again.
    let folder = files_in(&world.scratch.join("data/files"));
    let folder = { folder.iter() }
        .find(|(path, _)| {
            path.file_name()
                .is_some_and(|name| name == text(file, "id").as_str())
        })
        .and_then(|(path, _)| path.parent())
        .unwrap();
    let may = |mode: u32| {
        std::fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap()
    };
    may(0o000);
    let unsaid = pushes(json!([short]));
    may(0o700);
    assert_eq!(
        unsaid,
        json!({"accepted": [], "known": [], "differs": [], "refused": []})
    );
    let item = until(&mut kim, "it is taken off", &|files| files[0].is_null());
    assert_eq!(item["files_gone"][0]["for_good"], Value::Null, "{item}");
    let back = json!({"do": "files", "id": id, "back": [file["id"]]});
    kim.ok(&world, "act", act(&world, 7, back));
    until(&mut kim, "it is back", &|files| files[0]["id"] == file["id"]);
    assert_eq!(kim.get(&world, &world.file_at(file)).status, 200);

    // A file that is not here was marked by the server that the team came from, whoever brings that change.
    let named = json!([{"id": "00000000000000aa", "name": "from-before.txt", "size": 9, "print": file["print"], "there": "77"}]);
    let (named, marked) = (
        by_hand(904, named, ""),
        by_hand(905, gone(&json!("00000000000000aa")), ""),
    );
    assert_eq!(
        pushes(json!([named, marked]))["accepted"],
        json!([named["path"], marked["path"]])
    );
    assert_eq!(pushes(json!([marked]))["known"], json!([marked["path"]]));
    let item = until(&mut kim, "the other is gone", &|files| files[1].is_null());
    assert_eq!(item["files_gone"][0]["for_good"], true, "{item}");
    assert!(!item["history"].to_string().contains("from-before"), "{item}");

    jira.edit(0, "QUAY-4", |fields| fields["attachment"] = json!([]));
    // Whoever has it go on has it be looked at now, and not within a minute.
    for is_paused in [true, false] {
        let pause = json!({"team_ref": world.team, "tool": "jira", "board": space, "is_paused": is_paused});
        dana.ok(&world, "pause", pause);
    }
    let gone = until(&mut kim, "the file is gone", &|files| files[0].is_null());
    // What somebody wrote of it there stays as it was written.
    assert!(!gone["history"].to_string().contains("tunnel.png"), "{gone}");
    assert_eq!(kim.get(&world, &world.file_at(file)).status, 404);
}

/// What a member's machine asks (the contract's section 3g): it has the files that the app has, as long as a work item has them.
#[test]
fn a_session_has_the_files_of_its_team() {
    let world = World::new("app-file-session");
    let mut dana = world.owner_in();
    let ask = |credential: Option<&str>, path: &str, body: &Value| {
        let (status, envelope) = world.server.post(credential, path, body);
        let why = envelope["error"]["details"]["reason"]
            .as_str()
            .unwrap_or_default();
        (status, why.to_owned(), envelope["result"].clone())
    };
    let owner = Some(world.owner.as_str());
    let bytes: Vec<u8> = (0..700_000_u32).map(|n| u8::try_from(n % 251).unwrap()).collect();
    let piece = |at: usize, to: usize| piece_of(&world, 1, &bytes, (at, &bytes[at..to]));
    let read = |id: &str, at: usize| json!({"team_ref": world.team, "file_id": id, "at": at});

    let off = ask(owner, "/v1/file/push", &piece(0, 0));
    assert_eq!((off.0, off.1.as_str()), (409, "files_not_on"));
    let off = ask(owner, "/v1/file/read", &read("0123456789abcdef", 0));
    assert_eq!((off.0, off.1.as_str()), (409, "files_not_on"));
    world.with_files(&mut dana);

    // Whose request it is comes before anything that is wrong with it.
    let other = world.server.post(
        None,
        "/v1/team/create",
        &json!({"team_name": "other", "human_label": "eve"}),
    );
    let eve = text(&other.1["result"], "credential");
    for path in ["/v1/file/push", "/v1/file/read", "/v1/file/missing"] {
        for (who, status) in [
            (None, 401),
            (Some("not-a-credential"), 401),
            (Some(eve.as_str()), 403),
        ] {
            assert_eq!(
                ask(who, path, &json!({"team_ref": world.team})).0,
                status,
                "{path}"
            );
        }
        let status = if path == "/v1/file/missing" { 200 } else { 400 };
        assert_eq!(
            ask(owner, path, &json!({"team_ref": world.team})).0,
            status,
            "{path}"
        );
    }
    let mut large = piece(0, 0);
    large["size"] = json!(25_000_001);
    let refused = ask(owner, "/v1/file/push", &large);
    assert_eq!((refused.0, refused.1.as_str()), (400, "too_large"));

    // A piece that comes twice is there once, and one too far on is told where to begin.
    assert_eq!(ask(owner, "/v1/file/push", &piece(0, 0)).2, json!({"here": 0}));
    for _ in 0..2 {
        assert_eq!(ask(owner, "/v1/file/push", &piece(0, 400_000)).2["here"], 400_000);
    }
    assert_eq!(
        ask(owner, "/v1/file/push", &piece(500_000, 700_000)).2["here"],
        400_000
    );
    let whole = ask(owner, "/v1/file/push", &piece(400_000, 700_000)).2;
    assert_eq!(
        (&whole["here"], &whole["file"]["size"]),
        (&json!(700_000), &json!(700_000))
    );
    assert_eq!(ask(owner, "/v1/file/push", &piece(0, 0)).2, whole);

    // Nobody has it, whoever sent it neither, until a work item does.
    let id = text(&whole["file"], "id");
    assert_eq!(ask(owner, "/v1/file/read", &read(&id, 0)).1, "no_such_file");
    let add = act(&world, 1, json!({"do": "add", "title": "One", "files": []}));
    let item = text(&dana.ok(&world, "act", add)["item"], "id");
    let change = |seq: u32, file: Value| {
        let content = json!({"v": 1, "item": item, "seq": seq, "at": "2026-01-01T00:00:00Z", "by": "dana", "files": [file]});
        let path = format!("items/{item}/{seq:09}-1767225600000-0000000a.json");
        world.member(
            "push",
            json!({"changes": [{"path": path, "content": content.to_string()}]}),
        );
    };
    let print = &whole["file"]["print"];
    change(
        2,
        json!({"id": id, "name": "a.bin", "size": 700_000, "print": print}),
    );
    let (mut came, mut answers) = (Vec::new(), 0);
    while came.len() < bytes.len() {
        let answer = ask(owner, "/v1/file/read", &read(&id, came.len())).2;
        assert_eq!(
            (&answer["file"], &answer["at"]),
            (&whole["file"], &json!(came.len()))
        );
        came.extend(BASE64.decode(text(&answer, "bytes")).unwrap());
        answers += 1;
    }
    assert!(
        came == bytes && answers == 2,
        "{} bytes in {answers} answers",
        came.len()
    );
    assert_eq!(ask(owner, "/v1/file/read", &read(&id, 700_000)).2["bytes"], "");
    assert_eq!(ask(Some(&eve), "/v1/file/read", &read(&id, 0)).0, 403);
    change(3, json!({"id": id, "gone": true}));
    assert_eq!(ask(owner, "/v1/file/read", &read(&id, 0)).1, "no_such_file");
    world.server.stop();
}

/// The files that a team's board had when it moved here come without the hour's bound, for an owner: a list that is made once, and
/// is over when it is empty.
#[test]
fn a_team_that_moves_brings_its_files_in_one_go() {
    let mut world = World::new("app-file-moves");
    world.server.stop();
    let mut arguments = world.arguments.clone();
    for one in ["--file-bytes", "1000", "--hour-files-bytes", "1000"] {
        arguments.push(one.to_owned());
    }
    world.server = Server::start(&world.scratch, &arguments);
    let mut dana = world.owner_in();
    world.with_files(&mut dana);
    let add = act(&world, 1, json!({"do": "add", "title": "One", "files": []}));
    let item = text(&dana.ok(&world, "act", add)["item"], "id");
    let bytes = [7_u8; 900];
    let piece = |nth: u32, id: Option<&str>| {
        let mut piece = piece_of(&world, nth, &bytes, (0, &bytes));
        if let Some(id) = id {
            piece["file_id"] = json!(id);
        }
        piece
    };
    let print = piece(1, None)["print"].clone();
    let names = |seq: u32, ids: &[&str], gone: Option<&str>| {
        let mut files: Vec<Value> = ids
            .iter()
            .map(|id| json!({"id": id, "name": "a.bin", "size": 900, "print": print}))
            .collect();
        files.extend(gone.map(|id| json!({"id": id, "gone": true})));
        let content = json!({"v": 1, "item": item, "seq": seq, "at": "2026-01-01T00:00:00Z", "by": "dana", "files": files});
        let path = format!("items/{item}/{seq:09}-1767225600000-0000000a.json");
        world.member(
            "push",
            json!({"changes": [{"path": path, "content": content.to_string()}]}),
        );
    };
    let [one, two, three, late, dropped, lost] =
        ["a", "b", "c", "d", "e", "f"].map(|digit| format!("{}{digit}", "0".repeat(15)));
    names(2, &[&one, &two, &three, &dropped, &lost], None);

    let push = |who: &str, body: &Value| {
        let (_, envelope) = world.server.post(Some(who), "/v1/file/push", body);
        let why = envelope["error"]["details"]["reason"].as_str();
        why.unwrap_or_default().to_owned()
    };
    let team = json!({"team_ref": world.team});
    let exempt = |who: &str| world.server.ok(who, "/v1/file/missing", &team)["exempt"].clone();
    let join = json!({"team_ref": world.team, "join_secret": world.secret, "human_label": "eve"});
    let joined = world.server.post(None, "/v1/team/join", &join).1;
    let eve = text(&joined["result"], "credential");
    // With no move there is no list, and the hour's bound is everybody's.
    assert_eq!(exempt(&world.owner), Value::Null);
    assert_eq!(push(&world.owner, &piece(1, Some(&one))), "");
    assert_eq!(push(&world.owner, &piece(2, Some(&two))), "files_an_hour");

    world.server.ok(&world.owner, "/v1/team/open-move", &team);
    // It is made by an owner's question, and somebody else is told nothing of it.
    assert_eq!(exempt(&eve), Value::Null);
    assert_eq!(push(&world.owner, &piece(2, Some(&two))), "files_an_hour");
    assert_eq!(exempt(&world.owner), json!(4));
    assert_eq!(push(&world.owner, &piece(2, Some(&two))), "");
    assert_eq!(exempt(&world.owner), json!(3));
    // One that cannot come is off it at an owner's word, and at nobody else's.
    let gives_up = |who: &str| {
        let body = json!({"team_ref": world.team, "cannot_come": [lost]});
        world.server.ok(who, "/v1/file/missing", &body)["exempt"].clone()
    };
    assert_eq!(gives_up(&eve), Value::Null);
    assert_eq!(exempt(&world.owner), json!(3));
    assert_eq!(gives_up(&world.owner), json!(2));
    // One that no work item has any more is off it. What the board has only since then, and what it does not have, is as every file is.
    names(3, &[&late], Some(&dropped));
    assert_eq!(exempt(&world.owner), json!(1));
    assert_eq!(push(&world.owner, &piece(3, Some(&late))), "files_an_hour");
    assert_eq!(push(&world.owner, &piece(4, None)), "files_an_hour");
    // And so is one of the list for somebody who does not own the team.
    assert_eq!(push(&eve, &piece(5, None)), "");
    assert_eq!(push(&eve, &piece(6, Some(&three))), "files_an_hour");

    // It is over when the last one is here, also after a restart and with the move opened again.
    assert_eq!(push(&world.owner, &piece(7, Some(&three))), "");
    let (named, new) = (piece(8, Some(&late)), piece(9, None));
    world.server.stop();
    world.server = Server::start(&world.scratch, &arguments);
    world.server.ok(&world.owner, "/v1/team/open-move", &team);
    let push = |body: &Value| {
        let (_, envelope) = world.server.post(Some(&world.owner), "/v1/file/push", body);
        envelope["error"]["details"]["reason"].clone()
    };
    assert_eq!(
        world.server.ok(&world.owner, "/v1/file/missing", &team),
        json!({"file_ids": [late, lost], "more": false, "exempt": 0})
    );
    // The hour begins anew with the server.
    assert_eq!(push(&named), Value::Null);
    assert_eq!(push(&new), json!("files_an_hour"));
    world.server.stop();
}

/// While a team moves here, a member says too early that a file is gone for good that the move has yet to bring. The server cannot tell so far
/// whether that is so, and the change waits. Once the file is here it is refused, and it is taken once the file cannot come.
#[test]
fn nobody_says_of_a_file_that_it_is_gone_for_good_before_it_has_come() {
    let world = World::new("app-file-early");
    let mut dana = world.owner_in();
    world.with_files(&mut dana);
    let add = act(&world, 1, json!({"do": "add", "title": "One", "files": []}));
    let item = text(&dana.ok(&world, "act", add)["item"], "id");
    let bytes = [7_u8; 900];
    let print = piece_of(&world, 1, &bytes, (0, &bytes))["print"].clone();
    let change = |seq: u32, files: Value| {
        let content = json!({"v": 1, "item": item, "seq": seq, "at": "2026-01-01T00:00:00Z", "by": "dana", "files": files,
            "theirs": {"tool": "jira"}});
        json!({"path": format!("items/{item}/{seq:09}-1767225600000-0000000a.json"), "content": content.to_string()})
    };
    let [one, two, three] = ["a", "b", "c"].map(|digit| format!("{}{digit}", "0".repeat(15)));
    let named =
        [&one, &two, &three].map(|id| json!({"id": id, "name": "a.bin", "size": 900, "print": print}));
    world.member("push", json!({"changes": [change(2, json!(named))]}));
    let join = json!({"team_ref": world.team, "join_secret": world.secret, "human_label": "eve"});
    let eve = text(
        &world.server.post(None, "/v1/team/join", &join).1["result"],
        "credential",
    );
    let team = json!({"team_ref": world.team});
    world.server.ok(&world.owner, "/v1/team/open-move", &team);

    let mark = |seq: u32, id: &str| change(seq, json!([{"id": id, "gone": true, "for_good": true}]));
    let pushes = |who: &str, change: &Value| {
        let body = json!({"team_ref": world.team, "changes": [change, {"path": "no path", "content": "{}"}]});
        let said = world.server.ok(who, "/v1/board/push", &body);
        // What else is in the push is answered as ever.
        assert_eq!(
            said["refused"][0],
            json!({"path": "no path", "reason": "path"}),
            "{said}"
        );
        match (
            said["accepted"][0].is_string(),
            said["refused"][1]["reason"].as_str(),
        ) {
            (true, None) => "taken",
            (false, None) => "waits",
            (false, Some("not_yours")) => "refused",
            _ => panic!("{said}"),
        }
    };
    let (of_one, of_two) = (mark(3, &one), mark(4, &two));
    assert_eq!(pushes(&eve, &of_one), "waits");
    // Also once the owner's machine has asked what is lacking.
    let missing = |body: Value| world.server.ok(&world.owner, "/v1/file/missing", &body)["file_ids"].clone();
    assert_eq!(missing(team.clone()), json!([one, two, three]));
    assert_eq!(pushes(&eve, &of_one), "waits");
    // The files may come after the move's end too.
    world.server.ok(&world.owner, "/v1/team/close-move", &team);
    assert_eq!(pushes(&eve, &of_one), "waits");

    let mut piece = piece_of(&world, 2, &bytes, (0, &bytes));
    piece["file_id"] = json!(one);
    world.server.ok(&world.owner, "/v1/file/push", &piece);
    assert_eq!(pushes(&eve, &of_one), "refused");
    missing(json!({"team_ref": world.team, "cannot_come": [two]}));
    assert_eq!(pushes(&eve, &of_two), "taken");
    // While the team moves, one that is named only now is not on the list, and can come all the same.
    let late = "0".repeat(16);
    world.server.ok(&world.owner, "/v1/team/open-move", &team);
    world.member(
        "push",
        json!({"changes": [change(6, json!([{"id": late, "name": "b.bin", "size": 900, "print": print}]))]}),
    );
    assert_eq!(pushes(&eve, &mark(7, &late)), "waits");
    // Whoever moves the team has the board of the server before, and what that one marked is taken from them at once.
    assert_eq!(pushes(&world.owner, &mark(5, &three)), "taken");

    let whole = dana.ok(&world, "item", json!({"team_ref": world.team, "id": item}))["item"].clone();
    let files = whole["files"].as_array().unwrap().iter();
    let files: Vec<String> = files.map(|file| text(file, "id")).collect();
    assert_eq!(files, [one, late], "{whole}");
    assert_eq!(dana.get(&world, &world.file_at(&whole["files"][0])).status, 200);
    world.server.stop();
}

/// A change that says that a file is gone for good holds up nothing else, whether the team has files on or not. One of a file that is on the
/// disk waits while the operator has files turned off.
#[test]
fn a_file_is_not_gone_for_good_because_files_are_off() {
    let mut world = World::new("app-file-off");
    let mut dana = world.owner_in();
    let add = act(&world, 1, json!({"do": "add", "title": "One"}));
    let item = text(&dana.ok(&world, "act", add)["item"], "id");
    let change = |seq: u32, files: Value| {
        let content = json!({"v": 1, "item": item, "seq": seq, "at": "2026-01-01T00:00:00Z", "by": "dana", "files": files,
            "theirs": {"tool": "jira"}});
        json!({"path": format!("items/{item}/{seq:09}-1767225600000-0000000a.json"), "content": content.to_string()})
    };
    let mark = |seq: u32, id: &str| change(seq, json!([{"id": id, "gone": true, "for_good": true}]));
    let (here, other) = ("00000000000000aa", "00000000000000bb");
    let (plain, of_other) = (change(2, json!([])), mark(3, other));
    let said = world.member("push", json!({"changes": [plain, of_other]}));
    assert_eq!(
        said["accepted"],
        json!([plain["path"], of_other["path"]]),
        "{said}"
    );

    world.with_files(&mut dana);
    let bytes = [7_u8; 900];
    let mut piece = piece_of(&world, 1, &bytes, (0, &bytes));
    let named = json!([{"id": here, "name": "a.bin", "size": 900, "print": piece["print"]}]);
    world.member("push", json!({"changes": [change(4, named)]}));
    piece["file_id"] = json!(here);
    world.server.ok(&world.owner, "/v1/file/push", &piece);
    let refused = json!([{"path": mark(5, here)["path"], "reason": "not_yours"}]);
    let pushes = |world: &World| {
        let said = world.member("push", json!({"changes": [mark(5, here)]}));
        assert_eq!(said["accepted"], json!([]), "{said}");
        said["refused"].clone()
    };
    assert_eq!(pushes(&world), refused);
    // A team that turns them off has them on the disk still.
    let off = json!({"team_ref": world.team, "name": "files", "is": "off"});
    dana.ok(&world, "trial", off);
    assert_eq!(pushes(&world), refused);
    world.server.stop();
    let without = [
        world.arguments.clone(),
        vec!["--files".to_owned(), "off".to_owned()],
    ]
    .concat();
    world.server = Server::start(&world.scratch, &without);
    assert_eq!(pushes(&world), json!([]));
    world.server.stop();
    world.server = Server::start(&world.scratch, &world.arguments);
    assert_eq!(pushes(&world), refused);
    world.server.stop();
}

/// A team that moved here brings its board and not the files on it (the contract's section 3g): the server says which it lacks, and
/// takes the bytes that the board describes and no others.
#[test]
fn a_file_that_the_board_names_already_is_brought_after_it() {
    let world = World::new("app-file-brought");
    let mut dana = world.owner_in();
    world.with_files(&mut dana);
    let owner = Some(world.owner.as_str());
    let ask = |path: &str, body: &Value| {
        let (status, envelope) = world.server.post(owner, path, body);
        let why = envelope["error"]["details"]["reason"]
            .as_str()
            .unwrap_or_default();
        (status, why.to_owned(), envelope["result"].clone())
    };
    let mut items = Vec::new();
    for nth in 1..=2 {
        let add = act(&world, nth, json!({"do": "add", "title": "One", "files": []}));
        items.push(text(&dana.ok(&world, "act", add)["item"], "id"));
    }
    let change = |item: &str, seq: u32, files: Value| {
        let content = json!({"v": 1, "item": item, "seq": seq, "at": "2026-01-01T00:00:00Z", "by": "dana", "files": files});
        let path = format!("items/{item}/{seq:09}-1767225600000-0000000a.json");
        world.member(
            "push",
            json!({"changes": [{"path": path, "content": content.to_string()}]}),
        );
    };
    let bytes: Vec<u8> = (0..700_000_u32).map(|n| u8::try_from(n % 241).unwrap()).collect();
    let (one, two) = ("00000000000000aa", "00000000000000bb");
    let piece = |nth: u32, id: &str, at: usize, to: usize| {
        let mut piece = piece_of(&world, nth, &bytes, (at, &bytes[at..to]));
        piece["file_id"] = json!(id);
        piece
    };
    // Nothing is brought that no work item has.
    assert_eq!(ask("/v1/file/push", &piece(1, one, 0, 0)).1, "no_such_file");
    let print = piece(1, one, 0, 0)["print"].clone();
    let is = |id: &str, print: &Value| json!({"id": id, "name": "a.png", "size": 700_000, "kind": "image/png", "wide": 9, "high": 9, "small": true, "print": print});
    change(&items[0], 2, json!([is(two, &print), is(one, &print)]));

    let missing = |after: &str| {
        ask(
            "/v1/file/missing",
            &json!({"team_ref": world.team, "after": after}),
        )
        .2
    };
    assert_eq!(missing(""), json!({"file_ids": [one, two], "more": false}));
    assert_eq!(missing(one)["file_ids"], json!([two]));
    let mut whole = |id: &str| {
        let asked = json!({"team_ref": world.team, "id": id});
        dana.ok(&world, "item", asked)["item"]["files"].clone()
    };
    for file in whole(&items[0]).as_array().unwrap() {
        assert_eq!(
            (&file["is_away"], &file["small"]),
            (&json!(true), &Value::Null),
            "{file}"
        );
    }

    // Other bytes than the board describes, and a small version, of which it describes none.
    let mut other = piece_of(&world, 1, b"other", (0, b"other"));
    other["file_id"] = json!(one);
    assert_eq!(ask("/v1/file/push", &other).1, "another_file");
    let mut small = piece(1, one, 0, 0);
    small["small"] = json!(true);
    assert_eq!(ask("/v1/file/push", &small).1, "another_file");
    let mut bad = piece(1, one, 0, 0);
    bad["file_id"] = json!("AA");
    assert_eq!(ask("/v1/file/push", &bad).0, 400);
    let mut false_bytes = piece(9, one, 0, 0);
    for at in [0, 350_000] {
        false_bytes["at"] = json!(at);
        false_bytes["bytes"] = json!(BASE64.encode(vec![1_u8; 350_000]));
        let came = ask("/v1/file/push", &false_bytes);
        assert_eq!(came.1, if at == 0 { "" } else { "not_as_sent" });
    }

    // One that is on its way under another upload is in nobody's way.
    assert_eq!(ask("/v1/file/push", &piece(2, one, 0, 10)).2["here"], 10);
    assert_eq!(
        ask("/v1/file/push", &piece(1, one, 0, 400_000)).2["here"],
        400_000
    );
    let came = ask("/v1/file/push", &piece(1, one, 400_000, 700_000)).2;
    assert_eq!(
        (&came["file"]["id"], &came["file"]["print"]),
        (&json!(one), &print)
    );
    // It is here, so whoever else brings it has nothing more to send.
    assert_eq!(ask("/v1/file/push", &piece(2, one, 0, 0)).2, came);
    let read = ask(
        "/v1/file/read",
        &json!({"team_ref": world.team, "file_id": one, "at": 699_990}),
    );
    assert_eq!(read.2["bytes"], json!(BASE64.encode(&bytes[699_990..])));
    assert_eq!(missing("")["file_ids"], json!([two]));
    let files = whole(&items[0]);
    let of = |id: &str| {
        files
            .as_array()
            .unwrap()
            .iter()
            .find(|file| file["id"] == id)
            .unwrap()["is_away"]
            .clone()
    };
    assert_eq!((of(one), of(two)), (Value::Null, json!(true)));

    // Two work items that describe it differently: nobody can say which is true, so nothing is taken.
    change(
        &items[1],
        2,
        json!([is(two, &json!(format!("sha256:{}", "0".repeat(64))))]),
    );
    assert_eq!(ask("/v1/file/push", &piece(3, two, 0, 0)).1, "another_file");
    world.server.stop();
}

#[test]
fn a_file_is_on_a_work_item_for_whoever_reads_the_board() {
    let world = World::new("app-file");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    let html = b"<script>alert(document.cookie)</script>";
    // Nobody has it before the owner turns it on.
    let first = piece_of(&world, 1, html, (0, html));
    assert_eq!(kim.ask(&world, "file", first.clone()).0, 404);
    world.with_files(&mut dana);
    assert!(kim.me(&world)["file_bytes"].as_u64() > Some(1_000_000));
    assert_eq!(Browser::default().ask(&world, "file", first.clone()).0, 401);

    let page = uploaded(&world, &mut kim, 1, html, 10);
    assert_eq!((&page["kind"], &page["size"]), (&json!("text/plain"), &json!(39)));
    // No work item has it: nobody opens it, whoever sent it neither.
    let refused = kim.get(&world, &world.file_at(&page));
    assert_eq!(refused.status, 404);
    is_held(&refused);

    let mut picture = BASE64.decode(a_png(64, 40)).unwrap();
    picture.resize(700_000, 7);
    let shot = uploaded(&world, &mut kim, 2, &picture, 300_000);
    assert_eq!(
        (&shot["kind"], &shot["wide"], &shot["high"]),
        (&json!("image/png"), &json!(64), &json!(64))
    );
    let files = json!([{"id": page["id"], "name": "../a \"note\".html"}, {"id": shot["id"], "name": "shot.png", "size": 1, "kind": "text/html"}]);
    let add = act(&world, 1, json!({"do": "add", "title": "One", "files": files}));
    let added = kim.ok(&world, "act", add.clone());
    let id = text(&added["item"], "id");
    let item = |browser: &mut Browser| {
        browser.ok(&world, "item", json!({"team_ref": world.team, "id": id}))["item"].clone()
    };
    let has = item(&mut dana)["files"].clone();
    assert_eq!(
        (&has[0]["name"], &has[1]["name"]),
        (&json!("a \"note\".html"), &json!("shot.png"))
    );
    assert_eq!(
        (&has[1]["size"], &has[1]["kind"]),
        (&json!(700_000), &json!("image/png"))
    );

    // What runs in a browser is given as a download, whatever anybody says that it is.
    let given = dana.get(&world, &world.file_at(&page));
    assert_eq!((given.status, given.body.as_bytes()), (200, html.as_slice()));
    is_held(&given);
    assert_eq!(given.header("content-type"), Some("application/octet-stream"));
    assert_eq!(
        given.header("content-disposition"),
        Some("attachment; filename=\"a _note_.html\"; filename*=UTF-8''a%20%22note%22.html")
    );
    let given = dana.get(&world, &world.file_at(&shot));
    is_held(&given);
    assert_eq!(
        (given.header("content-type"), given.header("content-length")),
        (Some("image/png"), Some("700000"))
    );
    assert!(
        given
            .header("content-disposition")
            .unwrap()
            .starts_with("inline; ")
    );
    // All of its bytes, and the next answer on the same connection.
    let mut line = Line::to(&world, &dana);
    let ask = format!("GET {} HTTP/1.1\r\n{}\r\n", world.file_at(&shot), line.head);
    line.write("the picture", ask.as_bytes());
    assert_eq!(line.answer().1, picture);

    // Whoever is not of the team has none of it, and neither does an address that names no file.
    assert_eq!(Browser::default().get(&world, &world.file_at(&page)).status, 401);
    for address in ["", "../../record.key", "%2e%2e", "0000000000000001", "mark"] {
        let refused = dana.get(&world, &format!("/app/file/{address}?team_ref={}", world.team));
        assert_eq!(refused.status, 404, "{address}");
        is_held(&refused);
    }
    assert_eq!(
        dana.get(&world, &format!("/app/file/{}", text(&shot, "id")))
            .status,
        400
    );

    // Taken away it is gone for everybody at once, and comes back as it was.
    let change = |nth: u32, member: &str| {
        let mut change = json!({"do": "files", "id": id});
        change[member] = json!([page["id"]]);
        act(&world, nth, change)
    };
    dana.ok(&world, "act", change(2, "remove"));
    assert_eq!(kim.get(&world, &world.file_at(&page)).status, 404);
    assert_eq!(item(&mut kim)["files_gone"][0]["name"], "a \"note\".html");
    kim.ok(&world, "act", change(3, "back"));
    assert_eq!(kim.get(&world, &world.file_at(&page)).body.as_bytes(), html);
    let unknown = act(
        &world,
        4,
        json!({"do": "comment", "id": id, "text": "See.", "files": [{"id": "0000000000000001", "name": "x"}]}),
    );
    let (status, refused) = kim.ask(&world, "act", unknown);
    assert_eq!(
        (status, &refused["message"]),
        (
            404,
            &json!("The file is not on the server any more. Add it again.")
        )
    );
    // The act that made the work item is done once, also when its answer was lost.
    assert_eq!(kim.ok(&world, "act", add)["item"]["id"], json!(id));
    assert!(!world.log().contains("note"), "{}", world.log());
}

/// What no work item has goes after its nights, what one has stays, and a team that is removed takes its files along.
#[test]
fn files_go_when_no_work_item_has_them_and_with_their_team() {
    let mut world = World::new("app-file-nights");
    let (mut dana, mut kim) = (world.owner_in(), world.invited("kim"));
    world.with_files(&mut dana);
    let kept = uploaded(&world, &mut kim, 1, b"kept", 9);
    let left = uploaded(&world, &mut kim, 2, b"left", 9);
    let files = json!([{"id": kept["id"], "name": "kept.txt"}]);
    kim.ok(
        &world,
        "act",
        act(&world, 1, json!({"do": "add", "title": "One", "files": files})),
    );
    world.server.kill_in_place();
    // Thirty nights later, with a server that starts then.
    let folder = std::fs::read_dir(world.scratch.join("data/files"))
        .unwrap()
        .flatten();
    let folder = folder.map(|one| one.path()).find(|path| path.is_dir()).unwrap();
    let nights = json!({text(&kept, "id"): 30, text(&left, "id"): 30});
    std::fs::write(folder.join("nights.json"), nights.to_string()).unwrap();
    std::fs::write(world.scratch.join("data/files/night"), "1").unwrap();
    world.server = Server::start(&world.scratch, &world.arguments);
    let from = Instant::now();
    while folder.join(text(&left, "id")).exists() {
        assert!(from.elapsed() < Duration::from_secs(60), "{}", world.log());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(kim.get(&world, &world.file_at(&kept)).body, "kept");

    let World {
        server,
        scratch,
        team,
        ..
    } = world;
    server.stop();
    let (status, said) = common::remove_team(&scratch.join("data"), &log_arguments("file", &scratch), &team);
    assert_eq!(status, Some(0), "{said}");
    assert!(!folder.exists());
}

/// Right before an owner has files go to Trello, whichever way they say it, those that are here already are noted: also one from a machine
/// whose clock is ahead, whose date says that it was added after that.
#[test]
fn a_file_with_a_date_ahead_of_an_owners_yes_stays_here() {
    let trello = Trello::start();
    let world = World::new("app-files-ahead");
    let mut dana = world.owner_in();
    let board = trello.with(|there| {
        there.writes = true;
        let board = there.add("ferry-app", "Ferry app", KIM);
        for number in [12, 41] {
            let card = there.numbered(&board, number);
            there.set(&board, &card, KIM, "badges", json!({"attachments": 0}));
        }
        board
    });
    let world = with_trello(world, &trello, &json!({}));
    let team = json!({"team_ref": world.team});
    let with = |more: Value| {
        let mut all = json!({"team_ref": world.team, "board": board, "boards": [board]});
        for (name, is) in more.as_object().unwrap() {
            all[name] = is.clone();
        }
        all
    };
    let trial = |name: &str, is: &str| with(json!({"name": name, "is": is, "goes_to": [board]}));
    dana.ok(&world, "trial", trial("trello", "everybody"));
    dana.ok(&world, "trial", trial("files", "everybody"));
    dana.ok(&world, "from-trello", team.clone());
    let look = dana.ok(&world, "look", with(json!({})));
    let bring = json!({"team_ref": world.team, "readings": look["readings"]});
    dana.ok(&world, "bring", bring);
    followed(&mut dana, &world);
    let whole = dana.ok(&world, "board", team);
    let items = whole["items"].as_array().unwrap();
    let id = text(items.iter().find(|item| item["number"] == 41).unwrap(), "id");
    let hang = || {
        trello.with(|there| {
            let card = there.numbered(&board, 41);
            let all = there.boards[&board]["cards"].as_array().unwrap().iter();
            let its = all.clone().find(|one| one["id"] == json!(card)).unwrap();
            let its = its["attachments"].as_array().cloned().unwrap_or_default();
            its.iter().map(|one| text(one, "name")).collect::<Vec<_>>()
        })
    };

    let mut went = Vec::new();
    let writes = |is: bool| ("write-back", with(json!({"is_on": is, "with_files": is})));
    let says = |says: &str| ("files-come", with(json!({"says": says})));
    let rounds = [
        (writes(false), writes(true)),
        (says("no"), says("both")),
        (
            ("trial", trial("files", "off")),
            ("trial", trial("files", "everybody")),
        ),
    ];
    let now = || std::time::SystemTime::now();
    // What is uploaded, each with a number of its own.
    let mut number = 0_u32;
    for (nth, (off, on)) in (1_u32..).zip(rounds) {
        // The owner's yes has to come before the date. Where the machine was too slow for that, the round shows nothing, and it is
        // made again with a file whose date is twice as far ahead.
        let mut ahead = Duration::from_secs(4);
        let date = loop {
            number += 1;
            let bytes = format!("early {number}");
            let mut file = uploaded(&world, &mut dana, number, bytes.as_bytes(), 100);
            dana.ok(&world, off.0, off.1.clone());
            let date = now() + ahead;
            let nanos = date.duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let at = brigade_core::time::Timestamp(i64::try_from(nanos).unwrap()).rfc3339();
            file["name"] = json!(format!("early-{number}.txt"));
            let seq = 50 + number;
            let content = json!({"v": 1, "item": id, "seq": seq, "at": at, "by": "sam", "files": [file]});
            let path = format!("items/{id}/{seq:09}-1767225600000-{number:08x}.json");
            world.member(
                "push",
                json!({"changes": [{"path": path, "content": content.to_string()}]}),
            );
            dana.ok(&world, on.0, on.1.clone());
            if now() < date {
                break date;
            }
            ahead *= 2;
            assert!(
                ahead <= Duration::from_secs(64),
                "round {nth}: never was the owner's yes there before the file's date, so this shows nothing"
            );
        };
        // Its date is over by then.
        let over = date + Duration::from_secs(1);
        std::thread::sleep(over.duration_since(now()).unwrap_or_default());
        number += 1;
        let bytes = format!("late {number}");
        let late = uploaded(&world, &mut dana, number, bytes.as_bytes(), 100);
        let name = format!("late-{nth}.txt");
        let files = json!([{"id": late["id"], "name": name}]);
        let added = json!({"do": "files", "id": id, "add": files});
        dana.ok(&world, "act", act(&world, nth, added));
        went.push(name);
        let deadline = Instant::now() + Duration::from_secs(60);
        while hang().len() < went.len() {
            assert!(Instant::now() < deadline, "round {nth}: {:?}", hang());
            std::thread::sleep(Duration::from_millis(50));
        }
        went.sort();
        let mut hang = hang();
        hang.sort();
        assert_eq!(hang, went, "round {nth}");
    }

    // With Trello off its page is not there, and the owner reads at the switch how many of them stay there.
    dana.ok(&world, "trial", trial("trello", "off"));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let all = dana.ok(&world, "trials", json!({"team_ref": world.team}));
        let all = all["trials"].as_array().unwrap();
        let sends = &all.iter().find(|one| one["name"] == "trello").unwrap()["sends_to"];
        assert_eq!(
            (&sends[0]["id"], sends.as_array().unwrap().len()),
            (&json!(board), 1)
        );
        if sends[0]["went"] == 3 {
            break;
        }
        assert!(Instant::now() < deadline, "{sends}");
        std::thread::sleep(Duration::from_millis(50));
    }
}
