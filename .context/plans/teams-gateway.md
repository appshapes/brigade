# A Microsoft Teams gateway

Status: **a plan, 2026-12-27**. Work item 681, under roadmap item 680. Nothing here is built. What Microsoft needs and
what it cannot do is the research of work item 685 (`docs/research/teams-gateway.md`, "the digest" below); this plan
stands on it and repeats only what a choice below rests on. What the owner decided is section 9.

The owner's word (2026-12-27): "it is time for another big (huge) swing, adding a third gateway option: Microsoft
Teams. We will want parity where possible with our Slack gateway."

In this plan "a Brigade team" is ours and "a Teams team" is Microsoft's: a group of people with channels.

## 1. The shape

- **It is part of `brigade-server`,** beside the Slack and mail gateways, and nowhere else. Brigade is leaving
  Supabase, so no Edge Function is written.
- **Each organisation makes its own bot, in its own Microsoft directory.** A bot has one address, and Microsoft sends
  every message for it there. An organisation runs its own Brigade server, so its bot points at that server. One bot
  of ours for everybody would bring every organisation's messages to us.
- **One gateway serves one directory and one or more Brigade teams,** as one Slack app serves one workspace. The
  recipient is found across the teams by the code that does it for Slack (`resolve_recipient_across`).
- **It speaks Microsoft's HTTP interface itself.** Microsoft's kits are for C#, TypeScript and Python. The calls are
  few and in JSON, and the server already checks an RS256 signature against published keys for the board's sign-in
  (`crates/brigade-server/src/app/provider.rs`). No new crate is expected.
- **The machine's word for it is `msteams`,** which is Microsoft's own name for the channel: the configuration's member,
  the endpoint `/gateway/msteams`, the harness `gateway-msteams`, the skill. "teams" is already the word for our own
  teams in the same file, and a skill called `teams` would be picked for "message the team". People read "Microsoft
  Teams" and the session's name `teams-gateway`.

### 1.1 The configuration

```json
"msteams": {
  "app_id": "<the bot's id>",
  "app_secret_file": "/etc/brigade-server/msteams-app-secret",
  "directory": "<the organisation's directory id>",
  "bot_name": "Brigade",
  "teams": [{"join_secret_file": "/etc/brigade-server/ops.secret"}]
}
```

An unknown member is refused, as today. An earlier server therefore refuses a file with `msteams` in it: a server taken
back to an earlier version needs that member taken out first. The operator's page says so.

### 1.2 What the server keeps

Slack can list its channels and its people. A bot in Teams cannot ask where it is installed: Microsoft tells it once,
when it is added. So the server writes down, for each person and each Teams team that added it, the ids needed to write
there and the address of Microsoft's service to use. For a person it also keeps their email address, looked up when they
add the app, because Microsoft takes no email address for a first message. Step 1 tries that look-up.

- It is a file of its own, `<data>/gateway/msteams.json`, with the thread rows of this gateway and the ids of the
  deliveries it is done with. `state.json` gets no new kind, so an earlier server still reads that one.
- The gateway's own credential for a Brigade team is kept there too, so the file is private to the server's user.
- If the file is lost, a place is learned again from the next message that comes from it. Until then a session's
  message there is answered with "Brigade is not in that chat or channel".
- When the app is removed, Microsoft says so and the row goes.

### 1.3 A message that comes in

In this order; nothing of a request is read before step 2 has passed.

1. The size is bounded, and one of the places for gateway requests is taken, as for Slack.
2. The signature: Microsoft's, by a key it publishes and has endorsed for `msteams`; its issuer
   (`https://api.botframework.com`); for our bot's id; not expired.
3. The service address in the request is the one that was signed, and it is one of Microsoft's own hosts. The bot's
   token is sent to that address, so this is what keeps the token from going elsewhere. For the public cloud the pages
   name `smba.trafficmanager.net` and no list of others; step 1 notes what comes, and the code holds the names.
