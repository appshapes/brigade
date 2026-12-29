# What Microsoft Teams asks of a gateway, and what it can do beside Slack's

Work item 685, for the plan of a Teams gateway (work item 681, under roadmap item 680). Every page below was read on
**2026-12-27** or 2026-12-28, without signing in to anything. So this page is what Microsoft writes, not what Teams does, **but for
what is marked "measured" or "tried"**, and the part "What our own tries showed": that was done on 2026-12-28 in one
organization's directory, by the sessions that build the gateway's first step (work item 686).

How to read a claim:

- A number in brackets, **[7]**, means it was **read there**: the page is in [Sources](#sources), with the day Microsoft
  last changed it.
- **Inferred** means that no page says it in so many words, and the reason is beside it.
- **Contradiction** means that two of Microsoft's own pages disagree. They are collected in
  [What stays unsure](#9-what-stays-unsure).

Microsoft now writes "agent" for a bot, and "Agent Communication Service" for what was the Bot Framework's connector.
This page says "bot" and "the bot service".

## The short answer

- **It can be done, and most of what the Slack gateway does has a counterpart**: direct messages, mentions, threads,
  commands, answers that one person sees, reactions. Several of these are recent, so older articles say otherwise.
- **The largest difference is how the bot reaches people.** On Slack an installed bot can write to anyone. On Teams it
  can write to a person only when the app is installed for them, and to a channel only when the app is in that team.
- **One registration for each organization that runs its own server** fits Brigade best (inferred,
  [section 1](#1-who-the-bot-is)). Microsoft allows one for many.
- **A session can do nearly all of the setup.** A person signs in, an administrator uploads the package by hand (a
  program alone was refused when measured, which does not settle it), and a team's owner or an admin adds it to the team.
- **No Azure subscription is needed** (one saves a sign-in, [section 2](#2-what-an-organizations-admin-does)), and no charge for messages was found.
- **Four things cannot be had**: our own picture as the reaction, the bot joining a channel by itself (unless it holds a
  permission for the whole organization), a name that works as `@name` does, and a promise that a failed delivery comes again.

## 1. Who the bot is

**Three records.** A Teams bot is an app registration in an organization's directory (Entra), a registration with the
bot service that holds its address, and an app package (a manifest and two icons) that people install [1].

**Two ways to hold the second record** [2]:

| | Managed by Teams | Managed by Azure |
| --- | --- | --- |
| Azure subscription | not needed | needed for as long as the bot exists |
| Who can change it | only the one Microsoft 365 account that made it | whoever Azure's roles allow |
| Signing people in (SSO, OAuth) | not possible | possible |
| Microsoft's advice | start here, move only if needed; fit for production | when the bot signs people in |

The gateway does not sign people in, so it does not need the second (inferred: it acts as itself, as on Slack). A
registration can be moved from Teams to Azure later and keeps its ids and its secret [3].

**One for many organizations, or one each.** Both exist:

- The directory's setting `signInAudience` decides it. Microsoft's own tool makes a registration for many
  organizations unless it is told `--sign-in-audience myOrg` [4] [5].
- One registration has **one address**. The messages of every organization that installs the bot go there, and the
  program behind it has to keep them apart [4].
- **Inferred: one for each organization.** Each organization runs its own Brigade server. With a shared registration
  every organization's messages would come to one of those servers, and each server would need the shared secret.
- Either way the server must compare the organization's id in each message with the one it expects. Microsoft says
  that a registration for one organization does not replace that check [4]. The check alone does not keep outsiders out
  ([section 4](#4-receiving), "Who wrote").

**What Microsoft has ended or will end:**

- The Azure setting "Multi Tenant" is deprecated: none can be made after 2025-07-31 [6]. **This does not end bots that
  serve many organizations.** The setting "Single Tenant" serves them too, whatever its name says [2].
- The Bot Framework SDK is no longer supported, and Teams Toolkit is deprecated for bots [7]. The service behind them
  goes on, and its HTTP protocol is documented for programs that use no SDK [8], which is what a Rust server needs.
- Office 365 connectors, with their incoming webhooks, were retired between 2026-05-18 and 2026-05-22 [9] [10].

## 2. What an organization's admin does

**The shortest way.** After one sign-in by a person, the registration is a session's work.

| Step | Who | A session can do it |
| --- | --- | --- |
| Sign in with `teams login`, in a browser or with a device code [11] | a person with a work account; an organization can keep its people from making registrations [58] | no |
| `teams app create --name … --endpoint … --sign-in-audience myOrg --env <file>` makes all three records and writes the secret to the file [5]; more commands set the manifest, the permissions and the icons, and download the package [12] [13] [14] | the same account | yes |
| Let the package into the organization | a Global or a Teams administrator | see below |
| Add the app to a team, and agree to what it may read there | an owner of the team, perhaps a member ([section 9](#9-what-stays-unsure), point 3), or an admin in the admin center [25] | no |

**Letting the package in** has three ways [15]:

1. An admin uploads the package in the Teams admin center. No approval follows, and the app is there "after a few hours".
2. Anybody submits it, from Teams or through Microsoft's API, and an admin approves it [18]. Submitting cannot be turned off.
3. A person uploads it for themselves or for one team. No admin acts, but three settings have to allow it, and a change
   of the setting can take up to a day [16].

By API, an administrator's own sign-in can also publish it at once. The page on that call says that a program without a
person cannot [17], and one was refused when it was tried; it is not settled ([section 9](#9-what-stays-unsure), point 12).

**Consent.** What the bot reads in a team is a permission for that team alone ("resource-specific consent"). It is
written in the package and agreed to when the app is added there, all or nothing, with no consent for the whole
directory [19]. By default an organization allows it for every app that is not blocked, under a policy that Microsoft manages
and may change [20]. The permissions a gateway may want:

| Permission | What it is for | Who agrees |
| --- | --- | --- |
| none | direct messages, mentions, posting, the list of channels | nobody beyond installing |
| `ChannelMessage.Read.Group` [21] | answers in a thread without a mention | whoever adds the app to the team |
| `TeamMember.Read.Group` [22] | finding a member of that team by email, if the bot service's own list does not do it ([section 3](#3-sending)) | whoever adds the app to the team |
| `TeamsAppInstallation.ReadWriteSelfForUser.All` [23] | the server installs the app for a person, so that it can write first. The package must name the app's directory id (`webApplicationInfo`) [25]. A package that asks for permissions of the kind above needs an `…AndConsent…` one instead [25]; whether permissions for a team count when it is installed for a person is not said | a **Global Administrator**; a Teams Administrator can only look [24] |

**Having it in front of people.** An admin can install an app ahead for chosen people or for everyone in the admin center
[25]. That needs no permission of the bot's own, so it is the smaller way to let the bot write first (inferred).

**Step by step, with the bot registered in Azure** (for work item 686). An administrator who is signed in to the Azure CLI can have
a session do every step but the catalogue, as far as the pages and the measurement go. "Measured" is explained at the top of this page; the commands are named as
Microsoft's pages name them.

| Step | How it is done | What it needs | Known from |
| --- | --- | --- | --- |
| The bot service switched on in the subscription, once | by command | a role on an Azure subscription | measured |
| The app in the directory, and its secret | `az ad app create --sign-in-audience AzureADMyOrg`, `az ad app credential reset` [68] | the CLI's sign-in | measured; Microsoft then gave the bot a token for that secret |
| The bot, on the free tier | `az bot create --app-type SingleTenant` [69] | the subscription, for as long as the bot exists [2], and a role on it: Owner when measured, `Contributor` is enough by [83] | measured |
| The bot's Teams channel | `az bot msteams create` [69] | the same | measured; no agreement was asked |
| The package | a zip that the session makes | nothing | measured: the admin center took it |
| **The organization's catalogue** | **by hand**, in the Teams admin center: Teams apps, Manage apps, Actions, Upload new app, one zip | a signed-in administrator, Global or Teams | measured. The dialog asks for nothing but the file and says that an app should be tested first. The app then reads as Unblocked. A person signed in, and a script did the clicks |
| The same, by a program alone | refused, 403, by Microsoft Graph | | measured twice: with `AppCatalog.ReadWrite.All` alone, and 77 seconds after it was given the role Teams Administrator as well. Not settled ([section 9](#9-what-stays-unsure), point 12) |
| A member finds the app and adds it | in Teams, under "Built for your org" | no setting changed | measured, about an hour after the upload; whether it was there sooner was not looked at |
| Consent to permissions for the whole directory | `az ad app permission admin-consent` [72] | a Global Administrator | read |
| Installing for a person | Microsoft Graph [23] | `TeamsAppInstallation.ReadWriteForUser.All`, held by a program [73]; perhaps the `…AndConsent…` one, as in the table above | read |
| Installing in a team, with what the app may read there | Microsoft Graph, the permissions listed in the call [53] | `TeamsAppInstallation.ReadWriteAndConsentForTeam.All`, held by a program [73] | read |

- **The CLI's sign-in** needs a browser and a second factor, since changes through it require one [80]. In the measurement it was
  there already, so that sitting was not seen.
- **The terms for the Teams channel.** The portal asks to agree to them [70]. The command does not mention them [69], Microsoft's
  Teams tool runs that command and nothing more for a bot in Azure [71], and when it was measured nothing about terms was sent. Whether
  Microsoft asks for them later is not said.
- **The catalogue without the admin center** (read, not tried). The CLI's own token may not write to it [74] and cannot be given more
  [75]. A helper app of the organization's own could, with an administrator signed in to it [17]. That is a browser sitting as well: signing
  in with a code is blocked in directories made since 2026-07-01 [79]. It would last for 90 days without use [78], so it pays only
  where new versions of the app come often (inferred).
- **A helper app that installs** can do so for everybody, and is allowed by commands that ask nobody, so it should be removed after
  the setup (inferred).

**What the Azure way needs, and what it saves.** A bot that only speaks to Teams is free there: tier F0 has unlimited messages on
standard channels, and Teams is one [41]. The subscription asks for a credit or debit card, and a free account is disabled unless
it moves to pay-as-you-go within 30 days [82]. The role `Contributor` is enough [83]; no built-in role for bots alone was found.

Without Azure, the Teams tool registers the bot but has no command for the catalogue [5], so an administrator uploads the package in
the Teams admin center afterwards. Microsoft's older Agents Toolkit does both on one sign-in, but sends the app for review even for
an administrator [84], and it is deprecated for Teams apps [85]. So for an organization with nothing set up **both ways take two sign-ins**, and in
the same browser the second may ask for nothing, when the person chose to stay signed in [86]. Azure saves one where a session already has the
CLI's sign-in. That sign-in works for a directory with no subscription too [87], so the helper app can install the app there as well.

**Three lines for the setup page** of a Team Admin who is not technical. They are for the Azure way, up to the
upload; after it each person adds the app in Teams, under "Built for your org":

- **What a session does for you:** it registers the bot with Microsoft, connects it to Teams, and makes the app's file.
- **What you do yourself:** sign in to Microsoft when the session asks, and confirm it with your second factor. Then open the Teams
  admin center, go to Teams apps, Manage apps, Actions, Upload new app, and choose the file. That is three screens and one file.
- **What you need before you begin:** a work account that is a Teams or a Global administrator, or a colleague who has one; its second factor
  at hand; an Azure subscription in which that account may add things (it asks for a card, the bot itself is free); Microsoft 365 with
  Teams; and your Brigade server at a public HTTPS address.

**How long it takes was not timed.** The upload should be a matter of minutes (an estimate from its three screens). Microsoft
says that the app is there for people "after a few hours" [15]; when measured it was there about an hour later.

## 3. Sending

- **To a person who never wrote: yes, when the app is installed for them** [26]. Otherwise the service answers 403, "Agent
  isn't installed in user's personal scope" [27]. By the directory's id a personal installation is needed, in so many
  words [26]. The same page also says that being in a team that has
  the app is enough, and another says that a bot can write to a team's members who never used it [56]. **Measured on 2026-12-28, for a person who
  had taken the app away** and was in a team that has it: refused, by both ids (section 9, point 1).
- **To someone known by email: not directly.** An address or a sign-in name cannot address a first message [26]. The
  address is first turned into an id: Microsoft's list of a team's members can be filtered by email [22]. The bot service's own
  member list may do it with no permission: one page says that a bot can read the members' names, sign-in names and addresses
  [56], and the page on the list does not show them [28]. Either way it finds only people in teams the app is in. Anybody else takes a permission for the whole directory.
- **To a channel: yes, when the app is in the team** [26]. The bot can list the team's channels; the General channel
  comes without a name, and its id is the team's [28]. It need not be called "General": whoever makes the team can choose the name (section 9).
- **Into a thread: yes.** The bot posts to the thread by the id of its first message, also long after and without being
  written to. This is **in preview** for channels and for chats with the bot. In a channel, an answer to the conversation a
  message came in already lands in its thread without the new calls [29].
- **It cannot start a new group chat or make a channel** [26].
- **Which address to call.** Each message that comes in names the service's address for that conversation (`serviceUrl`),
  to be kept and used for the answer. There is a common one for a first message [26].
- **Formatting.** A small part of Markdown works by default. Since 2026-10-08 a message can ask for `extendedmarkdown`, which
  has tables, code blocks and task lists; a heading is in its example, and ordinary lists are inferred [30] [31].
- **Mentions.** A person is mentioned by their directory id or sign-in name, with their name marked in the text. A bot
  cannot mention `@everyone`. It can mention a tag, which notifies everybody who carries it [32].
- **Reactions.** A bot can put a reaction on a message and take it off again [33], from a fixed list
  [34]. No page offers a way to use a picture of one's own.

## 4. Receiving

- **In a chat with the bot: everything.** **In a channel: only what mentions the bot.** A reply to the bot's own message does
  not reach it without a mention [32].
- With `ChannelMessage.Read.Group` the bot gets **every message people write in the team's standard channels** [21]. Private
  and shared channels are left out until somebody adds the app to each [35]. Messages of other bots never come [21],
  so two bots cannot answer each other through it (inferred).
- **Proof that a request is Microsoft's.** Each carries a signed token (a JWT) in `Authorization`. The server checks the
  signature against Microsoft's published keys, the issuer, that the token is meant for this bot, its time, that the
  `serviceUrl` in it is the message's [8] [36], and that the key is endorsed for Teams [36]. The page for programs without the
  SDK leaves the last one out [8]; the other says that leaving out any check opens the bot to attack. The keys are fetched again at least once a day [36]. There is no shared
  signing secret as Slack has.
- **Who wrote.** The message carries the person's directory id (`from.aadObjectId`) [27] [37]. **Inferred:** it is Microsoft's
  word once the token is checked, as Slack's user id is; the display name is text the person or their organization chose.
- **From which organization is harder.** The id of the organization in the message (`channelData.tenant.id`) is the
  **conversation's**: in a shared channel the host's, and not always the writer's [35]. So it does not tell an outsider there.
  The server has to look the writer up. Microsoft Graph's list of a channel's members gives each one's organization, with
  `ChannelMember.Read.Group` [59], and [35] tells apps to compare it with the host's. That the bot service's own list, which
  needs no permission, tells it as well was inferred. It does (section 9): each member in it has a `tenantId`. For a shared channel it is refused.
- **Which kind of channel** (read on 2026-12-28). **The message is not enough.** Its `channelData.channel.type` is described as
  `standard`, `shared` or `private` [60] [61], but no example of a message on the pages read shows it, and a maintainer of
  Microsoft's SDK reports a message from a shared channel that says `untyped` [62]. **One call does tell:** Microsoft Graph's
  "Get channel" gives `membershipType` [63], which is set when the channel is made and cannot be changed [64], so one answer for
  each channel can be kept. It takes `ChannelSettings.Read.Group` [63], agreed to with the team's other permissions; it also
  shows the names, descriptions and settings of the team's channels. `shared` comes as `unknownFutureValue` unless the request asks
  for it with a `Prefer` header [64], so the server should let through `standard` and `private` and drop everything else, a failed
  call included. **Against it:** [35] advises apps not to build on the values of `membershipType`. In our own tries the messages did say
  `private` and `shared` (section 9).
- **A private channel lets nobody in from outside the team.** Its members are people of the team, guests included [65]. A guest cannot
  be in a shared channel [66]. No kind can be turned into another: a private one into none [65], a shared one not into a standard one [66].
- **How long the server has: 25 seconds** [8] [38]. Slack gives three.
- **A message can come twice, and can be lost.** "The sender of an activity can retry a delivery that failed", and the
  activity's `id` shows a duplicate [38]. No page says how often or after how long. Slack's documented retries, on which
  the gateway leans when it answers with an error, have no counterpart one can count on.
- **Commands.** A package can declare commands that appear in Teams' `/` menu in channels, group chats and meetings [39].
  Choosing one puts its name into the message, the person adds the rest, and only the bot sees it. The bot can answer so
  that only that person sees it. The package has to say that the bot takes such messages, and the menu opens from an empty
  message field [39] [40]. Such messages disappear after 24 hours and take no reply and no reaction [40].
- **Receiving without a public address.** Since 2026-11-13 a bot can open the connection itself ("socket mode"). It is a
  public preview for newly made bots, and Microsoft says to use it only to develop and test [31]. It needs a connection in
  each of three regions, and what fails on a connection is not sent again on another [38]. The connection's
  protocol is documented for programs without the SDK [8]; it is SignalR's, not a plain WebSocket's.

## 5. Cost and limits

- **Cost.** A registration managed by Teams needs no Azure subscription [2], so there is nothing for Azure to bill
  (inferred). For one in Azure the price page counts Teams among the "standard channels", with unlimited messages on the
  free plan and the paid one [41]. That page has no date and still names products that have ended.
- **Licences.** The people need Teams, which common Microsoft 365 plans have [16]. No page read asks for more for a bot.
- **Rate.** For one bot in one conversation: 7 messages in a second, 8 in two, 60 in thirty, 1,800 in an hour. For one
  organization: 50 requests in a second. Over it the answer is 429, with the time to wait. Microsoft may change these [42].
- **Reactions:** two in a second over all conversations [33].
- **Size.** About 100 KB for a message, counted as UTF-16; Microsoft advises to stay under 80 KB [30]. A Brigade message is
  at most 16 KiB, so it fits (inferred).

## 6. Who can read what

- **The organization's compliance admins** can find what is written in Teams. Chats are copied to the mailboxes of the
  people in them, channel messages to the team's [43]; retention rules can keep them after they are deleted [44], and there is
  an API that exports them, bots' messages included [45].
- **Chats between a person and a bot** are named for cards: what an app posts as a card in a one-to-one chat is kept and can be
  searched [43]. For a bot's plain messages it is **inferred**: the pages speak of one-to-one chats in general, and the export page has
  a filter for bots' messages.
- **Messages only one person sees are not secret from the organization**: they can be exported after they have
  disappeared [45].
- **Microsoft** carries and stores all of it, as Slack does (inferred from the above).
- **What the bot can read** is what is sent to it, plus what the team's owner agreed to. With `ChannelMessage.Read.Group`
  it can also read those channels through Microsoft's API [21]. The code can drop the rest unread, as the Slack gateway
  does; the permission is still the wider one, and wider than Slack's: every standard channel of the team, not only those
  the bot was invited to.
- **People from outside.** Guests can mention the bot in a channel. People of other organizations can use it in group chats
  [46], and shared channels can hold them too [35]. A Slack workspace's guests can already reach the bot, so this is no new
  kind of risk, but a wider circle.
- **How the app is installed decides about guests.** One installed ahead for everyone reaches guests too [46]. One made available
  to chosen people or groups does not, even when a guest is among them [57].

## 7. Other ways than a bot

| Way | What it can do | Why it is no gateway |
| --- | --- | --- |
| A workflow's webhook [9] [47] | posts what is sent to its address into a channel or chat; no premium licence [48]. The address is open to whoever has it, or only to people of the organization, who then send a token [47] | one way only; it posts under the Workflows bot's name [10]; it belongs to a person and can be left without an owner when they go [9] |
| An outgoing webhook [49] | sends the text of a mention to an address and shows the answer | one team at a time, set up by hand, public channels only; it cannot write later |
| Microsoft Graph alone [50] | sends as a signed-in person | a program cannot send as itself, except to import old messages |
| Notifications in the activity feed [51] | tells a person that something happened | not a conversation |

**A bot is the only one that carries a conversation both ways.** A workflow's webhook does fit one thing: the server's own
notices (a failed copy, a server that is down), which today go to an incoming webhook of the Slack app. Both are inferred from
the table.

## 8. Parity with the Slack gateway

What the Slack gateway does was read in this repository: `server/crates/brigade-gateway/src/slack.rs`,
`providers/slack.rs` and `notes/slack.rs` beside it, `server/crates/brigade-server/src/gateway/`,
[Open the gateways](../project-owner/server/gateways.md) and
[Write to people on email or Slack](../team-member/use/people-on-email-and-slack.md).

| What the Slack gateway does | On Teams | How, or why not |
| --- | --- | --- |
| **From a person** | | |
| Carries a direct message to the bot | same | once the app is installed for them [32] |
| Carries a mention in a channel | same | the bot's own mention stands in the text as markup and has to be taken out [32] |
| Carries a thread reply that mentions nobody, and drops every other message unread | same, with a permission | `ChannelMessage.Read.Group`, agreed to in each team [21] |
| `/brigade sessions`, `send`, `help` | another way | entries in the `/` menu of channels and group chats, one for each command [39]; in a chat with the bot, the same words as plain text |
| Answers a command, or a mistake in a channel, to that person alone | same | gone after 24 hours, and no reply to it [40] |
| Says where it went: which session got the message, whose it is, and that this does not mean it was read | same | text of ours (inferred) |
| Answers a message that names no session with how to name one and the list of sessions, and says when a team's gateway is not connected | same | text of ours (inferred) |
| `sessions` as a plain message; `to:` and `summary:` lines; a session by its name | same | it is text, and the rules are ours (inferred) |
| Knows for certain who wrote | same | the directory id, under Microsoft's signature [36] [37]; their organization has to be looked up ([section 4](#4-receiving)) |
| Finds the session again by the thread | same | the thread's id is in each message; preview [29] |
| Leaves out edits, deletions and other bots' messages | same | edits and deletions come as kinds of their own [37]; other bots' never come [21] |
| Puts its reaction on what it sent on | same | [33] |
| Uses the Brigade mark for it | **cannot be had** | a fixed list [34]; the plan takes its right arrow, `27a1_blackrightwardsarrow` |
| Puts a link to the message into what the session gets | partly | a link can be built for a channel; for a chat with the bot the documented form does not take the id that comes with it [52]. The new thread fields bring another id [29], to be tried |
| Gives the session a header with the name marked as unverified, and a block with the channel, the time and the thread | same | the message has them [37] |
| Cuts a text that is too long for a Brigade message, and says so | same | ours (inferred) |
| **From a session** | | |
| Writes to a person who never wrote | another way | the app has to be installed for them first [26] |
| `to: @name` | another way | Teams has no handles, and two people can have one display name (inferred); the bot looks in the member lists of its teams [28] |
| `to:` an email address | another way | looked up in the bot's teams [22] [56]; not beyond them |
| `to: #channel` | another way | a name is one channel only within one team, so `#channel` may need the team's name (inferred); the first channel has no name in the list [28], and Microsoft Graph says it (section 9) |
| `to:` an id | same | ids of another form [26] |
| Joins a public channel by itself to post there | **cannot be had** | a person adds the app to the team, which opens all its standard channels [35]. The server can do it only with a permission for the whole organization, an `…AndConsent…` one when the package asks for a team's permissions [53] |
| Posts in a private channel it was invited to | probably, to be tried | once the app is added to that channel [31] [35]; one page says no, [section 9](#9-what-stays-unsure) |
| Answers in the person's thread | same | the new calls are a preview [29] |
| Answers a command in the channel, seen by all, with a mention of the person, because a command has no thread | to be chosen | a private message takes no reply [40], so the answer is a new private message or a post for all |
| Turns `@handle` in the text into a mention | another way | by looked-up id [32] |
| Never passes `@here`, `@channel`, `@everyone` | same | bots cannot mention everyone; a tag they can, so the gateway has to hold that back [32] |
| Session's name and label above the text; decisions and digests as lists | same | Markdown, `extendedmarkdown` for more [30] |
| Escapes a session's text, so that it cannot pass for the gateway's own; shows no link previews | another way | Teams reads other markup [30], so the rules are written anew (inferred) |
| Ends a post with how to answer, in other words where the bot cannot hear threads | same | text of ours (inferred) |
| Keeps a post that was refused for the rate, and tries it at the next turn | same | 429 with the time to wait [42] |
| Tells the session when a message could not be delivered | same | the service answers with codes; which to try again is listed [27] |
| **The gateway itself** | | |
| One app for several Brigade teams on a server | same | as on Slack: the gateway sorts them (inferred) |
| Checks every request, and a request that comes twice | another way | a signed token for the secret [36]; the activity's `id` for the event's [38] |
| Relies on Slack to deliver again after an error | **cannot be had** | not promised [38]; the server has to keep what it has taken in before it answers (inferred) |
| Needs a public HTTPS address | same | socket mode would end that, and is a preview [38] |
| Carries no files | same | our choice, not a limit of Teams |
| One manifest pasted by hand | another way, less by hand | [section 2](#2-what-an-organizations-admin-does) |
| The server's notices through the same app | another way | the bot posts them, or a workflow's webhook does [48] |

**Beyond parity.** The bot could show decisions with buttons to press (Adaptive Cards; inferred), and has 25 seconds
instead of 3 [38].

## 9. What stays unsure

**Contradictions between Microsoft's own pages:**

1. **Writing first to someone who only shares a team with the bot** (tried on 2026-12-28 for one who had taken the app away: refused; for one who never had it: not tried). [26] says in one
   sentence that this is enough, and [56] that a bot can write to such people. [27] and another sentence of [26] want a personal
   installation, the second for the directory's id.
2. **Private and shared channels** (tried on 2026-12-28: a bot posts and hears in a private one; Teams adds it to a shared one as well, and sends it that one's messages). [31] says that private channels are generally
   supported since 2026-07-07, and [35] that both kinds are, for a package that declares it; Microsoft's tool declares it in new
   ones [5]. [32] says that bots cannot post in private channels, and [54] that shared channels do not support bots.
3. **Who may agree to a team's permissions.** [19] says in one place that only admins and the team's owners can, and in a
   table that a member can too. [21] says the owner.
4. **Which Azure setting to choose.** [6] recommends a managed identity or "Single Tenant"; [2] says never the first for new work.
5. **What the sender's id is.** [55] says `from.id` is the directory id. The examples in [37] show another id there and the
   directory's in `aadObjectId`.
6. **Checking a request.** [36] wants the signing key's endorsement for the channel checked. [8] does not mention it.
7. **Posting as the program.** [19] lists `ChannelMessage.Send.Group` for programs. [50] does not know it.
8. **Workflows and private channels.** [9] says that they can post there, [47] that they cannot.
9. **Every message of a private channel** (tried on 2026-12-28: the bot gets them, those that do not name it too, once the app was added to the channel). [19] says that the permissions for channels reach a
   private channel once the app is added to it. In [67], of March 2026 and so before the support of [31], a developer gets only the
   messages that mention the bot, and an answer by Microsoft's support staff says that no such permission gives the rest.
10. **Who can agree to a permission for the whole organization.** [24] says only a Global Administrator. [56] names two more roles.
11. **A registration for one organization.** [5] offers it, and its own check lists the one for many as the correct setting.
12. **Whether a program alone can publish to the organization's catalogue: not settled.** [17] says that no permission for programs
    is supported. [76] can be read otherwise: a program may run every command of Teams PowerShell but a few, with
    `AppCatalog.ReadWrite.All` and a directory role, and `New-TeamsApp`, which uploads to the catalogue [81], is not among the few. In
    [77], of 2022, a program was refused. **Measured on 2026-12-28:** a program that called Microsoft Graph as itself was answered with
    403, "User not authorized to perform this operation", once with the permission alone and once with the role Teams Administrator as well.
    The second try came 77 seconds after the role was given, and whether Teams needs longer to see a new role is not known.
    `New-TeamsApp` was never run. Until one of the two is tried, a setup should count on a person's upload.

**Looked for and not found:**

- How often a failed delivery is tried again, and which answers bring that about.
- A mark in a message that says the writer is a guest, or of another organization.
- A bot's plain messages in one-to-one chats, named in the pages on retention and eDiscovery.
- How long the secret that `teams app create` makes is valid. The tool's check reports when it ends [5].
- What becomes of a registration managed by Teams when the account that made it is deleted.
- A date on the price page.

**Not read:** Microsoft's contracts and its privacy terms; the government and China clouds, which differ; the source of
Microsoft's SDKs, but for the files that describe the channel in a message and those of the Teams tool and the Agents Toolkit that
sign in, make a bot and publish it; anything behind a sign-in. Articles by others were not used as a source.

**What our own tries showed.** On 2026-12-28, in AppShapes' own directory, with the build of work item 686 on a test server, a
made-up team and a made-up person, in Teams on the web. The app was in the catalogue with the scope `personal` alone:

- **A message arrives**, one of 15,000 characters to its end, with accents, other scripts and emoji. HTML written as references
  is shown as it stands, and so is Markdown.
- **A bare link is cut.** Teams makes a link of a bare address and ends it at the first reference to a character, and at the
  first `&` also where that is written `&amp;`. Written as `<a href="…">…</a>`, with references in both places, it is whole.
- **In the chat, a person's address needs no permission.** The member's call answers with the directory id, the name, the
  address, the sign-in name, the directory's id and `userRole` (`user` for a member of the directory; no guest was looked at). It takes the
  directory's id of the person as well as Teams' own.
- **Somebody who is not in the chat** is answered with 404, `MemberNotFoundInConversation`.
- **When a person adds the app,** two requests come within a second, without a name in them, and the app was there for them
  under "Built for your org" about an hour after the upload, with no setting made. **The bot's `from.id` is Teams' own id**, and the directory's is in `aadObjectId`
  (point 5). A bot for one directory works (point 11), and the keys carry the endorsement for Teams (point 6).
- **The bot can ask for the chat by the directory's id** while the person has the app, and gets the one there is. Without the
  app it is refused with 403, "Bot is not installed in user's personal scope".
- **Taking the app away is told once.** A request came at once. With the server stopped at that moment, none came in the
  three minutes after it was back.
- **A post after that is refused with `ConversationBlockedByUser`,** the words for a person who blocked the bot; the member's call goes on
  answering 200. Only asking for the chat tells the two apart: it works for a person who blocked the bot.
- **Added again,** the person has the same chat, with what was in it.

**Read for work item 687 and tried on 2026-12-28,** in our own directory, in Teams on the web:

- **The chat with a bot has threads** (a preview). A request of one carries `channelData.chat.id`, which can differ from `conversation.id`, and `channelData.replyChain.id`, the
  thread's first message; for a message in no thread that is its own id. A post into a thread is
  `POST {serviceUrl}/v3/conversations/{channelData.chat.id}/replyChains/{first message}`, and starts the thread where there is none. It is refused with 400 `BadArgument` where the
  chat has no threads, and with 404 `ActivityNotFoundInConversation` when the first message is gone (neither refusal was seen). **A person could not start one:** Teams said "Threads in this chat are visible to
  you, but you won't be able to start a new thread at this time". In one that the bot had started, the person could write, and the request had the thread's first message.
- **"Reply with quote"** is on every message. The request has an entity `quotedReply` with the quoted message's id in `messageId`, and `text` begins with `<quoted messageId="…"/>` and a line break.
  No page says whether a phone sends the same. Some clients are reported to send only an older form: a block in the message's `text/html` attachment, `<blockquote itemtype="http://schema.skype.com/Reply" itemid="…">`,
  with the quoted message's id in `itemid`, no entity, and the plain words in `text` ([openclaw 101856](https://github.com/openclaw/openclaw/pull/101856), [daimon 907](https://github.com/pymc-labs/daimon/pull/907); not seen by us). The writer's client makes that block and nobody
  checks it. On a phone the act is called "Reply with quote" too ([Microsoft's screen-reader guide](https://support.microsoft.com/en-us/accessibility/teams/use-a-screen-reader-to-chat-in-microsoft-teams)).
- **Shift+Enter** comes as a line break in `text`.
- **A reaction** is `PUT …/activities/{id}/reactions/{reaction}`, twice a second over all chats at most. It is in the source of Microsoft's kit, and not on its pages. The right arrow (`27a1_blackrightwardsarrow`) shows. Without `Content-Length: 0`
  two of nine were refused with 411.
- **A thread that the bot starts is drawn late in a page that is open:** "1 reply" showed under the message only after some seconds or a reload. The person is
  told at once under "Followed threads".
- **An app that an administrator installed** says `channelData.settings.backgroundInstall: true` when it is added, and Microsoft asks bots not to greet then. This was read alone, and so was that a guest's `userRole` is `guest`.

**Read for work item 688 on 2026-12-28,** in Microsoft's pages and in its open-source kit (`microsoft/teams.ts`, `packages/api/src/clients`), and used in the tries below:

- **A channel.** A new thread is `POST {serviceUrl}/v3/conversations/{channel}/activities`, an answer in one `POST …/conversations/{channel}/replyChains/{first message}`. With
  `?isTargetedActivity=true` on either and `recipient: {id}` in the body, one person alone sees the post; it lives for 24 hours and takes no answer and no reaction.
- **A Teams team.** `GET {serviceUrl}/v3/teams/{team}` gives its name and its id in the directory (`aadGroupId`), and `…/conversations` its channels; the first one has no name there, and its id is the team's.
  Its members are at `GET {serviceUrl}/v3/conversations/{team or channel}/pagedMembers`, 500 at a time with a `continuationToken`.
- **What a message in a channel says.** `conversation.id` is the channel with `;messageid=` and the thread's first message. A mention is an entity with the id of whom it names, and its text stands in the message
  as `<at>…</at>`; a mention that a bot writes has to have the same text in both places.
- **What becomes of a team** comes as `conversationUpdate`: the bot among `membersAdded` or `membersRemoved`, or `channelData.eventType` with a word such as `channelCreated`, `channelRenamed`, `channelDeleted`,
  `teamRenamed` or `teamDeleted`. An app added to a private channel comes as `channelMemberAdded`.

**Tried for work item 688 on 2026-12-28,** in our own directory, in Teams on the web, with the app's file 1.1.0, two made-up Teams teams and one made-up person who owns them:

- **Adding the app to a team.** Somebody who does not have the app presses "Add", which adds it for themselves first, and then chooses a channel. Somebody who has it chooses the channel at once ("Or choose a place to use the app").
  Two requests come, `installationUpdate` and `conversationUpdate` with `teamMemberAdded`, both with the team's name and its `aadGroupId`.
- **A private or a shared channel takes the app by a mention.** Once the team has it, Teams offers the bot after an `@` there and then asks "Do you want to add this app to the channel?"; for a shared one it adds "which may have members outside your organization or team".
  The word of it is `channelMemberAdded`, with the channel's name and `type`. In a new channel the bot was not offered in the first seconds. In a team without the app it is not offered at all.
- **What Teams did not say.** Making a private or a shared channel brought no request. Making a standard one brought `channelCreated`.
- **The first channel's name.** The form for a new team asks for it. The list of channels leaves it out for that one, whatever it is, and Microsoft Graph's "Get channel" has it.
  The list does say that it is a `standard` one. Asked for a shared channel's id as if it were a team, the same list comes back empty, and the team itself with 404.
- **A channel's kind.** Graph's `membershipType` was `standard`, `private`, and for a shared channel `unknownFutureValue`, or `shared` with the header `Prefer: include-unknown-enum-members`. The bot service's list had the same words in `type`, for private and shared channels
  too once the app was in them. Messages said `channelData.channel.type`, `private` or `shared`, and for the shared one `isSharedWithHostTeam: true`. A shared channel that is not shared with its own team, for which `untyped` is reported, was not tried.
- **An answer in a thread without a mention arrives,** in a standard and in a private channel, in the layout with threads and in the older one with posts.
- **The members.** Without a permission of its own the list of a team or a private channel has each person's directory id, name, address, sign-in name, `tenantId` and `userRole`; `totalCount` counts more than are listed. For a shared channel it is refused with 403: `GetConversationMembersInChannel` is missing.
  One member alone is answered in all three kinds, by the directory's id as well as by Teams' own.
- **A private answer** says "Only you can see this message". Somebody else in the channel saw neither it nor a count of replies. After a mention that had first added the app to the channel, one of two such answers was never shown to the person,
  though Microsoft had taken it; asked again, the bot was seen to answer.
- **Writing first after the app was taken away.** By the id that a team's list has for the person, Microsoft gives a chat, and refuses the message in it with 403, `ConversationBlockedByUser`. By the directory's id it refuses the chat.

**Tried for work item 689 on 2026-12-29,** in the same two teams, on the web, with the same file 1.1.0, which has `supportsTargetedMessages` and a list of commands with the trigger `slash` for channels:

- **The commands stand in Teams' own list** after a `/` in an empty message, in a channel of either layout and in a thread, each with the bot's name and picture. Beside them Teams puts `/brigade`, "Chat with the bot or agent directly". A page
  that had been open for a while listed none of the three until it was reloaded; why was not looked into.
- **A chosen command** stands in the box as `/Brigade sessions` and goes out with a second Enter. The person's message and the answer both say "Only you can see this message", and the answer has the person's words above it, which is what `targetedMessageInfo` is for. In a thread both stand in the thread.
- **The person can change the words before they send them,** so any text can come this way.
- **`/sessions` typed and sent before Teams had shown its list** went out as an ordinary message that everybody sees. Once the list had been loaded, Enter chose the command, however fast it was typed, and so it did for a pasted `/sessions`.

**Open after them:** whether somebody who never had the app and only shares a team can be written to; a shared channel with somebody of another organization in it; a guest; an administrator who adds the app for somebody else; all of it on a phone; the secret's end date.

## 10. Decisions for the owner

Each is one question, with the answer this digest leans to. **Three were ruled on 2026-12-27**, on work item 681, and one on
2026-12-28, on 686; they are marked, and five are left. The plan (work item 681) goes the way this digest leans on 1, 4, 7 and 8; that is the plan's choice and no ruling.

1. **Does each organization make its own registration?** Leaning yes: each has its own server, and no secret is shared.
2. **Which account makes ours, as only that account can manage it?** Leaning to one that does not belong to a single person;
   or to Azure from the start, which needs a subscription. **Ruled for our own: in Azure, by commands** (decision `686 f5fad102`).
3. **May the bot ask to read all messages in the channels of a team it is added to?** Without it people must mention the bot
   in every reply. It is wider than on Slack, where the bot reads the channels it is in: here it is every standard channel of
   the team. **Ruled: yes** (decision `681 62718bde`). The server drops all but answers to a session, and whoever adds
   the bot to a team is told. It may check whether a message's whole text is `/sessions` or `/help`, which it answers to the writer alone (decision `689 2478889b`; until then it was to drop the others unread).
4. **How does the bot come to people it writes to first?** An admin installs it for everyone or for chosen people; or
   people add it themselves; or the server may install it, which takes a Global Administrator. Leaning to the first, **for
   everyone**: making the app available to chosen people only keeps out the guests that question 5 lets in [57].
5. **May people from outside the organization write to sessions?** Slack's guests can today. **Ruled: as on Slack** (decision
   `681 b03d894d`): everybody in the organization who has the app, and a guest of a team that added it. **Since 2026-12-28 any
   guest of the organization** who can open the chat with the bot (decision `681 77739b2d`). People of another organization
   who are only in a shared channel are refused. **Ruled on 2026-12-28** (decision `681 88ba67f8`): the app asks for
   `ChannelSettings.Read.Group`, and the server serves standard and private channels and drops what comes from shared ones
   ([section 4](#4-receiving)), if the trial confirms it.
6. **Which reaction stands for "sent on"?** The plan takes Teams' right arrow (`27a1_blackrightwardsarrow` [34]), the design
   lane's choice. Slack's robot face is only what stands in there for our mark, which the owner wanted in its place (ADR 0081).
7. **Is a public HTTPS address required, as for Slack?** Leaning yes, until socket mode is no longer a preview.
8. **May we build on threads while Microsoft calls them a preview?** Leaning yes. In a channel an answer lands in
   its thread without them; a thread in a chat with the bot, and a later message into a thread, are what the new calls are for.
9. **May a trial be made in a real organization before the plan is fixed?** It needs a registration and one team with the
   app in it. **Ruled: yes** (decision `681 70976647`). It is the build's step 1, and tries the first two contradictions, which
   change what can be promised.

## Sources

Read on 2026-12-27, and 59 to 87 on 2026-12-28 (UTC). "Changed" is the date on the page itself. `P` is
`https://learn.microsoft.com/en-us/microsoftteams/platform`, `M` is `https://learn.microsoft.com/en-us/microsoftteams`, `L` is
`https://learn.microsoft.com/en-us`.

| No. | Page | Changed |
| --- | --- | --- |
| 1 | `P/agents-in-teams/registering-agent-teams-platform` | 2026-11-09 |
| 2 | `P/agents-in-teams/choose-agent-registration-type` | 2026-11-09 |
| 3 | `P/reference/teams-developer-cli/app-bot` | 2026-12-04 |
| 4 | `P/agents-in-teams/agent-tenancy` | 2026-11-26 |
| 5 | `P/reference/teams-developer-cli/app` | 2026-12-04 |
| 6 | `L/azure/bot-service/bot-service-quickstart-registration` | 2026-09-01 |
| 7 | `P/deprecated-tools-sdks` | 2026-11-25 |
| 8 | `P/agents-in-teams/connect-agent-without-sdk` | 2026-11-13 |
| 9 | `P/webhooks-and-connectors/what-are-webhooks-and-connectors` | 2026-04-07 |
| 10 | `https://devblogs.microsoft.com/microsoft365dev/retirement-of-office-365-connectors-within-microsoft-teams/` | 2026-04-14 |
| 11 | `P/reference/teams-developer-cli/login` | 2026-12-04 |
| 12 | `P/reference/teams-developer-cli/app-manifest` | 2026-12-04 |
| 13 | `P/reference/teams-developer-cli/app-rsc` | 2026-12-04 |
| 14 | `P/reference/teams-developer-cli/app-package` | 2026-12-04 |
| 15 | `M/teams-custom-app-policies-and-settings` | 2026-10-15 |
| 16 | `P/concepts/build-and-test/prepare-your-o365-tenant` | 2026-10-23 |
| 17 | `L/graph/api/teamsapp-publish` | 2026-06-19 |
| 18 | `M/submit-approve-custom-apps` | 2026-06-01 |
| 19 | `P/graph-api/rsc/resource-specific-consent` | 2026-12-08 |
| 20 | `M/preapproval-rsc-permissions` | 2026-11-30 |
| 21 | `P/agents-in-teams/enable-receive-all-chat-messages` | 2026-10-28 |
| 22 | `L/graph/api/team-list-members` | 2026-03-07 |
| 23 | `L/graph/api/userteamwork-post-installedapps` | 2025-07-23 |
| 24 | `M/manage-consent-app-permissions` | 2026-11-30 |
| 25 | `M/install-teams-apps` | 2026-12-01 |
| 26 | `P/bots/how-to/conversations/send-proactive-messages` | 2026-12-22 |
| 27 | `P/bots/build-conversational-capability` | 2026-12-18 |
| 28 | `P/bots/how-to/get-teams-context` | 2026-12-18 |
| 29 | `P/bots/how-to/conversations/agent-chat-threads` | 2026-12-12 |
| 30 | `P/bots/how-to/format-your-bot-messages` | 2026-10-09 |
| 31 | `P/developer-announcements` | 2026-12-02 |
| 32 | `P/bots/how-to/conversations/channel-and-group-conversations` | 2026-12-12 |
| 33 | `P/agents-in-teams/agent-reactions` | 2026-12-12 |
| 34 | `P/agents-in-teams/teams-reactions-reference` | 2026-07-10 |
| 35 | `P/build-apps-for-shared-private-channels` | 2026-12-03 |
| 36 | `L/azure/bot-service/rest-api/bot-framework-rest-connector-authentication` | 2026-09-01 |
| 37 | `P/bots/agent-activity-handler-reference` | 2026-12-02 |
| 38 | `P/agents-in-teams/agent-connectivity` | 2026-11-13 |
| 39 | `P/agents-in-teams/agent-slash-commands` | 2026-07-30 |
| 40 | `P/agents-in-teams/targeted-messages` | 2026-12-12 |
| 41 | `https://azure.microsoft.com/en-us/pricing/details/bot-services/` | no date |
| 42 | `P/bots/how-to/rate-limit` | 2026-12-11 |
| 43 | `L/purview/edisc-search-teams` | 2026-12-08 |
| 44 | `L/purview/retention-policies-teams` | 2026-12-08 |
| 45 | `M/export-teams-content` | 2026-12-09 |
| 46 | `M/apps-external-users` | 2026-12-09 |
| 47 | `L/connectors/teams/` | 2026-12-18 |
| 48 | `https://support.microsoft.com/en-us/workflows/send-messages-in-teams-using-incoming-webhooks` | no date |
| 49 | `P/webhooks-and-connectors/how-to/add-outgoing-webhook` | 2026-11-23 |
| 50 | `L/graph/api/chatmessage-post` | 2026-05-19 |
| 51 | `L/graph/teams-send-activityfeednotifications` | 2026-11-26 |
| 52 | `P/concepts/build-and-test/deep-link-teams` | 2026-07-13 |
| 53 | `L/graph/api/team-post-installedapps` | 2025-07-23 |
| 54 | `M/limits-specifications-teams` | 2026-12-15 |
| 55 | `P/agents-in-teams/port-slack-bolt-javascript-app` | 2026-10-28 |
| 56 | `M/app-permissions` | 2026-05-22 |
| 57 | `M/app-centric-management` | 2026-04-14 |
| 58 | `L/entra/fundamentals/users-default-permissions` | 2026-12-18 |
| 59 | `L/graph/api/channel-list-allmembers` | 2025-11-04 |
| 60 | `L/dotnet/api/microsoft.bot.schema.teams.channelinfo` | 2024-07-22 |
| 61 | `github.com/microsoft/teams.ts`, `packages/api/src/models/channel-data/channel-info.ts` | 2026-08-18 |
| 62 | `github.com/microsoft/teams.ts/issues/958`, closed "while we confirm with the API team" | 2026-10-21 |
| 63 | `L/graph/api/channel-get` | 2026-05-19 |
| 64 | `L/graph/api/resources/channel` | 2026-06-20 |
| 65 | `M/private-channels` | 2026-10-07 |
| 66 | `M/shared-channels` | 2026-02-20 |
| 67 | `L/answers/questions/5840422`, a question and its answers | 2026-03-27 |
| 68 | `L/azure/bot-service/provision-and-publish-a-bot` | 2026-09-01 |
| 69 | `L/cli/azure/bot` and `L/cli/azure/bot/msteams` | 2026-04-07 |
| 70 | `L/azure/bot-service/channel-connect-teams` | 2025-12-16 |
| 71 | `github.com/microsoft/teams-sdk`, `packages/cli/src/apps/bot-handler.ts` | not noted |
| 72 | `L/cli/azure/ad/app/permission` | 2026-07-07 |
| 73 | `L/graph/permissions-reference` | 2026-12-24 |
| 74 | `github.com/Azure/azure-cli/issues/22775`: a maintainer in 2024, a user's token in 2025 | 2026-04-01 |
| 75 | `L/entra/identity-platform/reference-error-codes`, AADSTS65002 | 2026-12-05 |
| 76 | `M/teams-powershell-application-authentication` | 2026-06-24 |
| 77 | `L/answers/questions/1020535`, a question | 2022-09-23 |
| 78 | `L/entra/identity-platform/refresh-tokens` | 2026-12-10 |
| 79 | `L/entra/fundamentals/security-defaults` | 2026-10-16 |
| 80 | `L/entra/identity/authentication/concept-mandatory-multifactor-authentication` | 2026-10-06 |
| 81 | `L/powershell/module/microsoftteams/new-teamsapp` | 2025-08-01 |
| 82 | `https://azure.microsoft.com/en-us/pricing/purchase-options/azure-account` | no date |
| 83 | `L/azure/role-based-access-control/built-in-roles` | 2026-12-22 |
| 84 | `github.com/OfficeDev/microsoft-365-agents-toolkit`, `packages/fx-core/src/client/graphClient.ts` | not noted |
| 85 | `P/toolkit/publish` | 2026-11-24 |
| 86 | `L/entra/identity/authentication/concepts-azure-multi-factor-authentication-prompts-session-lifetime` | 2026-02-13 |
| 87 | `L/cli/azure/reference-index` | 2026-12-18 |
