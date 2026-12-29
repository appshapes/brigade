# Open the gateways

The mail and Slack gateways let people without a session take part: a person's mail or Slack message becomes a
Brigade message to the session they name, and a session's message to the gateway becomes a mail or a post. The
[Microsoft Teams](#microsoft-teams) gateway does the same in a person's chat with a bot there, and in the channels of a Teams team. On a
Brigade server they are part of `brigade-server` itself, from 0.2.0: there is nothing more to install, and they
stay off until you name a configuration file. Microsoft Teams takes server 0.74.0: 0.19.0 only writes to people there, and nothing they answer reaches a session. What people and sessions do is on one page for these and for the gateways
of a Supabase project ([People on email and Slack](../../team-member/use/people-on-email-and-slack.md)). For a team that moved here
from a Supabase project, open them here first and then take them out of that project
([After the move](move-from-supabase.md#after-the-move)).

## What you need

| | |
| --- | --- |
| A public name | Slack, Microsoft and a mail provider call the server, so it must be reachable from the internet at an HTTPS name whose certificate a public authority signed: `--tls-cert` and `--tls-key` with such a certificate, or a proxy in front that holds one. The certificate a server makes for itself serves members and none of these. |
| The team's join secret | The file `team create` wrote. A gateway joins the team with it, as one more member. |
| For Slack | A Slack app in the workspace: its bot token and its signing secret. |
| For mail | A Resend account or a Postmark server: its API key, a secret for its webhook, a receiving address and a sending address. |
| For Microsoft Teams | Server 0.74.0, a directory of your own at Microsoft (Entra) with Teams, somebody who may make a bot there, and an administrator of Teams. The server itself asks Microsoft, so it must reach `login.microsoftonline.com`, `login.botframework.com`, `graph.microsoft.com` and the service that Microsoft names for your directory, under `smba.trafficmanager.net`. |

Each secret goes in a file of its own that only the server's user can read. The configuration names the files, each by its whole path, and
never holds a secret, and no secret is ever an argument.

## The configuration file

```json
{
  "slack": {
    "bot_token_file": "/etc/brigade-server/slack-bot-token",
    "signing_secret_file": "/etc/brigade-server/slack-signing-secret",
    "bot_handle": "brigade",
    "workspace": "example.slack.com",
    "teams": [{"join_secret_file": "/etc/brigade-server/ops.secret"}]
  },
  "mail": {
    "provider": "resend",
    "api_key_file": "/etc/brigade-server/resend-key",
    "webhook_secret_file": "/etc/brigade-server/resend-webhook-secret",
    "teams": [{
      "join_secret_file": "/etc/brigade-server/ops.secret",
      "inbox": "ops@in.example.com",
      "public_address": "ops@example.com",
      "from": "Ops <ops@example.com>",
      "allowed_senders": ["@example.com"]
    }]
  },
  "msteams": {
    "app_id": "<the bot's id>",
    "app_secret_file": "/etc/brigade-server/msteams-app-secret",
    "directory": "<your directory's id>",
    "teams": [{"join_secret_file": "/etc/brigade-server/ops.secret"}]
  }
}
```

Start the server with `--gateway-config <file>` beside its other options. It reads the file when it starts, so a
change takes a restart. Leave out what you do not want: each of the three stands alone. A member the server does not know is
refused, so a misspelt name never leaves a gateway half configured.

| Member | |
| --- | --- |
| `bot_handle`, `workspace` | what the roster's line under the gateway tells people: the bot's handle and the workspace's host |
| `teams` | one entry for each team the gateway serves; one Slack app, one bot in Teams or one mail account can serve several |
| `provider` | `resend` or `postmark` |
| `inbox` | the address the provider receives the team's mail at |
| `public_address` | the address people are told to write to; the same as `inbox` unless you forward one to the other |
| `from` | the From of every mail the gateway sends for the team. The gateway never answers a mail that comes from its own inbox, public address or From, so that an address which forwards to the inbox cannot make it answer itself |
| `allowed_senders` | who may write in: addresses, or `@domain` for everyone at a domain. Leave it out and anyone who knows the address can write to any session |
| `app_id`, `directory` | the bot's id and your directory's (tenant's) id, as Microsoft shows them: `00000000-0000-0000-0000-000000000000`. A request of another directory is refused |
| `bot_name` | the bot's name as people see it in Teams, for what the gateway says of it; `Brigade` when it is left out |

## Slack

1. Start the server with the Slack gateway configured. Slack checks the address when you save it, and the server
   answers that check only once the gateway is on. Until the app exists and you have its signing secret, put a
   random value in that file, `openssl rand -hex 32 > <file>`: nobody can then sign a request the server would
   take, and the server refuses a signing secret shorter than Slack's own. The bot token's file can hold any text
   until then; nothing is posted to Slack without the real one.
2. At <https://api.slack.com/apps>: Create New App, From a manifest, pick the workspace, paste the manifest below
   with your server's name in both `url` lines, Create, then Install to Workspace.
3. Copy Basic Information › Signing Secret and OAuth & Permissions › Bot User OAuth Token into the two files, and
   restart the server.

```yaml
display_information:
  name: Brigade
  description: Messages between this workspace and the team's Claude Code sessions
  background_color: "#1f2a44"
features:
  app_home:
    messages_tab_enabled: true
    messages_tab_read_only_enabled: false
  bot_user:
    display_name: Brigade
    always_online: false
  slash_commands:
    - command: /brigade
      url: https://<host>/gateway/slack
      description: Brigade sessions and messages
      usage_hint: sessions | send <session> <text> | help
      should_escape: false
oauth_config:
  scopes:
    bot:
      - app_mentions:read
      - channels:history
      - channels:join
      - channels:read
      - chat:write
      - commands
      - groups:history
      - groups:read
      - im:history
      - im:read
      - im:write
      - reactions:write
      - users:read
      - users:read.email
settings:
  event_subscriptions:
    request_url: https://<host>/gateway/slack
    bot_events:
      - app_mention
      - message.channels
      - message.groups
      - message.im
  interactivity:
    is_enabled: false
  org_deploy_enabled: false
  socket_mode_enabled: false
  token_rotation_enabled: false
```

It is the manifest of the Slack gateway of a Supabase project with the server's address in it and a capital in the
bot's name, and
[what its scopes allow](../configure/slack-gateway.md#the-scopes-said-plainly) is said there. An app that already
serves a Supabase project is moved by changing the two `url` lines in its manifest; its token and signing secret
stay the same.

People see the bot as Brigade and type `@brigade`. An app installed with another name keeps it, whatever its settings say
later. A workspace's administrator changes it on the app's page in the workspace's own Slack Marketplace: Configuration,
then Bot User, Edit, Edit bot name.

### One app for the server's notices too

A second machine can tell you in Slack that [a copy failed](keep-the-server.md#hear-when-a-copy-fails) or that
[the server stopped answering](keep-the-server.md#watch-its-certificate). It needs an address to post to, an incoming webhook, and
the app you have just made can have one. So there is one Brigade in Slack, for the messages and for the notices.

1. At <https://api.slack.com/apps>, open the app, then Incoming Webhooks, and turn on Activate Incoming Webhooks. If the
   switch still says Off, load the page again and do not press it twice. A yellow line about reinstalling the app is
   answered by step 2.
2. Click Add New Webhook to Workspace, pick the channel for the notices, and click Authorize. Slack asks for nothing but
   the channel.
3. Copy the new address under Webhook URLs for Your Workspace. On the second machine, put it on the first line of the
   file that the notice reads its address from.

Then check both. Start the notice once by hand, and its line arrives in the channel. And write `sessions` to the bot
in a direct message, not as `/brigade sessions`, which answers even when the bot can no longer post. When the list
comes, in the thread of your message, the gateway works as before; the bot's token stayed the same when we did this on
2026-12-27. When nothing comes, copy the Bot User OAuth Token into its file again and restart the server.

Each time you install the app again, Slack adds one more address for the channel you pick. The one in use goes on
working; remove the spare one with the bin in its row on the Incoming Webhooks page.

If you do not want notices, leave this out. The address is a secret: whoever has it can post to that channel, and can read
nothing. If you made a second app for the notices earlier, put the new address in place of the old one, see a notice
arrive, and delete that app.

### The bot's reaction

When the bot has sent a person's message on, it puts a reaction on it: the Brigade mark where the workspace has it as
a custom emoji named `brigade`, and Slack's robot head (`:robot_face:`) where it has not. Nothing has to be done for
the robot head. To have the mark, in Slack on a computer:

1. Open the emoji menu in the message field, then Add Emoji, then Upload Image, and take
   [`brand/slack/slack-emoji-128.png`](../../../brand/slack/slack-emoji-128.png) of this repository.
2. Name it `brigade` and save.

A workspace's owners can restrict who may add an emoji. The app needs no new scope and no reinstall, and the server no
restart: a server that found no such emoji looks for it again after ten minutes. Whatever picture has the name
`brigade` in the workspace is the one the bot uses.

## Mail

- **Resend.** Add a webhook for the event `email.received` with the address `https://<host>/gateway/mail/resend`.
  Its signing secret, which starts with `whsec_`, goes in `webhook_secret_file`, and a full-access API key in
  `api_key_file`. `inbox` is the receiving address Resend gave you.
- **Postmark.** Choose a secret, put it in `webhook_secret_file`, and set the inbound stream's webhook to
  `https://brigade:<secret>@<host>/gateway/mail/postmark`. The server token goes in `api_key_file`, and `inbox` is
  the stream's inbound address.

## Microsoft Teams

A session can write to a person, in that person's chat with the bot, or in a channel, and people can answer, see the sessions and write to one first
([what a person does](../../team-member/use/people-on-email-and-slack.md#on-microsoft-teams)). Everybody of your directory who has the app can, its guests included, and so can everybody in a channel of a Teams team that added it.
Update a server before 0.74.0 first ([Update it](keep-the-server.md#update-it)): the app's file below promises what an older one does not do.

| | Who | What |
| --- | --- | --- |
| 1 | you, once | With Node.js 22.12 or later: `npm install -g @microsoft/teams.cli`, then `teams login`, typed by you in a terminal: Microsoft's own tool opens a browser window where you sign in. Started by a session, it gives a code to type in instead, which newer directories refuse, and older ones with Microsoft's security defaults on. Take an account that outlives a person's job, because only that account can manage the bot later. |
| 2 | you, or a session of yours | Makes the bot, for your directory alone, and writes its secret to a file (below). Then fills in the app's file and packs it. |
| 3 | an administrator of Teams | In the [Teams admin center](https://admin.teams.microsoft.com), chooses Teams apps, Manage apps, Actions, Upload new app, and takes the packed file. Then opens the app there, Users and groups, and changes the list there from Installs to Availability, to see that it is available to everyone, as it is where nobody changed that. In the first minutes Microsoft shows neither: look again later. It names external users there as well: this server answers nobody who writes from another directory. Made available to chosen people only, it is kept from every guest, a chosen one too. It is there for people about an hour later. |
| 4 | each person who wants to be written to | In Teams, Apps, finds Brigade and adds it, and is greeted. An administrator can add it for them ahead: then the bot writes nothing until a session does. |
| 5 | an owner of each Teams team whose channels sessions write in | In Teams, Apps, opens Brigade, chooses a channel of the team under "Or choose a place to use the app", presses "Go", and with that agrees to its two permissions (below). Who does not have the app yet presses "Add" first, which adds it for them too. It is then in every standard channel of the team, and greets it once. A private channel needs it added there by itself: mention Brigade there, and Teams asks whether to add it. |

Step 2, in a new folder outside every repository that only you can read. When `teams app list`, which shows the apps of your own account, or Manage apps in the
Teams admin center has a Brigade already, ask whoever made it before you make a second one. The secret goes into `bot.env` alone, and a session does not print that file:

```bash
umask 077
teams app create --name Brigade --endpoint https://<host>/gateway/msteams --sign-in-audience myOrg --env bot.env --json > made.json
```

1. `bot.env` has the bot's id as `CLIENT_ID`, its secret as `CLIENT_SECRET` and your directory's id as `TENANT_ID`. Put the secret, alone, in the file that
   `app_secret_file` names (`sed -n 's/^CLIENT_SECRET=//p' bot.env > <that file>` shows it to nobody), and the two ids in the configuration, as `app_id` and `directory`. Restart the server.
   When the command broke off before it wrote the file, the app may be there all the same, without its bot, and its secret is lost. So it was when we tried it, on a "503" of Microsoft's. The tool cannot
   finish such an app, though `teams app doctor` may call its bot registered. Look in `teams app list`. Delete the app that this try left in the [Developer Portal](https://dev.teams.microsoft.com/apps), and its registration in the Entra admin center under
   App registrations, and run the command again. Do not go by the name alone: the registration that people [sign in](sign-in.md#microsoft) to the board with may be called Brigade too, and without it nobody signs in with Microsoft. Its Application (client) ID is the `client_id` in the sign-in's file: leave that one.
2. Copy [`server/msteams/`](../../../server/msteams/manifest.json) of this repository, the manifest and its two pictures. In the
   manifest fill in the app's id once, which is `teamsAppId` in `made.json`, and the bot's id in two places. The `installLink` in `made.json` leads to an app of the tool's own making: give it to nobody.
3. Pack the three files, and not the folder: `zip brigade.zip manifest.json color.png outline.png`.
4. Remove `bot.env` and `made.json`, and put the day on which the secret ends on the team's board (below).

An app uploaded for a server before 0.74.0 goes on working, and people can answer in it. What it lacks is channels, the commands `/sessions` and `/help` in them, and a
description that says that people answer: the manifest of version 1.2.0 has all three. To upload it, take the same two ids.

**What a Teams team agrees to in row 5.** With `ChannelMessage.Read.Group` Microsoft sends the bot every message of the team's standard channels, and not only those that name it, so that
an answer in a thread needs no mention. The server answers `/sessions` and `/help`, drops the others and keeps nothing of them. With `ChannelSettings.Read.Group` it reads what kind a channel is: standard and private ones are
served, and shared ones, where people of other organizations can be, are not. What that means for who can read what is in
[docs/security.md, section 14](../../security.md#14-the-mail-and-slack-gateways).

**The other way for rows 1 and 2, by commands in Azure.** It needs an Azure subscription, and somebody who is `Owner` or `Contributor` of it and may
register apps in the directory. After one `az login` a session of yours can do all of it, and whoever has that role later can manage the bot. The tier `F0` is free for Teams:

```bash
umask 077
az provider register -n Microsoft.BotService --wait
az group create -n brigade-teams -l eastus
app=$(az ad app create --display-name 'Brigade Teams bot' --sign-in-audience AzureADMyOrg --query appId -o tsv)
az ad sp create --id "$app"
az ad app credential reset --id "$app" --end-date <a day within two years> --query password -o tsv > app-secret
az bot create -g brigade-teams -n <a name of your own> --display-name Brigade --app-type SingleTenant --appid "$app" \
  --tenant-id "$(az account show --query tenantId -o tsv)" --endpoint https://<host>/gateway/msteams --sku F0
az bot msteams create -g brigade-teams -n <the same name>
```

`$app` is the bot's id, and goes into the configuration as `app_id`; `directory` is what `az account show --query tenantId -o tsv` prints. Run it in a folder that only the server's user can read: `app-secret` is
the file for `app_secret_file` as it is. Then go on with the points 2 and 3 above, and with the board's entry. The app's own id in the manifest is any new one, `uuidgen | tr A-Z a-z`. A new secret is
`az ad app credential reset` again, into the same file: it ends the old one at once. Row 3 stays a person's: Microsoft
refused the upload to a program of ours, once with the catalogue's permission and once with the role Teams Administrator beside it, given a minute
before. Whether it takes it from a program that has had the role for longer was not tried.

A session writes to the person as it does to one on Slack, with the gateway `teams-gateway` in place of Slack's: the
body's first line is `to: <their email address>`, or `to: <their id in your directory>`. Only somebody who has added
the app can be written to: Microsoft refuses anything else, and the session is told. To a channel the line is `to: #<channel>`, or `to: #<Teams team>/<channel>` where two teams have one of that
name. While Microsoft does not say whose an
address is, the message waits, for at most 15 minutes; then the session is told that too.

**When a step does not go as this page says,** tell us in an [issue](https://github.com/appshapes/brigade/issues), so that the page is mended: the row or point, what the page says and what came instead, word for word, the day, what `teams --version` or
`az version` prints, and the server's version. Issues are public. Leave out every secret, id, address and name of yours; a session shows its user the text first, and opens the issue on their yes.

**When the server's log says on the first day that Microsoft does not take the bot's id and secret,** look for the bot's service principal before you make a new secret. Without one the bot gets no token. Microsoft's tool made it
when we tried version 3.1.0 on 2026-12-29, and an earlier page of Microsoft's said that it is left out for a bot of one directory. In the [Entra admin center](https://entra.microsoft.com), open App registrations, All applications, Brigade, Overview. Where it offers to create a
service principal, under "Managed application in local directory", do that.

**The secret ends** two years after Microsoft's tool made it, and the gateway stops with it. `teams app doctor <the app's id>` names the day. Whoever sets the gateway up puts it on the team's board, where the team has one:

```bash
brigade work-item add --tag gateway <<'EOF'
Make a new secret for the Microsoft Teams bot before <the day>
EOF
```

For a new one, `umask 077; teams app auth secret create <the app's id> --env new.env`. Put it, alone, in the file that `app_secret_file` names, as above, and remove `new.env`. The server reads it by itself, and needs no
restart. The old one goes on working until its own day, and until then `doctor` names that day. So a secret that got out has to be deleted by hand, in the Entra admin center under Certificates & secrets. When Microsoft does not take the secret, the server's log says so and the messages wait.

**Going back to an earlier server.** What the gateway keeps is in a file of its own, `gateway/msteams.json`.

- **To 0.18.0 or before:** take `msteams` out of the configuration first, because that server refuses a member it does not know, and
  does not start. It leaves the file as it is, so all of it is there again after the next update.
- **To 0.19.0:** the configuration stays. Sessions can write to people there; people cannot answer, and channels are not served. 0.19.0 keeps
  the people and forgets the Teams teams. After the next update, mention Brigade once in a channel of each Teams team. The team is then known again, and the next session's message there says once more what Brigade is.

**Turning it off for a while.** Take `msteams` out of the configuration and restart the server. What the gateway keeps of people stays for 30 days, and the server's log says until which day. Turned on again before that, it goes on as it was. After it, the
server has removed the names, addresses and chats of everybody who had the app, and what it knew of Teams teams, because nobody told it meanwhile who took the app away. When you turn the gateway on after that, each person adds the app again, and each Teams team too
(rows 4 and 5); until then a session that writes to them is told that it did not reach them. Nothing else of anybody changes: not the board, not their messages in Brigade, and not what the Slack or the mail gateway has of the same person. The gateway stays the member of your team that it was.

**Taking it out for good.** Note the bot's id, `app_id` in the configuration. Take `msteams` out of the configuration, restart the server, and remove the file that `app_secret_file` named. The server removes what the gateway kept of people after 30 days, from 0.74.0 on. To have it gone at once, stop the server and remove `gateway/msteams.json` in the data directory
yourself: the gateway then no longer knows which member it was. The team has that member until its owner [revokes it](../../team-admin/members/revoke-a-member.md), and a gateway that ever comes back joins as a new one. The copies made of the directory have it until they are gone. At Microsoft each of these is deleted by itself, and none takes the others with it:

1. In the Teams admin center, Manage apps, the app Brigade: Actions, Delete.
2. For a bot made with Microsoft's tool, in the [Developer Portal](https://dev.teams.microsoft.com): the app under Apps, and the bot under Tools, Bot management. For one made in Azure, the resource group `brigade-teams`, when nothing else is in it.
3. In the Entra admin center, App registrations, All applications: the registration whose Application (client) ID is the bot's id you noted. Do not go by the name: the one that people sign in to the board with may have the same. A deleted one can be
   restored there for 30 days.

## Check it worked

The server says when each gateway has joined its team. `brigade sessions` in a checkout of the team then lists
`slack-gateway`, `mail-gateway` and `teams-gateway`, each with a line that says how to write to it. A direct message `sessions` to
the bot is answered with the roster, and so is a mail whose only text is `sessions`.

From 0.12.0 people can also write to a session by its name, on Slack and by mail; there is nothing to set
([What a person does](../../team-member/use/people-on-email-and-slack.md#what-a-person-does)).

On Microsoft Teams, row 4 for one person comes first. Then they write `sessions` to the bot, and a session writes to them by their address. The upload needs no "sideloading", whatever `teams status` says of it. When no answer comes, read the
server's log: it says when Microsoft does not take the secret, when Microsoft cannot be reached and why a request was turned away.

## After the join secret is rotated

A gateway is a member that joined with the secret in `join_secret_file`. When the team's owner rotates the secret
and then evicts everyone who joined with the old one (`brigade team revoke-member --max-version`,
[Rotate a leaked secret](../../team-admin/members/rotate-the-secret.md)), the gateways are evicted with them.

1. The owner sends you the new secret file, as they send it to every member they keep.
2. Replace the file `join_secret_file` names, with the same owner and mode.
3. The gateway joins again with it by itself, within about a minute, as the member it was, and the server says
   so. No restart is needed.

Until then the gateway carries nothing for that team. A mail to the team is not lost: the server answers the
provider's delivery with an error, and the provider delivers it again later. On Slack the server's other teams
are served as before, and someone who writes to a session of that team is told that one team's sessions cannot
be reached. A rotation alone, with no eviction, changes nothing for a gateway.

A team's owner can also put a gateway out by itself. Revoked, it joins again within a minute with the secret its
file holds. Banned, it stays out until the owner lifts the ban: that is how a team says it wants no gateway.

## After a team is removed

`--remove-team` ([Remove a team](name-the-owner.md#remove-a-team), from 0.9.0) reads no gateway file and leaves
what the gateways keep for themselves, in `gateway/` of the data directory, as it is. What you do with the
configuration depends on whose entries it holds.

**The entries are your team's, and the team you removed was a stranger's.** That is the case the command is for:
someone took your team's reference in under a secret of their own, and the file names your team's join secret
file. The gateways were never members of the stranger's team, so nothing of theirs is removed. Leave the entries
as they are.

- While no team of that reference opens to their secret, before the removal and after it, the server says one
  line for each gateway, which names the team by its reference:

  ```
  the slack gateway of team 6f0f2b41-… could not finish a turn: unauthorized: join secret rejected
  the mail gateway of team 6f0f2b41-… could not finish a turn: unauthorized: join secret rejected
  ```
- They join by themselves once your team is there: at the start, where you took the team in with
  `--import-team` before it, and within a minute of the Team Admin's take-in on a server that runs. The server
  then says `the slack gateway joined team <name>` and `the slack gateway of team <name> registered its
  session`, and the same of the mail gateway. A gateway never becomes the team's owner, however early it joins:
  the Team Admin's take-in still owns the team.

**The gateways were members of the team you removed, and no team of that reference is coming back**: a team of
your own that is no longer wanted. Their memberships and their sessions went with the team.

1. Before the start, take the team's entry out of `teams` under `slack` and under `mail` in the configuration
   file. A gateway that serves no other team is taken out whole, by leaving `slack` or `mail` out: the server
   refuses a gateway that names no team.
2. Change the Slack app's two request URLs and the mail provider's webhook yourself, at Slack and at the
   provider. Leaving an entry out of the file changes nothing there: they go on calling the server until you do.
3. If you leave the entries in, the server starts and serves everything else. It says for each gateway, by the
   name the team had:

   ```
   the slack gateway of team ops could not finish a turn: unauthorized: not an active member of this team
   the slack gateway of team ops could not join its team again: unauthorized: join secret rejected
   ```

   Nothing is carried for that team. A mail to its inbox is answered with an error (502), and so is a Slack
   request where it was the Slack gateway's only team (500, `the gateway could not carry the request; it can be
   delivered again`). Where the gateways serve another team as well, that team is served as before, and someone
   on Slack who asks for the sessions, or writes to one of the removed team's, is told that one team's gateway
   is not connected at the moment, so its sessions cannot be reached.
4. Entries you left in bring the gateways back if a team of that reference is on the server at a later start,
   such as one you took in with `--import-team`: each joins it with the credential it kept, and the server
   says `the slack gateway joined team <name> again`.

## What it does and does not do

A gateway is a member of the team like any other: it can do what a member can, the same limits apply to it, and
its messages are kept and dropped like a session's. What a leaked bot token or signing secret lets its holder do,
and who can read a mail on its way, is [docs/security.md, section 14](../../security.md#14-the-mail-and-slack-gateways);
the limits of each gateway are on [the mail gateway's](../configure/mail-gateway.md#limits) and
[the Slack gateway's](../configure/slack-gateway.md#limits) pages. On a server, also:

- Slack waits three seconds for an answer. When the server takes longer, a slash command shows a timeout although
  the message was sent, and Slack delivers the event again, which the server answers without carrying it twice.
- The gateway's own records (which thread a message belongs to, and the credential it is a member by) are in
  `gateway/` of the data directory, and are part of what a backup holds. For Microsoft Teams they are also who added the
  app: the person's id, name, email address and sign-in name, until they take the app away; and the Teams teams that added it, with their channels' names. With that gateway turned off both go after 30 days ([Microsoft Teams](#microsoft-teams)).
- On Microsoft Teams some things are done another way than on Slack, and some cannot be had ([What Teams does not do](../../team-member/use/people-on-email-and-slack.md#what-teams-does-not-do)).
