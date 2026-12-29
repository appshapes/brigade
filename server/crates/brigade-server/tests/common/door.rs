//! Who comes to the board's app in a test: the two providers, which are stand-ins on this machine, and a browser that
//! signs in with one of them.
//!
//! A stand-in answers what Google and Microsoft answer, signs its tokens with a key of `testdata/app`, and gives a code
//! for whom the test says signed in.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::rsa::PublicKeyComponents;
use ring::signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

use crate::common::{Scratch, text};
use crate::standin::{Asked, Said, StandIn};

/// The tenant that everybody at the stand-in for Microsoft is in.
const TENANT: &str = "11111111-1111-1111-1111-111111111111";
pub const SECRET: &str = "a-client-secret-for-tests";

/// The address people know the server by, which is not where a test reaches it.
pub const ADDRESS: &str = "https://brigade.example.com";

/// The members of a query or a form.
pub fn members(text: &str) -> BTreeMap<String, String> {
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

pub fn key(name: &str) -> RsaKeyPair {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/app");
    RsaKeyPair::from_pkcs8(&std::fs::read(dir.join(name)).unwrap()).unwrap()
}

pub fn token(of: &RsaKeyPair, claims: &Value) -> String {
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
pub type Codes = Arc<Mutex<BTreeMap<String, (BTreeMap<String, String>, Value, &'static str)>>>;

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
/// The two providers a server asks.
pub struct Providers {
    pub codes: Codes,
    pub google: StandIn,
    pub microsoft: StandIn,
}

impl Providers {
    pub fn start() -> Self {
        let codes = Codes::default();
        let (google, microsoft) = (provider(&codes, false), provider(&codes, true));
        Self {
            codes,
            google,
            microsoft,
        }
    }

    /// Writes the app's configuration into `scratch`, and returns the arguments that a server reads it with.
    pub fn configured(&self, scratch: &Scratch) -> Vec<String> {
        std::fs::write(scratch.path("secret"), format!("{SECRET}\n")).unwrap();
        let config = json!({"address": ADDRESS, "providers": [
            {"name": "google", "client_id": "us-at-google", "client_secret_file": scratch.path("secret"),
             "stand_in": self.google.url},
            {"name": "microsoft", "client_id": "us-at-microsoft", "client_secret_file": scratch.path("secret"),
             "client_secret_ends": "2000-01-01", "stand_in": self.microsoft.url},
        ]});
        std::fs::write(scratch.path("app.json"), config.to_string()).unwrap();
        vec![
            "--app-config".to_owned(),
            scratch.path("app.json").display().to_string(),
        ]
    }
}

/// Where a browser goes: a running server, and the providers it asks.
pub trait Site {
    /// Where the test reaches the server.
    fn url(&self) -> &str;
    /// Whom it asks who somebody is.
    fn providers(&self) -> &Providers;
}

/// A browser: its cookies, and what it does.
#[derive(Default)]
pub struct Browser {
    pub cookies: BTreeMap<String, String>,
}

pub struct Page {
    pub status: u16,
    pub head: String,
    pub body: String,
}

impl Page {
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut lines = self.head.lines().filter_map(|line| line.split_once(": "));
        lines
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    /// What the page before the board is told.
    pub fn said(&self) -> Value {
        let (_, after) = self.body.split_once("name=\"brigade-door\" content=\"").unwrap();
        let said = after.split('"').next().unwrap();
        serde_json::from_str(&said.replace("&quot;", "\"").replace("&amp;", "&")).unwrap()
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }
}

impl Browser {
    pub fn send(
        &mut self,
        site: &impl Site,
        method: &str,
        target: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Page {
        let authority = site.url().strip_prefix("http://").unwrap();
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
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        // A picture is no text, and nothing here reads one.
        let answer = String::from_utf8_lossy(&answer);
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

    pub fn get(&mut self, site: &impl Site, target: &str) -> Page {
        self.send(site, "GET", target, &[], "")
    }

    /// Asks as the app's page asks.
    pub fn ask(&mut self, site: &impl Site, name: &str, body: Value) -> (u16, Value) {
        let headers = [("Origin", ADDRESS), ("Brigade-App", "1")];
        let page = self.send(
            site,
            "POST",
            &format!("/app/api/{name}"),
            &headers,
            &body.to_string(),
        );
        let envelope = page.json();
        let member = if envelope["ok"] == true { "result" } else { "error" };
        (page.status, envelope[member].clone())
    }

    pub fn ok(&mut self, site: &impl Site, name: &str, body: Value) -> Value {
        let (status, result) = self.ask(site, name, body);
        assert_eq!(status, 200, "{name}: {result}");
        result
    }

    /// Has an act taken while members push, as the app's page does: one that met too many pushes is refused as
    /// `unavailable` and to be sent again, and is then sent again as it was, under the same id. Every try of the
    /// server's that comes to nothing has met another push, so there are never more such answers than `pushes`.
    pub fn taken(&mut self, site: &impl Site, pushes: usize, body: &Value) -> Value {
        let mut last = Value::Null;
        for _ in 0..=pushes {
            let (status, answer) = self.ask(site, "act", body.clone());
            if status != 503 || answer["code"] != "unavailable" || answer["retryable"] != true {
                assert_eq!(status, 200, "act: {answer}");
                return answer;
            }
            last = answer;
        }
        panic!("an act was refused more often than there were pushes: {last}");
    }

    /// Goes to the provider and is sent back by it, with a token that says what `claims` makes of it.
    pub fn at_the_provider(
        &mut self,
        site: &impl Site,
        url: &str,
        who: &str,
        change: impl Fn(&mut Value),
    ) -> Page {
        self.at_the_provider_signed(site, url, who, "signing-key.der", change)
    }

    pub fn at_the_provider_signed(
        &mut self,
        site: &impl Site,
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
        if origin == site.providers().google.url {
            claims["iss"] = json!(origin);
            claims["sub"] = json!(format!("id of {who}"));
        } else {
            claims["iss"] = json!(format!("{origin}/{TENANT}/v2.0"));
            claims["tid"] = json!(TENANT);
            claims["oid"] = json!(format!("id of {who}"));
        }
        change(&mut claims);
        let code = format!("code-{who}-{}", of["state"]);
        let back = of["redirect_uri"].strip_prefix(ADDRESS).unwrap().to_owned();
        let state = of["state"].clone();
        site.providers()
            .codes
            .lock()
            .unwrap()
            .insert(code.clone(), (of, claims, signer));
        self.get(site, &format!("{back}?state={state}&code={code}"))
    }

    pub fn sign_in(&mut self, site: &impl Site, who: &str, what: Value) -> Page {
        let url = text(&self.ok(site, "sign-in", what), "url");
        self.at_the_provider(site, &url, who, |_| {})
    }

    pub fn me(&mut self, site: &impl Site) -> Value {
        self.ok(site, "me", json!({}))
    }
}

/// What a link has after its `#`.
pub fn secret_of(link: &str) -> Value {
    json!(link.split_once('#').unwrap().1)
}

/// A picture as the server reads one: the head of a PNG of this many pixels on each side, and this many bytes after it. In
/// base64, as a page sends it.
pub fn a_png(side: u32, more: usize) -> String {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend(side.to_be_bytes());
    bytes.extend(side.to_be_bytes());
    bytes.resize(bytes.len() + more, 7);
    STANDARD.encode(bytes)
}
