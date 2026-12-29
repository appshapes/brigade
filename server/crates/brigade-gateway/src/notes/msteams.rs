//! What the Teams gateway says and decides between its calls, as [`super::slack`] does for Slack.

use super::{Sending, failure, ignored, not_delivered_key};
use crate::connector::Answer;
use crate::js;
use crate::msteams::{Inbound, MOST_BYTES, Mention, Outbound, Place, Target, escape, utf16_bytes};
use crate::resolve::{
    BrigadeBody, Direction, Envelope, HARNESS as MAIL_HARNESS, How, MAX_SUMMARY_CHARS, Named, Refusal,
    SessionRecord, TeamRecipient, TeamSessions, ThreadKind, ThreadRow, is_gateway_session,
};
use crate::text::{cut_chars, excerpt, one_line};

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

// ---- What a person is told --------------------------------------------------------------------------------
//
// The words are the design lane's drawing beside the plan. Each is HTML, with every name in it escaped.

/// The line that names a session, as a person types it.
const TO_LINE: &str = "<code>to: &#60;session or member&#62;</code>";

/// What everybody in a Teams team is told of the bot: they agreed to nothing, whoever added it did.
pub(crate) fn is_sent_everything(bot_name: &str) -> String {
    let bot = escape(bot_name);
    format!(
        "Microsoft sends {bot} every message of this team's standard channels, and of any other channel it is added to. {bot} passes on those that name it or reply in its threads, answers <code>/sessions</code> and <code>/help</code>, drops the others, and keeps nothing of those. In a shared channel it drops them all and answers nobody."
    )
}

/// Where a person reads an answer of the gateway's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot<'a> {
    /// In their chat with the bot.
    Chat,
    /// In a channel, where a message has to name the bot, which is called this.
    Channel(&'a str),
}

impl Spot<'_> {
    /// How a new message to a session is begun there; the line to begin it with follows.
    fn begins(self) -> String {
        match self {
            Self::Chat => "start a new message with a line".to_owned(),
            Self::Channel(bot) => format!(
                "start a new message that mentions {}, with a first line",
                escape(bot)
            ),
        }
    }

    /// How the list of sessions is asked for there, a sentence. In a channel it says to choose the command: written out and sent
    /// before Teams has shown its list, everybody sees it, though not the answer.
    fn sessions(self) -> &'static str {
        match self {
            Self::Chat => "<code>sessions</code> shows who is working.",
            Self::Channel(_) => {
                "To see who is working, type <code>/</code> and choose <code>sessions</code>."
            }
        }
    }
}

/// What stands between two paragraphs, so that Teams shows them apart.
const BETWEEN: &str = "<br><br>";

fn paragraphs(parts: &[String]) -> String {
    parts.join(BETWEEN)
}

fn bold(text: &str) -> String {
    format!("<b>{}</b>", escape(text))
}

/// "Brigade team harbour", or several of them. "Team" alone is Microsoft's word there.
fn named(teams: &[&str]) -> String {
    let names: Vec<String> = teams.iter().map(|name| bold(name)).collect();
    match names.split_last() {
        None => "your Brigade team".to_owned(),
        Some((only, [])) => format!("Brigade team {only}"),
        Some((last, others)) => format!("Brigade teams {} and {last}", others.join(", ")),
    }
}

/// What a person reads once, when they add the app, and whenever they ask for `help`.
#[must_use]
pub fn greeting(bot_name: &str, teams: &[&str]) -> String {
    paragraphs(&[
        format!(
            "This is {}. It carries messages between you and the coding sessions of {}.",
            escape(bot_name),
            named(teams)
        ),
        "A session can write to you here from now on. To answer it, choose <b>Reply with quote</b> on its message. Once the two of you have a thread, write there."
            .to_owned(),
        format!(
            "To write first, say <code>sessions</code> to see who is working. Start your message with a line {TO_LINE}, and write the text on the next line. An arrow on your message says that it went on to the session."
        ),
    ])
}

