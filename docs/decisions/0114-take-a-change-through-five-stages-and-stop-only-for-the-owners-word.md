# 0114. Take a change through five stages, and stop only for the owner's word

- **Status:** Accepted; superseded in part by 0122
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

How work lands, how a release is cut and how members and operators update were each written down, in different places.
Nothing said how one leads to the next, and how the team's own production server is updated was in one session's notes.
The owner asked for one procedure, driven by agents, from finished work to a customer's install (work item 746). Two of its
stages were new that day: a development server (ADR 0111) and one release for the plugin, the server and its app (ADR 0110).

## Decision

A change passes five stages: on `master`, on development, in a release, on production, at a customer. One rule file, which
every session loads, says for each what moves a change on, which session does it, what is checked, what goes on the board
and what happens when it fails. Every step is a command or a script of the repository.

A session stops only where the owner's word is needed: a release; an update of production, or going back there;
releasing over a red or a missing CI run; a deploy to a hosted Supabase project; moving the oldest server we promise to
work with; writing to a customer by name. The word is a decision on the board that names what it allows. The script that
updates a server takes one form of question for each act, word for word, and refuses anything but that person's plain
yes that still stands, where the operator's file names a person. A yes serves
once; the server's machine keeps the record.

That script is every operator's. Which server it updates is in a file outside the repository.

## Alternatives considered

- **Production following each release by itself, as development follows `master`.** Its board and messages are the
  team's real ones, and a way back later can lose what was written since. The owner keeps the word for each update.
- **Releases without the owner's word, once CI and development are green.** Offered to the owner, who turned it down.
- **A page that retells each step.** The steps stand on the pages of their subjects already, and a second copy goes stale.
- **A script for our server alone.** The two sample setups differ in five paths, the kind of unit and `sudo`, which is a
  file of ten lines.

## Evidence

2026-12-29, in a container with systemd, with the released servers 0.18.0 and 0.19.0: an update and the way back, with
system units and, in a first version, with a user's own; a new version that ends at once; one that also spoils the data
directory; a download that is not what its checksum says; the updating unit stopped while the server was down; two
updates at once; a binary that cannot be placed. Each ended with a server that answers, and a team made at the start was
still on it. Reviews of earlier versions of the script had ended in a server on an empty directory, and in a decision
taken for the owner's yes that was none. A copy that does not unpack is tried by a test alone: it ends with no server,
which the script says, and with the data in place. Not run on the team's production server, which was down that day.

## Consequences

The owner is asked in one form, and what they allowed can be read later. An update costs the space of a copy and of a
binary each time, because the script removes nothing. A server that is not a systemd unit is updated by hand, as before.

## References

Work item 746; decisions `746 c41774c2` (the list), `Brigade 92886a95`, `Brigade 4583b62a` and `Brigade 33584a47`; ADRs
0015, 0095, 0110, 0111, 0112; [Releasing](../agent/repository/releasing.md).
