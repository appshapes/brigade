# Say who opens the board in a browser

On a Brigade server whose operator has set up sign-in, a team's board can be opened in a browser. A member opens it with a
command. Somebody without a session, such as the team's leader, opens it with a link that a member made for them. Either
way they sign in with a Google or a Microsoft account. It needs server 0.11.0 or later, a plugin newer than 0.65.0, and a
team whose board is on. On any other team these commands say in one sentence what is missing.

**Before your members begin to sign in**, look at `brigade board people` once. Two members who had one label when the server
made the persons are one person there, `by its label`, and the first of them to sign in is that person. Part the one who is
not: `brigade board part <installation>` ([Say who is who on the board](people.md)).

## Invite somebody

Any member can, in a terminal or in a session. There, ask for it in words: `/brigade:board-people` and the `board-people`
skill of the other harnesses run every command of this page.

```sh
brigade board invite 'Dana Li'
```

```text
invited: Dana Li, until 2026-12-31 09:00 UTC; the link lets one person in, once, so give it to them alone
https://brigade.example.com/app/join#…
`brigade board withdraw 9c41d07e` ends it while nobody has opened it
```

- **The link lets in whoever opens it first and signs in**, for 7 days. Send it to that person alone, and look at who came
  in: `brigade board people` shows the name and the address of the account.
- **In a session the link is not printed**, because what a command prints there stays in the transcript. It is in a file
  that only your user can read, and the command prints the file's path. Or have the team's gateway send it:
  `brigade board invite 'Dana Li' --email dana@example.com`, `--slack dana`, or `--msteams 'Dana Li'` with their name or address in Microsoft Teams. The gateway holds it then as it holds
  any message.
- `brigade board withdraw <invitation>` ends it before somebody opens it. Whoever made it can, and so can you.
- **For somebody the board has already**, a member who is to sign in without their own machine for one:
  `brigade board invite --person <person>`. Whoever opens that link has that person's past, so
  only an owner of the team makes one.