/// What everybody in a Teams team reads once, when somebody adds the app to it. `by` is who did, where Microsoft said it.
#[must_use]
pub fn team_greeting(bot_name: &str, teams: &[&str], by: Option<&Mention>) -> String {
    let bot = escape(bot_name);
    let first = match by {
        Some(by) => format!("{} added {bot}.", by.mark()),
        None => format!("This is {bot}."),
    };
    paragraphs(&[
        format!(
            "{first} It carries messages between this team and the coding sessions of {}.",
            named(teams)
        ),
        "A session can write in the channels here, and a reply in its thread goes back to it. An arrow on the reply says that it did."
            .to_owned(),
        format!(
            "To write first, mention {bot} with a first line {TO_LINE}, and write the text on the next line. To see who is working, type <code>/</code> and choose <code>sessions</code>; you alone see the answer."
        ),
        is_sent_everything(bot_name),
    ])
}

/// The sessions that are there now, team by team, and the teams that could not be asked. `gateways` are the gateway's own
/// sessions. A list that would be longer than Teams takes ends with how many are left out.
#[must_use]
pub fn sessions(teams: &[TeamSessions<'_>], gateways: &[&str], left_out: usize) -> String {
    let mut sorted: Vec<&TeamSessions<'_>> = teams.iter().collect();
    sorted.sort_by(|x, y| js::locale_compare(x.team_name, y.team_name));
    let mut parts: Vec<String> = Vec::new();
    let mut rows = Rows::default();
    for team in sorted {
        parts.push(format!(
            "Sessions on Brigade team {} right now (names and labels are their owners' own words):",
            bold(team.team_name)
        ));
        let mut listed = team.sessions.iter().filter(|session| {
            !gateways.contains(&session.session_id.as_str())
                && !is_gateway_session(session)
                && session.state != "offline"
        });
        let mut nobody = true;
        for session in listed.by_ref() {
            nobody = false;
            parts.extend(rows.next((session, None)));
        }
        if nobody {
            parts.push("No session is working there.".to_owned());
        }
    }
    parts.extend(rows.more());
    parts.extend(super::slack::not_connected(left_out));
    paragraphs(&parts)
}

/// The rows of one answer, which together leave room for what stands around them: a longer answer Teams does not take.
#[derive(Default)]
struct Rows {
    taken: usize,
    unnamed: usize,
}

impl Rows {
    /// The next row, unless it or one before it had no room.
    fn next(&mut self, one: Named<'_>) -> Option<String> {
        let row = row(one);
        let taken = self.taken + utf16_bytes(&row) + utf16_bytes(BETWEEN);
        if self.unnamed > 0 || taken > MOST_BYTES - 8_000 {
            self.unnamed += 1;
            return None;
        }
        self.taken = taken;
        Some(row)
    }

    /// How many had none.
    fn more(&self) -> Option<String> {
        (self.unnamed > 0).then(|| format!("And {} more.", self.unnamed))
    }
}

fn five(session: &SessionRecord) -> String {
    format!(
        "<code>{}</code>",
        escape(js::utf16_suffix(&session.session_id, 5))
    )
}

/// One session of a list, with its team where that is given.
fn row((session, team): Named<'_>) -> String {
    let label = session.human_label.as_deref().filter(|label| !label.is_empty());
    let beside: String = [label, team]
        .into_iter()
        .flatten()
        .map(|fact| format!(" · {}", escape(fact)))
        .collect();
    let doing = session
        .session_description
        .as_deref()
        .filter(|line| !line.is_empty());
    let doing = doing.map_or_else(String::new, |line| format!("<br>↳ {}", escape(&one_line(line))));
    format!(
        "{} {} <i>{}</i>{beside}{doing}",
        five(session),
        escape(&session.session_name),
        escape(&session.state)
    )
}

/// The answer to `sessions`: [`sessions`]' list, and how to write to one of them, with the first one's characters.
#[must_use]
pub fn sessions_answer(list: &str, spot: Spot<'_>) -> String {
    // Every name in the list is escaped, so the first of these is a session's characters.
    let first = list
        .split_once("<code>")
        .and_then(|(_, after)| after.split_once("</code>"));
    let Some((five, _)) = first else {
        return list.to_owned();
    };
    let how = match spot {
        Spot::Chat => "start a message with a line".to_owned(),
        Spot::Channel(bot) => format!("mention {} with a first line", escape(bot)),
    };
    paragraphs(&[
        list.to_owned(),
        format!(
            "To write to one, {how} <code>to: {five}</code>. A session's name or a member's label does as well."
        ),
    ])
}

/// What a person is told whose message names no session and is in no session's thread. `last` is the session that wrote to
/// them last, and whether it did so in a thread: its message is what they most likely meant to answer, and it is not guessed.
/// The line with its characters is there for a client that says of no message which one it quotes. In a channel many
/// sessions write, so there it is none.
#[must_use]
pub fn unaddressed(last: Option<(&SessionRecord, bool)>, spot: Spot<'_>) -> String {
    let mut parts = vec!["The message was not sent, because it names no session.".to_owned()];
    match last {
        Some((session, in_thread)) => {
            let how = if in_thread {
                "write in the thread where it answered you"
            } else {
                "choose <b>Reply with quote</b> on its message"
            };
            parts.push(format!(
                "To answer {}, {how}. Or start a new message with a line <code>to: {}</code>, and write the text on the next line.",
                bold(&session.session_name),
                escape(js::utf16_suffix(&session.session_id, 5))
            ));
            parts.push("<code>sessions</code> shows who else you can write to.".to_owned());
        }
        None => parts.push(format!(
            "To write to a session, {} {TO_LINE}, and write the text on the next line. {}",
            spot.begins(),
            spot.sessions()
        )),
    }
    paragraphs(&parts)
}

/// What a person is told who quoted a message, or wrote in a thread, that no one session is known to be of.
#[must_use]
pub fn unknown_answer(spot: Spot<'_>) -> String {
    let begins = spot.begins();
    let (first, rest) = begins.split_at(1);
    format!(
        "The message was not sent: Brigade does not know which session it answers. {}{rest} {TO_LINE}. {}",
        first.to_uppercase(),
        spot.sessions()
    )
}

/// What a person is told who wrote something to the bot in a channel that nobody else sees, and that is no command. Teams takes
/// no reply to such a message, so a session's answer could only stand in the open.
#[must_use]
pub fn unseen(bot_name: &str) -> String {
    let bot = escape(bot_name);
    format!(
        "The message was not sent, because only you can see it here, and a session's answer would be seen by everybody. Write it again in a new message that mentions {bot}, or in your own chat with {bot} if the others should not see it. Only <code>/sessions</code> and <code>/help</code> work this way."
    )
}

/// What a person is told whose message has no words. Brigade carries nothing else.
#[must_use]
pub fn wordless() -> String {
    "The message was not sent, because it has no text. Brigade carries text only, and no files or pictures."
        .to_owned()
}

/// What a person is told who named a session and wrote nothing under the line. On a computer Enter sends a message, so many a
/// text will stand on that line itself.
#[must_use]
pub fn nothing_below() -> String {
    "The message was not sent, because there is no text below its first line. Please write a new one, with the text on the next line; on a computer, Shift+Enter begins one. Brigade carries no files or pictures."
        .to_owned()
}

/// What a person is told when the lines at the top of their message could not be read.
#[must_use]
pub fn invalid(reason: &str) -> String {
    format!(
        "The message was not sent: the lines at its top could not be read: {}. {ANEW}",
        escape(reason)
    )
}

/// People on Teams mend a message by changing it, and Brigade is not told what changed.
const ANEW: &str = "Please write a new message; Brigade does not see a change to the old one.";

/// What a person is told when their message names no session it can go to. `refusal` is the resolver's. Under it stand the
/// sessions that it has the person choose from, with the sentence on the `left_out` teams that were not asked; where it
/// has none, `list` does.
#[must_use]
pub fn not_sent(refusal: &Refusal<'_>, list: &str, spot: Spot<'_>, left_out: usize) -> String {
    let sentence = refusal.sentence(&escape(&refusal.why));
    let Some((five, _)) = refusal.to_write() else {
        return paragraphs(&[format!("{sentence} {ANEW}"), list.to_owned()]);
    };
    let mut rows = Rows::default();
    let mut parts = vec![sentence];
    parts.extend(refusal.instead.iter().filter_map(|one| rows.next(*one)));
    parts.extend(rows.more());
    parts.extend(super::slack::not_connected(left_out));
    parts.push(format!(
        "Please {} <code>to: {}</code>, and write the text on the next line. Brigade does not see a change to the old one.",
        spot.begins(),
        escape(five)
    ));
    paragraphs(&parts)
}

/// What a person is told when the team's server did not take their message.
#[must_use]
pub fn refused(code: &str, detail: &str) -> String {
    format!(
        "The message was not sent. {}",
        escape(&super::refused(code, detail))
    )
}

/// What a person is told when the gateway failed on their message. Microsoft may never deliver it again.
#[must_use]
pub fn failed() -> String {
    "The message was not sent, because something went wrong on the Brigade server. Please write it again later.".to_owned()
}

/// What a person is told whose message nobody read in the time the server keeps an unread one. `session` is the name of the
/// session it was for. In a channel `writer` is mentioned, since others read it too.
#[must_use]
pub fn never_read(session: &str, writer: Option<&Mention>) -> String {
    let to = writer.map_or_else(String::new, |writer| format!("{} ", writer.mark()));
    format!(
        "{to}Your message to {} was not read in 7 days, and it is no longer kept. Write it again if it still matters.",
        bold(session)
    )
}

/// What somebody is told whom Microsoft does not know in the chat they wrote in.
#[must_use]
pub fn stranger() -> String {
    "The message was not sent: only people of this organization's directory can write to a session."
        .to_owned()
}

/// What a person is told while Microsoft does not say who they are.
#[must_use]
pub fn unplaced() -> String {
    "The message was not sent, because Microsoft did not say who you are just now. Please write it again in a minute.".to_owned()
}

/// What a person is told in a channel whose kind Microsoft does not say, which may be one that is not served.
#[must_use]
pub fn kind_unsaid(bot_name: &str) -> String {
    let bot = escape(bot_name);
    format!(
        "The message was not sent, because Microsoft did not say what kind of channel this is, and {bot} does not work in shared ones. Please write it again in a minute. If that does not help, ask an owner of this team to remove {bot} from the team, add it again and agree to what it asks for."
    )
}

/// Where a session's answer to a person's message will stand, seen from the note that says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    /// In the thread the note stands in.
    InThisThread,
    /// Below the note.
    Here,
    /// In the thread of the person's message, when the note may stand somewhere else.
    InYourThread,
}

