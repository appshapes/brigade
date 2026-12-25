# 0079. Keep what is not sent in the browser, and say what went wrong by a reference

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

When there was no board to show, the app said so in one bare sentence. What somebody was writing lived in the tab: a crash or a closed tab took it, and the page asked them to copy it first. Whoever a team had let go read "You are signed out here", signed in, and read it again. A fault of the server said that something went wrong, and nobody who runs the server could find which. A wrong address of the server answered a browser with a line of JSON.

## Decision

1. **What somebody writes and has not sent is kept in the browser's storage until it is sent.** It survives a closed tab and a restart, and a crash of the whole browser but for the last seconds, which some browsers write to the disk later. It goes when it is sent or put away, when its person signs out in that browser, and after 30 days. Nobody else who signs in there is shown it, and it is sent in nobody else's name. This is the owner's ruling.
2. **The server remembers for 30 days whom a team let go**, whatever ended their membership: a hash of the account and the time, with the team. It uses it for one thing, to tell that account, once it is signed in, that it is not in the team any more, and the team's name. The browser of such an account stays signed in, and is let in to nothing.
3. **A fault has a reference**, eight letters and digits made by chance. The page has it as small print, and the server's log has it with what broke. It says nothing of the person or of the board.
4. **A page of the app that breaks tells the server where**: the kind of the error, the place in the script and the build, and nothing else. The server takes the kind from a list of its own, and writes no other word of what it is sent, at most three such lines of one account in a minute and thirty in all.
5. **A browser is answered with a page at any address of the server** that leads to nothing, with the status 404 as before. What is asked for under `/v1/`, or without a wish for HTML, is answered as the frozen contract says.
6. **Every page for what goes wrong is in one list** (`server/app/src/door/wrong.ts`), which the app and the pages before it share, and its tone is written there once.

## Alternatives considered

- **Keep the text in the tab**, as before. It is the smaller promise, and it breaks where the promise matters: a crash.
- **Keep it on the server.** It would be there on every machine, and whoever runs the server could read what nobody had sent.
- **Tell every signed-in account at a team's address whether there is such a team.** An address would then be a question that anybody could ask.
- **A trace, or the message, with the fault.** Both can hold what is on the board.
- **A page for every address, `/v1/` too.** The contract is frozen, and its clients read JSON.

## Evidence

- `server/app/test/wrong.test.ts` comes to every page in three browsers, `server/app/test/drafts.test.ts` holds how long a text stays and whose it is, and `server/crates/brigade-server/tests/app.rs` holds what the server says to whom.

## Consequences

- Whoever can read the profile of a browser can read what its person has not sent, for as long as it is kept. Signing out deletes it.
- What was written in one browser is not in another.
- The data directory says for 30 days that an account was in a team, after the team let it go. It holds what was once written to it for longer, as before.

## References

Work items 618 and 620. [ADR 0073](0073-let-the-server-hold-that-a-page-is-its-accounts.md). [ADR 0077](0077-draw-the-providers-buttons-by-their-rules-from-our-own-server.md). [Security, section 23](../security.md#23-the-board-in-a-browser).
