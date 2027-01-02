//! The app's configuration: one JSON file the operator names with `--app-config`.
//!
//! A server with no such file serves no app, and keeps the boards all the same. The file names each secret by the
//! path of a file that holds it, as the gateways' does.
//!
//! ```json
//! {
//!   "address": "https://brigade.example.com",
//!   "providers": [
//!     {
//!       "name": "google",
//!       "client_id": "….apps.googleusercontent.com",
//!       "client_secret_file": "/etc/brigade/google-client-secret"
//!     },
//!     {
//!       "name": "microsoft",
//!       "client_id": "00000000-0000-0000-0000-000000000000",
//!       "client_secret_file": "/etc/brigade/microsoft-client-secret",
//!       "client_secret_ends": "2027-12-01",
//!       "organization": "11111111-1111-1111-1111-111111111111"
//!     }
//!   ],
//!   "trello": {
//!     "mail_address": "brigade@example.com",
//!     "api_key_file": "/etc/brigade/trello-api-key",
//!     "token_file": "/etc/brigade/trello-token",
//!     "api_secret_file": "/etc/brigade/trello-api-secret"
//!   },
//!   "jira": {
//!     "site": "strait-ferries.atlassian.net",
//!     "client_id": "…",
//!     "client_secret_file": "/etc/brigade/jira-client-secret"
//!   }
//! }
//! ```
//!
//! `trello` is the server's own account at Trello, for a server whose teams may bring a board from there. On a
//! server with more than one team each has to show which board is its own, and nothing in this file changes that.
//! `jira` is the same at the one Jira that the server works with. With `"write_back": true` in it an owner of a team can let what is changed here go
//! to their space there. Without that nobody is asked, and nothing goes there, whatever somebody said before.
//!
//! What is said of a file that is refused names the member that is wrong and never repeats a value.

use std::fs;
use std::path::{Path, PathBuf};

use brigade_connect::trello::asks;
use brigade_core::Timestamp;
use hyper::Uri;
use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny};

use super::provider::{Kind, Provider};
use crate::gateway::config::{Secret, secret, unread};
use crate::jira;
use crate::note::note;
use crate::outbound::is_loopback;
use crate::trello::Setting;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    address: String,
    providers: Vec<ProviderFile>,
    trello: Option<TrelloFile>,
    jira: Option<JiraFile>,
}

/// The server's own account at Trello.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrelloFile {
    /// What a person adds to their board there.
    mail_address: String,
    api_key_file: PathBuf,
    token_file: PathBuf,
    /// The API secret, with which Trello signs its calls. Without it Trello calls nobody, and the server asks once a minute alone.
    api_secret_file: Option<PathBuf>,
    /// A setting that no release had. It does nothing, whatever it says, and keeps no server from starting.
    #[serde(default, deserialize_with = "is_there")]
    offer_every_board: bool,
    /// Where a stand-in for Trello is, on this machine: for a test.
    stand_in: Option<String>,
}

/// The server's own account at Jira.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JiraFile {
    /// Where people open it.
    site: String,
    client_id: String,
    client_secret_file: PathBuf,
    /// Whether an owner of a team can let what is changed here go there. It is for tries while titles, descriptions, tags, people and new work do
    /// not go there yet: no release says that it is there.
    #[serde(default)]
    write_back: bool,
    /// Where a stand-in for Jira is, on this machine: for a test.
    stand_in: Option<String>,
}

