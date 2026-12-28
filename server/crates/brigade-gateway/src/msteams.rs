//! The Microsoft Teams gateway core: what a request of Microsoft's says, where a session's message goes, and the
//! text it becomes there (`.context/plans/teams-gateway.md`, `docs/research/teams-gateway.md`).
//!
//! The design is the Slack gateway's ([`crate::slack`]) with Teams' own facts. A bot in Teams cannot ask where it is
//! installed: Microsoft tells it once, when a person adds the app, so what a request says of a person is kept as
//! their [`Place`]. A person is known by their id in the organisation's directory, which Microsoft vouches for; their
//! name is text.
//!
//! It is a port of nothing: the Edge Functions had no such gateway.
//!
//! What this carries so far is one way, a session's message to a person who added the app. A person's words are not
//! sent on yet, and every post says so ([`render`]).

use brigade_core::Timestamp;
use std::sync::LazyLock;

use regex::Regex;

use crate::block::{escape_block_lines, parse_leading};
use crate::js;
use crate::json::Json;
use crate::mail::is_address;
use crate::resolve::{Envelope, decision_view};
use crate::text::{cut_chars, one_line};

/// The `harness_version` the gateway registers its session with.
pub const VERSION: &str = "0.1.0";
/// The name of the gateway's session.
pub const SESSION_NAME: &str = "teams-gateway";
/// The `harness` of the gateway's session. Members find the gateway on the roster by it.
pub const HARNESS: &str = "gateway-msteams";
/// The bot's name where the gateway's configuration names none.
pub const DEFAULT_BOT_NAME: &str = "Brigade";
/// Teams' name among the channels of Microsoft's bot service: a request names it, and a key is endorsed for it.
pub const CHANNEL: &str = "msteams";
/// Whom a request's token is issued by.
pub const ISSUER: &str = "https://api.botframework.com";
/// The hosts of the service that a post is sent to. The bot's token goes with it, so a request that names another
/// address teaches the gateway nothing. Microsoft's pages name this one for the public cloud, and no list of others.
pub const SERVICE_HOSTS: [&str; 1] = ["smba.trafficmanager.net"];
/// The most of a post, in bytes of UTF-16: Microsoft's advice for its limit of about 100 KB.
pub const MOST_BYTES: usize = 80_000;
/// What ends a text that was cut to fit a post.
pub const CUT_MARKER: &str = "\n[… cut by the Teams gateway: the message was longer than Teams takes]";

/// The longest id, address of a service and name that is kept. Microsoft's are far below it.
const MOST_OF_AN_ID: usize = 1024;
const MOST_OF_A_NAME: usize = 120;

/// An id of the directory's: a person's, or the directory's own.
static DIRECTORY_ID: LazyLock<Regex> =
    LazyLock::new(|| js::regex(r"^[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$"));

/// Whether a text is an id of the directory's.
#[must_use]
pub fn is_directory_id(text: &str) -> bool {
    DIRECTORY_ID.is_match(text)
}

/// The line under the gateway's session on the roster. At most 256 code points (`docs/protocol-v1.md` 4.4.2).
#[must_use]
pub fn description(bot_name: &str) -> String {
    format!(
        "Microsoft Teams gateway: a session writes to me with a first line \"to: <email>\", for a person who added {} in Teams; an answer there does not reach the session yet",
        cut_chars(&one_line(bot_name), 40)
    )
}

// ---- What a request says ----------------------------------------------------------------------------------

/// Where a person is reached: their chat with the bot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The person's id in the directory, in lower case.
    pub person: String,
    /// The id Teams gives the person for this one bot.
    pub user: String,
    /// The name beside them: text that nobody vouches for.
    pub name: String,
    /// The chat's id.
    pub conversation: String,
    /// The address of Microsoft's service for that chat.
    pub service_url: String,
}

/// What happened, as far as the gateway has a use for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// A person has the app: they added it, or wrote to the bot, which says the same.
    Here(Place),
    /// A person took the app away.
    Gone {
        /// The chat that ended.
        conversation: String,
    },
    /// Something the gateway does not carry, and why.
    Ignored(&'static str),
}

