//! Microsoft's bot service, as much of it as the Teams gateway uses: the bot's token, the members of a chat or a channel, a
//! message in one or in one of its threads, for all or for one person alone, a reaction on a person's, and what a Teams team
//! is called and which channels it has. What kind a channel is, Microsoft Graph alone says.
//!
//! The requests about teams, members by the page and messages for one person are shown on no page of Microsoft's: they are
//! the ones its own kit makes (`microsoft/teams.ts`, `packages/api/src/clients`, read on 2026-12-28).
//!
//! As for Slack ([`super::slack`]), a `…_request` builds the request for the caller to make and the `…_answer` beside
//! it reads what came back. An answer is never repeated in a failure's text but for the service's own code, and only
//! where that is a word: the text reaches a session.

use serde::{Deserialize, Serialize};

use crate::connector::{HttpRequest, is_ok, stringify};
use crate::json::{Json, filled};
use crate::msteams::{MOST_OF_A_NAME, Mention, is_channel_id, is_directory_id};
use crate::text::{cut_chars, one_line};

/// Where the bot's token is asked for.
pub const LOGIN: &str = "https://login.microsoftonline.com";
/// Where the bot service says which keys it signs its requests with.
pub const METADATA: &str = "https://login.botframework.com/v1/.well-known/openidconfiguration";
/// What the token is for: the bot service.
pub const SERVICE: &str = "https://api.botframework.com/.default";
/// What the token is for that [`GRAPH`] takes.
pub const GRAPH_SCOPE: &str = "https://graph.microsoft.com/.default";
/// Microsoft Graph.
pub const GRAPH: &str = "https://graph.microsoft.com";

/// The most members that are asked for at once: Microsoft's own limit.
const MEMBERS_AT_ONCE: usize = 500;

/// The reaction on a person's message that went on to a session: Teams' own right arrow. A bot can use none of an
/// organisation's own pictures.
pub const REACTION: &str = "27a1_blackrightwardsarrow";

/// The code of a request that never left.
const UNSENT: &str = "unsent";

/// A call that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// The status; 0 for a request that got no answer.
    pub status: u16,
    /// The service's own code, where it named one that is a word.
    pub code: String,
    /// What went wrong, as the sending session is told.
    pub message: String,
}

impl Failed {
    /// The failure of a request that got no answer. `why` is what the HTTP layer says of it.
    #[must_use]
    pub fn unanswered(why: &str) -> Self {
        Self {
            status: 0,
            code: "no_answer".to_owned(),
            message: why.to_owned(),
        }
    }

    /// The failure of a request that never left, since no connection was made.
    #[must_use]
    pub fn unsent(why: &str) -> Self {
        Self {
            status: 0,
            code: UNSENT.to_owned(),
            message: why.to_owned(),
        }
    }

    /// Whether the request never left: the service could not be reached.
    #[must_use]
    pub fn is_unsent(&self) -> bool {
        self.status == 0 && self.code == UNSENT
    }

    /// Whether a later attempt can succeed: by Microsoft's own list, and where the request never left. One that left and
    /// got no answer is none of them: the message may have arrived, and would arrive twice.
    #[must_use]
    pub fn passes(&self) -> bool {
        matches!(self.status, 412 | 429 | 502 | 503 | 504) || self.is_unsent()
    }

    /// Whether the person does not have the app any more, so that their chat with the bot is no place to write to.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        match self.status {
            // The second is "Agent isn't installed in user's personal scope".
            403 => matches!(
                self.code.as_str(),
                "BotNotInConversationRoster" | "ForbiddenOperationException"
            ),
            404 => self.code == "ConversationNotFound",
            _ => false,
        }
    }

    /// Whether a post into a thread was refused because there is no such thread: the chat has none, or its first message
    /// was deleted. The text can still be posted in the chat itself.
    #[must_use]
    pub fn is_of_the_thread(&self) -> bool {
        (self.status == 400 && self.code == "BadArgument")
            || (self.status == 404 && self.code == "ActivityNotFoundInConversation")
    }

    /// Whether a post was refused for the message it says it answers, which is gone or is none that one person alone sees.
    #[must_use]
    pub fn is_of_what_it_answers(&self) -> bool {
        matches!(
            self.code.as_str(),
            "INVALID_TARGETED_MESSAGE_ID" | "TARGETED_MESSAGE_EXPIRED_OR_DELETED"
        )
    }

    /// Whether the person has the app and does not want its messages.
    #[must_use]
    pub fn is_blocked(&self) -> bool {
        self.status == 403
            && matches!(
                self.code.as_str(),
                "ConversationBlockedByUser" | "MessageWritesBlocked"
            )
    }
}

