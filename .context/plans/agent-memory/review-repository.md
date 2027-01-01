# review-repository — agent memory

The `review-repository` agent's marker (`.github/workflows/review-repository.yml` →
`.claude/agents/reviewer.md`, review-repository mode). It reads the three fields below to take its scope, and
rewrites them in the same commit as the fixes it pushes. `Commit: (none)` means the whole tree; otherwise the
scope is `git diff --name-only <Commit>..HEAD`.

Agent memory lives here, under `.context/plans/agent-memory/`, and never under `.claude/` — the writer's tooling
denies writes there, which is the only reason the reference repository needs a `record-memory.yml` workflow at
all.

Date: 2027-01-01
Commit: 54a7f27
Scope: `git diff --name-only ca4b923..54a7f27`, 1,750 commits and 2,221 files, reviewed at 54a7f27 ("827: Let a
store's lock go by name, …"). Too large to read whole: the gate was green before any change, and three read-only
sweeps held the prose a reader acts on against the tree: the agent rule files and `.claude/agents/`; the
developer pages and `scripts/ci/README.md`; the package pages and the member, admin and owner pages.
Corrected: nineteen skills, not fourteen or eighteen (`docs/agent/README.md`, the four package READMEs,
`scripts/ci/README.md`'s Grok section); `team owner` left out of the verbs that refuse inside a session
(`in-a-team/claude-code.md`, `install/terminal.md`); the Muse digest and `docs-check` said to be `release.yml`'s
guard, where `release-build.yml`'s `plugin` job runs them (`gates.md` twice, `documentation/gate.md`); "the three
setup copies"; 57 conformance cases for 61; two pinned catalogs for three; `skills-check` missing from `fast`'s
lists; Grok Build and Antigravity CLI left out of the member root and three install pages; in
`scripts/ci/README.md` the script and workflow counts, a row for `app-test-linux.sh`, `--auto`, the rehearsal
that stopped without `work_item` and restored `plugin/` alone, `bin/golangci-lint`, `cargo`,
`BRIGADE_PACKAGE_CHECKS_FOLLOW`, `needs_server_test.go`, the two pinned files, the description test's three
packages, `testdata/msteams/` and a broken link. Left for a person: `docs/security.md` section 4's "Three
commands refuse" (no `team owner`); "both adapters" where there are three (fs, rest, supabase) in
`invariants.md`, `repository/README.md` and `.claude/agents/`; in `.claude/` (denied to this job) the
release-notes email's `#install` anchor, which README no longer has, `developer.md`'s lint in `fast`, and
`documenter.md` without Antigravity's package page; the harness lists of `skills/team-messaging.md`'s
descriptions (shipped skill text); six `scripts/ci` tests with no row in the drift-test table;
`setup_docs_test.go` and `skill_description_test.go` without Antigravity; `automation.md`'s "none of the three"
for a `scheduled/` branch, where only the reviewer checks it; `install/terminal.md`'s PATH bullet without Grok
Build and Antigravity CLI.
The marker records the commit that was reviewed, not the commit that fixed it, so the next run re-reads this
pass's own diff.
