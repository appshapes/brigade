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
//! It carries both ways in a person's chat with the bot. The chat has threads: a session's message starts one, and what
//! the person writes in it goes back to that session ([`resolve_inbound`]).

use brigade_core::Timestamp;
use std::sync::LazyLock;

use regex::Regex;

use crate::block::{escape_block_lines, parse_leading, render_block};
use crate::js;
use crate::json::Json;
use crate::mail::is_address;
use crate::resolve::{
    BrigadeBody, Direction, Envelope, MAX_BODY_BYTES, MAX_SUMMARY_CHARS, ThreadKind, ThreadLookup, ThreadRow,
    decision_view,
};
use crate::slack::{SlackInbound, resolve_written};
use crate::text::{cut_chars, excerpt, one_line, truncate_utf8};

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

/// What ends a person's text that was cut to fit a Brigade message.
pub const INBOUND_CUT_MARKER: &str =
    "\n[… cut by the Teams gateway: the message was longer than Brigade carries]";

/// The most quotes of one message that are looked at.
const MOST_QUOTES: usize = 10;

/// The longest id, address of a service and name that is kept. Microsoft's are far below it.
const MOST_OF_AN_ID: usize = 1024;
pub(crate) const MOST_OF_A_NAME: usize = 120;

/// How much of a line `to:` is read. No name and no label is that long, and the refusal of one repeats it: a whole text
/// written on that line would make an answer that Teams does not take.
const MOST_OF_A_TO_LINE: usize = 300;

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
        "Microsoft Teams gateway: a session writes to me with a first line \"to: <email>\", for a person who added {} in Teams; their answer comes back to it",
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
    /// The chat's other id, which a post into one of its threads takes. A request without it is of a chat, or a
    /// version of Teams, that has no threads.
    pub threads: Option<String>,
}

/// What a person wrote to the bot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inbound {
    /// The message's id, which no other message of the chat has.
    pub id: String,
    /// The first message of the thread it is in; its own id for one that is in none.
    pub root: String,
    /// The messages it quotes. In a chat with a bot Teams lets a person quote a message, and write in a thread that is there,
    /// and does not let everybody start one (seen on 2026-12-28).
    pub quotes: Vec<String>,
    /// Whether the quotes are the writer's client's word alone, which nobody checked: the older form of a quote.
    pub is_clients_word: bool,
    /// The words, without the quotes.
    pub text: String,
}

impl Inbound {
    /// Whether it was written in a thread, under another message.
    #[must_use]
    pub fn is_in_a_thread(&self) -> bool {
        self.root != self.id
    }
}

