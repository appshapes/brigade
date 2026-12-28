# 0091. Show a person by a name of their own, which they or the team's owner give

- **Status:** Accepted; superseded in part by 0094, 0097 and 0099
- **Date:** 2026-12-27
- **Supersedes:** nothing

## Context

A person on the board is shown by their label: what a member typed when they joined, or the address of their account. The app cuts an address at its
at sign, so Rjae's work items say "rjae". A label cannot simply be changed for its looks: teammates are messaged and assigned work by it, and a change of it asks
for the join secret on every machine (ADR 0029). The server has held since ADR 0059 who is who, by an id that never changes. The owner asked for a display name.

## Decision

- **A person of a board can have a given name.** The board shows it in place of the label, in everything they did too, since every change names its person by
  the id. The label stays: messages, the roster and every command take it as before, and `--to`, `--for` and `--given-by` take the name too where it is one person's alone
  (`brigade send` and the roster know no names).
- **Who gives it: each their own, and the team's owner anybody's** (the owner's ruling, `674 f71f9ed3`). A teammate cannot name a colleague. Who gave a name
  and when is told to everybody who reads the board. It is done with `Name…` on the app's page People, "Your name in <team>" in the account's menu, or
  `brigade board name me <name>` and `brigade board name <person> <name>` in a session. An empty name gives the label back.
- **A name that somebody else on the board has or goes by, or did, is refused**, letter case aside. The server keeps up to 32 names a person had; they do not go along when a team moves to another server. Somebody who joins later under a label that is a person's given name is a new
  person and waits for the owner's word, as with a label; and nothing that asks who somebody is, such as whose work it is or whose answer, takes a given name for a label. When the name is taken back
  while they wait, they are a person of their own.
- **No other person is shown by a name that was given, nor by that name with one of the person's labels beside it**, `Rjae (rjae@example.com)`. Whoever joins with such a label waits as above.
  A member who takes one later has it as a label, for messages and the roster, and is shown on the board by the label they had before. So is a person with a given name whose new label
  would make the two together read as somebody else's; and when two persons are joined, a name that would do so stays behind, as a name that person had. An invitation in such a name is refused. The app says an address by
  what is before its at sign, and says it whole where that would be a name that was given. Whoever
  waits is no person yet: what they write until the owner has spoken stands under the label they joined with, as before.
- **Where a line says whose word something is, the label stands beside the name**: `Rjae (rjae@example.com)`, on a decision, a mark and a question that asks
  somebody, and wherever the owner settles who is who. In passing (an assignee, a comment, the story) the name stands alone.
- **What a change on the board says of its writer stays the label**, with the id, so an older plugin finds the person as it did.
- **The two frozen contracts gain one operation**, `board name` in the adapter protocol and `/v1/board/name` in the REST contract, and one optional member of a listed
  person, `named`. Nothing that was there changes. An adapter or a server without it answers as for any operation it does not know, and the command says which server it needs.

## Alternatives considered

- **Make a first letter large in the page.** Lost: "rjae" can be guessed at, "dfield" cannot.
- **Show the name of the Google or Microsoft account.** Lost: only who signed in has one, it can be anything there, and it would change what is shown with nobody's word on it.
- **Only the owner gives names**, or **only each person their own.** Both put to the owner, who chose the two together: a person needs nobody for their own, and the owner can name who never opens the app.
- **Change the label itself.** Lost: teammates' commands, subscriptions and files of the board name it.
- **The label beside the name everywhere.** Lost: a card has no room for it, and what is said in passing decides nothing.

## Consequences

- A name can be anything, also one that looks like another's to the eye. So nothing is decided by it: the server knows a person by the id, and the lines above show the label.
- The colour of a face comes from the person's id, so that it stays when the name changes. Every face changes its colour once with this release.
- An older plugin shows the given name, because it reads the name from the board, and takes the label in its commands.
- A team without people on its board, on Supabase or with the board off, has none of it and sees no difference.
- `docs/security.md`, sections 19 and 23, say who can change a name that is shown.

## References

- Work item 674; the owner's decision `674 f71f9ed3`; the designer's words of 2026-12-27.
- ADRs 0029, 0055, 0059 and 0066.
- `server/crates/brigade-core/src/people.rs`, `server/crates/brigade-board/src/people.rs`, `internal/harness/workitem/people.go`,
  `internal/harness/commands/board.go`, `server/app/src/page/naming.tsx`.
