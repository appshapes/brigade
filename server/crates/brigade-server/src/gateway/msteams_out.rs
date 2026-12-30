//! Microsoft Teams, outbound: one turn of one team's gateway.
//!
//! It is Slack's turn ([`super::slack_out`]) with Teams' calls: what waits is taken oldest first, the person found
//! among those who added the app, the text posted in their chat, the thread kept and the message acknowledged. A
//! message that cannot be delivered is acknowledged once its sender was told. One that Microsoft says to try later, and
//! all of them while the bot has no token, stay in the inbox.
//!
//! A message to a channel goes to one of a Teams team that added the app, of a kind that is served, and starts a thread there.
//! Which channels a team has, the turn asks when the app is added, when something of the team changed, and when a name is
//! not known.
//!
//! Whose an address is, Microsoft is asked here: of everybody who has just added the app, and again
//! when a message is to an address and what is known is a day old. (Of somebody who writes, the endpoint asks it.) A turn gives it a few seconds, since the other gateways
//! wait for it, and goes on in the next one. Nobody is said to be unknown before Microsoft has answered for everybody.

use std::time::Instant;

use brigade_gateway::msteams::{self as rules, Mention, Rendering, Target};
use brigade_gateway::notes::{self, msteams as nt};
use brigade_gateway::providers::msteams::{Failed, NoToken, Text};
use brigade_gateway::{Direction, Envelope, ThreadLookup};
use tokio::sync::watch;

use super::msteams::{MsTeamsSide, Trouble};
use super::presence::Failure;
use super::served::{EndedUnread, Served};
use super::state::{Channel, Greeting, Kind, Place, Team};
use super::turns::{Tally, tell_sender};
use super::{Gateways, threads};
use crate::note;

/// How long a message waits for Microsoft to say whose its address is.
const WAITS_FOR: i64 = 15 * 60;

/// How many people one turn greets: the other gateways wait for it.
const GREETED_AT_ONCE: usize = 5;

/// What became of the search for a person or a channel.
enum Found {
    Place(Place),
    /// A channel that is served, and its Teams team.
    Channel(Team, Channel),
    Nobody,
    Several,
    /// Several channels of one name, each by its whole name.
    SeveralChannels(Vec<String>),
    /// A channel that people of other organizations can be in.
    NotServed,
    /// Microsoft has not said it yet of somebody whose address it may be.
    Unsaid,
}

/// What a delivery leaves for the messages after it.
enum Next {
    GoOn,
    /// The bot has no token, or Microsoft cannot be reached: nothing else can be posted this turn either.
    Stop,
}

/// One turn of one team's gateway.
///
/// # Errors
/// The engine refused the receive or an acknowledgement, or the gateway's file could not be written. What the turn had
/// not reached waits for the next one.
pub async fn turn(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    gateway: &Served,
    tally: &mut Tally,
    stopping: &watch::Receiver<bool>,
) -> Result<(), Failure> {
    let until = Instant::now() + msteams.waits.turn;
    let new: Vec<Place> = {
        let store = msteams.store.lock().await;
        let new = store.places().iter().filter(|place| place.looked_up_at.is_none());
        new.cloned().collect()
    };
    if let Err(Trouble::Store(why)) = msteams.look_up(gateways, new, until).await {
        return Err(Failure::Broken(why));
    }
    let new: Vec<Team> = {
        let store = msteams.store.lock().await;
        let new = store.teams().iter().filter(|team| team.listed_at.is_none());
        new.cloned().collect()
    };
    if let Err(Trouble::Store(why)) = msteams.read_teams(gateways, new, until).await {
        return Err(Failure::Broken(why));
    }
    greet(gateways, msteams, tally).await?;
    greet_teams(gateways, msteams, until, tally).await?;
    let (inbox, ended) = gateway.inbox().await?;
    for m in &inbox {
        // A server that is stopping starts no delivery: what is left waits for the one that starts.
        if *stopping.borrow() {
            break;
        }
        if matches!(
            deliver(gateways, msteams, gateway, m, until, tally).await?,
            Next::Stop
        ) {
            return Ok(());
        }
    }
    for ended in &ended {
        if *stopping.borrow() {
            break;
        }
        if matches!(
            tell_never_read(gateways, msteams, gateway, ended, until, tally).await?,
            Next::Stop
        ) {
            break;
        }
    }
    Ok(())
}

