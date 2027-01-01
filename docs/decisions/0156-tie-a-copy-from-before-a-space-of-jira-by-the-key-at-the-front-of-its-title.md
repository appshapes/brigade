# 0156. Tie a copy from before a space of Jira by the key at the front of its title

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A team can have copied its space of Jira onto the board by a script, before Brigade could bring one. Each copy is a work item like any other: it has the key of its issue at the front of its title, as in "KEY-41: Ferry times are wrong", and nothing else in it says where it is from. When the owner then brings the space, each issue would come as a new work item beside its copy.

What is known of such scripts: they write the key and the title, in place of more than one space a single one; a title that is too long is cut with "…" behind it; the text begins with lines of the script's own, so it is never equal to Jira's; comments were not copied, or were copied by somebody else's script; epics were added as roadmap items with the same key in front; and work items have the tag `jira`.

A work item that is tied to an issue takes Jira's words from then on. So a wrong tie writes over somebody's work, and a missing one makes a second work item.

## Decision

- **A copy is known by the key at the front of its title, and by nothing else.** The forms are `KEY-41: Title`, `KEY-41 Title` and `[KEY-41] Title`, where KEY is the key of the space that the owner brings. A key anywhere else in a title or a text counts for nothing.
- **A copy is tied by itself when it is the only one with that key and its title is the issue's.** Capitals and spaces do not count. A title that was cut at the board's limit is held against as much of Jira's. An open work item goes before one that has ended.
- **What is not clear is not tied, and its issue stays in Jira.** That is an issue whose copy has another title, and one with more than one copy. As a new work item it would be here twice. The look names each, with the copies that it means. The owner ticks the copies with another title that are the same work, and those are tied too. Of several copies with one key somebody ends the others or takes the key off their titles, and looks again.
- **Once tied, Jira's words hold:** title without the key, text, list and assignee. What is the team's stays: the number, the comments, the tags but for the script's `jira`, and the place under a roadmap item. The title and the text from before are in the work item's history, and the look says all of it before the press.
- **A comment of Jira's that stands on the copy already does not come again,** and the look says how many those are. In front of its words a copy can have who wrote it, when, or the tool's name, and nothing else: an answer of the team's own that ends in the same words is no copy. When such a comment is changed in Jira later, the copy stays as it is, as long as it has at least half of the words.
- **A copy whose issue was finished long ago ends here** as the owner chose for that status under "What ends in Jira". Such issues do not come otherwise. For those few alone the server asks Jira for the title, and never for one that only some may read. A copy that has ended here while its issue goes on is open again.
- **A copy goes into the releases of its issue's versions, and stays in its project.** One that is in another project of the team is then in a release of the space's project too, which the board allows, as it does for any work that ships in two places.
- **Roadmap items that were made from epics are counted and not touched.** A copy whose issue cannot come is counted, and stays as it is.
- **What stays out is not written down.** The server sees it each time from the board: an issue that is not here, and whose key stands at the front of a title here, stays out. It is settled on the page Jira, where an owner ticks or looks again. Only the ids that an owner ticked are kept with the space. A tick holds for the title that the copy had when the owner saw it: one that somebody renamed before the press is not tied.

The session that leads the work decided these; the owner of the project can overrule them.

## Alternatives considered

- **Hold the texts against each other as well.** A script's copy never has Jira's text, so nothing would be tied.
- **Tie also where the title differs, because the key is the same.** A key at the front of a title can be somebody's note on other work, and the tie would write over it. The owner can say it with one tick, and sees both titles there.
- **Bring an issue whose copy is not clear as a new work item.** The done criterion of the work is that none comes twice, and a second work item is harder to take back than one that waits.
- **Look for the sentences that a script wrote into the texts.** They belong to one script, and the next has others.
- **Leave the team's title and text, and tie the rest.** The next change in Jira would write over them without a word.
- **Keep a list of what stayed out.** It would say what was so at the press. Somebody ends a copy a day later, and the list is wrong.

## Evidence

Tests on made-up boards and a made-up space hold each point (`server/crates/brigade-connect/tests/copies.rs`). A second press writes nothing, and a reading right after the press finds nothing to write. No space that a team really copied was read for this: what the scripts write is as the session that builds the sync reported it.

## Consequences

A copy whose key somebody took out of the title is not found, and its issue comes as a second work item; the look says so beforehand. A tag that a script made of the type stays when the type in Jira is another by now, because nothing tells it from a tag of the team's own.

An issue that somebody adds in Jira later stays out as well when its key stands at the front of a title here. That is the same case, and the page Jira names it.

## References

Work item 836 and decisions `836 f500fd14` and `836 f5cc7880` on it; [the plan of the sync](../../.context/plans/jira-sync.md), section 11, step 7; ADR [0148](0148-let-brigade-into-a-space-of-jira-by-a-code-in-its-description.md); [A space from Jira](../team-admin/configure/features-in-trial.md#a-space-from-jira).