- **Under a name that a colleague goes by, or did**, the invitation goes through, and whoever opens it waits for your word: their name reads "(name not confirmed)" to everybody until you say who they are
  ([What "name not confirmed" means](people.md#what-name-not-confirmed-means)). The command says so when the link is made, and so does the page `People`, to whoever makes it, you included. If you meant the colleague, withdraw it and use `--person`. It takes a server newer than 0.17.0:
  an older one refuses a name that somebody was given, and shows whoever opens any other with no mark. The command tells you that too.

Whoever is let in reads the whole board, and on the page `People` what the sessions of each person say of their work, with a session of
their own or without ([Know what teammates see about your session](../../team-member/use/your-session-on-the-roster.md#the-sentence-under-your-row)).

A member needs no invitation: they run `brigade board open`
([Open the board in a browser](../../team-member/use/board-in-a-browser.md)).

## See who is in

```sh
brigade board people
```

Below the persons it lists who signs in with which account, since when, and who invited them; whom you removed; and the
invitations nobody has opened. The name and the address are what the provider said at the last sign-in. They are shown,
and decide nothing. **Look twice at a Microsoft one**: whoever runs an organization there writes its members' names, so an
address you do not expect, or under a domain you do not know, is worth a question to whoever invited the person.

When a member whose label somebody else has signs in, they are let in as a person of their own, with none of what was
done under the label. A line then waits for you: `<person> is <person>`. So it does for whoever was invited under a colleague's name, and for whoever signs in from a member's own computer with an account that is nobody's yet, when that member has another one. Confirm it when the two are one, and say `brigade board part <person>` when they are not
([Say who is who on the board](people.md)).

The same line comes when a member signs in on a second machine whose label is another: the machine is theirs at once, and
what it did before waits for your word.

## When somebody said yes to a colleague's link

A member's own link asks whether the installation is theirs. When Bob opens Kim's by mistake and says yes, look at
`brigade board people`:

- **Bob had signed in before.** Kim's machine is Bob's now, and a line says that Kim is Bob. Do not confirm it. Part the
  machine, and join the new person this makes, whose id the command prints, to Kim:

  ```sh
  brigade board part <Kim's installation>
  brigade board join <the new person> <Kim>     # it cannot be undone
  ```

- **Bob had not.** He is in as Kim. Let that person in no more, and send Kim the link that the second command makes:

  ```sh
  brigade board remove <Kim>
  brigade board invite --person <Kim>
  ```

Then each of the two signs in as themselves, with what they did: Kim with that link in the second case, and otherwise
with `brigade board open` on their own machine.

## Let somebody in no more

```sh
brigade board remove <person>          # you own the team
```

An owner is not removed: [take the ownership away](owners.md#take-it-away) first. Anybody else is out of this team's board at once, in every browser, and the links they made that nobody opened let nobody in.
A link you made for them ends too. People they invited stay,
and **anybody in the app can invite them again**, as a new person with none of their past: `brigade board people` shows who
did. It ends no membership: the command prints each installation of theirs with the command that ends
it. **It also prints those that wait for your word and may be theirs**, by their label for one. To the server such an
installation is nobody's, so whoever has it can sign in with it as a new person: end it when it is theirs. To keep out
somebody who has the join secret, do all three:

1. `brigade board remove <person>`;
2. in your own terminal, `brigade team revoke-member --principal <ref> --ban` for each installation of theirs it prints, those that wait included;
3. `brigade team rotate-secret --secret-file <path>`, and give the new secret to whoever stays.

`brigade board invite --person <person>` lets them in again.

Nobody can put anything new to them in the app then, on a page that is open too: they are in no list where somebody is chosen to have work,
to be asked for a decision, to be waited on or to get a comment. What they have stays theirs and shows their name: give it to somebody else
yourself. Somebody who still has a computer in the team stays in those lists, because their sessions read the board; so does
somebody who joined again from a computer that waits for your word on whose it is. Teammates can tell
from the lists that a person reads the board no more, and are not told why. The commands `brigade work-item` and `brigade decision` do not look at this.

## What ends by itself

| What happens | What ends in the app |
| --- | --- |
| a member leaves, or you revoke one of their installations | nothing while another installation of theirs, confirmed as theirs, is in the team; with the last one their access to the app, unless they were invited too or own the team |
| the same, for an invitation they made | it ends when nobody opened it yet; whoever it let in stays |
| `team revoke-member --max-version <n>` after a rotation | everyone let in by an invitation that a secret of that version or a lower one stands behind, through any number of others; not the team's owners, and not those whom an owner's own installation invited |
| a member revokes the credential of a machine (`team revoke-credentials`) | the links made there; their access to the app stays until the membership ends |
| 30 days in one browser | that browser signs in again |

`team revoke-member` names in `let_out` whom it let out of the app and who had invited each, so that you can invite them
again.

An account that is closed at Google or Microsoft stays signed in until its 30 days are over. When somebody leaves, remove
them here too.

## The refusals

| The refusal | What it means |
| --- | --- |
| `config`, `server_lacks_board_app` | the team is on another backend, or on a server before 0.11.0 |
| `config`, `app_not_set_up` | the server's operator has not set up sign-in: [Let people sign in to the board](../../project-owner/server/sign-in.md) |
| `config`, `no_board` | the team's board is off: [Turn on the Brigade Board](../configure/board.md) |
| `conflict`, `no_board` | the server has nothing of the board, and the command could not begin it: the server did not answer in time, so run it again; or you ran it in a terminal outside a checkout of the team, where nothing says that the board is on |
| `conflict`, `has_account` | that person signs in already |
| `conflict`, `person_removed` | you removed the person who asks, or whose installation asks |
| `conflict`, `too_many_links` | the team has 500 invitations nobody has opened: withdraw some |
| `config`, `not_joined` | this machine has not joined the team |
| `config`, `no_gateway` | the team has no mail, Slack or Microsoft Teams gateway running, whichever was asked for |
| `invalid_input` | somebody on the board has that name already, the person or invitation you named is none, or whom you would remove owns the team; the message says which |
| `unauthorized` | only an owner of the team does this |
| `usage` | `--email`, `--slack` or `--msteams` in a terminal, two of them at once, or words that are none of the command's |

The security discussion: [Security, section 23](../../security.md#23-the-board-in-a-browser).