/// Tells whoever wrote a message that nobody read it, in the thread it is in. In a channel that is said for all to read, with
/// a mention of whoever wrote: what one person alone sees is gone after a day. One that came from no person, a note of
/// the gateway's own to a session, is acknowledged and nobody is told, and so is one of a person who has the app no more.
/// Nobody else would hear why it was not told, so what a later turn can tell waits for it. A post that got no answer may
/// have arrived, and is not made again.
async fn tell_never_read(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    gateway: &Served,
    ended: &EndedUnread,
    until: Instant,
    tally: &mut Tally,
) -> Result<Next, Failure> {
    let row = msteams.store.lock().await.by_brigade_id(&ended.message_id);
    let row = row.filter(|row| row.direction == Direction::In);
    let writer = row.as_ref().and_then(|row| row.actor.clone());
    if let (Some(row), Some(person)) = (row, writer) {
        let target = if rules::is_channel_id(&row.address) {
            Target::ChannelId(row.address.clone())
        } else {
            Target::Person(person.clone())
        };
        let where_to = match found(gateways, msteams, &target, until).await {
            Ok(Found::Channel(team, channel)) => {
                let place = spot(&team, &channel.id);
                if !msteams.pauses(&place.conversation).is_zero() {
                    tally.again("Microsoft asked for a pause in a channel".to_owned());
                    return Ok(Next::GoOn);
                }
                let writer = msteams.mention(gateways, &place.service_url, &channel.id, &person);
                match writer.await {
                    // Who is not in the channel any more would not read it, and it is nobody else's.
                    Ok(writer) => writer.map(|writer| (place, true, Some(writer))),
                    // It would say the same each time, and the note is for nobody without its writer.
                    Err(Trouble::Service(failed))
                        if (400..500).contains(&failed.status) && !failed.passes() =>
                    {
                        tally.codes.push(named(failed));
                        None
                    }
                    Err(trouble) => return later(trouble, tally),
                }
            }
            Ok(Found::Place(place)) => Some((place, false, None)),
            Ok(Found::Unsaid) => {
                tally.again("Microsoft has not said yet whose a chat is".to_owned());
                return Ok(Next::GoOn);
            }
            Ok(Found::Nobody | Found::Several | Found::SeveralChannels(_) | Found::NotServed) => None,
            Err(trouble) => return later(trouble, tally),
        };
        if let Some((place, in_channel, writer)) = where_to {
            if !msteams.pauses(&place.conversation).is_zero() {
                tally.again("Microsoft asked for a pause in a chat".to_owned());
                return Ok(Next::GoOn);
            }
            // A person whose chat is another one now has their thread no more, and reads it below.
            let is_there = row.address == place.conversation;
            let root = row.mail_message_id.as_deref().filter(|_| is_there);
            let text = Text {
                text: nt::never_read(&ended.recipient_session_name, writer.as_ref()),
                mentions: writer.into_iter().collect(),
                only_for: None,
                answers: None,
            };
            let posted = match root {
                // Without its thread, everybody in the channel would read it as news.
                Some(root) if in_channel => {
                    msteams
                        .post_in(gateways, &place, &place.conversation, root, &text)
                        .await
                }
                _ => msteams.post(gateways, &place, root, |_| text.clone()).await,
            };
            match posted {
                Ok(_) => tally.never_read += 1,
                Err(Trouble::Service(failed)) if !failed.passes() => {
                    let_go_if_gone(gateways, msteams, &place, in_channel, &failed).await?;
                    tally.codes.push(named(failed));
                }
                Err(trouble) => return later(trouble, tally),
            }
        }
    }
    gateway.acknowledge(&ended.message_id).await?;
    Ok(Next::GoOn)
}

/// A refusal, as the server's line names it: by its status where Microsoft names no code.
fn named(failed: Failed) -> String {
    if failed.code.is_empty() {
        failed.status.to_string()
    } else {
        failed.code
    }
}

/// Whether a post was refused because the person does not have the app any more, or the bot is not in the channel. The chat
/// or the channel is let go of then.
async fn let_go_if_gone(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    place: &Place,
    in_channel: bool,
    failed: &Failed,
) -> Result<bool, Failure> {
    let is_gone = failed.is_gone()
        || (failed.is_blocked() && !in_channel && msteams.took_it_away(gateways, place).await);
    if is_gone {
        let mut store = msteams.store.lock().await;
        if in_channel {
            store.forget_channel(&place.conversation)
        } else {
            store.forget(&place.conversation)
        }
        .map_err(Failure::Broken)?;
    }
    Ok(is_gone)
}

/// Greets whoever has just added the app, once Microsoft has said that the chat is theirs. The greeting names every Brigade
/// team, so whichever gateway has its turn first says it for all. One that Microsoft says to try later waits for the next
/// turn, and one that it refuses is not tried again.
async fn greet(gateways: &Gateways, msteams: &MsTeamsSide, tally: &mut Tally) -> Result<(), Failure> {
    let new: Vec<Place> = {
        let store = msteams.store.lock().await;
        // One whose chat is left alone for a while takes nobody's place.
        let due = |place: &&Place| {
            place.greeting == Some(Greeting::Due)
                && place.looked_up_at.is_some()
                && msteams.pauses(&place.conversation).is_zero()
        };
        store
            .places()
            .iter()
            .filter(due)
            .filter(|place| {
                msteams.may_greet(&place.conversation) && msteams.pauses(&place.conversation).is_zero()
            })
            .take(GREETED_AT_ONCE)
            .cloned()
            .collect()
    };
    if new.is_empty() {
        return Ok(());
    }
    let served = gateways.served(Kind::MsTeams).await;
    let teams: Vec<&str> = served.iter().map(|gateway| gateway.team_name.as_str()).collect();
    let text = nt::greeting(&msteams.bot_name, &teams);
    for place in new {
        match msteams
            .post(gateways, &place, None, |_| text.clone().into())
            .await
        {
            Err(Trouble::Service(failed)) if !failed.passes() => {}
            Err(trouble) => {
                if let Next::Stop = later(trouble, tally)? {
                    break;
                }
                continue;
            }
            Ok(_) => {}
        }
        msteams.is_greeted(&place.conversation);
        let mut store = msteams.store.lock().await;
        store.greeted(&place).map_err(Failure::Broken)?;
    }
    Ok(())
}

/// Greets a Teams team that has just added the app, once, in its first channel, and names who added it.
async fn greet_teams(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    until: Instant,
    tally: &mut Tally,
) -> Result<(), Failure> {
    let new: Vec<Team> = {
        let store = msteams.store.lock().await;
        let due = |team: &&Team| {
            team.greeting == Some(Greeting::Due)
                && msteams.pauses(&team.id).is_zero()
                && msteams.may_greet(&team.id)
        };
        store.teams().iter().filter(due).cloned().collect()
    };
    if new.is_empty() {
        return Ok(());
    }
    let served = gateways.served(Kind::MsTeams).await;
    let names: Vec<&str> = served.iter().map(|gateway| gateway.team_name.as_str()).collect();
    let mut greeted = 0;
    for team in new {
        // The other gateways wait for it, and one that Microsoft is slow to answer for is not counted as greeted.
        let left = until.saturating_duration_since(Instant::now());
        if greeted == GREETED_AT_ONCE || left.is_zero() {
            break;
        }
        let first = msteams.channel(gateways, &team.id, &team.id);
        match tokio::time::timeout(left.min(msteams.waits.look_up), first).await {
            Ok(Ok(Some((_, first)))) if first.is_served() => {}
            Ok(Err(Trouble::Store(why))) => return Err(Failure::Broken(why)),
            // Not before Microsoft has said that this is no shared channel.
            _ => continue,
        }
        greeted += 1;
        let by = msteams.added_by(gateways, &team).await;
        let text = Text {
            text: nt::team_greeting(&msteams.bot_name, &names, by.as_ref()),
            mentions: by.into_iter().collect(),
            only_for: None,
            answers: None,
        };
        match msteams
            .post(gateways, &spot(&team, &team.id), None, |_| text.clone())
            .await
        {
            Err(Trouble::Service(failed)) if !failed.passes() => {}
            Err(trouble) => {
                if let Next::Stop = later(trouble, tally)? {
                    break;
                }
                continue;
            }
            Ok(_) => {}
        }
        msteams.is_greeted(&team.id);
        let mut store = msteams.store.lock().await;
        store.team_greeted(&team.id).map_err(Failure::Broken)?;
    }
    Ok(())
}