/// What happened, as far as the gateway has a use for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// A person added the app.
    Here(Place),
    /// An administrator put the app there for a person, who may never have heard of it.
    Ahead(Place),
    /// The app a person has took another version.
    Updated(Place),
    /// A person wrote to the bot, which says as well that they have the app.
    Wrote(Place, Inbound),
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
    let data = doc.member("channelData");
    let is_ahead = data
        .and_then(|data| data.member("settings"))
        .and_then(|settings| settings.member("backgroundInstall"))
        .is_some_and(|ahead| matches!(ahead, Json::Bool(true)));
    // `None` for a person who took the app away.
    let here: Option<fn(Place) -> What> = match kind {
        "installationUpdate" => match text(Some(doc), "action").as_str() {
            "add" if is_ahead => Some(What::Ahead),
            "add" => Some(What::Here),
            "add-upgrade" => Some(What::Updated),
            "remove" | "remove-upgrade" => None,
            _ => return What::Ignored("an installation that neither began nor ended"),
        },
        "conversationUpdate" if bot_among("membersRemoved") => None,
        "conversationUpdate" if bot_among("membersAdded") && is_ahead => Some(What::Ahead),
        "conversationUpdate" if bot_among("membersAdded") => Some(What::Here),
        // A place that was lost is learned again from whatever the person writes.
        "message" => Some(What::Updated),
        _ => return What::Ignored("nothing the gateway carries"),
    };
    let Some(here) = here else {
        return What::Gone { conversation: id };
    };
    let of_data = |name: &str| text(data.and_then(|data| data.member(name)), "id");
    let is_an_id = |id: &String| !id.is_empty() && id.len() <= MOST_OF_AN_ID;
    let place = Place {
        person: text(from, "aadObjectId").to_lowercase(),
        user: text(from, "id"),
        name: cut_chars(&one_line(&text(from, "name")), MOST_OF_A_NAME),
        conversation: id,
        service_url: text(Some(doc), "serviceUrl"),
        threads: Some(of_data("chat")).filter(is_an_id),
    };
    if !is_directory_id(&place.person) {
        return What::Ignored("nobody of a directory");
    }
    if place.user.is_empty() || place.user.len() > MOST_OF_AN_ID {
        return What::Ignored("a person without an id of the bot's");
    }
    if kind != "message" {
        return here(place);
    }
    let message = text(Some(doc), "id");
    if !is_an_id(&message) {
        return What::Ignored("a message without an id");
    }
    let root = Some(of_data("replyChain")).filter(is_an_id);
    let entities = doc.member("entities").map(Json::items).unwrap_or_default();
    let mut quotes: Vec<String> = entities
        .iter()
        .filter(|entity| text(Some(entity), "type") == "quotedReply")
        .map(|entity| text(entity.member("quotedReply"), "messageId"))
        .filter(is_an_id)
        .take(MOST_QUOTES)
        .collect();
    // Where a quote stood, the text has a mark with its id.
    let words = quotes.iter().fold(text(Some(doc), "text"), |words, id| {
        words.replace(&format!("<quoted messageId=\"{id}\"/>"), "")
    });
    let is_clients_word = quotes.is_empty();
    if is_clients_word {
        let attachments = doc.member("attachments").map(Json::items).unwrap_or_default();
        quotes = attachments
            .iter()
            .filter(|attachment| text(Some(attachment), "contentType") == "text/html")
            .flat_map(|attachment| older_quotes(&text(Some(attachment), "content")))
            .filter(is_an_id)
            .take(MOST_QUOTES)
            .collect();
    }
    let written = Inbound {
        root: root.unwrap_or_else(|| message.clone()),
        id: message,
        quotes,
        is_clients_word,
        text: words,
    };
    What::Wrote(place, written)
}

/// The messages that a message quotes in the older form, a block of HTML that the writer's client makes:
/// `<blockquote itemtype="http://schema.skype.com/Reply" itemid="…">`. What a quoted message quoted itself stands inside such
/// a block, and is no quote of this one.
fn older_quotes(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let (mut quotes, mut depth, mut at) = (Vec::new(), 0_usize, 0_usize);
    while let Some(found) = lower[at..].find('<') {
        let start = at + found;
        // A sign that begins no tag is text.
        if !lower[start + 1..].starts_with(|next: char| next == '/' || next.is_ascii_alphabetic()) {
            at = start + 1;
            continue;
        }
        let Some(length) = lower[start..].find('>') else {
            break;
        };
        let tag = start + 1..start + length;
        at = tag.end + 1;
        let name = lower[tag.clone()]
            .split(|next: char| next.is_whitespace())
            .next()
            .unwrap_or("");
        if name == "/blockquote" {
            depth = depth.saturating_sub(1);
        } else if name == "blockquote" {
            let is_a_reply = attribute(&html[tag.clone()], "itemtype")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("http://schema.skype.com/Reply"));
            if depth == 0 && is_a_reply {
                quotes.extend(attribute(&html[tag], "itemid").map(str::to_owned));
            }
            depth += 1;
        }
    }
    quotes
}