/// The bot's token, and for how many seconds it holds. It has no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Token {
    /// The token.
    pub token: String,
    /// The seconds.
    pub seconds: u64,
}

/// Why there is no token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoToken {
    /// Microsoft does not take the bot's secret, or does not know the bot: the operator's to mend.
    Refused,
    /// Anything else, in words that hold nothing of the request or the answer.
    Failed(String),
}

/// One member of a chat, as the service lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The id Teams gives them for this one bot; empty where the service gave none.
    pub user: String,
    /// Their id in the directory, in lower case; empty where the service gave none.
    pub person: String,
    /// The directory they are of, in lower case; empty where the service gave none.
    pub directory: String,
    /// Whether the service says that they are a guest of the directory they were asked for in.
    pub is_a_guest: bool,
    /// Their name, as one line.
    pub name: String,
    /// Their email address and the name they sign in with, in lower case, each once.
    pub addresses: Vec<String>,
}

/// Text as one part of an address: a conversation's id has characters that end a path.
#[must_use]
pub fn encoded(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            written.push(char::from(byte));
        } else {
            written.push_str(&format!("%{byte:02X}"));
        }
    }
    written
}

/// Asks for the bot's token for `scope`, which is [`SERVICE`] or [`GRAPH_SCOPE`]. `login` is [`LOGIN`], or a stand-in's.
#[must_use]
pub fn token_request(login: &str, directory: &str, app_id: &str, secret: &str, scope: &str) -> HttpRequest {
    HttpRequest {
        method: "POST",
        url: format!("{login}/{}/oauth2/v2.0/token", encoded(directory)),
        headers: vec![
            ("Content-Type", "application/x-www-form-urlencoded".to_owned()),
            ("Accept", "application/json".to_owned()),
        ],
        body: Some(format!(
            "grant_type=client_credentials&client_id={}&client_secret={}&scope={}",
            encoded(app_id),
            encoded(secret),
            encoded(scope)
        )),
    }
}

/// Reads the answer to [`token_request`].
///
/// # Errors
/// [`NoToken`], as it names.
pub fn token_answer(status: u16, body: &str) -> Result<Token, NoToken> {
    let answer = Json::parse(body).unwrap_or(Json::Null);
    let error = answer.member("error").and_then(Json::as_str).unwrap_or("");
    if matches!(error, "invalid_client" | "unauthorized_client") {
        return Err(NoToken::Refused);
    }
    let token = filled(answer.get("access_token"));
    match token.filter(|_| is_ok(status)) {
        Some(token) => Ok(Token {
            token: token.to_owned(),
            seconds: answer
                .member("expires_in")
                .and_then(|seconds| seconds.text().parse().ok())
                .unwrap_or(0),
        }),
        None => Err(NoToken::Failed(format!(
            "Microsoft answered {status} when the bot's token was asked for"
        ))),
    }
}

fn authorization(token: &str) -> (&'static str, String) {
    ("Authorization", format!("Bearer {token}"))
}

fn in_conversation(service_url: &str, conversation: &str) -> String {
    let service = service_url.trim_end_matches('/');
    format!("{service}/v3/conversations/{}", encoded(conversation))
}

/// Asks who one member of a chat is.
#[must_use]
pub fn member_request(token: &str, service_url: &str, conversation: &str, user: &str) -> HttpRequest {
    asks(
        token,
        format!(
            "{}/members/{}",
            in_conversation(service_url, conversation),
            encoded(user)
        ),
    )
}

/// Reads the answer to [`member_request`].
///
/// # Errors
/// The service refused the call, or its answer could not be read.
pub fn member_answer(status: u16, body: &str) -> Result<Member, Failed> {
    read(status, body).map(|answer| member(&answer))
}