/// A channel as a place to post in. It is nobody's.
fn spot(team: &Team, channel: &str) -> Place {
    Place {
        person: String::new(),
        user: String::new(),
        name: String::new(),
        conversation: channel.to_owned(),
        service_url: team.service_url.clone(),
        addresses: Vec::new(),
        looked_up_at: None,
        threads: Some(channel.to_owned()),
        greeting: team
            .greeting
            .filter(|greeting| matches!(greeting, Greeting::First)),
    }
}

/// Finds the channel a target names. Where no team that is known has it, the teams are read again, each once a minute at
/// most; and a channel whose kind Microsoft has not said is none to write in.
async fn found_channel(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    target: &Target,
    until: Instant,
) -> Result<Found, Trouble> {
    let is_called = |name: &str, wanted: &str| name.trim().to_lowercase() == wanted.to_lowercase();
    let is_it = |team: &Team, channel: &Channel| match target {
        Target::ChannelId(id) => channel.id == *id,
        Target::Channel { team: of, name } => {
            is_called(team.called(channel), name) && of.as_ref().is_none_or(|of| is_called(&team.name, of))
        }
        _ => false,
    };
    loop {
        let (mut matching, teams) = {
            let store = msteams.store.lock().await;
            let mut matching: Vec<(Team, Channel)> = Vec::new();
            for team in store.teams() {
                let channels = team.channels.iter().filter(|channel| is_it(team, channel));
                matching.extend(channels.map(|channel| (team.clone(), channel.clone())));
            }
            (matching, store.teams().to_vec())
        };
        if matching.len() > 1 {
            let whole: Vec<String> = matching
                .iter()
                .map(|(team, channel)| team.name_of(channel))
                .collect();
            let is_one = |name: &String| whole.iter().filter(|other| is_called(other, name)).count() == 1;
            let of = |(name, (_, channel)): (&String, &(Team, Channel))| {
                if is_one(name) {
                    name.clone()
                } else {
                    format!("{} ({name})", channel.id)
                }
            };
            let mut names: Vec<String> = whole.iter().zip(&matching).map(of).collect();
            names.sort();
            return Ok(Found::SeveralChannels(names));
        }
        if let Some((team, channel)) = matching.pop() {
            let left = until
                .saturating_duration_since(Instant::now())
                .min(msteams.waits.look_up);
            let asked = msteams.channel(gateways, &team.id, &channel.id);
            return match tokio::time::timeout(left, asked).await {
                Err(_) | Ok(Ok(None) | Err(Trouble::Service(_))) => Ok(Found::Unsaid),
                Ok(Err(trouble)) => Err(trouble),
                // The name was not its own, or it has another now.
                Ok(Ok(Some((team, channel)))) if !is_it(&team, &channel) => continue,
                Ok(Ok(Some((team, channel)))) => Ok(if channel.is_served() {
                    Found::Channel(team, channel)
                } else if channel.kind.is_some() {
                    Found::NotServed
                } else {
                    Found::Unsaid
                }),
            };
        }
        let is_unread = teams.iter().any(|team| team.listed_at.is_none());
        if !msteams.read_teams(gateways, teams, until).await? {
            return Ok(if is_unread { Found::Unsaid } else { Found::Nobody });
        }
    }
}

/// Finds the person a target names, in a chat that Microsoft says is theirs. For an address, Microsoft is asked again of those who had it more than a day ago,
/// and, when nobody is known by it, of everybody whose address it has not said within a day.
async fn found(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    target: &Target,
    until: Instant,
) -> Result<Found, Trouble> {
    loop {
        let (mut matching, to_ask) = {
            let store = msteams.store.lock().await;
            match target {
                Target::Channel { .. } | Target::ChannelId(_) => {
                    drop(store);
                    return found_channel(gateways, msteams, target, until).await;
                }
                // What somebody is called, Microsoft says with whose the chat is.
                Target::Name(name) => {
                    let (known, to_ask): (Vec<Place>, Vec<Place>) = store
                        .places()
                        .iter()
                        .cloned()
                        .partition(|place| place.looked_up_at.is_some());
                    let is_theirs = |place: &Place| place.name.to_lowercase() == name.to_lowercase();
                    (known.into_iter().filter(is_theirs).collect(), to_ask)
                }
                // Their id is what a request of Microsoft's said, and whose chat it came from is what Microsoft is asked.
                Target::Person(id) => {
                    let theirs: Vec<Place> = store
                        .places()
                        .iter()
                        .filter(|place| place.person == *id)
                        .cloned()
                        .collect();
                    if let Some(place) = theirs.iter().find(|place| place.looked_up_at.is_some()) {
                        return Ok(Found::Place(place.clone()));
                    }
                    (Vec::new(), theirs)
                }
                Target::Address(address) => {
                    let now = note::now();
                    let of = |place: &&Place| place.addresses.contains(address);
                    let matching: Vec<Place> = store.places().iter().filter(of).cloned().collect();
                    let mut to_ask = if matching.is_empty() {
                        store.places().to_vec()
                    } else {
                        matching.clone()
                    };
                    to_ask.retain(|place| !MsTeamsSide::is_known(place, now));
                    (matching, to_ask)
                }
            }
        };
        if to_ask.is_empty() {
            return Ok(match (matching.pop(), matching.is_empty()) {
                (None, _) => Found::Nobody,
                (Some(place), true) => Found::Place(place),
                (Some(_), false) => Found::Several,
            });
        }
        if !msteams.look_up(gateways, to_ask, until).await? {
            return Ok(Found::Unsaid);
        }
    }
}

