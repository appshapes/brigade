# 0078. Keep with the server what a person has put away of what is said once

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

Somebody who opens the board's app for the first time is told a few things: what the board is, and the three things that make the app quick, the command menu, the keys and the stars. Work item 619 asks that each is shown once, where the person first needs it, and that what was put away stays away on another device too.

The browser's own store does not reach another device. The board itself is a folder of files on every member's machine. The server already keeps one thing of a person that is nobody else's, their stars ([ADR 0072](0072-keep-what-a-person-starred-with-the-server-beside-their-sign-in.md)).

## Decision

1. **What a person put away is in the server's own record of who may open a team's board**, beside their stars and by the same rules: nobody else is shown it, the team's owner included, and it ends with the person's last account in the team. Of two persons who turn out to be one, what either put away is away.
2. **It is one of four words**: `welcome`, `menu`, `keys`, `stars`. Any other is refused, so the record holds nothing that a person wrote. A new one is a change of the server.
3. **The request `put-away` adds one word, and none takes one back.** `me` has the list of each team. The welcome is a team's own. The other three are about the app: put away in one team, they are away in each team that the person is in with that one.
4. **When one is due is counted in the browser**, and the server is told none of it: a quick way is said the third time that the long one is taken, at most one a day, never beside the welcome and never over a work item that is open. A browser shows each on one day only, whether it was put away or not. Whoever uses the quick way puts its hint away by that. A filter is counted under a mark that holds none of its words.
5. **The three are found again with the list of keys**, which the account's menu and `?` open.

## Alternatives considered

- **The browser's own store alone.** It needs nothing on the server, and says everything again on a phone, on a second machine and in each private window.
- **The counts on the server too.** A hint would come at the third time over all of a person's devices. The server would then keep how somebody uses the app, for a hint that comes a day earlier.
- **A tour on the first day.** Everything is said at once, to somebody who needs none of it yet, and has to be clicked through.

## Evidence

None measured. When each is due is a guess, set so that it can be changed in one place (`src/core/once.ts`), and tried by QA with somebody who has not seen the app.

## Consequences

- A hint that was put away does not come back, on any device, for as long as the person is in the team where they put it away. In a browser that is new to a person, one that they never put away can be said again.
- Whoever runs the server can read in the data directory which of the four a person put away.
- The log is never cut, as ADR 0072 says of the stars.

## References

Work item 619. `server/crates/brigade-core/src/access.rs` has the rule, `server/app/src/core/once.ts` the counts.
