//! What the Teams gateway says and decides between its calls, as [`super::slack`] does for Slack.

use super::{Sending, failure, ignored, not_delivered_key};
use crate::connector::Answer;
use crate::msteams::{Outbound, Target};
use crate::resolve::{Direction, Envelope, ThreadKind, ThreadRow};
use crate::text::excerpt;

/// The summary of the note that tells a session its message was not delivered.
pub const NOT_DELIVERED_SUMMARY: &str = "teams gateway: not delivered";

/// The answer to a request that does not carry a token of Microsoft's for this bot. It does not say what is wrong
/// with it: whoever forges one is not told how far they came.
#[must_use]
pub fn answer_unsigned() -> Answer {
    failure(
        401,
        "the request is not signed by Microsoft for this gateway's bot",
    )
}

/// The answer to a request that is Microsoft's and not for this gateway: of another directory, or of a service the
/// bot's token does not go to.
#[must_use]
pub fn answer_not_ours() -> Answer {
    failure(403, "the request is not of this gateway's directory")
}

/// The answer to a request that could not be read.
#[must_use]
pub fn answer_unreadable() -> Answer {
    failure(400, "the request is no activity")
}

/// The answer to a request the gateway does not carry.
#[must_use]
pub fn answer_ignored(reason: &str) -> Answer {
    ignored(reason)
}

/// The answer to a request the gateway is done with. Microsoft reads the status alone.
#[must_use]
pub fn answer_taken() -> Answer {
    Answer {
        status: 200,
        body: "{}".to_owned(),
    }
}

/// The note to a session whose message could not be delivered.
#[must_use]
pub fn undeliverable(env: &Envelope, reason: &str) -> Sending {
    Sending {
        recipient_session_id: env.sender.session_id.clone(),
        body: format!(
            "The Teams gateway could not deliver your message {}: {reason}",
            env.message_id
        ),
        summary: NOT_DELIVERED_SUMMARY.to_owned(),
        reply_to: Some(env.message_id.clone()),
        idempotency_key: not_delivered_key(&env.message_id),
    }
}

/// Why a message goes to nobody: the person never added the app, or took it away. Microsoft lets a bot write to
/// nobody else.
#[must_use]
pub fn nobody(target: &Target, bot_name: &str) -> String {
    format!(
        "nobody who added {bot_name} in Microsoft Teams is known by \"{target}\". Once they add the app there, or write it a word if they have it already, this message can be sent again"
    )
}

/// Why a message goes to nobody when two people are known by one address.
#[must_use]
pub fn several(target: &Target) -> String {
    format!("more than one person in Microsoft Teams is known by \"{target}\"")
}

/// Why a message goes to nobody while Microsoft does not say whose an address or a chat is.
#[must_use]
pub fn unsaid(target: &Target) -> String {
    match target {
        Target::Address(_) => format!(
            "Microsoft did not say for a quarter of an hour whether somebody in Microsoft Teams is known by \"{target}\". Try again later, or write to their id in the directory"
        ),
        Target::Person(_) => format!(
            "Microsoft did not say for a quarter of an hour which chat in Microsoft Teams is the one of \"{target}\". Try again later"
        ),
    }
}

/// Why a message was not taken by the chat of a person who took the app away.
#[must_use]
pub fn gone(target: &Target, bot_name: &str) -> String {
    format!("\"{target}\" no longer has {bot_name} in Microsoft Teams")
}

/// Why a message was not taken by the chat of a person who blocked the app.
#[must_use]
pub fn blocked(target: &Target, bot_name: &str) -> String {
    format!("\"{target}\" blocked {bot_name} in Microsoft Teams")
}

/// Why a message may or may not have arrived.
#[must_use]
pub fn unanswered(why: &str) -> String {
    format!("{why}. It may have arrived all the same, so it is not sent a second time")
}

/// The thread row of a session's message that was posted: its chat, and the message that starts its thread. A post
/// that got no id is remembered as carried, and by no thread.
#[must_use]
pub fn thread_row_out(
    env: &Envelope,
    out: &Outbound,
    conversation: &str,
    person: &str,
    posted: Option<&str>,
) -> ThreadRow {
    let about = env.summary.as_deref().filter(|summary| !summary.is_empty());
    ThreadRow {
        brigade_message_id: env.message_id.clone(),
        direction: Direction::Out,
        session_id: env.sender.session_id.clone(),
        address: conversation.to_owned(),
        mail_message_id: posted.map(str::to_owned),
        provider_mail_id: posted.map(str::to_owned),
        subject: Some(excerpt(about.unwrap_or(&out.text), super::slack::SUBJECT_CHARS)),
        kind: Some(ThreadKind::MsTeams),
        actor: Some(person.to_owned()),
    }
}