/// Whether a message has waited long enough for Microsoft to say whose its address is.
fn waited(m: &Envelope) -> bool {
    rules::sent_at(m).is_none_or(|sent| sent.plus_seconds(WAITS_FOR) < note::now())
}

/// Delivers one message of the inbox, or tells its sender why not.
async fn deliver(
    gateways: &Gateways,
    msteams: &MsTeamsSide,
    gateway: &Served,
    m: &Envelope,
    until: Instant,
    tally: &mut Tally,
) -> Result<Next, Failure> {
    let (carried, out) = {
        let store = msteams.store.lock().await;
        (
            store.by_brigade_id(&m.message_id),
            rules::resolve_outbound(m, &*store),
        )
    };
    if notes::already_carried(carried.as_ref()) {
        gateway.acknowledge(&m.message_id).await?;
        return Ok(Next::GoOn);
    }
    let bot = &msteams.bot_name;
    let out = match out {
        Ok(out) => out,
        Err(reason) => return undeliverable(gateway, m, &reason, tally).await,
    };
    let (place, team) = match found(gateways, msteams, &out.target, until).await {
        Ok(Found::Place(place)) => (place, None),
        Ok(Found::Channel(team, channel)) => (spot(&team, &channel.id), Some(team)),
        Ok(Found::SeveralChannels(names)) => {
            return undeliverable(gateway, m, &nt::several_channels(&out.target, &names), tally).await;
        }
        Ok(Found::NotServed) => {
            return undeliverable(gateway, m, &nt::not_served(&out.target), tally).await;
        }
        Ok(Found::Nobody) => {
            let reason = nt::nobody(&out.target, bot) + &by_mail(gateway, &out.target).await;
            return undeliverable(gateway, m, &reason, tally).await;
        }
        Ok(Found::Several) => return undeliverable(gateway, m, &nt::several(&out.target), tally).await,
        Ok(Found::Unsaid) if waited(m) => {
            return undeliverable(gateway, m, &nt::unsaid(&out.target), tally).await;
        }
        Ok(Found::Unsaid) => {
            tally.again("Microsoft has not said yet whose an address is".to_owned());
            return Ok(Next::GoOn);
        }
        Err(trouble) => return later(trouble, tally),
    };
    if !msteams.pauses(&place.conversation).is_zero() {
        tally.again("Microsoft asked for a pause in a chat".to_owned());
        return Ok(Next::GoOn);
    }
    // A person whose chat is another one now has their thread no more, and reads the answer below.
    let thread = out.thread.as_ref();
    let root = thread.filter(|thread| thread.conversation == place.conversation);
    let is_the_first_word = place.greeting == Some(Greeting::First);
    let mentions: Option<Vec<Mention>> = match &team {
        None => None,
        Some(team) => {
            let addresses = rules::mentioned(&out.text);
            Some(if addresses.is_empty() {
                Vec::new()
            } else {
                msteams.mentions(gateways, team, &addresses, until).await
            })
        }
    };
    let text = |starts_a_thread: bool| {
        let how = Rendering {
            team_name: &gateway.team_name,
            bot_name: bot,
            starts_a_thread,
            is_the_first_word,
            in_channel: mentions.as_deref(),
        };
        Text {
            text: rules::render(m, &out, how),
            mentions: mentions.clone().unwrap_or_default(),
            only_for: None,
            answers: None,
        }
    };
    let root = root.map(|thread| thread.root.as_str());
    let posted = match msteams.post(gateways, &place, root, text).await {
        Ok(posted) => posted,
        Err(Trouble::Service(failed)) if !failed.passes() => {
            let is_gone = let_go_if_gone(gateways, msteams, &place, team.is_some(), &failed).await?;
            let reason = if is_gone && team.is_some() {
                nt::nobody(&out.target, bot)
            } else if is_gone {
                nt::gone(&out.target, bot) + &by_mail(gateway, &out.target).await
            } else if failed.is_blocked() {
                nt::blocked(&out.target, bot)
            } else if failed.status == 0 {
                nt::unanswered(&failed.message)
            } else {
                failed.message
            };
            return undeliverable(gateway, m, &reason, tally).await;
        }
        Err(trouble) => return later(trouble, tally),
    };
    let (root, id) = (posted.root.as_deref(), posted.id.as_deref());
    let row = nt::thread_row_out(m, &out, &place.conversation, &place.person, root, id);
    {
        let mut store = msteams.store.lock().await;
        store
            .record(threads::thread(&gateway.team_ref, &row, note::now()))
            .map_err(Failure::Broken)?;
        match &team {
            Some(team) if is_the_first_word => store.team_greeted(&team.id).map_err(Failure::Broken)?,
            None if is_the_first_word => store.greeted(&place).map_err(Failure::Broken)?,
            _ => {}
        }
    }
    gateway.acknowledge(&m.message_id).await?;
    tally.delivered += 1;
    Ok(Next::GoOn)
}

/// How a message that did not reach a person in Teams can go by mail, empty where it cannot. Without the roster the sender
/// is told the rest.
async fn by_mail(gateway: &Served, target: &Target) -> String {
    gateway
        .sessions()
        .await
        .map_or_else(|_| String::new(), |sessions| nt::by_mail(target, &sessions))
}

/// Tells a message's sender why it was not delivered, and is done with it.
async fn undeliverable(
    gateway: &Served,
    m: &Envelope,
    reason: &str,
    tally: &mut Tally,
) -> Result<Next, Failure> {
    tell_sender(gateway, nt::undeliverable(m, reason), tally).await;
    gateway.acknowledge(&m.message_id).await?;
    tally.undeliverable += 1;
    Ok(Next::GoOn)
}