fn member(answer: &Json) -> Member {
    let text = |name: &str| answer.member(name).and_then(Json::as_str).unwrap_or("");
    // One page has the first name for it, and the service's own answers have been seen with the second.
    let person = [text("aadObjectId"), text("objectId")]
        .into_iter()
        .find(|id| !id.is_empty())
        .unwrap_or("");
    let mut addresses: Vec<String> = Vec::new();
    for address in [text("email"), text("userPrincipalName")] {
        let address = address.to_lowercase();
        if crate::mail::is_address(&address) && !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    Member {
        user: text("id").to_owned(),
        person: person.to_lowercase(),
        directory: text("tenantId").to_lowercase(),
        is_a_guest: text("userRole").eq_ignore_ascii_case("guest"),
        name: cut_chars(&one_line(text("name")), MOST_OF_A_NAME),
        addresses,
    }
}

/// Asks for one page of the members of a Teams team, by its id or a channel's. `after` is what the page before it ended with.
#[must_use]
pub fn members_request(
    token: &str,
    service_url: &str,
    conversation: &str,
    after: Option<&str>,
) -> HttpRequest {
    let after = after.map_or_else(String::new, |after| {
        format!("&continuationToken={}", encoded(after))
    });
    asks(
        token,
        format!(
            "{}/pagedMembers?pageSize={MEMBERS_AT_ONCE}{after}",
            in_conversation(service_url, conversation)
        ),
    )
}

/// Reads the answer to [`members_request`]: the page, and what to ask for the next one with, where there is one.
///
/// # Errors
/// The service refused the call, or its answer could not be read.
pub fn members_answer(status: u16, body: &str) -> Result<(Vec<Member>, Option<String>), Failed> {
    let answer = read(status, body)?;
    let members = answer.member("members").map(Json::items).unwrap_or_default();
    let next = filled(answer.get("continuationToken")).map(str::to_owned);
    Ok((members.iter().map(member).collect(), next))
}

/// What the service says of a Teams team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Team {
    /// Its name, as one line.
    pub name: String,
    /// Its id in the directory, where the service gave it.
    pub group: Option<String>,
}

/// Asks what a Teams team is called.
#[must_use]
pub fn team_request(token: &str, service_url: &str, team: &str) -> HttpRequest {
    asks(token, of_team(service_url, team))
}

/// Reads the answer to [`team_request`].
///
/// # Errors
/// The service refused the call, or its answer could not be read.
pub fn team_answer(status: u16, body: &str) -> Result<Team, Failed> {
    let answer = read(status, body)?;
    let text = |name: &str| answer.member(name).and_then(Json::as_str).unwrap_or("");
    Ok(Team {
        name: cut_chars(&one_line(text("name")), MOST_OF_A_NAME),
        group: Some(text("aadGroupId").to_lowercase()).filter(|id| is_directory_id(id)),
    })
}

/// Asks which channels a Teams team has.
#[must_use]
pub fn channels_request(token: &str, service_url: &str, team: &str) -> HttpRequest {
    asks(token, format!("{}/conversations", of_team(service_url, team)))
}

/// A channel, as the bot service lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its id.
    pub id: String,
    /// Its name, as one line; empty for the first channel, whose id is the team's.
    pub name: String,
    /// Whether the list says that it is a standard one.
    pub is_standard: bool,
}

/// Reads the answer to [`channels_request`]. Asked for a shared channel as if it were a team, the service lists nothing.
///
/// # Errors
/// The service refused the call, or its answer could not be read.
pub fn channels_answer(status: u16, body: &str) -> Result<Vec<Listed>, Failed> {
    let answer = read(status, body)?;
    let channels = answer
        .member("conversations")
        .map(Json::items)
        .unwrap_or_default();
    let text = |of: &Json, name: &str| of.member(name).and_then(Json::as_str).unwrap_or("").to_owned();
    Ok(channels
        .iter()
        .map(|channel| Listed {
            id: text(channel, "id"),
            name: cut_chars(&one_line(&text(channel, "name")), MOST_OF_A_NAME),
            is_standard: text(channel, "type") == "standard",
        })
        .filter(|channel| is_channel_id(&channel.id))
        .collect())
}