/// The value of an attribute of a tag, which stands in quotes of either kind.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some((before, after)) = rest.split_once('=') {
        let quote = after.chars().next().filter(|quote| matches!(quote, '"' | '\''));
        let (value, further) = match quote {
            Some(quote) => after[1..].split_once(quote)?,
            None => after.split_once(char::is_whitespace).unwrap_or((after, "")),
        };
        if before
            .split_whitespace()
            .last()
            .is_some_and(|last| last.eq_ignore_ascii_case(name))
        {
            return Some(value);
        }
        rest = further;
    }
    None
}

// ---- Inbound ----------------------------------------------------------------------------------------------

/// What finds the messages of a chat again.
pub trait MsTeamsThreads {
    /// The row of one message in a chat.
    fn of_message(&self, conversation: &str, message: &str) -> Option<ThreadRow>;
    /// The newest row of the thread under `root` in a chat.
    fn in_thread(&self, conversation: &str, root: &str) -> Option<ThreadRow>;
    /// The newest message a session wrote in a chat.
    fn last_of_a_session(&self, conversation: &str) -> Option<ThreadRow>;
}

impl Inbound {
    /// The rows of the messages it quotes in a chat. Where a quote is the client's word alone, it counts only for a message
    /// that a session wrote there.
    #[must_use]
    pub fn quoted(&self, conversation: &str, threads: &dyn MsTeamsThreads) -> Vec<ThreadRow> {
        self.quotes
            .iter()
            .filter_map(|id| threads.of_message(conversation, id))
            .filter(|row| !self.is_clients_word || row.direction == Direction::Out)
            .collect()
    }
}

/// Decides where a person's words go: to the session a line `to:` names, to the one whose message they quote, to the one
/// that was last spoken with in the thread they are in, or nowhere, when they are a command or name nobody. Quotes of two
/// sessions' messages name neither. In a chat with the bot every message is meant for it, so none is ignored.
#[must_use]
pub fn resolve_inbound(message: &Inbound, conversation: &str, threads: &dyn MsTeamsThreads) -> SlackInbound {
    let quoted = message.quoted(conversation, threads);
    let thread = match quoted.first() {
        Some(first) if quoted.iter().all(|row| row.session_id == first.session_id) => Some(first.clone()),
        Some(_) => None,
        None if message.is_in_a_thread() => threads.in_thread(conversation, &message.root),
        None => None,
    };
    // In a channel the words are commands after a slash, so somebody will write them so here too.
    let text = js::trim(&message.text);
    let text = text
        .strip_prefix('/')
        .filter(|word| crate::is_bare_command(word).is_some())
        .unwrap_or(text);
    resolve_written(text, thread, |to| cut_chars(to, MOST_OF_A_TO_LINE))
}

/// The Brigade message a person's words become: who wrote it and where, the text, and a block with the ids. The person's
/// id in the directory is Microsoft's word; the name beside it is text.
#[must_use]
pub fn inbound_body(place: &Place, message: &Inbound, text: &str) -> BrigadeBody {
    let name = Some(place.name.as_str()).filter(|name| !name.is_empty());
    let who = match name {
        Some(name) => format!("{name} ({}, unverified name)", place.person),
        None => place.person.clone(),
    };
    let head = format!("Microsoft Teams message from {who} in their chat with the bot:\n\n");
    let block = format!(
        "\n\n{}",
        render_block(&[
            ("via", Some("msteams")),
            ("from", Some(&place.person)),
            ("from-name", name),
            ("message", Some(&message.id)),
            (
                "thread",
                message.is_in_a_thread().then_some(message.root.as_str())
            ),
        ])
    );
    let budget = MAX_BODY_BYTES.saturating_sub(head.len() + block.len());
    let carried = truncate_utf8(&escape_block_lines(text), budget, INBOUND_CUT_MARKER);
    let summary = match excerpt(text, MAX_SUMMARY_CHARS) {
        line if line.is_empty() => "teams message".to_owned(),
        line => line,
    };
    BrigadeBody {
        body: format!("{head}{carried}{block}"),
        summary: cut_chars(&summary, MAX_SUMMARY_CHARS),
    }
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

/// A thread of a chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    /// The chat.
    pub conversation: String,
    /// The thread's first message.
    pub root: String,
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
    /// The thread it goes into, when it answers a person's message.
    pub thread: Option<Thread>,
    /// The text without the lines at its top.
    pub text: String,
}

