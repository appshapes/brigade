# 0089. Tell a person of the work they were given, once for each command

- **Status:** Accepted; superseded in part by 0090
- **Date:** 2026-12-27
- **Supersedes:** [0087](0087-let-a-comment-be-for-somebody.md) in part: what counts toward the ten comments a day

## Context

A person was asked a question and heard of it, by Slack or mail where they subscribed, or else at a session of theirs. Since ADR 0087 they hear of a comment
that is for them, too. When a work item was assigned to them, or was made to wait on them, nobody told them: it stood on their Home among the rest, or on
the board of their own machine, until they looked. By the owner's decision of 2026-12-27 (`638 9db19053`) they are told of these two as well.

## Decision

- **Who is told.** Whoever a session assigns a work item to (`brigade work-item assign --to`, `add --to`), and whoever it makes one wait on
  (`waits --to`, or a decision's `next:`) that did not wait on them for that before. The way is a question's: their own recipients through the
  team's gateway, or else a session of theirs. The command prints which, or that nobody was told and why.
- **Who is not.** Nobody is told of what they did themselves: by their own session, or by a decision of theirs that somebody else wrote down. Nor of what was
  so already, of what was taken from them, or of a work item that has ended. A label that several people go by is no one of them: nobody is told, the command says so, and
  in the app it is new to each.
- **Once for each command.** `assign` takes several numbers, up to 100, and is refused as a whole when one of them is no work item. When one of them cannot be written, the call fails and says where it stopped, and the person hears of those before it. The person gets one message with how many, and
  the first twenty by number and title. The skill has a session name them together. Two commands send two messages.
- **What is sent** is who did it, the numbers and titles, and what is waited for. No description and no comment goes with it.
- **In the app** nothing is sent. It stands on that person's Home, as does what a session gave them.
- **New until it is opened.** The server's row of a work item on the lists says what somebody else gave each person with it, and by which change. Home shows a dot
  there, puts what is new in "Your work" first, and counts it. What was opened is kept by the browser, as for comments. A browser that never
  marked this before begins at its last look at Home, and one that is new to the person a week back. For as long as anything on the work item makes it wait on them for the same, they were asked once.
- **The ten comments a day** that a person is given (ADR 0087) are those that others write for them. What a person leaves for themselves counts for nothing: others' ten
  do not refuse it, and it keeps nobody from writing. The limit is there against a flood from others, and the owner uses notes to himself for his own follow-ups.

There is no switch. A session does this when its user asks for it, the person who is told can say how with their own subscription, and one who neither subscribed
nor has a session gets nothing.

## Alternatives considered

- **Gather for some minutes, and send one message for all.** Lost: the command could not say how the person was told, somebody's machine would have to stay awake to send it,
  and one that is closed would send nothing.
- **Send from the server.** Lost: a team without a Brigade server would have none of it, and what a session does would be told by two ways.
- **Tell of what is done in the app.** Lost, as in ADR 0087: whoever is on Home sees it, and the app sends nothing.
- **A field in the board's files for who gave it.** Not needed: every change says who wrote it already.
- **Everything given and never opened as new, in every browser.** Lost: the first look in another browser would mark the work of years.

## Consequences

- Neither frozen contract changed, and nothing new is written in the board's files. Only the server works out what was given, so there is no second copy of that rule in Go.
- `docs/security.md`, section 19, names the third thing that a session sends of the board, with what it holds.
- A session that assigns with several commands sends as many messages.
- A change that reaches the board late, from a machine that was offline, is new by its own time: in a browser that began to mark later than that, it is not marked.
- An older plugin assigns and tells nobody, and an older server marks nothing.

## References

- Work item 640; the owner's decisions `638 9db19053` and `639 e8258050`; the designer's words of 2026-12-27 on 639.
- ADRs 0071, 0078 and 0087.
- `internal/harness/commands/workitem_told.go`, `server/crates/brigade-board/src/given.rs`, `server/app/src/core/given.ts`.