/// Whether a person reads in words where their message went. Whoever named the session by its id has the arrow, which says it
/// all.
#[must_use]
pub fn is_said(recipient: &TeamRecipient<'_>, left_out: usize) -> bool {
    left_out > 0 || !matches!(recipient.recipient.how, How::Id | How::Tail)
}

/// Says where a person's message went. Whoever named a member reads which of their sessions it is, and which others there are; whoever used a name,
/// whose it is, since a name is its owner's own choice.
#[must_use]
pub fn sent_note(
    recipient: &TeamRecipient<'_>,
    connected: usize,
    left_out: usize,
    answer: Answered,
) -> String {
    let found = &recipient.recipient;
    let name = |session: &SessionRecord| format!("{} ({})", bold(&session.session_name), five(session));
    let state = &found.session.state;
    let is_offline = state == "offline";
    let mut text = format!("Sent to {}", name(found.session));
    if connected + left_out > 1 {
        text.push_str(&format!(" on Brigade team {}", bold(recipient.team_name)));
    }
    let label = found.session.human_label.as_deref().map(js::trim).unwrap_or("");
    let whose = if label.is_empty() {
        "a member with no label".to_owned()
    } else {
        escape(label)
    };
    match &found.who {
        Some(who) if is_offline => text.push_str(&format!(
            ", a session of {}, which is offline; the message waits for it.",
            escape(who)
        )),
        Some(who) => text.push_str(&format!(
            ", the {} session of {} seen most recently.",
            escape(state),
            escape(who)
        )),
        None if is_offline => text.push_str(&format!(
            ", a session of {whose}, which is offline; the message waits for it."
        )),
        None => text.push_str(&format!(", an {} session of {whose}.", escape(state))),
    }
    let others: Vec<String> = found
        .others
        .iter()
        .filter(|session| session.state != "offline")
        .map(|session| name(session))
        .collect();
    if !others.is_empty() {
        text.push_str(&format!(" Also there: {}.", others.join(", ")));
    }
    text.push_str(match answer {
        Answered::InThisThread => " Its answer comes in this thread.",
        Answered::Here => " Its answer comes here.",
        Answered::InYourThread => " Its answer comes in the thread of your message.",
    });
    match super::slack::not_connected(left_out) {
        Some(sentence) => paragraphs(&[text, sentence]),
        None => text,
    }
}

