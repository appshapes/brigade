# 0072. Keep what a person starred with the server, beside their sign-in

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

In the board's app a person stars a work item, a roadmap item or the board with a filter, and finds it in the side bar. Work item 597 kept them in the browser's own store, which no release has. So they are not in the person's other browser, and they stay behind in a browser whose person is let in no more.

The board itself is a folder of files on the machine of every member of the team ([ADR 0056](0056-exchange-the-board-as-a-union-of-change-files-by-position.md)). What stands in it, everybody's sessions read. What one person comes back to is nobody else's.

The server already knows who is signed in, and lets go of an account the moment it may not open the team's board any more ([ADR 0060](0060-let-a-person-in-by-a-one-time-link-and-an-account.md)).

## Decision

1. **The stars are in the server's own record of who may open a team's board**, for each team by the person: at most 50, in the person's own order. No file of the board has them, no member's machine is given them, and nobody else is shown them, the team's owner included.
2. **They end with the person's last account in the team**, by the rule that ends the account: removed by the owner, or with nothing left that lets them in. Whoever is let in again begins with none. Two persons who turn out to be one have the stars of both, which can be more than 50, and star another once there is room.
3. **A star is an address within the team's board**, `board/<id>`, `roadmap/<id>` or `board?<filter>`. The server keeps the text and does not read it. What it is called is the board's to say, and is asked of the board each time.
4. **One request changes one star**: `star` puts one at a place or takes it away, and answers with the list. `me` has the list of each team.

## Alternatives considered

- **A file of the board.** It needs nothing new, and gives each person's stars to every member's machine and to every session that reads the folder.
- **The browser's own store, as before.** Nothing to keep on the server, and none of the two things that were asked for: the stars in another browser, and none left behind.
- **The whole list in one request.** Shorter, and of two browsers that change it at once the later takes away what the earlier added.
- **A list for each account.** A person can sign in with a Google and with a Microsoft account, and would find another side bar with each.

## Evidence

None measured. The rules are held by tests of the server: a person's stars in two browsers and over a restart of the server, nobody else's sight of them, their end with the account, and the join of two persons.

## Consequences

- The stars are there in each browser that a person signs in to, and go when the person does.
- Whoever runs the server can read them in the data directory. A filter has the words that the person typed.
- The server's log is never cut. A star that was taken away, and those of a person who is out, are in no answer and in no state any more, and what was once written to the log stays in it, as the name and the address of an account do. We would come back to this if the log is ever cut.
- When they last looked, and which comments they have seen, are still in the browser alone. If that has to follow the person too, it is this record that takes it.

## References

Work item 600, and the ruling on it. `server/crates/brigade-core/src/access.rs` has the rule.
