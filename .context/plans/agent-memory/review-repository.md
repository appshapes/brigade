# review-repository — agent memory

The `review-repository` agent's marker (`.github/workflows/review-repository.yml` →
`.claude/agents/reviewer.md`, review-repository mode). It reads the three fields below to take its scope, and
rewrites them in the same commit as the fixes it pushes. `Commit: (none)` means the whole tree; otherwise the
scope is `git diff --name-only <Commit>..HEAD`.

Agent memory lives here, under `.context/plans/agent-memory/`, and never under `.claude/` — the writer's tooling
denies writes there, which is the only reason the reference repository needs a `record-memory.yml` workflow at
all.

Date: 2026-12-01
Commit: ca4b923
Scope: `git diff --name-only abaa4f3..ca4b923`, 48 commits and 227 files, reviewed at ca4b923 ("549: Start the
launcher's curl with -q and GNU wget with --no-config, …"). The gate was green before any change. Three read-only
sweeps: what work item 537's removal of 346 to 349 left behind (nothing: ADRs 0035 to 0038 superseded by 0040,
no option, command, skill step or released changelog entry left); what the fifth package, Antigravity CLI (532,
544), made stale; and the CI and automation prose against the workflows and scripts (433, 437, 438, 443).
Corrected: the roster page's Antigravity name row (read from its annotation file since 544); the hook command's
usage and summary, which named neither Grok Build nor Antigravity CLI (`make docs-generate`); Antigravity left
out of `docs/security.md`'s list of hosts whose start line names the package's path, of the history readers and
the hook-marker sentence of `harness-packages.md`, of `NamedByHook`'s comment, of `codex/brigade/README.md`, of what `release-prep.sh` runs
(`scripts/ci/README.md`), and of three pages outside the scope that 532 made stale
(`build-and-test/gates.md`, `agent/repository/README.md`, `documentation/structure.md`); "four" manifests and
checksums in `cut-a-release.md`; in `scripts/ci/README.md` a `keepalive` job removed by work item 331, an
"App-token push" that 438 disproved, the Windows experiment's read of `CLAUDE_CODE_OAUTH_TOKEN`; and
`release-prep.sh`'s step-1 line and dry-run usage. Left for a person: two comments of
`review-pull-request.yml` (workflows are denied to this job); the keepalive paragraph of
`scripts/ci/README.md` on the removed job's variables; `skill_description_test.go` and `move_docs_test.go`
cover four packages, not Antigravity; harness lists that left out Grok Build before this scope
(`docs/team-member/README.md`, `install/terminal.md`, `the-frame.md`, `in-a-team/claude-code.md`).
The marker records the commit that was reviewed, not the commit that fixed it, so the next run re-reads this
pass's own diff.