// ---- What a person's message becomes ----------------------------------------------------------------------

/// The key a person's message is known by when Microsoft delivers it twice, and the idempotency key of the Brigade message
/// it becomes. The chat is in it, because a message's id is its time; `digest` is of the two, since a chat's id is long.
#[must_use]
pub fn received_key(digest: &str) -> String {
    format!("msteams:{digest}")
}

/// How the summary of a person's message begins, whatever they wrote. A session's plugin takes a message whose summary begins
/// `Plan invitation: ` for one of a teammate's session, unless it knows the first line of the body for a gateway's, and
/// no plugin up to 0.73.0 knows this gateway's.
const SUMMARY_OPENING: &str = "Microsoft Teams: ";

/// The Brigade message a person's words become. `carried` is [`crate::msteams::inbound_body`]'s.
#[must_use]
pub fn send(
    key: &str,
    recipient_session_id: &str,
    carried: &BrigadeBody,
    summary: Option<&str>,
    reply_to: Option<&str>,
) -> Sending {
    let summary = summary
        .filter(|line| !line.trim().is_empty())
        .unwrap_or(&carried.summary);
    Sending {
        recipient_session_id: recipient_session_id.to_owned(),
        body: carried.body.clone(),
        summary: cut_chars(&format!("{SUMMARY_OPENING}{summary}"), MAX_SUMMARY_CHARS),
        reply_to: reply_to.map(str::to_owned),
        idempotency_key: key.to_owned(),
    }
}