/// What kind a channel is. It is said when the channel is made, and never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelKind {
    /// Everybody in the team is in it.
    Standard,
    /// Some of the team are.
    Private,
    /// People from outside the team can be, and from other organizations.
    Shared,
}

/// Asks Microsoft Graph what kind a channel is, and what it is called. `graph` is [`GRAPH`], or a stand-in's; `group` is the
/// team's id in the directory. A shared one is only called so when the request asks for the newer words.
#[must_use]
pub fn channel_request(token: &str, graph: &str, group: &str, channel: &str) -> HttpRequest {
    let mut request = asks(
        token,
        format!(
            "{graph}/v1.0/teams/{}/channels/{}?$select=id,displayName,membershipType",
            encoded(group),
            encoded(channel)
        ),
    );
    request
        .headers
        .push(("Prefer", "include-unknown-enum-members".to_owned()));
    request
}

/// Reads the answer to [`channel_request`]: the kind, `None` for a word that is not known, and the name.
///
/// # Errors
/// Graph refused the call, or its answer could not be read.
pub fn channel_answer(status: u16, body: &str) -> Result<(Option<ChannelKind>, String), Failed> {
    let answer = read(status, body)?;
    let text = |name: &str| answer.member(name).and_then(Json::as_str).unwrap_or("");
    let kind = match text("membershipType") {
        "standard" => Some(ChannelKind::Standard),
        "private" => Some(ChannelKind::Private),
        "shared" => Some(ChannelKind::Shared),
        _ => None,
    };
    Ok((kind, cut_chars(&one_line(text("displayName")), MOST_OF_A_NAME)))
}

fn of_team(service_url: &str, team: &str) -> String {
    format!("{}/v3/teams/{}", service_url.trim_end_matches('/'), encoded(team))
}

fn asks(token: &str, url: String) -> HttpRequest {
    HttpRequest {
        method: "GET",
        url,
        headers: vec![authorization(token), ("Accept", "application/json".to_owned())],
        body: None,
    }
}

/// Asks for a person's chat with the bot by their id in the directory. Microsoft answers with the one there is, and
/// refuses with 403 where they do not have the app: a post into the chat of somebody who took the app away is refused in
/// the words for one who blocked the bot (both seen on 2026-12-28).
#[must_use]
pub fn chat_request(
    token: &str,
    service_url: &str,
    app_id: &str,
    directory: &str,
    person: &str,
) -> HttpRequest {
    HttpRequest {
        method: "POST",
        url: format!("{}/v3/conversations", service_url.trim_end_matches('/')),
        headers: vec![
            authorization(token),
            ("Content-Type", "application/json; charset=utf-8".to_owned()),
        ],
        body: Some(stringify(&serde_json::json!({
            "isGroup": false,
            "bot": {"id": format!("28:{app_id}")},
            "members": [{"id": person}],
            "tenantId": directory,
        }))),
    }
}

/// A message as it is posted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// The text, in the formatting Teams reads by default.
    pub text: String,
    /// Whom it may mention. One whose mark is not in the text is left out.
    pub mentions: Vec<Mention>,
    /// The one person who sees it, in a channel, by the id Teams gives them for this one bot. It is gone after a day, and
    /// nobody can answer it.
    pub only_for: Option<String>,
    /// The message it answers, where only that person sees that one too. Teams shows its words above the answer.
    pub answers: Option<String>,
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

/// Posts a message in a chat or a channel, where it starts a thread.
#[must_use]
pub fn post_request(token: &str, service_url: &str, conversation: &str, text: &Text) -> HttpRequest {
    let url = format!("{}/activities", in_conversation(service_url, conversation));
    message_request(token, url, text)
}

/// Posts a message in the thread under `root`. `threads` is the chat's other id, or the channel's own
/// ([`crate::msteams::Place::threads`]): the service takes no other here. [`post_answer`] reads what comes back.
#[must_use]
pub fn reply_request(token: &str, service_url: &str, threads: &str, root: &str, text: &Text) -> HttpRequest {
    let url = format!(
        "{}/replyChains/{}",
        in_conversation(service_url, threads),
        encoded(root)
    );
    message_request(token, url, text)
}

