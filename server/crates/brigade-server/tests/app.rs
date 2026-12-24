//! The board's app over HTTP: a link, a sign-in with a provider, and what a browser that is signed in may ask.
//!
//! The provider is a stand-in on this machine. It answers what Google and Microsoft answer, signs its tokens with a
//! key of `testdata/app`, and gives a code for whom the test says signed in. The rules of who is let in have their own
//! tests in `brigade-core`; these hold that a browser meets them, and that nobody passes with a token that is not
//! theirs.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::rsa::PublicKeyComponents;
use ring::signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

#[allow(dead_code, reason = "shared with tests that need more of it")]
mod common;
#[allow(dead_code, reason = "shared with the gateways' tests")]
#[path = "common/standin.rs"]
mod standin;

use common::{Scratch, Server, log_arguments, text};
use standin::{Asked, Said, StandIn};

const TENANT: &str = "11111111-1111-1111-1111-111111111111";
const PERSONAL: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
const SECRET: &str = "a-client-secret-for-tests";

/// The members of a query or a form.
fn members(text: &str) -> BTreeMap<String, String> {
    let decoded = |text: &str| {
        let mut bytes = Vec::new();
        let mut rest = text.as_bytes();
        while let [byte, after @ ..] = rest {
            if *byte == b'%' {
                bytes.push(u8::from_str_radix(std::str::from_utf8(&after[..2]).unwrap(), 16).unwrap());
                rest = &after[2..];
            } else {
                bytes.push(*byte);
                rest = after;
            }
        }
        String::from_utf8(bytes).unwrap()
    };
    text.split('&')
        .map(|member| {
            let (name, value) = member.split_once('=').unwrap();
            (name.to_owned(), decoded(value))
        })
        .collect()
}

fn key(name: &str) -> RsaKeyPair {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/app");
    RsaKeyPair::from_pkcs8(&std::fs::read(dir.join(name)).unwrap()).unwrap()
}