/// The thread row of a person's message that went on, so that the session's answer finds the thread.
#[must_use]
pub fn thread_row_in(
    message_id: &str,
    recipient_session_id: &str,
    place: &Place,
    message: &Inbound,
    summary: &str,
) -> ThreadRow {
    ThreadRow {
        brigade_message_id: message_id.to_owned(),
        direction: Direction::In,
        session_id: recipient_session_id.to_owned(),
        address: place.conversation.clone(),
        mail_message_id: Some(message.root.clone()),
        provider_mail_id: Some(message.id.clone()),
        subject: Some(excerpt(summary, super::slack::SUBJECT_CHARS)),
        kind: Some(ThreadKind::MsTeams),
        actor: Some(place.person.clone()),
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
    if target.is_a_channel() {
        return format!(
            "no channel \"{target}\" is known in a team in Microsoft Teams that added {bot_name}. A team's owner adds the app to the team, and to a private channel by mentioning {bot_name} there; a shared channel is not served"
        );
    }
    format!(
        "nobody who added {bot_name} in Microsoft Teams is known by \"{target}\". Once they add the app there, or write it a word if they have it already, this message can be sent again"
    )
}

/// How a message that did not reach an address in Teams gets there all the same: by the team's mail gateway, which takes
/// the same body. Empty for whoever was named another way, and in a team with no such gateway on, or with two, of which
/// none is picked.
#[must_use]
pub fn by_mail(target: &Target, sessions: &[SessionRecord]) -> String {
    let mut mail = sessions
        .iter()
        .filter(|session| session.harness.as_deref() == Some(MAIL_HARNESS) && session.state != "offline");
    match (target, mail.next(), mail.next()) {
        (Target::Address(_), Some(gateway), None) => format!(
            ". The team has a mail gateway too: the same text, its line \"to:\" included, goes to that address by mail when it is sent to the session {}",
            gateway.session_id
        ),
        _ => String::new(),
    }
}

/// Why a message goes to nobody when two people are known by one address, or by one name.
#[must_use]
pub fn several(target: &Target) -> String {
    let instead = match target {
        Target::Name(_) => ". Write to one of them by their email address",
        _ => "",
    };
    format!("more than one person in Microsoft Teams is known by \"{target}\"{instead}")
}

/// Why a message goes to no channel when several have its name. `names` are the channels with their teams' names, each as a
/// line `to:` takes it, or their ids where the whole name is one of several too.
#[must_use]
pub fn several_channels(target: &Target, names: &[String]) -> String {
    let or_its_id = if names.iter().any(|name| name.starts_with("19:")) {
        ", or by its id where one stands here"
    } else {
        ""
    };
    format!(
        "more than one channel in Microsoft Teams is called \"{target}\". Write to one of them by its whole name{or_its_id}: {}",
        names.join(", ")
    )
}

/// Why a message goes to no channel that is there: people of other organizations can be in a shared one.
#[must_use]
pub fn not_served(target: &Target) -> String {
    format!("\"{target}\" is a shared channel in Microsoft Teams, and the gateway writes in none")
}

/// Why a message goes to nobody while Microsoft does not say whose an address or a chat is.
#[must_use]
pub fn unsaid(target: &Target) -> String {
    match target {
        Target::Channel { .. } | Target::ChannelId(_) => format!(
            "Microsoft did not say for a quarter of an hour which channel in Microsoft Teams \"{target}\" is, or of what kind. Try again later"
        ),
        Target::Address(_) | Target::Name(_) => format!(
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

/// The thread row of a session's message that was posted: its chat, and the message that starts its thread, `root` where it
/// went into one. A channel is nobody's, so `person` is empty there. A post that got no id is remembered as carried, and one that starts a thread then by no thread.
#[must_use]
pub fn thread_row_out(
    env: &Envelope,
    out: &Outbound,
    conversation: &str,
    person: &str,
    root: Option<&str>,
    posted: Option<&str>,
) -> ThreadRow {
    let about = env.summary.as_deref().filter(|summary| !summary.is_empty());
    ThreadRow {
        brigade_message_id: env.message_id.clone(),
        direction: Direction::Out,
        session_id: env.sender.session_id.clone(),
        address: conversation.to_owned(),
        mail_message_id: root.or(posted).map(str::to_owned),
        provider_mail_id: posted.map(str::to_owned),
        subject: Some(excerpt(about.unwrap_or(&out.text), super::slack::SUBJECT_CHARS)),
        kind: Some(ThreadKind::MsTeams),
        actor: Some(person.to_owned()).filter(|person| !person.is_empty()),
    }
}
