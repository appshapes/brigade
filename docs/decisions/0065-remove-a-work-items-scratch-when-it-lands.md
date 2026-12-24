# 0065. Remove a work item's scratch when it lands

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

A session that works a work item through leaves working files behind: notes, logs, screenshots, test output, a copy
of the repository, what was built inside such a copy. A project's rules say where they go, a folder git ignores, and
nothing said when they leave. So they stayed. On 2026-12-24 the owner had the scratch folders of this team's six
repositories cleared by hand, on his machine: 254 entries that summed to 16.2 GB. In one checkout 209 of 214 entries
had not changed for more than three weeks, most of them named for a work item or a card long finished. Age did not
say what could go: that checkout's five entries that had changed that month held 14.6 GB, nearly all of it two copies
of the repository made the day before with what was built inside them; and across the checkouts 45 old entries were
still named by a plan, a script, an experiment report or a session's memory, and a running session spoke for 7 more,
so each of those had to be decided by a person.

The skill `work-item-start` already carries a work item from reading it to the list for finished work, and the
session that runs it is the one that knows which files it made. The owner asked that the cleanup become part of
the workflow, and ruled on 2026-12-24 that the product's skill changes, not only this team's rule files.

## Decision

A session that works a work item through with the skill `work-item-start`, in every package, removes the scratch
it made for the work item, before it writes the landing comment.

1. **Where it is kept.** While it works, a session keeps a work item's working files in the folder the project's
   rules name for scratch, under a name that begins with the work item's number. The name helps to find them and
   makes nothing the session's that it did not make.
2. **When.** The work is finished and nothing of it is still open. The step is skipped when the user says to keep
   the files or the project's rules say so; while something is open, the scratch stays.
3. **What.** What this session made for this work item: its notes, logs, screenshots and test output that are no
   part of what the work item asked for, and a copy of the repository with what was built inside it. An entry named
   for the number that the session did not make goes only when all of these hold: it is in the folder the project's
   rules name for scratch, inside the working tree; git does not track it; its name is the work item's number
   (`<number>`, or a name that starts with `<number>-` or `<number>.`); the number has not been two work items';
   and the roster shows no other session in the project. Otherwise it stays and the comment names it. Everything
   else stays, whatever its age: another work item's, another session's, a tracked file, the project's own build
   folders, an entry the session cannot place.
4. **First what must last is moved out.** A check worth running again becomes a test or a script and is committed;
   a document a person will read goes where the project keeps its plans; a finding goes on the work item. Nothing
   may depend on a path in a scratch folder, and a note that points into what is removed is corrected.
5. **How.** Each entry by its full path, in a command of its own, with no wildcard and no variable. A git worktree
   goes through `git worktree remove`. A worktree or a clone with uncommitted or unpushed work stays, and so does
   the working tree the session runs in. A refused command is said once and not tried in another form.
6. **Others' scratch.** A session that leads others tells each at the start that its working files go at the end,
   and, once its comment is written, to remove its own. It deletes nothing of a follower that still runs, and
   nothing in a working tree that is not its own.
7. **The comment** says what of the scratch was kept, and why.

The project's own rules still come first, as in every step of the skill. This repository's rule, in
`docs/agent/repository/conventions.md`, names the folder and the name: `.ignored/<number>`.

## Alternatives considered

- **This team's rule files alone**, with the skill unchanged, since the skill defers to a project's rules. It was
  the working session's first proposal: no session of another team would start deleting files. The owner chose the
  product's skill as well, so that a team gets the step without writing a rule first.
- **A sweep by age**, as a skill or a command of its own. It is what was done by hand on 2026-12-24, and the
  measurements above say why it lost: the newest entries were the largest waste, and old entries were still
  relied on. A sweep needs a person to rule on a list every time.
- **At the close of a work item** instead of at its landing. In this repository a release closes a work item
  (ADR 0046), and whoever cuts the release did not make the scratch and cannot tell it from another session's.
- **Removal by name alone**, wherever an entry named for the number lies. It was the first wording, and the review
  of this change found what it would take with it: another session's entry in a shared working tree, a tracked
  file such as `41-design.md`, a folder `3.12` in a project with no scratch folder, and the entries of another
  work item that once had the number.
- **"That no running session made"** as the test for an entry the session did not make. It was the second wording.
  A session cannot know who made a file: in the rig's second run it read the roster three times and the file's
  times, and kept the entry because it could not rule a running session out. The test is now one the roster
  answers: is another session in the project.

## Evidence

- The cleanup of 2026-12-24, on the owner's machine, across the checkouts of the six repositories, each entry
  measured by itself: 254 entries that summed to 16.18 GB before; 8 entries and 238 MB after. 193 entries (32 MB)
  were old and named by nothing. 45 (1.54 GB) were old and still named by a plan, a script, a report or a memory,
  and 7 more (1 MB) were spoken for by a running session. 9 had changed in December and held 14.61 GB, of which
  14.38 GB was in the two entries that held copies of the repository made for work items 581 and 582, with what
  was built inside them.
- The owner's other team made the same change on 2026-12-20 to the skill that closes its cards, after the same
  cleanup there: the owner's account, and the working session read that team's rule and skill.
- `scripts/experiments/E19-work-item-start-leads.sh`, leg `scratch`, 2026-12-24, and its section of the report
  `docs/experiments/E19-work-item-start-leads.md`, which has the four runs. In the last, one real Claude Code
  session (2.1.358, Opus 5.6) with the skill as committed worked in a throwaway project whose scratch folder held
  three entries before it started, with one other session on the project's roster. It removed the file it made,
  in a command that was one `rm` with one absolute path, before it commented. It left another work item's entry,
  one nobody could place, and one named for its work item's number that it had not made, and its comment named
  that one. The leg `solo`, a work item with no scratch, passed as before in the same run.
- Not measured: a session alone in its project removing an entry an earlier session left (the first run did, under
  the first wording); and how often a session removes too little, or takes an entry for its own that was not, over
  many work items. The step is a model's reading of a skill, not code.

## Consequences

- From the release that carries this, every team's sessions delete files when a work item lands. The bounds are
  the session's own scratch for that work item and, where it is alone in the project, an untracked entry of the
  project's scratch folder named for the number; a member's permission mode still decides whether a delete runs
  unasked, and the skill pre-approves no `rm`.
- Raw output that lived only in a scratch folder is gone at landing. A report has to carry its own evidence, and a
  check that proved the work has to become a test or a script before the step runs.
- An entry of the scratch folder named for a work item's number can be removed though this session did not make
  it. A team that keeps something lasting under such a name can lose it at the next landing of that work item: the
  changelog's line for the Team Member says so.
- Where several sessions share a project, as in this team's checkouts, what an ended session left is named in a
  comment and stays. It is found by reading the comment, and removed by a person or by a session that is alone.
- A session that leads others depends on each follower to remove its own, after the leader's comment is written.
- The project's own build folders are not touched by this step, however large.
- Revisit when a team wants scratch kept for a time after landing, or when leftover scratch of ended sessions
  becomes a measured cost again.

## References

- Work item 593 on the Brigade Board; work items 303 and 305 (the skill `work-item-start`).
- `skills/work-item-start.md`, steps 5 and 6 and "Leading other sessions"; `docs/agent/repository/conventions.md`,
  "Scratch leaves with its work item".
- `docs/team-member/use/work-items.md`, "Start a work item, alone or with your other sessions".
