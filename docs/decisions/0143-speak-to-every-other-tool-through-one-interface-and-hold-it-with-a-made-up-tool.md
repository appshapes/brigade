# 0143. Speak to every other tool through one interface, and hold it with a made-up tool

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A team's Trello board is on its Brigade Board and stays in step (ADRs 0126, 0127 and 0138), and its Jira project is to come (roadmap item 754). The code that follows a board knew Trello by name: its addresses, its numbers for a card's place, that only members of a board write on it, that a card can go to any list, that an answer which was lost is found by the account's own history.
Jira does each of these otherwise. Its module is built by another session at the same time, so the line between what is a tool's and what is ours had to stand before either was done.

## Decision

- **What the sync asks of a tool, and what a tool answers, goes through one interface:** the trait `There` in `server/crates/brigade-server/src/tool.rs` for what is asked, and the types in `server/crates/brigade-connect/src/source.rs` for what is handed over. A tool is a module behind it. Which connection is whose is looked up there by the tool's key.
- **A tool says what is so there, and the general part says what comes of it here.** So a tool tells of a comment or a file that it stays, and why, of a list what it is for, of a card by which ways it can go, and each of these is none or empty for Trello, which has nothing of the kind. Whatever text a tool hands over is looked through for passwords in the general part, and no module does it itself.
- **A second, made-up tool stands beside Trello in the server's tests** (`server/crates/brigade-server/src/trello/slate.rs`) and does what Trello does not: it names only what changed, opens only some ways, takes a change apart into requests that wait for one another, never calls, and finds a card whose answer was lost by a mark. The follower's own tests run with both. It is in no build that ships.
- **What is kept of a Trello board does not change.** A part that only another tool has goes into a print only where there is one.

## Alternatives considered

- **Build Jira first and take the common part out afterwards.** Lost: two sessions would have changed the same files at once, and what is common would have been guessed from Trello until then.
- **Write a follower for each tool.** Lost: the hard part is the same for both, which is that nothing comes twice, nothing is lost and the later change holds, and it would have been written and mended twice.
- **Let Jira's module be the second user that proves the line.** Lost: it comes weeks later, asks a real company's server or a stand-in of its own, and a red test would not say on which side the fault is.
- **Put all that Jira will need into the interface now.** Lost: what nothing uses cannot be held by a test. What a refusal was for, what is yet to be read of a board and Jira's own switch come with its module.

## Evidence

2027-01-01, on a developer's Mac:
- The follower's tests pass with both tools: 37 of them run at Trello and at the made-up one, and six more hold what the made-up tool alone does.
- The made-up tool found what reading had not. A look at one card gave back the moment from which it was asked, and the next one asked from a minute before that, so with each change that went there the search would have gone back further.

## Consequences

- A tool is a module with its own client, its own words and one line in `tool.rs`. The pages, the switch and the way in are still Trello's.
- A test of the follower that should hold for every tool names both, and one that is about Trello's own ways stays with Trello.
- The made-up tool has to be kept in step with the interface, as a tool that ships would.
- We would look at it again if a tool came that hands over no board at all, or that several connections of one team speak to.

## References

- Work items 831, 793 and 833; `.context/plans/jira-sync.md`, sections 10 and 11.
- ADRs 0126, 0127 and 0138.