/// A request of Microsoft's, read. Whose it is was checked before, and is checked against what it says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// The channel it names: [`CHANNEL`], for one of Teams'.
    pub channel: String,
    /// The address of the service, which the token has to name as well.
    pub service_url: String,
    /// Every directory it names. The conversation's, and so not always the writer's.
    pub directories: Vec<String>,
    /// What happened.
    pub what: What,
}

/// Reads a request's body. `None` for one that is no activity at all.
#[must_use]
pub fn parse_activity(raw: &str) -> Option<Activity> {
    let doc = Json::parse(raw)?;
    let text = |of: &Json, name: &str| of.member(name).and_then(Json::as_str).unwrap_or("").to_owned();
    let kind = text(&doc, "type");
    if kind.is_empty() {
        return None;
    }
    let nested = |of: Option<&Json>, name: &str| of.map(|of| text(of, name)).unwrap_or_default();
    let conversation = doc.member("conversation");
    let tenant = doc.member("channelData").and_then(|data| data.member("tenant"));
    let directories = [nested(tenant, "id"), nested(conversation, "tenantId")]
        .into_iter()
        .filter(|id| !id.is_empty())
        .collect();
    Some(Activity {
        channel: text(&doc, "channelId"),
        service_url: text(&doc, "serviceUrl"),
        directories,
        what: what(&doc, &kind),
    })
}

fn what(doc: &Json, kind: &str) -> What {
    let text = |of: Option<&Json>, name: &str| {
        of.and_then(|of| of.member(name))
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let (conversation, from) = (doc.member("conversation"), doc.member("from"));
    // A bot added to a team or a group chat is no person's chat.
    if text(conversation, "conversationType") != "personal" {
        return What::Ignored("not a person's chat with the bot");
    }
    let id = text(conversation, "id");
    if id.is_empty() || id.len() > MOST_OF_AN_ID {
        return What::Ignored("a chat without an id");
    }
    let bot = text(doc.member("recipient"), "id");
    // The list of who came or went names the bot when it is the app that did.
    let bot_among = |name: &str| {
        !bot.is_empty()
            && doc.member(name).is_some_and(|members| {
                members
                    .items()
                    .iter()
                    .any(|member| text(Some(member), "id") == bot)
            })
    };
    let here = match kind {
        "installationUpdate" => match text(Some(doc), "action").as_str() {
            "add" | "add-upgrade" => true,
            "remove" | "remove-upgrade" => false,
            _ => return What::Ignored("an installation that neither began nor ended"),
        },
        "conversationUpdate" if bot_among("membersRemoved") => false,
        "conversationUpdate" if bot_among("membersAdded") => true,
        // A place that was lost is learned again from whatever the person writes. The words are not read.
        "message" => true,
        _ => return What::Ignored("nothing the gateway carries"),
    };
    if !here {
        return What::Gone { conversation: id };
    }
    let place = Place {
        person: text(from, "aadObjectId").to_lowercase(),
        user: text(from, "id"),
        name: cut_chars(&one_line(&text(from, "name")), MOST_OF_A_NAME),
        conversation: id,
        service_url: text(Some(doc), "serviceUrl"),
    };
    if !is_directory_id(&place.person) {
        return What::Ignored("nobody of a directory");
    }
    if place.user.is_empty() || place.user.len() > MOST_OF_AN_ID {
        return What::Ignored("a person without an id of the bot's");
    }
    What::Here(place)
}

/// Whether an address is one of Microsoft's own services: HTTPS, to a host of [`SERVICE_HOSTS`] and nothing else in
/// the host's place, and a path of plain characters.
#[must_use]
pub fn is_service_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    url.len() <= MOST_OF_AN_ID
        && SERVICE_HOSTS.contains(&host)
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte))
}

// ---- Outbound ---------------------------------------------------------------------------------------------

/// Whom a session's message is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Whoever has this email address or this name to sign in with, in lower case.
    Address(String),
    /// Whoever has this id in the directory, in lower case.
    Person(String),
}