4. The directory is the configured one. A request of another directory is dropped, and counted in the log. This is the
   directory the conversation belongs to, and in a shared channel not always the writer's; step 9 is for the writer.
5. What it is: a message, an app added or removed, or something the gateway does not carry (an edit, a deletion, a
   reaction), which is answered and dropped.
6. In a channel, what kind of channel it is: standard and private ones are served. A message of a shared channel, of
   a kind the gateway does not know, or of a channel whose kind Microsoft did not say, is dropped. The message
   does not say the kind reliably, so the server asks Microsoft Graph once for each channel
   (`GET /teams/{id}/channels/{id}`, `membershipType`, with the header `Prefer: include-unknown-enum-members`, without
   which `shared` comes as an unknown value) and keeps the kind alone, which a channel never changes.
7. A message in a channel that neither names the bot, nor is a command meant for it, nor answers in a thread the
   gateway is part of is dropped and not written down, as on Slack.
8. The same message delivered twice is carried once, by the rule Slack's has (`Gateways::carry`): it is written down
   as done after the send, never before it. Microsoft waits 25 seconds for our answer, and says that it may deliver
   again after a failure but not that it will. So the gateway is ready for a message that comes twice, and does not
   count on a second delivery: when a send fails, the person is told in the chat that the message did not go on, and
   the delivery is written down as done, so that a second one does not send what the person was told is not sent.