/// Leaves a message in the inbox for a later turn, and says why.
fn later(trouble: Trouble, tally: &mut Tally) -> Result<Next, Failure> {
    let (why, next) = match trouble {
        Trouble::Token(NoToken::Refused) => (
            "Microsoft does not take the bot's id and secret: the secret may have ended, or the bot has no service principal in the directory".to_owned(),
            Next::Stop,
        ),
        Trouble::Token(NoToken::Failed(why)) => (why, Next::Stop),
        Trouble::Service(failed) if failed.is_unsent() => (failed.message, Next::Stop),
        Trouble::Service(failed) => (failed.status.to_string(), Next::GoOn),
        Trouble::Store(why) => return Err(Failure::Broken(why)),
    };
    tally.again(why);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::super::msteams::Waits;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use serde_json::{Value, json};

    use super::*;
    use crate::gateway::standin::{Asked, Said, StandIn};
    use crate::gateway::state::Direction;
    use crate::gateway::testing::{APP_ID, APP_SECRET, DANA, DIRECTORY, World, microsoft};

    /// A person who added the app, as the endpoint writes them down.
    async fn added(world: &World, api: &StandIn, person: &str, address: Option<&str>) {
        let msteams = world.gateways.msteams.as_ref().unwrap();
        let mut store = msteams.store.lock().await;
        store
            .learn(Place {
                person: person.to_owned(),
                user: "29:dana".to_owned(),
                name: "Dana Reed".to_owned(),
                conversation: format!("a:{person}"),
                service_url: format!("{}/amer/", api.url),
                addresses: Vec::new(),
                looked_up_at: None,
                threads: None,
                greeting: None,
            })
            .unwrap();
        if let Some(address) = address {
            let place = store.places().last().unwrap().clone();
            store
                .identify(&place, "", vec![address.to_owned()], note::now())
                .unwrap();
        }
    }

    /// The ids of made-up people of the directory.
    fn person(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000003")
    }

    /// A Microsoft that says of the person `n` that their address is `p<n>@example.com`, and of whoever `unsaid` names
    /// that it cannot say it now.
    fn who_is_who(asked: &Asked, unsaid: impl Fn(usize) -> bool) -> Said {
        let named = asked.named();
        let Some((_, rest)) = named.split_once("/conversations/a%3A") else {
            return microsoft(asked);
        };
        if !named.contains("/members/") {
            return microsoft(asked);
        }
        let n = usize::from_str_radix(&rest[..8], 16).unwrap();
        if unsaid(n) {
            return Said::json(503, &json!({"error": {"code": "ServiceError"}}));
        }
        Said::json(
            200,
            &json!({"id": "29:x", "aadObjectId": person(n), "email": format!("p{n}@example.com")}),
        )
    }

    async fn known(world: &World, person: &str) -> Option<Place> {
        let msteams = world.gateways.msteams.as_ref().unwrap();
        let store = msteams.store.lock().await;
        store
            .places()
            .iter()
            .find(|place| place.person == person)
            .cloned()
    }

    #[tokio::test]
    async fn a_message_waits_until_microsoft_has_said_whose_an_address_is() {
        let down = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let is_down = Arc::clone(&down);
        let api =
            StandIn::start(move |asked| who_is_who(asked, |n| n < 30 && is_down.load(Ordering::SeqCst)));
        let mut world = World::with_msteams("msteams-out-waits", &api).await;
        // More people than anybody asks for at once, the first thirty of whom Microsoft says nothing of.
        for n in 0..32 {
            added(&world, &api, &person(n), None).await;
        }
        let gateway = world.gateway(Kind::MsTeams).await;
        for address in ["p31@example.com", "p7@example.com", "nobody@example.com"] {
            let body = format!("to: {address}\n\nhello");
            world.ops.send(&gateway.session_id, &body, "", None).await;
        }
        let tally = world.pass().await.remove(0);
        assert_eq!((tally.delivered, tally.undeliverable, tally.retry), (1, 0, 2));
        // Within the same minute nobody is asked for a second time.
        let before = api.asked().len();
        assert_eq!(world.pass().await[0].retry, 2);
        assert_eq!(api.asked().len(), before);

        down.store(false, Ordering::SeqCst);
        world.gateways.msteams.as_ref().unwrap().a_minute_passes();
        let tally = world.pass().await.remove(0);
        assert_eq!((tally.delivered, tally.undeliverable, tally.retry), (1, 1, 0));
        assert!(told(&world).await.contains("is known by \"nobody@example.com\""));
    }

    #[test]
    fn a_message_waits_a_quarter_of_an_hour_for_that_and_no_longer() {
        let sent = |minutes: i64| Envelope {
            created_at: note::now().minus_seconds(minutes * 60).rfc3339(),
            ..Envelope::default()
        };
        assert!(!waited(&sent(14)));
        assert!(waited(&sent(16)));
        assert!(waited(&Envelope::default()));
    }

    #[tokio::test]
    async fn whose_an_address_is_is_asked_again_after_a_day() {
        let api = StandIn::start(|asked| who_is_who(asked, |_| false));
        let mut world = World::with_msteams("msteams-out-a-day", &api).await;
        for n in 1..4 {
            added(&world, &api, &person(n), None).await;
        }
        {
            let mut store = world.gateways.msteams.as_ref().unwrap().store.lock().await;
            let (now, long_ago) = (note::now(), note::now().minus_seconds(30 * 24 * 60 * 60));
            let has = |n: usize| vec![format!("p{n}@example.com")];
            // The first had the second's address, the second has it, and the third had another one.
            let places = store.places().to_vec();
            store.identify(&places[0], "", has(2), long_ago).unwrap();
            store.identify(&places[1], "", has(2), now).unwrap();
            store.identify(&places[2], "", has(9), long_ago).unwrap();
        }
        let gateway = world.gateway(Kind::MsTeams).await;
        for n in [2, 3] {
            let body = format!("to: p{n}@example.com\n\nhello");
            world.ops.send(&gateway.session_id, &body, "", None).await;
            assert_eq!(world.pass().await[0].delivered, 1, "p{n}");
            let to = posts(&api).last().unwrap().named();
            assert!(to.contains(&person(n)), "{to}");
        }
        // Each was asked for once, and the second not at all.
        let members = api.asked();
        let members = members.iter().filter(|asked| asked.named().contains("/members/"));
        assert_eq!(members.count(), 2);
    }

    #[tokio::test]
    async fn microsoft_is_given_a_few_seconds_a_turn_to_say_who_people_are() {
        // It never answers who somebody is, so a turn ends here by its own limits alone, which are a server's.
        let api = StandIn::start(|asked| {
            if asked.named().contains("/members/") {
                std::thread::sleep(Duration::from_secs(600));
            }
            microsoft(asked)
        });
        let mut world = World::with_msteams("msteams-out-slow", &api).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        // The bot has its token before the limits are set: they are not to run out over that.
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let body = "to: dana@example.com\n\nhello";
        world.ops.send(&gateway.session_id, body, "", None).await;
        assert_eq!(world.pass().await[0].delivered, 1);
        world.gateways.msteams.as_mut().unwrap().waits = Waits::OF_A_SERVER;
        for n in 0..20 {
            added(&world, &api, &person(n), None).await;
        }
        for _ in 0..3 {
            world
                .ops
                .send(&gateway.session_id, "to: pat@example.com\n\nhello", "", None)
                .await;
        }
        let Waits { turn, look_up, .. } = Waits::OF_A_SERVER;
        let room = turn.as_secs().div_ceil(look_up.as_secs());
        let mut turns = 0;
        loop {
            assert_eq!(world.pass().await[0].retry, 3);
            turns += 1;
            let asked = api.asked();
            let asked = asked.iter().filter(|asked| asked.named().contains("/members/"));
            // Of the twenty, as many in each turn as its time has room for.
            let asked = asked.count() as u64;
            assert!(asked <= room * turns, "{asked} in {turns} turns");
            // On a machine that was held for a whole turn nobody was asked for, and the next one asks.
            if asked > 0 {
                break;
            }
        }
    }

    fn posts(api: &StandIn) -> Vec<Asked> {
        let asked = api.asked();
        asked
            .into_iter()
            .filter(|asked| asked.named().ends_with("/activities"))
            .collect()
    }

    /// What the session was told last, without the message's id.
    async fn told(world: &World) -> String {
        let inbox = world.ops.inbox().await;
        let last: &Value = inbox.last().expect("a note to the session");
        assert_eq!(last["summary"], json!("teams gateway: not delivered"));
        let body = last["body"].as_str().unwrap();
        body.split_once(": ").unwrap().1.to_owned()
    }

    #[tokio::test]
    async fn a_sessions_message_is_posted_in_the_persons_chat_once_and_acknowledged() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-posts", &api).await;
        let roster = world.ops.roster().await;
        let own = roster
            .iter()
            .find(|row| row["harness"] == json!("gateway-msteams"));
        let own = own.expect("the gateway's session");
        assert_eq!(own["session_name"], json!("teams-gateway"));
        added(&world, &api, DANA, None).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        let body = "to: Dana@Example.com\n\nThe fix is <b>on</b> the *test* site.";
        let sent = world.ops.send(&gateway.session_id, body, "", None).await;
        let tallies = world.pass().await;
        assert_eq!((tallies[0].delivered, tallies[0].undeliverable), (1, 0));

        // The address was not known, so Microsoft was asked whose place it is, with a token got for the secret.
        let asked = api.asked();
        let names: Vec<String> = asked.iter().map(Asked::named).collect();
        assert_eq!(
            names,
            [
                format!("POST /{DIRECTORY}/oauth2/v2.0/token"),
                format!("GET /amer/v3/conversations/a%3A{DANA}/members/29%3Adana"),
                format!("POST /amer/v3/conversations/a%3A{DANA}/activities"),
            ]
        );
        assert_eq!(
            asked[0].body(),
            format!(
                "grant_type=client_credentials&client_id={APP_ID}&client_secret={APP_SECRET}\
                 &scope=https%3A%2F%2Fapi.botframework.com%2F.default"
            )
        );
        let text = asked[2].json()["text"].as_str().unwrap().to_owned();
        assert!(
            text.starts_with("<b>payments-api</b> · alice@example.com<br><br>"),
            "{text}"
        );
        assert!(
            text.contains("&#60;b&#62;on&#60;/b&#62; the &#42;test&#42; site."),
            "{text}"
        );

        // It is acknowledged, its row says where it went, and a turn after a crash before the acknowledgement would
        // find that row.
        assert_eq!(world.waiting(Kind::MsTeams).await, 0);
        let msteams = world.gateways.msteams.as_ref().unwrap();
        let row = msteams.store.lock().await.thread(&sent).unwrap().clone();
        assert_eq!((row.kind, row.direction), (Kind::MsTeams, Direction::Out));
        assert_eq!(row.thread_id.as_deref(), Some("1700000000100"));
        assert_eq!(row.actor.as_deref(), Some(DANA));
        // Nothing of Teams is in the file an earlier server reads.
        assert!(!world.data.join("gateway/state.json").exists());

        // The next message asks for neither the token nor the person again; their id in the directory does as well.
        world
            .ops
            .send(&gateway.session_id, &format!("to: {DANA}\n\nagain"), "", None)
            .await;
        world.pass().await;
        assert_eq!(api.asked().len(), 4);
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn a_message_that_was_posted_before_a_crash_is_acknowledged_and_not_posted_again() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-crash", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        let body = "to: dana@example.com\n\nhello";
        let first = world.ops.send(&gateway.session_id, body, "", None).await;
        world.pass().await;
        let second = world.ops.send(&gateway.session_id, body, "", None).await;
        {
            // The server had posted the second and written its row, and ended before it acknowledged it.
            let mut store = world.gateways.msteams.as_ref().unwrap().store.lock().await;
            let mut row = store.thread(&first).unwrap().clone();
            row.brigade_message_id = second;
            store.record(row).unwrap();
        }
        assert_eq!(world.waiting(Kind::MsTeams).await, 1);
        let tally = world.pass().await.remove(0);
        assert_eq!((tally.delivered, tally.undeliverable, tally.retry), (0, 0, 0));
        assert_eq!((posts(&api).len(), world.waiting(Kind::MsTeams).await), (1, 0));
    }

    #[tokio::test]
    async fn a_message_is_posted_in_no_chat_that_microsoft_has_not_said_is_that_persons() {
        // Of a chat it does not know the person in it says 404; 400 and 503 say nothing.
        for (status, waits) in [(404, false), (400, true), (503, true)] {
            let api = StandIn::start(move |asked| {
                if asked.named().contains("/members/") {
                    Said::json(status, &json!({"error": {"code": "Whatever"}}))
                } else {
                    microsoft(asked)
                }
            });
            let mut world = World::with_msteams("msteams-out-not-theirs", &api).await;
            added(&world, &api, DANA, None).await;
            let gateway = world.gateway(Kind::MsTeams).await;
            let body = format!("to: {DANA}\n\nfor Dana alone");
            world.ops.send(&gateway.session_id, &body, "", None).await;
            let tally = world.pass().await.remove(0);
            assert_eq!((tally.delivered, tally.retry), (0, u32::from(waits)), "{status}");
            assert!(posts(&api).is_empty(), "{status}");
            assert_eq!(known(&world, DANA).await.is_some(), waits, "{status}");
        }
    }

    #[tokio::test]
    async fn a_message_that_left_and_got_no_answer_is_not_sent_a_second_time() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-unanswered", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        // It takes the connection and ends it without a word.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let service_url = format!("http://{}/amer/", silent.local_addr().unwrap());
        let taken = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&taken);
        tokio::spawn(async move {
            while let Ok((stream, _)) = silent.accept().await {
                counted.fetch_add(1, Ordering::SeqCst);
                drop(stream);
            }
        });
        let place = known(&world, DANA).await.unwrap();
        {
            let mut store = world.gateways.msteams.as_ref().unwrap().store.lock().await;
            store.learn(Place { service_url, ..place }).unwrap();
        }
        let gateway = world.gateway(Kind::MsTeams).await;
        world
            .ops
            .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
            .await;
        let tally = world.pass().await.remove(0);
        assert_eq!((tally.delivered, tally.undeliverable, tally.retry), (0, 1, 0));
        assert!(told(&world).await.contains("It may have arrived all the same"));
        world.pass().await;
        assert_eq!(taken.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_message_waits_while_microsoft_cannot_be_reached() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-unreached", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let place = known(&world, DANA).await.unwrap();
        let reached_at = |service_url: String| Place {
            service_url,
            ..place.clone()
        };
        let gateway = world.gateway(Kind::MsTeams).await;
        for _ in 0..2 {
            world
                .ops
                .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
                .await;
        }
        {
            // Nothing listens there.
            let mut store = world.gateways.msteams.as_ref().unwrap().store.lock().await;
            store
                .learn(reached_at("http://127.0.0.1:1/amer/".to_owned()))
                .unwrap();
        }
        // The first message ends the turn: the second would wait for the same connection.
        let tally = world.pass().await.remove(0);
        assert_eq!((tally.delivered, tally.undeliverable, tally.retry), (0, 0, 1));
        assert_eq!(world.waiting(Kind::MsTeams).await, 2);
        assert!(world.ops.inbox().await.is_empty());
        {
            let mut store = world.gateways.msteams.as_ref().unwrap().store.lock().await;
            store.learn(place.clone()).unwrap();
        }
        assert_eq!(world.pass().await[0].delivered, 2);
    }

    #[tokio::test]
    async fn a_message_that_goes_to_nobody_is_told_to_its_session() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-nobody", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        added(&world, &api, APP_ID, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        for (body, why) in [
            ("no lines at all", "no address: start the body"),
            (
                "to: @Dana\n\nhello",
                "nobody who added Brigade in Microsoft Teams is known by \"@Dana\"",
            ),
            (
                "to: #general\n\nhello",
                "no channel \"#general\" is known in a team",
            ),
            (
                "to: pat@example.com\n\nhello",
                "nobody who added Brigade in Microsoft Teams is known by \"pat@example.com\"",
            ),
            (
                "to: dana@example.com\n\nhello",
                "more than one person in Microsoft Teams is known by",
            ),
        ] {
            world.ops.send(&gateway.session_id, body, "", None).await;
            assert_eq!(world.pass().await[0].undeliverable, 1, "{body}");
            let told = told(&world).await;
            assert!(told.contains(why), "{told}");
            assert_eq!(world.waiting(Kind::MsTeams).await, 0);
        }
        assert!(posts(&api).is_empty());
    }

    /// What the session is told of a message `to` somebody that the gateway cannot deliver.
    async fn refused(world: &mut World, to: &str) -> String {
        let gateway = world.gateway(Kind::MsTeams).await;
        let body = format!("to: {to}\n\nhello");
        world.ops.send(&gateway.session_id, &body, "", None).await;
        assert_eq!(world.pass().await[0].undeliverable, 1, "{to}");
        told(world).await
    }

    #[tokio::test]
    async fn a_message_for_an_address_without_the_app_says_how_it_goes_by_mail() {
        let api = StandIn::start(microsoft);
        let mut world = World::with_msteams("msteams-out-by-mail", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        assert!(
            !refused(&mut world, "pat@example.com")
                .await
                .contains("mail gateway")
        );
        let mail = world.ops.gateway_of_mail().await;
        let by_mail = format!("goes to that address by mail when it is sent to the session {mail}");
        let said = refused(&mut world, "pat@example.com").await;
        assert!(
            said.contains("nobody who added Brigade") && said.ends_with(&by_mail),
            "{said}"
        );
        for not_an_address in ["@Pat", "#general"] {
            assert!(
                !refused(&mut world, not_an_address).await.contains("mail gateway"),
                "{not_an_address}"
            );
        }
        // Which of two is the team's, nobody but a person can say.
        world.ops.gateway_of_mail().await;
        assert!(
            !refused(&mut world, "pat@example.com")
                .await
                .contains("mail gateway")
        );
    }

    /// A world whose Microsoft answers the posts with what `said` says for the first, the second, and so on.
    async fn answering(name: &str, said: impl Fn(u32) -> Said + Send + Sync + 'static) -> (World, StandIn) {
        let count = Arc::new(AtomicU32::new(0));
        let api = StandIn::start(move |asked| {
            if asked.named().ends_with("/activities") {
                said(count.fetch_add(1, Ordering::SeqCst))
            } else {
                microsoft(asked)
            }
        });
        let world = World::with_msteams(name, &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        world
            .ops
            .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
            .await;
        (world, api)
    }

    #[tokio::test]
    async fn what_microsoft_says_to_try_later_waits_and_a_pause_it_asks_for_is_kept() {
        let fine = || Said::json(200, &json!({"id": "1"}));
        let (mut world, api) = answering("msteams-out-again", move |at| match at {
            0 => Said::json(502, &json!({"error": {"code": "ServiceError"}})),
            1 => Said::json(429, &json!({"error": {"code": "Throttled"}})).with("Retry-After", "30"),
            2 => Said::json(504, &json!({})),
            _ => fine(),
        })
        .await;
        let chat = format!("a:{DANA}");
        let paused = |world: &World| world.gateways.msteams.as_ref().unwrap().paused_for(&chat);
        let first = world.gateways.msteams.as_ref().unwrap().waits.pause;
        for code in ["502", "Microsoft asked for a pause in a chat"] {
            let tally = world.pass().await.remove(0);
            assert_eq!((tally.retry, tally.codes), (1, vec![code.to_owned()]));
            assert_eq!(world.waiting(Kind::MsTeams).await, 1);
            assert_eq!(paused(&world), Some(first));
        }
        // The second turn asked nothing: a pause follows a failure also where Microsoft names none.
        assert_eq!(posts(&api).len(), 1);
        let msteams = world.gateways.msteams.as_ref().unwrap();
        let place = known(&world, DANA).await.unwrap();
        for longer in [30, 60] {
            // It names thirty seconds, and then nothing: the next pause is twice the last.
            assert!(
                msteams
                    .post(&world.gateways, &place, None, |_| "x".to_owned().into())
                    .await
                    .is_err()
            );
            assert_eq!(msteams.paused_for(&chat), Some(Duration::from_secs(longer)));
        }
        assert!(
            msteams
                .post(&world.gateways, &place, None, |_| "x".to_owned().into())
                .await
                .is_ok()
        );
        assert!(msteams.pauses(&chat).is_zero());
        assert!(world.ops.inbox().await.is_empty());
    }

    #[tokio::test]
    async fn a_refusal_of_microsofts_ends_the_delivery_and_its_words_are_not_repeated() {
        for (status, code, why) in [
            (403, "BotNotInConversationRoster", "no longer has Brigade"),
            (403, "MessageWritesBlocked", "blocked Brigade"),
            (403, "NotEnoughPermissions", "answered 403, NotEnoughPermissions"),
            (413, "MessageSizeTooBig", "answered 413, MessageSizeTooBig"),
            (400, "see http://evil.example", "answered 400"),
        ] {
            let error = json!({"error": {"code": code, "message": "WORDS-OF-MICROSOFTS"}});
            let (mut world, _api) =
                answering("msteams-out-refused", move |_| Said::json(status, &error)).await;
            world.ops.gateway_of_mail().await;
            assert_eq!(world.pass().await[0].undeliverable, 1);
            let told = told(&world).await;
            assert!(told.contains(why), "{told}");
            assert!(!told.contains("WORDS") && !told.contains("evil"), "{told}");
            // Who took the app away is let go of, whoever told us first.
            let is_gone = code == "BotNotInConversationRoster";
            assert_eq!(known(&world, DANA).await.is_none(), is_gone, "{code}");
            // Only they are to be reached by mail: whoever blocked the app has said something else.
            assert_eq!(told.contains("mail gateway"), is_gone, "{told}");
        }
    }

    #[tokio::test]
    async fn who_took_the_app_away_unheard_is_told_from_who_blocked_it_and_let_go_of() {
        // Microsoft refuses the post in the same words, and tells the two apart when it is asked for the chat.
        for (status, why, stays) in [
            (403, "no longer has Brigade", false),
            (201, "blocked Brigade", true),
            (503, "blocked Brigade", true),
        ] {
            let api = StandIn::start(move |asked| {
                let named = asked.named();
                if named.ends_with("/activities") {
                    Said::json(403, &json!({"error": {"code": "ConversationBlockedByUser"}}))
                } else if named == "POST /amer/v3/conversations" {
                    assert_eq!(asked.json()["members"], json!([{"id": DANA}]));
                    Said::json(status, &json!({"id": "a:chat", "error": {"code": "BadArgument"}}))
                } else {
                    microsoft(asked)
                }
            });
            let mut world = World::with_msteams("msteams-out-unheard", &api).await;
            added(&world, &api, DANA, Some("dana@example.com")).await;
            let gateway = world.gateway(Kind::MsTeams).await;
            world
                .ops
                .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
                .await;
            assert_eq!(world.pass().await[0].undeliverable, 1);
            assert!(told(&world).await.contains(why));
            assert_eq!(known(&world, DANA).await.is_some(), stays, "{why}");
        }
    }

    #[tokio::test]
    async fn a_token_that_is_not_taken_is_asked_for_anew_once_and_a_refused_secret_keeps_the_message() {
        let (mut world, api) = answering("msteams-out-token", |at| match at {
            0 => Said::json(401, &json!({})),
            _ => Said::json(200, &json!({"id": "1"})),
        })
        .await;
        assert_eq!(world.pass().await[0].delivered, 1);
        let tokens = |api: &StandIn| {
            let asked = api.asked();
            asked
                .iter()
                .filter(|asked| asked.named().ends_with("/token"))
                .count()
        };
        assert_eq!((posts(&api).len(), tokens(&api)), (2, 2));

        let api = StandIn::start(|_| Said::json(401, &json!({"error": "invalid_client"})));
        let mut world = World::with_msteams("msteams-out-secret", &api).await;
        added(&world, &api, DANA, Some("dana@example.com")).await;
        let gateway = world.gateway(Kind::MsTeams).await;
        for _ in 0..2 {
            world
                .ops
                .send(&gateway.session_id, "to: dana@example.com\n\nhello", "", None)
                .await;
        }
        for _ in 0..3 {
            let tally = world.pass().await.remove(0);
            assert_eq!(tally.retry, 1);
            assert!(tally.codes[0].contains("Microsoft does not take the bot's id and secret"));
        }
        // Both wait, and Microsoft was asked once a minute and not once a turn.
        assert_eq!(world.waiting(Kind::MsTeams).await, 2);
        assert_eq!(tokens(&api), 1);
        assert!(world.ops.inbox().await.is_empty());
    }
}
