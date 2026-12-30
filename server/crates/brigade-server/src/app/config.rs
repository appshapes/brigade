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
//!   ]
//! }
//! ```
//!
//! What is said of a file that is refused names the member that is wrong and never repeats a value.

use std::fs;
use std::path::{Path, PathBuf};

use brigade_connect::source::Source;
use brigade_connect::trello::{self, Answered};
use brigade_core::Timestamp;
use hyper::Uri;
use serde::Deserialize;

use super::provider::{Kind, Provider};
use crate::gateway::client::is_loopback;
use crate::gateway::config::{Secret, secret, unread};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    address: String,
    providers: Vec<ProviderFile>,
    /// A made-up board of Trello's to look at (work item 758). It is for the development server and the tests alone, and goes
    /// again once a real one can be connected.
    made_up_trello: Option<MadeUpFile>,
}

/// Where that board is: `1.board.json` and `1.actions.json` are what Trello would answer, and so on for each board.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MadeUpFile {
    directory: PathBuf,
    /// The id of the member of each board that stands for this server.
    account: String,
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
    /// What somebody can look at as it would be here.
    pub made_up: Option<Source>,
}

/// Reads the made-up board, or says what is wrong with it and nothing of what is in it.
pub fn made_up(directory: &Path, account: &str) -> Result<Source, String> {
    let mut texts: Vec<(String, Option<String>)> = Vec::new();
    for nth in 1.. {
        let at = |kind: &str| directory.join(format!("{nth}.{kind}.json"));
        let Ok(board) = fs::read_to_string(at("board")) else {
            break;
        };
        texts.push((board, fs::read_to_string(at("actions")).ok()));
    }
    if texts.is_empty() {
        return Err("made_up_trello.directory has no 1.board.json that can be read".to_owned());
    }
    let actions: Vec<Vec<&str>> = texts
        .iter()
        .map(|(_, actions)| actions.as_deref().into_iter().collect())
        .collect();
    let answered = texts.iter().zip(&actions);
    let answered: Vec<Answered<'_>> = answered
        .map(|((board, _), actions)| Answered { board, actions })
        .collect();
    trello::read(&answered, account).map_err(|at| {
        let kind = if at.page.is_some() { "actions" } else { "board" };
        format!(
            "made_up_trello: {}.{kind}.json is no answer of Trello's, at line {}",
            at.board + 1,
            at.line
        )
    })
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
        let stand_in = match of.stand_in.as_deref() {
            None => None,
            Some(text) => Some(
                self::address(text)
                    .filter(|_| text.starts_with("http://"))
                    .ok_or_else(|| refused(&format!("{} is on this machine only", member("stand_in"))))?,
            ),
        };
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
    let made_up = file
        .made_up_trello
        .map(|of| made_up(&of.directory, &of.account))
        .transpose();
    Ok(Config {
        address,
        providers,
        made_up: made_up.map_err(|why| refused(&why))?,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn refused(name: &str, config: &str) -> String {
        let dir = std::env::temp_dir().join(format!("brigade-app-config-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("secret"), "SECRET-MUST-NOT-LEAK\n").unwrap();
        fs::write(dir.join("empty"), " \n").unwrap();
        let file = dir.join("app.json");
        fs::write(&file, config.replace("DIR", &dir.display().to_string())).unwrap();
        let said = read(&file).err().unwrap_or_default();
        fs::remove_dir_all(&dir).unwrap();
        assert!(!said.contains("MUST-NOT-LEAK"), "{said}");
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
        let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../brigade-connect/testdata/boards");
        for (directory, why) in [
            (boards.join("ferry-app"), ""),
            (boards, "no 1.board.json"),
            (PathBuf::from("DIR"), "no 1.board.json"),
        ] {
            let more = json!({"directory": directory, "account": "a"});
            let config =
                of("https://b.example", google).replacen('{', &format!(r#"{{"made_up_trello": {more}, "#), 1);
            let said = refused("made-up", &config);
            assert!(said.contains(why) && said.is_empty() == why.is_empty(), "{said}");
        }
    }
}
