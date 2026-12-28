//! Microsoft's bot service, as much of it as the Teams gateway uses: the bot's token, one member of a chat, a
//! message in a chat or in one of its threads, and a reaction on a person's.
//!
//! As for Slack ([`super::slack`]), a `…_request` builds the request for the caller to make and the `…_answer` beside
//! it reads what came back. An answer is never repeated in a failure's text but for the service's own code, and only
//! where that is a word: the text reaches a session.

use serde::Serialize;

use crate::connector::{HttpRequest, is_ok, stringify};
use crate::json::{Json, filled};
use crate::text::{cut_chars, one_line};

/// Where the bot's token is asked for.
pub const LOGIN: &str = "https://login.microsoftonline.com";
/// Where the bot service says which keys it signs its requests with.
pub const METADATA: &str = "https://login.botframework.com/v1/.well-known/openidconfiguration";
/// What the token is for.
const SCOPE: &str = "https://api.botframework.com/.default";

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

/// Asks for the bot's token. `login` is [`LOGIN`], or a stand-in's.
#[must_use]
pub fn token_request(login: &str, directory: &str, app_id: &str, secret: &str) -> HttpRequest {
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
            encoded(SCOPE)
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
    HttpRequest {
        method: "GET",
        url: format!(
            "{}/members/{}",
            in_conversation(service_url, conversation),
            encoded(user)
        ),
        headers: vec![authorization(token), ("Accept", "application/json".to_owned())],
        body: None,
    }
}

/// Reads the answer to [`member_request`].
///
/// # Errors
/// The service refused the call, or its answer could not be read.
pub fn member_answer(status: u16, body: &str) -> Result<Member, Failed> {
    let answer = read(status, body)?;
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
    Ok(Member {
        person: person.to_lowercase(),
        directory: text("tenantId").to_lowercase(),
        is_a_guest: text("userRole").eq_ignore_ascii_case("guest"),
        name: cut_chars(&one_line(text("name")), crate::msteams::MOST_OF_A_NAME),
        addresses,
    })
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

/// Posts a message in a chat. `text` is [`crate::msteams::render`]'s, in the formatting Teams reads by default.
#[must_use]
pub fn post_request(token: &str, service_url: &str, conversation: &str, text: &str) -> HttpRequest {
    let url = format!("{}/activities", in_conversation(service_url, conversation));
    message_request(token, url, text)
}

/// Posts a message in the thread under `root`. `threads` is the chat's other id ([`crate::msteams::Place::threads`]):
/// the service takes no other here. [`post_answer`] reads what comes back.
#[must_use]
pub fn reply_request(token: &str, service_url: &str, threads: &str, root: &str, text: &str) -> HttpRequest {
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

fn message_request(token: &str, url: String, text: &str) -> HttpRequest {
    #[derive(Serialize)]
    struct Message<'a> {
        r#type: &'static str,
        text: &'a str,
    }
    HttpRequest {
        method: "POST",
        url,
        headers: vec![
            authorization(token),
            ("Content-Type", "application/json; charset=utf-8".to_owned()),
        ],
        body: Some(stringify(&Message {
            r#type: "message",
            text,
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
        !code.is_empty() && code.len() <= 60 && code.bytes().all(|byte| byte.is_ascii_alphanumeric())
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
