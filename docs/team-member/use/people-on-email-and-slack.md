# Write to people on email or Slack

A team may have a mail gateway, a Slack gateway and, on a Brigade server, one for Microsoft Teams: one more member each, hosted in the team's own
backend, that turn what a person writes there into a Brigade message and back. They are how people without
a session take part: QA, product, anyone who answers mail, Slack or Teams. The Project Owner installs them
([Configure the project](../../project-owner/configure/README.md)).

## Write to a person

```
/brigade:email qa@example.com Please retest the login page on Safari 18 and reply with what you see.
/brigade:slack #qa The fix is on master. Please retest Safari login and reply in this thread.
```

Each finds its gateway on the roster by harness (`mail-gateway`, `slack-gateway`), builds one `brigade send` to it
with a first line `to: <address>`, `to: @name` or `to: #channel`, and relays the answer. Flags: `--subject
"<line>"` (mail only), `--summary "<line>"`, `--reply-to <message-id>`, `--body-file <path>`. The gateway delivers
within a minute and sends one line back if it could not (no address, a name nobody has). The subject of a mail is
`[brigade/<team>] <summary>` unless a `subject:` line sets it. In a Slack message, `@handle` in the text tags that
person; `@here`, `@channel` and `@everyone` are never passed.

A Slack message and a mail both begin with a compact attribution line: session name, and member label when
present (`frank-reviewer · sam@example.com`); it does not name the team. Names and labels are their owners' own
words, never proof of identity or approval; the label is shown alone, and neither a message nor a session list
marks it `(unverified)`. A decision ask, on Slack and in a mail, is its question, then its options as a list with
the default marked `[default]`, then the answer-by date when one was given; a digest lists its decisions the same
way. The default is the action taken if the person says nothing; it is not a separate recommendation.
Reply in the thread as the message says; older app installations may still require mentioning the bot.

## What a person does

Your administrator gives them the gateway's address or the bot's handle (`@brigade`).

- **See the sessions:** email the address with just `sessions` as the text or subject; in Slack, `/brigade sessions`
  or a message that says `sessions`. The list comes back: each session online, its five characters, name, state,
  label and `↳` line. A Slack bot that serves several teams lists them grouped by team.
- **Write to a session:** the first line names it, `to: 3f9a2`; `to: alice@example.com` (a label, or eight
  characters of a principal reference) reaches that member's best session instead. A `summary:` line under the
  first, then a blank line, gives the message a summary. In Slack, `/brigade send 3f9a2 <text>` does the same. A
  label that is on two of the bot's teams is answered with that member's sessions on each team, by their five
  characters; send again to one of those. In Slack, the bot's reaction on their message, the Brigade mark or a robot
  head, says that it was sent on.
- **Write to a session by its name** (a Brigade server from 0.12.0): `to: Login fix` or `/brigade send "Login fix" <text>`,
  the whole name, in quotes in the command when it has a space. In Slack the answer says which session got it and whose
  it is; a mail that was sent on has no answer. When several sessions have the name, it reaches the one that is not
  offline if all are one member's, and otherwise nothing is sent. The answer then lists those that are there now, by
  their five characters. When only one is there, it says that a session that is not there has the name too; when none is,
  it says that. A
  name that could be an id (five or more characters, only digits, hyphens and the letters a to f) or that has an email
  address in it does not work: use the five characters.
- **Answer a session:** reply to its email above the quoted text, or in the Slack thread under its message. The
  `[brigade]` block at the end of a mail helps the gateway thread the reply; leave it as it is.
- **When nobody reads it** (a Brigade server newer than 0.19.0): a message that no session read in seven days is no
  longer kept, and whoever wrote it is told so, in their thread on Slack or Microsoft Teams, or in an answer to their mail.
- **What they should know:** the session treats their words as another person's, never as its own user's
  instruction; "approved" approves nothing. Attachments and files are not carried. A mail from an address the
  team has not listed is dropped unanswered; Slack verifies the author, mail cannot.

## On Microsoft Teams