/// That a line is there, whatever it says.
fn is_there<'de, D: Deserializer<'de>>(line: D) -> Result<bool, D::Error> {
    IgnoredAny::deserialize(line).map(|_| true)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderFile {
    name: String,
    client_id: String,
    client_secret_file: PathBuf,
    client_secret_ends: Option<String>,
    organization: Option<String>,
    #[serde(default)]
    personal_accounts: bool,
    /// Where a stand-in for the provider is, on this machine: for a test.
    stand_in: Option<String>,
}

/// The app as configured.
pub struct Config {
    /// The server's public address, with no slash at its end.
    pub address: String,
    /// Whom people sign in with.
    pub providers: Vec<Provider>,
    /// The server's own account at Trello.
    pub trello: Option<Setting>,
    /// The server's own account at Jira.
    pub jira: Option<jira::Setting>,
}

/// An address with nothing after its host and port, as a browser writes one: that is what it says a request is from. Plain HTTP is this machine's
/// alone, for a test.
fn address(text: &str) -> Option<String> {
    let uri: Uri = text.parse().ok()?;
    let host = uri.host()?;
    let (safe, usual_port) = match uri.scheme_str()? {
        "https" => (true, ":443"),
        "http" => (is_loopback(host), ":80"),
        _ => return None,
    };
    let alone = matches!(uri.path(), "" | "/") && uri.query().is_none() && !text.contains(['@', '#']);
    let written = text.trim_end_matches('/').to_lowercase();
    (safe && alone).then(|| written.strip_suffix(usual_port).unwrap_or(&written).to_owned())
}

/// An address of a stand-in on this machine.
fn stand_in(text: &str, member: &str) -> Result<String, String> {
    address(text)
        .filter(|_| text.starts_with("http://"))
        .ok_or_else(|| format!("{member} is on this machine only"))
}

/// The server's account at Trello, or what is wrong with it.
fn trello(of: TrelloFile, address: &str) -> Result<Setting, String> {
    let mail_address = of.mail_address.trim();
    let is_address = mail_address.split_once('@').is_some_and(|(who, at)| {
        !who.is_empty()
            && at.contains('.')
            && !at.contains('@')
            && !mail_address.contains(char::is_whitespace)
    });
    if !is_address {
        return Err("trello.mail_address is the mail address of Brigade's own account at Trello".to_owned());
    }
    if of.offer_every_board {
        note("trello.offer_every_board in the app's configuration does nothing, and can be taken out");
    }
    let read = |path: &Path, member: &str, what: &str| {
        let member = format!("trello.{member}");
        let secret = secret(path, &member, what)?;
        // Both go into a header, between quotes.
        if secret.reveal().bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            Ok(secret)
        } else {
            Err(format!(
                "the file {member} names holds more than {what}: it is letters and digits alone"
            ))
        }
    };
    let at = of
        .stand_in
        .as_deref()
        .map(|text| stand_in(text, "trello.stand_in"));
    Ok(Setting {
        mail_address: mail_address.to_owned(),
        key: read(&of.api_key_file, "api_key_file", "API key")?,
        token: read(&of.token_file, "token_file", "token")?,
        secret: match &of.api_secret_file {
            Some(path) => Some(read(path, "api_secret_file", "API secret")?),
            None => None,
        },
        address: address.to_owned(),
        at: at.transpose()?.unwrap_or_else(|| asks::AT.to_owned()),
    })
}

/// The server's account at Jira, or what is wrong with it.
fn jira(of: JiraFile) -> Result<jira::Setting, String> {
    // Also as somebody copies it from a browser.
    let site = of.site.trim().to_lowercase();
    let site = site.strip_prefix("https://").unwrap_or(&site);
    let site = site.split(['/', '?', '#']).next().unwrap_or_default();
    let is_of_a_host = |byte: u8| byte.is_ascii_alphanumeric() || b"-.".contains(&byte);
    if !site.contains('.') || !site.bytes().all(is_of_a_host) {
        return Err(
            "jira.site is the address that people open Jira at, as strait-ferries.atlassian.net".to_owned(),
        );
    }
    let client_id = of.client_id.trim().to_owned();
    if client_id.is_empty() {
        return Err("jira.client_id is empty".to_owned());
    }
    let at = of.stand_in.as_deref();
    Ok(jira::Setting {
        writes_back: of.write_back,
        site: site.to_owned(),
        client_id,
        client_secret: secret(&of.client_secret_file, "jira.client_secret_file", "client secret")?,
        at: at.map(|text| stand_in(text, "jira.stand_in")).transpose()?,
    })
}

