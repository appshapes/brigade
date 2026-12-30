# Members

The team's administration, for the creator only. `rotate-secret` runs in a session or a terminal, its new secret to a file;
`revoke-member` and `transfer` run in **your own terminal** and refuse inside a session. Those three
are pass-throughs to the adapter, so what you see is the adapter's own JSON envelope. They work on a team in a
Supabase project and, from 0.53.0, on a team on a Brigade server of 0.4.0 or later, where the creator is called
the team's owner, and from 0.76.0 on can have others beside them. `move` takes the team from a Supabase project to a server: from plugin 0.56.0 and server 0.7.0
with one command, in a terminal or a session, while the server's operator and your members run nothing.

## If you want to

| If you want to | Go to |
| --- | --- |
| remove a member at once, or bar their return | [Revoke or ban a member](#revoke-or-ban-a-member) |
| replace a leaked secret and evict whoever joined with it | [Rotate a leaked secret](#rotate-a-leaked-secret) |
| hand the team to another member | [Transfer the team](#transfer-the-team) |
| have somebody beside you who can do all that you can, or take that away | [Have several owners](#have-several-owners) |
| move the team to a Brigade server, from a Supabase project or from another server: one command, and your members run none | [Move the team to a server](#move-the-team-to-a-server) |
| say which member is which person on the board, two machines with one label among them | [Say who is who on the board](#say-who-is-who-on-the-board) |
| let somebody without a session open the board in a browser, and let them in no more | [Say who opens the board in a browser](#say-who-opens-the-board-in-a-browser) |
| know what the creator's credential is, and what losing it costs | [Know where the authority lives](#know-where-the-authority-lives) |

## Revoke or ban a member

1. `brigade team members --json`; copy `.members[].principal_ref` of the member. Write it down.
2. `brigade team revoke-member --principal <ref>`; add `--ban` to make a rejoin fail exactly as a wrong secret does.

Details: [Revoke or ban a member](revoke-a-member.md).

## Rotate a leaked secret

1. `brigade team rotate-secret --secret-file ~/brigade-<team>.secret`: the old secret dies now, nobody is evicted.
2. Hand the new secret to every member you keep, over a password-grade channel.
3. `brigade team revoke-member --max-version <the result's secret_version minus one>` evicts everyone else.

Details: [Rotate a leaked secret](rotate-the-secret.md).

## Transfer the team

1. `brigade team members --json`; the new creator must be an active member.
2. `brigade team transfer --principal <ref>`.

Details: [Transfer the team](transfer-the-team.md).

## Have several owners

On a Brigade server of 0.76.0 or later:

1. In the board's app, open **People**. Under **Owners**, press **Add an owner…** and choose somebody.
2. Or in your own terminal: `brigade board people`, then `brigade team owner add <person>`. Answer `y`.
3. **No longer an owner…** beside a name takes it away, and so does `brigade team owner remove <person>`.

Every owner can do all that you can, and can take the ownership away from you.

Details: [Have several owners](owners.md).

## Move the team to a server

1. In a checkout of the team: `brigade team move --to <url> --secret-file <path>`, with the server's URL and
   the file `team create` wrote. In a session, `/brigade:move` asks you for the URL and
   whether the file it found is the right one, and runs it.
2. Add `--certificate sha256:<fingerprint>` for a server that made its own certificate, and
   `--create-token-file <path>` for one that asks for a creation token. Answer `y`.
3. Commit and push `.brigade.json` in every repository of the team. Your members run nothing: each one's next
   session follows, and a session that is running follows at its next prompts.
4. From a Supabase project it needs a server of 0.7.0 or later, plugin 0.56.0 or later on your machine and
   0.55.0 or later on each member's (0.56.0 for a running session to follow), and the migration
   `20261114120000_team_move` on the project. The server's operator runs nothing, and gives you its URL.
5. From another Brigade server it needs that server at 0.8.0 or later and plugin 0.57.0 or later on every
   machine, and you own the team there. The server it leaves keeps the team as it is: nothing is ended there.
6. `brigade team move --show` reads the record; `brigade team move --clear` removes it, and undoes nothing
   else: whoever followed stays on the new server.
7. A server older than 0.7.0: its operator takes the team in and opens the move, and you join and record it
   with `brigade team move --ticket-file <path>`.

Details: [Move the team to a server](move-the-team.md).

## Say who is who on the board

1. On a team whose board is on a Brigade server: `brigade board people` prints the persons and what waits for you.
2. `brigade board confirm` confirms the list; `brigade board confirm <line>` one line.
3. After a move, add `--move-done` once everybody has followed.
4. `brigade board join <person> <the person they are>` makes two one; `brigade board part <installation>` makes one two, and `brigade board part <person>` says of one who waits that they are nobody else.
5. Or ask your session, which shows you the lines first: `/brigade:board-people`.

Details: [Say who is who on the board](people.md).

## Say who opens the board in a browser

1. On a Brigade server whose operator has set up sign-in: `brigade board invite 'Dana Li'` makes a link that lets one
   person in, once, for 7 days. Any member can.
2. `brigade board people` shows who signs in, with which account, and who invited them.
3. `brigade board withdraw <invitation>` ends a link nobody has opened.
4. `brigade board remove <person>` lets somebody in no more, and prints how to end their membership
   too.

Details: [Say who opens the board in a browser](app.md).

## Know where the authority lives

1. One member administers a team; your credential directory is the only key to being that member, unless the team is on a Brigade server and has [several owners](#have-several-owners).
2. `team leave` keeps it; `team reset` or a lost credential ends it: for good on Supabase, until the server's
   operator names you again on a Brigade server.

Details: [Know where the authority lives](where-the-authority-lives.md).