9. Who wrote is looked up among the members, by their id in the directory, before a command is answered too. The
   directory's people and its guests may write, in a channel and in the chat with the bot, whether or not a guest is in
   a Teams team that added the app (the owner's ruling of 2026-12-28). Somebody whom the look-up does not place is
   refused with a sentence. When the look-up itself fails, nothing is sent on and the person is told.
10. The recipient, the send, the reaction, or the answer to the person.

### 1.4 A message that goes out

The turn is Slack's: the oldest first, the place found, posted, the thread kept, acknowledged; one line back to the
session when it could not be delivered. Two things differ. The token is fetched with the bot's secret and renewed
before it ends. And Microsoft limits how fast one conversation may be written to, so "too many requests" leaves the
message in the inbox for the next turn, as Slack's does.

A post is kept under 80 KB, which is Microsoft's advice for its limit of about 100, counted in UTF-16.

### 1.5 Left out for now

**Group chats.** The app is offered for a person and for a Teams team only. Microsoft lets people of other
organisations use a bot in a group chat, and the Slack gateway has no group messages either.

**A connection of the bot's own.** Microsoft has a way for a bot to fetch its messages over a connection of its own, so
that a server would need no public name. It is a preview, for new bots and for trying things out only, and a program
without Microsoft's kit has to speak a protocol of its own for it. The gateway needs a public HTTPS name, as the Slack
one does. Worth another look when it leaves the preview.

## 2. Parity with Slack

What each rests on, with Microsoft's pages, is in the digest. "The same" is said of what a person and a session see.

| Slack today | On Teams | How |
| --- | --- | --- |
| A session writes to `#channel` | the same, in a channel of a Teams team that has the app | A channel's name is unique only inside its Teams team. `#checkout` works where one channel has the name; otherwise the answer lists `#Engineering/General` and its like |
| The bot joins a public channel by itself | cannot be had | Somebody adds the app to the Teams team once; then all its standard channels work. A private channel needs it added there as well, which Teams offers at the first mention. A shared channel is not served |
| A session writes to a person by email address | the same, for a person who has the app | Looked up among the people who added the app; no permission is needed for it. Nobody else can be written to: Microsoft refuses it, also for somebody of a Teams team that has the app (tried in step 3) |
| A session writes to `@handle` | another way | Teams has no handles, only names with spaces. `@Dana Reed` works when one person has that name; otherwise the answer asks for the address |
| `@handle` in the text tags a person | another way | The address in the text, `@dana@example.com`, becomes a mention. A whole team or channel is never tagged |
| An answer in the thread reaches the session | the same in channels; another way in the chat with the bot | There a person cannot start a thread, as step 2 found. They answer a session's message with "Reply with quote", the session's next message starts a thread under that answer, and both write on there (ADR 0102). An answer that quotes nothing and is in no thread is met with a request to name the session |
| An answer in a channel needs no mention of the bot | the same | A permission asked for when the app is added to the Teams team. It reaches further than Slack's: every message of every standard channel of that Teams team is sent, and not only of the channels a bot was invited to |
| A person writes first: `to:` and a name, a label or five characters | the same | The same code |
| `/brigade sessions`, answered to that person alone | another way | In a channel `/sessions` and `/help`, listed under the bot's name: only the person sees the question and the answer, and both are gone after 24 hours. In the chat with the bot the word `sessions` does it |
| `/brigade send`, seen by nobody else | cannot be had in a channel | Teams takes no reply to such a message, so the session's answer would have no place. The person writes in the chat with the bot |
| The Brigade reaction says "sent on" | another way | Teams' own right arrow (`27a1_blackrightwardsarrow`), and not the robot, which the owner turned down for Slack (ADR 0081). No way was found for a bot to use an organisation's own picture |
| A decision's question, a digest, a comment for one person | the same | The same text, in Teams' formatting. No buttons, as on Slack |
| An invitation to the board's app | the same | `brigade board invite <name> --msteams <address or name>`, to one person, never to a channel |
| The server's notices from a second machine | another way | Microsoft ended the simple incoming webhook in May 2026. A workflow in Teams gives an address in its place; it belongs to a person and can be left without an owner, so it wants a second one. The page recommends mail or Slack where there is one |
| Files, edits and deletions are not carried | the same | |
| Several Brigade teams on one bot | the same | |

## 3. What a person on Teams sees

Drawn by the design lane, in the chat with Brigade and in a channel. The names are made up, and the frame is not Teams'
own look. The words in it are the ones to build.

![Six moments, each in the chat and in a channel: the greeting, a session's message, an answer and what comes back in its thread, the list of sessions, a refusal, and somebody who writes first. In a channel two refusals: of a name that nobody has, and of a message that only its writer sees](teams-gateway.png)

What the drawing settles:

- **Plain text, no cards.** It is quoted, searched and read aloud well, and one page describes Slack and Teams.
- **A greeting,** which Slack has no moment for: once in the chat when a person adds the app, and once in a Teams team,
  as one post that names who added it and never one to each member. Microsoft advises to leave it out in a large team,
  and where an administrator installed the app ahead (`backgroundInstall`): there the first message of a session says
  what Brigade is.
  It says in the open that Brigade is sent every message, because the others in the team agreed to nothing.
- **"Brigade team harbour",** never "team harbour": there the word is Microsoft's.
- **An arrow on a person's message says that it went on to the session,** and nothing more: a check mark would read as
  "done", eyes as "seen". It is put there after the send and never decides whether there is one.
- **A mention stands before the text** and not before the session's name, or the two read as one name.
- **How to answer is said on a session's first message only,** and not in a thread. In the chat it is "reply to this message with a quote" since
  step 2 (ADR 0102), and in a channel "Reply in this thread".
- **An answer typed below,** with no quote and in no thread, will be the commonest mistake. Its refusal names the session that
  wrote last, and says to quote its message or, where that stands in a thread, to write there. It also gives the line `to:` with that session's characters, for a client that
  says of no message which one it quotes. It guesses nothing and sends nothing.
- **A wrong name** is refused with a word that a new message is needed: on Teams people correct a message by editing
  it, and the gateway does not carry edits.
- **Who writes first by a name** reads which session has it and where its answer will come.
- **`sessions` in the chat, `/sessions` in a channel.** A message that mentions Brigade with the word works there too. The texts say to type `/` and choose it: sent before Teams shows its list, `/sessions` is a message that everybody sees, and only its answer is private. Microsoft's page on slash commands names channels, group chats
  and meetings, and not the chat with a bot.
- **Anything else written to Brigade so that only its writer sees it** goes to no session. The refusal says why, and where to write it again (ADR 0108).
- **There is no `/send`.** Only the person sees what a command starts, and Teams takes no reply to such a message, so
  an answer would have no thread to come in. Whoever wants to write unseen does it in the chat with Brigade.

A session's text is escaped for every formatting Teams reads by default, Markdown and HTML, so that it can draw no link
and no mention of its own. The page does not list inline code: where it does not show, the five characters are bold.

The design lane looks at the real thing in Teams, on a phone too, before step 2 is called done.

## 4. The setup

Two people at most, each once; often one person is both. Everything else a session does for the operator.

| | Who | What |
| --- | --- | --- |
| 1 | the operator | Signs in to Microsoft once, in a browser window that Microsoft's tool opens |
| 2 | a session | Makes the bot (for this one directory, which has to be asked for), its secret and its app with Microsoft's own tool, uploads our manifest and icons, writes the configuration and restarts the server |
| 3 | an administrator of Teams | Uploads the app's file to the organisation's list of apps, or approves it there, and makes it available to everyone |
| 4 | the owner of a Teams team | Adds Brigade to the team, and agrees to what it asks |

The person starts step 1's command themselves. Started by a session, the tool shows a code to type in instead, and a
directory made since July 2026 refuses that way of signing in, as do older ones with Microsoft's security defaults on.

Available to everyone, because an app made available to chosen people only keeps guests out, even a guest among the
chosen, and the owner's ruling lets guests in. The administrator can also install it ahead for everyone or for some
people; a session can then write to them first. Without that, each person adds it once.

Step 3 falls away where the organisation lets its people add their own apps, and a person can add Brigade for
themselves alone in place of step 4. Which account makes the bot matters: only that account can manage it later, so
the page says to use one that outlives a person's job.

The manifest is a file of this repository, with the server's name and the bot's id filled in by the session that does
the setup. The operator's page has these four rows, the manifest and the configuration, and nothing else; what each
permission allows is behind a link. A check in the repository reads the manifest against Microsoft's schema for it,
kept as a copy beside the test.

**Rehearsed on 2026-12-29** (work item 691) by four sessions that had only the page, with stand-ins for Microsoft's tools. A real setup with the
tool `teams`, which none of us has run, takes a person's sign-in and is open. It has to settle whether the tool makes the bot's service principal, and
whether the Teams admin center shows that an app is available to everyone where Microsoft's page says: the app, Users and groups, Availability.

The bot's secret ends on a day that Microsoft sets, and the gateway stops with it. The session that does the setup
says the day and puts it on the team's board as a work item; the server's log says when Microsoft refuses the secret.

## 5. What `docs/security.md` has to say

New sentences for section 14, in the commit that opens the gateway. The owner has ruled on the first three (section 9).

- **What the bot is sent.** Every message of every standard channel of a Teams team that added it, and of a private
  channel it was added to by itself. People can still add it to a shared channel; Microsoft then sends that channel's
  messages too, and the server drops them. That is wider than on Slack, where it is the channels the bot was invited
  to, and the page says so in these words. The gateway drops all but a message that names it, an answer in a thread
  it is part of and the one word `/sessions` or `/help`, and writes nothing of the others down. Whoever adds it agrees to this, and the greeting tells the others.
- **What the bot can read of channels.** The names, the descriptions and the settings of every channel of a Teams team
  that added it, by the permission `ChannelSettings.Read.Group`. The server keeps only what kind each channel is.
- **Who can write to a session.** Whoever can open the bot's chat in the configured directory, and whoever is in a
  standard or a private channel that it serves, the organisation's guests included. People of another organisation who
  are only in a shared channel cannot, and the page says how: the server serves no shared channel. It must not say that
  the directory's id in the message does this, because that id is the channel's. Microsoft vouches for who the person is: a
  session is told their id in the directory. The name beside it is unverified text. As ever, nothing a person writes
  approves anything.
- **Who can read it.** Microsoft, and the organisation's administrators, who can search and export the chats with the
  bot and its channels.
- **What leaks with the bot's secret.** Its holder can write as the bot wherever the app is, read the members of those
  Teams teams with their addresses, and read the messages of their channels. It cannot make a message seem to come from
  a person: those are signed by Microsoft. Here Teams is stronger than Slack, whose leaked signing secret can.
- **One directory, checked twice.** The bot is made for one directory, and the server compares the directory of every
  request too: Microsoft says that the first does not stand in for the second. Neither tells who is an outsider in a
  shared channel.
- **What the server keeps** (section 1.2): the ids and the email addresses of people who use the app, until it is
  removed; and, for a thread, at most 120 characters of what was written, for 90 days, as for Slack.

## 6. The contracts and the decisions to write down

- **Protocol v1, the REST contract and the webhook gateway's contract do not change.** The gateway is a member with a
  session, and a session's harness is free text there. `gateway-` is already the mark of a gateway.
- **What an older member's machine does.** `gateway.msteams` in `.brigade.json` is ignored by it where Slack or mail
  stands beside it. Where it stands alone, an older session says that the gateway member is not usable and goes on; the
  page says so. A digest's recipient needs more care: an older session takes every `@name` and `#channel` for Slack's,
  and would post a digest meant for Teams' `#general` in Slack's. So Teams' recipients stand in a member of their own in
  `reports.json`, which an older session does not read, and never among `recipients`. An older session that rewrites
  the file drops that member, because it writes back only what it knows: the digest then goes to the others, or to the
  person's own address or session, and never to a channel of the same name on Slack. Step 5 kept this form and says it on
  the digests' page (ADR 0109): a file of its own would survive the rewrite, and could disagree with the first.
- **Which gateway takes an address when a team has several.** Today Slack comes before mail. The order: what
  the subscriber chose, then Slack, then Teams, then mail, so that nothing changes for a team that has Slack (ADR 0109).
- **ADRs:** one for the shape of section 1 with what it means for `docs/security.md`, in step 1; one for the
  recipients and their order, in step 5.

## 7. How it is proven

- **Without Microsoft, in `make server-test`:** a stand-in for its services, as Slack has one, with keys the test
  makes. It holds every refusal of section 1.3 one by one (another issuer, another bot's token, an expired one, a key
  not endorsed, a service address other than the signed one, one that is not Microsoft's, another directory, a writer
  who may not write), a delivery made twice, a crash between the send and the note, "too many requests", and the texts
  of section 3.
- **With Microsoft:** one real exchange for each step of section 8 in AppShapes' own directory, by QA, seen on a desktop
  and on a phone. (Step 2 was not seen on a phone: the owner's decision `687 8986ae7c`. The web client is what was tried.) It needs two people with Teams there (section 9): the second one looks whether a private answer stays
  private.
- **What only a real try can settle,** each to be tried in the step that needs it: how Microsoft delivers again after a
  failure; whether an answer on a phone carries its quote and its thread; what a notification shows.

Four things decide what may be promised, so step 1 tries them in our own directory before anything is built on them,
and corrects the digest and sections 2 and 5 here. On the first two, Microsoft's pages contradict each other.

**What step 1 found on 2026-12-28** (the digest's section 9 has it whole): in the chat with the bot the address needs no permission,
so the fourth try is answered for the chat. The other three, and the fourth in a Teams team, need the app in a Teams team, and the app of step 1 is
for a person's own chat alone. They are open, and are step 3's (688) to try before it builds on them. Until then a
session writes to nobody but a person who has the app, and the pages promise no more.

- **Writing first to somebody who only shares a Teams team with the bot.** Tried in step 3 for a person who had taken the app away: refused. So the
  table's "has the app" stands, and the member's page tells people to add it.
- **Private channels.** Tried in step 3: they work both ways, and an answer need not name the bot.
- **Telling a shared channel from a private one.** Tried in step 3: Microsoft Graph's call tells them apart, with the header; the digest's section 9 has the answers.
- **A person's address without a permission,** in the chat when they add the app and in a Teams team. One page says that
  a bot can read it; the page on the call does not show it. If it cannot in a team, the app asks for
  `TeamMember.Read.Group`; if it cannot in the chat, a person outside every Teams team is written to by their id only.
  The same try shows whether the look-up tells a guest in the chat.

## 8. The steps

Each is a work item under 680, 686 to 691 in this order. Each ends with the real exchange named, on our own server.

| | The work item | It is done when |
| --- | --- | --- |
| 1 (686) | **A session's message arrives in a person's chat on Teams.** The configuration, the bot made in our directory, the endpoint that knows when a person adds the app, the token and the post | a session's `brigade send` to the gateway with `to: <address>` (their id in the directory, if the address cannot be looked up) is read in Teams by a person who added the app, every request not signed for us is refused, and the tries of section 7 have their answer, or are named as open with what is left out for it |
| 2 (687) | **A person on Teams sees the sessions, writes to one and gets its answer.** The chat with the bot, both ways, with the greeting, threads, the reaction and the refusals | the six moments of section 3 were seen as drawn in the chat, by the design lane too, an answer with a quote and one in a thread reached the session that asked, and a guest outside every Teams team could write |
| 3 (688) | **Channels.** Teams teams and their channels, names and addresses of people there, mentions, answers in a channel's thread | a session posted to a channel, a person there answered in the thread, a message to nobody in the channel was dropped, and the channel's moments of section 3 but the commands were seen as drawn |
| 4 (689) | **The commands.** `/sessions` and `/help` in a channel, answered to the person alone | a second person in the channel saw neither the question nor the answer |
| 5 (690) | **The sessions' side.** The skill `msteams` in the five packages, the address in `.brigade.json`, digests, a decision's question, a comment for one person and an invitation by Teams | each of the four was sent from a session and read on Teams, and an older plugin beside it did no harm |
| 6 (691) | **The setup by a session, and the pages.** The operator's page, the member's page, what cannot be had, and a run of the whole setup by a session that had only the page | somebody who was not part of the build turned it on with the four steps of section 4 |

Steps 1 to 4 ship in server releases and leave the gateway off for everybody who does not configure it. Step 5
ships with the plugin. Step 4 stands on what step 3 knows of Teams teams and their members, and step 5 needs step 3
only for its channels.

## 9. What the owner decided

The first three on 2026-12-27; the questions, with what was turned down, are decisions on work item 681.

1. **How do we get Teams for our own directory, so that a real message can arrive there?** Microsoft 365 Business Basic
   there: a free month, and then two people kept on it. Our mail stays at Google.
2. **May Microsoft send our server every message of the channels that Brigade is added to?** Yes, as on Slack. The
   server drops all that is not for a session. On 2026-12-29: it may check whether a message's whole text is `/sessions` or
   `/help`, and answers its writer alone (decision `689 2478889b`; until then it was to drop the others unread).
3. **Who may write to a session from Teams?** As on Slack: everybody in the organisation who has the app, and guests of
   a Teams team that added it. On 2026-12-28, of a guest who is in no such team and can open the chat: they may write
   too, as on Slack.
4. **May the app ask for `ChannelSettings.Read.Group`, so that private channels work from the start?** Yes
   (2026-12-28), if the try of section 7 confirms it.

The digest's other questions are answered by this plan: each organisation has a registration of its own (1), the app is
available to everyone (4), an arrow and no robot says "sent on" (3), a public HTTPS name is needed (1.5), and threads
are built on while Microsoft calls them a preview (2), since in a channel an answer lands in its thread without them.
Our own bot is made by an account of the directory that is no person's own. Nothing else waits for the owner before the
build. The requirement of section 10 is the owner's to add.

## 10. The requirement's words

Proposed for the project Brigade, beside R19, the owner's to add:

> A session writes to a person or a channel on Microsoft Teams, the answer comes back in the thread, and a person there
> can write to a session first
