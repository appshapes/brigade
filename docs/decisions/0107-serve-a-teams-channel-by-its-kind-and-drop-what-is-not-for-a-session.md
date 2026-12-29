# 0107. Serve a Teams channel by its kind, and drop what is not for a session

- **Status:** Accepted; superseded in part by 0108
- **Date:** 2026-12-28
- **Supersedes:** none

## Context

The gateway for Microsoft Teams now writes in channels too (work item 688). A bot in a channel is sent only what mentions it, unless the Teams team grants it `ChannelMessage.Read.Group`;
then Microsoft sends every message of every standard channel. Without that permission a person has to mention the bot in every answer, which nobody on Slack has to.

People of other organizations can be in a shared channel. The directory's id in a message is the channel's and not the writer's, so it does not tell them apart, and what a message says of its channel's kind
is not reliable. The owner ruled that everybody of the directory in a channel may write, that Microsoft may send every message of the channels Brigade is added to, and that
`ChannelSettings.Read.Group` may be asked for, so that shared channels can be told from the others and left out.

## Decision

- The app asks a Teams team for these two permissions, and for no other.
- A channel's message that neither mentions the bot nor stands in a session's thread is dropped first, before anything is asked of Microsoft and before anything is written down. A thread is a session's when a
  session wrote in it, or when its first message went to one. Where somebody writes to a session in the middle of a thread among colleagues, the others' messages there stay theirs until the session answers in it.
  What a message quotes does not count: that can be the word of the writer's client alone.
- Before anything else of a channel is carried, either way, the server knows its kind. It asks Microsoft Graph, once a minute at most until it has an answer, and keeps that, because a kind never changes. Standard and private
  channels are served. A shared one is not, and neither is one of a kind the server does not know or that Microsoft did not say: there whoever writes to the bot is told that, and nothing else.
  A team's first channel, whose id is the team's, is not taken for a standard one by that alone, since a request could give a shared channel's id as its team's. While Graph does not answer, the bot service's own list of the
  team's channels is enough: it names the first channel as a standard one, and lists nothing when it is asked for a shared channel as if it were a team.
- Who wrote in a channel is asked of Microsoft as in the chat. The answer is held in memory for a day, and in no file.
- What the gateway itself answers in a channel is shown to the person who wrote, alone. Where Teams does not take that, the server's log says so, and the answer is never posted for all.
  One thing is said for all to read, in the thread of the message and with a mention of its writer: that nobody read it in seven days ([ADR 0104](0104-keep-an-unread-message-its-seven-days-and-tell-its-sender-when-it-ends.md)). A private answer would be gone after a day, and whoever wrote a week ago is not there waiting for it. Where the thread is gone, or its writer is no longer in the channel, nobody is told.
- A session names a channel as `#checkout`, or `#Engineering/Checkout`. A team's first channel goes by the name that Microsoft Graph says, since whoever made the team can have chosen it, and by "General" until Graph has. A name that several channels have is refused, with the whole name of each, and with their ids where that is the same too. So is a person's name that several have.
- An email address after an `@` in a session's text mentions its person where they are in the Teams team, and stays text where they are not, or where two of the people mentioned have one name. No text of a session's mentions a whole team or channel.
- A Teams team is greeted once, in its first channel, in the open, by one message that names who added the app and says that every message is sent to it. Where an administrator added the app,
  or the server first heard of the team in another way, the first message of a session says it.

## Alternatives considered

- **To ask for no permission, and have people mention the bot in each answer.** Lost: most answers would reach nobody, and the bot could not say so, because it would not be sent them.
- **To believe what a message says of its channel's kind.** Lost: a maintainer of Microsoft's own kit reports a shared channel's message that says neither. In our own tries the messages said it; one answer of Microsoft Graph's for each channel costs little beside a wrong one.
- **To serve a team's first channel without asking,** since everybody in the team is in it. Lost: it rests on a request's word that this is the team's first channel, and the list says it as fast.
- **To tell people of other organizations apart one by one,** and serve shared channels. Lost for now: the message does not say it, and one wrong answer lets a stranger write to a session.
- **To take every thread that a message to a session stands in for the session's,** as on Slack. Lost: colleagues who write on in their own thread would write to a session without knowing it.
- **To answer in the open where a private answer is not taken.** Lost: the list of sessions would be shown to a whole channel, by a failure.
- **To keep the members of a Teams team in the file,** for mentions. Lost: it would be a copy of the directory on the server's disk for the sake of a name in a text.

## Evidence

- Microsoft's pages and its open-source kit, read on 2026-12-28: `docs/research/teams-gateway.md`, sections 4 and 9.
- Tried on 2026-12-28 in Teams itself, with two made-up teams: standard, private and shared channels, in the same page's section 9. Nobody of another organization took part.
- The rules are held by tests against a stand-in for Microsoft, in `server/crates/brigade-server/src/gateway/msteams_channels.rs`. That nothing of a dropped message is in a file or in the log is held by
  `server/crates/brigade-server/tests/msteams.rs`, over the server that is shipped.

## Consequences

- Whoever holds the bot's secret can read the channels of every Teams team that added the app. The page on security says so.
- In a Teams team that did not agree to `ChannelSettings.Read.Group` no channel but the first is served, and whoever writes in another is told to have the app added again.
- Whoever writes to the bot in a shared channel gets no answer.
- A private answer lives for a day in Teams and takes no reply.
- Revisit shared channels when Microsoft's requests say of which organization a writer is.

## References

Work items 681 (the plan, and the owner's rulings `77739b2d`, `62718bde` and `88ba67f8`) and 688; the plan, `.context/plans/teams-gateway.md`;
[ADR 0098](0098-give-microsoft-teams-a-bot-in-each-organizations-own-directory.md), [ADR 0102](0102-carry-what-a-person-writes-on-teams-once-and-tell-them-what-became-of-it.md);
[`docs/security.md`, section 14](../security.md#14-the-mail-and-slack-gateways).