fn token(of: &RsaKeyPair, claims: &Value) -> String {
    let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let signed = format!("{}.{}", part(&json!({"alg": "RS256", "kid": "k1"})), part(claims));
    let mut signature = vec![0; of.public_key().modulus_len()];
    of.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        signed.as_bytes(),
        &mut signature,
    )
    .unwrap();
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// What the stand-in knows of the codes it gave: what a browser asked with, and the token's claims.
type Codes = Arc<Mutex<BTreeMap<String, (BTreeMap<String, String>, Value, &'static str)>>>;

/// Both providers, on one address each.
fn provider(codes: &Codes, microsoft: bool) -> StandIn {
    let codes = Arc::clone(codes);
    let public = PublicKeyComponents::<Vec<u8>>::from(key("signing-key.der").public_key());
    StandIn::start(move |asked: &Asked| {
        let origin = format!("http://{}", asked.header("host").unwrap());
        let path = asked.target().split('?').next().unwrap().to_owned();
        if path.ends_with("/.well-known/openid-configuration") {
            Said::json(
                200,
                &json!({"issuer": origin, "authorization_endpoint": format!("{origin}/authorize"),
                        "token_endpoint": format!("{origin}/token"), "jwks_uri": format!("{origin}/keys")}),
            )
        } else if path == "/keys" {
            let mut key = json!({"kid": "k1", "kty": "RSA", "use": "sig",
                                 "n": URL_SAFE_NO_PAD.encode(&public.n), "e": URL_SAFE_NO_PAD.encode(&public.e)});
            if microsoft {
                key["issuer"] = json!(format!("{origin}/{{tenantid}}/v2.0"));
            }
            Said::json(200, &json!({"keys": [key]}))
        } else if path == "/token" {
            let form = members(asked.body());
            // A code is good once, for whoever asked for it.
            let Some((of, claims, signer)) = codes.lock().unwrap().remove(&form["code"]) else {
                return Said::json(400, &json!({"error": "invalid_grant"}));
            };
            let challenge = URL_SAFE_NO_PAD.encode(digest(&SHA256, form["code_verifier"].as_bytes()));
            if form["client_secret"] != SECRET {
                return Said::json(401, &json!({"error": "invalid_client"}));
            }
            if challenge != of["code_challenge"]
                || form["redirect_uri"] != of["redirect_uri"]
                || form["client_id"] != of["client_id"]
                || form["grant_type"] != "authorization_code"
            {
                return Said::json(400, &json!({"error": "invalid_grant"}));
            }
            Said::json(
                200,
                &json!({"id_token": token(&key(signer), &claims), "access_token": "not-kept"}),
            )
        } else {
            Said::json(404, &json!({}))
        }
    })
}

struct World {
    server: Server,
    scratch: Scratch,
    arguments: Vec<String>,
    /// The address people know the server by, which is not where a test reaches it.
    address: &'static str,
    codes: Codes,
    google: StandIn,
    microsoft: StandIn,
    owner: String,
    team: String,
}

/// A browser: its cookies, and what it does.
#[derive(Default)]
struct Browser {
    cookies: BTreeMap<String, String>,
}

struct Page {
    status: u16,
    head: String,
    body: String,
}

impl Page {
    fn header(&self, name: &str) -> Option<&str> {
        let mut lines = self.head.lines().filter_map(|line| line.split_once(": "));
        lines
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }
}

impl Browser {
    fn send(
        &mut self,
        world: &World,
        method: &str,
        target: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Page {
        let authority = world.server.url.strip_prefix("http://").unwrap();
        let mut request = format!(
            "{method} {target} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if !self.cookies.is_empty() {
            let cookies: Vec<String> = self
                .cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            request.push_str(&format!("Cookie: {}\r\n", cookies.join("; ")));
        }
        request.push_str("\r\n");
        request.push_str(body);
        let mut stream = TcpStream::connect(authority).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        for line in head.lines() {
            let Some((name, set)) = line.split_once(": ") else {
                continue;
            };
            if !name.eq_ignore_ascii_case("set-cookie") {
                continue;
            }
            for must in ["; Path=/", "; Secure", "; HttpOnly", "; SameSite=Lax"] {
                assert!(set.contains(must), "{set}");
            }
            let (name, value) = set.split(';').next().unwrap().split_once('=').unwrap();
            assert!(name.starts_with("__Host-"), "{name}");
            if set.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        Page {
            status: head.split(' ').nth(1).unwrap().parse().unwrap(),
            head: head.to_owned(),
            body: body.to_owned(),
        }
    }

    fn get(&mut self, world: &World, target: &str) -> Page {
        self.send(world, "GET", target, &[], "")
    }

    /// Asks as the app's page asks.
    fn ask(&mut self, world: &World, name: &str, body: Value) -> (u16, Value) {
        let headers = [("Origin", world.address), ("Brigade-App", "1")];
        let page = self.send(
            world,
            "POST",
            &format!("/app/api/{name}"),
            &headers,
            &body.to_string(),
        );
        let envelope = page.json();
        let member = if envelope["ok"] == true { "result" } else { "error" };
        (page.status, envelope[member].clone())
    }

    fn ok(&mut self, world: &World, name: &str, body: Value) -> Value {
        let (status, result) = self.ask(world, name, body);
        assert_eq!(status, 200, "{name}: {result}");
        result
    }

    /// Goes to the provider and is sent back by it, with a token that says what `claims` makes of it.
    fn at_the_provider(&mut self, world: &World, url: &str, who: &str, change: impl Fn(&mut Value)) -> Page {
        self.at_the_provider_signed(world, url, who, "signing-key.der", change)
    }

    fn at_the_provider_signed(
        &mut self,
        world: &World,
        url: &str,
        who: &str,
        signer: &'static str,
        change: impl Fn(&mut Value),
    ) -> Page {
        let (endpoint, query) = url.split_once('?').unwrap();
        let of = members(query);
        assert_eq!(
            (of["response_type"].as_str(), of["code_challenge_method"].as_str()),
            ("code", "S256")
        );
        assert_eq!(of["scope"], "openid profile email");
        let origin = endpoint.strip_suffix("/authorize").unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let mut claims = json!({"aud": of["client_id"], "exp": now + 3600, "nonce": of["nonce"], "name": who,
                                "email": format!("{who}@example.com")});
        if origin == world.google.url {
            claims["iss"] = json!(origin);
            claims["sub"] = json!(format!("id of {who}"));
        } else {
            claims["iss"] = json!(format!("{origin}/{TENANT}/v2.0"));
            claims["tid"] = json!(TENANT);
            claims["oid"] = json!(format!("id of {who}"));
        }
        change(&mut claims);
        let code = format!("code-{who}-{}", of["state"]);
        let back = of["redirect_uri"].strip_prefix(world.address).unwrap().to_owned();
        let state = of["state"].clone();
        world
            .codes
            .lock()
            .unwrap()
            .insert(code.clone(), (of, claims, signer));
        self.get(world, &format!("{back}?state={state}&code={code}"))
    }

    fn sign_in(&mut self, world: &World, who: &str, what: Value) -> Page {
        let url = text(&self.ok(world, "sign-in", what), "url");
        self.at_the_provider(world, &url, who, |_| {})
    }

    fn me(&mut self, world: &World) -> Value {
        self.ok(world, "me", json!({}))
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

/// What a link has after its `#`.
fn secret_of(link: &str) -> Value {
    json!(link.split_once('#').unwrap().1)
}

impl World {
    fn new(name: &str) -> Self {
        let scratch = Scratch::new(name);
        let codes = Codes::default();
        let (google, microsoft) = (provider(&codes, false), provider(&codes, true));
        let address = "https://brigade.example.com";
        std::fs::write(scratch.path("secret"), format!("{SECRET}\n")).unwrap();
        let config = json!({"address": address, "providers": [
            {"name": "google", "client_id": "us-at-google", "client_secret_file": scratch.path("secret"),
             "stand_in": google.url},
            {"name": "microsoft", "client_id": "us-at-microsoft", "client_secret_file": scratch.path("secret"),
             "client_secret_ends": "2000-01-01", "stand_in": microsoft.url},
        ]});
        std::fs::write(scratch.path("app.json"), config.to_string()).unwrap();
        let mut arguments = log_arguments("file", &scratch);
        arguments.extend([
            "--app-config".to_owned(),
            scratch.path("app.json").display().to_string(),
        ]);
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
            address,
            codes,
            google,
            microsoft,
            owner: text(made, "credential"),
            team: text(made, "team_ref"),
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

    /// A person who was invited and signed in.
    fn invited(&self, who: &str) -> Browser {
        let link = text(&self.member("invite", json!({"name": who})), "link");
        let mut browser = Browser::default();
        let page = browser.sign_in(self, who, json!({"provider": "google", "link": secret_of(&link)}));
        assert_eq!(
            (page.status, page.header("location")),
            (303, Some("/app/")),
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
            (303, Some("/app/")),
            "{}",
            page.body
        );
        browser
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.scratch.path("stderr")).unwrap()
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

    let page = kim.sign_in(&world, "kim", what.clone());
    assert_eq!(
        (page.status, page.header("location")),
        (303, Some("/app/")),
        "{}",
        page.body
    );
    let me = kim.me(&world);
    assert_eq!(
        me["account"],
        json!({"provider": "google", "name": "kim", "address": "kim@example.com"})
    );
    assert_eq!(me["teams"][0]["name"], "Kim Lee");
    assert_eq!(me["teams"][0]["owner"], false);

    // Used twice: by the next one it lets nobody in, before the provider is asked and after.
    let (status, error) = Browser::default().ask(&world, "sign-in", what);
    assert_eq!(
        (status, error["details"]["reason"].as_str()),
        (409, Some("link_ended")),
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
    other.is_signed_out(&world);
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
    assert!(page.body.contains("lets nobody in"), "{}", page.body);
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
    let issuer = format!("{}/{PERSONAL}/v2.0", world.microsoft.url);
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
    std::fs::write(world.scratch.path("secret"), "replaced").unwrap();
    let page = Browser::default().sign_in(&world, "kim", json!({"provider": "google"}));
    assert_eq!(page.status, 503);
    assert!(
        page.body.contains("does not take this server&#39;s own secret")
            || page.body.contains("own secret any more"),
        "{}",
        page.body
    );
    // And the new one is used without a restart.
    std::fs::write(world.scratch.path("secret"), SECRET).unwrap();
    assert_eq!(
        Browser::default()
            .sign_in(&world, "kim", json!({"provider": "google"}))
            .status,
        303
    );
    // A file that holds nothing, or is not there, is not told as the provider's refusal of the one before.
    std::fs::write(world.scratch.path("secret"), "\n").unwrap();
    for _ in 0..2 {
        let page = Browser::default().sign_in(&world, "kim", json!({"provider": "google"}));
        assert_eq!(page.status, 503);
        assert!(page.body.contains("did not confirm who you are"), "{}", page.body);
        let _ = std::fs::remove_file(world.scratch.path("secret"));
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
    assert_eq!(page.header("location"), Some("/app/#added"), "{}", page.body);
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
    assert_eq!(page.header("location"), Some("/app/#already-in"));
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
    kim.is_signed_out(&world);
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
        kim.send(&world, "POST", "/app/api/board", &headers, "{}").status,
        404
    );
    assert_eq!(
        kim.send(&world, "POST", "/app/api/me", &headers, "[]").status,
        400
    );
    for path in [
        "/app/",
        "/app/join",
        "/app/app.js",
        "/app/home.js",
        "/app/join.js",
        "/app/app.css",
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
    assert_eq!(kim.get(&world, "/app/nothing").status, 404);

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
    let data = std::fs::read_dir(world.scratch.path("data")).unwrap();
    assert!(data.count() > 0);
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
        scratch.path("app.json"),
        r#"{"address": "http://brigade.example.com", "providers": []}"#,
    )
    .unwrap();
    let mut arguments = log_arguments("file", &scratch);
    arguments.extend([
        "--app-config".to_owned(),
        scratch.path("app.json").display().to_string(),
    ]);
    let refused = Server::try_start(&scratch, &arguments).err().unwrap();
    assert!(
        refused.contains("address is the server's public address"),
        "{refused}"
    );
}
