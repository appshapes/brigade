# 0075. Ask the owner about a promise of the security page, never about its wording

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

`docs/security.md` is the one place that tells whoever runs a team what Brigade does not protect. Until this decision
`conventions.md` had a session ask its user about any change to the page, `documentation.md` said that its sentences
are never rewritten, and from 2026-12-24 the session that led the work held it more strictly than either: no word
went in that the owner had not agreed. So work that was built and tested stopped before it landed, for a sentence.

The owner asked on 2026-12-25 whether this was more drag than value.

## Decision

The owner is asked about a behaviour that makes a promise of the page weaker or accepts a new risk, unless a ruling
of his already says so: who can read, keep or do something; how long it stays; what a session may do without its
user. He is asked once, before the build, and never about a sentence.

Every other wording is a session's, and lands in the commit that changes the behaviour. The landing comment quotes
each sentence that was removed or weakened with the ruling behind it, or says "none". A review reads the removed
lines first. When a sentence was untrue and the true one promises less, the behaviour behind it is a question for him.

Section 19 says as a principle what it said as a list of verbs: "A forged change can do to the board whatever a
member can, under any name."

## Alternatives considered

- **The same rule, with the list of verbs kept in section 19.** Each new field of the board asked for the page again:
  the questions of work items 579, 609 and 610 were all about that one sentence.
- **The page is a session's altogether,** and the owner hears of a weaker promise after it landed. A risk would then be
  accepted by whoever built it.
- **As it was:** every change is asked. The evidence below is why it lost.

## Evidence

Read from git and the board on 2026-12-25, for the time from 2026-12-13 on:

- The page changed in 16 commits, 247 lines added and 61 removed (`git log --numstat`, merges left out). Work items
  584 to 588 added 164 of them with no question about their wording; the stops fell on the smallest edits.
- Eight questions went to the owner. Three were about something that is his to decide, five about words alone. None
  of the five changed a build or caught a fault.
- The sentences that were wrong were found by reviews (commit 64cefe73 of 2026-11-14, and e9fd9c1a). The fault of work item 613, a
  person's words sent under another's name, was found by a test.
- Not measured: how long each stop held work up.

## Consequences

Work no longer waits for a sentence, and the page changes with the code it describes.

One thing can go wrong that could not before: a change weakens something, the same session rewrites the sentence to
fit, and page and code agree, so that whoever compares the two finds nothing. What catches it is the removed line,
which the landing comment has to quote and the review reads first. If a promise is found to have become weaker with
no ruling behind it, this decision is to be looked at again.

## References

Work item 614, which carried the decision, and the owner's ruling there. The rule: `docs/agent/repository/conventions.md`;
`docs/agent/repository/documentation.md`; `.claude/agents/reviewer.md`. The page: `docs/security.md`, sections 19 and 23.
