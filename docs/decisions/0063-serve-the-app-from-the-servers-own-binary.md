# 0063. Serve the app from the server's own binary, and keep a team's board folded beside the engine

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

A person who was let in ([ADR 0060](0060-let-a-person-in-by-a-one-time-link-and-an-account.md)) is to see the team's board in a browser and see it change. The app was built against a stand-in server (work item 591). It is a script in React, a style sheet and a page, and it needs answers that no Brigade server gave: the board folded, one work item whole, what changed since, a search, and who is in the team.

Three facts decide the shape of those answers. The server is one binary that an operator copies to a machine, and nothing else has to be installed beside it. One thread, the engine, owns the state, the log and the boards' files, and every message of every team waits for it. And folding a board is work: 78 ms for ours of 355 work items and 2,826 changes, 788 ms for one of 4,970 work items and 39,538 changes.

## Decision

The server serves the app itself, from files in its binary, and answers it from a board that it folds once and goes on with.

1. **The built files are committed**, in `server/app/built/`, and the server has them in its binary. Building the server needs no Node. `make server-app` writes them and `make server-app-check` builds them again and compares; CI runs that. The script and the style are served under a name with their hash, so a browser keeps them for good. The licences of the packages in the script are a file beside it, written by the build, which fails on a package that has none.
2. **A team's board is folded at the first request for it and kept beside the engine**, never on its thread. The engine says who a browser is and which changes a board has. Reading them, folding and writing the answer happens on a thread that answers no other request, four at once at the most. A fold that nobody asked for in an hour is let go of. A team that does not use the app has none.
3. **Whether a browser is let in is asked at every request, in the same step of the engine that says what is new, and asked again before a request that waited is answered.** So nobody is answered with a change that came after they were let out, and a removal ends every waiting request of that person at once.
4. **A place on the board is the number of changes in its file**, and the cursor is the one of `/v1/board/changes`. Each work item is kept as the text an answer has it in, with the place after which it reads so. A cursor from before the fold is answered too, unless a change of the people came between, because such a change can make any work item read differently, or the board is past the 20,000 work items it shows, because one more puts another out: then the app reads the board again.
5. **Sixteen requests of one person in one team may wait at once, and 512 of everybody.** One more is refused as a request to make again. One tab waits for all of a browser's, so sixteen are sixteen browsers.
6. **A connection is kept where asking twice does nothing twice**: files, providers, `me`, the board's four and `people`. It is closed after `invite`, `withdraw`, `remove`, `sign-in` and `sign-out`.
7. **Answers about a board and the files are compressed**, for a browser that takes gzip. An answer with a link or another secret in it never is, because its length would tell of what is in it. Nothing under `/v1/` is. The crate is `flate2`, on its backend in Rust.
8. **Every refusal the app can meet is a sentence for a person**, in one table by code and reason. The rules' own words stay for the commands.
9. **After a sign-in the browser goes back to where it was.** The address travels in the sealed cookie. It is a path below `/app/` with its query, 512 bytes at most, and one that is not is dropped: the person signs in and comes to the board.

## Alternatives considered

- **Build the app when the server is built.** Nothing built would be in git. The server's build, its container and its release job would each need Node and a registry of packages, and what an operator builds from a tag would depend on both.
- **Fold on the engine's thread.** It would need no second lock. A first request for a large board would hold every team's messages for most of a second.
- **Fold at every request, and keep nothing.** It would hold no memory. Each change would cost a whole fold for each browser that waits.
- **Let the browser fold.** The server would hand on the changes it has. The rules would be written a third time, and the first load would be the whole board, 3.8 MB, where an answer is 125 KB before it is compressed.
- **Keep the fold on disk.** A start would begin with it. It would be a second record of the same thing, to be thrown away at each change of the rules.
- **Close every connection, as before.** Each request would pay for a new one, three round trips over TLS.
- **Refuse a sign-in that names a bad way back.** It would say that something is wrong. The person wants to sign in, and nothing bad comes of an address that is not followed.

## Evidence

All of 2026-12-24, on one Mac with 18 cores.

- **The app opens in under a second.** A release build with its own TLS, a copy of our own board (355 work items) pushed as members push it, and a proxy that holds every byte for 29 ms each way and a new connection for one round trip more; a new browser for each of 20 tries. From the address to the first card on the screen, median and 90 of 100: Chromium 413 and 424 ms, WebKit 521 and 528 ms, Firefox 572 and 1,757 ms. With the script and the style cached: 230 and 237, 383 and 390, 313 and 336 ms. The first load is 190 KB. The network is simulated and the browsers are Playwright's; `server/app/test/open.ts` measures it again.
- **What a fold costs.** The server's memory went from 13 to 30 MB with our board (3.8 MB of changes) and from 28 to 278 MB with one of 4,970 work items as busy as ours (53 MB of changes): about five times what the changes weigh. After the first fold a whole board is answered in 2 ms and 6 ms, what changed in 1 ms and 2 ms, a search in 22 ms and 284 ms.
- **An older board and what changed make the newer one**, for each pair of places on the example board and however the server came there (`app/board.rs`).
- **The app on the built server**, in Chromium, Firefox and WebKit: a link, a sign-in with a stand-in provider, a board that follows what a member pushes, the way back after a sign-in, and a removed person told within a second (`server/app/test/server.test.ts`). CI opens Chromium alone.
- **The built files are the same bytes** made on this Mac and on Linux, arm64 and amd64.
- **Not measured:** Apple's Safari itself, a real network, a board of 20,000 work items.

## Consequences

- An operator has nothing more to install, and the app and its server are always of one release. A page of an older build loads itself again.
- A change of the app is a commit that holds its built files too. Two changes of it at once meet there, and are built again, never merged.
- A server needs room for the boards that are open: five times the size of their changes, for an hour after the last request. A board at the cap of 20,000 work items, as busy as ours, would take about 1 GB by that measure. The server sets no bound of its own on it, since only members of a team can make its board larger. We would revisit this when a team comes near it: the changes and the folded work items each hold the texts.
- A restart forgets the folds. The next request for each board folds it again.
- Four folds at once hold up a fifth. A server with many large boards starts slowly after a restart for the people in their browsers, and not for the sessions.
- CI holds the app in Chromium alone. A fault that only Firefox or WebKit has is found on a developer's machine or not at all: one was, where a page that is left kept a lock and WebKit never finished the next.
- The licences of the app's packages have to be read when one is added, and their releases followed by hand: no job does it.

## References

- Work item 587, with the advisor session's rulings of 2026-12-24, and the owner's on roadmap item 580.
- `.context/plans/brigade-board-web-app.md`, sections 6.1 to 6.3; `server/app/README.md`; `server/app/src/shapes.ts`.
- [ADR 0055](0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md), [ADR 0057](0057-keep-each-teams-board-in-a-file-beside-the-log.md), [Security, section 23](../security.md#23-the-board-in-a-browser), [Run the server](../project-owner/server/run-the-server.md#memory-and-ports).
