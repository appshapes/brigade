# 0095. Keep the next release of each line on the board

- **Status:** Accepted; superseded in part by 0110
- **Date:** 2026-12-28
- **Supersedes:** 0046 in part

## Context

A project's page in the board's app says "Released: … Next: …", and the page Projects (work item 667) says the same of
every project. Both read the releases on the board, and neither is current unless somebody enters the release to come
and says what it is to carry. No rule asked for that. On 2026-12-27 the owner lost track of which version was getting
ready, and the two of this repository, `plugin` and `server`, were then entered by hand.

[ADR 0046](0046-a-release-closes-the-done-work-items-it-carries.md) had whoever cuts a release read the landing comment
of every work item in Done and close those that it carries.
[ADR 0070](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md) put `brigade release publish` in the place
of that where a project's releases are kept on the board, which since 2026-12-26 is so for the project Brigade. The rule
files still described both.

The owner was asked on 2026-12-27 and answered (decision `d1e1e307` on the project Brigade): "Option 1, but the rule
should exist for all `appshapes` repos (except Muster, which is not going to be maintained)." Option 1 was: "Whoever cuts
a release enters the next one as to come; a landing puts its work item into the release that carries it."

## Decision

The next release of each line stands on the board before it is cut, with the landed work that waits for it.

- A landing puts its work item into the release that carries it, once it is in Done. Work that ships nothing goes into
  none, and a session puts no unfinished work into one.
- Whoever cuts a release adds the next one of that line as soon as the tag is out, under the next minor version unless
  the work on `master` says otherwise, and publishes the release on the board once it is out. A cut that takes another
  number renames the release to come.
- What a release carried leaves the lists by that. Closing by hand is left for work that ships nothing and for a roadmap
  item under which everything has ended.

`make release` and `make server-tag` end by printing the step, with the next minor version in it, and run none of it.
This takes the place of ADR 0046's pass over the landing comments at a cut; that a finished work item stays open in Done
until a release, and that closing outside one is the owner's word, stay as they are.

## Alternatives considered

- **No rule: a leading session enters the releases.** Current only while such a session is at work.
- **Leave it as it was.** The page would show the last release and never the next one.
- **The scripts write on the board.** Which release carries a work item is read from its landing comment and its commits,
  which a script cannot judge, and a runner has no board (ADR 0046).
- **Add the next release after this one is published on the board**, the order in which the rule was first worded. A
  server release is published there only when the hosted server runs it. What lands between the tag and that moment
  would find one release to come, the one already tagged, and `publish` would write it down as carried.
- **Work goes into a release when it is started.** A release would then promise work that may not be ready, and `publish`
  is refused while one of its work items is not done.

## Evidence

The commands were run on 2026-12-28 on a throwaway board, from the source at 3eff91e7. A rename keeps the work and the
line. `release publish … --unfinished <next>` is refused (`no_such_release`) until that next release is on the board, and
then moves every unfinished work item. `work-item release` is refused (`not_out`) for a release that is out, and
`release carried` takes its place. A work item that a published release did not carry stays on the lists after
`release carried … --not`, also when another release has carried it, until `work-item release … --not` takes the first
release from it. The page on cutting a release says each of these.

The board was read the same day: every work item in Done has a tag, and the roadmap items of this repository are all in
the project Brigade. So the old page's lines for untagged work items and for a roadmap item outside the project are gone.

## Consequences

- The project's page and the page Projects say which release comes next and what it carries, without anybody asking.
- Every landing has one more command, and every cut two. No gate checks either: a landing that skips it is found at the
  cut, where the work items in Done are read against the release.
- The number of the release to come is a guess until it is cut.
- Telder, Tally, Cavalry and appshapes-www take the same rule, each in its own repository and fitted to its own releases.

## References

- Work item 694, and the decision `d1e1e307` on the project Brigade; work items 696 (Telder) and 697 (Tally), whose
  reviews found the cases tried here.
- `docs/agent/repository/conventions.md` (the rule), `docs/developer/release/cut-a-release.md` ("Write the release on the
  board"), `scripts/release-pin.sh`, `scripts/release-prep.sh` and `scripts/server-tag.sh`, which print the step.
