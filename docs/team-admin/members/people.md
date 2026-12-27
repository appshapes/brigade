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

Until you give it nothing stops. The board shows the label, as it always did, and a member finds the work items under
their label with `--mine`.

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
not confirmed. `left` is a member who is gone. Only the team's owner is answered.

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
  so confirm what is there, and again when more have come. Say `--move-done` once everybody has.
- A line `<person> is <person>, by their label, by a sign-in or by the board that moved in` comes from one of three things:
  a member with somebody's label signed in to the board's app, and is a person of their own until you say otherwise; an
  account signed in on a second machine that has another label; or it is a join made on the old server. Any member could
  have made each, so it waits here for your word, and it cannot be undone.
- The names in the list are what the board says, and any member can write to the board. Where a person has other labels too,
  the line names them (`who also goes by`): when they do not belong together, ask before you confirm.
- What you confirm decides more than a name: a confirmed installation is that person to the server, and whoever signs in to
  the board's app from it is let in as them ([Say who opens the board in a browser](app.md)).

## Join two persons, or part one

```sh
brigade board join <person> <the person they are>     # it cannot be undone
brigade board part <installation>
```

- **Join** when one human is two persons, because two machines have different labels. The first person's work, labels and
  installations become the second's. A person is named by the first characters of the id, or by a name that is theirs alone. A word that
  fits two is refused.
- **Part** when an installation is not who its label says. It becomes a person of its own with the same label and with
  nothing of what was done before. An installation that waits can be parted too.

A session that is running goes on as it began, `/clear` included: with the id it had, or with the label alone. One that
starts from then on writes with the new id.

## Give somebody a name

The board shows a person by their label, and the app shows an address without what follows the at sign: `rjae@example.com` is "rjae".
You can give anybody in the team a name to show in its place, and everybody can give themselves one. It needs a server and a plugin that have
`brigade board name` (server 0.15.0 or later).

```sh
brigade board name 484045be 'Alice Moreau'   # anybody's, for the team's owner
brigade board name me 'Alice Moreau'         # your own, for every member
brigade board name 484045be ''               # the label again
```

In the app it is `Name…` beside a person under `People`, and `Your name in <team>…` in the menu at your own name.

- The name is shown everywhere on the board at once, in what they did before too: on cards, comments, Home and the filters, and in what `brigade work-item` prints.
- **The label stays what it is.** Teammates message and find the person by it, and `brigade work-item assign --to` takes the label, or the name where it is one person's alone.
- Where a line says whose word something is, such as a decision, the label stands beside the name: `Alice Moreau (alice)`. So it does under `People` and
  in `brigade board people`, with who gave the name and when. Everybody can read that.
- A name that somebody else on the board has or goes by, or did, is refused (`conflict`, `name_taken`).
- Somebody who joins later with a label that is a person's given name waits for your word, as with a label.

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
| `config`, `server_lacks_board_people` | the team is on another backend, or on a server that does not know people yet |
| `invalid_input` | the word names no line, person or installation, or more than one: use more of the id |
| `usage` | the words are none of the command's |