impl std::fmt::Display for Target {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Address(text) | Self::Person(text) => formatter.write_str(text),
        }
    }
}

/// A session's message as the gateway posts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outbound {
    /// Whom it is for.
    pub target: Target,
    /// The text without the lines at its top.
    pub text: String,
}

/// Reads whom a session's message is for, from the line `to:` at its top.
///
/// # Errors
/// Why it goes nowhere, for the session that sent it.
pub fn resolve_outbound(env: &Envelope) -> Result<Outbound, String> {
    let leading = parse_leading(&env.body).map_err(|error| error.to_string())?;
    let fields = leading.fields.unwrap_or_default();
    let Some(to) = fields.get("to").filter(|to| !to.is_empty()) else {
        return Err("no address: start the body with a line \"to: <email>\"".to_owned());
    };
    let to = to.trim();
    let target = if is_directory_id(to) {
        Target::Person(to.to_lowercase())
    } else if is_address(to) {
        Target::Address(to.to_lowercase())
    } else {
        return Err(format!(
            "\"to: {to}\" is not an email address, and a person on Microsoft Teams is written to by theirs"
        ));
    };
    Ok(Outbound {
        target,
        text: leading.rest,
    })
}

/// Text that Teams shows as it stands. By default Teams reads HTML and Markdown in one text, so every character that
/// means something in either is written as a reference to it: a reference is a character to both and marks nothing. A
/// session's text can so draw no link, no picture and no mention of its own.
#[must_use]
pub fn escape(text: &str) -> String {
    written(text, false)
}

/// [`escape`], with each web address in the text written as a link to itself. Teams makes links of bare addresses too, but
/// ends one at the first reference, and at the first `&`: such a link opens another page. What a link shows is where it
/// goes, always.
#[must_use]
pub fn escape_with_links(text: &str) -> String {
    written(text, true)
}

fn reference(character: char) -> String {
    format!("&#{};", u32::from(character))
}

/// Whether a character means something in HTML or in Markdown wherever it stands.
fn is_mark(character: char) -> bool {
    matches!(
        character,
        '&' | '<' | '>' | '"' | '\\' | '`' | '*' | '_' | '~' | '#' | '[' | ']' | '|'
    )
}

/// The web addresses in a line, as ranges of its bytes. What ends a sentence or closes a bracket around an address is none
/// of it.
fn web_addresses(line: &str) -> Vec<std::ops::Range<usize>> {
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for (at, _) in line.match_indices("://") {
        let before = &line[..at];
        let scheme = before.len() - before.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        let start = at - scheme;
        let is_web = ["http", "https"]
            .iter()
            .any(|web| before[start..].eq_ignore_ascii_case(web));
        let after_a_word = before[..start].ends_with(char::is_alphanumeric);
        let rest = &line[at + 3..];
        // Asked before the rest is read, so that a line of beginnings that lead nowhere is not read again for each.
        let has_a_host = rest.starts_with(|c: char| c.is_alphanumeric() || c == '[');
        if !is_web || after_a_word || !has_a_host || found.last().is_some_and(|last| last.end > start) {
            continue;
        }
        let ends = |c: char| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '<' | '>' | '"' | '`' | '\\' | '|')
                || (!c.is_ascii() && !c.is_alphanumeric())
        };
        let mut address = &rest[..rest.find(ends).unwrap_or(rest.len())];
        // How many brackets of each kind close more than were opened.
        let more = |closes: char, opens: char| {
            let count = |c: char| address.matches(c).count();
            count(closes).saturating_sub(count(opens))
        };
        let (mut round, mut square) = (more(')', '('), more(']', '['));
        while let Some(last) = address.chars().last() {
            match last {
                '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' => {}
                ')' if round > 0 => round -= 1,
                ']' if square > 0 => square -= 1,
                _ => break,
            }
            address = &address[..address.len() - last.len_utf8()];
        }
        found.push(start..at + 3 + address.len());
    }
    found
}

