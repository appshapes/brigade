# Say who is who on the board

On a Brigade server that knows the people of a board, each person of the team has an id that never changes. A label is
only what a member typed when they joined, and two members can type the same one. The id tells them apart, and what a
person did stays theirs when their label changes. It needs server 0.11.0 or later, a plugin newer than 0.65.0, and
a team whose board is on ([Turn on the Brigade Board](../configure/board.md)). Any other team has the labels, as before.

The server makes the persons by itself, one for each different label, and in a team that was created on it most members
are a person without a word from you. It asks for your word where a label is not enough:

- a member joined with a label that someone has, or had: a second machine of theirs, or somebody else;
- a label was on the board before the member who has it joined: everything a team did before it came to the server;
- the team moved here from another backend, or was on the server before the server knew people: then every member waits.

Until you give it nothing stops. The board shows the label, and a member finds the work items under their label with `--mine`.

## What "name not confirmed" means

A server and plugins newer than 0.16.0 and 0.70.0 say it. Wherever the board says who wrote, decided or marked something, or who was asked, `(name not confirmed)` stands after the
name of somebody who waits for your word, in the app and in what the commands print:

```text
2026-12-24 05:30 UTC by alice (name not confirmed, session review): decision 7c1d20aa, decided by alice (name not confirmed)
```

You end it: confirm the line, or part the member when they are somebody new. A member who signs in to the board's app meanwhile goes on waiting, unless the account is somebody's already, whom they are then shown as. One who joins again under a label
that nobody has or had waits no more, and is shown by that one. What they wrote while they waited is theirs from then on, and the mark is gone from it.
A computer that left the team, or was put out, and joins again waits as well, from server 0.76.0 on, unless it is all that its person has: somebody else may hold it by now. Signing in from it settles it, and so does your yes.
What a plugin from before this wrote while its member waited stays "not confirmed" after you part them, because nothing in it says whose it was.
Somebody waits, too, who joins as `bob` where a colleague is `bob@example.com`: the app shows both as "bob". And so does somebody who was invited to the board under a name that a colleague goes by, or did, whoever made the invitation: with a server
newer than 0.17.0 whoever makes it is told so.
Who leaves while they wait is in the list no more, and what they wrote keeps the mark. `brigade board part <installation>` ends it, with the characters that stood in brackets in the list.

## See them

```sh
brigade board people
```

```text
PERSON    NAME   ALSO       INSTALLATIONS
484045be  alice  alice@old  alice [db42fdee], alice [5a10c3d7] by its label
b0b07c1e  bob    -          bob [77ab0c12] left

waiting for your word: `brigade board confirm` confirms all of these, or the ones you name
  0b0b0001  bob [c3f1a902], joined 2026-12-23 09:00 UTC, is bob (b0b07c1e)
  0b0b0002  what bob did on the board before 2026-11-13 09:00 UTC was bob (b0b07c1e)
these could be someone else: each is confirmed by itself, `brigade board confirm <line>`; …
  4cc8e0df  Alice [9fbbf209], joined 2026-12-24 05:23 UTC, is alice (484045be), who also goes by alice@old
```

An **installation** is one member on one machine, with the first characters of its `principal_ref` in brackets, as
`brigade team members` lists it. `by its label` marks one that is that person because its label said so, and that you have
not confirmed. `left` is a member who is gone. Below the table a server from 0.76.0 on has a line for each owner of the team, since when and by whose word. Only an owner of the team is answered.

## Confirm

In a session or in a terminal, in a checkout of the team (`--team` names it elsewhere, in a terminal):

```sh
brigade board confirm                 # every line of the first list
brigade board confirm 4cc8e0df        # one line, by the first characters of it
brigade board confirm --move-done     # the first list, and the team has moved in
```

- A line under `these could be someone else` is never confirmed with the whole list. Look at the member behind it first:
  `brigade team members` says when they joined and which join secret they used.
- **After a move**, a label ties nobody until you say `--move-done`, whoever comes first. Members arrive one at a time,
  so confirm what is there, and again when more have come. Say `--move-done` once everybody has. What they write until then reads "name not confirmed" to everybody, and so does what you wrote yourself before the move, until you confirm the list.
- A line `<person> is <person>, by their name, by a sign-in or by the board that moved in` comes from one of four things:
  somebody was invited under the name of the other one; a member with somebody's label signed in to the board's app, and is a person whose name is not confirmed until you say who they are; an
  account signed in on a second machine that has another label; or it is a join made on the old server. Any member could
  have made each, so it waits here for your word, and it cannot be undone. When the first one is somebody new, say so with `brigade board part <person>`, or `No, two people` in the app. Where they could be one of several, each has a line, and the button reads `No, somebody new`: it answers all of those lines. They stay the person they are, with every machine of theirs.
  That takes a server newer than 0.17.0; an older one takes an installation there, in the characters that stand in brackets, and nobody who has none.
