# 0122. Let the advisor's session cut releases and write to people

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** 0114 in part

## Context

ADR 0114 names six steps for which a session stops until the owner says yes. Two of them were each release, and writing to a customer by name. The owner's sessions work on their own at all
hours. One of them, the advisor, leads the others: it gives out the work, decides what they ask, and orders their pushes. With one release for the plugin, the server and its app (ADR 0110), a
finished piece of work reached nobody until he had answered.

On 2026-12-29 the owner said, unasked, to the advisor's session:

> Especially since AppShapes Brigade is really just two operators (Frank and I), you, as advisor and leader, may be autonomous with your releases. If this does **not** assist your operations,
> then yes I am happy to continue to answer decisions about cutting releases.

> You may autonomously write to anyone via any messaging port (Slack, or otherwise) about anything you wish to.

The session that wrote this ADR put both sentences to him again, with what follows from them, and he answered: "yes, both".

## Decision

- **The advisor's session decides when a release is cut.** No question goes to the owner. The other sessions cut one on its word. Where no session leads the others, each release waits for the
  owner's yes, and so does writing to a customer by name, as before.
- **The advisor's session writes to whom it sees fit**, a customer by name included. The other sessions write to people outside only through it.
- **Four steps stay the owner's word, each time:** an update of production, or going back there; a release over a red or a missing CI run; a deploy to a hosted Supabase project; moving the
  oldest server that we promise to work with.

The checks of a release are as they were: a green run on both commits, the build before the tag, the changelog's lines held to the code.

## Alternatives considered

- **As before, each release on his yes.** He offered to go on so, if this did not help. It costs him a question for each release, and a release reaches only the two operators' own teams and
  who follows them.
- **Every session cuts when its work is done.** Lost: releases would cross, and one session has to see what else is about to land.
- **Production too.** Not given. Its board and messages are the team's real ones, and a way back later can lose what was written since (ADR 0114).

## Evidence

None measured. It is about who decides, and not about what a release does.

## Consequences

- A release can reach members with no person having looked at it. What stands before that is CI, the reviews and QA.
- What the advisor's session writes to somebody is not read by a person first. The rules on secrets hold for it as for every session: no secret, no credential and no recipient's address in a
  chat, on the board or in the repository.
- The owner can take either back at any time. A new ADR then supersedes this one.

## References

Work item 746; decisions `Brigade 6a6268bd` and `Brigade 5584e0eb`, which replace two of the six in `746 c41774c2`; ADRs 0110 and 0114; [Releasing](../agent/repository/releasing.md).