fn written(text: &str, with_links: bool) -> String {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        // What makes a list, a rule or a heading of a line does so at its start only.
        let start = line.trim_start_matches([' ', '\t']);
        let digits = start.len() - start.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let marks_at = line.len() - start.len() + digits;
        let mut written = String::with_capacity(line.len());
        // A line begins as after a space: Teams would drop the spaces that indent it.
        let mut after_space = true;
        let addresses = if with_links {
            web_addresses(line)
        } else {
            Vec::new()
        };
        for (at, character) in line.char_indices() {
            if addresses.iter().any(|address| address.end == at) {
                written.push_str("</a>");
            }
            if let Some(address) = addresses.iter().find(|address| address.start == at) {
                let goes_to: String = line[address.clone()]
                    .chars()
                    .map(|c| if is_mark(c) { reference(c) } else { c.to_string() })
                    .collect();
                written.push_str(&format!("<a href=\"{goes_to}\">"));
            }
            let marks = at == marks_at
                && match character {
                    '-' | '+' | '=' => digits == 0,
                    '.' | ')' => digits > 0,
                    _ => false,
                };
            match character {
                _ if marks || is_mark(character) => written.push_str(&reference(character)),
                ' ' if after_space => written.push_str("&nbsp;"),
                '\t' => written.push_str("&nbsp;&nbsp;&nbsp;&nbsp;"),
                _ => written.push(character),
            }
            after_space = matches!(character, ' ' | '\t');
        }
        if addresses.iter().any(|address| address.end == line.len()) {
            written.push_str("</a>");
        }
        lines.push(written);
    }
    lines.join("<br>")
}

/// How many bytes a text has in UTF-16, which is how Teams counts.
fn utf16_bytes(text: &str) -> usize {
    text.encode_utf16().count() * 2
}

/// Writes a session's message as a person on Teams reads it: who wrote it, the text, and that an answer goes nowhere
/// yet. A text that would be longer than Teams takes is cut, and says so.
#[must_use]
pub fn render(env: &Envelope, out: &Outbound, team_name: &str) -> String {
    let text = js::trim(&out.text);
    let whole = rendered(env, text, team_name);
    if utf16_bytes(&whole) <= MOST_BYTES {
        return whole;
    }
    // The longest beginning that fits, found by halves: how long a text becomes hangs on what is in it.
    let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let cut = |characters: usize| {
        let kept = &text[..ends.get(characters).copied().unwrap_or(text.len())];
        rendered(env, &format!("{kept}{CUT_MARKER}"), team_name)
    };
    let (mut fits, mut over) = (0, ends.len());
    while over - fits > 1 {
        let middle = usize::midpoint(fits, over);
        if utf16_bytes(&cut(middle)) <= MOST_BYTES {
            fits = middle;
        } else {
            over = middle;
        }
    }
    cut(fits)
}

fn rendered(env: &Envelope, text: &str, team_name: &str) -> String {
    let escaped = |text: &str| escape_with_links(&escape_block_lines(text));
    let digest = format!("Brigade digest: team {team_name}, repository ");
    let body = match decision_view(text, team_name, escaped) {
        // The view puts lines of its own between the pieces it was handed.
        Some(decision) => decision.replace('\n', "<br>"),
        None if text.starts_with(&digest) => {
            format!(
                "<b>Brigade digest</b><br>{}",
                escaped(&text["Brigade digest: ".len()..])
            )
        }
        None => escaped(text),
    };
    let label = env
        .sender
        .human_label
        .as_deref()
        .filter(|label| !label.is_empty());
    let label = label.map_or_else(String::new, |label| format!(" · {}", escape(label)));
    format!(
        "<b>{}</b>{label}<br><br>{body}<br><br><i>An answer here does not reach the session yet.</i>",
        escape(&env.sender.session_name)
    )
}

/// When a message was sent.
#[must_use]
pub fn sent_at(env: &Envelope) -> Option<Timestamp> {
    crate::time::parse(&env.created_at).map(|ms| Timestamp(ms.saturating_mul(1_000_000)))
}