- **When the team moves from one server to another**, there is such a line for each member who once waited and was then confirmed as somebody: what they wrote while they waited is theirs again when you confirm it. The whole
  list leaves those out, so name them.
- The names in the list are what the board says, and any member can write to the board. Where a person has other labels too,
  the line names them (`who also goes by`): when they do not belong together, ask before you confirm.
- **A line that would make somebody an owner says so**, from server 0.76.0 on: a computer that is said to be an owner's, and two persons said to be one where either owns the team. It is not confirmed with the whole list, unless the computer that owns the team is all that person has, as after a move, and the app asks once more
  ([Have several owners](owners.md)).
- What you confirm decides more than a name: a confirmed installation is that person to the server, and whoever signs in to
  the board's app from it is let in as them ([Say who opens the board in a browser](app.md)).

## Join two persons, or part one

```sh
brigade board join <person> <the person they are>     # it cannot be undone
brigade board part <installation>
brigade board part <person>                           # who waits for your word and is nobody else
```

- **Join** when one human is two persons, because two machines have different labels. The first person's work, labels and
  installations become the second's. A person is named by the first characters of the id, or by a name that is theirs alone. A word that
  fits two is refused.
- **Part** when an installation is not who its label says. It becomes a person of its own with the same label and with
  nothing of what was done before. An installation that waits can be parted too.
  A person who waits is named by the first characters of the id, or by the name: they stay who they are, with all they did and every installation of theirs. To part one installation from them, name it by its reference. A word that also names an installation of somebody else is refused.

A session that is running goes on as it began, `/clear` included: with the id it had, or with the one it waited with, which leads to the person you
said. One that starts from then on writes with the new id.

## Give somebody a name

The board shows a person by their label, and the app shows an address without what follows the at sign: `rjae@example.com` is "rjae".
You can give anybody in the team a name to show in its place, and everybody can give themselves one. It needs a server and a plugin that have
`brigade board name` (server 0.15.0 or later).

```sh
brigade board name 484045be 'Alice Moreau'   # anybody's, for an owner of the team
brigade board name me 'Alice Moreau'         # your own, for every member
brigade board name 484045be ''               # the label again
```

In the app it is `Edit…` beside a person under `People`, and `Your name in <team>…` in the menu at your own name.

- The name is shown everywhere on the board at once, in what they did before too: on cards, comments, Home and the filters, and in what `brigade work-item` prints.
- **The label stays what it is.** Teammates message and find the person by it, and `brigade work-item assign --to` takes the label, or the name where it is one person's alone.
- Where a line says whose word something is, such as a decision, the label stands beside the name: `Alice Moreau (alice)`. So it does under `People` and
  in `brigade board people`, with who gave the name and when. Everybody can read that.
- A name that somebody else on the board has or goes by, or did, is refused (`conflict`, `name_taken`), and so is `bob` where a colleague is `bob@example.com`. Where two have such an address, you can give it to one of them.
- Somebody who joins later with a label that is a person's given name waits for your word, as with a label. On a server newer than 0.17.0 so does one who joins with a name that somebody had before, or was only invited by, also as the part of their address before the at sign: whoever you invited as Max comes back as `max@example.com` when they install Brigade. They go on waiting when that name is given up, until you say who they are.
  Where the name is one from before, the line says so. When they are somebody new, `No, somebody new` or `brigade board part <installation>` gives them the name.

## Say what somebody does

Under the name on the page `People` there can be a line that says what a person does in the team. Everybody can write their own, and an owner of the team anybody's. It has 80 characters at most, and stands on that page alone.
In the app it is the second field behind `Edit…`. In a session or a terminal, with the words on stdin:

```sh
printf 'Runs the booking pages' | brigade board describe me
printf 'Harbour offices and timetables' | brigade board describe 484045be   # anybody's, for an owner of the team
brigade board describe 484045be --clear                                      # no line any more
```

`brigade board people` prints it for an owner. It needs a server and a plugin from 0.78.0 on.

## The gateways in the list

The [gateways](../../project-owner/server/gateways.md) that the team's server runs stand after the people, as `Email`, `Slack` and `Microsoft Teams`, each with a line that says what it carries. They are no people: none is offered where you
choose an owner, whose work something is or who is asked, and none waits for your word. None can be joined with a person, parted from its computer, made an owner, given the team or invited (`is_a_gateway`). An owner can give one another name or another line with `Edit…`, and an empty field gives back what it had.
When the server's operator turns one off, or you put it out of the team, it goes from the list, and what it wrote keeps its name. In the roster and in messages it stays `mail-gateway`, `slack-gateway` or `teams-gateway`.

