# 0163. Send texts to Jira in its form, and new work by a second yes

- **Status:** Accepted
- **Date:** 2027-01-02
- **Supersedes:** none

## Context

By ADR 0159 a comment, a move, an end and an opening again that are made here go to Jira, after an owner's yes for that space. The owner said that the rest goes as well, in both directions (decision `754 53c3fb3a`): the title, the description, the tags, who has it, the place in its list, and work that is made here.

Jira differs from Trello in what this needs:

- A text there is no Markdown. It is a tree of nodes, which can hold what Markdown cannot, such as a panel or a mention. Jira refuses a whole text for one node that stands where it may not.
- To assign, to rank and to make a work item are rights of their own. Somebody can be one whom Jira does not let have work in a space.
- A new work item there is of a type, and a type can need fields that Brigade has nothing for.
- Labels have no list of their own for each space. Any word becomes one when it is first used.
- Jira has no way to say "make this once". When its answer is lost, nobody knows whether the issue is there.

## Decision

- **A text goes in Jira's form,** made from the Markdown that the board's app shows. What Markdown has no node for stays the words that were written. No text from here mentions anybody, or makes Jira load what is behind a link.
- **A description goes only when the one from Jira came here whole.** Where something of it could not be shown here, such as a panel, a change here would take that away there. So it stays here, and the work item says why.
- **Where both sides changed a title or a text, both stand side by side here** until somebody settles it, as for Trello. Jira's history says what stood there before, so nothing is lost that somebody wrote in the moment before ours took its place. The history is asked for by field: title, description, who has it. Never for comments or files, because Jira keeps there what a deleted comment said.
- **What can be refused by itself is a request by itself:** the texts, the person, the labels, the step, the place. So a person whom Jira does not let have the work holds back no title. The step goes after the rest, and the place after the step, and not at all where the step was refused.
- **A tag goes when it is a label in that space already.** No label is made, as at Trello. The tag that stands for the type never goes.
- **New work goes there by a second yes of the owner, or one by one,** as at Trello (ADR 0138). It becomes one type, which the owner chooses. "Task" is proposed where there is one that can be chosen. A type that needs a field that Brigade does not have can be seen there and not chosen, with what it needs. To choose another type turns nothing on.
- **A new issue has a mark of ours,** letters and digits made by chance, in a property of it that no page of Jira shows. After a lost answer the server looks for that mark among what its own account made lately. That it finds none is never taken for "it was not made", because Jira's search can be behind: the work item then asks a person to look. It is made with its title and its text alone, and the rest goes to it once it is there, so that nothing else can have Jira refuse it.
- **Without the right to assign or to rank,** that part alone stays here, and the page of the space says so once, where the right to assign is missing. Without the right to make one, new work waits here.
- **The operator's line `write_back` is gone,** as ADR 0159 said it would be once this is there. Whether anything can go is in the rights of the server's id, and the yes is the owner's alone. A file that still has the line is read as before, and the server says that it does nothing.
- **Never:** ticks, dates, priority, security levels, which epic or version an issue is in, and that a version is released.

## Alternatives considered

- **Send the description always.** Lost: whoever mends a word here would delete a panel or a mention there that they never saw.
- **Jira's older form of a text, which takes signs.** Lost: what came back could not be told from a change that somebody made.
- **Make a label that is not there.** Lost: the whole site would get each tag of the team as a word that is offered to everybody.
- **Fill in what a type needs with something.** Lost: what is true is for a person to say.
- **Ask Jira first whom it lets have work.** Lost: a list of them named fewer than Jira took at the made-up site. So it is tried, and a refusal says it.
- **Ask for the whole history.** Lost, for what it keeps of comments.

## Evidence

2027-01-02, at a made-up site of Jira, through its interface and with a person's account: a text with headings, marks, nested lists, code, a quote, a table and ticks came back as it was sent. Which nodes Jira refuses within which others. A new issue was found by its mark 0.6 and 2.6 seconds after the answer. The answers to a person whom Jira does not let have the work, to a label that is not there and to each kind of rank.

Against a stand-in that answers as Jira was seen to: each change goes once, also where an answer was lost; a new work item gets one issue; a change on both sides stands side by side; what is refused stays here with its reason and holds back nothing else; texts made by chance go there and come back the same.

**Not seen yet:** these writes by Brigade's own account at a real Jira.

## Consequences

- An owner who said yes to the first half is asked nothing again, because no release offers that yes before this is there too (ADR 0159).
- Each change of a title, a text, a person or a label can be a mail of its own in Jira.
- `jira/tree.rs` and `jira/text.rs` are two halves of one thing: whoever changes one holds it against the other.
- A label that only other spaces have stays here, though Jira would offer it there.
- We would look at it again when a team's spaces mostly need a field on a new work item: then the owner could say once what stands in it.

## References

- Work items 754 and 838, decisions `754 079f0f71` and `754 53c3fb3a`; `.context/plans/jira-sync.md`, sections 2.3, 6 and 10.3.
- ADRs 0131, 0138 and 0159.
- `server/crates/brigade-connect/src/jira/tree.rs`, `server/crates/brigade-connect/src/jira/writes.rs`, `server/crates/brigade-connect/src/made.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser).