/// Puts [`REACTION`] on a person's message. A second one changes nothing. Microsoft's pages show no request for it: it is
/// the one that its own kit makes (`microsoft/teams.ts`, `clients/reaction/reaction.ts`, read on 2026-12-28).
#[must_use]
pub fn react_request(token: &str, service_url: &str, conversation: &str, message: &str) -> HttpRequest {
    HttpRequest {
        method: "PUT",
        url: format!(
            "{}/activities/{}/reactions/{REACTION}",
            in_conversation(service_url, conversation),
            encoded(message)
        ),
        // Some of Microsoft's servers refuse a request without a length, though it has no body (seen on 2026-12-28).
        headers: vec![authorization(token), ("Content-Length", "0".to_owned())],
        body: None,
    }
}

fn message_request(token: &str, url: String, text: &Text) -> HttpRequest {
    #[derive(Serialize)]
    struct Message<'a> {
        r#type: &'static str,
        text: &'a str,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        entities: Vec<Entity<'a>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        recipient: Option<Account<'a>>,
    }
    #[derive(Serialize)]
    #[serde(tag = "type")]
    enum Entity<'a> {
        #[serde(rename = "mention")]
        Mention { text: String, mentioned: Account<'a> },
        #[serde(rename = "targetedMessageInfo", rename_all = "camelCase")]
        Answers { message_id: &'a str },
    }
    #[derive(Serialize)]
    struct Account<'a> {
        id: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<&'a str>,
    }
    let mentions = text
        .mentions
        .iter()
        .filter(|mention| text.text.contains(&mention.mark()));
    let mentions = mentions.map(|mention| Entity::Mention {
        text: mention.mark(),
        mentioned: Account {
            id: &mention.id,
            name: Some(&mention.name),
        },
    });
    let answers = text.answers.as_deref();
    let answers = answers.map(|message_id| Entity::Answers { message_id });
    let entities = mentions.chain(answers).collect();
    let only_for = text.only_for.as_deref();
    HttpRequest {
        method: "POST",
        url: match only_for {
            Some(_) => format!("{url}?isTargetedActivity=true"),
            None => url,
        },
        headers: vec![
            authorization(token),
            ("Content-Type", "application/json; charset=utf-8".to_owned()),
        ],
        body: Some(stringify(&Message {
            r#type: "message",
            text: &text.text,
            entities,
            recipient: only_for.map(|id| Account { id, name: None }),
        })),
    }
}

/// Reads the answer to [`post_request`]: the message's id. A post that was taken and got no id has none, and is
/// posted all the same.
///
/// # Errors
/// The service refused the post.
pub fn post_answer(status: u16, body: &str) -> Result<Option<String>, Failed> {
    match read(status, body) {
        Ok(answer) => Ok(filled(answer.get("id")).map(str::to_owned)),
        Err(_) if is_ok(status) => Ok(None),
        Err(failed) => Err(failed),
    }
}

/// An answer of the service's. A failure names itself in `error.code`, and some in a text of JSON under `message`.
fn read(status: u16, body: &str) -> Result<Json, Failed> {
    let answer = Json::parse(body);
    if is_ok(status)
        && let Some(answer) = answer
    {
        return Ok(answer);
    }
    let answer = answer.unwrap_or(Json::Null);
    let nested = answer
        .member("message")
        .and_then(Json::as_str)
        .and_then(Json::parse);
    let named = [
        answer.member("error").and_then(|error| error.member("code")),
        nested.as_ref().and_then(|nested| nested.member("subCode")),
    ];
    let is_word = |code: &&str| {
        let is_of_a_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        !code.is_empty() && code.len() <= 60 && code.bytes().all(is_of_a_word)
    };
    let code = named
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .find(is_word)
        .unwrap_or("")
        .to_owned();
    let message = match (is_ok(status), code.is_empty()) {
        (true, _) => "Microsoft Teams answered something that could not be read".to_owned(),
        (false, true) => format!("Microsoft Teams answered {status}"),
        (false, false) => format!("Microsoft Teams answered {status}, {code}"),
    };
    Err(Failed {
        status,
        code,
        message,
    })
}