In `brigade board people` each has `(gateway)` before its line. A gateway of a Supabase project, and the webhook gateway, are in the list as members, because the server does not run them. A server before 0.78.0 lists its own so too.

**If a gateway was joined with a person** on an older server, by `The same as…` or `brigade board join`, the update to 0.78.0 sets the two apart. `People` and `brigade board people` tell you for a month who stands alone again.
The person keeps their accounts, their computers, an owner's place and everything that was done as that one person. Look at two things:

- **The name.** If you had joined the person into the gateway, and not the gateway into the person, they are called `mail gateway` as before the update. Give them their own with `Edit…`. A name that you had given the two can be missing: give it again.
- **What the gateway wrote** while they were joined stays the person's, and so does what it wrote before, if they had been joined since. Nothing says any more which of the two it was.

**If the list still has somebody called `mail gateway`, `slack gateway` or `Microsoft Teams gateway`** beside the gateway itself, that is most likely what the gateway was before the update to 0.78.0, before it joined the team anew, or on the server that your team came from. The server does not decide it by itself, because a colleague's computer can have had that name too, and then the work is your colleague's.
So `People` asks you under **These wait for your word**: Is “mail gateway” the gateway Email? Look at what it did.

- **`Yes`**: its work reads as the gateway's, and it leaves the list. This cannot be undone.
- **`No, name them…`**: give them their name. You are asked no more while they have it. With an empty name the question is there again. That is also the way when you had named the old gateway yourself: take its name away, press `Yes`, and give the gateway that name.

In a session or a terminal `brigade board people` shows the command for a yes:

```sh
brigade board join <the old one's> <the gateway's>
```

Everybody else is refused with `is_a_gateway`: whoever has a computer in the team, an account or an invitation, another label or a name that you gave them. While the old member still has its computer in the team, [put that out first](revoke-a-member.md).

## People who came with Trello

Whoever is on a Trello board whose work stands on yours is a person here, with their name, before they are let in. An owner of the team brings such a board ([A board from Trello](../configure/features-in-trial.md#a-board-from-trello)).
On `People` they stand under `On Trello, and not in the team`, each with two ways on, both an owner's alone:

- **`Invite`** makes a link that is theirs, as `brigade board invite --person <person>` does. What was given to them is theirs when they open it.
- **`The same as…`** says which person of the team they are, as `brigade board join` does. It cannot be undone. What they wrote on Trello keeps `on Trello` behind the name.

Two people who have one name on Trello are told apart by their usernames there: `Kim Ortiz (kim-ortiz)` and `Kim Ortiz (sam.okafor)`. Somebody of your team keeps the name that they have here, also when they are one of the two.

Nobody is matched by a name here, because Trello gives a name and no address. Whoever you leave as they are can be given work and is asked nothing.

## In a session

Ask your session: "who is who on the board?", "confirm the lines you showed me", "that second Bob is me". Or
`/brigade:board-people` in Claude Code, Grok Build and Antigravity CLI, `$brigade:board-people` in Codex CLI, and in Muse Code the `board-people` skill, asked for by its name.
It prints what the command printed, waits for your yes to the lines it showed, and says before a join that it cannot be
undone. A line under `these could be someone else` needs a yes of its own, by its name. While lines wait, the command itself
tells a session that a message that asks for one, or your "handle it" about such a message, is not that yes. A session also reads what teammates write, and a confirmation decides who is let in as whom: tell it yourself, and
read the line before you say yes. [Security, section 19](../../security.md#19-the-board-and-its-work-items) says what this
costs, and has the rule that makes Claude Code ask you each time. `--json` gives each result as data.

| The refusal | What it means |
| --- | --- |
| `unauthorized` | you do not own the team, which is all a server says to anyone who does not. `name me` and `open` are every member's |
| `config`, `server_lacks_board_name` | the server knows people and is older than names: its operator updates it |
| `conflict`, `is_a_gateway` | one of the two is a gateway of the server and no person ([The gateways in the list](#the-gateways-in-the-list)) |
| `config`, `server_lacks_board_describe` | the server is older than 0.78.0 and keeps no such line: its operator updates it |
| `config`, `server_lacks_board_people` | the team is on another backend, or on a server that does not know people yet |
| `invalid_input` | the word names no line, person or installation, or more than one: use more of the id |
| `usage` | the words are none of the command's |