/// Reads whom a session's message is for: from the line `to:` at its top, or, without one, from the person's message
/// it answers. A `to:` wins, and what it starts is a new thread.
///
/// # Errors
/// Why it goes nowhere, for the session that sent it.
pub fn resolve_outbound(env: &Envelope, threads: &dyn ThreadLookup) -> Result<Outbound, String> {
    let leading = parse_leading(&env.body).map_err(|error| error.to_string())?;
    let fields = leading.fields.unwrap_or_default();
    let Some(to) = fields.get("to").filter(|to| !to.is_empty()) else {
        let answered = env.reply_to.as_deref().filter(|id| !id.is_empty());
        if let Some(row) = answered.and_then(|id| threads.by_brigade_id(id))
            && row.kind == Some(ThreadKind::MsTeams)
            && row.direction == Direction::In
            && let (Some(person), Some(root)) = (row.actor, row.mail_message_id)
        {
            return Ok(Outbound {
                target: Target::Person(person),
                thread: Some(Thread {
                    conversation: row.address,
                    root,
                }),
                text: leading.rest,
            });
        }
        return Err(
            "no address: start the body with a line \"to: <email>\", or reply (--reply-to) to a message that came from Microsoft Teams"
                .to_owned(),
        );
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
        thread: None,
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
pub(crate) fn utf16_bytes(text: &str) -> usize {
    text.encode_utf16().count() * 2
}

/// How a session's message is written.
#[derive(Clone, Copy, Debug)]
pub struct Rendering<'a> {
    /// The name of the Brigade team.
    pub team_name: &'a str,
    /// The bot's name.
    pub bot_name: &'a str,
    /// Whether it starts a thread. How to answer is said there, and not again under it.
    pub starts_a_thread: bool,
    /// Whether it is the first word of Brigade's that the person reads, because somebody else added the app for them.
    pub is_the_first_word: bool,
}

/// Writes a session's message as a person on Teams reads it: who wrote it, the text and, where it starts a thread, how to
/// answer. A text that would be longer than Teams takes is cut, and says so.
#[must_use]
pub fn render(env: &Envelope, out: &Outbound, how: Rendering<'_>) -> String {
    let text = js::trim(&out.text);
    let whole = rendered(env, text, how);
    if utf16_bytes(&whole) <= MOST_BYTES {
        return whole;
    }
    // The longest beginning that fits, found by halves: how long a text becomes hangs on what is in it.
    let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let cut = |characters: usize| {
        let kept = &text[..ends.get(characters).copied().unwrap_or(text.len())];
        rendered(env, &format!("{kept}{CUT_MARKER}"), how)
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

fn rendered(env: &Envelope, text: &str, how: Rendering<'_>) -> String {
    let team_name = how.team_name;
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
    let first = if how.is_the_first_word {
        format!(
            "{} carries messages between you and the coding sessions of Brigade team <b>{}</b>.<br><br>",
            escape(how.bot_name),
            escape(team_name)
        )
    } else {
        String::new()
    };
    let answer = if how.starts_a_thread {
        format!(
            "<br><br>To answer, reply to this message with a quote.<br><i>To write to another session, message {} with a first line &#34;to: &#60;session or member&#62;&#34;.</i>",
            escape(how.bot_name)
        )
    } else {
        String::new()
    };
    format!(
        "{first}<b>{}</b>{label}<br><br>{body}{answer}",
        escape(&env.sender.session_name)
    )
}

/// When a message was sent.
#[must_use]
pub fn sent_at(env: &Envelope) -> Option<Timestamp> {
    crate::time::parse(&env.created_at).map(|ms| Timestamp(ms.saturating_mul(1_000_000)))
}