/// Whether the text is an id as Microsoft writes one, as an organization's is.
fn is_tenant_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| {
            if matches!(at, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// A day, as `2027-12-01`, at its start in UTC.
fn day(text: &str) -> Option<Timestamp> {
    let at = brigade_board::time::Instant::parse(&format!("{text}T00:00:00Z"))?;
    at.seconds.checked_mul(1_000_000_000).map(Timestamp)
}

/// Reads the configuration at `path`.
///
/// # Errors
/// A sentence for the operator, which names the file and the member of it that is wrong.
pub fn read(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("{} could not be read: {}", path.display(), error.kind()))?;
    let refused = |why: &str| format!("{}: {why}", path.display());
    let file: File = serde_json::from_str(&text).map_err(|error| {
        format!(
            "{} does not read as the app's configuration: {}",
            path.display(),
            unread(&error)
        )
    })?;
    let address = address(&file.address).ok_or_else(|| {
        refused(
            "address is the server's public address, as https://brigade.example.com, with nothing after it",
        )
    })?;
    if file.providers.is_empty() {
        return Err(refused("providers names nobody to sign in with"));
    }
    let mut providers: Vec<Provider> = Vec::new();
    for (at, of) in file.providers.into_iter().enumerate() {
        let member = |name: &str| format!("providers[{at}].{name}");
        let kind = Kind::named(&of.name)
            .ok_or_else(|| refused(&format!("{} is google or microsoft", member("name"))))?;
        if providers.iter().any(|earlier| earlier.kind == kind) {
            return Err(refused(&format!("{} is named twice", member("name"))));
        }
        if of.client_id.trim().is_empty() {
            return Err(refused(&format!("{} is empty", member("client_id"))));
        }
        if kind == Kind::Google && (of.organization.is_some() || of.personal_accounts) {
            return Err(refused(&format!(
                "{} is Google, which takes neither organization nor personal_accounts",
                member("name")
            )));
        }
        if of.organization.as_deref().is_some_and(|id| !is_tenant_id(id)) {
            return Err(refused(&format!(
                "{} is the organization's id at Microsoft, 36 characters with four hyphens",
                member("organization")
            )));
        }
        if of.organization.is_some() && of.personal_accounts {
            return Err(refused(&format!(
                "{} does not go with an organization: a personal account is in none",
                member("personal_accounts")
            )));
        }
        let ends = match of.client_secret_ends.as_deref() {
            None => None,
            Some(text) => Some(day(text).ok_or_else(|| {
                refused(&format!(
                    "{} is a day, as 2027-12-01",
                    member("client_secret_ends")
                ))
            })?),
        };
        let stand_in = of.stand_in.as_deref();
        let stand_in = stand_in.map(|text| self::stand_in(text, &member("stand_in")));
        let stand_in = stand_in.transpose().map_err(|why| refused(&why))?;
        let client_secret: Secret = secret(
            &of.client_secret_file,
            &member("client_secret_file"),
            "client secret",
        )
        .map_err(|why| refused(&why))?;
        providers.push(Provider::new(
            kind,
            of.client_id.trim().to_owned(),
            client_secret,
            ends,
            of.organization.map(|id| id.to_lowercase()),
            of.personal_accounts,
            stand_in,
        ));
    }
    let trello = file.trello.map(|of| trello(of, &address)).transpose();
    let jira = file.jira.map(jira).transpose();
    Ok(Config {
        address,
        providers,
        trello: trello.map_err(|why| refused(&why))?,
        jira: jira.map_err(|why| refused(&why))?,
    })
}

#[cfg(test)]
mod tests {
    use brigade_scratch::Scratch;
    use serde_json::{Value, json};

    use super::*;

    fn refused(name: &str, config: &str) -> String {
        let dir = Scratch::new(&format!("app-config-{name}"));
        fs::write(dir.join("secret"), "SECRET-MUST-NOT-LEAK\n").unwrap();
        fs::write(dir.join("empty"), " \n").unwrap();
        fs::write(dir.join("word"), "SECRETMUSTNOTLEAK\n").unwrap();
        let file = dir.join("app.json");
        fs::write(&file, config.replace("DIR", &dir.display().to_string())).unwrap();
        let said = read(&file).err().unwrap_or_default();
        assert!(
            !said.contains("MUST-NOT-LEAK") && !said.contains("MUSTNOTLEAK"),
            "{said}"
        );
        said
    }

    #[test]
    fn a_file_is_read_and_each_thing_wrong_with_one_is_named() {
        let google = r#"{"name": "google", "client_id": "a", "client_secret_file": "DIR/secret"}"#;
        let microsoft = |more: &str| {
            format!(r#"{{"name": "microsoft", "client_id": "b", "client_secret_file": "DIR/secret"{more}}}"#)
        };
        let of = |address: &str, providers: &str| {
            format!(r#"{{"address": "{address}", "providers": [{providers}]}}"#)
        };
        let both = format!(
            "{google}, {}",
            microsoft(r#", "client_secret_ends": "2027-12-01""#)
        );
        for address in [
            "https://brigade.example.com",
            "https://Brigade.example.com:8443/",
            "http://127.0.0.1:1",
        ] {
            assert_eq!(refused("good", &of(address, &both)), "", "{address}");
        }
        let tenant = r#", "organization": "11111111-1111-1111-1111-111111111111""#;
        assert_eq!(
            refused("tenant", &of("https://b.example", &microsoft(tenant))),
            ""
        );
        for address in [
            "brigade.example.com",
            "http://brigade.example.com",
            "https://b.example/app",
            "ftp://b.example",
            "https://a@b.example",
        ] {
            assert!(
                refused("address", &of(address, google)).contains("address is"),
                "{address}"
            );
        }
        let wrong = [
            (String::new(), "names nobody"),
            (format!("{google}, {google}"), "providers[1].name is named twice"),
            (google.replace("google", "claude"), "google or microsoft"),
            (google.replace(r#""a""#, r#"" ""#), "client_id is empty"),
            (
                google.replace("DIR/secret", "DIR/MUST-NOT-LEAK"),
                "client_secret_file could not be read",
            ),
            (
                google.replace("DIR/secret", "DIR/empty"),
                "holds no client secret",
            ),
            (
                google.replace("{", r#"{"personal_accounts": true, "#),
                "is Google",
            ),
            (
                google.replace("{", r#"{"MUST-NOT-LEAK": true, "#),
                "does not read",
            ),
            (
                microsoft(r#", "organization": "example.com""#),
                "organization's id",
            ),
            (
                microsoft(&format!(r#"{tenant}, "personal_accounts": true"#)),
                "in none",
            ),
            (microsoft(r#", "client_secret_ends": "December""#), "is a day"),
            (
                microsoft(r#", "stand_in": "https://login.example""#),
                "this machine only",
            ),
        ];
        for (providers, why) in wrong {
            let said = refused("wrong", &of("https://b.example", &providers));
            assert!(said.contains(why), "{providers}: {said}");
        }
        let trello = |more: Value| {
            let mut of = json!({"mail_address": "brigade@example.com", "api_key_file": "DIR/word", "token_file": "DIR/word"});
            for (name, value) in more.as_object().unwrap() {
                of[name] = value.clone();
            }
            of
        };
        for (more, why) in [
            (json!({}), ""),
            (json!({"stand_in": "http://127.0.0.1:1"}), ""),
            (json!({"mail_address": "MUST-NOT-LEAK"}), "trello.mail_address is"),
            (json!({"mail_address": "a@b@c.example"}), "trello.mail_address is"),
            (
                json!({"api_key_file": "DIR/MUST-NOT-LEAK"}),
                "trello.api_key_file could not be read",
            ),
            (
                json!({"token_file": "DIR/empty"}),
                "trello.token_file names holds no token",
            ),
            (json!({"token_file": "DIR/secret"}), "letters and digits alone"),
            (json!({"stand_in": "https://api.trello.com"}), "this machine only"),
            (json!({"MUST-NOT-LEAK": 1}), "does not read"),
        ] {
            let more = trello(more);
            let config =
                of("https://b.example", google).replacen('{', &format!(r#"{{"trello": {more}, "#), 1);
            let said = refused("trello", &config);
            assert!(said.contains(why) && said.is_empty() == why.is_empty(), "{said}");
        }
        let jira = |site: &str, id: &str, file: &str| json!({"site": site, "client_id": id, "client_secret_file": format!("DIR/{file}")});
        let on = |write_back: Value| {
            let mut of_jira = jira("quay.example", "a", "secret");
            of_jira["write_back"] = write_back;
            of_jira
        };
        for (of_jira, why) in [
            (jira(" https://Quay.Example/jira?a", "a", "secret"), ""),
            (
                jira("https://user@MUST-NOT-LEAK.example", "a", "secret"),
                "jira.site is",
            ),
            (jira("MUST-NOT-LEAK", "a", "secret"), "jira.site is"),
            (on(json!(true)), ""),
            (on(json!("MUST-NOT-LEAK")), "does not read"),
            (jira("quay.example", " ", "secret"), "jira.client_id is empty"),
            (
                jira("quay.example", "a", "MUST-NOT-LEAK"),
                "jira.client_secret_file could not be read",
            ),
            (
                jira("quay.example", "a", "empty"),
                "jira.client_secret_file names holds no client secret",
            ),
        ] {
            let config =
                of("https://b.example", google).replacen('{', &format!(r#"{{"jira": {of_jira}, "#), 1);
            let said = refused("jira", &config);
            assert!(said.contains(why) && said.is_empty() == why.is_empty(), "{said}");
        }
    }
}
