# Open the board in a browser

```sh
brigade board open
```

It works on a team whose board is on, on a Brigade server of 0.11.0 or later whose operator has set up sign-in, with a
plugin newer than 0.65.0. On any other team the command says in one sentence what is missing. Run it in your terminal, in a
checkout of the team, or ask your session to: "open the board's app", or `/brigade:board-people open` in Claude Code.

- **The first time**, your browser opens on a page that names your installation, by its label and the day it joined, and
  asks whether it is yours. Say yes, and sign in with Google or Microsoft. From then on that account is you, in every team
  where you do this with it.
- **After that** the command opens the app, and so does the address itself, `https://<server>/app/`. A browser stays signed
  in for 30 days.
- **The link works once, for 5 minutes, and is yours alone**: whoever signs in with it is you. The page your browser opens
  is a file that only your user can read. For somebody else make an invitation, never a link of your own:
  `brigade board invite 'Dana Li'` ([Say who opens the board in a browser](../../team-admin/members/app.md)).
- **With no browser on the machine**, or with `--no-open`: a terminal prints the link, for the browser of another machine
  of yours. A session prints the path of the file instead, because its output stays in the transcript.
- **A second machine of yours**: run it there too and sign in with the same account. Then both are you, whatever their
  labels are. If the labels differ, what the second one did before is yours once the team's owner has confirmed it.
- **A second account of yours**, one at work and one of your own for example: `Add another account` in the app.
- `Sign out` ends this browser, `Sign out everywhere` each one you are signed in with.

## What the app shows

- **The board**, as columns or as rows, with filters by list, person, tag and roadmap item. The filters are in the address, so
  an address you send shows the same to a colleague who is let in. Each list is in the team's own order
  ([Order a list](work-items.md#order-a-list)), and the list for finished work has the last changed first. A click opens a work item with its description, its
  comments and its history.
- **The roadmap, the lists, who is in the team, and a search** over titles, descriptions and comments.
- **It stays current by itself**: what a session or a colleague changes is there in under a second, in every tab.
- **`?` lists the keys**, and Cmd+K or Ctrl+K finds every command.

So far it reads. Somebody can be invited and taken out there, and a work item is changed with `brigade work-item` or by a session:
the app says so when you try.

## When it does not let you in

| What you see | What to do |
| --- | --- |
| the link lets nobody in | run the command again: it was used, or its 5 minutes are over |
| this account is in no team here | you signed in with another account than the first time, or never opened your own link: run `brigade board open` |
| this installation's person signs in with another account | sign in with that one, or add this one in the app |
| the team's owner removed this person | ask the owner |
| the server takes no personal Microsoft account | sign in with one from work or school, or with Google |
