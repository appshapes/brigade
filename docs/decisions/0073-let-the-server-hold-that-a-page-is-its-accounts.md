# 0073. Let the server hold that a page is its account's

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

The board's app signs somebody in with a cookie that scripts cannot read. The cookie is the whole browser's: when somebody
else signs in in another tab, every open tab sends the new one from then on. The server signed each act rightly, with
whoever the cookie named. The page that sent it could still be the first person's, with their name on it and with what they
had written and not sent, and nothing in the request said so.

The app was built to keep what somebody wrote through a sign-out, so that they find it when they come back. The two together
let the first person's words go to the board under the second person's name.

## Decision

Every request a page of the app makes says whose page it is: the header `Brigade-Account`, with the id of the account that
`me` gave when the page was loaded. The server refuses the request as `unauthenticated` when the cookie is another
account's. `me` alone is asked without it, because that is how a page learns its account, and so are the requests that come
before there is one: the providers, and a link looked at or refused.

A page never changes from one account to another. It stays signed out until the account it began with is back. The tabs tell
each other who has signed in and who has signed out, by the account's id: that decides what is in sight, and never what may
be done.

## Alternatives considered

- **The tab finds out by itself**, by asking `me` before an act or by hearing the other tabs. Between the question and the
  act the cookie can change, and a tab that was frozen, or that a browser brought back, has heard nothing. It is how the app
  was built until now.
- **The cookie's own value in the page**, compared at each request. Scripts cannot read the cookie, on purpose.
- **Drop what somebody wrote at every sign-out.** It ends the case and loses the words of everybody whose sign-in ran out,
  which is by far the more common one. A sign-out that a person asks for does delete them.
- **Refuse every request without the header.** The page asks for the board in the same moment as for `me`, so that the board
  does not wait for it, and the server's sign-in pages know no account at first. A request without the header names nobody
  and is served as before.

## Evidence

On the built server, 2026-12-24, in Chromium, WebKit and Firefox: the first person's words went to the board as the second
person's in 6 of 6 tries before, in 0 of 6 after. Tests hold it on the stand-in and on the built server
(`server/app/test/app.test.ts`, `server/app/test/server.test.ts`, `server/crates/brigade-server/tests/app.rs`), and each part
of the mend makes one of them fail when it is taken away.

## Consequences

One more reading of the session at each request that carries the header; it writes nothing. Somebody with two accounts in one
team is two accounts to a page, so a text begun under one is not shown under the other. A new kind of request has to go
through `core/ask.ts`, or `plain.js` on the server's own pages, which is where the header is set. What the tabs tell each
other can be late or lost without an act going out in the wrong name.

## References

Work item 613; `docs/security.md`, "What the browser holds"; the rule in `server/app/README.md`; ADR 0063 (the app).
