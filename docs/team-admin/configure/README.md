# Configure

The project configures its sessions through `.brigade.json`: whoever can commit the file decides, every session
of every checkout reads it at start, and a member can only switch things off on their own side.

## If you want to

| If you want to | Go to |
| --- | --- |
| have your people open the team's board in a browser | [Get the board into a browser](#get-the-board-into-a-browser) |
| have the team's own picture beside its name in the board's app | [Give the team its own picture](#give-the-team-its-own-picture) |
| have a new part of the app before everybody gets it, or let some of the team try it | [Try a new part of the app first](#try-a-new-part-of-the-app-first) |
| keep folders in step between teammates' checkouts | [Set the folders to sync](#set-the-folders-to-sync) |
| have the team's sessions keep state for the digests members subscribe to | [Set up the digests](#set-up-the-digests) |
| have the team keep its work items in Brigade, on one board for all its repositories | [Turn on the Brigade Board](#turn-on-the-brigade-board) |
| slow the timers for a backend plan with a request cap, or change when an idle VS Code session closes | [Set the timers](#set-the-timers) |
| tell people without a session how to reach the team | [Name the gateways](#name-the-gateways) |
| know what the file carries, and what every member's plugin must be first | [Know the team file](#know-the-team-file) |

## Get the board into a browser

Say what is in quotes to a session in your project, on the computer where you made the team.

1. Ask whoever runs your Brigade server for its address, and for the file that lets a team in, if there is one. Open
   the address in your browser with `/app/` after it. A page where you can sign in means that it is ready.
2. "Update Brigade, and ask my team to update too." Then type `/reload-plugins`. Tell the people who have
   no session open yourself.
3. "Move our team to *the address*, and turn on our board." When it asks whether to save this for everyone, say yes.
   Is your team on that server already? Then: "Turn on our board."
4. "Open our board." In the browser, say that it is you, and sign in.
5. In the browser, under **People**:
   - say who each one is, if it asks;
   - write a name, press **Make a link**, and send the link to that person;
   - when your whole team is there, press **Everyone has arrived**, if you see it.

Details: [Get the board into a browser](board-in-a-browser.md).

## Give the team its own picture

On a Brigade server from 0.75.0 on, as the member who owns the team:

1. Open the board's app, and in it **People**.
2. At the foot of the page, press **Choose a picture…** and take a PNG or a JPEG, about as wide as high.
3. See how it will stand, and press **Use this picture**.

Details: [Give the team its own picture](team-picture.md).

## Try a new part of the app first

On a Brigade server from 0.75.0 on, as the member who owns the team:

1. Open the board's app, and in it **People**.
2. At the foot of the page, under **In trial**, press **Chosen people** and tick them, or press **Everybody**.
3. **Off** takes it away again.

Details: [Try a new part of the app first](features-in-trial.md).

## Set the folders to sync

1. Add `"sync": { "folders": [".context/plans", "docs/shared"] }` to `.brigade.json` and commit it.
2. Every member's plugin must be 0.11.0 or later first; each machine needs `syncthing` on its PATH.

Details: [Set the folders to sync](sync-folders.md).

## Set up the digests

1. Add `"state": ".brigade/state"` to the `sync` member, naming one of its listed folders or a path under one
   (`.brigade/state` under a synced `.brigade`), and ignore the folder in `.gitignore`.
2. Every session then keeps its state entry there; each member who wants the digest runs `brigade report
   subscribe` (or `/brigade:subscribe`) from their own session, and the sessions' watchers produce it on their
   period. No administrator names anyone.

Details: [Set up the digests](digests.md).

## Turn on the Brigade Board

1. Add `"board": true` to the `sync` member of `.brigade.json`, in every repository of the team, and commit it:
   `"sync": { "board": true }` is enough for a project that syncs nothing else.
2. Every member's plugin must be newer than 0.49.0, and each machine needs `syncthing` on its PATH, except on a
   Brigade server that keeps boards (0.11.0). Nothing is applied to the backend.
3. `brigade work-item set-lists Backlog Doing Done` names the board's lists; it starts with `Todo`, `Doing`, `Done`.
   `brigade work-item hide-list <list>` leaves one out of the listing.

Details: [Turn on the Brigade Board](board.md).

## Set the timers

1. Add `"polling": { "heartbeat_seconds": 100, "roster_seconds": 300 }` for a project near a free plan's cap.
2. `idle_close_hours` (default 6, 0 switches it off) is how long a session the VS Code extension started may idle.

Details: [Set the timers](timers.md).

## Name the gateways

1. The Project Owner's `make gateway-install` and `make slack-gateway-install` write the `gateway` member.
2. Commit the changed `.brigade.json`; it carries the address and the bot, both public.

Details: [Name the gateways](gateways.md).

## Know the team file

1. Public values only: URL, key, team reference and name, plus the optional `sync` (folders, the state folder,
   the board), `polling`, `gateway` and `adapter` members.
2. A plugin of 0.10.0 or earlier refuses a file with a member it does not know, or one over 4096 bytes.

Details: [Know the team file](team-file.md).