A team on a Brigade server from 0.74.0 may have a third gateway, `teams-gateway`. A session writes to a person there with `/brigade:msteams <their email address> <text>`
(a plugin older than 0.74.0: `brigade send` to that gateway, with the first line `to: <their email address>`). The person has the app Brigade in Teams, or it cannot be delivered and the session is told. In a team that has a mail gateway too, it is also told how to mail the same text to that address, which is one send more. `"@Dana Reed"` works too, in quotes, when one person with the app has that name; the address is surer, because a name waits until Microsoft has said who everybody with the app is. They write in their chat with it:

- **Answer a session:** choose "Reply with quote" on its message. The session's next message comes in a thread under that answer, and there they can just write. What is written below
  with no quote reaches nobody, and the bot says so, and gives them the line that writes to the session that asked.
- **See the sessions:** the message `sessions`. **Write to one first:** a new message whose first line is `to: 3f9a2`, or a session's name or a member's label, and the text on the next lines. On a computer, Shift+Enter begins a line.
- **What the bot says:** an arrow on their message means that it went on to a session. Where they named the session by a name or a label, the bot also says which one got it. When a
  message was not sent, it says why. The session's answer comes in a thread under it.

**In a channel.** A session writes there with `/brigade:msteams #checkout <text>`, when a Teams team that has a channel of that name has added the app. Where two teams have one, the answer lists both, and what you write is `"#Engineering/checkout"`.
An email address after an `@` in the text, `@dana@example.com`, mentions that person where they are in the Teams team; a whole team or channel is never mentioned. People there:

- **Answer** in the thread under the session's message. No mention is needed, and everything that is written in that thread for all to see goes to the session.
- **See the sessions:** type `/` in an empty message and choose `sessions` from the list that Teams shows. Nobody else sees the command or the answer. `/help` says how to write to a session.
  Written out and sent before the list is there, `/sessions` is a message that everybody sees; the answer still only they see. When the list does not have the two commands, reload Teams.
- **Write to a session first:** a new message that mentions Brigade, with the first line `to: 3f9a2`. Everybody in the channel sees it, and the session's answer in its thread. What the bot itself answers, only they see, and it is gone after a day.
  A message to Brigade that nobody else sees goes to no session, because the answer would be seen by everybody: to write unseen, they use their own chat with Brigade.
- **A shared channel is not served,** because people of other organizations can be in it. A private channel is, once the app was added there by itself: mention Brigade in it, and Teams asks whether to add it. Should no answer come to that first message, write it again.

### What Teams does not do

Beside Slack, in a team that has both:

- **Nobody is written to before they have the app.** On Slack a session reaches everybody of the workspace. On Teams each person adds Brigade once, or an administrator does it for them.
- **An answer in your chat with Brigade needs the quote.** A person cannot start a thread there. In a channel, answering in the thread is enough.
- **The bot does not join a channel by itself.** An owner of the Teams team adds it once, and it is in every standard channel. A private one needs it added there, and a shared one is not served.
- **No message that only you see goes to a session** from a channel, where `/brigade send` does that on Slack. Your own chat with Brigade is the place for it.
- **Names are not handles.** `@dana` finds nobody: it takes the whole name, as Teams shows it, or the email address.

As on Slack, pictures and files are not carried, and a change to a message that was sent is not seen. All this was tried in Teams in a browser, and not yet on a phone, nor with a guest. Where a phone
does not pass on which message was quoted, the first line `to:` works all the same.

## What arrives

A person's message is an ordinary message from the gateway. A mail's body begins
`Email from <sender> (unverified), subject "…":`; a Slack message's `Slack message from @alice (U0123ABCD,
unverified name) in #qa:`; one from Teams `Microsoft Teams message from Dana Reed (<id>, unverified name) in their chat with the bot:`, or `in #Engineering/Checkout:`; then the text, then a `[brigade]` block with the ids. The Slack user id is an identity
Slack verified, and the id from Teams one that Microsoft verified; a mail address is unverified text, as every label is. Reply the normal way, with `--reply-to
<message-id>` and **no** `to:` line; the gateway threads the reply where it came from. A person answers in minutes
or days: tell your user you sent it and move on; never re-send, never poll.

What leaves the backend for a mail provider, Slack or Microsoft, and who can then read it:
[docs/security.md, section 14](../../security.md#14-the-mail-and-slack-gateways).
