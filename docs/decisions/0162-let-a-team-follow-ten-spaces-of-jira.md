# 0162. Let a team follow ten spaces of Jira

- **Status:** Accepted
- **Date:** 2027-01-02
- **Supersedes:** none

## Context

A team could bring one space of Jira. Many teams work in two or more: one for the app, one for what runs it. Two things had to be settled: how several come, and how many.

That a whole Jira does not come, as a whole workspace of Trello can (ADR 0147), is given. Brigade's account at Atlassian can open every space that is open to the company, and Brigade reads only one that gave a code (ADR 0148).

What a space costs is not what a board of Trello costs. Jira counts what a program asks by the hour, for all teams on the server together. A space whose versions are releases here takes one question a minute of its own, because a version that comes out
moves no time of the space. And each space is read whole once a day, and after each start of the server.

## Decision

- **Each space comes by itself:** a code of its own, a look of its own and one press. A code that was found does not count for the next space. A key whose space is here already is answered with that, and nothing is asked of Jira for it.
- **A team follows ten spaces of Jira at most.** The server says how many, and refuses one more. A team still follows 100 boards of Trello.
- **The whole server reads one space whole at a time.** What is read for somebody who looks at a page does not wait for that.
- **The first space keeps its numbers, and the ones after it get new ones.** The key says which work item is which, and is shown whole everywhere.
- **An issue that goes to another space of the same team stays the work item that it was.** It gets its new key, is found by the old one too, and its history says where it went. Of a space that gave no code neither the name nor anything else is said.

## Alternatives considered

- **100, as at Trello.** It lost because the questions for the versions alone would be 6,000 an hour for one team, and because nobody has measured how Jira takes that.
- **No limit, and a bound on what all spaces together hold.** It lost for now because such a bound refuses a team for what other teams brought, which nobody in the team could see or change.
- **One code for several spaces.** Fewer steps. It lost because the code says that somebody who looks after *that* space wants it here, and spaces of one company have different people.

## Evidence

Measured on 2027-01-02 on a developer's Mac, with a stand-in for Jira and 10,000 made-up issues in a space:

- While a space is read whole, its answers take 64 MiB at most, and about three times that again while they are taken apart: about 250 MiB for the largest space that can come. Hence one at a time.
- Between two readings the server keeps about 2.5 kB for each issue, a finished one too: 25 MiB for ten spaces of 1,000 issues, and 250 MiB for ten of 10,000.

The allowance of 65,000 points an hour is from Atlassian's pages. Whether it holds for our account they do not say. At a real Jira nothing was measured with more than two spaces.

## Consequences

The server of a few teams carries ten spaces each without a thought. **Several teams with ten spaces of 10,000 issues each are not covered:** nothing bounds the sum, and at 250 MiB a team a small machine runs out of memory. Before ten is raised, that sum is to be measured and bounded, and so is
what Jira takes in an hour.

After a start the spaces come back in step one after another. With ten large ones the last waits some minutes, and its page says since when it was read.

## References

- Work item 839.
- [ADR 0130](0130-number-work-made-here-far-above-the-cards.md), [ADR 0147](0147-follow-a-whole-trello-workspace-and-let-a-later-board-wait.md), [ADR 0148](0148-let-brigade-into-a-space-of-jira-by-a-code-in-its-description.md) and [ADR 0159](0159-write-a-spaces-changes-to-jira-after-a-yes-of-its-own.md).
- [Features in trial](../team-admin/configure/features-in-trial.md#several-spaces), [`docs/security.md`](../security.md), section 23, and `.context/plans/jira-sync.md`, section 5 and step 10.
